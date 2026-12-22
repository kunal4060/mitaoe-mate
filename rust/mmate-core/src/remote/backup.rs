//! Backup-AP, the college's own app, as a backup for ERP. The student links it once with the
//! saved password and an emailed OTP; from then on, while ERP is down or wants a new sign-in,
//! the pages of [`is_supported_spec`] come from Backup's server, mapped into ERP's page types by
//! [`backup_proto`]. ERP stays first whenever it has a live session, and is asked as always when
//! Backup has no answer. Offered only where Backup takes the account ([`backup_available`]), and
//! off until linked.
//!
//! Requests go straight to the college's server, never through the proxy or our servers. The API
//! key is sealed in [`FILE`] and never logged.

use std::fmt;
use std::sync::{Arc, MutexGuard, PoisonError};
use std::time::Duration;

use backup_proto::wire::{
    AllDayTimetableResponse, AttendanceCalculatorResponse, AttendanceViewResponse,
    ExamScheduleResponse, LoginResponse, MarksResponse, RegisteredCoursesResponse,
    SemesterListResponse, StudentRequest, SubmitOtpResponse, decode_ack, plain_body,
};
use backup_proto::{
    APP_LOGIN_PATH, AuthRequest, BACKUP_ORIGIN, BackupAttendanceMeta, BackupError, Endpoint,
    build_headers, decode, fill_marks_faculty, map_attendance, map_exam_schedule,
    map_full_attendance, map_marks, map_mentor, map_semesters, map_timetable,
};
use page_client::ErpError;
use page_client::client::{Hop, TransportError};
use page_client::spec::{self, PageSpec, Query};
use page_client::types::{
    AttendanceData, ExamScheduleData, FullAttendanceData, MarksData, MentorData, SemesterData,
    TimetableData,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tracing::{info, warn};

use crate::store::account::SavedPassword;
use crate::{Core, PAGES, SEMESTERS, Shared, Slot, demo, traced, transport};
use mmate_domain::backup::{BackupBackup, BackupStatus, backup_available};
use mmate_domain::client_config::SCOPE_BACKUP_BACKUP;
use mmate_domain::foundations::secret::SecretString;
use mmate_domain::policy::problem::{CoreError, OtpRejection};
use mmate_domain::policy::source_plan::{
    DataSource, SourcePlan, is_fallback_eligible, is_supported_spec,
};

const SECRET_NAME: &str = "backup_session";
/// Where [`crate::SecretBox`] keeps [`SECRET_NAME`].
pub(crate) const FILE: &str = "backup_session.sealed";
/// Beside a semester's pages: the ids its class-by-class attendance is asked for with.
const META: &str = "backup_attendance_meta.json";

const TIMEOUT: Duration = Duration::from_secs(15);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Reuse `studentRegisteredCourse` across a multi-page Backup fallback sweep.
const REGISTERED_COURSES_TTL_S: i64 = 60;
/// Throttle `ShellView` updates for `last_used_at` so a multi-page sweep pushes once.
const LAST_USED_PUSH_INTERVAL_S: i64 = 60;

/// Outcome of attempting a page read through the Backup backup path without forcing a ERP relogin.
pub(crate) enum SecondaryOutcome<T> {
    Served(T),
    UseErp,
    ErpNeedsRelogin { slot: Arc<Slot>, seen_logins: u64 },
    ErpFailed(CoreError),
}

/// [`FILE`]'s JSON, sealed.
#[derive(Serialize, Deserialize)]
struct Stored {
    reg_no: String,
    appl_no: String,
    url_path: String,
    api_key: String,
    fcm_token: String,
    /// Unix seconds.
    linked_at: i64,
    enabled: bool,
    /// Backup ended the session; persisted so restarts don't burn another 401 before asking to renew.
    #[serde(default)]
    expired: bool,
}

/// A linked Backup session.
#[derive(Clone)]
struct Link {
    reg_no: String,
    appl_no: String,
    url_path: String,
    api_key: SecretString,
    fcm_token: SecretString,
    linked_at: i64,
    enabled: bool,
    /// Backup ended it; persisted in [`Stored`] until renewed or disconnected.
    expired: bool,
}

impl From<Stored> for Link {
    fn from(stored: Stored) -> Self {
        Self {
            reg_no: stored.reg_no,
            appl_no: stored.appl_no,
            url_path: stored.url_path,
            api_key: stored.api_key.into(),
            fcm_token: stored.fcm_token.into(),
            linked_at: stored.linked_at,
            enabled: stored.enabled,
            expired: stored.expired,
        }
    }
}

impl From<&Link> for Stored {
    fn from(link: &Link) -> Self {
        Self {
            reg_no: link.reg_no.clone(),
            appl_no: link.appl_no.clone(),
            url_path: link.url_path.clone(),
            api_key: link.api_key.expose().to_owned(),
            fcm_token: link.fcm_token.expose().to_owned(),
            linked_at: link.linked_at,
            enabled: link.enabled,
            expired: link.expired,
        }
    }
}

/// A sign-in Backup mailed an OTP for.
#[derive(Clone)]
struct Pending {
    /// As `login` gave it: Backup takes the OTP under no other spelling.
    reg_no: String,
    appl_no: String,
    fcm_token: SecretString,
    /// Unix seconds.
    issued_at: u64,
    message: String,
}

/// The core's Backup state ([`Shared::backup`]).
#[derive(Default)]
pub(crate) struct State {
    /// [`FILE`] was read (or there is nothing to read any more).
    loaded: bool,
    /// Bumped when the student leaves, so an answer still on its way is dropped.
    students: u64,
    /// Bumped on every shell-visible mutation so `push_backup` only re-reads on concurrent changes.
    epoch: u64,
    link: Option<Link>,
    pending: Option<Pending>,
    plan: SourcePlan,
    /// Throttled `last_used_at` reported by both `ShellView` and [`Core::backup_backup`].
    last_used_shown: Option<i64>,
    /// Short-lived cache of `studentRegisteredCourse` across a multi-page fallback sweep.
    registered_courses: Option<(i64, RegisteredCoursesResponse)>,
}

impl Shared {
    fn backup(&self) -> MutexGuard<'_, State> {
        self.backup.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The student left: their session and what is known of their sources go. [`FILE`] itself is
/// one of [`crate::STUDENT_FILES`].
pub(crate) fn forget(shared: &Shared) {
    let mut state = shared.backup();
    *state = State {
        loaded: true,
        students: state.students.wrapping_add(1),
        epoch: state.epoch.wrapping_add(1),
        ..State::default()
    };
}

/// Why a call to Backup gave nothing.
enum Failed {
    Transport(TransportError),
    Backup(BackupError),
}

impl From<TransportError> for Failed {
    fn from(error: TransportError) -> Self {
        Self::Transport(error)
    }
}

impl From<BackupError> for Failed {
    fn from(error: BackupError) -> Self {
        Self::Backup(error)
    }
}

impl fmt::Display for Failed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Transport(error) => error.fmt(f),
            Self::Backup(error) => error.fmt(f),
        }
    }
}

