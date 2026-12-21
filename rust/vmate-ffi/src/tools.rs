//! Docs, downloads, mess menu, Gmail, guides, developer tools, now, assistant, sync, activity,
//! store and free-function exports.

use std::collections::HashMap;

use vmate_domain::activity::{SyncKind, SyncOutcome, SyncResult, TrackEnd};
use vmate_domain::dev::CacheScope;
use vmate_domain::foundations::docs::{
    Doc, DocReconcile, DocSort, FolderFile, PendingDownload, StoredSavedFile,
};
use vmate_domain::gmail::{GmailAccount, GmailClient, GmailError};
use vmate_domain::guides::{GuideError, GuidePage, UpdatesGuide};
use vmate_domain::now::{AssistantAsk, Now, NowTab, OutingUpdate};
use vmate_domain::pages::mess_menu::{MessPreview, MessTable, MessToday};
use vmate_domain::policy::inspector_runs::KOTLIN_MARK;
use vmate_domain::policy::problem::CoreError;
use vmate_domain::policy::sync_health::{PauseReason, SyncHealth};

use crate::{
    Core, android_log, catch_async_default, catch_async_or, catch_async_result,
    catch_async_result_with, catch_async_unit, debuggable, dir_is_usable, require_debuggable,
};

/// Mutations on the Docs index and pending DownloadManager bookkeeping.
#[derive(Debug, Clone, PartialEq)]
#[boltffi::data]
pub enum DocAction {
    SetSort {
        sort: DocSort,
    },
    Add {
        doc: Doc,
    },
    Rename {
        id: String,
        name: String,
    },
    SetMessMenu {
        id: String,
        on: bool,
    },
    UseMessMenu {
        doc_id: String,
        tables: Option<Vec<MessTable>>,
        sheet: Option<String>,
    },
    Opened {
        id: String,
        now_ms: i64,
    },
    SaveView {
        id: String,
        page: i32,
        zoom: f64,
    },
    Remove {
        id: String,
    },
    Remap {
        moves: HashMap<String, String>,
    },
    DownloadStarted {
        id: i64,
        source: String,
        name: String,
    },
    DownloadFinished {
        id: i64,
    },
}

/// Mutations on saved-files bookkeeping (`docs/downloads.json`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[boltffi::data]
pub enum DownloadAction {
    Saved {
        name: String,
        uri: String,
        mime: String,
    },
    Moved {
        old_uri: String,
        new_uri: String,
    },
    Forget {
        uri: String,
    },
}

/// Developer actions from Settings -> Developer and debug broadcasts.
/// Debuggable-only: the core refuses every variant in a non-debuggable
/// (release) build (`dev::require_debuggable` in vmate-core), so exporting
/// this enum in release does not expose cookie export, set-credentials or
/// the clears to a release caller. `Debug` is manual: it hides the
/// `SetAccount` password and the `SetForwardingServer` URL (which could
/// embed credentials), mirroring [`DevOutcome`]. `CookieEditorJson` carries
/// no payload; the cookie JSON itself only appears in `DevOutcome::Text`.
#[derive(Clone, PartialEq, Eq)]
#[boltffi::data]
pub enum DevAction {
    ClearSession,
    SetAccount { username: String, password: String },
    ClearCache { scope: CacheScope },
    ResetSemester,
    ClearAttendance,
    DropLatestHistory,
    SimulateChanges,
    CookieEditorJson,
    SetForwardingServer { url: Option<String> },
}

impl std::fmt::Debug for DevAction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ClearSession => f.write_str("ClearSession"),
            Self::SetAccount { username, .. } => f
                .debug_struct("SetAccount")
                .field("username", username)
                .field("password", &"[REDACTED]")
                .finish(),
            Self::ClearCache { scope } => {
                f.debug_struct("ClearCache").field("scope", scope).finish()
            }
            Self::ResetSemester => f.write_str("ResetSemester"),
            Self::ClearAttendance => f.write_str("ClearAttendance"),
            Self::DropLatestHistory => f.write_str("DropLatestHistory"),
            Self::SimulateChanges => f.write_str("SimulateChanges"),
            Self::CookieEditorJson => f.write_str("CookieEditorJson"),
            Self::SetForwardingServer { url } => f
                .debug_struct("SetForwardingServer")
                .field("url", &url.as_ref().map(|_| "[REDACTED]"))
                .finish(),
        }
    }
}

/// Result of [`Core::dev_action`]. `Debug` hides `Text`: it carries the
/// cookie-editor JSON, cookie values included.
#[derive(Clone, PartialEq, Eq)]
#[boltffi::data]
pub enum DevOutcome {
    Done,
    Flag { value: bool },
    Count { value: u32 },
    Text { value: Option<String> },
}

