//! OD Apply write path against a scripted transport: form
//! discovery, one confirmation = one POST, refusal cases, and
//! unknown-outcome blocking. Invented field names and values, no
//! network: the real ERP is never contacted, and no real OD
//! application is ever submitted by any test in this crate.

use std::sync::Arc;

use erp_client::mock::ScriptedTransport;
use erp_client::{
    ChallengeFetch, ErpClient, ErpClientConfig, LoginCredentials, OdApplyError, OdApplyOutcome,
    OdFieldValue, OdGateRefusal, OdRejection, OdSubmission, OdUnknownReason, OdValidationError,
    TransportError,
};
use erp_proto::http::Method;

const NOW: u64 = 1_800_000_000;

const LOGIN_PAGE: &str = r#"<!DOCTYPE html><html><body>
<h1>Student Login</h1>
<form action="/enc-session-1/authenticate" method="post">
  <input type="hidden" name="_token" value="mock-token-1">
  <input type="text" name="txtUserId" placeholder="User ID">
  <input type="password" name="txtPassword">
  <img src="/enc-session-1/captcha.png" alt="Captcha">
  <input type="text" name="txtCaptcha" placeholder="Enter captcha">
  <input type="submit" name="btnLogin" value="Login">
</form>
</body></html>"#;

const DASHBOARD_PAGE: &str = r#"<!DOCTYPE html><html><body>
<div>Academic</div>
<div>Student Related</div>
<a href="/enc-session-1/online-payment">Online Payment</a>
<a href="/enc-session-1/student-complete-detail">Student Complete Detail</a>
<div>Attendance Management</div>
<a href="/enc-session-1/od-apply">OD Apply by Student</a>
<div>Examination</div>
<div>Student Related</div>
<a href="/enc-session-1/admit-card">ADMIT CARD</a>
</body></html>"#;

/// Invented field names: discovery reads them from the served
/// form, so nothing here matches a hardcoded guess.
const OD_FORM_PAGE: &str = r#"<!DOCTYPE html><html><body>
<h3>OD Apply by Student</h3>
<form action="/enc-session-1/od-submit" method="post">
  <input type="hidden" name="__tok" value="mock-hidden-1">
  <table>
    <tr><td>From Date *</td>
        <td><input type="date" name="f_from" required></td></tr>
    <tr><td>To Date *</td>
        <td><input type="date" name="f_to" required></td></tr>
    <tr><td>OD Type *</td>
        <td><select name="f_type" required>
          <option value="">Select</option>
          <option value="COMP">Competition</option>
          <option value="WS">Workshop</option>
        </select></td></tr>
    <tr><td>Reason *</td>
        <td><textarea name="f_reason" required></textarea></td></tr>
  </table>
  <input type="submit" name="btnGo" value="Submit">
</form>
</body></html>"#;

type Client = ErpClient<Arc<ScriptedTransport>>;

fn filled() -> OdSubmission {
    OdSubmission::new(vec![
        (
            "f_from".to_string(),
            OdFieldValue::Text("2027-01-09".to_string()),
        ),
        (
            "f_to".to_string(),
            OdFieldValue::Text("2027-01-10".to_string()),
        ),
        (
            "f_type".to_string(),
            OdFieldValue::Choice("COMP".to_string()),
        ),
        (
            "f_reason".to_string(),
            OdFieldValue::Text("Hackathon finals".to_string()),
        ),
    ])
}