fn other(reason: &str) -> CoreError {
    CoreError::Other {
        reason: reason.into(),
    }
}

/// Backup's own words, else `ours`.
fn words(theirs: String, ours: &str) -> String {
    if theirs.is_empty() {
        ours.into()
    } else {
        theirs
    }
}

impl From<Failed> for CoreError {
    fn from(failed: Failed) -> Self {
        match failed {
            Failed::Transport(TransportError::Connect(_)) => Self::Offline,
            Failed::Backup(BackupError::Rejected(theirs)) => Self::Other {
                reason: words(theirs, "Backup didn't accept that. Try again in a moment."),
            },
            failed => {
                warn!(error = %failed, "backup sign-in failed");
                other("Backup isn't responding right now. Try again in a moment.")
            }
        }
    }
}

/// Linking, for the settings screen.
impl Core {
    /// The backup as the shell shows it.
    pub fn backup_backup(&self) -> BackupBackup {
        let (backup, loaded_link) = self.backup_backup_snapshot_inner(true);
        if loaded_link {
            self.push_backup_loaded(false);
        }
        backup
    }

    /// Signs in to Backup with the saved ERP password; Backup mails an OTP for
    /// [`Core::backup_submit_otp`].
    pub async fn backup_connect(&self, flow: String) -> Result<(), CoreError> {
        traced("backup_connect", &flow, async {
            if self.is_demo() {
                return Err(demo::unavailable());
            }
            if !self.feature_flags().backup_backup {
                return Err(other("Backup backup isn't available right now."));
            }
            self.require_scope(SCOPE_BACKUP_BACKUP)?;
            let _turn = self.shared.locks.backup.lock().await;
            self.backup_load();
            let (students, linked) = {
                let state = self.shared.backup();
                let token = state.link.as_ref().map(|link| link.fcm_token.clone());
                (state.students, token)
            };
            let regno = self
                .backup_regno()
                .ok_or_else(|| other("Backup backup isn't available for this account."))?;
            let saved = self.read_account().ok_or(CoreError::NotSignedIn)?;
            // The saved account must be the signed-in student's: a leftover
            // account file would otherwise try another student's password
            // (counting towards their lockout) and mail them the OTP.
            match self.student() {
                Some(student) if saved.username.eq_ignore_ascii_case(&student) => {}
                _ => return Err(CoreError::NotSignedIn),
            }
            if saved.rejected {
                // Each wrong password counts towards locking the account.
                return Err(CoreError::InvalidCredentials);
            }
            let password = match saved.password {
                SavedPassword::Open(password) => password,
                SavedPassword::Locked => return Err(CoreError::PasswordLocked),
                SavedPassword::Gone => return Err(CoreError::NotSignedIn),
            };
            // Backup wants a push token: a random one, never the app's, so it can't reach
            // this phone.
            let fcm_token = linked.unwrap_or_else(|| {
                let random = mmate_shared::tokens::hash(&mmate_shared::device_sig::generate_seed());
                random.chars().take(32).collect::<String>().into()
            });
            let request =
                AuthRequest::login(&saved.username, password.expose(), fcm_token.expose())
                    .map_err(Failed::from)?;
            let (status, body) = self.backup_auth(&request).await?;
            let login = LoginResponse::decode(status, &body).map_err(Failed::from)?;
            if !login.reg_no.eq_ignore_ascii_case(&regno) {
                return Err(other("Backup signed in a different student."));
            }
            let pending = Pending {
                reg_no: login.reg_no.0,
                appl_no: login.student_application_number.0,
                fcm_token,
                issued_at: self.shared.unix_now().unsigned_abs(),
                message: login.otp_msg.0,
            };
            {
                let mut state = self.shared.backup();
                if state.students != students {
                    return Err(CoreError::NotSignedIn);
                }
                state.pending = Some(pending);
                state.epoch = state.epoch.wrapping_add(1);
            }
            info!("backup otp sent");
            self.push_backup();
            Ok(())
        })
        .await
    }