impl std::fmt::Debug for DevOutcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Done => f.write_str("Done"),
            Self::Flag { value } => f.debug_struct("Flag").field("value", value).finish(),
            Self::Count { value } => f.debug_struct("Count").field("value", value).finish(),
            Self::Text { value } => f
                .debug_struct("Text")
                .field("value", &value.as_ref().map(|_| "[REDACTED]"))
                .finish(),
        }
    }
}

#[boltffi::export]
impl Core {
    // --- Sync, Activity, Freshness & Store ---

    pub fn cancel_fetches(&self, flow: String) {
        self.0.cancel_fetches(flow);
    }

    pub fn track_start(&self, flow: String, label: String) -> u64 {
        self.0.track_start(flow, label)
    }

    pub fn track_end(&self, flow: String, id: u64, how: TrackEnd) {
        self.0.track_end(flow, id, how);
    }

    pub async fn timetable_calendar_if_old(&self, semester: String) -> bool {
        catch_async_default(self.0.clone().timetable_calendar_if_old(semester)).await
    }

    pub async fn timetable_exams_if_exam_today(&self, semester: String) -> bool {
        catch_async_default(self.0.clone().timetable_exams_if_exam_today(semester)).await
    }

    pub async fn sync(
        &self,
        flow: String,
        kind: SyncKind,
        page_timeout_ms: Option<u64>,
    ) -> SyncResult {
        catch_async_or(self.0.clone().sync(flow, kind, page_timeout_ms), |_| {
            SyncResult {
                outcome: SyncOutcome::Failed,
                fetched: 0,
                failed: 0,
            }
        })
        .await
    }

    pub async fn histories_refresh(
        &self,
        flow: String,
        src: String,
        semester: Option<String>,
        keys: Vec<String>,
    ) -> Vec<String> {
        catch_async_default(self.0.clone().histories_refresh(flow, src, semester, keys)).await
    }

    pub fn sync_health(&self) -> SyncHealth {
        self.0.sync_health()
    }

    pub fn set_sync_health(&self, flow: String, health: SyncHealth) -> SyncHealth {
        self.0.set_sync_health(flow, health)
    }

    pub fn pause_sync_if_blocked(&self, flow: String) -> Option<PauseReason> {
        self.0.pause_sync_if_blocked(flow)
    }

    pub fn enforce_store_cap(&self, flow: String) {
        self.0.enforce_store_cap(flow);
    }

    // --- Now & Assistant ---

    pub fn now(&self, flow: String, at_ms: i64) -> Now {
        self.0.now(flow, at_ms)
    }

    pub fn now_tab(&self, flow: String, at_ms: i64) -> NowTab {
        self.0.now_tab(flow, at_ms)
    }

    pub fn outing_updates(&self, flow: String) -> Vec<OutingUpdate> {
        self.0.outing_updates(flow)
    }

    pub fn assistant(&self, flow: String, ask: AssistantAsk) -> String {
        self.0.assistant(flow, ask)
    }

    // --- Docs, Downloads & Mess Menu ---

    pub fn docs_sort(&self, flow: String) -> DocSort {
        self.0.docs_sort(flow)
    }

    /// Applies a Docs index mutation. `Err` (a thrown `CoreError` in Kotlin) means the
    /// index was not persisted and in-memory state is unchanged, so the caller must not
    /// delete the file the index still points at (`Add` replacing a doc, `Remove`).
    /// `DownloadStarted`/`DownloadFinished` are best-effort pending-download bookkeeping
    /// with no file deletion gated on them, and always return `Ok`.
    pub fn doc_action(&self, flow: String, action: DocAction) -> Result<(), CoreError> {
        match action {
            DocAction::SetSort { sort } => self.0.docs_sort_set(flow, sort),
            DocAction::Add { doc } => self.0.doc_add(flow, doc).map(|_| ()),
            DocAction::Rename { id, name } => self.0.doc_rename(flow, id, name).map(|_| ()),
            DocAction::SetMessMenu { id, on } => self.0.doc_set_mess_menu(flow, id, on).map(|_| ()),
            DocAction::UseMessMenu {
                doc_id,
                tables,
                sheet,
            } => self
                .0
                .mess_menu_use(flow, doc_id, tables, sheet)
                .map(|_| ()),
            DocAction::Opened { id, now_ms } => self.0.doc_opened(flow, id, now_ms).map(|_| ()),
            DocAction::SaveView { id, page, zoom } => {
                self.0.doc_save_view(flow, id, page, zoom).map(|_| ())
            }
            DocAction::Remove { id } => self.0.doc_remove(flow, id).map(|_| ()),
            DocAction::Remap { moves } => self.0.docs_remap(flow, moves).map(|_| ()),
            DocAction::DownloadStarted { id, source, name } => {
                self.0.docs_download_started(flow, id, source, name);
                Ok(())
            }
            DocAction::DownloadFinished { id } => {
                self.0.docs_download_finished(flow, id);
                Ok(())
            }
        }
    }

