use super::*;

const SERVER: &str = "https://";
const REGNO: &str = "22BCE0001";

fn kept(token: &str) -> Refresh {
    Refresh {
        server: SERVER.into(),
        token: token.into(),
        regno: REGNO.into(),
    }
}

fn input<'a>(refresh: Option<&'a Refresh>, allow_proof: bool, now_ms: i64) -> StepInput<'a> {
    StepInput {
        server: SERVER,
        regno: Some(REGNO),
        refresh,
        saved_jwt: None,
        allow_proof,
        now_ms,
    }
}

#[test]
fn ready_jwt_is_reused_until_renew_ahead_then_cleared_before_refresh() {
    let mut machine = AuthMachine::new();
    let refresh = kept("vrt_1");
    let (stamp, effects) = machine.on_issued(
        GrantKind::Refresh,
        SERVER,
        REGNO,
        "jwt-1".into(),
        1_000_000,
        Some("vrt_2".into()),
    );
    assert_eq!(
        stamp,
        Stamp {
            generation: 1,
            jwt_epoch: 1
        }
    );
    assert!(effects.contains(&Effect::SetSocketAuth(Some("jwt-1".into()))));

    // Still fresh: reused with no effects.
    let (step, effects) = machine.next_step(&input(Some(&refresh), true, 900_000));
    assert!(matches!(step, Step::Ready(s) if s == stamp));
    assert!(effects.is_empty());

    // Within RENEW_AHEAD_MS: clears expired socket auth before fetching a new token via refresh.
    let (step, effects) =
        machine.next_step(&input(Some(&refresh), true, 1_000_000 - RENEW_AHEAD_MS));
    assert!(matches!(step, Step::FetchToken(Grant::Refresh(r)) if r.token.expose() == "vrt_1"));
    // Epoch-guarded clears: delayed, they must not land on a newer identity.
    assert_eq!(
        effects,
        vec![Effect::ClearSocketAuth(2), Effect::ClearSavedJwt(2)]
    );
    assert_eq!(machine.socket_jwt(), None);
}

#[test]
fn a_saved_jwt_is_taken_up_after_a_restart_only_while_fresh_and_for_its_student() {
    fn with<'a>(
        saved: &'a Jwt,
        refresh: &'a Refresh,
        regno: &'a str,
        now_ms: i64,
    ) -> StepInput<'a> {
        StepInput {
            server: SERVER,
            regno: Some(regno),
            refresh: Some(refresh),
            saved_jwt: Some(saved),
            allow_proof: false,
            now_ms,
        }
    }
    let saved = Jwt {
        server: SERVER.into(),
        regno: REGNO.into(),
        token: "jwt-saved".into(),
        expires_at_ms: 1_000_000,
    };
    let refresh = kept("");
    let mut machine = AuthMachine::new();
    let (step, effects) = machine.next_step(&with(&saved, &refresh, REGNO, 900_000));
    assert!(matches!(step, Step::Ready(_)));
    assert!(effects.contains(&Effect::SetSocketAuth(Some("jwt-saved".into()))));
    assert_eq!(
        machine.socket_jwt().as_ref().map(|t| t.expose()),
        Some("jwt-saved")
    );

    // Too close to its end, or another student's: renewed instead.
    for (regno, now_ms) in [(REGNO, 1_000_000 - RENEW_AHEAD_MS), ("22BCE0002", 0)] {
        let mut machine = AuthMachine::new();
        let (step, _) = machine.next_step(&with(&saved, &refresh, regno, now_ms));
        assert!(!matches!(step, Step::Ready(_)));
        assert_eq!(machine.socket_jwt(), None);
    }

    // Whitespace inside a saved token is corruption, never a JWT: renewed
    // instead of restored as socket auth.
    let corrupted = Jwt {
        token: "jwt saved".into(),
        ..saved.clone()
    };
    let mut machine = AuthMachine::new();
    let (step, _) = machine.next_step(&with(&corrupted, &refresh, REGNO, 900_000));
    assert!(!matches!(step, Step::Ready(_)));
    assert_eq!(machine.socket_jwt(), None);
}