    /// Finishes [`Core::backup_connect`] and turns the backup on. A wrong code
    /// ([`OtpRejection::Wrong`]) leaves the sign-in open for another try.
    pub async fn backup_submit_otp(&self, flow: String, code: String) -> Result<(), CoreError> {
        traced("backup_submit_otp", &flow, async {
            // Same gate as `backup_connect`: a flag/scope turned off while
            // the OTP was in flight must not still finish linking (and
            // enabling) the backup.
            if self.is_demo() {
                return Err(demo::unavailable());
            }
            if !self.feature_flags().backup_backup {
                return Err(other("Backup backup isn't available right now."));
            }
            self.require_scope(SCOPE_BACKUP_BACKUP)?;
            let _turn = self.shared.locks.backup.lock().await;
            let (students, pending) = self.backup_pending()?;
            let request =
                AuthRequest::submit_otp(&pending.reg_no, &code, pending.fcm_token.expose());
            let (status, body) = self.backup_auth(&request).await?;
            let signed_in = match SubmitOtpResponse::decode(status, &body) {
                Ok(signed_in) => signed_in,
                Err(BackupError::Rejected(theirs)) => {
                    return Err(CoreError::OtpRejected {
                        kind: OtpRejection::Wrong,
                        reason: words(
                            theirs,
                            "That code didn't work. Check the newest email and try again.",
                        ),
                    });
                }
                Err(error) => return Err(Failed::from(error).into()),
            };
            // The code is spent, whether or not the link can be saved. But
            // a cancel while the code was in flight (`backup_cancel_otp`
            // takes no turn) ends the sign-in: linking anyway would turn
            // the backup on after the student called it off.
            {
                let mut state = self.shared.backup();
                let still_open = state.pending.as_ref().is_some_and(|current| {
                    current.reg_no == pending.reg_no && current.issued_at == pending.issued_at
                });
                if !still_open {
                    drop(state);
                    self.push_backup();
                    return Err(other("That sign-in ended. Connect Backup again."));
                }
                state.pending = None;
                state.epoch = state.epoch.wrapping_add(1);
            }
            let kept = self.backup_keep(
                students,
                Link {
                    reg_no: pending.reg_no,
                    appl_no: pending.appl_no,
                    url_path: signed_in.url_path.0,
                    api_key: signed_in.api_key.0.into(),
                    fcm_token: pending.fcm_token,
                    linked_at: self.shared.unix_now(),
                    enabled: true,
                    expired: false,
                },
            );
            self.push_backup();
            kept?;
            info!("backup linked");
            Ok(())
        })
        .await
    }

    /// Has Backup mail a new code for the open sign-in.
    pub async fn backup_resend_otp(&self, flow: String) -> Result<(), CoreError> {
        traced("backup_resend_otp", &flow, async {
            if self.is_demo() {
                return Err(demo::unavailable());
            }
            if !self.feature_flags().backup_backup {
                return Err(other("Backup backup isn't available right now."));
            }
            self.require_scope(SCOPE_BACKUP_BACKUP)?;
            let _turn = self.shared.locks.backup.lock().await;
            let (_, pending) = self.backup_pending()?;
            let request = AuthRequest::resend_otp(&pending.reg_no, pending.fcm_token.expose());
            let (status, body) = self.backup_auth(&request).await?;
            decode_ack(status, &body).map_err(Failed::from)?;
            let now = self.shared.unix_now().unsigned_abs();
            // None: cancelled meanwhile.
            {
                let mut state = self.shared.backup();
                // Only the sign-in this resend was for: a cancelled-then-new
                // pending has its own issue time.
                if let Some(current) = &mut state.pending
                    && current.reg_no == pending.reg_no
                    && current.issued_at == pending.issued_at
                {
                    current.issued_at = now;
                    state.epoch = state.epoch.wrapping_add(1);
                }
            }
            self.push_backup();
            Ok(())
        })
        .await
    }

    /// Drops the open sign-in; a link from before stays.
    pub fn backup_cancel_otp(&self, flow: String) {
        crate::span("backup_cancel_otp", &flow).in_scope(|| {
            let changed = {
                let mut state = self.shared.backup();
                let had = state.pending.take().is_some();
                if had {
                    state.epoch = state.epoch.wrapping_add(1);
                }
                had
            };
            if changed {
                self.push_backup();
            }
        });
    }

    /// Turns the backup on or off, keeping the link.
    pub async fn backup_set_enabled(&self, flow: String, enabled: bool) -> Result<(), CoreError> {
        traced("backup_set_enabled", &flow, async {
            if self.is_demo() {
                return Err(demo::unavailable());
            }
            // Enabling is gated; disabling stays allowed while the flag is
            // off, or the link would silently resume when it returns.
            if enabled && !self.feature_flags().backup_backup {
                return Err(other("Backup backup isn't available right now."));
            }
            let _turn = self.shared.locks.backup.lock().await;
            self.backup_load();
            let (students, link) = {
                let state = self.shared.backup();
                (state.students, state.link.clone())
            };
            let link = link.ok_or_else(|| other("Connect Backup first."))?;
            self.backup_keep(students, Link { enabled, ..link })?;
            info!(enabled, "backup backup");
            self.push_backup();
            Ok(())
        })
        .await
    }

