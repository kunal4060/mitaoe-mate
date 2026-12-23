//! Docs library index (`docs/index.json`) and download folder bookkeeping (`docs/downloads.json`).
//!
//! Keeps `index.json` in [`StoredDocIndex`]'s exact JSON shape so existing files read unchanged.
//! File I/O and SAF operations stay in Kotlin (`Docs.kt`, `Downloads.kt`); Kotlin calls Rust
//! after each SAF write or delete. Logs never include file names. Mutations persist before
//! in-memory state moves, a no-op mutation persists nothing (unless the file on disk is
//! stale), and demo preview — pure RAM — neither mutates nor reads back any of these
//! files: the real student's library is not the preview's to show.
//! The whole `docs/` folder is the signed-in student's (index,
//! downloads bookkeeping, pending downloads): sign-out and account
//! switch delete it via [`Core::docs_teardown`], in-memory state
//! included, so the next student never inherits the library list.
//! The downloaded files themselves live in the student's chosen
//! SAF folder (Kotlin's side) and are not deleted here.

use std::collections::HashMap;
use std::sync::{MutexGuard, PoisonError};

use tracing::warn;

use crate::{Core, Shared, demo, traced_sync};
use mmate_domain::foundations::docs::{
    Doc, DocIndex, DocKind, DocReconcile, DocSort, FolderFile, PendingDownload, StoredDocIndex,
    StoredSavedFile,
};
use mmate_domain::policy::problem::CoreError;

const INDEX_FILE: &str = "docs/index.json";
const DOWNLOADS_FILE: &str = "docs/downloads.json";
/// DownloadManager downloads still to copy into the download folder, kept across launches.
const PENDING_FILE: &str = "docs/pending.json";
/// Caps on the bookkeeping files read whole at load: a restored/tampered file
/// far past these is treated as unreadable instead of being read into memory
/// on the first Docs access (the index holds a few hundred bytes per doc, so
/// this is tens of thousands of documents).
const MAX_INDEX_BYTES: usize = 16 << 20;
const MAX_DOWNLOADS_BYTES: usize = 16 << 20;
const MAX_PENDING_BYTES: usize = 1 << 20;

/// Per-core in-memory Docs index and download bookkeeping state, lazily read from disk on first use.
#[derive(Default)]
pub(crate) struct State {
    index_loaded: bool,
    index: DocIndex,
    /// The file on disk does not match `index` (unreadable/over-cap at load,
    /// or stored entries cleaning/normalising changed): even a no-op mutation
    /// must persist the correction instead of leaving the stale file forever.
    index_needs_rewrite: bool,
    downloads_loaded: bool,
    downloads: Vec<StoredSavedFile>,
    /// As `index_needs_rewrite`, for `downloads.json`.
    downloads_needs_rewrite: bool,
}

/// Tracked saved files as they may be listed or moved: no blank uri (nothing to move or
/// forget), first entry per uri only. A `downloads.json` written before saves were
/// upserted can hold the same uri several times; listing it verbatim made a folder move
/// process one file repeatedly and a forget drop every copy at once.
fn clean_downloads(files: Vec<StoredSavedFile>) -> Vec<StoredSavedFile> {
    let mut seen = std::collections::HashSet::new();
    files
        .into_iter()
        .filter_map(|mut file| {
            // A padded uri is the same file as its trimmed spelling; stored
            // verbatim it would never match a later move or forget.
            file.uri = file.uri.trim().to_owned();
            (!file.uri.is_empty() && seen.insert(file.uri.clone())).then_some(file)
        })
        .collect()
}

/// Pending downloads as they may be resumed: first entry per DownloadManager id only.
/// Resuming a duplicated id watched one download twice, saving its file twice. A
/// negative id is DownloadManager's failure sentinel, never a download to resume.
fn clean_pending(pending: Vec<PendingDownload>) -> Vec<PendingDownload> {
    let mut seen = std::collections::HashSet::new();
    pending
        .into_iter()
        .filter(|download| download.id >= 0 && seen.insert(download.id))
        .collect()
}

impl Shared {
    fn docs(&self) -> MutexGuard<'_, State> {
        self.docs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn docs_write(&self) -> MutexGuard<'_, ()> {
        self.docs_write
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

impl Core {
    fn ensure_index_loaded(&self) {
        if self.shared.docs().index_loaded {
            return;
        }
        let _write = self.shared.docs_write();
        self.ensure_index_loaded_with_write(&_write);
    }

