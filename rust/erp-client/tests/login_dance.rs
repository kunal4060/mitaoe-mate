//! The login dance + page fetch against a scripted transport.
//! Invented credentials, invented session hrefs, no network: the
//! real ERP is never contacted by any test in this crate.

use std::sync::Arc;

use erp_client::mock::ScriptedTransport;
use erp_client::{
    ChallengeFetch, ClientError, ErpClient, ErpClientConfig, LoginCredentials, SessionState,
    TransportError,
};
use erp_proto::auth::{GateRefusal, LockState, UNKNOWN_LOCKOUT_CAP_SECS};
use erp_proto::error::ErpError;
use erp_proto::http::Method;
use erp_proto::login_flow::{ChallengeOutcome, ManualReason};
use erp_proto::pagespec::{self, Query};

const NOW: u64 = 1_800_000_000;

const LOGIN_PAGE: &str = r#"<!DOCTYPE html><html><body>
<h1>Student Login</h1>
<form action="/enc-session-1/authenticate" method="post">
  <input type="hidden" name="_token" value="mock-token-1">
  <input type="text" name="txtUserId" placeholder="User ID">
  <input type="password" name="txtPassword">
  <img src="/enc-session-1/captcha.png" alt="Captcha">
  <input type="text" name="txtCaptcha" placeholder="Enter captcha">
  <label><input type="checkbox" name="chkRememberMe"> Remember Me</label>
  <input type="submit" name="btnLogin" value="Login">
</form>
</body></html>"#;

const DASHBOARD_PAGE: &str = r#"<!DOCTYPE html><html><body>
<div>Academic</div>
<div>Student Related</div>
<a href="/enc-session-1/online-payment">Online Payment</a>
<a href="/enc-session-1/payment-history">Payment History</a>
<a href="/enc-session-1/student-complete-detail">Student Complete Detail</a>
<a href="/enc-session-1/apply-exam-fees">Apply for Exam Fees</a>
<div>Attendance Management</div>
<a href="/enc-session-1/od-apply">OD Apply by Student</a>
<div>Examination</div>
<div>Student Related</div>
<a href="/enc-session-1/admit-card">ADMIT CARD</a>
<div>Administration</div>
<div>Grievance Redressal</div>
<a href="/enc-session-1/transaction">Transaction</a>
</body></html>"#;

type Client = ErpClient<Arc<ScriptedTransport>>;

fn setup() -> (Arc<ScriptedTransport>, Client) {
    let transport = Arc::new(ScriptedTransport::new());
    let client = ErpClient::new(Arc::clone(&transport), ErpClientConfig::default());
    (transport, client)
}

/// Script: GET / -> 302 /login (cookies: one host-only, one
/// parent-domain accepted and pinned host-only) -> login page ->
/// captcha image.
fn script_challenge(transport: &ScriptedTransport) {
    transport.push_redirect(
        "/login",
        vec![
            "pre=mock-pre; Path=/; HttpOnly".to_string(),
            "shared=mock-shared; Domain=mastersofterp.in; Path=/".to_string(),
        ],
    );
    transport.push_html(LOGIN_PAGE);
    transport.push_response(
        200,
        vec![("Content-Type".to_string(), "image/png".to_string())],
        Vec::new(),
        b"\x89PNG-mock-captcha".to_vec(),
    );
}

fn credentials<'a>(captcha: &'a str) -> LoginCredentials<'a> {
    LoginCredentials {
        identifier: "MOCK0000001",
        password: "mock-password",
        captcha_answer: captcha,
        remember_me: false,
    }
}

async fn fetch_challenge(client: &mut Client) {
    let fetch = client
        .fetch_login_challenge_default_solver(NOW)
        .await
        .expect("challenge fetch");
    assert!(matches!(fetch, ChallengeFetch::Challenge(_)));
}

#[tokio::test]
async fn full_login_dance_one_permit_one_post() {
    let (transport, mut client) = setup();
    script_challenge(&transport);
    transport.push_redirect(
        "/enc-session-1/home",
        vec!["sid=mock-session; Path=/; Secure; HttpOnly".to_string()],
    );
    transport.push_html(DASHBOARD_PAGE);

    let fetch = client
        .fetch_login_challenge_default_solver(NOW)
        .await
        .expect("challenge");
    let ChallengeFetch::Challenge(challenge) = fetch else {
        panic!("expected a challenge");
    };
    assert!(challenge.has_captcha);
    assert!(challenge.has_remember_me);
    assert_eq!(
        challenge.outcome,
        ChallengeOutcome::ManualRequired {
            reason: ManualReason::NotCalibrated
        },
        "uncalibrated solver declines; manual entry is the flow"
    );
    assert!(challenge.captcha_image.is_some());

    client
        .submit_login(&credentials("Ab3dE"), true, NOW)
        .await
        .expect("login succeeds");
    assert_eq!(client.state(), SessionState::Active);
    assert_eq!(
        client.login_flow().gate().consecutive_credential_failures(),
        0
    );
    assert_eq!(transport.remaining(), 0);

    // Exactly one POST, carrying the discovered fields + hidden
    // token, the host-only pre-cookie, and the parent-domain
    // cookie pinned host-only (sent to the pinned host, never to
    // the parent or a sibling tenant). No request ever touched a
    // payment URL.
    let requests = transport.requests();
    let posts: Vec<_> = requests
        .iter()
        .filter(|r| r.method == Method::Post)
        .collect();
    assert_eq!(posts.len(), 1);
    let body = String::from_utf8_lossy(&posts[0].body).to_string();
    for pair in [
        "_token=mock-token-1",
        "txtUserId=MOCK0000001",
        "txtPassword=mock-password",
        "txtCaptcha=Ab3dE",
        "btnLogin=Login",
    ] {
        assert!(body.contains(pair), "{pair} missing from {body}");
    }
    assert!(!body.contains("chkRememberMe"), "remember-me not opted in");
    let cookie = posts[0]
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("cookie"))
        .map(|(_, value)| value.clone())
        .unwrap_or_default();
    assert!(cookie.contains("pre=mock-pre"), "{cookie}");
    assert!(
        cookie.contains("shared=mock-shared"),
        "parent-domain cookie must ride to the pinned host: {cookie}"
    );
    assert!(
        requests.iter().all(|r| !r.url.contains("payment")),
        "payment page must never be requested"
    );
    assert!(
        client
            .menu()
            .resolve("Academic", "Attendance Management", "OD Apply by Student")
            .is_ok()
    );
    for label in ["Online Payment", "Payment History", "Apply for Exam Fees"] {
        assert!(
            matches!(
                client.menu().resolve("Academic", "Student Related", label),
                Err(ErpError::ConfigurationError(_))
            ),
            "{label} must never resolve"
        );
    }
    // Secrets stay out of Debug.
    let shown = format!("{client:?}");
    for secret in ["mock-password", "mock-session", "enc-session-1", "Ab3dE"] {
        assert!(!shown.contains(secret), "{secret} in {shown}");
    }
}