    /// Signs out of Backup (best effort) and forgets the link.
    pub async fn backup_disconnect(&self, flow: String) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "disconnecting always ends disconnected here"
        )]
        let _ = traced("backup_disconnect", &flow, async {
            if self.is_demo() {
                // In the demo preview, the link is the saved student's.
                return Err(demo::unavailable());
            }
            let _turn = self.shared.locks.backup.lock().await;
            self.backup_log_out().await;
            forget(&self.shared);
            self.remove_file(FILE);
            self.push_backup();
            Ok(())
        })
        .await;
    }
}

impl Core {
    /// Reads the current snapshot; when `load` is true, returns `true` in the second element if
    /// `backup_load()` just loaded a sealed link into memory (so callers can sync `ShellHub`).
    fn backup_backup_snapshot_inner(&self, load: bool) -> (BackupBackup, bool) {
        let (_, _, backup, loaded_link) = self.backup_backup_with_epochs(load);
        (backup, loaded_link)
    }

    /// Reads `(account_epoch, backup_epoch)` alongside the snapshot so [`Core::push_backup_loaded`]
    /// only re-reads when account or Backup state moved concurrently.
    fn backup_backup_with_epochs(&self, load: bool) -> (u64, u64, BackupBackup, bool) {
        let account_epoch = self
            .shared
            .account_epoch
            .load(std::sync::atomic::Ordering::Acquire);
        let Some(regno) = self.backup_regno() else {
            let backup_epoch = self.shared.backup().epoch;
            return (account_epoch, backup_epoch, BackupBackup::default(), false);
        };
        let loaded_link = if load { self.backup_load() } else { false };
        let state = self.shared.backup();
        // A link left by another student is not this one's.
        let link = state
            .link
            .as_ref()
            .filter(|link| link.reg_no.eq_ignore_ascii_case(&regno));
        let backup = BackupBackup {
            available: true,
            enabled: link.is_some_and(|link| link.enabled),
            status: match (
                // A pending sign-in left by another student is not this one's.
                state
                    .pending
                    .as_ref()
                    .filter(|pending| pending.reg_no.eq_ignore_ascii_case(&regno)),
                link,
            ) {
                (Some(pending), _) => BackupStatus::AwaitingOtp {
                    issued_at: pending.issued_at,
                    message: pending.message.clone(),
                },
                (None, Some(link)) if link.expired => BackupStatus::Expired {
                    linked_at: link.linked_at,
                },
                (None, Some(link)) => BackupStatus::Connected {
                    linked_at: link.linked_at,
                },
                (None, None) => BackupStatus::Disconnected,
            },
            last_used_at: state.last_used_shown,
        };
        (account_epoch, state.epoch, backup, loaded_link)
    }

    /// Puts [`Core::backup_backup`] in the shell, loading the sealed session if needed.
    pub(crate) fn push_backup(&self) {
        self.push_backup_loaded(true);
    }

    /// Puts the Backup backup snapshot in the shell; retries only when account or Backup state
    /// changed concurrently while publishing.
    pub(crate) fn push_backup_loaded(&self, load: bool) {
        loop {
            let (account_epoch, backup_epoch, backup, _) = self.backup_backup_with_epochs(load);
            self.events.shell.set_backup(backup);
            let now_account = self
                .shared
                .account_epoch
                .load(std::sync::atomic::Ordering::Acquire);
            let now_backup = self.shared.backup().epoch;
            if now_account == account_epoch && now_backup == backup_epoch {
                return;
            }
        }
    }

    /// Spawns background warmup of `backup_session.sealed` when unloaded and eligible.
    /// No-op during `Core::open` (before `self.me` is installed), so startup never blocks on a
    /// second Keystore IPC or crowds the single async worker before `AppPhase::Ready`.
    pub(crate) fn schedule_backup_warm(&self) {
        if self.shared.backup().loaded || self.backup_regno().is_none() {
            return;
        }
        // No sealed file on disk means no Keystore work is needed; mark loaded without spawning.
        if !self.shared.fs.exists(&self.at(FILE)) {
            let mut state = self.shared.backup();
            if !state.loaded {
                state.loaded = true;
                state.epoch = state.epoch.wrapping_add(1);
            }
            return;
        }
        let Some(weak) = self.me.get().cloned() else {
            return;
        };
        self.schedule
            .runtime
            .spawn("backup.warm", async move {
                if let Some(core) = weak.upgrade() {
                    core.warm_backup();
                }
            })
            .detach();
    }

    /// Loads the sealed Backup session off the startup critical path and refreshes the shell.
    pub(crate) fn warm_backup(&self) {
        if self.backup_regno().is_some() {
            self.backup_load();
            self.push_backup();
        }
    }

    /// Drops evictable in-memory Backup caches on OS memory pressure.
    pub(crate) fn clear_backup_cache(&self) {
        self.shared.backup().registered_courses = None;
    }

    /// ERP answered or took a sign-in: it comes first again.
    pub(crate) fn erp_answered(&self) {
        let now = self.shared.unix_now();
        self.shared.backup().plan.on_erp_ok(now);
    }

    /// Ends the link's session on Backup's server, best effort. The phone's copy stays.
    pub(crate) async fn backup_log_out(&self) {
        self.backup_load();
        let Some(link) = self
            .shared
            .backup()
            .link
            .clone()
            .filter(|link| !link.expired)
        else {
            return;
        };
        let done = async {
            let (status, body) = self.backup_ask(&link, Endpoint::LogOut).await?;
            Ok::<_, Failed>(decode_ack(status, &body)?)
        };
        match done.await {
            Ok(()) => info!("signed out of backup"),
            Err(error) => info!(%error, "not signed out of backup"),
        }
    }

