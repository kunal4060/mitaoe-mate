//! What went wrong, in words for the student: the one mapping from a [`CoreError`] to a
//! [`Problem`].

use page_proto::ErpError;

/// Why ERP rejected an OTP submission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum OtpRejection {
    /// Wrong or unreadable code; the challenge stays open.
    Wrong,
    /// ERP said this code has expired; ask for a new one.
    Expired,
    /// The sign-in ended; ERP mailed a fresh code.
    SignInEnded,
}

/// Why a forwarding call found mail forwarding off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum ForwardingOffKind {
    /// No forwarding address is saved on this phone.
    NotSetUp,
    /// Kept from v2 or missing an identity: reconnects once signed in.
    NeedsSignIn,
    /// The address was deleted on the server.
    AddressDeleted,
    /// This phone was removed from the account on the server.
    DeviceRemoved,
}

/// Why a call failed. The text field is `reason`, not `message`, so it never
/// clashes with Kotlin `Exception.message` across the FFI boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::error)]
pub enum CoreError {
    Offline,
    ErpUnavailable {
        reason: String,
    },
    InvalidCredentials,
    /// A re-login during a fetch wants the emailed OTP, mailed at `issued_at` (unix seconds;
    /// None when unknown).
    OtpRequired {
        reason: String,
        issued_at: Option<u64>,
    },
    /// `submit_otp` got a wrong or expired code, or the sign-in ended; ERP's text.
    OtpRejected {
        kind: OtpRejection,
        reason: String,
    },
    NotSignedIn,
    /// Signed in, but the phone's Keystore didn't open the saved password just now; the next
    /// call tries again.
    PasswordLocked,
    /// The current term was not found yet: ERP has not named a current
    /// semester/session for this account (discovery has not landed).
    SemesterNeeded,
    /// The student said no (or wasn't there to ask): the ERP session stayed on the phone.
    ConsentDenied,
    /// The student hasn't let this install share their registration number with the server
    /// (`remote/regno.rs`): no server identity is taken.
    RegnoNotShared,
    /// Invite-only is active on the server and this student isn't on the allowlist.
    NotInvited {
        reason: String,
    },
    /// This phone has no forwarding address, or the server deleted it: an OTP wait on it ends.
    ForwardingOff {
        kind: ForwardingOffKind,
        reason: String,
    },
    /// Paused by a remote kill-switch (for example, ERP changed a page layout on this build).
    /// Extra metadata (`notice_id`, `fix_build`, `update_url`) lives on `ShellView.client_config.paused_scopes`.
    FeaturePaused {
        scope: String,
        title: String,
        reason: String,
    },
    Other {
        reason: String,
    },
}

impl std::fmt::Display for CoreError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Offline => formatter.write_str("offline"),
            Self::InvalidCredentials => formatter.write_str("invalid credentials"),
            Self::NotSignedIn => formatter.write_str("not signed in"),
            Self::PasswordLocked => formatter.write_str("Couldn't unlock your saved password."),
            Self::SemesterNeeded => formatter.write_str("Current term not found yet."),
            Self::ConsentDenied => {
                formatter.write_str("Not sent: your ERP sign-in stays on this phone.")
            }
            Self::RegnoNotShared => {
                formatter.write_str("Not shared: your registration number stays on the phone.")
            }
            Self::ErpUnavailable { reason }
            | Self::OtpRequired { reason, .. }
            | Self::OtpRejected { reason, .. }
            | Self::NotInvited { reason }
            | Self::ForwardingOff { reason, .. }
            | Self::FeaturePaused { reason, .. }
            | Self::Other { reason } => formatter.write_str(reason),
        }
    }
}

impl std::error::Error for CoreError {}

impl CoreError {
    /// Converts a [`ErpError`] using the device's connectivity state: when the device has a
    /// validated internet connection, a transport failure reaching ERP is an outage on ERP's
    /// side ([`Self::ErpUnavailable`]), not [`Self::Offline`].
    pub fn from_erp(error: ErpError, internet_validated: bool) -> Self {
        match error {
            ErpError::NetworkError if internet_validated => Self::ErpUnavailable {
                reason: "ERP can't be reached right now".into(),
            },
            error => Self::from(error),
        }
    }