#[tokio::test]
async fn non_user_initiated_submit_sends_nothing() {
    let (transport, mut client) = setup();
    script_challenge(&transport);
    fetch_challenge(&mut client).await;
    let error = client
        .submit_login(&credentials("Ab3dE"), false, NOW)
        .await
        .expect_err("silent login refused");
    assert_eq!(error, ClientError::Gate(GateRefusal::UserActionRequired));
    assert_eq!(transport.count_method(Method::Post), 0);
}

#[tokio::test]
async fn wrong_captcha_consumes_budget_and_cools_down() {
    let (transport, mut client) = setup();
    script_challenge(&transport);
    transport.push_html(&LOGIN_PAGE.replace(
        "<h1>Student Login</h1>",
        "<p>Captcha entered is incorrect</p>",
    ));
    fetch_challenge(&mut client).await;
    let error = client
        .submit_login(&credentials("wrong"), true, NOW)
        .await
        .expect_err("wrong captcha");
    assert_eq!(error, ClientError::Erp(ErpError::CaptchaWrong));
    assert_eq!(transport.count_method(Method::Post), 1);
    assert_eq!(
        client.login_flow().gate().consecutive_credential_failures(),
        1
    );
    // Fresh challenge, immediate resubmit: gate refuses, no POST.
    script_challenge(&transport);
    fetch_challenge(&mut client).await;
    let error = client
        .submit_login(&credentials("Ab3dE"), true, NOW + 5)
        .await
        .expect_err("cooldown");
    assert_eq!(
        error,
        ClientError::Gate(GateRefusal::CoolingDown {
            until_unix: NOW + 30
        })
    );
    assert_eq!(
        transport.count_method(Method::Post),
        1,
        "no replay in cooldown"
    );
}

#[tokio::test]
async fn invalid_and_unknown_rejections_consume_budget() {
    for (message, expected) in [
        ("Invalid username or password", ErpError::InvalidCredentials),
        (
            "Something unexpected happened",
            ErpError::AuthenticationFailed("login rejected by the ERP".to_string()),
        ),
    ] {
        let (transport, mut client) = setup();
        script_challenge(&transport);
        transport
            .push_html(&LOGIN_PAGE.replace("<h1>Student Login</h1>", &format!("<p>{message}</p>")));
        fetch_challenge(&mut client).await;
        let error = client
            .submit_login(&credentials("Ab3dE"), true, NOW)
            .await
            .expect_err("rejected");
        assert_eq!(error, ClientError::Erp(expected), "{message}");
        assert_eq!(
            client.login_flow().gate().consecutive_credential_failures(),
            1,
            "{message} must consume budget"
        );
    }
}

#[tokio::test]
async fn lockout_blocks_with_printed_wait() {
    let (transport, mut client) = setup();
    script_challenge(&transport);
    transport.push_html(&LOGIN_PAGE.replace(
        "<h1>Student Login</h1>",
        "<p>Your account is locked. Try again after 15 minutes.</p>",
    ));
    fetch_challenge(&mut client).await;
    let error = client
        .submit_login(&credentials("Ab3dE"), true, NOW)
        .await
        .expect_err("locked");
    assert_eq!(
        error,
        ClientError::Erp(ErpError::LockedOut {
            retry_after_secs: Some(900)
        })
    );
    script_challenge(&transport);
    fetch_challenge(&mut client).await;
    let error = client
        .submit_login(&credentials("Ab3dE"), true, NOW + 60)
        .await
        .expect_err("still locked");
    assert_eq!(
        error,
        ClientError::Gate(GateRefusal::LockedOut {
            until_unix: Some(NOW + 900)
        })
    );
    assert_eq!(transport.count_method(Method::Post), 1);
}

#[tokio::test]
async fn rate_limited_login_post_counts_budget_and_is_bounded() {
    // A 429 to the login POST is lockout-class, not drift: it
    // consumes the credential budget, cools down, and blocks
    // for the bounded unknown-lockout cap — after which one
    // attempt is allowed again (no indefinite trap).
    let (transport, mut client) = setup();
    script_challenge(&transport);
    transport.push_response(
        429,
        vec![("Content-Type".to_string(), "text/html".to_string())],
        Vec::new(),
        b"<html><body>Too Many Requests</body></html>".to_vec(),
    );
    fetch_challenge(&mut client).await;
    let error = client
        .submit_login(&credentials("Ab3dE"), true, NOW)
        .await
        .expect_err("rate limited");
    assert_eq!(
        error,
        ClientError::Erp(ErpError::LockedOut {
            retry_after_secs: None
        })
    );
    let gate = client.login_flow().gate();
    assert_eq!(gate.consecutive_credential_failures(), 1);
    assert_eq!(gate.cooldown_until_unix(), NOW + 30);
    assert_eq!(gate.lock_state(), LockState::UnknownDuration);
    assert_eq!(
        gate.unknown_lock_retry_unix(),
        Some(NOW + UNKNOWN_LOCKOUT_CAP_SECS)
    );
    // Inside the cap: refused by the gate, nothing sent.
    script_challenge(&transport);
    fetch_challenge(&mut client).await;
    let error = client
        .submit_login(&credentials("Ab3dE"), true, NOW + 60)
        .await
        .expect_err("still rate-limit locked");
    assert_eq!(
        error,
        ClientError::Gate(GateRefusal::LockedOut {
            until_unix: Some(NOW + UNKNOWN_LOCKOUT_CAP_SECS)
        })
    );
    assert_eq!(transport.count_method(Method::Post), 1);
    // Cap elapsed: a fresh challenge (the kept one has expired
    // by then) submits the one allowed attempt, and success
    // resets the gate.
    script_challenge(&transport);
    let fetch = client
        .fetch_login_challenge_default_solver(NOW + UNKNOWN_LOCKOUT_CAP_SECS)
        .await
        .expect("challenge fetch after the cap");
    assert!(matches!(fetch, ChallengeFetch::Challenge(_)));
    transport.push_redirect(
        "/enc-session-1/home",
        vec!["sid=mock-session; Path=/; Secure; HttpOnly".to_string()],
    );
    transport.push_html(DASHBOARD_PAGE);
    client
        .submit_login(&credentials("Ab3dE"), true, NOW + UNKNOWN_LOCKOUT_CAP_SECS)
        .await
        .expect("one attempt after the cap succeeds");
    assert_eq!(client.state(), SessionState::Active);
    assert_eq!(
        client.login_flow().gate().consecutive_credential_failures(),
        0
    );
    assert_eq!(transport.count_method(Method::Post), 2);
}