    pub fn docs_reconcile(
        &self,
        flow: String,
        files: Vec<FolderFile>,
        now_ms: i64,
    ) -> DocReconcile {
        self.0.docs_reconcile(flow, files, now_ms)
    }

    pub fn docs_downloads_pending(&self, flow: String) -> Vec<PendingDownload> {
        self.0.docs_downloads_pending(flow)
    }

    /// Applies a saved-files bookkeeping mutation. `Err` (a thrown `CoreError` in Kotlin)
    /// means `downloads.json` was not persisted and in-memory state is unchanged, so the
    /// caller must not proceed as if it landed: `Saved`'s file is untracked, `Moved`'s
    /// entry still points at the old URI (keep that file), `Forget`'s entry is still
    /// tracked (do not delete its file yet).
    pub fn download_action(&self, flow: String, action: DownloadAction) -> Result<(), CoreError> {
        match action {
            DownloadAction::Saved { name, uri, mime } => {
                self.0.downloads_saved(flow, name, uri, mime)
            }
            DownloadAction::Moved { old_uri, new_uri } => {
                self.0.downloads_moved(flow, old_uri, new_uri)
            }
            DownloadAction::Forget { uri } => self.0.downloads_forget(flow, uri),
        }
    }

    pub fn downloads_saved_list(&self, flow: String) -> Vec<StoredSavedFile> {
        self.0.downloads_saved_list(flow)
    }

    pub fn preview_mess_menu(
        &self,
        flow: String,
        tables: Option<Vec<MessTable>>,
        file_name: String,
        now_ms: i64,
    ) -> MessPreview {
        self.0.preview_mess_menu(flow, tables, file_name, now_ms)
    }

    pub fn mess_today(&self, flow: String, at_ms: i64) -> MessToday {
        self.0.mess_today(flow, at_ms)
    }

    pub fn mess_snooze(&self, flow: String, at_ms: i64) {
        self.0.mess_snooze(flow, at_ms);
    }

    // --- Guides ---

    pub fn cached_updates_guide(&self, code: i64) -> Option<UpdatesGuide> {
        self.0.cached_updates_guide(code)
    }

    pub async fn fetch_updates_guide(
        &self,
        flow: String,
        code: i64,
    ) -> Result<UpdatesGuide, GuideError> {
        catch_async_result_with(self.0.fetch_updates_guide(flow, code), |_| {
            GuideError::Unreachable
        })
        .await
    }

    pub fn cached_forwarding_guide(&self, sender: String, step: i32) -> Option<Vec<GuidePage>> {
        self.0.cached_forwarding_guide(sender, step)
    }

    pub async fn fetch_forwarding_guide(
        &self,
        flow: String,
        sender: String,
        step: i32,
    ) -> Result<Vec<GuidePage>, GuideError> {
        catch_async_result_with(self.0.fetch_forwarding_guide(flow, sender, step), |_| {
            GuideError::Unreachable
        })
        .await
    }

    pub fn cached_guide_image(&self, path: String) -> Option<String> {
        self.0.cached_guide_image(path)
    }

    pub async fn fetch_guide_image(
        &self,
        flow: String,
        path: String,
    ) -> Result<String, GuideError> {
        catch_async_result_with(self.0.fetch_guide_image(flow, path), |_| {
            GuideError::Unreachable
        })
        .await
    }

    // --- Gmail ---

    pub async fn gmail_connect(
        &self,
        flow: String,
        client: GmailClient,
        regno: String,
    ) -> Result<GmailAccount, GmailError> {
        catch_async_result_with(self.0.gmail_connect(flow, client, regno), |reason| {
            GmailError::BadState { reason }
        })
        .await
    }

    pub async fn gmail_disconnect(&self, flow: String) {
        catch_async_unit(self.0.gmail_disconnect(flow)).await;
    }

    pub async fn gmail_set_delete_after_reading(
        &self,
        flow: String,
        on: bool,
    ) -> Option<GmailAccount> {
        catch_async_default(self.0.gmail_set_delete_after_reading(flow, on)).await
    }

    // --- Developer Tools ---

    pub fn dev_forwarding_server(&self, flow: String) -> String {
        if !debuggable() {
            return String::new();
        }
        self.0.dev_forwarding_server(flow)
    }