    /// A sanitized slug for logs: a static string naming the failure class,
    /// never any part of `reason` (which can carry a page name, a layout
    /// detail, a URL or worse). A classified [`Self::Other`] logs its class
    /// (`session_expired`, `locked_out`, …), so a semester refresh that died
    /// on an expired session no longer logs the same `Other`/`Unexpected`
    /// as a parse bug.
    pub fn log_slug(&self) -> &'static str {
        match self {
            Self::Offline => "offline",
            Self::ErpUnavailable { .. } => "erp_unavailable",
            Self::InvalidCredentials => "invalid_credentials",
            Self::OtpRequired { .. } => "otp_required",
            Self::OtpRejected { .. } => "otp_rejected",
            Self::NotSignedIn => "not_signed_in",
            Self::PasswordLocked => "password_locked",
            Self::SemesterNeeded => "semester_needed",
            Self::ConsentDenied => "consent_denied",
            Self::RegnoNotShared => "regno_not_shared",
            Self::NotInvited { .. } => "not_invited",
            Self::ForwardingOff { .. } => "forwarding_off",
            Self::FeaturePaused { .. } => "feature_paused",
            Self::Other { reason } => classify_other(reason).map_or("other", |class| class.slug()),
        }
    }

    /// The variant's name, for logs.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Offline => "Offline",
            Self::ErpUnavailable { .. } => "ErpUnavailable",
            Self::InvalidCredentials => "InvalidCredentials",
            Self::OtpRequired { .. } => "OtpRequired",
            Self::OtpRejected { .. } => "OtpRejected",
            Self::NotSignedIn => "NotSignedIn",
            Self::PasswordLocked => "PasswordLocked",
            Self::SemesterNeeded => "SemesterNeeded",
            Self::ConsentDenied => "ConsentDenied",
            Self::RegnoNotShared => "RegnoNotShared",
            Self::NotInvited { .. } => "NotInvited",
            Self::ForwardingOff { .. } => "ForwardingOff",
            Self::FeaturePaused { .. } => "FeaturePaused",
            Self::Other { .. } => "Other",
        }
    }
}

impl From<ErpError> for CoreError {
    fn from(error: ErpError) -> Self {
        match error {
            ErpError::NetworkError => Self::Offline,
            ErpError::ErpUnavailable(reason) => Self::ErpUnavailable { reason },
            ErpError::InvalidCredentials => Self::InvalidCredentials,
            ErpError::OTPRequired(reason, issued_at) => Self::OtpRequired {
                reason,
                issued_at: Some(issued_at),
            },
            ErpError::OtpExpired(reason) => Self::OtpRejected {
                kind: OtpRejection::Expired,
                reason,
            },
            error => Self::Other {
                reason: error.to_string(),
            },
        }
    }
}

#[cfg(feature = "ffi")]
impl From<boltffi::UnexpectedFfiCallbackError> for CoreError {
    fn from(_error: boltffi::UnexpectedFfiCallbackError) -> Self {
        // As in `host`'s Transport/Secret errors: the callback's message is
        // platform exception text and can embed the request URL, a cookie
        // or an OTP; `reason` is shown to the student for server flows and
        // logged, so it must never carry that text verbatim.
        Self::Other {
            reason: "callback failed".into(),
        }
    }
}

impl From<std::io::Error> for CoreError {
    fn from(error: std::io::Error) -> Self {
        Self::Other {
            reason: error.to_string(),
        }
    }
}

/// A failure the core already understands, carried only as a student-worded
/// [`CoreError::Other`] reason: the manual-sign-in refusal, the attempt
/// gate's lockout/cooldown, term discovery naming no semester (or
/// conflicting / unusable labels, or its label pages failing to fetch
/// vs parse), a stale semester pick, an ERP layout the parser no
/// longer recognises. There is
/// no typed variant for these (adding one is an FFI change), so
/// [`Problem::of`] used to swallow every one of them into the generic
/// "Something went wrong" — a dead session on the semester picker looked
/// like an app bug and offered no sign-in action. The producers' opening
/// words are the contract (session.rs `manual_sign_in_needed` /
/// `erp_client_error`, lib.rs `fetch_semesters` / `select_semester`,
/// cache_io's `term_undiscovered` and layout guard, the `ErpError`
/// displays in erp-proto/page-proto): match those prefixes exactly, then
/// show a canonical message built here — the reason itself is never echoed,
/// so a layout detail or page name riding in it stays out of the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OtherClass {
    SessionExpired,
    PasswordExpired,
    CaptchaRequired,
    CaptchaWrong,
    LockedOut,
    CoolingDown,
    SemesterUnnamed,
    TermConflict,
    TermInvalid,
    TermDiscoveryFetchFailed,
    TermDiscoveryParseFailed,
    TermDiscoveryFailed,
    StaleSemesterPick,
    LayoutChanged,
}

