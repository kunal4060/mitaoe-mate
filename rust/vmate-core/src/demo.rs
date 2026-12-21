//! The demo account, for UI tests, demos and store reviews without an ERP account. Signing in
//! with [`USERNAME`] and [`PASSWORD`] asks the ERP (and any server) nothing: it opens the
//! fictional MITAOE sample pages embedded in the app ([`BUNDLE`], `assets/demo.json`), and
//! every read page comes from them ([`Core::demo_page`]). Calls that need a real session
//! (outing writes, downloads, the web view, forwarding) answer [`unavailable`].
//!
//! This build is demo-only and phone-only: there is no backend to download a bundle from
//! (the old `guides:demo` route and its `backend/guides/demo.json` are not in this repo, and
//! the local-only stub answers every such call offline), so the bundle ships in the binary.
//! It is hand-written fictional data in the shape of the pages the app reads — the legacy
//! read pages plus the ERP-shaped `fees`/`notices` pages — never recorded from a real
//! account. `demo_record.json` recording ([`Core::record_demo`]) stays for debuggable builds.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::Ordering;
use std::sync::{Arc, PoisonError};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use serde_json::value::RawValue;
use tracing::{info, warn};

use crate::{Account, Core, Slot, dev, obs, traced};
use vmate_domain::account::{SemesterState, SignIn};
use vmate_domain::foundations::session_phase::{AppPhase, SessionEvent, Setup};
use vmate_domain::policy::problem::CoreError;

/// Not a VTOP registration number, so no student lands here by mistake.
pub(crate) const USERNAME: &str = "DEMO2026";
pub(crate) const PASSWORD: &str = "mitaoemate-demo";

/// The embedded fictional MITAOE demo bundle: `{schema, pages}` by [`key`]. The only
/// source demo sign-in and demo preview open; nothing is downloaded.
pub(crate) const BUNDLE: &str = include_str!("../assets/demo.json");

/// The opened pages, in the data folder (used by persistent demo sign-in from LoginScreen).
pub(crate) const FILE: &str = "demo.json";
/// Pure-RAM state for temporary demo preview (zero disk writes).
pub(crate) struct DemoPreview {
    bundle: Arc<RawBundle>,
    files: HashMap<String, Vec<u8>>,
}
/// Present (debuggable builds only): every fetched page is added to it.
const RECORD: &str = "demo_record.json";
/// The JSON shape this app reads; the edge bumps it only for a change old apps can't read.
const SCHEMA: u32 = 1;

#[derive(Default, Serialize, Deserialize)]
struct Bundle {
    schema: u32,
    /// Each page's data, as the server route answers it, by [`key`].
    pages: BTreeMap<String, Value>,
}

/// Compact read-only form of [`Bundle`] keeping each page as a raw JSON slice instead of a
/// materialized [`serde_json::Value`] tree, cached in [`crate::store::decoded::Decoded`].
/// Both `schema` and `pages` are required so malformed payloads are rejected identically to [`Bundle`].
#[derive(Deserialize)]
struct RawBundle {
    schema: u32,
    pages: BTreeMap<String, Box<RawValue>>,
}

/// `name`, `name@semester`, then `?key=value&…` for the arguments, in the caller's order.
fn key(name: &str, semester: Option<&str>, args: &[(&str, &str)]) -> String {
    let mut key = name.to_string();
    if let Some(semester) = semester {
        key.push('@');
        key.push_str(semester);
    }
    for (i, (arg, value)) in args.iter().enumerate() {
        key.push(if i == 0 { '?' } else { '&' });
        key.push_str(arg);
        key.push('=');
        key.push_str(value);
    }
    key
}

/// The bundle's semester list, which must exist and be non-empty: without it the demo
/// signs in onto an empty semester picker and no page can be read. An empty or
/// semesters-less bundle is a broken bundle, refused before any account is installed.
fn demo_semesters(bundle: &RawBundle) -> Result<vtop_client::types::SemesterData, CoreError> {
    let list = bundle
        .pages
        .get(vtop_client::spec::SEMESTERS.name)
        .and_then(|raw| serde_json::from_str::<vtop_client::types::SemesterData>(raw.get()).ok())
        .filter(|list| !list.semesters.is_empty())
        .ok_or_else(|| {
            warn!("demo bundle has no semesters page");
            CoreError::Other {
                reason: "Couldn't load the demo account data. Try again in a moment.".into(),
            }
        })?;
    Ok(list)
}

pub(crate) fn is(account: &Account) -> bool {
    account.username == USERNAME
}

pub(crate) fn unavailable() -> CoreError {
    CoreError::Other {
        reason: "This feature isn't available in the demo account.".into(),
    }
}

/// Err for the demo account: it has no VTOP session to call with.
pub(crate) fn refuse(account: &Account) -> Result<(), CoreError> {
    if is(account) {
        Err(unavailable())
    } else {
        Ok(())
    }
}

impl Core {
    /// Signed in as the demo account (Kotlin hears it as [`vmate_domain::account::Standing::Demo`]).
    pub(crate) fn is_demo(&self) -> bool {
        self.student().is_some_and(|username| username == USERNAME)
    }

