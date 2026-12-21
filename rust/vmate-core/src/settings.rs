//! App settings persisted in `<files>/settings.json` (not a student file: survives sign-out).
//!
//! `SettingsStore` opens synchronously before the first frame so theme and display size never
//! flash.

use std::collections::HashMap;
use std::path::{Component, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};

use tracing::warn;
use vmate_domain::policy::problem::CoreError;
use vmate_domain::policy::settings_rows::{
    SettingChange, Settings, StoredSettings, confined_avatar_path,
};

use crate::shell::ShellHub;
use crate::store::fs::{FileSystem, RealFs};

const FILE: &str = "settings.json";
/// Settings are a few KiB of toggles and lists; a restored/tampered file far
/// past this is not read into memory before the first frame.
const MAX_SETTINGS_BYTES: usize = 4 << 20;

struct State {
    current: Settings,
    has_file: bool,
    /// The file on disk does not match `current` (unreadable/corrupt at open,
    /// a stale avatar pointer dropped, or a forced in-memory change whose
    /// persist failed): even a no-op `set` must try to write the correction
    /// instead of early-returning and leaving the stale file forever.
    needs_rewrite: bool,
    /// The shells of the cores on this directory, told every change under the lock, in order.
    shells: Vec<Weak<ShellHub>>,
}

impl State {
    fn tell_shells(&mut self) {
        self.shells.retain(|shell| match shell.upgrade() {
            Some(shell) => {
                shell.update(|view| view.set_settings(self.current.clone()));
                true
            }
            None => false,
        });
    }
}

/// One spelling per directory, so `Settings.load` and `Core::open` cannot
/// open two live stores (lost updates, divergent shells) on the same
/// `settings.json` through a symlink, a relative path, or `a/../a` aliasing.
/// A directory that does not exist yet is resolved component by component:
/// each existing prefix is canonicalised as it is reached, so a symlinked
/// ancestor (`link/new` where `link` points at `real`) keys the same store
/// as the canonical spelling (`real/new`) a later open resolves to once the
/// directory is created, instead of two live stores on one file.
fn normalize_dir(dir: PathBuf) -> PathBuf {
    if let Ok(canonical) = std::fs::canonicalize(&dir) {
        return canonical;
    }
    let absolute = if dir.is_absolute() {
        dir
    } else {
        std::env::current_dir().map_or(dir.clone(), |cwd| cwd.join(&dir))
    };
    let mut out = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                // Never pop the root/prefix: `/../x` and `/a/../../x` are
                // `/x`, not the relative `x` a bare `pop` would leave (which
                // would then resolve against the working directory and alias
                // a different directory's settings). A leading `..` on a
                // relative path (no working directory to absolutise against)
                // is kept, so `../x` never aliases `x`.
                let at_root = out.parent().is_none()
                    || matches!(
                        out.components().next_back(),
                        Some(Component::RootDir | Component::Prefix(_))
                    );
                if out.as_os_str().is_empty()
                    || matches!(out.components().next_back(), Some(Component::ParentDir))
                {
                    out.push("..");
                } else if !at_root {
                    out.pop();
                }
            }
            other => {
                out.push(other.as_os_str());
                // Resolve a symlinked ancestor now, while the prefix exists;
                // the not-yet-created tail stays lexical on top of it.
                if let Ok(canonical) = std::fs::canonicalize(&out) {
                    out = canonical;
                }
            }
        }
    }
    if out.as_os_str().is_empty() {
        PathBuf::from(std::path::MAIN_SEPARATOR.to_string())
    } else {
        out
    }
}

/// Process-wide cache of live stores keyed by directory, so `Settings.load` and `Core::open`
/// share one in-memory store for the same files directory while tests drop and reopen cleanly.
fn live_stores() -> &'static Mutex<HashMap<PathBuf, Weak<SettingsStore>>> {
    static STORES: OnceLock<Mutex<HashMap<PathBuf, Weak<SettingsStore>>>> = OnceLock::new();
    STORES.get_or_init(|| Mutex::new(HashMap::new()))
}

pub struct SettingsStore {
    dir: PathBuf,
    path: PathBuf,
    fs: Arc<dyn FileSystem>,
    /// Serialises mutations and `write_atomic`/`fsync` so concurrent writers never interleave
    /// while readers (`get`) read `state` without stalling on disk I/O.
    write_lock: Mutex<()>,
    state: Mutex<State>,
}

impl SettingsStore {
    /// Opens `<dir>/settings.json` synchronously; starts at defaults if the file is missing.
    pub fn open(dir: String) -> Arc<Self> {
        let dir = normalize_dir(PathBuf::from(dir));
        let mut stores = live_stores().lock().unwrap_or_else(PoisonError::into_inner);
        stores.retain(|_, weak| weak.strong_count() > 0);
        if let Some(existing) = stores.get(&dir).and_then(Weak::upgrade) {
            return existing;
        }
        let store = Self::open_with_fs(dir.clone(), Arc::new(RealFs::new()));
        stores.insert(dir, Arc::downgrade(&store));
        store
    }

