//! Settings → Developer: put the app in odd states on purpose and tune the
//! client (Session, Saved data, and tunables). Never logs cookies or CAs.
//!
//! Every `dev_*` entry point is debuggable-only, enforced here in the core
//! ([`require_debuggable`]) rather than only by the Kotlin `DeveloperGate`:
//! the developer module still ships in release (it also houses the
//! user-facing Activity/Sync-history screens), so the FFI surface must fail
//! closed in a non-debuggable build no matter which caller reaches it.

use std::io::ErrorKind;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;

use serde_json::json;
use tracing::{info, warn};

use crate::pages::exams::EXAMS;
use crate::pages::marks::MARKS;

use page_client::ErpConfig;
use page_client::types::{
    AttendanceData, ExamScheduleData, FullAttendanceData, MarksData, PersistedErpSession,
    TimetableData,
};

use crate::remote::edge;
use crate::{
    ATTENDANCE, ATTENDANCE_DETAIL, Account, Core, PAGES, SELECTED, SESSION, Session, Shared,
    TIMETABLE, traced, traced_sync,
};
use erp_analytics::records;
use mmate_domain::dev::CacheScope;
use mmate_domain::foundations::secret::SecretString;
use mmate_domain::policy::problem::CoreError;

/// Cookie-Editor domain for exported ERP cookies.
pub(crate) const COOKIE_DOMAIN: &str = page_client::ERP_HOST;

/// Whether the app said it is debuggable; false without a platform (host tests).
pub(crate) fn debuggable(shared: &Shared) -> bool {
    shared.dev.as_ref().is_some_and(|c| c.debuggable)
}

/// The gate every developer entry point runs first: cookie export,
/// set-credentials, session/cache clears and the rest of [`Core`]'s `dev_*`
/// surface are refused in a non-debuggable (release) build, even if a
/// release caller reaches the FFI export directly.
pub(crate) fn require_debuggable(shared: &Shared) -> Result<(), CoreError> {
    if debuggable(shared) {
        Ok(())
    } else {
        Err(CoreError::Other {
            reason: "Developer tools are only available in debuggable builds.".to_string(),
        })
    }
}

/// The gate for developer actions that touch the saved account/session,
/// the cached pages on disk, or the forwarding-server file: demo preview
/// promises the real student's credentials and files stay untouched (100%
/// RAM), and these actions bypass the preview's RAM file overlay
/// (`dev_set_account` writes `account.json`, `dev_clear_session` removes
/// `session.json`, `dev_clear_cache` deletes the real pages folder), so
/// they refuse during a preview instead of breaking that promise. The
/// RAM-only manipulations (clear attendance, drop history, simulate
/// changes, reset semester) stay available on the demo data.
fn require_not_demo_preview(core: &Core) -> Result<(), CoreError> {
    if core.is_demo_preview() {
        Err(CoreError::Other {
            reason:
                "Exit the demo preview first: developer tools can't change saved data during it."
                    .to_string(),
        })
    } else {
        Ok(())
    }
}

/// The client config every new ERP client gets.
pub(crate) fn erp_config(shared: &Shared) -> ErpConfig {
    let mut erp = ErpConfig::default();
    let timeout = shared.dev.as_ref().map(|c| c.request_timeout_s);
    if let Some(seconds) = timeout.filter(|s| *s > 0) {
        // The platform tunables are clamped, but this config crosses the
        // FFI: an absurd value must not hang every request for years.
        erp.request_timeout = Duration::from_secs(u64::from(seconds.min(600)));
    }
    erp
}

/// One ERP hop's timeout in milliseconds, for the `erp-client` transport:
/// the same Developer tunable [`erp_config`] applies to the legacy client
/// (30 s default, clamped), so both stacks wait alike.
pub(crate) fn erp_request_timeout_ms(shared: &Shared) -> u32 {
    let millis = erp_config(shared).request_timeout.as_millis();
    u32::try_from(millis).unwrap_or(u32::MAX).max(1)
}