#[tokio::test]
async fn never_sent_is_free_sent_unknown_cools_down() {
    // Never sent: no budget, immediate retry allowed.
    let (transport, mut client) = setup();
    script_challenge(&transport);
    transport.push_error(TransportError::never_sent("dns failed"));
    fetch_challenge(&mut client).await;
    let error = client
        .submit_login(&credentials("Ab3dE"), true, NOW)
        .await
        .expect_err("never sent");
    assert_eq!(error, ClientError::Erp(ErpError::NetworkError));
    assert_eq!(
        client.login_flow().gate().consecutive_credential_failures(),
        0
    );
    assert_eq!(client.login_flow().gate().cooldown_until_unix(), 0);

    // Sent, outcome unknown: abandon cooldown, typed error.
    let (transport, mut client) = setup();
    script_challenge(&transport);
    transport.push_error(TransportError::sent_unknown("timeout"));
    fetch_challenge(&mut client).await;
    let error = client
        .submit_login(&credentials("Ab3dE"), true, NOW)
        .await
        .expect_err("unknown outcome");
    assert_eq!(error, ClientError::OutcomeUnknown);
    assert_eq!(client.login_flow().gate().cooldown_until_unix(), NOW + 30);
}

#[tokio::test]
async fn abandon_cooldown_anchors_at_completion_not_start() {
    // A slow unknown-outcome attempt (80 s of the 90 s login
    // budget) must not burn its cooldown while in flight: the
    // cooldown runs from completion, read off the caller's
    // clock.
    let (transport, mut client) = setup();
    script_challenge(&transport);
    transport.push_error(TransportError::sent_unknown("timeout"));
    fetch_challenge(&mut client).await;
    let error = client
        .submit_login_with_clock(&credentials("Ab3dE"), true, NOW, &|| NOW + 80)
        .await
        .expect_err("unknown outcome");
    assert_eq!(error, ClientError::OutcomeUnknown);
    assert_eq!(
        client.login_flow().gate().cooldown_until_unix(),
        NOW + 80 + 30
    );
}

#[tokio::test]
async fn off_host_post_login_redirect_is_never_followed() {
    let (transport, mut client) = setup();
    script_challenge(&transport);
    transport.push_redirect("https://evil.example/home", Vec::new());
    fetch_challenge(&mut client).await;
    let error = client
        .submit_login(&credentials("Ab3dE"), true, NOW)
        .await
        .expect_err("off-host redirect");
    assert!(matches!(
        error,
        ClientError::Erp(ErpError::UnrecognisedLayout { .. })
    ));
    assert!(
        transport
            .requests()
            .iter()
            .all(|r| !r.url.contains("evil.example")),
        "off-host hop must never be requested"
    );
    assert_eq!(client.login_flow().gate().cooldown_until_unix(), NOW + 30);
}

#[tokio::test]
async fn already_signed_in_jar_skips_captcha() {
    let (transport, mut client) = setup();
    transport.push_html(DASHBOARD_PAGE);
    let fetch = client
        .fetch_login_challenge_default_solver(NOW)
        .await
        .expect("already signed in");
    assert!(matches!(fetch, ChallengeFetch::AlreadySignedIn));
    assert_eq!(client.state(), SessionState::Active);
    assert_eq!(transport.count_method(Method::Post), 0);
}

#[tokio::test]
async fn oversized_captcha_is_refused() {
    let (transport, mut client) = setup();
    transport.push_html(LOGIN_PAGE);
    transport.push_response(
        200,
        vec![("Content-Type".to_string(), "image/png".to_string())],
        Vec::new(),
        vec![0u8; erp_proto::http::MAX_CAPTCHA_IMAGE_BYTES + 1],
    );
    let error = client
        .fetch_login_challenge_default_solver(NOW)
        .await
        .expect_err("oversized captcha");
    // A captcha-image GET submitted nothing, so its failure is a
    // network failure, never the login POST's outcome-unknown
    // (which would wrongly imply a login may have been sent).
    assert_eq!(error, ClientError::Erp(ErpError::NetworkError));
    assert_eq!(transport.count_method(Method::Post), 0);
}

#[tokio::test]
async fn dashboard_over_old_4mib_cap_still_signs_in() {
    // The real post-login dashboard can exceed the old 4 MiB
    // transport cap; rejecting it discarded the session cookies
    // and surfaced as outcome-unknown. The cap now matches the
    // Android host's 16 MiB buffer.
    let (transport, mut client) = setup();
    script_challenge(&transport);
    transport.push_redirect(
        "/enc-session-1/home",
        vec!["sid=mock-session; Path=/; Secure; HttpOnly".to_string()],
    );
    let big_dashboard = format!("{DASHBOARD_PAGE}<!--{}-->", "x".repeat(5 * 1024 * 1024));
    assert!(big_dashboard.len() > 4 * 1024 * 1024);
    transport.push_html(&big_dashboard);
    fetch_challenge(&mut client).await;
    client
        .submit_login(&credentials("Ab3dE"), true, NOW)
        .await
        .expect("login succeeds on a >4 MiB dashboard");
    assert_eq!(client.state(), SessionState::Active);
}