#[test]
fn a_renewal_without_a_refresh_token_saves_its_jwt_and_still_marks_the_student() {
    let mut machine = AuthMachine::new();
    let (_, effects) =
        machine.on_issued(GrantKind::Refresh, SERVER, REGNO, "jwt-2".into(), 5, None);
    assert!(effects.contains(&Effect::SaveRefresh(Some(kept("")))));
    assert!(effects.contains(&Effect::SaveJwt(Some(Jwt {
        server: SERVER.into(),
        regno: REGNO.into(),
        token: "jwt-2".into(),
        expires_at_ms: 5,
    }))));
}

#[test]
fn trailing_slash_in_server_url_still_matches_refresh_token() {
    let mut machine = AuthMachine::new();
    let refresh = Refresh {
        server: format!("{SERVER}/"),
        token: "vrt_1".into(),
        regno: REGNO.into(),
    };
    let step_in = StepInput {
        server: SERVER,
        regno: Some(REGNO),
        refresh: Some(&refresh),
        saved_jwt: None,
        allow_proof: true,
        now_ms: 0,
    };
    let (step, _) = machine.next_step(&step_in);
    assert!(matches!(step, Step::FetchToken(Grant::Refresh(r)) if r.token.expose() == "vrt_1"));
}

#[test]
fn normalize_server_never_eats_the_scheme_slashes() {
    assert_eq!(normalize_server("https://"), "https://");
    assert_eq!(
        normalize_server("https://example.invalid///"),
        "https://example.invalid"
    );
    assert_eq!(
        normalize_server("  https://example.invalid/  "),
        "https://example.invalid"
    );
    // Scheme and host case never hides a kept token; path case is kept, so
    // deployments differing only there stay different servers.
    assert_eq!(
        normalize_server("HTTPS://Example.Invalid/Prod/"),
        "https://example.invalid/Prod"
    );
    assert!(same_server(
        "https://EXAMPLE.invalid",
        "https://example.invalid/"
    ));
    assert!(!same_server(
        "https://example.invalid/Prod",
        "https://example.invalid/prod"
    ));
    // Default ports and the trailing root dot are the same host; a
    // non-default port is a different server.
    assert!(same_server(
        "https://example.invalid:443/Prod",
        "https://example.invalid./Prod"
    ));
    assert!(same_server("http://127.0.0.1:80", "http://127.0.0.1"));
    assert!(!same_server(
        "https://example.invalid:8443",
        "https://example.invalid"
    ));
    assert!(same_server("https://[::1]:443", "https://[::1]"));
    // Leading-zero ports and a root dot after the port are the same host too.
    assert!(same_server(
        "https://example.invalid:0443",
        "https://example.invalid"
    ));
    assert!(same_server(
        "https://example.invalid:08443",
        "https://example.invalid:8443"
    ));
    assert!(same_server(
        "https://example.invalid:443.",
        "https://example.invalid"
    ));
    assert!(!same_server(
        "https://example.invalid:08443",
        "https://example.invalid"
    ));
    // A port too long to parse still canonicalises its leading zeros.
    assert!(same_server(
        "https://example.invalid:09999999999",
        "https://example.invalid:99999999999"
    ));
    // A slash ending a query or fragment is part of that value, not a
    // path slash: eating it would merge two different server values.
    assert!(!same_server(
        "https://example.invalid/?a=/",
        "https://example.invalid/?a="
    ));
    assert!(!same_server(
        "https://example.invalid/#/",
        "https://example.invalid/#"
    ));
}

