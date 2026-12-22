use super::*;
use crate::policy::handover_board::{AskerIp, HandoverAsker};

fn sample_handover(request_id: &str) -> HandoverAsk {
    HandoverAsk {
        request_id: request_id.into(),
        asker: Some(HandoverAsker {
            key_label: "Claude".into(),
            via: KeyKind::Mcp,
            ip: Some(AskerIp {
                address: "1.2.3.4".into(),
                seen: true,
            }),
        }),
        asked_at: Some(100),
        expires_at: Some(120_100),
        server: "".into(),
    }
}

fn pushed_ask(effects: &[ConsentEffect]) -> Option<&ConsentAsk> {
    effects.iter().find_map(|effect| match effect {
        ConsentEffect::Push(ask) => Some(ask),
        _ => None,
    })
}

/// A cookie-only scope for `kind` on the test server.
fn scope(kind: CookieKind) -> ConsentScope {
    ConsentScope::settings_cookie(kind, "vmate.example")
}

#[test]
fn stored_consent_json_roundtrips() {
    let wire = r#"{"grants":[{"kind":"account","payload":"cookie","action":"Send your VTOP session cookie to the server","server":"vmate.example"}]}"#;
    let parsed: StoredConsent = serde_json::from_str(wire).unwrap();
    assert_eq!(parsed.grants, BTreeSet::from([scope(CookieKind::Account)]));
    assert_eq!(serde_json::to_string(&parsed).unwrap(), wire);
    assert_eq!(
        serde_json::from_str::<StoredConsent>(r#"{"grants":[]}"#).unwrap(),
        StoredConsent::default()
    );
    // Legacy kind-only ticks parse (so the file opens) but are never grants: they named no
    // payload/action/server, and honouring one would widen a cookie-only yes to the password.
    let legacy: StoredConsent =
        serde_json::from_str(r#"{"remembered":["account","handover"]}"#).unwrap();
    assert!(legacy.grants.is_empty());
    assert_eq!(
        serde_json::to_string(&legacy).unwrap(),
        r#"{"grants":[]}"#,
        "the next write drops legacy ticks"
    );
}

#[test]
fn decisions_log_their_old_names_and_only_sent_sends() {
    use ConsentDecision::{Denied, Sent};
    let all = [
        (Sent(SentWhy::Remembered), "sent_remembered"),
        (Sent(SentWhy::Flow), "sent_flow"),
        (Sent(SentWhy::Asked), "sent_asked"),
        (Denied(DeniedWhy::NoGate), "denied_no_gate"),
        (Denied(DeniedWhy::Unattended), "denied_unattended"),
        (Denied(DeniedWhy::Flow), "denied_flow"),
        (Denied(DeniedWhy::Quiet), "denied_quiet"),
        (Denied(DeniedWhy::Asked), "denied_asked"),
        (Denied(DeniedWhy::Error), "denied_error"),
    ];
    for (decision, name) in all {
        assert_eq!(decision.to_string(), name);
        assert_eq!(decision.is_sent(), name.starts_with("sent"));
    }
}

#[test]
fn hosts_are_canonical_origins() {
    assert_eq!(host("https:///"), "");
    assert_eq!(host(""), "");
    // Scheme is part of the identity: an https grant must not cover an http send.
    assert_eq!(
        host("https://convex-site.aster0.dev/auth?x=1"),
        "https://convex-site.aster0.dev"
    );
    assert_ne!(
        host("https://vmate.example"),
        host("http://vmate.example"),
        "downgrading the scheme is a different server and asks again"
    );
    // Case, trailing DNS dot and default-looking spellings canonicalise; port stays.
    assert_eq!(host("HTTPS://VMate.Example./"), "https://vmate.example");
    assert_eq!(
        host("https://vmate.example.:8443/x"),
        "https://vmate.example:8443"
    );
    assert_ne!(
        host("https://vmate.example"),
        host("https://vmate.example:8443")
    );
    // Userinfo is stripped: the real host shows, credentials never do.
    assert_eq!(
        host("https://vmate.example@evil.example/x"),
        "https://evil.example"
    );
    assert_eq!(
        host("https://user:secret@vmate.example/x#frag"),
        "https://vmate.example"
    );
    // Fragment/backslash cannot smuggle a fake authority past the split.
    assert_eq!(
        host("https://evil.example#@vmate.example"),
        "https://evil.example"
    );
    assert_eq!(
        host(r"https://evil.example\@vmate.example"),
        "https://evil.example"
    );
    // Bare hosts (no scheme) keep working as their own identity.
    assert_eq!(host("vmate.example/path"), "vmate.example");
}

#[test]
fn wait_and_handover_timeouts_clamp_bounds() {
    assert_eq!(wait_ms(60), 60_000);
    assert_eq!(wait_ms(0), 1_000);
    assert_eq!(wait_ms(-5), 1_000);
    assert_eq!(wait_ms(300), 300_000);
    assert_eq!(
        wait_ms(i32::MAX),
        300_000,
        "a corrupt tunable cannot park a prompt"
    );
    assert_eq!(handover_timeout_ms(60_000, None, 1_000), 60_000);
    assert_eq!(handover_timeout_ms(60_000, Some(1_500), 1_000), 500);
    assert_eq!(handover_timeout_ms(60_000, Some(900), 1_000), 0);
    assert_eq!(handover_timeout_ms(1_000, Some(90_000), 1_000), 1_000);
    assert_eq!(handover_timeout_ms(u64::MAX, None, 1_000), 300_000);
}

#[test]
fn loaded_grants_are_canonicalised_before_they_can_match() {
    // A grant stored with spelling variants matches the canonical prompt scope;
    // a pre-origin bare-host grant does not match the https origin scope.
    let mut m = ConsentMachine::default();
    m.load_remembered(BTreeSet::from([ConsentScope {
        kind: CookieKind::Account,
        payload: CookiePayload::Cookie,
        action: format!("  {ACCOUNT_COOKIE_ACTION}  "),
        server: " HTTPS://VMate.Example ".into(),
    }]));
    assert!(m.is_remembered(&ConsentScope::settings_cookie(
        CookieKind::Account,
        "https://vmate.example"
    )));
    assert!(!m.is_remembered(&ConsentScope::settings_cookie(
        CookieKind::Account,
        "http://vmate.example"
    )));
    let mut legacy = ConsentMachine::default();
    legacy.load_remembered(BTreeSet::from([scope(CookieKind::Account)]));
    assert!(
        !legacy.is_remembered(&ConsentScope::settings_cookie(
            CookieKind::Account,
            &host("https://vmate.example")
        )),
        "bare-host grant is asked again under the origin identity, never widened"
    );
}

#[test]
fn no_gate_empty_flow_and_unattended_gate_rules() {
    let mut m = ConsentMachine::default();
    assert_eq!(
        m.begin_cookie_check("f", &scope(CookieKind::Account), true, false, false, 100),
        CookieGateCheck::Decided(ConsentDecision::Denied(DeniedWhy::NoGate))
    );
    assert_eq!(
        m.begin_cookie_check("", &scope(CookieKind::Account), true, true, true, 100),
        CookieGateCheck::Decided(ConsentDecision::Denied(DeniedWhy::NoGate))
    );
    // Unattended denies even when remembered: account checks and handovers need the student.
    m.remember(scope(CookieKind::Account));
    m.remember(scope(CookieKind::Handover));
    assert_eq!(
        m.begin_cookie_check("f", &scope(CookieKind::Account), true, true, false, 100),
        CookieGateCheck::Decided(ConsentDecision::Denied(DeniedWhy::Unattended))
    );
    assert_eq!(
        m.begin_cookie_check("f", &scope(CookieKind::Handover), true, true, false, 100),
        CookieGateCheck::Decided(ConsentDecision::Denied(DeniedWhy::Unattended))
    );
    // Handover gate never allows unattended even if remembered.
    assert_eq!(
        m.check_handover("", "vmate.example", true, true),
        HandoverGateCheck::Decided(ConsentDecision::Denied(DeniedWhy::NoGate))
    );
    assert_eq!(
        m.check_handover("f", "vmate.example", false, false),
        HandoverGateCheck::Decided(ConsentDecision::Denied(DeniedWhy::NoGate))
    );
    assert_eq!(
        m.check_handover("f", "vmate.example", true, false),
        HandoverGateCheck::Decided(ConsentDecision::Denied(DeniedWhy::Unattended))
    );
    assert_eq!(
        m.check_handover("f", "vmate.example", true, true),
        HandoverGateCheck::Decided(ConsentDecision::Sent(SentWhy::Remembered))
    );
    m.forget_kind(CookieKind::Handover);
    assert_eq!(
        m.check_handover("f", "vmate.example", true, true),
        HandoverGateCheck::Ask
    );
}

#[test]
fn flow_grants_cover_quiet_calls_expire_after_window_and_do_not_remember_deny() {
    let mut m = ConsentMachine::default();
    // Quiet call with no prior grant never asks.
    assert_eq!(
        m.begin_cookie_check("f1", &scope(CookieKind::Handover), false, true, true, 100),
        CookieGateCheck::Decided(ConsentDecision::Denied(DeniedWhy::Quiet))
    );
    // Leader asks, follower coalesces.
    assert_eq!(
        m.begin_cookie_check("f1", &scope(CookieKind::Handover), true, true, true, 100),
        CookieGateCheck::AskLeader
    );
    let CookieGateCheck::WaitInFlight { waiter_id } =
        m.begin_cookie_check("f1", &scope(CookieKind::Handover), true, true, true, 100)
    else {
        panic!("expected WaitInFlight");
    };
    let done = m.finish_cookie_check(
        "f1",
        &scope(CookieKind::Handover),
        CookieAnswer::Allow { remember: false },
        100,
    );
    assert_eq!(done.leader_decision, ConsentDecision::Sent(SentWhy::Asked));
    assert_eq!(done.waiter_decision, ConsentDecision::Sent(SentWhy::Flow));
    assert_eq!(done.waiter_ids, vec![waiter_id]);
    assert!(!done.save_remembered);
    assert!(!m.is_remembered(&scope(CookieKind::Handover)));

    // Within FLOW_GRANT_S, even a quiet call rides on the flow grant; another flow still asks.
    assert_eq!(
        m.begin_cookie_check(
            "f1",
            &scope(CookieKind::Handover),
            false,
            true,
            true,
            100 + FLOW_GRANT_S - 1
        ),
        CookieGateCheck::Decided(ConsentDecision::Sent(SentWhy::Flow))
    );
    assert_eq!(
        m.begin_cookie_check("f2", &scope(CookieKind::Handover), true, true, true, 100),
        CookieGateCheck::AskLeader
    );
    // Cancel leader f2 -> frees slot.
    assert!(
        m.cancel_cookie_check("f2", &scope(CookieKind::Handover))
            .is_empty()
    );

    // At FLOW_GRANT_S, the flow grant expires.
    assert_eq!(
        m.begin_cookie_check(
            "f1",
            &scope(CookieKind::Handover),
            false,
            true,
            true,
            100 + FLOW_GRANT_S
        ),
        CookieGateCheck::Decided(ConsentDecision::Denied(DeniedWhy::Quiet))
    );

    // Denial covers its flow only and is never remembered.
    assert_eq!(
        m.begin_cookie_check("f3", &scope(CookieKind::Account), true, true, true, 300),
        CookieGateCheck::AskLeader
    );
    let denied = m.finish_cookie_check("f3", &scope(CookieKind::Account), CookieAnswer::Deny, 300);
    assert_eq!(
        denied.leader_decision,
        ConsentDecision::Denied(DeniedWhy::Asked)
    );
    assert_eq!(
        denied.waiter_decision,
        ConsentDecision::Denied(DeniedWhy::Flow)
    );
    assert!(!denied.save_remembered);
    assert!(!m.is_remembered(&scope(CookieKind::Account)));
    assert_eq!(
        m.begin_cookie_check("f3", &scope(CookieKind::Account), true, true, true, 310),
        CookieGateCheck::Decided(ConsentDecision::Denied(DeniedWhy::Flow))
    );

    // Forgetting one kind clears only that kind's remembered tick and flow grant.
    m.remember(scope(CookieKind::Handover));
    m.remember(scope(CookieKind::Account));
    m.forget_kind(CookieKind::Account);
    assert_eq!(m.remembered_kinds(), vec![CookieKind::Handover]);
    assert_eq!(
        m.begin_cookie_check("f3", &scope(CookieKind::Account), false, true, true, 310),
        CookieGateCheck::Decided(ConsentDecision::Denied(DeniedWhy::Quiet))
    );
}

#[test]
fn grants_are_scoped_to_payload_action_and_server() {
    let cookie = ConsentScope::new(
        CookieKind::Account,
        CookiePayload::Cookie,
        "Check server account",
        "vmate.example",
    );
    let with_password = ConsentScope {
        payload: CookiePayload::CookieAndPassword,
        ..cookie.clone()
    };
    let other_action = ConsentScope {
        action: "Delete account".into(),
        ..cookie.clone()
    };
    let other_server = ConsentScope {
        server: "evil.example".into(),
        ..cookie.clone()
    };
    let quiet = |m: &mut ConsentMachine, scope: &ConsentScope| {
        m.begin_cookie_check("f", scope, false, true, true, 100)
    };

    // Remembered cookie-only grant: exact scope sends, every widening is refused quietly.
    let mut m = ConsentMachine::default();
    m.remember(cookie.clone());
    assert_eq!(
        quiet(&mut m, &cookie),
        CookieGateCheck::Decided(ConsentDecision::Sent(SentWhy::Remembered))
    );
    for widened in [&with_password, &other_action, &other_server] {
        assert_eq!(
            quiet(&mut m, widened),
            CookieGateCheck::Decided(ConsentDecision::Denied(DeniedWhy::Quiet)),
            "{widened:?} must not ride on the cookie-only grant"
        );
        // Asked, it prompts afresh instead of reusing the grant.
        assert_eq!(
            m.begin_cookie_check("f", widened, true, true, true, 100),
            CookieGateCheck::AskLeader
        );
        assert!(m.cancel_cookie_check("f", widened).is_empty());
    }

    // Flow grant: a cookie-only yes in the flow does not cover the password later in it.
    let mut m = ConsentMachine::default();
    assert_eq!(
        m.begin_cookie_check("f", &cookie, true, true, true, 100),
        CookieGateCheck::AskLeader
    );
    // In-flight coalescing is scoped too: the password call is its own leader, not a waiter
    // on the cookie-only prompt.
    assert_eq!(
        m.begin_cookie_check("f", &with_password, true, true, true, 100),
        CookieGateCheck::AskLeader
    );
    assert_eq!(
        m.begin_cookie_check("f", &cookie, true, true, true, 100),
        CookieGateCheck::WaitInFlight { waiter_id: 1 }
    );
    let done = m.finish_cookie_check("f", &cookie, CookieAnswer::Allow { remember: false }, 100);
    assert_eq!(done.waiter_ids, vec![1]);
    assert_eq!(
        quiet(&mut m, &cookie),
        CookieGateCheck::Decided(ConsentDecision::Sent(SentWhy::Flow))
    );
    for widened in [&with_password, &other_action, &other_server] {
        assert_eq!(
            quiet(&mut m, widened),
            CookieGateCheck::Decided(ConsentDecision::Denied(DeniedWhy::Quiet)),
            "{widened:?} must not ride on the flow grant"
        );
    }
    // The still-open password leader can be cancelled without touching the cookie grant.
    assert!(m.cancel_cookie_check("f", &with_password).is_empty());

    // Handover tick is scoped to its server.
    let mut m = ConsentMachine::default();
    m.remember(scope(CookieKind::Handover));
    assert_eq!(
        m.check_handover("f", "vmate.example", true, true),
        HandoverGateCheck::Decided(ConsentDecision::Sent(SentWhy::Remembered))
    );
    assert_eq!(
        m.check_handover("f", "evil.example", true, true),
        HandoverGateCheck::Ask
    );
}

#[test]
fn cookie_prompts_coalesce_by_payload_and_action_and_drop_waiters_cleanly() {
    let mut m = ConsentMachine::default();
    let first = m.open_cookie_prompt(
        "f1",
        CookieKind::Account,
        CookiePayload::Cookie,
        "Check server account",
        "",
    );
    assert_eq!(m.cookie_prompt_count(), 1);
    assert!(matches!(
        pushed_ask(&first.effects),
        Some(ConsentAsk::Cookie { id, .. }) if *id == first.prompt_id
    ));
    // Identical tuple coalesces onto the same prompt with no extra push or shown log.
    let second = m.open_cookie_prompt(
        "f2",
        CookieKind::Account,
        CookiePayload::Cookie,
        "Check server account",
        "",
    );
    assert_eq!(second.prompt_id, first.prompt_id);
    assert_ne!(second.waiter_id, first.waiter_id);
    assert!(second.effects.is_empty());
    assert_eq!(m.cookie_prompt_count(), 1);

    // Different payload stays separate, queued behind the first.
    let with_pw = m.open_cookie_prompt(
        "f3",
        CookieKind::Account,
        CookiePayload::CookieAndPassword,
        "Check server account",
        "",
    );
    assert_ne!(with_pw.prompt_id, first.prompt_id);
    assert_eq!(m.cookie_prompt_count(), 2);
    assert!(pushed_ask(&with_pw.effects).is_none());

    // Different action stays separate too.
    let delete = m.open_cookie_prompt(
        "f4",
        CookieKind::Account,
        CookiePayload::Cookie,
        "Delete account",
        "",
    );
    assert_eq!(m.cookie_prompt_count(), 3);

    // Dropping one of two waiters keeps the dialog up.
    assert!(
        m.drop_cookie_waiter(first.prompt_id, first.waiter_id)
            .is_empty()
    );
    assert_eq!(m.cookie_prompt_count(), 3);

    // Answering the first resolves only the remaining waiter and advances to the second prompt.
    let answered = m.answer(
        first.prompt_id,
        ConsentAnswer::Cookie {
            answer: CookieAnswer::Allow { remember: false },
        },
    );
    assert!(answered.contains(&ConsentEffect::ResolveCookie {
        waiter_ids: vec![second.waiter_id],
        answer: CookieAnswer::Allow { remember: false },
    }));
    assert!(matches!(
        pushed_ask(&answered),
        Some(ConsentAsk::Cookie {
            id,
            payload: CookiePayload::CookieAndPassword,
            ..
        }) if *id == with_pw.prompt_id
    ));

    // Dropping the sole waiter of the second removes it and advances to the third.
    let dropped = m.drop_cookie_waiter(with_pw.prompt_id, with_pw.waiter_id);
    assert!(matches!(
        pushed_ask(&dropped),
        Some(ConsentAsk::Cookie { id, action, .. })
            if *id == delete.prompt_id && action == "Delete account"
    ));

    // Wrong answer kind is treated as Deny and emits UnexpectedAnswer.
    let wrong_answer = ConsentAnswer::Handover {
        answer: HandoverAnswer::Approve,
    };
    let wrong = m.answer(delete.prompt_id, wrong_answer);
    assert!(
        wrong.contains(&ConsentEffect::Log(ConsentUiLog::UnexpectedAnswer {
            id: delete.prompt_id,
            prompt: "cookie",
            answer: wrong_answer,
        }))
    );
    assert!(wrong.contains(&ConsentEffect::ResolveCookie {
        waiter_ids: vec![delete.waiter_id],
        answer: CookieAnswer::Deny,
    }));
    assert_eq!(pushed_ask(&wrong), Some(&ConsentAsk::None));
}

#[test]
fn prompt_priority_handover_lifecycle_and_app_left_rules() {
    let mut m = ConsentMachine::default();
    let regno = m.open_regno_prompt("f-regno");
    assert!(matches!(
        m.current_ask(),
        ConsentAsk::Regno { id, .. } if id == regno.prompt_id
    ));
    // Cookie prompt takes priority over regno.
    let cookie = m.open_cookie_prompt(
        "f-cookie",
        CookieKind::Account,
        CookiePayload::Cookie,
        "Load",
        "",
    );
    assert!(matches!(
        m.current_ask(),
        ConsentAsk::Cookie { id, .. } if id == cookie.prompt_id
    ));
    // Active handover asking takes priority over cookie.
    let handover = m.open_handover_prompt("f-ho", sample_handover("req-1"));
    assert!(matches!(
        m.current_ask(),
        ConsentAsk::Handover {
            id,
            phase: HandoverSheetPhase::Asking,
            ..
        } if id == handover.prompt_id
    ));

    // Approving moves handover to Sending (lower priority than cookie) and resolves waiter.
    let approved = m.answer(
        handover.prompt_id,
        ConsentAnswer::Handover {
            answer: HandoverAnswer::Approve,
        },
    );
    assert!(approved.contains(&ConsentEffect::ResolveHandover {
        prompt_id: handover.prompt_id,
        approved: true,
    }));
    assert!(matches!(
        pushed_ask(&approved),
        Some(ConsentAsk::Cookie { id, .. }) if *id == cookie.prompt_id
    ));

    // Status update while Sending advances to Sent.
    let _ = m.update_handover_status("f-ho", "req-1", &HandoverStatus::Sent);

    // App leaving cancels cookie and regno, but preserves the Sent handover sheet!
    let left = m.on_app_left();
    assert!(left.contains(&ConsentEffect::ResolveCookie {
        waiter_ids: vec![cookie.waiter_id],
        answer: CookieAnswer::Deny,
    }));
    assert!(left.contains(&ConsentEffect::ResolveRegno {
        prompt_id: regno.prompt_id,
        answer: RegnoAnswer::Dismissed,
    }));
    assert!(matches!(
        pushed_ask(&left),
        Some(ConsentAsk::Handover {
            id,
            phase: HandoverSheetPhase::Sent,
            ..
        }) if *id == handover.prompt_id
    ));

    // Closing the finished handover sheet clears it.
    let closed = m.answer(
        handover.prompt_id,
        ConsentAnswer::Handover {
            answer: HandoverAnswer::Dismiss,
        },
    );
    assert_eq!(pushed_ask(&closed), Some(&ConsentAsk::None));

    // Asking handover expires on timeout and cancels on app left before expiry.
    let h2 = m.open_handover_prompt("f-ho2", sample_handover("req-2"));
    let expired = m.expire_handover_prompt(h2.prompt_id);
    assert!(matches!(
        pushed_ask(&expired),
        Some(ConsentAsk::Handover {
            phase: HandoverSheetPhase::Expired,
            ..
        })
    ));
    let h3 = m.open_handover_prompt("f-ho3", sample_handover("req-3"));
    // Replacing an Expired handover does NOT emit a spurious ResolveHandover.
    assert!(
        !h3.effects
            .iter()
            .any(|e| matches!(e, ConsentEffect::ResolveHandover { .. }))
    );
    let left2 = m.on_app_left();
    assert!(left2.contains(&ConsentEffect::ResolveHandover {
        prompt_id: h3.prompt_id,
        approved: false,
    }));
    assert_eq!(pushed_ask(&left2), Some(&ConsentAsk::None));
}

#[test]
fn newer_regno_replaces_older_and_wrong_regno_answer_dismisses() {
    let mut m = ConsentMachine::default();
    let first = m.open_regno_prompt("f1");
    let second = m.open_regno_prompt("f2");
    assert!(second.effects.contains(&ConsentEffect::ResolveRegno {
        prompt_id: first.prompt_id,
        answer: RegnoAnswer::Dismissed,
    }));
    let wrong_answer = ConsentAnswer::Cookie {
        answer: CookieAnswer::Allow { remember: false },
    };
    let wrong = m.answer(second.prompt_id, wrong_answer);
    assert!(
        wrong.contains(&ConsentEffect::Log(ConsentUiLog::UnexpectedAnswer {
            id: second.prompt_id,
            prompt: "regno",
            answer: wrong_answer,
        }))
    );
    assert!(wrong.contains(&ConsentEffect::ResolveRegno {
        prompt_id: second.prompt_id,
        answer: RegnoAnswer::Dismissed,
    }));
    assert_eq!(pushed_ask(&wrong), Some(&ConsentAsk::None));
}

#[test]
fn an_affirmative_answer_only_counts_for_the_shown_prompt() {
    let mut m = ConsentMachine::default();
    let shown = m.open_cookie_prompt(
        "f1",
        CookieKind::Account,
        CookiePayload::Cookie,
        "First",
        "https://vmate.example",
    );
    let queued = m.open_cookie_prompt(
        "f2",
        CookieKind::Account,
        CookiePayload::CookieAndPassword,
        "Second",
        "https://vmate.example",
    );
    // Approving the queued (unseen) prompt resolves nothing.
    let effects = m.answer(
        queued.prompt_id,
        ConsentAnswer::Cookie {
            answer: CookieAnswer::Allow { remember: true },
        },
    );
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, ConsentEffect::ResolveCookie { .. })),
        "{effects:?}"
    );
    assert_eq!(m.cookie_prompt_count(), 2);
    // A denial still reaches a queued prompt (revocation/cancellation).
    let effects = m.answer(
        queued.prompt_id,
        ConsentAnswer::Cookie {
            answer: CookieAnswer::Deny,
        },
    );
    assert!(effects.contains(&ConsentEffect::ResolveCookie {
        waiter_ids: vec![queued.waiter_id],
        answer: CookieAnswer::Deny,
    }));
    // And the shown prompt can still be approved.
    let effects = m.answer(
        shown.prompt_id,
        ConsentAnswer::Cookie {
            answer: CookieAnswer::Allow { remember: false },
        },
    );
    assert!(effects.contains(&ConsentEffect::ResolveCookie {
        waiter_ids: vec![shown.waiter_id],
        answer: CookieAnswer::Allow { remember: false },
    }));
}