/// Whether `saved` may be restored under the session-reuse limit.
pub(crate) fn reusable(shared: &Shared, saved: &PersistedErpSession) -> bool {
    let minutes = shared.dev.as_ref().map_or(0, |c| c.session_reuse_minutes);
    let now_ms = u64::try_from(shared.runtime.clock().now_ms()).unwrap_or(0);
    let ok = within(saved.saved_at_epoch_ms, now_ms, minutes);
    if !ok {
        info!(
            minutes,
            "saved session older than the reuse limit, not restored"
        );
    }
    ok
}

fn within(saved_at_ms: u64, now_ms: u64, minutes: u32) -> bool {
    // A saved-at in the future (clock moved backwards, tampered session
    // file) is not "just saved": saturating subtraction would call it
    // reusable until real time caught up plus the whole limit.
    minutes == 0 || (saved_at_ms <= now_ms && now_ms - saved_at_ms <= u64::from(minutes) * 60_000)
}

impl Core {
    /// Drops the ERP session (`session.json` and the cookies, the web view's too) but keeps
    /// the account: the next fetch signs in again with the saved password. A pending OTP prompt
    /// goes too. Debuggable-only, and on `Shared::session_turn` like every other
    /// session transition: the restart activates fresh cookies in place, and a
    /// sign-out interleaving there would leave them active signed-out. The gate runs
    /// before the turn so a release caller never queues on it.
    pub async fn dev_clear_session(&self, flow: String) -> Result<(), CoreError> {
        require_debuggable(&self.shared)?;
        let _turn = self.shared.session_turn.lock().await;
        // Inside the turn, so entering/exiting the preview (also on the
        // turn) cannot interleave between this check and the disk writes.
        require_not_demo_preview(self)?;
        let cancel_flow = flow.clone();
        traced("dev_clear_session", &flow, async {
            let slot = self.current()?;
            // Close any OTP prompt first: `restart` alone leaves it open
            // (`Session::restart` keeps the prompt for a following sign-in),
            // and this entry point promises the pending prompt goes too.
            #[expect(
                clippy::let_underscore_must_use,
                reason = "nothing pending is fine; the restart below still runs"
            )]
            let _ = self.cancel_otp_in_turn(cancel_flow).await;
            let mut session = slot.write().await;
            session.restart(&self.shared)?;
            // Checked: a session file that survives would resurrect the
            // dropped cookies on the next restart, so success must mean
            // it is gone, not merely that removal was attempted.
            remove_file_checked(self, SESSION)?;
            info!("session dropped; the next fetch signs in again");
            Ok(())
        })
        .await
    }

    /// Replaces the saved username and password in place, without asking ERP (Developer → Set
    /// credentials without checking), and clears `rejected` so the next re-login tries them.
    /// Everything else stays: the session's cookies and reg no, the semester, every cached page.
    /// With no account yet, one is made with just these. Debuggable-only, and on
    /// `Shared::session_turn` like every other session transition: it activates the
    /// fresh client's cookies and installs/swaps the session, and a sign-out landing
    /// between those steps would leave the new account's cookies active signed-out
    /// (or the swap resurrecting a signed-out account). The gate runs before the
    /// turn so a release caller never queues on it.
    pub async fn dev_set_account(
        &self,
        flow: String,
        username: String,
        password: String,
    ) -> Result<(), CoreError> {
        require_debuggable(&self.shared)?;
        let _turn = self.shared.session_turn.lock().await;
        // Inside the turn, so entering/exiting the preview (also on the
        // turn) cannot interleave between this check and the disk writes.
        require_not_demo_preview(self)?;
        let cancel_flow = flow.clone();
        traced("dev_set_account", &flow, async {
            let mut account = Account {
                username: username.trim().to_uppercase(),
                password: SecretString::from(password),
                registration_number: None,
            };
            // Keep the known registration number when updating credentials for the same student,
            // so server identity checks don't lose it before the next ERP page fetch.
            if let Some(saved) = self
                .read_account()
                .filter(|saved| saved.username.eq_ignore_ascii_case(&account.username))
            {
                account.registration_number = saved.registration_number;
            }
            let fresh = Session::new(account.clone(), &self.shared)?;
            // A pending OTP challenge belongs to the old credentials/client:
            // swapping under it would let a code mailed for the old account
            // complete into the new one, and the prompt would stay open.
            // After validation, so a rejected swap cancels nothing.
            #[expect(
                clippy::let_underscore_must_use,
                reason = "nothing pending, or no account yet, is fine: the swap proceeds"
            )]
            let _ = self.cancel_otp_in_turn(cancel_flow).await;
            match self.current() {
                Ok(slot) => {
                    let mut session = slot.write().await;
                    // The session moves to a client holding the new credentials; cookies in
                    // the shared store stay there.
                    #[expect(
                        clippy::disallowed_methods,
                        reason = "moves to the new local client; nothing leaves the phone"
                    )]
                    let mut saved = session.client.export_persisted_session(0);
                    if session.cookies.is_shared() {
                        saved.cookies = None;
                    }
                    // Only the credentials change, under any username:
                    // the cookies (and CSRF/regno) carry to the new
                    // client, so the snapshot is relabelled to it —
                    // restore otherwise refuses another username's
                    // session and the carried cookies silently vanish.
                    // (That refusal stays for a saved session found on
                    // disk; this one is the live session's own export,
                    // moved on purpose, in a debuggable build only.)
                    saved.username = account.username.clone();
                    // In-place swap on the same slot: bump the epoch before the
                    // fresh cookies activate, so a synchronous `current()` restore
                    // still waiting to activate cannot land over them afterwards.
                    self.shared.session_epoch.fetch_add(1, Ordering::Release);
                    self.restore(&fresh, Some(saved));
                    (session.client, session.cookies) = (fresh.client, fresh.cookies);
                    session.account = account.clone();
                    self.rename_student(&slot, &account.username);
                    // Rejected and OTP-pending both belonged to the old
                    // credentials; the next re-login tries the new ones.
                    session.phase = crate::SessionPhase::Active;
                }
                Err(_) => {
                    // As above: the saved session's cookies carry to
                    // the account just made, whatever name it had.
                    let saved = self.read::<PersistedErpSession>(SESSION).map(|mut saved| {
                        saved.username = account.username.clone();
                        saved
                    });
                    self.restore(&fresh, saved);
                    self.install(fresh);
                }
            }
            self.write_account(&account, false);
            info!("credentials replaced without signing in");
            Ok(())
        })
        .await
    }

    /// Removes cached pages (see [`CacheScope`]); the account, session, semester list and pick
    /// stay, so open pages fetch again.
    pub fn dev_clear_cache(&self, flow: String, scope: CacheScope) -> Result<(), CoreError> {
        traced_sync("dev_clear_cache", &flow, || {
            require_debuggable(&self.shared)?;
            require_not_demo_preview(self)?;
            match scope {
                CacheScope::All => {
                    self.forget(&[]);
                    // `forget` is fire-and-forget: verify the pages are
                    // actually gone instead of reporting a clear that a
                    // failed recursive delete never landed.
                    remove_dir(&self.shared.fs, &self.at(PAGES))?;
                }
                CacheScope::Semester => {
                    let Some(semester) = self.selected_semester() else {
                        info!("no semester picked: nothing to clear");
                        return Ok(());
                    };
                    // The pick comes from the server's semester list: an id
                    // like `../../x` must never aim a recursive delete
                    // outside the pages folder.
                    let Some(folder) = semester_folder(self, &semester) else {
                        warn!("semester id is not a plain folder name; nothing cleared");
                        return Ok(());
                    };
                    remove_dir(&self.shared.fs, &folder)?;
                    self.shared.decoded.forget(&folder);
                }
            }
            info!(?scope, "cache cleared");
            Ok(())
        })
    }

    /// Forgets the semester pick (pages stay cached per semester): the app asks for one again.
    pub fn dev_reset_semester(&self, flow: String) -> Result<(), CoreError> {
        let result = traced_sync("dev_reset_semester", &flow, || {
            require_debuggable(&self.shared)?;
            if self.is_demo_preview() {
                // The pick lives in RAM here; the checked disk removal
                // below would delete the real student's pick file.
                self.remove_file(SELECTED);
                if self.demo_preview_read(SELECTED) != Some(None) {
                    return Err(CoreError::Other {
                        reason: "semester pick was not forgotten".to_string(),
                    });
                }
            } else {
                remove_file_checked(self, SELECTED)?;
            }
            info!("semester pick forgotten");
            Ok(())
        });
        if result.is_ok() {
            // The shell/phase must follow the forgotten pick (Ready ->
            // PickingSemester), or the app sits in the shell with no
            // semester and every page path resolves to nothing. Reading
            // the cache back also tells the truth if the removal failed.
            self.semester_read_cache(flow);
        }
        result
    }

    /// Saves the selected semester's attendance with no courses, as before ERP posts any; a
    /// refresh restores it. False when none is saved.
    pub fn dev_clear_attendance(&self, flow: String) -> Result<bool, CoreError> {
        traced_sync("dev_clear_attendance", &flow, || {
            require_debuggable(&self.shared)?;
            let Some(path) = self.page_path(ATTENDANCE) else {
                return Ok(false);
            };
            let Some(mut data) = self.read_kept::<AttendanceData>(&path) else {
                return Ok(false);
            };
            data.records.clear();
            // Plain: a developer manipulation is not a real change, so it
            // must not land in the change inbox/notifications (as
            // `dev_simulate_changes` already ensures), and a failed write
            // must not report success.
            self.try_write_plain(&path, &data)?;
            info!("attendance cleared");
            Ok(true)
        })
    }

    /// Removes the newest class from every saved course history of the selected semester, so
    /// it disagrees with the summary; a refresh restores it. Returns how many histories changed.
    pub fn dev_drop_latest_history(&self, flow: String) -> Result<u32, CoreError> {
        traced_sync("dev_drop_latest_history", &flow, || {
            require_debuggable(&self.shared)?;
            let Some(dir) = self.page_path(ATTENDANCE_DETAIL) else {
                return Ok(0);
            };
            // In demo preview the histories live in RAM: listing the folder
            // on disk enumerated the real student's files (and missed the
            // demo's), even though the reads/writes below route to RAM.
            let files = match self.demo_preview_files(&dir) {
                Some(files) => files,
                None => self
                    .shared
                    .fs
                    .list_dir(&self.at(&dir))
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|entry| !entry.is_dir)
                    .map(|entry| format!("{dir}/{}", entry.name.to_string_lossy()))
                    .collect(),
            };
            let mut dropped = 0;
            for file in files {
                let Some(mut data) = self.read_kept::<FullAttendanceData>(&file) else {
                    continue;
                };
                if drop_latest(&mut data) {
                    match self.try_write_plain(&file, &data) {
                        Ok(()) => dropped += 1,
                        Err(error) => warn!(%error, "history not trimmed"),
                    }
                }
            }
            info!(dropped, "latest history entries dropped");
            Ok(dropped)
        })
    }

    /// Rolls the selected semester's saved pages back by one change each, without recording
    /// it, so the next fetch finds real differences for the change inbox and its
    /// notifications: a course's last class unposted (attendance), its newest score blanked
    /// (marks), one slot removed (timetable), one exam removed (exams). Returns how many pages
    /// changed; a refresh restores them all.
    pub fn dev_simulate_changes(&self, flow: String) -> Result<u32, CoreError> {
        traced_sync("dev_simulate_changes", &flow, || {
            require_debuggable(&self.shared)?;
            let mut changed = 0;
            if let Some(path) = self.page_path(ATTENDANCE)
                && let Some(mut data) = self.read_kept::<AttendanceData>(&path)
                && let Some(record) = data.records.iter_mut().find(|r| {
                    r.classes_attended.parse::<u32>().is_ok_and(|a| a > 0)
                        && r.total_classes.parse::<u32>().is_ok_and(|t| t > 1)
                })
            {
                // u64: the cached counts are server/tamper-supplied strings,
                // and `attended * 100` in u32 panics (debug) or wraps
                // (release) for a count past ~42.9M.
                let attended = u64::from(record.classes_attended.parse::<u32>().unwrap_or(1)) - 1;
                let total = u64::from(record.total_classes.parse::<u32>().unwrap_or(2)) - 1;
                record.classes_attended = attended.to_string();
                record.total_classes = total.to_string();
                record.attendance_percentage =
                    ((attended * 100).div_ceil(total)).min(100).to_string();
                if self.try_write_plain(&path, &data).is_ok() {
                    changed += 1;
                }
            }
            if let Some(path) = self.page_path(MARKS)
                && let Some(mut data) = self.read_kept::<MarksData>(&path)
                && let Some(mark) = data
                    .records
                    .iter_mut()
                    .flat_map(|r| r.marks.iter_mut())
                    .rfind(|m| !m.scoredmark.trim().is_empty())
            {
                mark.scoredmark.clear();
                mark.weightagemark.clear();
                if self.try_write_plain(&path, &data).is_ok() {
                    changed += 1;
                }
            }
            if let Some(path) = self.page_path(TIMETABLE)
                && let Some(mut data) = self.read_kept::<TimetableData>(&path)
                && !data.slots.is_empty()
            {
                data.slots.remove(0);
                if self.try_write_plain(&path, &data).is_ok() {
                    changed += 1;
                }
            }
            if let Some(path) = self.page_path(EXAMS)
                && let Some(mut data) = self.read_kept::<ExamScheduleData>(&path)
                && let Some(exam) = data.exams.iter_mut().find(|e| !e.records.is_empty())
            {
                exam.records.remove(0);
                if self.try_write_plain(&path, &data).is_ok() {
                    changed += 1;
                }
            }
            info!(changed, "pages rolled back for the change inbox");
            Ok(changed)
        })
    }

    /// The client's ERP cookies as Cookie-Editor JSON for a browser; None without cookies.
    /// Only how many is logged.
    pub async fn dev_cookie_editor_json(&self, flow: String) -> Result<Option<String>, CoreError> {
        traced("dev_cookie_editor_json", &flow, async {
            require_debuggable(&self.shared)?;
            let slot = self.current()?;
            #[expect(
                clippy::disallowed_methods,
                reason = "returned to Developer for the student to copy; Rust sends it nowhere"
            )]
            let header = slot.read().await.client.cookie_header().unwrap_or_default();
            let cookies = cookie_editor(&header);
            info!(cookies = cookies.len(), "cookies for cookie-editor");
            Ok((!cookies.is_empty()).then(|| {
                serde_json::to_string_pretty(&cookies).unwrap_or_else(|_| "[]".to_string())
            }))
        })
        .await
    }

    /// The edge new mail-forwarding addresses are made on (`forwarding_server`, else the
    /// default).
    pub fn dev_forwarding_server(&self, flow: String) -> String {
        traced_sync("dev_forwarding_server", &flow, || {
            require_debuggable(&self.shared)?;
            Ok(self.forwarding_server())
        })
        .unwrap_or_default()
    }

    /// Points new forwarding setups at `url` (e.g. `http://127.0.0.1:8787`); None or blank
    /// goes back to the default. An existing address keeps its server.
    pub fn dev_set_forwarding_server(
        &self,
        flow: String,
        url: Option<String>,
    ) -> Result<(), CoreError> {
        traced_sync("dev_set_forwarding_server", &flow, || {
            require_debuggable(&self.shared)?;
            require_not_demo_preview(self)?;
            // Local-only build (RED-TEAM-2 P0-2): no server URL can be set;
            // clearing also drops any override an older build saved.
            #[cfg(not(feature = "remote-server"))]
            {
                self.remove_file(edge::SERVER_FILE);
                return match url.as_deref().map(str::trim).filter(|url| !url.is_empty()) {
                    Some(_) => Err(CoreError::Other {
                        reason: "Servers aren't available in this build.".to_string(),
                    }),
                    None => Ok(()),
                };
            }
            #[cfg(feature = "remote-server")]
            return {
                match url
                    .as_deref()
                    .map(|url| url.trim().trim_end_matches('/'))
                    .filter(|url| !url.is_empty())
                {
                    Some(url) => {
                        let loopback = is_loopback_url(url);
                        let allow_http = debuggable(&self.shared) || loopback;
                        if !url.starts_with("https://")
                            && !(allow_http && url.starts_with("http://"))
                        {
                            return Err(CoreError::Other {
                                reason: if allow_http {
                                    "Server URL must start with http:// or https://.".to_string()
                                } else {
                                    "Server URL must start with https://.".to_string()
                                },
                            });
                        }
                        if !valid_server_url(url) {
                            return Err(CoreError::Other {
                                reason: "Server URL must be scheme://host with no spaces, credentials, or line breaks."
                                    .to_string(),
                            });
                        }
                        let line = format!("{url}\n");
                        self.shared
                            .fs
                            .write_atomic(&self.at(edge::SERVER_FILE), line.as_bytes())?;
                        // Never log the URL itself: a pasted one can carry
                        // credentials or a token in its path.
                        info!("forwarding server set");
                    }
                    None => {
                        self.remove_file(edge::SERVER_FILE);
                        info!("forwarding server back to the default");
                    }
                }
                self.on_server_changed();
                self.push_forwarding();
                Ok(())
            };
            #[allow(unreachable_code, reason = "one cfg branch above always returns")]
            Ok(())
        })
    }
}