#[tokio::test]
async fn over_cap_dashboard_keeps_its_session_cookies() {
    // Even past the raised cap, the hop stores Set-Cookie before
    // rejecting the body: the attempt is outcome-unknown, but
    // the jar keeps the session the ERP issued.
    let (transport, mut client) = setup();
    script_challenge(&transport);
    transport.push_redirect(
        "/enc-session-1/home",
        vec!["sid=mock-session; Path=/; Secure; HttpOnly".to_string()],
    );
    transport.push_response(
        200,
        Vec::new(),
        vec!["dash=mock-dash; Path=/; Secure; HttpOnly".to_string()],
        vec![b'x'; erp_proto::http::MAX_RESPONSE_BODY_BYTES + 1],
    );
    fetch_challenge(&mut client).await;
    let error = client
        .submit_login(&credentials("Ab3dE"), true, NOW)
        .await
        .expect_err("over-cap dashboard");
    assert_eq!(error, ClientError::OutcomeUnknown);
    let header = client
        .jar_mut()
        .cookie_header("https", "mitaoe.mastersofterp.in", "/", NOW)
        .expect("session cookies survived the over-cap body");
    assert!(header.contains("sid=mock-session"), "{header}");
    assert!(header.contains("dash=mock-dash"), "{header}");
}

/// Junk header block: past the count cap, plus oversized and
/// injection-shaped nonessential headers.
fn junk_headers() -> Vec<(String, String)> {
    let mut headers: Vec<(String, String)> = (0..200)
        .map(|i| (format!("x-junk-{i}"), "v".to_string()))
        .collect();
    headers.push((
        "X-Huge".to_string(),
        "z".repeat(erp_proto::http::MAX_HEADER_VALUE_BYTES + 1),
    ));
    headers.push(("Bad Name".to_string(), "v".to_string()));
    headers.push(("X-Injected".to_string(), "v\r\nInjected: 1".to_string()));
    headers
}

#[tokio::test]
async fn oversized_headers_do_not_kill_a_successful_login() {
    // The login POST answers 302 buried in junk: >128 headers
    // ahead of an oversized (>8 KiB) Location, an oversized
    // session cookie behind invalid ones. The dashboard GET is
    // buried the same way. Header caps must not turn this
    // success into outcome-unknown; the redirect is followed,
    // the cookie kept, the body classified.
    let (transport, mut client) = setup();
    script_challenge(&transport);
    let session_value = "y".repeat(erp_proto::http::MAX_HEADER_VALUE_BYTES + 1024);
    let mut post_headers = junk_headers();
    post_headers.push((
        "Location".to_string(),
        format!(
            "/enc-session-1/home?pad={}",
            "x".repeat(erp_proto::http::MAX_HEADER_VALUE_BYTES)
        ),
    ));
    transport.push_response(
        302,
        post_headers,
        vec![
            "bad=1\r\nInjected: 1".to_string(),
            "x".repeat(erp_proto::http::MAX_SET_COOKIE_BYTES + 1),
            format!("sid={session_value}; Path=/; Secure; HttpOnly"),
        ],
        Vec::new(),
    );
    let mut dashboard_headers = junk_headers();
    dashboard_headers.push(("Content-Type".to_string(), "text/html".to_string()));
    transport.push_response(
        200,
        dashboard_headers,
        Vec::new(),
        DASHBOARD_PAGE.as_bytes().to_vec(),
    );
    fetch_challenge(&mut client).await;
    client
        .submit_login(&credentials("Ab3dE"), true, NOW)
        .await
        .expect("login succeeds despite oversized headers");
    assert_eq!(client.state(), SessionState::Active);
    assert_eq!(transport.remaining(), 0);
    assert_eq!(
        client.login_flow().gate().consecutive_credential_failures(),
        0
    );
    let header = client
        .jar_mut()
        .cookie_header("https", "mitaoe.mastersofterp.in", "/", NOW)
        .expect("session cookie kept");
    assert!(header.contains(&format!("sid={session_value}")), "sid kept");
    // The oversized Location was followed, not dropped.
    let requests = transport.requests();
    let last = requests.last().expect("dashboard request");
    assert!(
        last.url.contains("/enc-session-1/home?pad="),
        "{}",
        last.url
    );
}

#[tokio::test]
async fn oversized_headers_do_not_mask_a_login_rejection() {
    // Same junk on a direct 200 rejection: classification comes
    // from status/body (invalid credentials, budget consumed),
    // never outcome-unknown/abandon.
    let (transport, mut client) = setup();
    script_challenge(&transport);
    let mut headers = junk_headers();
    headers.push(("Content-Type".to_string(), "text/html".to_string()));
    transport.push_response(
        200,
        headers,
        Vec::new(),
        LOGIN_PAGE
            .replace(
                "<h1>Student Login</h1>",
                "<p>Invalid username or password</p>",
            )
            .into_bytes(),
    );
    fetch_challenge(&mut client).await;
    let error = client
        .submit_login(&credentials("Ab3dE"), true, NOW)
        .await
        .expect_err("rejected");
    assert_eq!(error, ClientError::Erp(ErpError::InvalidCredentials));
    assert_eq!(
        client.login_flow().gate().consecutive_credential_failures(),
        1
    );
}

#[tokio::test]
async fn non_200_login_page_is_server_error_not_layout_drift() {
    // 403/404/429/5xx are the ERP being unavailable/blocking,
    // never "layout changed" — even when the error body happens
    // to carry a login form or a signed-in-looking dashboard,
    // neither may be adopted or presented as a challenge.
    for (status, body) in [
        (403, LOGIN_PAGE),
        (404, DASHBOARD_PAGE),
        (429, "<html><body>Too Many Requests</body></html>"),
        (503, "<html><body>Service Unavailable</body></html>"),
    ] {
        let (transport, mut client) = setup();
        transport.push_response(
            status,
            vec![("Content-Type".to_string(), "text/html".to_string())],
            Vec::new(),
            body.as_bytes().to_vec(),
        );
        let error = client
            .fetch_login_challenge_default_solver(NOW)
            .await
            .expect_err("non-200 login page refused");
        assert_eq!(
            error,
            ClientError::Erp(ErpError::ErpServerError(format!(
                "ERP answered HTTP {status} for the login page"
            ))),
            "HTTP {status}"
        );
        assert_eq!(client.state(), SessionState::SignedOut, "HTTP {status}");
        assert_eq!(transport.count_method(Method::Post), 0, "HTTP {status}");
        assert_eq!(transport.remaining(), 0, "HTTP {status}");
    }

    // Same after a redirect hop: the final answer decides.
    let (transport, mut client) = setup();
    transport.push_redirect("/login", Vec::new());
    transport.push_response(
        403,
        vec![("Content-Type".to_string(), "text/html".to_string())],
        Vec::new(),
        LOGIN_PAGE.as_bytes().to_vec(),
    );
    let error = client
        .fetch_login_challenge_default_solver(NOW)
        .await
        .expect_err("redirect to a 403 refused");
    assert_eq!(
        error,
        ClientError::Erp(ErpError::ErpServerError(
            "ERP answered HTTP 403 for the login page".to_string()
        ))
    );
    assert_eq!(client.state(), SessionState::SignedOut);
    assert_eq!(transport.count_method(Method::Post), 0);
}