impl OtherClass {
    fn slug(self) -> &'static str {
        match self {
            Self::SessionExpired => "session_expired",
            Self::PasswordExpired => "password_expired",
            Self::CaptchaRequired => "captcha_required",
            Self::CaptchaWrong => "captcha_wrong",
            Self::LockedOut => "locked_out",
            Self::CoolingDown => "cooling_down",
            Self::SemesterUnnamed => "semester_unnamed",
            Self::TermConflict => "term_conflict",
            Self::TermInvalid => "term_invalid",
            Self::TermDiscoveryFetchFailed => "term_discovery_fetch_failed",
            Self::TermDiscoveryParseFailed => "term_discovery_parse_failed",
            Self::TermDiscoveryFailed => "term_discovery_failed",
            Self::StaleSemesterPick => "stale_semester_pick",
            Self::LayoutChanged => "layout_changed",
        }
    }
}

/// The class of a core-owned `Other` reason, if it is one. Matching is on
/// the opening words only, case- and whitespace-insensitively (one producer
/// literal carries a run of spaces mid-sentence): an internal error that
/// merely mentions a captcha or a lockout deeper in its text stays generic.
fn classify_other(reason: &str) -> Option<OtherClass> {
    use OtherClass as C;
    let text = reason
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    let class = if text.starts_with("your erp sign-in expired")
        || text.starts_with("your erp session expired")
        || text.starts_with("erp ended the session right after signing in")
    {
        C::SessionExpired
    } else if text.starts_with("your erp password has expired") {
        C::PasswordExpired
    } else if text.starts_with("that captcha was incorrect")
        || text.starts_with("the captcha answer was incorrect")
    {
        C::CaptchaWrong
    } else if text.starts_with("erp needs the captcha")
        || text.starts_with("captcha verification required")
    {
        C::CaptchaRequired
    } else if text.starts_with("your erp account is locked") {
        C::LockedOut
    } else if text.starts_with("too many attempts") {
        C::CoolingDown
    } else if text.starts_with("erp didn't name your current semester")
        || text.starts_with("erp did not show the current session/semester")
    {
        C::SemesterUnnamed
    } else if text.starts_with("erp pages disagree on the current ") {
        C::TermConflict
    } else if text.starts_with("erp's ") && text.contains(" page printed an unusable current ") {
        C::TermInvalid
    } else if text.starts_with("couldn't fetch the erp pages that name your current term") {
        C::TermDiscoveryFetchFailed
    } else if text.starts_with("couldn't read the erp pages that name your current term") {
        C::TermDiscoveryParseFailed
    } else if text.starts_with("couldn't check the erp pages that name your current term") {
        C::TermDiscoveryFailed
    } else if text.starts_with("that semester isn't available anymore") {
        C::StaleSemesterPick
    } else if (text.starts_with("couldn't read the erp ") && text.contains(" page:"))
        || text.starts_with("couldn't read erp's response")
        || text.starts_with("couldn't read your registration number from erp")
        || (text.starts_with("erp's ") && text.contains("page did not match the known layout"))
        || text == "invalid response from server"
        || text == "invalid response from server."
    {
        C::LayoutChanged
    } else {
        return None;
    };
    Some(class)
}

/// The wait a lockout/cooldown reason names ("…Try again in 42 seconds."),
/// re-read as a number so the message can be rebuilt canonically instead of
/// echoing the reason. `None` when it names none (or an absurd one).
fn wait_seconds(reason: &str) -> Option<u64> {
    let text = reason.to_lowercase();
    let rest = text.split("try again in ").nth(1)?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits
        .parse::<u64>()
        .ok()
        .filter(|wait| *wait > 0 && *wait <= 7 * 24 * 60 * 60)
}