impl Core {
    /// `file`'s path under the selected semester's pages.
    fn page_path(&self, file: &str) -> Option<String> {
        let semester = self.selected_semester()?;
        plain_folder_name(&semester).then(|| format!("{PAGES}/{semester}/{file}"))
    }
}

/// Removes the newest class (by its date; the first of a day's when tied) from `data`.
fn drop_latest(data: &mut FullAttendanceData) -> bool {
    let latest = data
        .records
        .iter()
        .enumerate()
        .filter_map(|(index, record)| Some((records::history_day(&record.date)?, index)))
        .max_by_key(|&(day, index)| (day, std::cmp::Reverse(index)));
    latest
        .map(|(_, index)| data.records.remove(index))
        .is_some()
}

/// A `Cookie` header formatted as Cookie-Editor's import list.
fn cookie_editor(header: &str) -> Vec<serde_json::Value> {
    header
        .split(';')
        .enumerate()
        .filter_map(|(index, part)| {
            let (name, value) = part.split_once('=')?;
            let (name, value) = (name.trim(), value.trim());
            // An empty value is a real cookie; only a nameless part is junk.
            (!name.is_empty()).then(|| {
                json!({
                    "domain": COOKIE_DOMAIN, "hostOnly": true, "httpOnly": false,
                    "name": name, "path": "/", "sameSite": "unspecified", "secure": true,
                    "session": true, "storeId": "0", "value": value, "id": index + 1,
                })
            })
        })
        .collect()
}