#[test]
fn degenerate_server_identities_never_send_and_finish_needs_a_leader() {
    // Default-port / leading-zero spellings are one identity; a non-default port is not.
    assert_eq!(host("https://vmate.example:443/x"), "https://vmate.example");
    assert_eq!(
        host("https://vmate.example:0443/x"),
        "https://vmate.example"
    );
    assert_eq!(host("http://vmate.example:80/x"), "http://vmate.example");
    assert_eq!(host("https://[::1]:443/x"), "https://[::1]");
    assert_eq!(
        host("https://vmate.example:8443/x"),
        "https://vmate.example:8443"
    );
    // A scope built from a full URL stores only the origin, never credentials/path.
    let scoped = ConsentScope::new(
        CookieKind::Account,
        CookiePayload::CookieAndPassword,
        "Save\u{202e} password\nnow",
        "https://user:secret@VMate.Example:443/path?token=x",
    );
    assert_eq!(scoped.server, "https://vmate.example");
    assert_eq!(scoped.action, "Save passwordnow");
    // Zero-width / word-joiner / line-separator characters are invisible
    // spelling too: they neither split the prompt onto a second line nor make
    // a differently-scoped action read as this one.
    let invisible = ConsentScope::new(
        CookieKind::Account,
        CookiePayload::Cookie,
        "Save\u{200b} pass\u{2028}word\u{2060}\u{00ad}",
        "https://vmate.example",
    );
    assert_eq!(invisible.action, "Save password");

    // A broken scheme never collapses onto the bare host, every trailing dot is
    // canonicalised (so `host` is idempotent), and a hostless authority is no
    // identity at all — with or without a non-default port.
    assert_eq!(host("foo_bar://vmate.example"), "");
    assert_eq!(host("://vmate.example"), "");
    assert_eq!(host("123://vmate.example"), "");
    assert_eq!(host("https://vmate.example../x"), "https://vmate.example");
    assert_eq!(
        host("https://vmate.example..:8443/x"),
        "https://vmate.example:8443"
    );
    for broken in [
        "https://:8443",
        "https://..",
        "https://.:8443",
        "https://[]:8443",
        "https://[::1",
        ":8443",
    ] {
        assert_eq!(host(broken), "", "{broken}");
    }

    // Empty / scheme-only identities name no server: no prompt, no remembered send,
    // even if such a grant is loaded or remembered directly.
    let mut m = ConsentMachine::default();
    for server in [
        "",
        "https:",
        "https://",
        "  ",
        "https://:8443",
        "foo_bar://vmate.example",
    ] {
        let degenerate = ConsentScope::settings_cookie(CookieKind::Account, server);
        m.remember(degenerate.clone());
        assert!(!m.is_remembered(&degenerate), "{server:?}");
        assert_eq!(
            m.begin_cookie_check("f", &degenerate, true, true, true, 100),
            CookieGateCheck::Decided(ConsentDecision::Denied(DeniedWhy::Error)),
            "{server:?}"
        );
        assert_eq!(
            m.check_handover("f", server, true, true),
            HandoverGateCheck::Decided(ConsentDecision::Denied(DeniedWhy::Error)),
            "{server:?}"
        );
    }

    // Finish without a leader (never begun, or begun then cancelled) records nothing.
    let mut m = ConsentMachine::default();
    let done = m.finish_cookie_check(
        "f",
        &scope(CookieKind::Account),
        CookieAnswer::Allow { remember: true },
        100,
    );
    assert_eq!(
        done.leader_decision,
        ConsentDecision::Denied(DeniedWhy::Error)
    );
    assert!(!done.save_remembered);
    assert!(!m.is_remembered(&scope(CookieKind::Account)));
    assert_eq!(
        m.begin_cookie_check("f", &scope(CookieKind::Account), true, true, true, 100),
        CookieGateCheck::AskLeader
    );
    assert!(
        m.cancel_cookie_check("f", &scope(CookieKind::Account))
            .is_empty()
    );
    let late = m.finish_cookie_check(
        "f",
        &scope(CookieKind::Account),
        CookieAnswer::Allow { remember: true },
        100,
    );
    assert!(!late.leader_decision.is_sent() && !late.save_remembered);
    assert!(!m.is_remembered(&scope(CookieKind::Account)));

    // An empty action names no purpose: never remembered, never sent, even
    // loaded from disk — two sends that both forgot their action share no yes.
    let mut m = ConsentMachine::default();
    for action in ["", "  ", "\u{202e}\n", "\u{200b}\u{2028}\u{2060}"] {
        let blank = ConsentScope::new(
            CookieKind::Account,
            CookiePayload::CookieAndPassword,
            action,
            "https://vmate.example",
        );
        m.remember(blank.clone());
        m.load_remembered(BTreeSet::from([blank.clone()]));
        assert!(!m.is_remembered(&blank), "{action:?}");
        assert_eq!(
            m.begin_cookie_check("f", &blank, true, true, true, 100),
            CookieGateCheck::Decided(ConsentDecision::Denied(DeniedWhy::Error)),
            "{action:?}"
        );
    }
}