/// Log in against the script (challenge + dashboard), leaving the
/// client Active with the OD menu label resolvable.
async fn signed_in() -> (Arc<ScriptedTransport>, Client) {
    let transport = Arc::new(ScriptedTransport::new());
    let mut client = ErpClient::new(Arc::clone(&transport), ErpClientConfig::default());
    transport.push_html(LOGIN_PAGE);
    transport.push_response(
        200,
        vec![("Content-Type".to_string(), "image/png".to_string())],
        Vec::new(),
        b"\x89PNG-mock-captcha".to_vec(),
    );
    let fetch = client
        .fetch_login_challenge_default_solver(NOW)
        .await
        .expect("challenge");
    assert!(matches!(fetch, ChallengeFetch::Challenge(_)));
    transport.push_redirect("/enc-session-1/home", Vec::new());
    transport.push_html(DASHBOARD_PAGE);
    client
        .submit_login(
            &LoginCredentials {
                identifier: "MOCK0000001",
                password: "mock-password",
                captcha_answer: "Ab3dE",
                remember_me: false,
            },
            true,
            NOW,
        )
        .await
        .expect("login succeeds");
    (transport, client)
}

fn od_posts(transport: &ScriptedTransport) -> Vec<erp_proto::http::Request> {
    transport
        .requests()
        .into_iter()
        .filter(|request| request.method == Method::Post && request.url.contains("od-submit"))
        .collect()
}

#[tokio::test]
async fn fetch_discovers_form_and_one_confirmation_sends_one_post() {
    let (transport, mut client) = signed_in().await;
    transport.push_html(OD_FORM_PAGE);
    let schema = client.fetch_od_apply_form(NOW).await.expect("form fetch");
    let names: Vec<&str> = schema.fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["f_from", "f_to", "f_type", "f_reason"]);
    assert!(schema.unknown_required_fields.is_empty());
    assert_eq!(od_posts(&transport).len(), 0, "fetching submits nothing");

    transport.push_html("<p>Your OD application submitted successfully.</p>");
    let outcome = client
        .submit_od_apply(schema.form_id, &filled(), true, NOW)
        .await
        .expect("submit");
    assert_eq!(outcome, OdApplyOutcome::Submitted);
    let posts = od_posts(&transport);
    assert_eq!(posts.len(), 1, "one confirmation = one POST");
    let body = String::from_utf8_lossy(&posts[0].body).to_string();
    assert_eq!(
        body,
        "__tok=mock-hidden-1&f_from=2027-01-09&f_to=2027-01-10\
         &f_type=COMP&f_reason=Hackathon+finals&btnGo=Submit"
    );
    assert!(!posts[0].retry, "OD POST is never retryable");
    assert!(
        transport
            .requests()
            .iter()
            .all(|request| !request.url.contains("payment")),
        "payment page must never be requested"
    );

    // Double-submit: the fetched form was consumed, so a second
    // call refuses and sends nothing.
    let error = client
        .submit_od_apply(schema.form_id, &filled(), true, NOW)
        .await
        .expect_err("second submit refused");
    assert_eq!(error, OdApplyError::NoFormFetched);
    assert_eq!(od_posts(&transport).len(), 1);
    assert_eq!(transport.remaining(), 0);
}

#[tokio::test]
async fn refusals_send_nothing() {
    let (transport, mut client) = signed_in().await;
    // Submit before any fetch.
    let error = client
        .submit_od_apply(1, &filled(), true, NOW)
        .await
        .expect_err("no form");
    assert_eq!(error, OdApplyError::NoFormFetched);

    transport.push_html(OD_FORM_PAGE);
    let schema = client.fetch_od_apply_form(NOW).await.expect("form fetch");

    // Stale form id (form refetched since review).
    let error = client
        .submit_od_apply(schema.form_id + 99, &filled(), true, NOW)
        .await
        .expect_err("stale form");
    assert_eq!(error, OdApplyError::Refused(OdGateRefusal::StaleForm));

    // No explicit confirmation.
    let error = client
        .submit_od_apply(schema.form_id, &filled(), false, NOW)
        .await
        .expect_err("confirmation required");
    assert_eq!(
        error,
        OdApplyError::Refused(OdGateRefusal::ConfirmationRequired)
    );

    // Missing required value: loud, naming the field.
    let incomplete = OdSubmission::new(vec![(
        "f_from".to_string(),
        OdFieldValue::Text("2027-01-09".to_string()),
    )]);
    let error = client
        .submit_od_apply(schema.form_id, &incomplete, true, NOW)
        .await
        .expect_err("missing required");
    assert_eq!(
        error,
        OdApplyError::Validation(OdValidationError::MissingRequired("To Date".to_string()))
    );

    // Value for a field that is not on the served form.
    let mut values = filled().values;
    values.push(("f_invented".to_string(), OdFieldValue::Text("x".into())));
    let error = client
        .submit_od_apply(schema.form_id, &OdSubmission::new(values), true, NOW)
        .await
        .expect_err("unknown field");
    assert_eq!(
        error,
        OdApplyError::Validation(OdValidationError::UnknownField("f_invented".to_string()))
    );

    assert_eq!(od_posts(&transport).len(), 0, "refusals send nothing");
    assert_eq!(transport.remaining(), 0);
}