#[test]
fn stale_device_removed_never_wipes_a_newer_generation() {
    let mut machine = AuthMachine::new();
    let (old_stamp, _) = machine.on_issued(
        GrantKind::Proof,
        SERVER,
        REGNO,
        "jwt-old".into(),
        1_000_000,
        Some("vrt_old".into()),
    );
    // A new proof replaces the identity, bumping generation.
    let (new_stamp, _) = machine.on_issued(
        GrantKind::Proof,
        SERVER,
        REGNO,
        "jwt-new".into(),
        2_000_000,
        Some("vrt_new".into()),
    );
    assert!(new_stamp.generation > old_stamp.generation);

    // Late device_removed from old generation is ignored.
    let (applied, effects) = machine.on_device_removed(old_stamp.generation);
    assert!(!applied);
    assert!(effects.is_empty());
    assert_eq!(
        machine.socket_jwt().as_ref().map(|t| t.expose()),
        Some("jwt-new")
    );

    // Routine refresh keeps the same generation, so a real device_removed still applies.
    let (refreshed, _) = machine.on_issued(
        GrantKind::Refresh,
        SERVER,
        REGNO,
        "jwt-new-2".into(),
        3_000_000,
        Some("vrt_new_2".into()),
    );
    assert_eq!(refreshed.generation, new_stamp.generation);
    let (applied, effects) = machine.on_device_removed(new_stamp.generation);
    assert!(applied);
    assert!(effects.contains(&Effect::ClearSavedIdentity(4)));
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::ForgetForwarding(4)))
    );
    assert!(effects.contains(&Effect::ClearSocketAuth(4)));
}

#[test]
fn stale_jwt_rejected_does_not_invalidate_a_newer_jwt() {
    let mut machine = AuthMachine::new();
    let (first, _) = machine.on_issued(
        GrantKind::Refresh,
        SERVER,
        REGNO,
        "jwt-1".into(),
        1_000_000,
        Some("vrt_1".into()),
    );
    let (second, _) = machine.on_issued(
        GrantKind::Refresh,
        SERVER,
        REGNO,
        "jwt-2".into(),
        2_000_000,
        Some("vrt_2".into()),
    );
    let (changed, effects) = machine.on_jwt_rejected(Some(first.jwt_epoch));
    assert!(!changed);
    assert!(effects.is_empty());
    assert_eq!(
        machine.socket_jwt().as_ref().map(|t| t.expose()),
        Some("jwt-2")
    );

    let (changed, effects) = machine.on_jwt_rejected(Some(second.jwt_epoch));
    assert!(changed);
    assert_eq!(
        effects,
        vec![Effect::ClearSocketAuth(3), Effect::ClearSavedJwt(3)]
    );
    assert_eq!(machine.socket_jwt(), None);
}

#[test]
fn transient_token_error_keeps_refresh_while_refused_drops_it() {
    let mut machine = AuthMachine::new();
    let refused = |code| EdgeError::Status {
        code,
        message: String::new(),
    };
    let (retry, effects) =
        machine.on_token_refused(GrantKind::Refresh, &refused(ServerCode::ServerError));
    assert!(!retry);
    assert!(effects.is_empty());

    let (retry, effects) =
        machine.on_token_refused(GrantKind::Refresh, &refused(ServerCode::RefreshReused));
    assert!(retry);
    assert!(effects.contains(&Effect::ClearSavedIdentity(1)));
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, Effect::ForgetForwarding(_)))
    );

    let (retry, effects) =
        machine.on_token_refused(GrantKind::Refresh, &refused(ServerCode::DeviceRemoved));
    assert!(retry);
    assert!(effects.contains(&Effect::ClearSavedIdentity(2)));
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::ForgetForwarding(_)))
    );

    // Proof refusal never retries in a loop.
    let (retry, effects) =
        machine.on_token_refused(GrantKind::Proof, &refused(ServerCode::DeviceRemoved));
    assert!(!retry);
    assert!(effects.is_empty());
    let (retry, effects) = machine.on_token_refused(GrantKind::Refresh, &EdgeError::Offline);
    assert!(!retry);
    assert!(effects.is_empty());
}

#[test]
fn unasked_call_without_grant_is_blocked_with_consent_denied() {
    let mut machine = AuthMachine::new();
    let (step, effects) = machine.next_step(&input(None, false, 0));
    assert!(matches!(step, Step::Blocked(Blocked::ConsentDenied)));
    assert!(effects.is_empty());

    let (step, _) = machine.next_step(&StepInput {
        server: SERVER,
        regno: None,
        refresh: None,
        saved_jwt: None,
        allow_proof: true,
        now_ms: 0,
    });
    assert!(matches!(step, Step::Blocked(Blocked::NotSignedIn)));
}

