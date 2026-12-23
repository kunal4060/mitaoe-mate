//! Registration write gate against the scripted mock transport
//! only. A real registration submit is never a test (Kunal,
//! 22 Dec 2026): every POST below goes to an in-memory script,
//! and the assertions are mostly that exactly one POST — or
//! zero — was sent.

use erp_client::Origin;
use erp_client::mock::ScriptedTransport;
use erp_client::registration::{
    RegistrationAttempt, RegistrationKind, RegistrationOutcome, RegistrationRefusal,
    SuccessMarkers, UNKNOWN_OUTCOME_WARNING, discover_registration_form,
};
use erp_client::transport::TransportError;
use erp_proto::http::Method;

const PAGE: &str = "http://127.0.0.1:9/enc/form";

const OPEN_FORM: &str = r#"<form method="post" action="/enc/save">
    <input type="hidden" name="tok" value="t1">
    <table>
      <tr><th><input type="checkbox" name="all"></th><th>Course Code</th><th>Course Name</th></tr>
      <tr><td><input type="checkbox" name="elective" value="E1"></td><td>XX1001</td><td>Invented Elective One</td></tr>
      <tr><td><input type="checkbox" name="elective" value="E2"></td><td>XX1002</td><td>Invented Elective Two</td></tr>
      <tr><td><input type="checkbox" name="elective" value="E3" checked disabled></td><td>XX1003</td><td>Invented Elective Three</td></tr>
    </table>
    <input type="submit" name="save" value="Register">
  </form>"#;

fn form() -> erp_client::registration::RegistrationForm {
    let origin = Origin::parse("http://127.0.0.1:9").expect("loopback origin");
    discover_registration_form(OPEN_FORM, PAGE, &origin, RegistrationKind::Elective)
        .expect("open form")
}

#[tokio::test]
async fn one_confirmation_is_exactly_one_post_with_verbatim_payload() {
    let form = form();
    let (mut attempt, summary) = RegistrationAttempt::prepare(&form, &[0, 1]).expect("prepare");
    assert_eq!(summary.selected.len(), 2);
    assert_eq!(summary.already_registered.len(), 1);
    let permit = attempt.confirm(summary.fingerprint).expect("confirm");

    let transport = ScriptedTransport::new();
    transport.push_html("<p>Some uncaptured result wording</p>");
    let outcome = attempt
        .submit(
            &transport,
            &form,
            permit,
            Some("session=invented"),
            &SuccessMarkers::uncaptured(),
        )
        .await
        .expect("submit");

    // Uncaptured wording is never called success.
    assert_eq!(
        outcome,
        RegistrationOutcome::UnverifiedResponse {
            status: 200,
            warning: UNKNOWN_OUTCOME_WARNING,
        }
    );
    assert!(outcome.needs_loud_warning());
    assert_eq!(transport.count_method(Method::Post), 1);
    assert_eq!(transport.remaining(), 0);
    let requests = transport.requests();
    let body = String::from_utf8_lossy(&requests[0].body).to_string();
    assert_eq!(body, "tok=t1&elective=E1&elective=E2&save=Register");
    assert!(!requests[0].retry, "registration POST is never retryable");
    // Terminal: no second confirm, and the permit is gone by type.
    assert_eq!(
        attempt.confirm(summary.fingerprint).unwrap_err(),
        RegistrationRefusal::AttemptFinished
    );
}

#[tokio::test]
async fn unknown_outcome_is_terminal_loud_and_never_retried() {
    let form = form();
    let (mut attempt, summary) = RegistrationAttempt::prepare(&form, &[0]).expect("prepare");
    let permit = attempt.confirm(summary.fingerprint).expect("confirm");

    let transport = ScriptedTransport::new();
    transport.push_error(TransportError::sent_unknown("invented timeout"));
    let outcome = attempt
        .submit(
            &transport,
            &form,
            permit,
            None,
            &SuccessMarkers::uncaptured(),
        )
        .await
        .expect("submit");
    assert_eq!(
        outcome,
        RegistrationOutcome::OutcomeUnknown {
            warning: UNKNOWN_OUTCOME_WARNING,
        }
    );
    assert!(outcome.needs_loud_warning());
    assert!(UNKNOWN_OUTCOME_WARNING.contains("do not submit again"));
    assert_eq!(transport.count_method(Method::Post), 1);
    // No retry path: the attempt is finished, full stop.
    assert_eq!(
        attempt.confirm(summary.fingerprint).unwrap_err(),
        RegistrationRefusal::AttemptFinished
    );
    assert_eq!(transport.count_method(Method::Post), 1);
}

