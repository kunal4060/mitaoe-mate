use super::*;

fn other(reason: &str) -> CoreError {
    CoreError::Other {
        reason: reason.into(),
    }
}

fn down(reason: &str) -> CoreError {
    CoreError::ErpUnavailable {
        reason: reason.into(),
    }
}

fn rejected(reason: &str) -> CoreError {
    CoreError::OtpRejected {
        kind: OtpRejection::Wrong,
        reason: reason.into(),
    }
}

fn kind(error: CoreError) -> ProblemKind {
    Problem::of(&error, "f1", false).kind
}

#[test]
fn every_core_error_has_a_kind() {
    use ProblemKind as K;
    assert_eq!(kind(CoreError::Offline), K::Offline);
    assert_eq!(kind(down("ERP returned 502")), K::ErpDown);
    assert_eq!(kind(CoreError::InvalidCredentials), K::SignInNeeded);
    assert_eq!(kind(CoreError::NotSignedIn), K::SignInNeeded);
    let otp = CoreError::OtpRequired {
        reason: "otp sent".into(),
        issued_at: None,
    };
    assert_eq!(kind(otp), K::OtpNeeded);
    assert_eq!(kind(rejected("Invalid OTP")), K::OtpRejected);
    assert_eq!(kind(CoreError::SemesterNeeded), K::SemesterNeeded);
    assert_eq!(
        kind(CoreError::NotInvited {
            reason: "Invite needed".into()
        }),
        K::InviteRequired
    );
    assert_eq!(kind(other("parse error")), K::Unexpected);
    // ForwardingOff's reason is the known fix in student words; it must
    // reach the student, not the generic unexpected text.
    let off = CoreError::ForwardingOff {
        kind: ForwardingOffKind::NeedsSignIn,
        reason: "Sign in again to reconnect mail forwarding.".into(),
    };
    let off = Problem::of(&off, "f1", false);
    assert_eq!(off.kind, K::Unexpected);
    assert_eq!(off.title, "Mail forwarding is off");
    assert_eq!(off.message, "Sign in again to reconnect mail forwarding.");
    assert!(!off.retryable, "forwarding off does not heal by retrying");
    // A blank reason falls back to the kind's own guidance.
    let blank = Problem::of(
        &CoreError::ForwardingOff {
            kind: ForwardingOffKind::AddressDeleted,
            reason: "  ".into(),
        },
        "f1",
        false,
    );
    assert!(blank.message.contains("Set up mail forwarding again"));
    let paused = CoreError::FeaturePaused {
        scope: "erp_login".into(),
        title: "Sign-in paused on this version".into(),
        reason: "Update MITAOE Mate to sign in safely.".into(),
    };
    assert_eq!(paused.kind(), "FeaturePaused");
    assert_eq!(paused.to_string(), "Update MITAOE Mate to sign in safely.");
    let paused_problem = Problem::of(&paused, "f2", false);
    assert_eq!(paused_problem.kind, K::FeaturePaused);
    assert_eq!(paused_problem.scope.as_deref(), Some("erp_login"));
    assert_eq!(paused_problem.title, "Sign-in paused on this version");
    assert_eq!(
        paused_problem.message,
        "Update MITAOE Mate to sign in safely."
    );
    assert!(!paused_problem.retryable);
    assert!(paused_problem.toasts(false));
    let bg_paused = Problem {
        user_initiated: false,
        ..paused_problem
    };
    assert!(!bg_paused.toasts(false));
    assert!(bg_paused.toasts(true));
}

#[test]
fn carries_the_flow_and_retryable() {
    let p = Problem::of(&CoreError::Offline, "abc123", false);
    assert_eq!(p.flow, "abc123");
    assert!(p.retryable);
    assert!(!Problem::of(&CoreError::InvalidCredentials, "x", false).retryable);
    assert!(!Problem::of(&CoreError::NotSignedIn, "x", false).retryable);
}

#[test]
fn erp_down_keeps_erps_reason_out_of_the_message() {
    for reason in ["ERP returned 502.", "  Gateway timeout...  ", "  "] {
        let p = Problem::of(&down(reason), "f", false);
        assert_eq!(
            (p.title.as_str(), p.message.as_str()),
            ("ERP isn't responding", ERP_DOWN)
        );
    }
}

#[test]
fn otp_rejected_shows_erp_text_or_a_default() {
    assert_eq!(
        Problem::of(&rejected(" Invalid OTP "), "f", false).message,
        "Invalid OTP"
    );
    assert!(
        Problem::of(&rejected(""), "f", false)
            .message
            .starts_with("That OTP didn't work")
    );
}