    /// The signed-in student's regno, when Backup is enabled by feature flag and can back this
    /// account up.
    fn backup_regno(&self) -> Option<String> {
        if !self.feature_flags().backup_backup {
            return None;
        }
        let username = self.student()?;
        let regno = self.saved_regno_of(&username);
        backup_available(&username, regno.as_deref(), demo::is_username(&username))
            .then_some(regno)
            .flatten()
    }

    /// Reads [`FILE`] once; a Keystore that fails just now is asked again next time.
    /// Returns `true` if a sealed link was newly loaded into memory.
    fn backup_load(&self) -> bool {
        if self.shared.backup().loaded {
            return false;
        }
        let Some(secrets) = &self.shared.secrets else {
            let mut state = self.shared.backup();
            if !state.loaded {
                state.loaded = true;
                state.epoch = state.epoch.wrapping_add(1);
            }
            return false;
        };
        let link = match secrets.open(SECRET_NAME.into()) {
            Ok(bytes) => bytes
                .and_then(|bytes| serde_json::from_slice::<Stored>(&bytes).ok())
                .map(Link::from),
            Err(error) => {
                warn!(%error, "backup link not opened");
                return false;
            }
        };
        let mut state = self.shared.backup();
        if !state.loaded {
            let loaded_link = link.is_some();
            state.loaded = true;
            state.link = link;
            state.epoch = state.epoch.wrapping_add(1);
            return loaded_link;
        }
        false
    }

    /// Seals `link`, then uses it, unless the student it is for (`students`) left meanwhile.
    /// The caller holds `locks.backup`.
    fn backup_keep(&self, students: u64, link: Link) -> Result<(), CoreError> {
        let secrets = self.shared.secrets.as_ref();
        let bytes = serde_json::to_vec(&Stored::from(&link)).ok();
        let sealed = secrets
            .zip(bytes)
            .map(|(secrets, bytes)| secrets.seal(SECRET_NAME.into(), bytes));
        if !matches!(sealed, Some(Ok(()))) {
            warn!("backup link not sealed");
            return Err(other("Couldn't save the Backup link. Try again."));
        }
        {
            let mut state = self.shared.backup();
            if state.students == students {
                state.loaded = true;
                state.link = Some(link);
                state.registered_courses = None;
                state.epoch = state.epoch.wrapping_add(1);
                return Ok(());
            }
        }
        // Their sign-out removed the file before it was sealed again.
        self.remove_file(FILE);
        Err(CoreError::NotSignedIn)
    }

    /// Persists `expired = true` to [`FILE`] without clobbering a concurrent renew or sign-out.
    async fn backup_persist_expired(&self, students: u64, expired_link: Link) {
        let _turn = self.shared.locks.backup.lock().await;
        // Seal the link as it stands now, not the snapshot: a disable (or
        // any other change) that took the turn first must not be reverted
        // by this older copy landing after it.
        let current = {
            let state = self.shared.backup();
            (state.students == students)
                .then(|| state.link.clone())
                .flatten()
                .filter(|now| now.api_key == expired_link.api_key && now.expired)
        };
        let Some(current) = current else {
            return;
        };
        let Some(secrets) = self.shared.secrets.as_ref() else {
            return;
        };
        let Ok(bytes) = serde_json::to_vec(&Stored::from(&current)) else {
            return;
        };
        if let Err(error) = secrets.seal(SECRET_NAME.into(), bytes) {
            warn!(%error, "backup expired state not sealed");
        }
    }

    fn backup_pending(&self) -> Result<(u64, Pending), CoreError> {
        let state = self.shared.backup();
        let pending = state.pending.clone();
        Ok((
            state.students,
            pending.ok_or_else(|| other("That sign-in ended. Connect Backup again."))?,
        ))
    }

    /// One POST to Backup: its status and body.
    async fn backup_post(
        &self,
        url: String,
        body: String,
        link: Option<&Link>,
    ) -> Result<(u16, String), Failed> {
        let http = match &self.shared.http {
            Some(http) => http.clone(),
            None => page_client::client::default_transport(&crate::dev::erp_config(&self.shared))
                .map_err(|error| TransportError::Other(error.to_string()))?,
        };
        let started_ms = self.shared.runtime.clock().now_ms();
        let headers = build_headers(
            started_ms,
            link.map_or("", |link| link.api_key.expose()),
            link.map(|link| link.reg_no.as_str()),
        )?;
        let place = url
            .strip_prefix("https://")
            .or_else(|| url.strip_prefix("http://"))
            .unwrap_or(&url)
            .split('?')
            .next()
            .unwrap_or(&url)
            .to_owned();
        let answer = match http
            .send(Hop {
                method: "POST".into(),
                url,
                headers,
                body: body.into_bytes(),
                timeout: TIMEOUT,
                connect_timeout: CONNECT_TIMEOUT,
                download_to: None,
            })
            .await
        {
            Ok(answer) => answer,
            Err(error) => {
                let ms = (self.shared.runtime.clock().now_ms() - started_ms).max(0);
                warn!(target: "rust.network", "failed {place} {ms}ms: {error}");
                return Err(error.into());
            }
        };
        let status = answer.status;
        let body = answer.bytes().await?;
        let ms = (self.shared.runtime.clock().now_ms() - started_ms).max(0);
        info!(
            target: "rust.network",
            "response {place} {status} {}B {ms}ms",
            body.len()
        );
        Ok((status, String::from_utf8_lossy(&body).into_owned()))
    }

    async fn backup_auth(&self, request: &AuthRequest) -> Result<(u16, String), Failed> {
        let url = format!("{BACKUP_ORIGIN}{APP_LOGIN_PATH}");
        self.backup_post(url, request.body()?, None).await
    }