    fn ensure_index_loaded_with_write(&self, _write: &MutexGuard<'_, ()>) {
        if self.shared.docs().index_loaded {
            return;
        }
        let path = self.at(INDEX_FILE);
        let mut loaded = DocIndex::default();
        let mut needs_rewrite = false;
        // No `exists` gate: it answers false on a permission/transient error
        // too, which loaded an empty index with no rewrite owed and let the
        // next mutation overwrite the real file. Only `NotFound` is absent;
        // every other failure is unreadable, as below.
        match self
            .shared
            .fs
            .read_capped_with_stamp(&path, MAX_INDEX_BYTES)
        {
            Ok((bytes, _stamp)) => match serde_json::from_slice::<StoredDocIndex>(&bytes) {
                // Older versions let several be the menu; only the newest stays it.
                Ok(stored) => {
                    loaded.load_stored(stored.clone());
                    needs_rewrite = loaded.to_stored() != stored;
                }
                Err(error) => {
                    warn!(file = INDEX_FILE, %error, "docs index unreadable");
                    needs_rewrite = true;
                }
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                warn!(file = INDEX_FILE, %error, "docs index unreadable");
                needs_rewrite = true;
            }
        }
        let mut state = self.shared.docs();
        if !state.index_loaded {
            state.index = loaded;
            state.index_needs_rewrite = needs_rewrite;
            state.index_loaded = true;
        }
    }

    fn persist_index(&self, index: &DocIndex) -> Result<(), CoreError> {
        let stored = index.to_stored();
        let path = self.at(INDEX_FILE);
        if let Some(parent) = path.parent() {
            self.shared.fs.create_dir_all(parent)?;
        }
        let bytes = serde_json::to_vec(&stored).map_err(|error| CoreError::Other {
            reason: error.to_string(),
        })?;
        self.shared.fs.write_atomic(&path, &bytes)?;
        Ok(())
    }

    /// Serializes an index mutation under `docs_write`, persists `index.json` BEFORE mutating
    /// in-memory state (outside `Shared::docs`), and pushes the updated docs to the shell when
    /// `push` is true. On disk failure (`ENOSPC`/crash), in-memory state stays unchanged.
    fn mutate_index<R>(
        &self,
        push: bool,
        change: impl FnOnce(&mut DocIndex) -> (bool, R),
    ) -> Result<(Vec<Doc>, R), CoreError> {
        // Demo preview is pure RAM: no Docs mutation may write the real
        // student's index from inside it. The callers' failure handling
        // already keeps entry and file together on `Err`.
        if self.is_demo_preview() {
            return Err(demo::unavailable());
        }
        let _write = self.shared.docs_write();
        self.ensure_index_loaded_with_write(&_write);
        let mut next = self.shared.docs().index.clone();
        let (changed, out) = change(&mut next);
        // Several domain changes report `true` for a value already held (the
        // same sort, name, menu flag, view, or a remap matching nothing):
        // persisting those anyway made a no-op fail on a full disk as if a
        // real change had not landed, and the caller acted on the failure.
        let effective = changed && next != self.shared.docs().index;
        if !effective && !self.shared.docs().index_needs_rewrite {
            let docs = self.shared.docs().index.docs().to_vec();
            return Ok((docs, out));
        }
        if let Err(error) = self.persist_index(&next) {
            warn!(file = INDEX_FILE, %error, "docs index not saved");
            return Err(error);
        }
        let docs = {
            let mut state = self.shared.docs();
            state.index = next;
            state.index_needs_rewrite = false;
            state.index.docs().to_vec()
        };
        // Pushed under `docs_write` (the shell hub is a leaf lock that never
        // calls out): pushing after dropping it let a slower mutation's
        // older list overwrite a newer one's in the shell.
        if push {
            self.events.shell.set_docs(docs.clone());
        }
        Ok((docs, out))
    }

    fn current_docs(&self) -> Vec<Doc> {
        // Demo preview is pure RAM: the real student's library is neither
        // shown nor loaded from inside it (as `erp_recent` hides its list).
        if self.is_demo_preview() {
            return Vec::new();
        }
        self.ensure_index_loaded();
        self.shared.docs().index.docs().to_vec()
    }

    fn ensure_downloads_loaded(&self) {
        if self.shared.docs().downloads_loaded {
            return;
        }
        let _write = self.shared.docs_write();
        self.ensure_downloads_loaded_with_write(&_write);
    }