#[test]
fn only_user_initiated_problems_toast_unless_background_errors_are_on() {
    let offline = Problem::of(&CoreError::Offline, "f", false);
    let otp = Problem::of(
        &CoreError::OtpRequired {
            reason: "otp sent".into(),
            issued_at: None,
        },
        "f",
        false,
    );
    let background = |p: &Problem| Problem {
        user_initiated: false,
        ..p.clone()
    };
    assert!(offline.toasts(false));
    assert!(!background(&offline).toasts(false));
    assert!(!otp.toasts(false));
    assert!(background(&offline).toasts(true));
    assert!(!background(&otp).toasts(true));
}

#[test]
fn unexpected_never_shows_internals() {
    let p = Problem::of(&other("serde: missing field `x` at line 3"), "f", false);
    assert!(!p.message.contains("serde"));
}

#[test]
fn server_failures_blame_the_server_and_keep_their_flow() {
    let offline = Problem::of(&CoreError::Offline, "s1", true);
    assert_eq!(offline.flow, "s1");
    assert!(offline.message.contains("MITAOE Mate") && !offline.message.contains("ERP"));
    assert_eq!(
        Problem::of(&other(" Proof rejected "), "s2", true).message,
        "Proof rejected"
    );
    assert!(
        Problem::of(&other(""), "s3", true)
            .message
            .starts_with("Something went wrong")
    );
}

#[test]
fn server_other_shows_reason() {
    let server = Problem::of(&other("Rate limited"), "s", true);
    assert_eq!(
        (server.title.as_str(), server.message.as_str()),
        ("Something went wrong", "Rate limited")
    );
    let erp = Problem::of(&other("Rate limited"), "s", false);
    assert_eq!(
        (erp.title.as_str(), erp.message.as_str()),
        ("Something went wrong", UNEXPECTED)
    );
}

#[test]
fn not_loaded_is_quiet_and_retryable() {
    let p = Problem::not_loaded("f");
    assert_eq!(p.title, "Couldn't finish loading");
    assert_eq!(
        p.message,
        "Loading was interrupted. Pull to refresh and try again."
    );
    assert!(p.retryable && !p.user_initiated);
    assert!(!p.toasts(false));
}

#[test]
fn from_erp_classifies_network_error_using_connectivity() {
    assert_eq!(
        CoreError::from_erp(ErpError::NetworkError, false),
        CoreError::Offline
    );
    let outage = CoreError::from_erp(ErpError::NetworkError, true);
    assert!(matches!(outage, CoreError::ErpUnavailable { .. }));
    assert_eq!(Problem::of(&outage, "f", false).kind, ProblemKind::ErpDown);
    // Other errors are unaffected by connectivity.
    assert_eq!(
        CoreError::from_erp(ErpError::InvalidCredentials, true),
        CoreError::InvalidCredentials
    );
    assert_eq!(
        CoreError::from_erp(ErpError::ErpUnavailable("503".into()), false),
        CoreError::ErpUnavailable {
            reason: "503".into()
        }
    );
}