    pub async fn dev_action(
        &self,
        flow: String,
        action: DevAction,
    ) -> Result<DevOutcome, CoreError> {
        // Bindings-side gate first; the core re-checks its own flag on every
        // variant, so a release core is refused even if this flag were set.
        require_debuggable()?;
        catch_async_result(async move {
            match action {
                DevAction::ClearSession => {
                    self.0.dev_clear_session(flow).await?;
                    Ok(DevOutcome::Done)
                }
                DevAction::SetAccount { username, password } => {
                    self.0.dev_set_account(flow, username, password).await?;
                    Ok(DevOutcome::Done)
                }
                DevAction::ClearCache { scope } => {
                    self.0.dev_clear_cache(flow, scope)?;
                    Ok(DevOutcome::Done)
                }
                DevAction::ResetSemester => {
                    self.0.dev_reset_semester(flow)?;
                    Ok(DevOutcome::Done)
                }
                DevAction::ClearAttendance => Ok(DevOutcome::Flag {
                    value: self.0.dev_clear_attendance(flow)?,
                }),
                DevAction::DropLatestHistory => Ok(DevOutcome::Count {
                    value: self.0.dev_drop_latest_history(flow)?,
                }),
                DevAction::SimulateChanges => Ok(DevOutcome::Count {
                    value: self.0.dev_simulate_changes(flow)?,
                }),
                DevAction::CookieEditorJson => Ok(DevOutcome::Text {
                    value: self.0.dev_cookie_editor_json(flow).await?,
                }),
                DevAction::SetForwardingServer { url } => {
                    self.0.dev_set_forwarding_server(flow, url)?;
                    Ok(DevOutcome::Done)
                }
            }
        })
        .await
    }
}

// --- Exported free functions ---

#[boltffi::export]
pub fn obs_init(data_dir: String) {
    // A blank dir would latch the log file under the working directory and
    // make the later, real init a no-op; refuse it so that call can land.
    if !dir_is_usable(&data_dir) {
        return;
    }
    android_log::ensure_sink();
    vmate_core::obs::obs_init(data_dir);
}

#[boltffi::export]
pub fn log_event(
    level: String,
    src: String,
    flow: Option<String>,
    msg: String,
    mut fields: HashMap<String, String>,
) {
    android_log::ensure_sink();
    // The one door Kotlin's lines come through: Rust's own `log_event` calls stay unmarked.
    let (key, value) = KOTLIN_MARK;
    fields.insert(key.into(), value.into());
    vmate_core::log_event(level, src, flow, msg, fields);
}

#[boltffi::export]
pub fn activity_save(cache_dir: String, since: i64) {
    if !dir_is_usable(&cache_dir) {
        return;
    }
    vmate_core::activity_save(cache_dir, since);
}

#[boltffi::export]
pub fn gmail_parse_client(bytes: Vec<u8>) -> Result<GmailClient, GmailError> {
    vmate_core::gmail_parse_client(bytes)
}

#[boltffi::export]
pub fn otp_lifetime_secs() -> u32 {
    vmate_core::otp_lifetime_secs()
}

#[boltffi::export]
pub fn otp_code_is_valid(code: String) -> bool {
    vmate_core::otp_code_is_valid(code)
}

#[boltffi::export]
pub fn otp_code_max_len() -> u32 {
    vmate_core::otp_code_max_len()
}

#[boltffi::export]
pub fn otp_clipboard_candidate(raw: String) -> Option<String> {
    vmate_core::otp_clipboard_candidate(raw)
}

#[boltffi::export]
pub fn attendance_threshold() -> i32 {
    vtop_analytics::records::THRESHOLD
}

#[boltffi::export]
pub fn biometric_backoff_secs() -> u64 {
    vmate_core::biometric_backoff_secs()
}

#[boltffi::export]
pub fn default_server() -> String {
    vmate_core::default_server()
}

#[boltffi::export]
pub fn pair_code(text: String) -> Option<String> {
    vmate_core::pair_code(text)
}

#[boltffi::export]
pub fn vtop_intermediate_ca() -> String {
    vmate_core::vtop_intermediate_ca()
}

#[cfg(test)]
mod tests {
    use super::DevAction;

    #[test]
    fn dev_action_debug_redacts_password() {
        let action = DevAction::SetAccount {
            username: "25BCE0000".into(),
            password: "hunter2-secret".into(),
        };
        let debug = format!("{action:?}");
        assert!(
            !debug.contains("hunter2-secret"),
            "password leaked: {debug}"
        );
        assert!(debug.contains("[REDACTED]"), "no redaction marker: {debug}");
        assert!(debug.contains("25BCE0000"), "username lost: {debug}");
    }

    #[test]
    fn dev_action_debug_redacts_forwarding_url() {
        let action = DevAction::SetForwardingServer {
            url: Some("https://user:token-secret@example.com".into()),
        };
        let debug = format!("{action:?}");
        assert!(!debug.contains("token-secret"), "url leaked: {debug}");
        assert!(debug.contains("[REDACTED]"), "no redaction marker: {debug}");
    }
}