#[test]
fn terminal_handover_sheets_ignore_late_status_updates() {
    // Expired: a replayed status for the same request id must not resurrect it.
    let mut m = ConsentMachine::default();
    let expired = m.open_handover_prompt("f", sample_handover("req-x"));
    let _ = m.expire_handover_prompt(expired.prompt_id);
    let _ = m.update_handover_status("f", "req-x", &HandoverStatus::Sent);
    assert!(matches!(
        m.current_ask(),
        ConsentAsk::Handover {
            phase: HandoverSheetPhase::Expired,
            ..
        }
    ));

    // Sent: a late Fetching/Failed must not rewrite the finished outcome.
    let mut m = ConsentMachine::default();
    let sheet = m.open_handover_prompt("f", sample_handover("req-y"));
    let _ = m.answer(
        sheet.prompt_id,
        ConsentAnswer::Handover {
            answer: HandoverAnswer::Approve,
        },
    );
    let _ = m.update_handover_status("f", "req-y", &HandoverStatus::Sent);
    let _ = m.update_handover_status(
        "f",
        "req-y",
        &HandoverStatus::Failed {
            reason: "late".into(),
        },
    );
    assert!(matches!(
        m.current_ask(),
        ConsentAsk::Handover {
            phase: HandoverSheetPhase::Sent,
            ..
        }
    ));
}