#[test]
fn core_owned_reasons_are_not_swallowed_into_something_went_wrong() {
    use ProblemKind as K;
    // The exact producer wordings (session.rs, lib.rs, cache_io, the
    // ErpError displays): each gets its own kind/title/next step, and the
    // sign-in classes are SignInNeeded — the kind the banner/view key the
    // "Sign in again" action on — and not retryable.
    let cases: &[(&str, K, &str, bool, &str)] = &[
        (
            "Your ERP sign-in expired. Sign in again to continue.",
            K::SignInNeeded,
            "Sign in again",
            false,
            "session_expired",
        ),
        (
            "Your ERP sign-in expired.",
            K::SignInNeeded,
            "Sign in again",
            false,
            "session_expired",
        ),
        (
            "ERP ended the session right after signing in",
            K::SignInNeeded,
            "Sign in again",
            false,
            "session_expired",
        ),
        (
            "Your ERP password has expired. Change it on the ERP portal.",
            K::SignInNeeded,
            "Change your ERP password",
            false,
            "password_expired",
        ),
        (
            "ERP needs the captcha from its login page. Enter it to sign in.",
            K::SignInNeeded,
            "Enter the captcha",
            false,
            "captcha_required",
        ),
        (
            "Captcha verification required",
            K::SignInNeeded,
            "Enter the captcha",
            false,
            "captcha_required",
        ),
        (
            "That captcha was incorrect. Enter the new one.",
            K::SignInNeeded,
            "Captcha not accepted",
            false,
            "captcha_wrong",
        ),
        (
            "The captcha answer was incorrect",
            K::SignInNeeded,
            "Captcha not accepted",
            false,
            "captcha_wrong",
        ),
        // Current-term discovery failures align on SemesterNeeded
        // (in-place retry, no toast, Try again reconciles the
        // semester first), each with its own slug: unnamed vs
        // conflicting vs unusable labels vs label pages that failed
        // to fetch vs parse vs neither cleanly.
        (
            "ERP didn't name your current semester. Try again in a moment.",
            K::SemesterNeeded,
            "Couldn't find your semester",
            true,
            "semester_unnamed",
        ),
        (
            "ERP did not show the current session/semester for course_registered yet. Open Course Registered in ERP once, then refresh.",
            K::SemesterNeeded,
            "Couldn't find your semester",
            true,
            "semester_unnamed",
        ),
        (
            "ERP pages disagree on the current semester (course_registered vs attendance); refusing to guess the current term. Refresh and try again.",
            K::SemesterNeeded,
            "ERP pages disagree on your term",
            true,
            "term_conflict",
        ),
        (
            "ERP's timetable page printed an unusable current session label; refusing to guess the current term.",
            K::SemesterNeeded,
            "Couldn't use ERP's term label",
            true,
            "term_invalid",
        ),
        (
            "Couldn't fetch the ERP pages that name your current term. Check your connection and try again.",
            K::SemesterNeeded,
            "Couldn't check your current term",
            true,
            "term_discovery_fetch_failed",
        ),
        (
            "Couldn't read the ERP pages that name your current term — their layout may have changed. Try again later; if it keeps happening, update the app.",
            K::SemesterNeeded,
            "ERP page changed",
            true,
            "term_discovery_parse_failed",
        ),
        (
            "Couldn't check the ERP pages that name your current term. Try again in a moment.",
            K::SemesterNeeded,
            "Couldn't check your current term",
            true,
            "term_discovery_failed",
        ),
        (
            "That semester isn't available anymore. Refresh your semesters and try again.",
            K::SemesterNeeded,
            "Choose your semester again",
            false,
            "stale_semester_pick",
        ),
        (
            "Couldn't read the ERP attendance page: no table with id=grid",
            K::Unexpected,
            "ERP page changed",
            true,
            "layout_changed",
        ),
        (
            "ERP's attendance page did not match the known layout; the saved copy was kept.",
            K::Unexpected,
            "ERP page changed",
            true,
            "layout_changed",
        ),
        (
            "Couldn't read ERP's response.",
            K::Unexpected,
            "ERP page changed",
            true,
            "layout_changed",
        ),
    ];
    for (reason, kind, title, retryable, slug) in cases {
        let error = other(reason);
        let p = Problem::of(&error, "f", false);
        assert_eq!(
            (p.kind, p.title.as_str(), p.retryable),
            (*kind, *title, *retryable),
            "{reason}"
        );
        assert_ne!(p.message, UNEXPECTED, "{reason}");
        assert_eq!(error.log_slug(), *slug, "{reason}");
    }
    // The stale pick is a picker problem: no toast, like SemesterNeeded.
    let stale = Problem::of(
        &other("That semester isn't available anymore. Refresh your semesters and try again."),
        "f",
        false,
    );
    assert!(!stale.toasts(true));
    // The unnamed semester must not claim the picker fixes it, and
    // discovery failures degrade in place: no toast, retryable.
    let unnamed = Problem::of(
        &other("ERP didn't name your current semester. Try again in a moment."),
        "f",
        false,
    );
    assert!(unnamed.message.contains("Course Registered"));
    assert!(!unnamed.toasts(true));
    // A secret riding after a term-failure prefix reaches neither the
    // message nor the slug.
    let conflict = other(
        "ERP pages disagree on the current semester (course_registered vs attendance); cookie=secret otp=482913",
    );
    let p = Problem::of(&conflict, "f", false);
    assert!(!p.message.contains("secret") && !p.message.contains("482913"));
    assert_eq!(conflict.log_slug(), "term_conflict");
}