#[tokio::test]
async fn redirect_is_not_followed_and_session_bounce_is_unknown() {
    let form = form();

    let (mut attempt, summary) = RegistrationAttempt::prepare(&form, &[0]).expect("prepare");
    let permit = attempt.confirm(summary.fingerprint).expect("confirm");
    let transport = ScriptedTransport::new();
    transport.push_redirect("/enc/payment/checkout", Vec::new());
    let outcome = attempt
        .submit(
            &transport,
            &form,
            permit,
            None,
            &SuccessMarkers::uncaptured(),
        )
        .await
        .expect("submit");
    assert!(matches!(
        outcome,
        RegistrationOutcome::RedirectNotFollowed { status: 302, .. }
    ));
    assert_eq!(
        transport.requests().len(),
        1,
        "redirect target never requested"
    );

    let (mut attempt, summary) = RegistrationAttempt::prepare(&form, &[0]).expect("prepare");
    let permit = attempt.confirm(summary.fingerprint).expect("confirm");
    let transport = ScriptedTransport::new();
    transport.push_html(r#"<form><input type="password" name="txt_password"></form>"#);
    let outcome = attempt
        .submit(
            &transport,
            &form,
            permit,
            None,
            &SuccessMarkers::uncaptured(),
        )
        .await
        .expect("submit");
    assert!(matches!(
        outcome,
        RegistrationOutcome::SessionExpiredUnknown { .. }
    ));
    assert!(outcome.needs_loud_warning());
}

#[tokio::test]
async fn never_sent_consumes_the_permit_and_demands_reconfirmation() {
    let form = form();
    let (mut attempt, summary) = RegistrationAttempt::prepare(&form, &[0]).expect("prepare");
    let permit = attempt.confirm(summary.fingerprint).expect("confirm");

    let transport = ScriptedTransport::new();
    transport.push_error(TransportError::never_sent("invented DNS failure"));
    let outcome = attempt
        .submit(
            &transport,
            &form,
            permit,
            None,
            &SuccessMarkers::uncaptured(),
        )
        .await
        .expect("submit");
    assert_eq!(outcome, RegistrationOutcome::NeverSent);
    assert!(!outcome.needs_loud_warning());
    // Even here the same attempt cannot re-confirm: a fresh form,
    // summary and confirmation are mandatory.
    assert_eq!(
        attempt.confirm(summary.fingerprint).unwrap_err(),
        RegistrationRefusal::AttemptFinished
    );
}

#[tokio::test]
async fn changed_form_voids_the_permit_and_sends_nothing() {
    let form = form();
    let (mut attempt, summary) = RegistrationAttempt::prepare(&form, &[0]).expect("prepare");
    let permit = attempt.confirm(summary.fingerprint).expect("confirm");

    // Same page re-served with a rotated hidden token.
    let origin = Origin::parse("http://127.0.0.1:9").expect("loopback origin");
    let changed = discover_registration_form(
        &OPEN_FORM.replace("t1", "t2"),
        PAGE,
        &origin,
        RegistrationKind::Elective,
    )
    .expect("changed form");
    let transport = ScriptedTransport::new();
    let refusal = attempt
        .submit(
            &transport,
            &changed,
            permit,
            None,
            &SuccessMarkers::uncaptured(),
        )
        .await
        .unwrap_err();
    assert_eq!(refusal, RegistrationRefusal::FormChangedAfterConfirmation);
    assert_eq!(transport.requests().len(), 0, "nothing was sent");
}

#[tokio::test]
async fn already_registered_form_sends_nothing_and_offers_nothing() {
    let origin = Origin::parse("http://127.0.0.1:9").expect("loopback origin");
    let form = discover_registration_form(
        r#"<form method="post" action="/enc/save">
             <label><input type="checkbox" name="c" value="1" checked disabled> Invented A</label>
             <input type="submit" value="Register">
           </form>"#,
        PAGE,
        &origin,
        RegistrationKind::Course,
    )
    .expect("form");
    assert!(!form.can_offer_submit());
    assert_eq!(
        RegistrationAttempt::prepare(&form, &[0]).unwrap_err(),
        RegistrationRefusal::AlreadyRegistered
    );
}