/// How a [`Problem`] looks. `SemesterNeeded`: the current term was not found yet;
/// semester screens degrade in place with a retry instead of a toast.
/// `ConsentDenied`: the student said no to sending their ERP cookie (or their registration
/// number); no toast, only the problem view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum ProblemKind {
    Offline,
    ErpDown,
    SignInNeeded,
    OtpNeeded,
    OtpRejected,
    SemesterNeeded,
    ConsentDenied,
    InviteRequired,
    FeaturePaused,
    Unexpected,
}

/// `title` and `message` (says what to do), and the `flow` it happened in. `user_initiated`: the
/// student asked for the work (a pull, a button, a retry, a submit); false for automatic work
/// (auto refresh, the sweep), which toasts only with Show background errors
/// ([`Problem::toasts`]).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct Problem {
    pub kind: ProblemKind,
    pub title: String,
    pub message: String,
    pub flow: String,
    pub retryable: bool,
    pub user_initiated: bool,
    /// For [`ProblemKind::FeaturePaused`], the exact kill-switch scope that fired.
    pub scope: Option<String>,
}

const ERP_DOWN: &str = "This is on ERP's side, not your connection. Try again in a few minutes.";

// No "open Details" here: Details opens the Inspector flow log, which is
// debug-only (DeveloperGate blocks it in release), so in a release build
// that sentence sent the student to a button that does not exist.
const UNEXPECTED: &str = "Something went wrong. Try again in a moment — if it keeps happening, update MITAOE Mate and try again.";

impl Problem {
    fn new(kind: ProblemKind, title: &str, message: impl Into<String>, flow: &str) -> Self {
        Self {
            kind,
            title: title.into(),
            message: message.into(),
            flow: flow.into(),
            retryable: true,
            user_initiated: true,
            scope: None,
        }
    }

    fn not_retryable(mut self) -> Self {
        self.retryable = false;
        self
    }