    async fn backup_ask(&self, link: &Link, endpoint: Endpoint) -> Result<(u16, String), Failed> {
        let body = plain_body(&StudentRequest {
            appl_no: &link.appl_no,
        })?;
        self.backup_post(endpoint.url(&link.url_path), body, Some(link))
            .await
    }

    async fn backup_get<R: DeserializeOwned>(
        &self,
        link: &Link,
        endpoint: Endpoint,
    ) -> Result<R, Failed> {
        let (status, body) = self.backup_ask(link, endpoint).await?;
        Ok(decode(status, &body)?)
    }
}

/// Pages.
impl Core {
    /// With the backup on, `spec`'s page without a new ERP sign-in: from ERP while its session
    /// lives, else from Backup. Tells [`Core::page_here`] whether Backup answered, ERP already
    /// failed (skipping a redundant retry), ERP only needs a relogin (skipping a wasted
    /// pre-relogin page fetch), or to use the normal ERP path.
    pub(crate) async fn page_without_relogin<T: Serialize + DeserializeOwned + Send>(
        &self,
        spec: &PageSpec<T>,
        query: &Query<'_>,
        save: Option<&str>,
    ) -> Result<SecondaryOutcome<T>, CoreError> {
        if !is_supported_spec(spec.name) || !self.feature_flags().backup_backup {
            return Ok(SecondaryOutcome::UseErp);
        }
        // Fast path: once loaded, an inactive backup skips `backup_regno()` / account reads.
        {
            let state = self.shared.backup();
            if state.loaded
                && (state.pending.is_some()
                    || state
                        .link
                        .as_ref()
                        .is_none_or(|link| !link.enabled || link.expired))
            {
                return Ok(SecondaryOutcome::UseErp);
            }
        }
        if !self.backup_backup().is_active() {
            return Ok(SecondaryOutcome::UseErp);
        }
        let slot = self.current()?;
        let now = self.shared.unix_now();
        let erp_first = self.shared.backup().plan.should_try_erp_first(now);
        if erp_first {
            self.ensure_proxy(&transport::flow()).await;
            let (result, seen_logins) = self.erp_live(&slot, spec, query).await;
            match result {
                Ok(data) => {
                    if !self.is_current(&slot) {
                        return Err(CoreError::NotSignedIn);
                    }
                    self.keep_regno(&slot).await;
                    self.record_demo(spec.name, query.semester, query.args, &data);
                    info!(
                        source = DataSource::Erp.log_name(),
                        spec = spec.name,
                        "page fetched from erp"
                    );
                    return Ok(SecondaryOutcome::Served(data));
                }
                Err(ErpError::SessionExpired) => {
                    info!(reason = "session_expired", "erp expired: asking backup");
                    let data = self.backup_page(&slot, spec, query, save).await;
                    if !self.is_current(&slot) {
                        return Err(CoreError::NotSignedIn);
                    }
                    return Ok(match data {
                        Some(data) => SecondaryOutcome::Served(data),
                        None => SecondaryOutcome::ErpNeedsRelogin { slot, seen_logins },
                    });
                }
                Err(error) => {
                    let error = self.erp_error(error);
                    if !is_fallback_eligible(&error) {
                        return Err(error);
                    }
                    info!(error = error.kind(), "erp failed: asking backup");
                    let data = self.backup_page(&slot, spec, query, save).await;
                    if !self.is_current(&slot) {
                        return Err(CoreError::NotSignedIn);
                    }
                    return Ok(match data {
                        Some(data) => SecondaryOutcome::Served(data),
                        None => SecondaryOutcome::ErpFailed(error),
                    });
                }
            }
        }
        let data = self.backup_page(&slot, spec, query, save).await;
        if !self.is_current(&slot) {
            return Err(CoreError::NotSignedIn);
        }
        Ok(match data {
            Some(data) => SecondaryOutcome::Served(data),
            None => SecondaryOutcome::UseErp,
        })
    }

    /// With ERP paused for `spec` by a kill-switch: the page from Backup alone, never ERP; None
    /// when the backup is off, paused, or has no answer.
    pub(crate) async fn backup_only<T: DeserializeOwned>(
        &self,
        spec: &PageSpec<T>,
        query: &Query<'_>,
        save: Option<&str>,
    ) -> Result<Option<T>, CoreError> {
        if !is_supported_spec(spec.name)
            || !self.feature_flags().backup_backup
            || !self.backup_backup().is_active()
        {
            return Ok(None);
        }
        let slot = self.current()?;
        let data = self.backup_page(&slot, spec, query, save).await;
        if !self.is_current(&slot) {
            return Err(CoreError::NotSignedIn);
        }
        Ok(data)
    }

    /// One ERP read on the session as it is, noting the outcome and the session's `logins`
    /// counter so the caller can relogin directly if needed.
    async fn erp_live<T>(
        &self,
        slot: &Arc<Slot>,
        spec: &PageSpec<T>,
        query: &Query<'_>,
    ) -> (Result<T, ErpError>, u64) {
        let session = slot.read().await;
        let seen_logins = session.logins;
        let result = if session.is_awaiting_otp() {
            // Asking ERP now would end the sign-in the code is for (see `signed_in!`).
            Err(ErpError::SessionExpired)
        } else {
            session.client.fetch(spec, query).await
        };
        // Noted before the session is let go, so a sign-in waiting for it is noted after.
        let now = self.shared.unix_now();
        let plan = &mut self.shared.backup().plan;
        match &result {
            Ok(_) => plan.on_erp_ok(now),
            Err(ErpError::SessionExpired) => plan.on_erp_session_expired(),
            Err(error) if is_fallback_eligible(&error.clone().into()) => plan.on_erp_outage(now),
            Err(_) => {}
        }
        (result, seen_logins)
    }