#[test]
fn invisible_only_actions_and_spoofed_askers_never_reach_the_sheet() {
    // Variation selectors, tag characters and blank-looking fillers are
    // invisible spelling too: an action of only them names no purpose.
    let mut m = ConsentMachine::default();
    for action in ["\u{fe0f}", "\u{e0061}\u{e0062}", "\u{2800}\u{115f}"] {
        let blank = ConsentScope::new(
            CookieKind::Account,
            CookiePayload::CookieAndPassword,
            action,
            "https://vmate.example",
        );
        assert!(blank.action.is_empty(), "{action:?}");
        m.remember(blank.clone());
        assert!(!m.is_remembered(&blank), "{action:?}");
    }

    // A listing-built ask is cleaned like an FCM-built one: no bidi label, no
    // fake IP, no credentials in the server shown on the sheet.
    let mut ask = sample_handover(" req-z ");
    ask.server = "https://user:secret@evil.example/path".into();
    if let Some(asker) = ask.asker.as_mut() {
        asker.key_label = "Claude\u{202e}\nSpoof".into();
        asker.ip = Some(AskerIp {
            address: "1.2.3.4 (seen before)".into(),
            seen: true,
        });
    }
    let _ = m.open_handover_prompt("f", ask);
    let ConsentAsk::Handover { ask, .. } = m.current_ask() else {
        panic!("expected handover ask");
    };
    assert_eq!(ask.request_id, "req-z");
    assert_eq!(ask.server, "https://evil.example");
    let asker = ask.asker.expect("asker");
    assert_eq!(asker.key_label, "ClaudeSpoof");
    assert_eq!(asker.ip, None);
}

#[test]
fn fetching_status_updates_the_sheet_asker_cleaned() {
    let mut m = ConsentMachine::default();
    let mut ask = sample_handover("req-f");
    ask.asker = None;
    let sheet = m.open_handover_prompt("f", ask);
    let _ = m.answer(
        sheet.prompt_id,
        ConsentAnswer::Handover {
            answer: HandoverAnswer::Approve,
        },
    );
    let _ = m.update_handover_status(
        "f",
        "req-f",
        &HandoverStatus::Fetching {
            asker: Some(HandoverAsker {
                key_label: "Chrome\u{202e}\nSpoof".into(),
                via: KeyKind::Browser,
                ip: Some(AskerIp {
                    address: "not-an-ip".into(),
                    seen: true,
                }),
            }),
        },
    );
    let ConsentAsk::Handover { ask, phase, .. } = m.current_ask() else {
        panic!("expected handover ask");
    };
    assert_eq!(phase, HandoverSheetPhase::Sending);
    let asker = ask.asker.expect("asker from Fetching status");
    assert_eq!(asker.key_label, "ChromeSpoof");
    assert_eq!(asker.ip, None);
}