    /// True while temporarily previewing the demo account from `InviteGate` (100% in RAM;
    /// real credentials and files on disk are untouched).
    pub(crate) fn is_demo_preview(&self) -> bool {
        self.shared
            .demo_preview
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some()
    }

    /// Reads `file` from the in-memory preview store. Returns `None` when not in demo preview,
    /// `Some(None)` when in preview and the file hasn't been written yet, `Some(Some(bytes))`
    /// when present in RAM.
    pub(crate) fn demo_preview_read(&self, file: &str) -> Option<Option<Vec<u8>>> {
        let guard = self
            .shared
            .demo_preview
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        guard
            .as_ref()
            .map(|preview| preview.files.get(file).cloned())
    }

    /// Writes `file` into RAM when demo preview is active; returns `true` if handled in RAM.
    pub(crate) fn demo_preview_write(&self, file: &str, bytes: &[u8]) -> bool {
        let mut guard = self
            .shared
            .demo_preview
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let Some(preview) = guard.as_mut() else {
            return false;
        };
        preview.files.insert(file.to_owned(), bytes.to_vec());
        true
    }

    /// Removes `file` from RAM when demo preview is active; returns `true` if handled in RAM.
    pub(crate) fn demo_preview_remove(&self, file: &str) -> bool {
        let mut guard = self
            .shared
            .demo_preview
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let Some(preview) = guard.as_mut() else {
            return false;
        };
        preview.files.remove(file);
        true
    }

    /// Enters the demo account temporarily in RAM without writing anything to disk. Reopening
    /// the app (or signing out of the preview) restores the student's saved account cleanly.
    pub async fn enter_demo_preview(&self, flow: String) -> Result<(), CoreError> {
        traced("enter_demo_preview", &flow, async {
            self.open_demo_preview(&flow, BUNDLE.as_bytes().to_vec())
                .await
        })
        .await
    }

    pub(crate) async fn open_demo_preview(
        &self,
        _flow: &str,
        bytes: Vec<u8>,
    ) -> Result<(), CoreError> {
        let raw_bundle: RawBundle = serde_json::from_slice(&bytes).map_err(|error| {
            warn!(%error, "unreadable demo bundle");
            CoreError::Other {
                reason: "Couldn't load the demo account data. Try again in a moment.".into(),
            }
        })?;
        if raw_bundle.schema > SCHEMA {
            return Err(CoreError::Other {
                reason: "Update MITAOE Mate to use the demo account.".into(),
            });
        }
        let account = Account {
            username: USERNAME.into(),
            password: vmate_domain::foundations::secret::SecretString::from(PASSWORD.to_owned()),
            registration_number: Some(USERNAME.into()),
        };
        let session = crate::Session::new(account, &self.shared)?;

        // Pre-populate semesters & the initial pick in RAM BEFORE `install(session)` triggers
        // `account_changed()` -> `follow_account`, so `on_account` always sees a picked semester
        // and lands directly in `AppPhase::Ready` instead of racing onto `ChooseSemester`.
        let list = demo_semesters(&raw_bundle)?;
        let mut files = HashMap::new();
        if let Some(first) = list.semesters.first()
            && let (Ok(semesters_bytes), Ok(selected_bytes)) =
                (serde_json::to_vec(&list), serde_json::to_vec(&first.id))
        {
            files.insert(crate::SEMESTERS.to_owned(), semesters_bytes);
            files.insert(crate::SELECTED.to_owned(), selected_bytes);
        }

        let pages = raw_bundle.pages.len();
        *self
            .shared
            .demo_preview
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(DemoPreview {
            bundle: Arc::new(raw_bundle),
            files,
        });
        // Reset cached ChangeStore so the real student's unseen count never leaks into demo preview.
        *self
            .shared
            .locks
            .changes
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = None;
        self.push_unseen();
        obs::set_regno(Some(USERNAME.into()));
        // Never call `save` or activate shared cookies: disk credentials & real VTOP cookies stay untouched.
        // `install` notifies `account_changed()`, which wakes `follow_account` with semesters already in RAM.
        self.install(session);
        // Drive the phase here as well as via `follow_account`: whichever of
        // the two runs first lands in Ready (the other then sees the same
        // user already Ready and does nothing), so the preview never sits
        // on PickingSemester waiting for the follow task to be scheduled.
        let phase = self.step_phase(SessionEvent::Account {
            user: Some(USERNAME.into()),
        });
        if matches!(phase, AppPhase::LoadingAccount { .. }) {
            let semesters =
                self.semester_read_cache(crate::obs::mint_flow_id("semesters.check"));
            let picked = matches!(&semesters, SemesterState::Ready { semesters, .. } if semesters.selected.is_some());
            self.step_phase(SessionEvent::AccountRead {
                picked,
                setup: Setup::Done,
            });
        }
        info!(pages, "demo preview started (in-memory)");
        Ok(())
    }