    /// `error` in flow `flow`. `server`: the call went to our server, not ERP, so its failures
    /// don't blame ERP.
    pub fn of(error: &CoreError, flow: &str, server: bool) -> Self {
        use ProblemKind as K;
        let p = |kind, title, message: &str| Self::new(kind, title, message, flow);
        let or = |text: &str, fallback: &str| {
            let text = text.trim();
            if text.is_empty() { fallback } else { text }.to_owned()
        };
        match error {
            CoreError::Offline => p(
                K::Offline,
                "No internet connection",
                &format!(
                    "Couldn't reach {}. Check your internet connection and try again.",
                    if server { "MITAOE Mate" } else { "ERP" }
                ),
            ),
            // ERP's reason ("Gateway timeout", "ERP returned 502") is for the log, not the student.
            CoreError::ErpUnavailable { .. } => p(K::ErpDown, "ERP isn't responding", ERP_DOWN),
            CoreError::InvalidCredentials => p(
                K::SignInNeeded,
                "ERP sign-in failed",
                "ERP didn't accept your saved password. Update it in Settings → Your account.",
            )
            .not_retryable(),
            CoreError::NotSignedIn => p(
                K::SignInNeeded,
                "Sign in again",
                "You've been signed out of ERP. Sign in again to continue.",
            )
            .not_retryable(),
            CoreError::PasswordLocked => p(
                K::Unexpected,
                "Couldn't unlock your password",
                "Your phone didn't unlock the saved password just now. Try again in a moment.",
            ),
            CoreError::OtpRequired { .. } => p(
                K::OtpNeeded,
                "Verify your sign-in",
                "Enter the OTP ERP sent to your registered email.",
            ),
            CoreError::OtpRejected { reason, .. } => p(
                K::OtpRejected,
                "OTP not accepted",
                &or(
                    reason,
                    "That OTP didn't work. Check the code, or ask for a new one, and try again.",
                ),
            ),
            // MITAOE's ERP prints the current term; there is no semester
            // to choose and no Settings picker to send the student to.
            // Retryable: re-fetching is how the term gets discovered.
            CoreError::SemesterNeeded => p(
                K::SemesterNeeded,
                "Current term not found yet",
                "We couldn't read a current semester or session from your ERP account yet. Try again, or open the ERP to check your account.",
            ),
            CoreError::ConsentDenied => p(
                K::ConsentDenied,
                "Not sent",
                "Your ERP sign-in stays on this phone.",
            ),
            // A "Not now" on the registration number's sheet: as quiet as the session's no.
            CoreError::RegnoNotShared => p(
                K::ConsentDenied,
                "Not shared",
                "Share your registration number with MITAOE Mate to use this feature. Turn it on in Settings → Your account.",
            ),
            CoreError::NotInvited { reason } => p(
                K::InviteRequired,
                "Invite required",
                &or(
                    reason,
                    "MITAOE Mate server features are currently invite-only. Your registration number isn't on the invite list yet.",
                ),
            )
            .not_retryable(),
            CoreError::FeaturePaused {
                scope,
                title,
                reason,
            } => {
                let mut problem = p(
                    K::FeaturePaused,
                    &or(title, "Temporarily paused"),
                    &or(
                        reason,
                        "This feature is temporarily paused. Please check back soon.",
                    ),
                )
                .not_retryable();
                let trimmed = scope.trim();
                if !trimmed.is_empty() {
                    problem.scope = Some(trimmed.to_owned());
                }
                problem
            }
            CoreError::Other { reason } if server => p(
                K::Unexpected,
                "Something went wrong",
                &or(reason, UNEXPECTED),
            ),
            // A core-owned reason (see `OtherClass`) gets its own kind,
            // title and next step instead of the generic text. The
            // sign-in classes are `SignInNeeded`, which is what makes the
            // banner/view offer "Sign in again" where the screen provides
            // it; they are not retryable, because re-running the fetch
            // cannot revive a dead session or solve a captcha, and a
            // credential replay is exactly what must not happen. Lockout
            // and cooldown deliberately get no sign-in action — signing in
            // again inside the wait is what extends a lockout — only the
            // wait itself, rebuilt from the number the reason named.
            CoreError::Other { reason } => match classify_other(reason) {
                Some(OtherClass::SessionExpired) => p(
                    K::SignInNeeded,
                    "Sign in again",
                    "Your ERP sign-in expired. Sign in again to continue.",
                )
                .not_retryable(),
                Some(OtherClass::PasswordExpired) => p(
                    K::SignInNeeded,
                    "Change your ERP password",
                    "Your ERP password has expired. Change it on the ERP portal, then sign in again.",
                )
                .not_retryable(),
                Some(OtherClass::CaptchaRequired) => p(
                    K::SignInNeeded,
                    "Enter the captcha",
                    "ERP needs the captcha from its login page. Sign in again and enter it.",
                )
                .not_retryable(),
                Some(OtherClass::CaptchaWrong) => p(
                    K::SignInNeeded,
                    "Captcha not accepted",
                    "That captcha was incorrect. Sign in again and enter the new one.",
                )
                .not_retryable(),
                Some(OtherClass::LockedOut) => p(
                    K::Unexpected,
                    "ERP account locked",
                    &match wait_seconds(reason) {
                        Some(wait) => format!(
                            "Your ERP account is locked. Try again in {wait} seconds — don't keep trying before then."
                        ),
                        None => "Your ERP account is locked. Try again later or contact the college office.".into(),
                    },
                ),
                Some(OtherClass::CoolingDown) => p(
                    K::Unexpected,
                    "Too many attempts",
                    &match wait_seconds(reason) {
                        Some(wait) => format!(
                            "ERP is pausing sign-in attempts. Wait {wait} seconds, then try again."
                        ),
                        None => "ERP is pausing sign-in attempts. Wait a bit, then try again.".into(),
                    },
                ),
                // Every current-term discovery failure is
                // `SemesterNeeded`: that kind no longer means a picker
                // (MITAOE's term is fixed by ERP), it means the term is
                // not discovered yet — screens degrade in place, no
                // toast, and Try again re-runs semester reconciliation
                // before the page refresh. The titles/messages below
                // still say which way discovery failed, and `log_slug`
                // names it exactly; none echoes the reason.
                Some(OtherClass::SemesterUnnamed) => p(
                    K::SemesterNeeded,
                    "Couldn't find your semester",
                    "ERP didn't name your current semester. Open Course Registered in ERP once, then try again.",
                ),
                Some(OtherClass::TermConflict) => p(
                    K::SemesterNeeded,
                    "ERP pages disagree on your term",
                    "ERP pages named different current terms, so MITAOE Mate didn't guess. Try again, or open the ERP to check your account.",
                ),
                Some(OtherClass::TermInvalid) => p(
                    K::SemesterNeeded,
                    "Couldn't use ERP's term label",
                    "ERP printed a current-term label MITAOE Mate can't use, so it didn't guess. Try again, or open the ERP to check your account.",
                ),
                Some(OtherClass::TermDiscoveryFetchFailed) => p(
                    K::SemesterNeeded,
                    "Couldn't check your current term",
                    "Couldn't fetch the ERP pages that name your current term. Check your connection and try again.",
                ),
                Some(OtherClass::TermDiscoveryParseFailed) => p(
                    K::SemesterNeeded,
                    "ERP page changed",
                    "Couldn't read the ERP pages that name your current term — their layout may have changed. Try again later; if it keeps happening, update the app.",
                ),
                Some(OtherClass::TermDiscoveryFailed) => p(
                    K::SemesterNeeded,
                    "Couldn't check your current term",
                    "Couldn't check the ERP pages that name your current term. Try again in a moment.",
                ),
                // The pick itself is stale: choosing again is the fix, so
                // this one is `SemesterNeeded` (picker, no toast) and not
                // retryable — retrying the same pick fails the same way.
                Some(OtherClass::StaleSemesterPick) => p(
                    K::SemesterNeeded,
                    "Choose your semester again",
                    "That semester isn't available anymore. Refresh your semesters and pick again.",
                )
                .not_retryable(),
                Some(OtherClass::LayoutChanged) => p(
                    K::Unexpected,
                    "ERP page changed",
                    "MITAOE Mate couldn't read ERP's page — its layout may have changed. Try again later; if it keeps happening, update the app.",
                ),
                None => p(K::Unexpected, "Something went wrong", UNEXPECTED),
            },
            // Forwarding being off does not heal by retrying the same
            // call; it needs setup or a sign-in first. Its reason is a
            // local student-facing sentence naming that step ("Sign in
            // to reconnect…", "set up again…"), not internals: showing
            // the generic unexpected text instead sends the student to
            // report a problem whose fix was already known.
            CoreError::ForwardingOff { kind, reason } => p(
                K::Unexpected,
                "Mail forwarding is off",
                &or(
                    reason,
                    match kind {
                        ForwardingOffKind::NotSetUp => {
                            "Set up mail forwarding in Settings → OTP auto-fill."
                        }
                        ForwardingOffKind::NeedsSignIn => {
                            "Sign in again to reconnect mail forwarding."
                        }
                        ForwardingOffKind::AddressDeleted => {
                            "Your forwarding address was deleted. Set up mail forwarding again to resume."
                        }
                        ForwardingOffKind::DeviceRemoved => {
                            "This phone was removed from your account. Sign in again."
                        }
                    },
                ),
            )
            .not_retryable()
        }
    }