    /// `spec`'s page from Backup; None when it has none or fails, which is only logged. A session
    /// Backup ended shows as expired and never asks for an OTP by itself.
    async fn backup_page<T: DeserializeOwned>(
        &self,
        slot: &Arc<Slot>,
        spec: &PageSpec<T>,
        query: &Query<'_>,
        save: Option<&str>,
    ) -> Option<T> {
        if self.paused_for(SCOPE_BACKUP_BACKUP).is_some() {
            info!(spec = spec.name, "backup backup paused");
            return None;
        }
        let link = self.shared.backup().link.clone()?;
        // The link must be the signed-in student's, re-checked here: the
        // `is_active` gate ran before the slot was taken, and a student
        // switch in between would otherwise serve the previous student's
        // Backup pages to the new one.
        if !self
            .backup_regno()
            .is_some_and(|regno| link.reg_no.eq_ignore_ascii_case(&regno))
        {
            return None;
        }
        let page = match self.backup_read(slot, &link, spec.name, query, save).await {
            Ok(Some(page)) => page,
            Ok(None) => {
                info!(spec = spec.name, "backup has no such page");
                return None;
            }
            Err(Failed::Backup(BackupError::SessionExpired)) => {
                warn!(spec = spec.name, "backup session expired");
                let expired_link = {
                    let mut state = self.shared.backup();
                    if let Some(now) = &mut state.link
                        && now.api_key == link.api_key
                        && !now.expired
                    {
                        now.expired = true;
                        let snapshot = now.clone();
                        state.epoch = state.epoch.wrapping_add(1);
                        Some((state.students, snapshot))
                    } else {
                        None
                    }
                };
                if let Some((students, expired_link)) = expired_link {
                    self.push_backup();
                    self.backup_persist_expired(students, expired_link).await;
                }
                return None;
            }
            Err(error) => {
                warn!(spec = spec.name, %error, "backup failed");
                return None;
            }
        };
        let data = serde_json::from_value(page)
            .inspect_err(|error| warn!(spec = spec.name, %error, "backup page unreadable"))
            .ok()?;
        // Not for a student who left meanwhile.
        if !self.is_current(slot) {
            return None;
        }
        let now = self.shared.unix_now();
        let should_push = {
            let mut state = self.shared.backup();
            state.plan.on_backup_ok(now);
            let push = state.last_used_shown.is_none_or(|prev| {
                now.saturating_sub(prev) >= LAST_USED_PUSH_INTERVAL_S || now < prev
            });
            if push {
                state.last_used_shown = Some(now);
                state.epoch = state.epoch.wrapping_add(1);
            }
            push
        };
        if should_push {
            self.push_backup();
        }
        info!(
            source = DataSource::Backup.log_name(),
            spec = spec.name,
            "page fetched from backup"
        );
        Some(data)
    }

    /// `studentRegisteredCourse`, cached for [`REGISTERED_COURSES_TTL_S`] so a multi-page
    /// Backup fallback sweep fetches it once across attendance, timetable, and marks.
    async fn backup_registered_courses(
        &self,
        link: &Link,
    ) -> Result<RegisteredCoursesResponse, Failed> {
        let now = self.shared.unix_now();
        let students = {
            let state = self.shared.backup();
            if let Some((at, cached)) = &state.registered_courses
                && now >= *at
                && now.saturating_sub(*at) < REGISTERED_COURSES_TTL_S
            {
                return Ok(cached.clone());
            }
            state.students
        };
        let fetched: RegisteredCoursesResponse =
            self.backup_get(link, Endpoint::RegisteredCourses).await?;
        let fetched_at = self.shared.unix_now();
        let mut state = self.shared.backup();
        if state.students == students
            && state
                .link
                .as_ref()
                .is_some_and(|current| current.api_key == link.api_key)
        {
            state.registered_courses = Some((fetched_at, fetched.clone()));
        }
        Ok(fetched)
    }