    /// Opens an isolated `<dir>/settings.json` over `fs`, bypassing the process-global `STORES`
    /// cache so parallel and simulated tests never share store state.
    pub(crate) fn open_with_fs(dir: PathBuf, fs: Arc<dyn FileSystem>) -> Arc<Self> {
        let path = dir.join(FILE);
        let (current, has_file, needs_rewrite) = if fs.exists(&path) {
            match fs.read_capped_with_stamp(&path, MAX_SETTINGS_BYTES) {
                Ok((bytes, _stamp)) => match serde_json::from_slice::<StoredSettings>(&bytes) {
                    Ok(stored) => {
                        let mut settings = Settings::from(stored);
                        let avatar_before = settings.avatar_path.clone();
                        // A backup restore brings `settings.json` without the photo, and
                        // a legacy absolute path reduces to a bare name in the domain
                        // conversion: keep the avatar only if that confined file is
                        // actually here, else drop the stale pointer (the next persist
                        // writes the correction; nothing is deleted either way).
                        settings.avatar_path = confined_avatar_path(settings.avatar_path)
                            .filter(|name| fs.exists(&dir.join(name)));
                        let stale_avatar = settings.avatar_path != avatar_before;
                        (settings, true, stale_avatar)
                    }
                    Err(error) => {
                        warn!(file = FILE, %error, "unreadable");
                        (Settings::default(), true, true)
                    }
                },
                Err(error) => {
                    warn!(file = FILE, %error, "unreadable");
                    // The file is there but could not be read (oversize,
                    // permission, a race): defaults in memory, and the next
                    // set rewrites it rather than a no-op set silently
                    // treating defaults as already saved.
                    (Settings::default(), true, true)
                }
            }
        } else {
            (Settings::default(), false, false)
        };
        Arc::new(Self {
            dir,
            path,
            fs,
            write_lock: Mutex::new(()),
            state: Mutex::new(State {
                current,
                has_file,
                needs_rewrite,
                shells: Vec::new(),
            }),
        })
    }

    pub fn get(&self) -> Settings {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .current
            .clone()
    }

    /// Applies `change`, persists `settings.json` atomically before updating in-memory state,
    /// tells the shells and returns the current snapshot. A persist failure returns the
    /// unchanged snapshot; callers that must know whether the change landed use
    /// [`SettingsStore::set_checked`].
    pub fn set(&self, change: SettingChange) -> Settings {
        self.set_many([change])
    }

    /// Like [`SettingsStore::set`], but `None` when persisting failed and the
    /// in-memory state therefore does not reflect `change` — the unchanged
    /// snapshot [`SettingsStore::set`] returns there is indistinguishable
    /// from a no-op write that landed, so a caller acting on the new value
    /// (creating the calendar just toggled on, say) could not tell a
    /// disk-full refusal from success. `Some` when the change landed, or
    /// already held in memory (a no-op, whose stale file a later set still
    /// rewrites while `needs_rewrite` stands).
    pub fn set_checked(&self, change: SettingChange) -> Option<Settings> {
        self.set_many_inner([change], false)
    }

    /// Like [`SettingsStore::set`], but the change is applied in memory (and
    /// told to the shells) even when persisting fails, with the rewrite
    /// retried on the next set. For teardown/setup transitions whose
    /// in-memory truth must not lag a full disk: a forgotten student staying
    /// in memory would be inherited by the next sign-in this session.
    pub(crate) fn set_even_if_not_saved(&self, change: SettingChange) -> Settings {
        // Forced: the inner call always reports the snapshot it applied.
        self.set_many_inner([change], true)
            .unwrap_or_else(|| self.get())
    }

    /// Applies `changes` in a single atomic persist and single shell notification.
    pub(crate) fn set_many(&self, changes: impl IntoIterator<Item = SettingChange>) -> Settings {
        self.set_many_inner(changes, false)
            .unwrap_or_else(|| self.get())
    }

    /// `None` only when persisting failed, `force` is off, and the candidate
    /// differs from the in-memory state (see [`SettingsStore::set_checked`]).
    fn set_many_inner(
        &self,
        changes: impl IntoIterator<Item = SettingChange>,
        force: bool,
    ) -> Option<Settings> {
        let _write = self
            .write_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let (next, unchanged) = {
            let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            let mut candidate = state.current.clone();
            for change in changes {
                candidate.apply(change);
            }
            if candidate == state.current && state.has_file && !state.needs_rewrite {
                return Some(state.current.clone());
            }
            let unchanged = candidate == state.current;
            (candidate, unchanged)
        };
        let saved = match self.persist(&next) {
            Ok(()) => true,
            Err(error) => {
                warn!(file = FILE, %error, "not saved");
                if !force {
                    // The change already held in memory is not a refusal:
                    // `needs_rewrite` still stands, so a later set retries
                    // the file. A differing candidate never landed.
                    return unchanged.then(|| self.get());
                }
                false
            }
        };
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.current = next.clone();
        state.has_file = true;
        state.needs_rewrite = !saved;
        state.tell_shells();
        Some(next)
    }
}

impl SettingsStore {
    /// Tells `shell` every change from now on (it starts with [`SettingsStore::get`]).
    pub(crate) fn watch(&self, shell: &Arc<ShellHub>) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        // One entry per shell: a repeat watch would tell it every change
        // twice, and dead shells would otherwise pile up until the next set.
        state.shells.retain(|watched| {
            watched
                .upgrade()
                .is_some_and(|watched| !Arc::ptr_eq(&watched, shell))
        });
        state.shells.push(Arc::downgrade(shell));
    }

    fn persist(&self, settings: &Settings) -> Result<(), CoreError> {
        self.fs.create_dir_all(&self.dir)?;
        let stored = StoredSettings::from(settings);
        let bytes = serde_json::to_vec(&stored).map_err(|error| CoreError::Other {
            reason: error.to_string(),
        })?;
        // Never write a file `open_with_fs` would refuse to read back: an
        // unbounded string/list change (design config, wrapped ids) past
        // the read cap persisted fine, then the next launch loaded
        // defaults and the first set rewrote them over every setting.
        // Refusing here leaves the in-memory state unchanged on a plain
        // `set` (and `needs_rewrite` set on a forced one).
        if bytes.len() > MAX_SETTINGS_BYTES {
            return Err(CoreError::Other {
                reason: "settings too large to save".into(),
            });
        }
        self.fs.write_atomic(&self.path, &bytes)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