    /// A page that stopped loading before it finished (cancelled, or dropped from the queue).
    pub fn not_loaded(flow: &str) -> Self {
        Self {
            user_initiated: false,
            ..Self::new(
                ProblemKind::Unexpected,
                "Couldn't finish loading",
                "Loading was interrupted. Pull to refresh and try again.",
                flow,
            )
        }
    }

    /// Whether this shows as a toast: never for an OTP, current-term or consent prompt
    /// (they have their own UI), and automatic work's only with `show_background_errors`.
    pub fn toasts(&self, show_background_errors: bool) -> bool {
        !matches!(
            self.kind,
            ProblemKind::SemesterNeeded
                | ProblemKind::OtpNeeded
                | ProblemKind::OtpRejected
                | ProblemKind::ConsentDenied
        ) && (self.user_initiated || show_background_errors)
    }
}

/// [`Problem::of`] for Kotlin, which passes the `CoreException` it caught.
#[cfg_attr(feature = "ffi", boltffi::export)]
pub fn problem_of(error: CoreError, flow: String, server: bool) -> Problem {
    Problem::of(&error, &flow, server)
}

/// [`Problem::toasts`] for Kotlin.
#[cfg_attr(feature = "ffi", boltffi::export)]
pub fn problem_toasts(problem: Problem, show_background_errors: bool) -> bool {
    problem.toasts(show_background_errors)
}

#[cfg(test)]
mod tests;