#[test]
fn a_proved_ticket_is_traded_in_again_until_the_server_says_no() {
    let mut machine = AuthMachine::new();
    let ticket = |machine: &mut AuthMachine, now_ms| match machine
        .next_step(&input(None, false, now_ms))
        .0
    {
        Step::FetchToken(Grant::Ticket(ticket)) => Some(ticket),
        _ => None,
    };
    machine.on_proved(SERVER, "22bce0001", "t1".into(), 0);
    assert!(machine.has_usable_identity(SERVER, Some(REGNO), None, 1));
    // A lost answer, the server busy, or the engine still on it: the ticket stays, so no
    // proof runs again (not even where proving isn't allowed).
    for error in [
        EdgeError::Offline,
        EdgeError::Status {
            code: ServerCode::ServerError,
            message: String::new(),
        },
        EdgeError::Status {
            code: ServerCode::ProofPending,
            message: String::new(),
        },
        // Never judged: the clock was refused, or nothing could be signed.
        EdgeError::Status {
            code: ServerCode::StaleTime,
            message: String::new(),
        },
        EdgeError::Status {
            code: ServerCode::IdentityFailed,
            message: String::new(),
        },
    ] {
        assert_eq!(
            ticket(&mut machine, 1).as_ref().map(|t| t.expose()),
            Some("t1")
        );
        assert_eq!(
            machine.on_token_refused(GrantKind::Ticket, &error),
            (false, Vec::new())
        );
    }
    // Another student never takes it, and it goes.
    let other = StepInput {
        regno: Some("22BCE0002"),
        ..input(None, false, 1)
    };
    assert!(matches!(
        machine.next_step(&other).0,
        Step::Blocked(Blocked::ConsentDenied)
    ));
    assert_eq!(ticket(&mut machine, 1), None);
    machine.on_proved(SERVER, REGNO, "t1".into(), 0);
    // The server turned it down: proving is next.
    let unknown = EdgeError::Status {
        code: ServerCode::Unknown("challenge_invalid".into()),
        message: String::new(),
    };
    assert_eq!(
        ticket(&mut machine, 1).as_ref().map(|t| t.expose()),
        Some("t1")
    );
    assert_eq!(
        machine.on_token_refused(GrantKind::Ticket, &unknown),
        (false, Vec::new())
    );
    assert!(matches!(
        machine.next_step(&input(None, true, 1)).0,
        Step::FetchToken(Grant::Proof)
    ));

    // Issued: the ticket is spent. Expired: proving is next.
    machine.on_proved(SERVER, REGNO, "t2".into(), 0);
    machine.on_issued(
        GrantKind::Ticket,
        SERVER,
        REGNO,
        "jwt".into(),
        0,
        Some("vrt_1".into()),
    );
    machine.on_forget("explicit");
    assert_eq!(ticket(&mut machine, 1), None);
    machine.on_proved(SERVER, REGNO, "t3".into(), 0);
    assert_eq!(ticket(&mut machine, PROVED_TICKET_MS), None);
    assert!(!machine.has_usable_identity(SERVER, Some(REGNO), None, PROVED_TICKET_MS));
}

#[test]
fn matching_refresh_requires_a_known_regno() {
    let refresh = kept("vrt_1");
    assert!(matching_refresh(SERVER, None, Some(&refresh)).is_none());
    assert!(matching_refresh(SERVER, Some(REGNO), Some(&refresh)).is_some());
    assert!(matching_refresh(SERVER, Some("22BCE9999"), Some(&refresh)).is_none());
    let machine = AuthMachine::new();
    assert!(!machine.has_usable_identity(SERVER, None, Some(&refresh), 0));
}

