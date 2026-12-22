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