#[tokio::test]
async fn unknown_required_field_blocks_submit_loudly() {
    let (transport, mut client) = signed_in().await;
    // The served form asks for something the app cannot map.
    let page = OD_FORM_PAGE.replace(
        "<input type=\"submit\"",
        "<label>Slot Colour <input type=\"color\" name=\"f_colour\" required></label>\
         <input type=\"submit\"",
    );
    transport.push_html(&page);
    let schema = client.fetch_od_apply_form(NOW).await.expect("form fetch");
    assert_eq!(schema.unknown_required_fields, ["Slot Colour"]);
    assert!(schema.submit_blocked());
    let error = client
        .submit_od_apply(schema.form_id, &filled(), true, NOW)
        .await
        .expect_err("unknown required blocks");
    assert_eq!(
        error,
        OdApplyError::Validation(OdValidationError::UnknownRequiredFields(vec![
            "Slot Colour".to_string()
        ]))
    );
    assert_eq!(od_posts(&transport).len(), 0);
}

#[tokio::test]
async fn unknown_outcome_blocks_until_student_checks_erp() {
    let (transport, mut client) = signed_in().await;
    transport.push_html(OD_FORM_PAGE);
    let schema = client.fetch_od_apply_form(NOW).await.expect("form fetch");
    // Final page with uncaptured wording: unknown, never success.
    transport.push_html("<p>Done.</p>");
    let outcome = client
        .submit_od_apply(schema.form_id, &filled(), true, NOW)
        .await
        .expect("submit sent");
    assert_eq!(
        outcome,
        OdApplyOutcome::Unknown(OdUnknownReason::WordingUnrecognised)
    );
    assert!(client.od_unknown_outcome_pending());
    assert_eq!(od_posts(&transport).len(), 1);

    // Fresh form, fresh confirmation: still refused until the
    // student confirms they checked the ERP. No auto-retry.
    transport.push_html(OD_FORM_PAGE);
    let schema = client.fetch_od_apply_form(NOW).await.expect("refetch");
    let error = client
        .submit_od_apply(schema.form_id, &filled(), true, NOW)
        .await
        .expect_err("unknown outcome blocks");
    assert_eq!(
        error,
        OdApplyError::Refused(OdGateRefusal::UnknownOutcomePending)
    );
    assert_eq!(od_posts(&transport).len(), 1, "no blind second submit");

    client.acknowledge_od_unknown_outcome_checked();
    assert!(!client.od_unknown_outcome_pending());
    transport.push_html("<p>Application submitted successfully.</p>");
    let outcome = client
        .submit_od_apply(schema.form_id, &filled(), true, NOW)
        .await
        .expect("submit after ack");
    assert_eq!(outcome, OdApplyOutcome::Submitted);
    assert_eq!(od_posts(&transport).len(), 2);
    assert_eq!(transport.remaining(), 0);
}