#[test]
fn device_removed_on_refresh_is_reported_only_for_generations_before_it() {
    let mut machine = AuthMachine::new();
    let before = machine.stamp().generation;
    let refused = EdgeError::Status {
        code: ServerCode::DeviceRemoved,
        message: "Removed on another phone.".into(),
    };
    let (retry, effects) = machine.on_token_refused(GrantKind::Refresh, &refused);
    assert!(retry);
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::ForgetForwarding(_)))
    );
    assert_eq!(
        machine.removed_since(before).as_deref(),
        Some("Removed on another phone.")
    );
    // Calls started after the removal don't inherit the old removal.
    let after = machine.stamp().generation;
    assert_eq!(machine.removed_since(after), None);
    // A later sign-in or forget clears it.
    machine.on_issued(
        GrantKind::Proof,
        SERVER,
        REGNO,
        "jwt-new".into(),
        1_000_000,
        Some("vrt_new".into()),
    );
    assert_eq!(machine.removed_since(before), None);
}

#[test]
fn extreme_expiry_values_neither_overflow_nor_count_as_fresh() {
    let mut machine = AuthMachine::new();
    machine.on_issued(
        GrantKind::Refresh,
        SERVER,
        REGNO,
        "jwt-min".into(),
        i64::MIN,
        Some("vrt".into()),
    );
    assert_eq!(machine.renew_due_ms(), Some(i64::MIN));
    assert!(!machine.has_usable_identity(SERVER, Some(REGNO), None, 0));
    let (step, _) = machine.next_step(&input(None, false, 0));
    assert!(!matches!(step, Step::Ready(_)));
    // A proved ticket stamped at the clock's end saturates instead of wrapping.
    machine.on_proved(SERVER, REGNO, "t".into(), i64::MAX);
    assert!(machine.has_usable_identity(SERVER, Some(REGNO), None, i64::MAX - 1));
}

#[test]
fn usable_identity_requires_a_fresh_jwt_for_the_signed_in_student() {
    let mut machine = AuthMachine::new();
    machine.on_issued(
        GrantKind::Refresh,
        SERVER,
        REGNO,
        "jwt-1".into(),
        1_000_000,
        None,
    );
    assert!(machine.has_usable_identity(SERVER, Some(REGNO), None, 900_000));
    // Expired (within renew-ahead), another student, or signed out: not usable,
    // so a background proof / renewal is not suppressed.
    assert!(!machine.has_usable_identity(SERVER, Some(REGNO), None, 1_000_000 - RENEW_AHEAD_MS));
    assert!(!machine.has_usable_identity(SERVER, Some("22BCE0002"), None, 900_000));
    assert!(!machine.has_usable_identity(SERVER, None, None, 900_000));

    // An expired proved ticket is not usable either.
    let mut machine = AuthMachine::new();
    machine.on_proved(SERVER, REGNO, "t1".into(), 0);
    assert!(machine.has_usable_identity(SERVER, Some(REGNO), None, 1));
    assert!(!machine.has_usable_identity(SERVER, Some(REGNO), None, PROVED_TICKET_MS));
}

#[test]
fn a_rejected_saved_jwt_is_never_restored_in_the_same_run() {
    let mut machine = AuthMachine::new();
    let (_, _) = machine.on_issued(
        GrantKind::Refresh,
        SERVER,
        REGNO,
        "jwt-rejected".into(),
        1_000_000,
        None,
    );
    // The socket callback drops the ready JWT but cannot clear device.json.
    let (changed, _) = machine.on_jwt_rejected(None);
    assert!(changed);
    let saved = Jwt {
        server: SERVER.into(),
        regno: REGNO.into(),
        token: "jwt-rejected".into(),
        expires_at_ms: 1_000_000,
    };
    let refresh = kept("");
    let step_in = StepInput {
        server: SERVER,
        regno: Some(REGNO),
        refresh: Some(&refresh),
        saved_jwt: Some(&saved),
        allow_proof: false,
        now_ms: 900_000,
    };
    // Renewal via the refresh grant, not the rejected saved JWT.
    assert!(matches!(
        machine.next_step(&step_in).0,
        Step::FetchToken(Grant::Refresh(_))
    ));
    assert_eq!(machine.socket_jwt(), None);
}