/// [`Core::remove_file`] with its result checked: that helper is
/// fire-and-forget (it logs and carries on), so a caller promising a
/// file is gone re-attempts the removal and surfaces any failure other
/// than the file already being absent. Never for a demo-preview RAM
/// file, whose disk namesake is the real student's.
fn remove_file_checked(core: &Core, file: &str) -> Result<(), CoreError> {
    core.remove_file(file);
    match core.shared.fs.remove_file(&core.at(file)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => {
            warn!(file, %error, "not removed");
            Err(error.into())
        }
    }
}

fn remove_dir(fs: &crate::store::fs::Fs, path: &Path) -> Result<(), CoreError> {
    match fs.remove_dir_all(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => {
            warn!(%error, "not removed");
            Err(error.into())
        }
    }
}

/// A semester id that is exactly one plain folder name: no separators, no
/// `.`/`..`, not absolute, no NUL. Server-supplied ids are untrusted input
/// to every path built from them.
fn plain_folder_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.chars().any(|ch| matches!(ch, '/' | '\\' | '\0'))
}

/// `<pages>/<semester>` when `semester` is a plain folder name.
fn semester_folder(core: &Core, semester: &str) -> Option<std::path::PathBuf> {
    plain_folder_name(semester).then(|| core.at(PAGES).join(semester))
}

