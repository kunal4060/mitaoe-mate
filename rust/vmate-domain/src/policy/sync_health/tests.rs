use super::*;

fn refused(code: &str) -> PauseReason {
    PauseReason::GmailRefused {
        code: Some(code.into()),
    }
}

fn off(kind: Option<ForwardingOffKind>) -> PauseReason {
    PauseReason::ForwardingOff { kind }
}

fn paused(reason: PauseReason) -> SyncHealth {
    SyncHealth::Paused { reason }
}

fn active(otp_misses: u32) -> SyncHealth {
    SyncHealth::Active { otp_misses }
}

#[test]
fn parses_saved_values() {
    assert_eq!(active(0), SyncHealth::parse(None, 0));
    assert_eq!(active(1), SyncHealth::parse(None, 1));
    assert_eq!(active(0), SyncHealth::parse(Some(""), -3));
    assert_eq!(
        paused(PauseReason::NoCode),
        SyncHealth::parse(Some("no_code"), 1)
    );
    assert_eq!(
        paused(PauseReason::GmailRefused { code: None }),
        SyncHealth::parse(Some("gmail_refused"), 0)
    );
    assert_eq!(
        paused(off(None)),
        SyncHealth::parse(Some("forwarding_off"), 0)
    );
    assert_eq!(
        paused(PauseReason::OtpFailed),
        SyncHealth::parse(Some("something new"), 0)
    );
}

#[test]
fn pause_reason_stored_roundtrip() {
    let all = [
        PauseReason::NotSetUp,
        PauseReason::GmailReconnect,
        PauseReason::GmailRefused { code: None },
        refused("invalid_grant"),
        PauseReason::NoCode,
        PauseReason::CodeRefused,
        off(None),
        off(Some(ForwardingOffKind::NotSetUp)),
        off(Some(ForwardingOffKind::NeedsSignIn)),
        off(Some(ForwardingOffKind::AddressDeleted)),
        off(Some(ForwardingOffKind::DeviceRemoved)),
        PauseReason::PasswordRejected,
        PauseReason::OtpFailed,
    ];
    for reason in all {
        assert_eq!(reason, PauseReason::parse(&reason.id()));
        let (saved, misses) = paused(reason.clone()).stored();
        assert_eq!(paused(reason), SyncHealth::parse(saved.as_deref(), misses));
    }
    let (saved, misses) = active(1).stored();
    assert_eq!(active(1), SyncHealth::parse(saved.as_deref(), misses));
    // An unreachable active count saves as the clamped count parse reads.
    assert_eq!(active(99).stored(), (None, 1));
    assert_eq!(active(u32::MAX).stored(), (None, 1));
}

#[test]
fn texts_name_the_reason() {
    assert_eq!(
        "Gmail blocked access. Reconnect Gmail in Settings → OTP auto-fill.",
        refused("invalid_grant").text()
    );
    assert!(!refused("invalid_grant").text().contains("invalid_grant"));
    assert!(!refused("http_500").text().contains("http_500"));
    assert_eq!(
        "Gmail blocked access. Reconnect Gmail to resume.",
        PauseReason::GmailRefused { code: None }.text()
    );
    assert_eq!(
        "This phone was removed from your account. Sign in again",
        off(Some(ForwardingOffKind::DeviceRemoved)).text()
    );
    assert_eq!(
        "Your forwarding address was deleted. Set up mail forwarding again to resume.",
        off(Some(ForwardingOffKind::AddressDeleted)).text()
    );
    assert_eq!(
        "Sign in to VTOP to reconnect mail forwarding.",
        off(Some(ForwardingOffKind::NeedsSignIn)).text()
    );
    assert_eq!(
        "Mail forwarding is off",
        off(Some(ForwardingOffKind::NotSetUp)).text()
    );
    assert_eq!(
        "VTOP didn't accept your password. Update it in Your account.",
        PauseReason::PasswordRejected.text()
    );
    assert_eq!(
        "Couldn't auto-fill the OTP. Check your OTP auto-fill settings.",
        PauseReason::OtpFailed.text()
    );
}

#[test]
fn two_missed_codes_in_a_row_pause() {
    let once = SyncHealth::OK.after_otp(Some(PauseReason::NoCode));
    assert_eq!(active(1), once);
    assert_eq!(
        paused(PauseReason::NoCode),
        once.clone().after_otp(Some(PauseReason::NoCode))
    );
    assert_eq!(once, once.clone().after_otp(None));
    assert_eq!(
        paused(PauseReason::CodeRefused),
        once.after_otp(Some(PauseReason::CodeRefused))
    );
    assert_eq!(
        paused(PauseReason::NoCode),
        paused(refused("invalid_grant")).after_otp(Some(PauseReason::NoCode))
    );
}

#[test]
fn resumes_only_for_what_was_fixed() {
    let gmail = paused(refused("invalid_grant"));
    assert_eq!(SyncHealth::OK, gmail.resumed_if(SyncResume::Gmail));
    let password = paused(PauseReason::PasswordRejected);
    assert_eq!(password, password.clone().resumed_if(SyncResume::Gmail));
    assert_eq!(
        SyncHealth::OK,
        password.resumed_if(SyncResume::PasswordRejected)
    );
    assert_eq!(active(1), active(1).resumed_if(SyncResume::Gmail));
}

#[test]
fn saved_gmail_code_is_canonical_and_misses_never_wrap() {
    assert_eq!(
        paused(PauseReason::GmailRefused { code: None }),
        SyncHealth::parse(Some("gmail_refused:"), 0)
    );
    assert_eq!(
        paused(refused("invalid_grant")),
        SyncHealth::parse(Some("gmail_refused:  invalid_grant  "), 0)
    );
    assert_eq!(
        paused(PauseReason::NoCode),
        active(u32::MAX).after_otp(Some(PauseReason::NoCode))
    );
}

#[test]
fn non_token_gmail_codes_are_not_persisted_verbatim() {
    for raw in [
        "future code",
        "future\ncode",
        "code:extra",
        "_leading",
        &"x".repeat(65),
    ] {
        assert_eq!(
            PauseReason::GmailRefused {
                code: Some(raw.into())
            }
            .id(),
            "gmail_refused",
            "{raw:?}"
        );
        assert_eq!(
            SyncHealth::parse(Some(&format!("gmail_refused:{raw}")), 0),
            paused(PauseReason::GmailRefused { code: None }),
            "{raw:?}"
        );
    }
    assert_eq!(refused("invalid_grant").id(), "gmail_refused:invalid_grant");
}

#[test]
fn padded_saved_ids_and_unreachable_miss_counts_are_canonicalised() {
    assert_eq!(
        paused(PauseReason::NoCode),
        SyncHealth::parse(Some("  no_code "), 0)
    );
    // Whitespace-only is not paused, and a huge active count clamps to one
    // short of the pause threshold instead of sitting active forever.
    assert_eq!(active(1), SyncHealth::parse(Some("   "), i32::MAX));
    assert_eq!(active(1), SyncHealth::parse(None, 99));
    assert_eq!(
        paused(PauseReason::ForwardingOff {
            kind: Some(ForwardingOffKind::NeedsSignIn)
        }),
        SyncHealth::parse(Some("forwarding_off: needs_sign_in "), 0)
    );
}