#[tokio::test]
async fn non_html_200_login_page_is_server_error_not_layout_drift() {
    // A declared non-HTML 200 (JSON/plain-text error body) is an
    // unavailable ERP, not drift — even if the body text itself
    // contains a login form.
    for (content_type, body) in [
        ("application/json", r#"{"error":"maintenance"}"#),
        ("text/plain; charset=utf-8", LOGIN_PAGE),
    ] {
        let (transport, mut client) = setup();
        transport.push_response(
            200,
            vec![("Content-Type".to_string(), content_type.to_string())],
            Vec::new(),
            body.as_bytes().to_vec(),
        );
        let error = client
            .fetch_login_challenge_default_solver(NOW)
            .await
            .expect_err("non-HTML login page refused");
        assert_eq!(
            error,
            ClientError::Erp(ErpError::ErpServerError(
                "ERP answered HTTP 200 with a non-HTML response for the login page".to_string()
            )),
            "{content_type}"
        );
        assert_eq!(client.state(), SessionState::SignedOut, "{content_type}");
        assert_eq!(transport.count_method(Method::Post), 0, "{content_type}");
    }

    // A 200 HTML page with parameters on the type still parses.
    let (transport, mut client) = setup();
    transport.push_response(
        200,
        vec![(
            "Content-Type".to_string(),
            "text/html; charset=utf-8".to_string(),
        )],
        Vec::new(),
        LOGIN_PAGE.as_bytes().to_vec(),
    );
    transport.push_response(
        200,
        vec![("Content-Type".to_string(), "image/png".to_string())],
        Vec::new(),
        b"\x89PNG-mock-captcha".to_vec(),
    );
    let fetch = client
        .fetch_login_challenge_default_solver(NOW)
        .await
        .expect("200 HTML login page parses");
    assert!(matches!(fetch, ChallengeFetch::Challenge(_)));
    assert_eq!(transport.remaining(), 0);
}

#[tokio::test]
async fn page_fetch_by_spec_and_expiry_detection() {
    let (transport, mut client) = setup();
    script_challenge(&transport);
    transport.push_redirect("/enc-session-1/home", Vec::new());
    transport.push_html(DASHBOARD_PAGE);
    fetch_challenge(&mut client).await;
    client
        .submit_login(&credentials("Ab3dE"), true, NOW)
        .await
        .expect("login");

    // Menu page: OD Apply by Student resolves by label, GETs the session
    // href, parses with the spec's parser (mock fixture format).
    transport.push_html(include_str!("../../erp-proto/fixtures/od_records.html"));
    let od = client
        .fetch_page(&pagespec::OD_RECORDS, &Query::NONE, NOW)
        .await
        .expect("od records");
    assert!(!pagespec::OD_RECORDS.is_empty(&od));
    let last = transport.requests().pop().expect("request");
    assert_eq!(
        last.url,
        "https://mitaoe.mastersofterp.in/enc-session-1/od-apply"
    );

    // Tab page: Student Complete Detail -> Fees Details tab anchor.
    transport.push_html(
        r#"<a href="/enc-session-1/fees-tab">Fees Details</a>
           <a href="/enc-session-1/attendance-tab">Attendance Details</a>"#,
    );
    transport.push_html(include_str!("../../erp-proto/fixtures/fees.html"));
    let fees = client
        .fetch_page(&pagespec::FEES, &Query::NONE, NOW)
        .await
        .expect("fees");
    assert!(!pagespec::FEES.is_empty(&fees));

    // Disabled spec refuses before any request.
    let before = transport.requests().len();
    let error = client
        .fetch_page(&pagespec::HOSTEL_FEES, &Query::NONE, NOW)
        .await
        .expect_err("hostel fees disabled");
    assert!(matches!(
        error,
        ClientError::Erp(ErpError::ConfigurationError(_))
    ));
    assert_eq!(transport.requests().len(), before, "no request sent");

    // Expiry: page fetch bounces to the login form.
    transport.push_html(LOGIN_PAGE);
    let error = client
        .fetch_page(&pagespec::OD_RECORDS, &Query::NONE, NOW)
        .await
        .expect_err("expired");
    assert_eq!(error, ClientError::Erp(ErpError::SessionExpired));
    assert_eq!(client.state(), SessionState::Expired);
    assert!(client.menu().is_empty(), "menu map discarded on expiry");
}

#[tokio::test]
async fn sign_out_keeps_gate_budget() {
    let (transport, mut client) = setup();
    script_challenge(&transport);
    transport.push_html(&LOGIN_PAGE.replace(
        "<h1>Student Login</h1>",
        "<p>Invalid username or password</p>",
    ));
    fetch_challenge(&mut client).await;
    client
        .submit_login(&credentials("Ab3dE"), true, NOW)
        .await
        .expect_err("invalid credentials");
    client.sign_out_local();
    assert_eq!(client.state(), SessionState::SignedOut);
    assert!(client.jar().is_empty());
    assert_eq!(
        client.login_flow().gate().consecutive_credential_failures(),
        1,
        "sign-out must not reset the credential budget"
    );
    assert_eq!(client.login_flow().gate().cooldown_until_unix(), NOW + 30);
}

/// Sanitized real-structure login page (captured 23 Dec 2026):
/// WebForms Form1 under an invented enc segment, inline
/// data-URI captcha, Sign In postback anchor, forgot modal
/// with its text fields, its own captcha image and
/// Reset/Cancel submits, RSA
/// globals with an invented modulus/nonce. No real values.
const REAL_STRUCTURE_PAGE: &str = r#"<!DOCTYPE html><html><body>
<form id="Form1" method="post" action="/enc-invented-123/default.aspx">
  <input type="hidden" name="__EVENTTARGET" value="">
  <input type="hidden" name="__EVENTARGUMENT" value="stale-argument">
  <input type="hidden" name="__VIEWSTATE" value="invented-viewstate">
  <input type="hidden" name="hdnusername" value="">
  <input type="hidden" name="hdnpassword" value="">
  <input type="hidden" name="hdnSystemCaptcha" value="1">
  <input type="text" name="txt_username" id="txt_username">
  <input type="password" name="txt_password" id="txt_password">
  <img id="imgCaptcha" alt="captcha image" src="data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAACklEQVR4nGNgAAAAAgAB4iG8MwAAAABJRU5ErkJggg==">
  <input type="text" name="txtcaptcha" id="txtcaptcha" maxlength="4"
         onkeyup="this.value=this.value.toUpperCase()">
  <label><input type="checkbox" name="chkRemember"> Remember Me</label>
  <a id="btnLogin" href="javascript:__doPostBack('btnLogin','')"
     onclick="encryptData();">Sign In</a>
  <div id="forgotModal">
    <input type="text" name="txtName" id="txtName" placeholder="Name">
    <input type="text" name="txt_emailid" id="txt_emailid" placeholder="Email ID">
    <img src="CaptchaImage.axd?guid=invented" alt="">
    <input type="text" name="txt_captcha" id="txt_captcha" placeholder="Enter Captcha">
    <input type="submit" name="btn_Reset" value="Reset">
    <input type="submit" name="btnCancel" value="Cancel">
  </div>
  <script>window.RSA_MOD_B64='wwswVXqfxOkOM1h9osfsETZbgKXK7xQ5XoOozfIXPGGGq9D1Gj9kia7T+B1CZ4yx1vsgRWqPtNn+I0htkrfcASZLcJW63wQpTnOYveIHLFF2m8DlCi9UeZ7D6A0yV3yhxusQNVp/pMnuEzhdgqfM8RY7YIWqz/QZPmOIrdL3HEFmi7DV+h9EaY6z2P0iR2yRttsAJUpvlLneAyhNcpe84QYrUHWav+QJLlN4ncLnDDFWe6DF6g80WX6jyO0SN1yBpsvwFTpfhKnO8xg9Yoes0fYbQGWKr9T5HkNojbLX/CFGa5C12v8kSW6TuN0CJ0xxlrvgBSpPdJm+4wgtUnecjw==';window.RSA_EXP_B64='AQAB';window.RSA_NONCE='0123456789ABCDEF0123456789ABCDEF';</script>
</form>
</body></html>"#;

/// Script: GET / -> 302 to the enc login page -> real-structure
/// page. No captcha image response: the inline image must not
/// be fetched.
fn script_real_challenge(transport: &ScriptedTransport) {
    transport.push_redirect(
        "/enc-invented-123/default.aspx",
        vec!["pre=mock-pre; Path=/; HttpOnly".to_string()],
    );
    transport.push_html(REAL_STRUCTURE_PAGE);
}

fn pair_value(body: &str, name: &str) -> Option<String> {
    body.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        if key != name {
            return None;
        }
        // Minimal percent-decoding for the assertions below.
        let mut out = String::new();
        let mut chars = value.chars();
        while let Some(c) = chars.next() {
            if c == '%' {
                let hex: String = chars.by_ref().take(2).collect();
                let byte = u8::from_str_radix(&hex, 16).ok()?;
                out.push(byte as char);
            } else if c == '+' {
                out.push(' ');
            } else {
                out.push(c);
            }
        }
        Some(out)
    })
}