/// Whether `url`'s authority is exactly a loopback host (not merely a
/// string starting with one, e.g. `http://127.0.0.1.evil.example`).
#[cfg(feature = "remote-server")]
fn is_loopback_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("http://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority
        .rsplit_once(':')
        .filter(|(_, port)| !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()))
        .map_or(authority, |(host, _)| host);
    matches!(host, "127.0.0.1" | "localhost" | "[::1]")
}

/// `scheme://authority[/path]` with a non-empty authority and no whitespace,
/// control characters (a newline would forge a second line in the server
/// file), or embedded credentials.
#[cfg(feature = "remote-server")]
fn valid_server_url(url: &str) -> bool {
    // No query/fragment/backslash either: paths are appended to this base
    // (`{server}/guides/…`, `{server}/v1/config`), so a `?` or `#` would
    // swallow every appended path into the query/fragment, and some HTTP
    // stacks read `\` as `/`, moving the authority.
    if url
        .chars()
        .any(|ch| ch.is_whitespace() || ch.is_control() || matches!(ch, '?' | '#' | '\\'))
    {
        return false;
    }
    let Some((_, rest)) = url.split_once("://") else {
        return false;
    };
    let authority = rest.split('/').next().unwrap_or_default();
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    // A port, when present, must be a real one: `:99999` or `:abc` saved
    // here made every later call fail against a server that never existed.
    // The host must be there too: `:8787` (no host), `[]` and `[::1]junk`
    // (junk after the bracket read as "no port") all passed before, as
    // did a second colon in a plain host (`host:80:90`) and port 0.
    let (host, port) = if let Some(rest) = authority.strip_prefix('[') {
        let Some((host, tail)) = rest.split_once(']') else {
            return false;
        };
        // An IP-literal: non-empty, colon-bearing, nothing but hex, dots,
        // colons and a zone id. The tail is empty or exactly `:port`.
        if host.is_empty()
            || !host.contains(':')
            || !host
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, ':' | '.' | '%'))
        {
            return false;
        }
        match tail {
            "" => (host, None),
            _ => match tail.strip_prefix(':') {
                Some(port) => (host, Some(port)),
                None => return false,
            },
        }
    } else {
        match authority.rsplit_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        }
    };
    // Plain hosts only: an IP-literal host is colon-bearing by design and
    // was validated in its branch above.
    if host.is_empty() || (!authority.starts_with('[') && host.contains(':')) {
        return false;
    }
    // A plain host is dot-separated labels of letters/digits/hyphens:
    // `a..b`, `-a`, `a-`, `exa%6dple` and `999.1.1.1` saved a server
    // no resolver or certificate could ever match.
    if !authority.starts_with('[') {
        // One trailing dot is a valid fully-qualified spelling.
        let labels: Vec<&str> = host.strip_suffix('.').unwrap_or(host).split('.').collect();
        let dotted_number = labels.len() > 1
            && labels
                .iter()
                .all(|label| !label.is_empty() && label.bytes().all(|b| b.is_ascii_digit()));
        if dotted_number
            && !(labels.len() == 4
                && labels
                    .iter()
                    .all(|label| label.parse::<u32>().is_ok_and(|octet| octet <= 255)))
        {
            return false;
        }
        if labels.iter().any(|label| {
            label.is_empty()
                || label.starts_with('-')
                || label.ends_with('-')
                || !label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        }) {
            return false;
        }
    }
    port.is_none_or(|port| {
        !port.is_empty()
            && port.bytes().all(|b| b.is_ascii_digit())
            && port
                .parse::<u32>()
                .is_ok_and(|port| (1..=65_535).contains(&port))
    })
}

#[cfg(test)]
mod tests;