    /// The page named `name` as JSON; None when Backup has nothing for that semester. What
    /// Backup leaves out comes from the copy cached at `save`.
    async fn backup_read(
        &self,
        slot: &Arc<Slot>,
        link: &Link,
        name: &str,
        query: &Query<'_>,
        save: Option<&str>,
    ) -> Result<Option<Value>, Failed> {
        let semester = query.semester.unwrap_or_default();
        let now = self.shared.unix_now().unsigned_abs();
        if name == spec::SEMESTERS.name {
            let resp: SemesterListResponse = self.backup_get(link, Endpoint::SemesterList).await?;
            let Some(mut list) = map_semesters(&resp, now) else {
                return Ok(None);
            };
            // Only adds: a shorter list would drop the student's pick, another order the
            // semester before it.
            if let Some(saved) = self.read_kept::<SemesterData>(SEMESTERS) {
                list.semesters
                    .retain(|new| saved.semesters.iter().all(|old| old.id != new.id));
                list.semesters.extend(saved.semesters);
            }
            return Ok(json(Some(list)));
        }
        if name == spec::ATTENDANCE.name {
            let (resp, registered) = futures::try_join!(
                self.backup_get::<AttendanceViewResponse>(link, Endpoint::AttendanceView),
                self.backup_registered_courses(link),
            )?;
            let existing = self.backup_existing::<AttendanceData>(save);
            let mapped = map_attendance(&resp, &registered, semester, existing.as_deref(), now);
            return Ok(json(mapped.map(|(data, metas)| {
                self.backup_keep_metas(slot, semester, &metas);
                data
            })));
        }
        if name == spec::FULL_ATTENDANCE.name {
            let arg = |name| {
                let found = query.args.iter().find(|(key, _)| *key == name);
                found.map_or("", |(_, value)| *value)
            };
            let (course_id, course_type) = (arg("course_id"), arg("course_type"));
            let Some(meta) = self
                .backup_meta(slot, link, semester, course_id, course_type)
                .await?
            else {
                return Ok(None);
            };
            let body = plain_body(&meta.request(&link.appl_no))?;
            let url = Endpoint::AttendanceCalculator.url(&link.url_path);
            let (status, body) = self.backup_post(url, body, Some(link)).await?;
            let resp: AttendanceCalculatorResponse = decode(status, &body)?;
            let existing = self.backup_existing::<FullAttendanceData>(save);
            return Ok(json(map_full_attendance(
                &resp,
                semester,
                course_id,
                course_type,
                existing.as_deref(),
                now,
            )));
        }
        if name == spec::TIMETABLE.name {
            // Backup names a class by all its course's slots ("A1+TA1"): without ERP's own
            // labels to go by, the next ERP copy would read as a changed timetable.
            let Some(existing) = self.backup_existing::<TimetableData>(save) else {
                return Ok(None);
            };
            let (resp, registered) = futures::try_join!(
                self.backup_get::<AllDayTimetableResponse>(link, Endpoint::AllDayTimetable),
                self.backup_registered_courses(link),
            )?;
            return Ok(json(map_timetable(
                &resp,
                &registered,
                semester,
                Some(&existing),
                now,
            )));
        }
        if name == spec::MARKS.name {
            let resp: MarksResponse = self.backup_get(link, Endpoint::ActiveSemMarks).await?;
            let existing = self.backup_existing::<MarksData>(save);
            let mut marks = map_marks(&resp, semester, existing.as_deref(), now);
            if let Some(marks) = &mut marks
                && marks.records.iter().any(|r| r.faculity.is_empty())
            {
                // Marks without the faculty's name are still worth having.
                match self.backup_registered_courses(link).await {
                    Ok(registered) => fill_marks_faculty(marks, &registered),
                    Err(error) => info!(%error, "faculty not named"),
                }
            }
            return Ok(json(marks));
        }
        if name == spec::EXAM_SCHEDULE.name {
            let resp: ExamScheduleResponse = self.backup_get(link, Endpoint::ExamSchedule).await?;
            let existing = self.backup_existing::<ExamScheduleData>(save);
            return Ok(json(map_exam_schedule(
                &resp,
                semester,
                existing.as_deref(),
                now,
            )));
        }
        if name == spec::MENTOR.name {
            let (detail, messages) = futures::try_join!(
                self.backup_get(link, Endpoint::ProctorDetail),
                self.backup_get(link, Endpoint::ProctorMessage),
            )?;
            let existing = self.backup_existing::<MentorData>(save);
            return Ok(json(map_mentor(
                &detail,
                &messages,
                existing.as_deref(),
                now,
            )));
        }
        Ok(None)
    }

    /// The page as cached at `save`.
    fn backup_existing<T: DeserializeOwned + Send + Sync + 'static>(
        &self,
        save: Option<&str>,
    ) -> Option<Arc<T>> {
        self.read_kept_arc(save?)
    }

    /// What `course_id`'s classes are asked for with: as saved, else from Backup's attendance.
    async fn backup_meta(
        &self,
        slot: &Arc<Slot>,
        link: &Link,
        semester: &str,
        course_id: &str,
        course_type: &str,
    ) -> Result<Option<BackupAttendanceMeta>, Failed> {
        let find = |metas: Vec<BackupAttendanceMeta>| {
            metas
                .into_iter()
                .find(|meta| meta.course_id == course_id && meta.course_type == course_type)
        };
        if let Some(meta) = meta_file(semester)
            .and_then(|file| self.read(&file))
            .and_then(find)
        {
            return Ok(Some(meta));
        }
        let resp: AttendanceViewResponse = self.backup_get(link, Endpoint::AttendanceView).await?;
        let unnamed = RegisteredCoursesResponse {
            course_page: Vec::new(),
        };
        Ok(
            map_attendance(&resp, &unnamed, semester, None, 0).and_then(|(_, metas)| {
                self.backup_keep_metas(slot, semester, &metas);
                find(metas)
            }),
        )
    }

    fn backup_keep_metas(&self, slot: &Arc<Slot>, semester: &str, metas: &[BackupAttendanceMeta]) {
        // Not back into the folder a sign-out cleared.
        if self.is_current(slot)
            && let Some(file) = meta_file(semester)
        {
            self.make_folder_of(&file);
            self.write_plain(&file, &metas);
        }
    }
}

/// The metas file for `semester`; None when it is not one plain folder name
/// (a traversal id must never name a path outside the pages folder, as
/// everywhere else a semester id becomes a path component).
fn meta_file(semester: &str) -> Option<String> {
    crate::plain_semester_id(semester).then(|| format!("{PAGES}/{semester}/{META}"))
}

fn json(page: Option<impl Serialize>) -> Option<Value> {
    serde_json::to_value(page?).ok()
}

#[cfg(test)]
mod tests;