#[tokio::test]
async fn real_structure_inline_captcha_refresh_and_rsa_post() {
    let (transport, mut client) = setup();
    script_real_challenge(&transport);

    let fetch = client
        .fetch_login_challenge_default_solver(NOW)
        .await
        .expect("challenge");
    let ChallengeFetch::Challenge(challenge) = fetch else {
        panic!("expected a challenge");
    };
    assert!(challenge.has_captcha);
    assert_eq!(challenge.captcha_content_type.as_deref(), Some("image/png"));
    assert_eq!(challenge.captcha_image.as_ref().map(Vec::len), Some(67));
    // Inline image: presented with no fetch at all.
    assert_eq!(transport.remaining(), 0);
    assert_eq!(
        transport.requests().len(),
        2,
        "redirect + page, no image GET"
    );

    // Refresh goes through the GetLoginCaptcha PageMethod,
    // exactly as renderCaptcha() does — no page re-GET.
    transport.push_response(
        200,
        vec![(
            "Content-Type".to_string(),
            "application/json; charset=utf-8".to_string(),
        )],
        Vec::new(),
        br#"{"d":"data:image/jpeg;base64,/9j/4EpGSUYAAAAAAAAAAAAAAP/Z"}"#.to_vec(),
    );
    let solver = erp_proto::captcha_solver::TemplateCaptchaSolver::uncalibrated();
    let refreshed = client
        .refresh_captcha_image(&solver, NOW)
        .await
        .expect("refresh");
    assert_ne!(refreshed.id, challenge.id);
    assert_eq!(
        refreshed.captcha_content_type.as_deref(),
        Some("image/jpeg")
    );
    assert!(
        refreshed
            .captcha_image
            .as_ref()
            .is_some_and(|bytes| bytes.starts_with(&[0xFF, 0xD8, 0xFF]))
    );
    let refresh_request = transport.requests().pop().expect("refresh request");
    assert_eq!(refresh_request.method, Method::Post);
    assert_eq!(
        refresh_request.url,
        "https://mitaoe.mastersofterp.in/enc-invented-123/default.aspx/GetLoginCaptcha"
    );
    assert!(refresh_request.body.is_empty(), "PageMethod body is empty");
    assert!(refresh_request.headers.iter().any(|(name, value)| {
        name.eq_ignore_ascii_case("content-type") && value == "application/json; charset=utf-8"
    }));
    assert!(refresh_request.headers.iter().any(|(name, value)| {
        name.eq_ignore_ascii_case("cookie") && value.contains("pre=mock-pre")
    }));

    // A failed refresh keeps the previous challenge answerable.
    transport.push_error(TransportError::never_sent("dns failed"));
    let error = client
        .refresh_captcha_image(&solver, NOW)
        .await
        .expect_err("refresh fails");
    assert_eq!(error, ClientError::Erp(ErpError::NetworkError));

    // Submit: one POST, postback target set exactly once,
    // modal submits absent, RSA ciphertexts in the carriers,
    // password field cleared, identifier plaintext, captcha
    // trimmed + uppercased, hidden fields verbatim.
    transport.push_redirect("/enc-invented-123/home", Vec::new());
    transport.push_html(DASHBOARD_PAGE);
    client
        .submit_login(&credentials(" ab3d "), true, NOW)
        .await
        .expect("login succeeds");
    assert_eq!(client.state(), SessionState::Active);
    assert_eq!(transport.remaining(), 0);

    let requests = transport.requests();
    let posts: Vec<_> = requests
        .iter()
        .filter(|r| r.method == Method::Post && r.url.ends_with("/default.aspx"))
        .collect();
    assert_eq!(posts.len(), 1, "exactly one login POST");
    let body = String::from_utf8_lossy(&posts[0].body).to_string();
    assert_eq!(body.matches("__EVENTTARGET=").count(), 1, "{body}");
    assert_eq!(
        pair_value(&body, "__EVENTTARGET").as_deref(),
        Some("btnLogin")
    );
    // `__doPostBack('btnLogin','')` clears the argument in
    // place: exactly one pair, empty, stale value gone.
    assert_eq!(body.matches("__EVENTARGUMENT=").count(), 1, "{body}");
    assert_eq!(pair_value(&body, "__EVENTARGUMENT").as_deref(), Some(""));
    assert!(!body.contains("stale-argument"), "{body}");
    assert_eq!(
        pair_value(&body, "__VIEWSTATE").as_deref(),
        Some("invented-viewstate")
    );
    assert_eq!(pair_value(&body, "hdnSystemCaptcha").as_deref(), Some("1"));
    assert_eq!(
        pair_value(&body, "txt_username").as_deref(),
        Some("MOCK0000001")
    );
    assert_eq!(pair_value(&body, "txt_password").as_deref(), Some(""));
    assert_eq!(pair_value(&body, "txtcaptcha").as_deref(), Some("AB3D"));
    // The forgot modal's text fields ride along empty, each
    // exactly once and after the login captcha pair, exactly
    // as a browser posts every successful control in the form.
    // The modal captcha `txt_captcha` is empty — the answer
    // went only to the login captcha `txtcaptcha` above.
    let captcha_at = body.find("txtcaptcha=").expect("captcha pair");
    for modal_field in ["txtName", "txt_emailid", "txt_captcha"] {
        assert_eq!(
            body.matches(&format!("{modal_field}=")).count(),
            1,
            "{modal_field} exactly once: {body}"
        );
        assert_eq!(
            pair_value(&body, modal_field).as_deref(),
            Some(""),
            "{modal_field} posts empty: {body}"
        );
        assert!(
            body.find(&format!("{modal_field}=")).expect("modal pair") > captcha_at,
            "{modal_field} after the captcha pair: {body}"
        );
    }
    for carrier in ["hdnusername", "hdnpassword"] {
        let ciphertext = pair_value(&body, carrier).expect("ciphertext pair");
        assert_eq!(ciphertext.len(), 344, "{carrier} is base64 RSA-2048");
        assert!(
            ciphertext
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=')),
            "{carrier} is standard base64"
        );
    }
    assert!(
        !body.contains("btn_Reset"),
        "modal Reset never sent: {body}"
    );
    assert!(
        !body.contains("btnCancel"),
        "modal Cancel never sent: {body}"
    );
    assert!(!body.contains("chkRemember"), "remember-me not opted in");
    assert!(
        !body.contains("mock-password"),
        "plaintext password must never post on an RSA page"
    );
}