#[tokio::test]
async fn rejected_outcome_allows_corrected_resubmit_from_fresh_form() {
    let (transport, mut client) = signed_in().await;
    transport.push_html(OD_FORM_PAGE);
    let schema = client.fetch_od_apply_form(NOW).await.expect("form fetch");
    transport.push_html("<p>Please enter the reason.</p>");
    let outcome = client
        .submit_od_apply(schema.form_id, &filled(), true, NOW)
        .await
        .expect("submit sent");
    assert_eq!(outcome, OdApplyOutcome::Rejected(OdRejection::Validation));
    assert!(!client.od_unknown_outcome_pending());
    // The consumed form cannot be resent; a fresh fetch can.
    transport.push_html(OD_FORM_PAGE);
    let schema = client.fetch_od_apply_form(NOW).await.expect("refetch");
    transport.push_html("<p>Application submitted successfully.</p>");
    let outcome = client
        .submit_od_apply(schema.form_id, &filled(), true, NOW)
        .await
        .expect("corrected submit");
    assert_eq!(outcome, OdApplyOutcome::Submitted);
    assert_eq!(od_posts(&transport).len(), 2);
}

#[tokio::test]
async fn never_sent_keeps_form_sent_unknown_never_retries() {
    // Never sent: nothing left the device, the form is kept, and
    // a fresh confirmation may submit it.
    let (transport, mut client) = signed_in().await;
    transport.push_html(OD_FORM_PAGE);
    let schema = client.fetch_od_apply_form(NOW).await.expect("form fetch");
    transport.push_error(TransportError::never_sent("dns failed"));
    let error = client
        .submit_od_apply(schema.form_id, &filled(), true, NOW)
        .await
        .expect_err("never sent");
    assert_eq!(error, OdApplyError::NeverSent);
    assert!(!client.od_unknown_outcome_pending());
    transport.push_html("<p>Application submitted successfully.</p>");
    let outcome = client
        .submit_od_apply(schema.form_id, &filled(), true, NOW)
        .await
        .expect("retry with fresh confirmation");
    assert_eq!(outcome, OdApplyOutcome::Submitted);

    // Sent, outcome unknown: exactly one POST, gate blocks.
    let (transport, mut client) = signed_in().await;
    transport.push_html(OD_FORM_PAGE);
    let schema = client.fetch_od_apply_form(NOW).await.expect("form fetch");
    transport.push_error(TransportError::sent_unknown("timeout"));
    let outcome = client
        .submit_od_apply(schema.form_id, &filled(), true, NOW)
        .await
        .expect("sent unknown is an outcome, not a retryable error");
    assert_eq!(outcome, OdApplyOutcome::Unknown(OdUnknownReason::Transport));
    assert!(client.od_unknown_outcome_pending());
    assert_eq!(od_posts(&transport).len(), 1, "no auto-retry");
    assert_eq!(transport.remaining(), 0);
}

#[tokio::test]
async fn redirect_to_success_page_classifies_and_off_origin_redirect_is_unknown() {
    let (transport, mut client) = signed_in().await;
    transport.push_html(OD_FORM_PAGE);
    let schema = client.fetch_od_apply_form(NOW).await.expect("form fetch");
    transport.push_redirect("/enc-session-1/od-done", Vec::new());
    transport.push_html("<p>OD application submitted successfully.</p>");
    let outcome = client
        .submit_od_apply(schema.form_id, &filled(), true, NOW)
        .await
        .expect("submit");
    assert_eq!(outcome, OdApplyOutcome::Submitted);
    assert_eq!(od_posts(&transport).len(), 1);

    // Off-origin redirect after the POST: never followed, outcome
    // unknown (the application may have landed).
    let (transport, mut client) = signed_in().await;
    transport.push_html(OD_FORM_PAGE);
    let schema = client.fetch_od_apply_form(NOW).await.expect("form fetch");
    transport.push_redirect("https://evil.example/done", Vec::new());
    let outcome = client
        .submit_od_apply(schema.form_id, &filled(), true, NOW)
        .await
        .expect("submit sent");
    assert_eq!(
        outcome,
        OdApplyOutcome::Unknown(OdUnknownReason::RedirectNotFollowed)
    );
    assert!(
        transport
            .requests()
            .iter()
            .all(|request| !request.url.contains("evil.example")),
        "off-origin hop must never be requested"
    );
    assert!(client.od_unknown_outcome_pending());
}