#[test]
fn lockout_and_cooldown_name_the_wait_without_a_sign_in_action() {
    // No SignInNeeded: signing in again inside the wait extends a lockout.
    let locked = other("Your ERP account is locked. Try again in 900 seconds.");
    let p = Problem::of(&locked, "f", false);
    assert_eq!(p.kind, ProblemKind::Unexpected);
    assert_eq!(p.title, "ERP account locked");
    assert!(p.message.contains("900 seconds"), "{}", p.message);
    assert_eq!(locked.log_slug(), "locked_out");
    // The gate's no-wait literal carries a run of spaces mid-sentence.
    let locked = other(
        "Your ERP account is locked. Try again later or                                  contact the college office.",
    );
    let p = Problem::of(&locked, "f", false);
    assert!(p.message.contains("college office"), "{}", p.message);
    assert_eq!(locked.log_slug(), "locked_out");
    let cooling = other("Too many attempts. Try again in 42 seconds.");
    let p = Problem::of(&cooling, "f", false);
    assert_eq!(p.title, "Too many attempts");
    assert!(p.message.contains("42 seconds"), "{}", p.message);
    assert_eq!(cooling.log_slug(), "cooling_down");
    // An absurd wait is not echoed back as fact.
    let absurd = Problem::of(
        &other("Too many attempts. Try again in 999999999 seconds."),
        "f",
        false,
    );
    assert!(!absurd.message.contains("999999999"), "{}", absurd.message);
}

#[test]
fn classified_messages_and_slugs_never_echo_the_reason() {
    // A layout detail / page name / secret riding in the reason stays out
    // of both the student message and the log slug.
    let error = other("Couldn't read the ERP attendance page: cookie=secret otp=482913");
    let p = Problem::of(&error, "f", false);
    assert!(!p.message.contains("secret") && !p.message.contains("482913"));
    assert_eq!(error.log_slug(), "layout_changed");
    let error = other("Your ERP sign-in expired. cookie=secret");
    assert!(!Problem::of(&error, "f", false).message.contains("secret"));
    assert_eq!(error.log_slug(), "session_expired");
    // Merely mentioning a class deeper in an internal error is not that
    // class, and its slug is the plain `other`.
    let internal = other("serde: captcha field missing at line 3");
    let p = Problem::of(&internal, "f", false);
    assert_eq!(
        (p.title.as_str(), p.message.as_str()),
        ("Something went wrong", UNEXPECTED)
    );
    assert_eq!(internal.log_slug(), "other");
    // Server reasons keep their existing treatment, classification or not.
    let server = Problem::of(
        &other("Your ERP sign-in expired. Sign in again to continue."),
        "s",
        true,
    );
    assert_eq!(server.kind, ProblemKind::Unexpected);
}

#[test]
fn semester_needed_copy_is_current_term_not_a_picker() {
    // MITAOE's ERP prints the current term; there is no semester to
    // choose and no Settings picker. The copy matches the app's
    // localised noSemesters strings, and retrying is the fix (the
    // re-fetch is how the term gets discovered), so it is retryable
    // and never a toast — semester screens degrade in place.
    let p = Problem::of(&CoreError::SemesterNeeded, "timetable.open", false);
    assert_eq!(p.kind, ProblemKind::SemesterNeeded);
    assert_eq!(p.title, "Current term not found yet");
    assert_eq!(
        p.message,
        "We couldn't read a current semester or session from your ERP account yet. Try again, or open the ERP to check your account."
    );
    assert!(p.retryable);
    assert!(!p.toasts(true));
    for dead_end in ["Choose your semester", "Pick the semester", "Settings"] {
        assert!(
            !p.title.contains(dead_end) && !p.message.contains(dead_end),
            "{dead_end}"
        );
    }
    assert_eq!(
        CoreError::SemesterNeeded.to_string(),
        "Current term not found yet."
    );
}

#[test]
fn unexpected_copy_names_no_debug_only_details() {
    // Details is the Inspector flow log, blocked in release: the generic
    // message must not send a release student to it.
    assert!(!UNEXPECTED.contains("Details"), "{UNEXPECTED}");
    assert_eq!(CoreError::Offline.log_slug(), "offline");
    assert_eq!(CoreError::SemesterNeeded.log_slug(), "semester_needed");
}

#[cfg(feature = "ffi")]
#[test]
fn ffi_callback_text_never_rides_into_the_reason() {
    let error = CoreError::from(boltffi::UnexpectedFfiCallbackError(
        "https://x/?cookie=secret otp=482913".into(),
    ));
    assert_eq!(
        error,
        CoreError::Other {
            reason: "callback failed".into()
        }
    );
}