#[tokio::test]
async fn rsa_encryption_failure_aborts_pre_permit() {
    let (transport, mut client) = setup();
    script_real_challenge(&transport);
    fetch_challenge(&mut client).await;

    // Over-long password cannot fit nonce|value in RSA-2048:
    // encryption fails before the gate, nothing is sent, no
    // budget or cooldown is consumed, challenge stays pending.
    let long_password = "x".repeat(300);
    let error = client
        .submit_login(
            &LoginCredentials {
                identifier: "MOCK0000001",
                password: &long_password,
                captcha_answer: "AB3D",
                remember_me: false,
            },
            true,
            NOW,
        )
        .await
        .expect_err("encryption failure");
    assert!(matches!(
        error,
        ClientError::Erp(ErpError::InvalidArgument(_))
    ));
    assert_eq!(transport.count_method(Method::Post), 0, "nothing sent");
    assert_eq!(
        client.login_flow().gate().consecutive_credential_failures(),
        0
    );
    assert_eq!(client.login_flow().gate().cooldown_until_unix(), 0);

    // The same challenge still submits with a usable password.
    transport.push_redirect("/enc-invented-123/home", Vec::new());
    transport.push_html(DASHBOARD_PAGE);
    client
        .submit_login(&credentials("AB3D"), true, NOW)
        .await
        .expect("login succeeds after pre-permit abort");
    assert_eq!(client.state(), SessionState::Active);
}

// ---- captcha refresh restore: sent vs never-sent ------------
//
// A refresh rotates the server-side captcha, so the previous
// challenge may only be restored when the refresh provably
// never sent. A sent (or possibly sent) failure — sent-unknown,
// non-200/non-JSON answer, unparseable body — must clear the
// pending challenge and force a fresh fetch, spending no
// credential budget. (The inline never-sent restore is covered
// in `real_structure_inline_captcha_refresh_and_rsa_post`.)

fn solver() -> erp_proto::captcha_solver::TemplateCaptchaSolver {
    erp_proto::captcha_solver::TemplateCaptchaSolver::uncalibrated()
}

fn assert_fresh_fetch_error(error: &ClientError, needle: &str) {
    match error {
        ClientError::Erp(ErpError::ErpServerError(message)) => {
            assert!(message.contains(needle), "{message}");
            assert!(
                message.contains("fetch a fresh login challenge"),
                "{message}"
            );
        }
        other => panic!("expected fresh-fetch server error, got {other:?}"),
    }
}