    /// Exits temporary demo preview if active, dropping all RAM-only demo state and restoring
    /// the real student's saved account from disk. Returns `true` if a preview was active.
    pub(crate) fn exit_demo_preview(&self) -> bool {
        let was_preview = self
            .shared
            .demo_preview
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            .is_some();
        if !was_preview {
            return false;
        }
        self.stop_live_watches();
        self.schedule.cancel_all();
        *self
            .shared
            .locks
            .changes
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = None;
        self.push_unseen();
        let restored = self.restore_saved().unwrap_or(crate::Signed::Out);
        *self.slot.lock().unwrap_or_else(PoisonError::into_inner) = restored;
        self.shared.account_epoch.fetch_add(1, Ordering::Release);
        obs::set_regno(self.saved_regno());
        self.account_changed();
        info!("demo preview ended; restored saved account");
        true
    }

    /// Signs in as the demo account on the embedded bundle, then the account saved
    /// like any other (another student's cached pages go). No network, no ERP session:
    /// a fresh install opens the demo offline.
    pub(crate) async fn sign_in_demo(
        &self,
        _flow: &str,
        account: Account,
    ) -> Result<SignIn, CoreError> {
        self.open_demo(account, BUNDLE.as_bytes().to_vec()).await
    }

    /// Signs in as the demo account on `bytes`, the sample pages.
    async fn open_demo(&self, account: Account, bytes: Vec<u8>) -> Result<SignIn, CoreError> {
        let bundle: RawBundle = serde_json::from_slice(&bytes).map_err(|error| {
            warn!(%error, "unreadable demo bundle");
            CoreError::Other {
                reason: "Couldn't load the demo account data. Try again in a moment.".into(),
            }
        })?;
        if bundle.schema > SCHEMA {
            return Err(CoreError::Other {
                reason: "Update MITAOE Mate to use the demo account.".into(),
            });
        }
        // Refuse an empty/semesters-less bundle before installing anything: it would
        // sign in onto an empty picker with no readable page (the old empty bundle).
        let semesters = demo_semesters(&bundle)?;
        let slot = self.install(crate::Session::new(account, &self.shared)?);
        self.save(&slot, &*slot.read().await);
        // After the save, which drops the last account's files (these among them): the
        // bundle, plus the semester list with the first semester picked, so a fresh
        // demo lands in Ready like the preview instead of on the semester picker.
        if let Err(error) = self.write_bytes(FILE, &bytes) {
            tracing::warn!(file = FILE, %error, "not saved");
        }
        self.write(crate::SEMESTERS, &semesters);
        if let Some(first) = semesters.semesters.first() {
            self.write(crate::SELECTED, &first.id);
        }
        obs::set_regno(Some(USERNAME.into()));
        info!(pages = bundle.pages.len(), "demo signed in");
        Ok(SignIn::Done)
    }

    /// For the demo account, the page from the sample pages (the first of that name and
    /// semester when these arguments weren't recorded, as for another day's biometrics);
    /// None for any other account.
    pub(crate) async fn demo_page<T: DeserializeOwned>(
        &self,
        name: &str,
        semester: Option<&str>,
        args: &[(&str, &str)],
    ) -> Option<Result<T, CoreError>> {
        let slot: Arc<Slot> = self.current().ok()?;
        if !is(&slot.read().await.account) {
            return None;
        }
        let preview_bundle = self
            .shared
            .demo_preview
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(|preview| preview.bundle.clone());
        let bundle = preview_bundle.or_else(|| {
            self.shared
                .decoded
                .read_arc(&*self.shared.fs, &self.at(FILE), |bytes| {
                    serde_json::from_slice::<RawBundle>(bytes).ok()
                })
        });
        let wanted = key(name, semester, args);
        let base = key(name, semester, &[]);
        let found = bundle.as_ref().and_then(|bundle| {
            bundle.pages.get(&wanted).or_else(|| {
                let prefix = format!("{base}?");
                bundle
                    .pages
                    .iter()
                    .find(|(key, _)| **key == base || key.starts_with(&prefix))
                    .map(|(_, page)| page)
            })
        });
        info!(page = wanted.as_str(), found = found.is_some(), "demo page");
        Some(
            found
                .ok_or_else(unavailable)
                .and_then(|raw| serde_json::from_str(raw.get()).map_err(|_| unavailable())),
        )
    }

    /// Adds `data` to the recording when one was started (see the module's docs).
    pub(crate) fn record_demo(
        &self,
        name: &str,
        semester: Option<&str>,
        args: &[(&str, &str)],
        data: &impl Serialize,
    ) {
        if !dev::debuggable(&self.shared) || !self.shared.fs.exists(&self.at(RECORD)) {
            return;
        }
        let _lock = self
            .shared
            .locks
            .demo
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut bundle = self.read::<Bundle>(RECORD).unwrap_or_default();
        bundle.schema = SCHEMA;
        match serde_json::to_value(data) {
            Ok(value) => {
                bundle.pages.insert(key(name, semester, args), value);
                self.write_plain(RECORD, &bundle);
            }
            Err(error) => warn!(%error, "demo page not recorded"),
        }
    }
}

#[cfg(test)]
mod tests;
