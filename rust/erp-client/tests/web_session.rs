//! The in-app WebView session path: host-store cookies adopted
//! into a signed-out client, confirmed against ERP by re-reading
//! the landing page, landing URL handed out. Invented mock data
//! only; no network is touched.

use std::sync::Arc;

use erp_client::mock::ScriptedTransport;
use erp_client::{ErpClient, ErpClientConfig, SessionState};

const NOW: u64 = 1_800_000_000;

const DASHBOARD: &str = r#"<html><body>
<div>Academic</div><div>Student Related</div>
<a href="/enc-mock/online-payment">Online Payment</a>
<a href="/enc-mock/student-complete-detail">Student Complete Detail</a>
<div>Examination</div><div>Student Related</div>
<a href="/enc-mock/admit-card">ADMIT CARD</a>
<a href="/enc-mock/exam-timetable">Student Exam TimeTable</a>
<h1>Dashboard</h1></body></html>"#;

#[tokio::test]
async fn adopted_host_cookies_confirm_into_a_landing_url() {
    let transport = Arc::new(ScriptedTransport::new());
    transport.push_html(DASHBOARD);
    let mut client = ErpClient::new(transport, ErpClientConfig::default());
    assert_eq!(client.state(), SessionState::SignedOut);
    assert_eq!(client.landing_url(), None);

    // The host store's copy of the session (restored / WebView
    // rotated), as the core bridges it. The parent-domain line is
    // adopted too: ASP.NET commonly scopes the post-login cookie
    // to the immediate parent domain, and dropping it would lose
    // the session. It is stored host-only and served back only to
    // the pinned host, never to the parent or a sibling tenant,
    // so accepting it cannot leak across tenants.
    client.adopt_host_cookies(
        &[
            "mock-session=mock-value; Path=/; Secure".to_string(),
            "parent-scoped=mock-value; Domain=mastersofterp.in; Path=/; Secure".to_string(),
        ],
        NOW,
    );
    assert_eq!(client.state(), SessionState::Unknown);
    assert_eq!(client.jar().len(), 2);

    client.refresh_menu(NOW).await.expect("confirm session");
    assert_eq!(client.state(), SessionState::Active);
    assert_eq!(
        client.landing_url(),
        Some("https://mitaoe.mastersofterp.in/")
    );
}

#[tokio::test]
async fn adopting_nothing_keeps_a_signed_out_client_signed_out() {
    let transport = Arc::new(ScriptedTransport::new());
    let mut client = ErpClient::new(transport, ErpClientConfig::default());
    client.adopt_host_cookies(&[], NOW);
    assert_eq!(client.state(), SessionState::SignedOut);
    assert!(client.refresh_menu(NOW).await.is_err());
}