    fn ensure_downloads_loaded_with_write(&self, _write: &MutexGuard<'_, ()>) {
        if self.shared.docs().downloads_loaded {
            return;
        }
        let path = self.at(DOWNLOADS_FILE);
        let mut loaded = Vec::new();
        let mut needs_rewrite = false;
        // No `exists` gate, as in `ensure_index_loaded_with_write`.
        match self
            .shared
            .fs
            .read_capped_with_stamp(&path, MAX_DOWNLOADS_BYTES)
        {
            Ok((bytes, _stamp)) => {
                match serde_json::from_slice::<Vec<StoredSavedFile>>(&bytes) {
                    // Cleaned in memory; the next mutation persists the cleaned list.
                    Ok(files) => {
                        loaded = clean_downloads(files.clone());
                        needs_rewrite = loaded != files;
                    }
                    Err(error) => {
                        warn!(file = DOWNLOADS_FILE, %error, "saved files unreadable");
                        needs_rewrite = true;
                    }
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                warn!(file = DOWNLOADS_FILE, %error, "saved files unreadable");
                needs_rewrite = true;
            }
        }
        let mut state = self.shared.docs();
        if !state.downloads_loaded {
            state.downloads = loaded;
            state.downloads_needs_rewrite = needs_rewrite;
            state.downloads_loaded = true;
        }
    }

    fn persist_downloads(&self, downloads: &[StoredSavedFile]) -> Result<(), CoreError> {
        let path = self.at(DOWNLOADS_FILE);
        if let Some(parent) = path.parent() {
            self.shared.fs.create_dir_all(parent)?;
        }
        let bytes = serde_json::to_vec(downloads).map_err(|error| CoreError::Other {
            reason: error.to_string(),
        })?;
        self.shared.fs.write_atomic(&path, &bytes)?;
        Ok(())
    }

    /// Serializes a downloads mutation under `docs_write` and persists `downloads.json` BEFORE
    /// updating in-memory state.
    fn mutate_downloads(
        &self,
        change: impl FnOnce(&mut Vec<StoredSavedFile>),
    ) -> Result<(), CoreError> {
        // Demo preview is pure RAM, as in `mutate_index`.
        if self.is_demo_preview() {
            return Err(demo::unavailable());
        }
        let _write = self.shared.docs_write();
        self.ensure_downloads_loaded_with_write(&_write);
        let mut next = self.shared.docs().downloads.clone();
        change(&mut next);
        // A no-op (forgetting/moving an untracked uri, re-recording the same
        // entry) must not fail on a full disk as if a real change had not
        // landed: the caller gates file deletion on this result.
        if next == self.shared.docs().downloads && !self.shared.docs().downloads_needs_rewrite {
            return Ok(());
        }
        if let Err(error) = self.persist_downloads(&next) {
            warn!(file = DOWNLOADS_FILE, %error, "saved files not saved");
            return Err(error);
        }
        let mut state = self.shared.docs();
        state.downloads = next;
        state.downloads_needs_rewrite = false;
        state.downloads_loaded = true;
        Ok(())
    }

    /// Loads the Docs index if needed and pushes it into [`crate::shell::ShellHub`],
    /// under `docs_write` so the push cannot land after a newer mutation's.
    pub(crate) fn push_docs(&self) {
        let _write = self.shared.docs_write();
        if self.is_demo_preview() {
            self.events.shell.set_docs(Vec::new());
            return;
        }
        self.ensure_index_loaded_with_write(&_write);
        let docs = self.shared.docs().index.docs().to_vec();
        self.events.shell.set_docs(docs);
    }

    /// Every document in the Docs index, in saved order.
    /// Sign-out / account-switch teardown of the Docs library:
    /// the whole `docs/` folder (index, downloads, pending)
    /// deleted and verified gone, in-memory state reset, shell
    /// list emptied. Best-effort like the ERP cache teardown
    /// beside it - sign-out must finish - but a survivor is
    /// logged loud, never reported as success. Never during demo
    /// preview: its promise is that the real student's disk files
    /// stay untouched.
    pub(crate) fn docs_teardown(&self) {
        if self.is_demo_preview() {
            return;
        }
        let _write = self.shared.docs_write();
        // Re-checked under the lock, as in `erp_cache_teardown`.
        if self.is_demo_preview() {
            return;
        }
        let dir = self.at("docs");
        match self.shared.fs.remove_dir_all(&dir) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                // A plain file/symlink where the folder should be
                // (tampered/restored data): removing it is the
                // same teardown; the exists check below decides.
                #[expect(
                    clippy::let_underscore_must_use,
                    reason = "the exists postcondition below reports any survivor"
                )]
                let _ = self.shared.fs.remove_file(&dir);
                if self.shared.fs.exists(&dir) {
                    warn!(%error, "docs library not removed on sign-out");
                }
            }
        }
        if self.shared.fs.exists(&dir) {
            warn!("docs library still present after teardown");
        }
        *self.shared.docs() = State::default();
        self.events.shell.set_docs(Vec::new());
    }

    /// Whether any Docs library state is on disk, for the
    /// orphan-teardown check when no saved username survives.
    pub(crate) fn docs_exists(&self) -> bool {
        self.shared.fs.exists(&self.at("docs"))
    }

    pub fn docs(&self, flow: String) -> Vec<Doc> {
        traced_sync("docs", &flow, || Ok(self.current_docs())).unwrap_or_default()
    }

    /// The library's saved sort option.
    pub fn docs_sort(&self, flow: String) -> DocSort {
        if self.is_demo_preview() {
            return DocSort::default();
        }
        traced_sync("docs_sort", &flow, || {
            self.ensure_index_loaded();
            Ok(self.shared.docs().index.sort())
        })
        .unwrap_or_default()
    }

    /// Saves the library's sort option in `index.json`. `Err` means the index was not
    /// persisted and in-memory state is unchanged (see [`Self::mutate_index`]).
    pub fn docs_sort_set(&self, flow: String, sort: DocSort) -> Result<(), CoreError> {
        traced_sync("docs_sort_set", &flow, || {
            self.mutate_index(false, |index| {
                index.set_sort(sort);
                (true, ())
            })?;
            Ok(())
        })
    }

    /// Filters and sorts the Docs index.
    pub fn docs_query(
        &self,
        flow: String,
        sort: DocSort,
        query: String,
        kind: Option<DocKind>,
    ) -> Vec<Doc> {
        if self.is_demo_preview() {
            return Vec::new();
        }
        traced_sync("docs_query", &flow, || {
            self.ensure_index_loaded();
            Ok(self.shared.docs().index.query(sort, &query, kind))
        })
        .unwrap_or_default()
    }

    /// Adds or replaces `doc` (matching by id or non-empty uri) and persists `index.json`.
    /// `Err` means nothing was persisted or changed in memory: the caller must keep the
    /// previous entry's file and drop (or retry) the new one, never delete the old file.
    pub fn doc_add(&self, flow: String, doc: Doc) -> Result<Vec<Doc>, CoreError> {
        traced_sync("doc_add", &flow, || {
            // A blank id matches (and replaces) every other blank-id
            // entry, and no rename/remove can address it alone: refuse
            // it instead of silently dropping the previous document.
            if doc.id.trim().is_empty() {
                return Err(CoreError::Other {
                    reason: "document has no id".into(),
                });
            }
            let (docs, ()) = self.mutate_index(true, |index| {
                index.add(doc);
                (true, ())
            })?;
            Ok(docs)
        })
    }

    /// Renames `id` to trimmed `name` (blank keeps the old name).
    pub fn doc_rename(
        &self,
        flow: String,
        id: String,
        name: String,
    ) -> Result<Vec<Doc>, CoreError> {
        traced_sync("doc_rename", &flow, || {
            let (docs, ()) = self.mutate_index(true, |index| (index.rename(&id, &name), ()))?;
            Ok(docs)
        })
    }

    /// Records `now_ms` as when `id` was last opened.
    pub fn doc_opened(&self, flow: String, id: String, now_ms: i64) -> Result<Vec<Doc>, CoreError> {
        traced_sync("doc_opened", &flow, || {
            let (docs, ()) =
                self.mutate_index(true, |index| (index.mark_opened(&id, now_ms), ()))?;
            Ok(docs)
        })
    }

    /// Saves viewer `page` and `zoom` for `id`.
    pub fn doc_save_view(
        &self,
        flow: String,
        id: String,
        page: i32,
        zoom: f64,
    ) -> Result<Vec<Doc>, CoreError> {
        traced_sync("doc_save_view", &flow, || {
            let (docs, ()) =
                self.mutate_index(true, |index| (index.save_view(&id, page, zoom), ()))?;
            Ok(docs)
        })
    }

    /// Removes `id` from the index, persists `index.json`, and returns the removed [`Doc`].
    /// `Err` means the entry is still in the index: the caller must not delete its file.
    pub fn doc_remove(&self, flow: String, id: String) -> Result<Option<Doc>, CoreError> {
        traced_sync("doc_remove", &flow, || {
            let (_, removed) = self.mutate_index(true, |index| {
                let removed = index.remove(&id);
                (removed.is_some(), removed)
            })?;
            Ok(removed)
        })
    }

    /// Remaps document URIs after a download-folder move (`old_uri -> new_uri`).
    pub fn docs_remap(
        &self,
        flow: String,
        moves: HashMap<String, String>,
    ) -> Result<Vec<Doc>, CoreError> {
        traced_sync("docs_remap", &flow, || {
            let (docs, ()) = self.mutate_index(true, |index| (index.remap(&moves), ()))?;
            Ok(docs)
        })
    }

    /// Catches up with external edits in the download folder: removes deleted files, matches
    /// renames by size and kind, and adds newly appearing files with source `"folder"`.
    pub fn docs_reconcile(
        &self,
        flow: String,
        files: Vec<FolderFile>,
        now_ms: i64,
    ) -> DocReconcile {
        traced_sync("docs_reconcile", &flow, || {
            let (_, reconciled) = self.mutate_index(true, |index| {
                let reconciled = index.reconcile(&files, now_ms);
                (reconciled.changed, reconciled)
            })?;
            Ok(reconciled)
        })
        .unwrap_or_else(|_| DocReconcile {
            changed: false,
            docs: self.current_docs(),
            removed: 0,
            renamed: 0,
            added: 0,
        })
    }

    /// DownloadManager download `id` started; [`Self::docs_downloads_pending`] lists it until
    /// [`Self::docs_download_finished`].
    pub fn docs_download_started(&self, flow: String, id: i64, source: String, name: String) {
        if id < 0 {
            return;
        }
        self.update_pending(&flow, |pending| {
            pending.retain(|p| p.id != id);
            pending.push(PendingDownload { id, source, name });
        });
    }

    /// Download `id` was saved or failed: it is not resumed again.
    pub fn docs_download_finished(&self, flow: String, id: i64) {
        self.update_pending(&flow, |pending| pending.retain(|p| p.id != id));
    }

    /// Downloads to resume at launch.
    pub fn docs_downloads_pending(&self, flow: String) -> Vec<PendingDownload> {
        // Demo preview neither resumes the real student's downloads nor
        // rewrites their pending file from inside the preview.
        if self.is_demo_preview() {
            return Vec::new();
        }
        traced_sync("docs_pending", &flow, || {
            let _write = self.shared.docs_write();
            let stored = self.read_pending().unwrap_or_default();
            let pending = clean_pending(stored.clone());
            if pending != stored {
                // Persist the dedupe so the duplicate id is not resumed again
                // next launch. A failed mkdir/write only loses that
                // persistence; it must not hide the list itself, or nothing
                // resumes this launch either.
                if let Err(error) = self.shared.fs.create_dir_all(&self.at("docs")) {
                    warn!(file = PENDING_FILE, %error, "pending downloads not saved");
                } else if let Err(error) = self.try_write_plain(PENDING_FILE, &pending) {
                    warn!(file = PENDING_FILE, %error, "pending downloads not saved");
                }
            }
            Ok(pending)
        })
        .unwrap_or_default()
    }

    /// The stored pending downloads, capped (see [`MAX_PENDING_BYTES`]);
    /// empty when absent, `None` when unreadable or over the cap, so a
    /// mutation never overwrites a list it could not read (a transient
    /// read failure or a corrupt file is the only copy of what to resume).
    fn read_pending(&self) -> Option<Vec<PendingDownload>> {
        let (bytes, _stamp) = match self
            .shared
            .fs
            .read_capped_with_stamp(&self.at(PENDING_FILE), MAX_PENDING_BYTES)
        {
            Ok(read) => read,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Some(Vec::new()),
            Err(error) => {
                warn!(file = PENDING_FILE, %error, "pending downloads unreadable");
                return None;
            }
        };
        serde_json::from_slice(&bytes)
            .inspect_err(|error| warn!(file = PENDING_FILE, %error, "pending downloads unreadable"))
            .ok()
    }

    /// Records a file this app saved into the download folder. `Err` means nothing was
    /// persisted or changed in memory: the file is untracked, so the caller must drop
    /// (or retry recording) it, never proceed as if it were saved.
    pub fn downloads_saved(
        &self,
        flow: String,
        name: String,
        uri: String,
        mime: String,
    ) -> Result<(), CoreError> {
        traced_sync("downloads_saved", &flow, || {
            // Trimmed, as `clean_downloads` loads them: a padded uri stored
            // verbatim would never match a later move or forget.
            let uri = uri.trim().to_owned();
            if name.trim().is_empty() {
                // A folder move recreates the file by this name; a blank
                // one tracks a file no move can ever place.
                return Err(CoreError::Other {
                    reason: "saved file has no name".into(),
                });
            }
            if uri.is_empty() {
                // Nothing trackable was saved; say so instead of recording a blank uri
                // no move or forget could ever match.
                return Err(CoreError::Other {
                    reason: "saved file has no uri".into(),
                });
            }
            self.mutate_downloads(|downloads| {
                // Upsert by uri: recording the same file again (a retried save) updates
                // its entry instead of stacking duplicates a folder move would repeat.
                match downloads.iter_mut().find(|file| file.uri == uri) {
                    Some(file) => {
                        file.name = name;
                        file.mime = mime;
                    }
                    None => downloads.push(StoredSavedFile { uri, name, mime }),
                }
            })
        })
    }

    /// Updates a tracked download's URI after a folder move. `Err` means the entry still
    /// points at `old_uri`: the caller must keep the old file and drop (or retry) the new
    /// copy, never delete the old file or report the move as done.
    pub fn downloads_moved(
        &self,
        flow: String,
        old_uri: String,
        new_uri: String,
    ) -> Result<(), CoreError> {
        traced_sync("downloads_moved", &flow, || {
            let old_uri = old_uri.trim().to_owned();
            let new_uri = new_uri.trim().to_owned();
            if old_uri.is_empty() || new_uri.is_empty() {
                return Err(CoreError::Other {
                    reason: "moved file uri is blank".into(),
                });
            }
            self.mutate_downloads(|downloads| {
                // One entry ends up at `new_uri`: any entry already there (or a second
                // copy of `old_uri`) is the same file, and keeping both would make a
                // later forget drop the tracking for a file that still exists.
                if downloads.iter().any(|file| file.uri == old_uri) {
                    let mut moved = false;
                    downloads.retain_mut(|file| {
                        if file.uri == old_uri && !moved {
                            file.uri = new_uri.clone();
                            moved = true;
                            true
                        } else {
                            file.uri != old_uri && file.uri != new_uri
                        }
                    });
                }
            })
        })
    }

    /// Forgets a tracked download (after deletion or when its old URI is gone). `Err`
    /// means the entry is still tracked: the caller must not delete its file yet.
    pub fn downloads_forget(&self, flow: String, uri: String) -> Result<(), CoreError> {
        traced_sync("downloads_forget", &flow, || {
            let uri = uri.trim();
            self.mutate_downloads(|downloads| {
                downloads.retain(|f| f.uri != uri);
            })
        })
    }

    /// All tracked saved files, in saved order, for folder moves.
    pub fn downloads_saved_list(&self, flow: String) -> Vec<StoredSavedFile> {
        if self.is_demo_preview() {
            return Vec::new();
        }
        traced_sync("downloads_saved_list", &flow, || {
            self.ensure_downloads_loaded();
            Ok(self.shared.docs().downloads.clone())
        })
        .unwrap_or_default()
    }
}

impl Core {
    fn update_pending(&self, flow: &str, change: impl FnOnce(&mut Vec<PendingDownload>)) {
        // Demo preview is pure RAM: a preview download must not join the real
        // student's pending list, nor a preview finish clear theirs.
        if self.is_demo_preview() {
            return;
        }
        #[expect(
            clippy::let_underscore_must_use,
            reason = "traced_sync already logs the error"
        )]
        let _ = traced_sync("docs_pending", flow, || {
            let _write = self.shared.docs_write();
            let Some(stored) = self.read_pending() else {
                return Ok(());
            };
            let before = clean_pending(stored.clone());
            let mut pending = before.clone();
            change(&mut pending);
            // Persist also when only the cleaning changed the list
            // (duplicated/negative ids): a no-op finish otherwise left
            // the stale file to be re-cleaned every launch.
            if pending != before || before != stored {
                if let Err(error) = self.shared.fs.create_dir_all(&self.at("docs")) {
                    warn!(file = PENDING_FILE, %error, "pending downloads not saved");
                } else if let Err(error) = self.try_write_plain(PENDING_FILE, &pending) {
                    warn!(file = PENDING_FILE, %error, "pending downloads not saved");
                }
            }
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests;
