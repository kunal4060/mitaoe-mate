//! The login dance + page fetch against a scripted transport.
//! Invented credentials, invented session hrefs, no network: the
//! real ERP is never contacted by any test in this crate.

use std::sync::Arc;

use erp_client::mock::ScriptedTransport;
use erp_client::{
    ChallengeFetch, ClientError, ErpClient, ErpClientConfig, LoginCredentials, SessionState,
    TransportError,
};
use erp_proto::auth::GateRefusal;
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

/// Script: GET / -> 302 /login (cookies: one host-only accepted,
/// one parent-domain rejected) -> login page -> captcha image.
fn script_challenge(transport: &ScriptedTransport) {
    transport.push_redirect(
        "/login",
        vec![
            "pre=mock-pre; Path=/; HttpOnly".to_string(),
            "shared=evil; Domain=mastersofterp.in; Path=/".to_string(),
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
    // token, the host-only pre-cookie, and NOT the parent-domain
    // cookie. No request ever touched a payment URL.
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
        !cookie.contains("shared="),
        "parent-domain cookie leaked: {cookie}"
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