#[test]
fn a_refused_refresh_keeps_a_proved_ticket_for_the_next_step() {
    let mut machine = AuthMachine::new();
    machine.on_proved(SERVER, REGNO, "t1".into(), 0);
    let refused = EdgeError::Status {
        code: ServerCode::RefreshReused,
        message: String::new(),
    };
    let (retry, _) = machine.on_token_refused(GrantKind::Refresh, &refused);
    assert!(retry);
    // The ticket is traded in next; no second proof (and VTOP burn).
    assert!(matches!(
        machine.next_step(&input(None, true, 1)).0,
        Step::FetchToken(Grant::Ticket(ticket)) if ticket.expose() == "t1"
    ));
}

#[test]
fn a_ticket_refused_as_device_removed_clears_the_whole_identity() {
    let mut machine = AuthMachine::new();
    let before = machine.stamp().generation;
    machine.on_issued(
        GrantKind::Refresh,
        SERVER,
        REGNO,
        "jwt-1".into(),
        1_000_000,
        Some("vrt_1".into()),
    );
    machine.on_proved(SERVER, REGNO, "t1".into(), 0);
    let removed = EdgeError::Status {
        code: ServerCode::DeviceRemoved,
        message: "Removed on another phone.".into(),
    };
    let (retry, effects) = machine.on_token_refused(GrantKind::Ticket, &removed);
    assert!(!retry);
    assert!(effects.contains(&Effect::ClearSavedIdentity(2)));
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::ForgetForwarding(_)))
    );
    assert_eq!(machine.socket_jwt(), None);
    assert_eq!(
        machine.removed_since(before).as_deref(),
        Some("Removed on another phone.")
    );
    assert!(!machine.has_usable_identity(SERVER, Some(REGNO), None, 1));
}

#[test]
fn kept_sign_out_and_forget_forwarding_carry_the_epoch_they_left() {
    // The effect runner drops either effect once the epoch has moved on,
    // so a delayed one cannot overwrite/delete a newer student's state.
    // The epoch, not the generation: a routine refresh keeps the
    // generation, so a generation guard would let a delayed effect land
    // on the identity that refresh issued.
    let mut machine = AuthMachine::new();
    let effects = machine.on_set_aside(Some(kept("vrt_1")), true);
    let epoch = machine.stamp().jwt_epoch;
    assert!(effects.iter().any(|effect| matches!(
        effect,
        Effect::KeepSignOut(kept, at)
            if *at == epoch && kept.everywhere && kept.refresh.regno == REGNO
    )));

    let (retry, effects) = machine.on_token_refused(
        GrantKind::Refresh,
        &EdgeError::Status {
            code: ServerCode::DeviceRemoved,
            message: String::new(),
        },
    );
    assert!(retry);
    assert!(
        effects.contains(&Effect::ForgetForwarding(machine.stamp().jwt_epoch)),
        "{effects:?}"
    );
}

#[test]
fn a_refused_demo_grant_clears_the_identity_without_retrying() {
    // The demo grant is chosen again from the username on every step, so
    // a retry would loop `auth:token` until the driver's attempts ran
    // out and report a generic failure instead of the refusal.
    let mut machine = AuthMachine::new();
    machine.on_issued(
        GrantKind::Demo,
        SERVER,
        REGNO,
        "jwt-demo".into(),
        1_000_000,
        None,
    );
    let before = machine.stamp().generation;
    let removed = EdgeError::Status {
        code: ServerCode::DeviceRemoved,
        message: "Removed on another phone.".into(),
    };
    let (retry, effects) = machine.on_token_refused(GrantKind::Demo, &removed);
    assert!(!retry);
    assert!(effects.contains(&Effect::ClearSavedIdentity(2)));
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::ForgetForwarding(2)))
    );
    assert_eq!(machine.socket_jwt(), None);
    assert_eq!(
        machine.removed_since(before).as_deref(),
        Some("Removed on another phone.")
    );
}