/// After a sent refresh failure: nothing pending to submit
/// (the submit is refused pre-gate, so no login POST follows),
/// and no credential budget or cooldown was spent.
async fn assert_cleared_no_budget(client: &mut Client) {
    let error = client
        .submit_login(&credentials("AB3D"), true, NOW)
        .await
        .expect_err("no pending challenge after sent refresh failure");
    assert!(
        matches!(error, ClientError::Erp(ErpError::InvalidArgument(_))),
        "{error:?}"
    );
    assert_eq!(
        client.login_flow().gate().consecutive_credential_failures(),
        0
    );
    assert_eq!(client.login_flow().gate().cooldown_until_unix(), 0);
}

#[tokio::test]
async fn inline_captcha_refresh_sent_unknown_clears_pending() {
    let (transport, mut client) = setup();
    script_real_challenge(&transport);
    fetch_challenge(&mut client).await;

    // The refresh POST may have reached the ERP and rotated
    // the captcha: the old challenge must not stay answerable,
    // and the public error is the fresh-fetch error, never the
    // login POST's outcome-unknown.
    transport.push_error(TransportError::sent_unknown("timeout"));
    let error = client
        .refresh_captcha_image(&solver(), NOW)
        .await
        .expect_err("sent-unknown refresh fails");
    assert_fresh_fetch_error(&error, "outcome is unknown");
    assert_eq!(
        transport.count_method(Method::Post),
        1,
        "only the refresh POST was sent"
    );
    assert_cleared_no_budget(&mut client).await;
    assert_eq!(
        transport.count_method(Method::Post),
        1,
        "cleared challenge cannot submit a login POST"
    );

    // The forced path works: a fresh fetch presents a new
    // challenge.
    script_real_challenge(&transport);
    fetch_challenge(&mut client).await;
}

#[tokio::test]
async fn inline_captcha_refresh_non_200_clears_pending() {
    let (transport, mut client) = setup();
    script_real_challenge(&transport);
    fetch_challenge(&mut client).await;

    transport.push_response(
        500,
        vec![(
            "Content-Type".to_string(),
            "application/json; charset=utf-8".to_string(),
        )],
        Vec::new(),
        br#"{"d":"data:image/png;base64,iVBORw0KGgo="}"#.to_vec(),
    );
    let error = client
        .refresh_captcha_image(&solver(), NOW)
        .await
        .expect_err("non-200 refresh fails");
    assert_fresh_fetch_error(&error, "HTTP 500");
    assert_cleared_no_budget(&mut client).await;
}

#[tokio::test]
async fn inline_captcha_refresh_unparseable_body_clears_pending() {
    let (transport, mut client) = setup();
    script_real_challenge(&transport);
    fetch_challenge(&mut client).await;

    // 200 + JSON, but not the recognised {"d": data URI}
    // shape: still sent, still possibly rotated.
    transport.push_response(
        200,
        vec![(
            "Content-Type".to_string(),
            "application/json; charset=utf-8".to_string(),
        )],
        Vec::new(),
        br#"{"d":"https://example.invalid/captcha.png"}"#.to_vec(),
    );
    let error = client
        .refresh_captcha_image(&solver(), NOW)
        .await
        .expect_err("unparseable refresh fails");
    assert_fresh_fetch_error(&error, "could not be used");
    assert_cleared_no_budget(&mut client).await;
}

#[tokio::test]
async fn inline_captcha_refresh_non_json_clears_pending() {
    let (transport, mut client) = setup();
    script_real_challenge(&transport);
    fetch_challenge(&mut client).await;

    transport.push_response(
        200,
        vec![("Content-Type".to_string(), "text/html".to_string())],
        Vec::new(),
        b"<html>maintenance</html>".to_vec(),
    );
    let error = client
        .refresh_captcha_image(&solver(), NOW)
        .await
        .expect_err("non-JSON refresh fails");
    assert_fresh_fetch_error(&error, "non-JSON");
    assert_cleared_no_budget(&mut client).await;
}

#[tokio::test]
async fn url_captcha_refresh_sent_unknown_clears_pending() {
    let (transport, mut client) = setup();
    script_challenge(&transport);
    fetch_challenge(&mut client).await;

    transport.push_error(TransportError::sent_unknown("connection dropped"));
    let error = client
        .refresh_captcha_image(&solver(), NOW)
        .await
        .expect_err("sent-unknown refresh fails");
    assert_fresh_fetch_error(&error, "outcome is unknown");
    assert_cleared_no_budget(&mut client).await;
    assert_eq!(transport.count_method(Method::Post), 0);
}

#[tokio::test]
async fn url_captcha_refresh_non_200_clears_pending() {
    let (transport, mut client) = setup();
    script_challenge(&transport);
    fetch_challenge(&mut client).await;

    transport.push_response(
        503,
        vec![("Content-Type".to_string(), "text/html".to_string())],
        Vec::new(),
        b"unavailable".to_vec(),
    );
    let error = client
        .refresh_captcha_image(&solver(), NOW)
        .await
        .expect_err("non-200 refresh fails");
    assert_fresh_fetch_error(&error, "HTTP 503");
    assert_cleared_no_budget(&mut client).await;
    assert_eq!(transport.count_method(Method::Post), 0);
}

#[tokio::test]
async fn url_captcha_refresh_never_sent_restores_pending() {
    let (transport, mut client) = setup();
    script_challenge(&transport);
    fetch_challenge(&mut client).await;

    // Provably never sent: the old image still matches the
    // ERP's captcha, so the challenge stays answerable and no
    // budget is spent.
    transport.push_error(TransportError::never_sent("dns failed"));
    let error = client
        .refresh_captcha_image(&solver(), NOW)
        .await
        .expect_err("never-sent refresh fails");
    assert_eq!(error, ClientError::Erp(ErpError::NetworkError));
    assert_eq!(
        client.login_flow().gate().consecutive_credential_failures(),
        0
    );
    assert_eq!(client.login_flow().gate().cooldown_until_unix(), 0);

    transport.push_redirect("/enc-session-1/home", Vec::new());
    transport.push_html(DASHBOARD_PAGE);
    client
        .submit_login(&credentials("Ab3dE"), true, NOW)
        .await
        .expect("restored challenge still submits");
    assert_eq!(client.state(), SessionState::Active);
}
