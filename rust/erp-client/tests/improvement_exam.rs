//! Improvement Exam Registration write action against a scripted
//! transport. Every page, field name, subject and href here is
//! invented mock data — the real form was not captured (only the
//! menu item is real), no network is touched, and no real
//! registration is ever submitted by a test. What is under test
//! is the safety contract: verbatim discovery, payment-shaped ⇒
//! refuse + flag with zero POSTs, mandatory confirmation
//! summary, one confirmation = one POST, unknown outcome never
//! retried.

use std::sync::Arc;

use erp_client::mock::ScriptedTransport;
use erp_client::{
    ClientError, CookieJar, ErpClient, ErpClientConfig, ImprovementExamFetch, ImprovementFieldKind,
    ImprovementSelection, ImprovementSubmitOutcome, PaymentSignal, TransportError,
};
use erp_proto::error::ErpError;
use erp_proto::http::Method;
use erp_proto::login_flow::LoginFlow;

const NOW: u64 = 1_800_000_000;

const MENU: &str = r#"
<div>Academic</div><div>Student Related</div>
<a href="/enc-mock/online-payment">Online Payment</a>
<a href="/enc-mock/student-complete-detail">Student Complete Detail</a>
<div>Examination</div><div>Student Related</div>
<a href="/enc-mock/admit-card">ADMIT CARD</a>
<a href="/enc-mock/improvement">Improvement Exam Registration</a>
<a href="/enc-mock/exam-timetable">Student Exam TimeTable</a>
"#;

fn dashboard() -> String {
    format!("<html><body>{MENU}<h1>Dashboard</h1></body></html>")
}

/// Invented mock form: hidden token, subject checkboxes with
/// verbatim labels, a required select, an optional remark, one
/// submit. The menu (with its Online Payment anchor) is on the
/// page, as on the real portal — it must not false-flag.
fn form_page(form_inner: &str, action: &str) -> String {
    format!(
        r#"<html><body>{MENU}<h1>Improvement Exam Registration</h1>
<form action="{action}" method="post">{form_inner}</form>
</body></html>"#
    )
}

const GOOD_FORM: &str = r#"
<input type="hidden" name="_token" value="mock-token-1">
<div>Select Subjects</div>
<label><input type="checkbox" name="subjects" value="CS301"> Data Structures</label>
<label><input type="checkbox" name="subjects" value="CS302"> Operating Systems</label>
<input type="checkbox" name="subjects" value="CS303"> Database Management Systems<br>
<label for="examType">Exam Type</label>
<select id="examType" name="examType" required>
  <option value="">-- Select --</option>
  <option value="IMP">Improvement</option>
</select>
<label for="remark">Remark</label>
<input type="text" id="remark" name="remark" maxlength="50">
<input type="submit" name="btnRegister" value="Register">
"#;

fn good_page() -> String {
    form_page(GOOD_FORM, "/enc-mock/improvement-submit")
}

fn success_page() -> String {
    format!(
        "<html><body>{MENU}<p>You have successfully registered for the \
         improvement examination.</p></body></html>"
    )
}

type Client = ErpClient<Arc<ScriptedTransport>>;

/// Signed-in client with the menu discovered from a scripted
/// dashboard (the shape after a real login).
async fn signed_in(transport: Arc<ScriptedTransport>) -> Client {
    let config = ErpClientConfig::default();
    let mut jar = CookieJar::new(config.origin.host());
    jar.store_from_response(
        config.origin.host(),
        "/",
        &["mock-session=mock-value; Path=/; HttpOnly".to_string()],
        NOW,
    );
    let mut client = ErpClient::restore(transport, config, LoginFlow::new(), jar);
    client.refresh_menu(NOW).await.expect("menu refresh");
    client
}

fn setup() -> (Arc<ScriptedTransport>, ()) {
    let transport = Arc::new(ScriptedTransport::new());
    transport.push_html(&dashboard());
    (transport, ())
}

fn selection(field: &str, values: &[&str]) -> ImprovementSelection {
    ImprovementSelection {
        field_name: field.to_string(),
        values: values.iter().map(|v| v.to_string()).collect(),
    }
}

fn good_selections() -> Vec<ImprovementSelection> {
    vec![
        selection("subjects", &["CS303", "CS301"]),
        selection("examType", &["IMP"]),
        selection("remark", &[""]),
    ]
}

async fn fetch_ready(client: &mut Client) -> erp_client::ImprovementExamFormView {
    match client.fetch_improvement_exam(NOW).await.expect("fetch") {
        ImprovementExamFetch::Ready(view) => view,
        other => panic!("expected Ready, got {other:?}"),
    }
}

#[tokio::test]
async fn discovery_is_verbatim_and_one_confirmation_is_one_post() {
    let (transport, ()) = setup();
    transport.push_html(&good_page());
    transport.push_html(&success_page());
    let mut client = signed_in(Arc::clone(&transport)).await;

    let view = fetch_ready(&mut client).await;
    // Hidden token never reaches the UI; fields/options verbatim.
    assert_eq!(view.fields.len(), 3);
    assert_eq!(view.submit_label, "Register");
    let subjects = &view.fields[0];
    assert_eq!(subjects.name, "subjects");
    assert_eq!(subjects.label, "Select Subjects");
    assert!(matches!(subjects.kind, ImprovementFieldKind::CheckboxGroup));
    let labels: Vec<&str> = subjects.options.iter().map(|o| o.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Data Structures",
            "Operating Systems",
            "Database Management Systems"
        ]
    );
    let values: Vec<&str> = subjects.options.iter().map(|o| o.value.as_str()).collect();
    assert_eq!(values, ["CS301", "CS302", "CS303"]);
    assert!(view.fields[1].required);
    assert_eq!(view.fields[1].label, "Exam Type");
    assert!(!format!("{view:?}").contains("mock-token-1"));

    // Mandatory summary: served labels, chosen labels verbatim,
    // in served option order whatever order the UI sent.
    let prepared = client
        .prepare_improvement_exam(&good_selections())
        .expect("prepare");
    assert_eq!(prepared.summary.submit_label, "Register");
    assert_eq!(prepared.summary.lines[0].field_label, "Select Subjects");
    assert_eq!(
        prepared.summary.lines[0].chosen,
        ["Data Structures", "Database Management Systems"]
    );
    assert_eq!(prepared.summary.lines[1].chosen, ["Improvement"]);
    assert_eq!(
        transport.count_method(Method::Post),
        0,
        "prepare sends nothing"
    );

    let outcome = client
        .submit_improvement_exam(prepared.confirmation, NOW)
        .await
        .expect("submit");
    assert_eq!(outcome, ImprovementSubmitOutcome::Registered);
    assert_eq!(transport.count_method(Method::Post), 1, "exactly one POST");
    let post = transport
        .requests()
        .into_iter()
        .find(|r| r.method == Method::Post)
        .expect("the POST");
    assert!(!post.retry, "registration POST is never retryable");
    assert_eq!(
        String::from_utf8_lossy(&post.body),
        "_token=mock-token-1&subjects=CS301&subjects=CS303&examType=IMP&remark=&btnRegister=Register"
    );

    // Consumed: nothing can prepare or submit again from this
    // fetch, and no second POST ever leaves.
    assert!(client.prepare_improvement_exam(&good_selections()).is_err());
    assert_eq!(transport.count_method(Method::Post), 1);
    assert_eq!(transport.remaining(), 0);
}

#[tokio::test]
async fn stale_confirmation_refuses_with_zero_posts() {
    let (transport, ()) = setup();
    transport.push_html(&good_page());
    let mut client = signed_in(Arc::clone(&transport)).await;
    fetch_ready(&mut client).await;

    // Re-preparing invalidates the first token (double-tap /
    // changed selection): submitting it refuses, sends nothing,
    // and drops the form so the second token is dead too.
    let first = client
        .prepare_improvement_exam(&good_selections())
        .expect("first");
    let second = client
        .prepare_improvement_exam(&[
            selection("subjects", &["CS302"]),
            selection("examType", &["IMP"]),
            selection("remark", &[""]),
        ])
        .expect("second");
    let err = client
        .submit_improvement_exam(first.confirmation, NOW)
        .await
        .expect_err("stale token must refuse");
    assert!(matches!(
        err,
        ClientError::Erp(ErpError::InvalidArgument(_))
    ));
    assert!(
        client
            .submit_improvement_exam(second.confirmation, NOW)
            .await
            .is_err()
    );
    assert_eq!(transport.count_method(Method::Post), 0);
}

#[tokio::test]
async fn payment_shaped_forms_refuse_and_flag_with_zero_posts() {
    // Every payment shape: fee field, hidden fee amount, Pay Now
    // submit, payment action, fee in an option, printed currency
    // in the form text, UPI field. Each must flag at fetch,
    // store nothing submittable, and send zero POSTs.
    let variants: Vec<(String, PaymentSignal)> = vec![
        (
            form_page(
                &GOOD_FORM.replace("name=\"remark\"", "name=\"examFeeAmount\""),
                "/enc-mock/improvement-submit",
            ),
            PaymentSignal::Field,
        ),
        (
            form_page(
                &format!("<input type=\"hidden\" name=\"fee_amount\" value=\"500\">{GOOD_FORM}"),
                "/enc-mock/improvement-submit",
            ),
            PaymentSignal::Field,
        ),
        (
            form_page(
                &GOOD_FORM.replace("value=\"Register\"", "value=\"Pay Now\""),
                "/enc-mock/improvement-submit",
            ),
            PaymentSignal::SubmitControl,
        ),
        (
            form_page(GOOD_FORM, "/enc-mock/online-payment/submit"),
            PaymentSignal::FormAction,
        ),
        (
            form_page(
                &GOOD_FORM.replace("Data Structures", "Data Structures (Exam Fee)"),
                "/enc-mock/improvement-submit",
            ),
            PaymentSignal::Option,
        ),
        (
            form_page(
                &format!("<p>Improvement charges: ₹500 per subject</p>{GOOD_FORM}"),
                "/enc-mock/improvement-submit",
            ),
            PaymentSignal::FormText,
        ),
        (
            form_page(
                &format!("<p>Amount: Rs. 500</p>{GOOD_FORM}"),
                "/enc-mock/improvement-submit",
            ),
            PaymentSignal::FormText,
        ),
        (
            form_page(
                &GOOD_FORM.replace("name=\"remark\"", "name=\"upiId\""),
                "/enc-mock/improvement-submit",
            ),
            PaymentSignal::Field,
        ),
    ];
    for (page, signal) in variants {
        let (transport, ()) = setup();
        transport.push_html(&page);
        let mut client = signed_in(Arc::clone(&transport)).await;
        match client.fetch_improvement_exam(NOW).await.expect("fetch") {
            ImprovementExamFetch::PaymentRequired(flag) => {
                assert_eq!(flag.signal, signal, "page: {page}");
                assert!(flag.guidance.contains("ERP portal"), "{}", flag.guidance);
            }
            other => panic!("expected PaymentRequired ({signal:?}), got {other:?}"),
        }
        // Nothing submittable was stored.
        assert!(client.prepare_improvement_exam(&good_selections()).is_err());
        assert_eq!(transport.count_method(Method::Post), 0, "page: {page}");
    }
}

#[tokio::test]
async fn payment_redirect_on_fetch_is_never_followed() {
    let (transport, ()) = setup();
    transport.push_redirect("/enc-mock/online-payment", Vec::new());
    let mut client = signed_in(Arc::clone(&transport)).await;
    match client.fetch_improvement_exam(NOW).await.expect("fetch") {
        ImprovementExamFetch::PaymentRequired(flag) => {
            assert_eq!(flag.signal, PaymentSignal::Redirect);
        }
        other => panic!("expected PaymentRequired, got {other:?}"),
    }
    // Dashboard GET + improvement GET only: the payment page was
    // never requested.
    assert_eq!(transport.requests().len(), 2);
    assert_eq!(transport.count_method(Method::Post), 0);
}

#[tokio::test]
async fn payment_response_after_post_flags_and_never_follows() {
    // Fee demanded in the response wording.
    let (transport, ()) = setup();
    transport.push_html(&good_page());
    transport.push_html(&format!(
        "<html><body>{MENU}<p>Registration saved. Please pay the exam fee to complete.</p></body></html>"
    ));
    let mut client = signed_in(Arc::clone(&transport)).await;
    fetch_ready(&mut client).await;
    let prepared = client
        .prepare_improvement_exam(&good_selections())
        .expect("prepare");
    match client
        .submit_improvement_exam(prepared.confirmation, NOW)
        .await
        .expect("submit")
    {
        ImprovementSubmitOutcome::PaymentRequired { flag, post_sent } => {
            assert_eq!(flag.signal, PaymentSignal::Response);
            assert!(post_sent);
        }
        other => panic!("expected PaymentRequired, got {other:?}"),
    }
    assert_eq!(transport.count_method(Method::Post), 1);
    assert_eq!(
        transport.remaining(),
        0,
        "no payment page fetched after the flag"
    );

    // Fee demanded via redirect: refused, not followed.
    let (transport, ()) = setup();
    transport.push_html(&good_page());
    transport.push_redirect("/enc-mock/pay-exam-fee", Vec::new());
    let mut client = signed_in(Arc::clone(&transport)).await;
    fetch_ready(&mut client).await;
    let prepared = client
        .prepare_improvement_exam(&good_selections())
        .expect("prepare");
    match client
        .submit_improvement_exam(prepared.confirmation, NOW)
        .await
        .expect("submit")
    {
        ImprovementSubmitOutcome::PaymentRequired { flag, post_sent } => {
            assert_eq!(flag.signal, PaymentSignal::Redirect);
            assert!(post_sent);
        }
        other => panic!("expected PaymentRequired, got {other:?}"),
    }
    assert_eq!(transport.count_method(Method::Post), 1);
    assert_eq!(
        transport.requests().len(),
        3,
        "dashboard + form GET + one POST only"
    );
}

#[tokio::test]
async fn unknown_outcome_is_terminal_and_never_retried() {
    // Sent, answer lost.
    let (transport, ()) = setup();
    transport.push_html(&good_page());
    transport.push_error(TransportError::sent_unknown("mock timeout"));
    let mut client = signed_in(Arc::clone(&transport)).await;
    fetch_ready(&mut client).await;
    let prepared = client
        .prepare_improvement_exam(&good_selections())
        .expect("prepare");
    let outcome = client
        .submit_improvement_exam(prepared.confirmation, NOW)
        .await
        .expect("submit");
    assert_eq!(outcome, ImprovementSubmitOutcome::OutcomeUnknown);
    assert_eq!(
        transport.count_method(Method::Post),
        1,
        "one attempt, no retry"
    );
    assert!(client.prepare_improvement_exam(&good_selections()).is_err());

    // 307 would re-POST: unknown, never resent.
    let (transport, ()) = setup();
    transport.push_html(&good_page());
    transport.push_response(
        307,
        vec![(
            "Location".to_string(),
            "/enc-mock/improvement-submit".to_string(),
        )],
        Vec::new(),
        Vec::new(),
    );
    let mut client = signed_in(Arc::clone(&transport)).await;
    fetch_ready(&mut client).await;
    let prepared = client
        .prepare_improvement_exam(&good_selections())
        .expect("prepare");
    let outcome = client
        .submit_improvement_exam(prepared.confirmation, NOW)
        .await
        .expect("submit");
    assert_eq!(outcome, ImprovementSubmitOutcome::OutcomeUnknown);
    assert_eq!(transport.count_method(Method::Post), 1);

    // Unrecognised wording is unknown, never assumed success.
    let (transport, ()) = setup();
    transport.push_html(&good_page());
    transport.push_html(&format!("<html><body>{MENU}<p>Done.</p></body></html>"));
    let mut client = signed_in(Arc::clone(&transport)).await;
    fetch_ready(&mut client).await;
    let prepared = client
        .prepare_improvement_exam(&good_selections())
        .expect("prepare");
    let outcome = client
        .submit_improvement_exam(prepared.confirmation, NOW)
        .await
        .expect("submit");
    assert_eq!(outcome, ImprovementSubmitOutcome::OutcomeUnknown);
    assert_eq!(transport.count_method(Method::Post), 1);
}

#[tokio::test]
async fn never_sent_is_not_sent_and_confirmation_still_consumed() {
    let (transport, ()) = setup();
    transport.push_html(&good_page());
    transport.push_error(TransportError::never_sent("mock dns failure"));
    let mut client = signed_in(Arc::clone(&transport)).await;
    fetch_ready(&mut client).await;
    let prepared = client
        .prepare_improvement_exam(&good_selections())
        .expect("prepare");
    let outcome = client
        .submit_improvement_exam(prepared.confirmation, NOW)
        .await
        .expect("submit");
    assert_eq!(outcome, ImprovementSubmitOutcome::NotSent);
    assert_eq!(transport.count_method(Method::Post), 1, "the one attempt");
    // Even never-sent consumes the confirmation: re-fetch and
    // re-confirm, never a silent resend.
    assert!(client.prepare_improvement_exam(&good_selections()).is_err());
}

#[tokio::test]
async fn validation_refuses_unserved_and_empty_selections() {
    let (transport, ()) = setup();
    transport.push_html(&good_page());
    let mut client = signed_in(Arc::clone(&transport)).await;
    fetch_ready(&mut client).await;
    for bad in [
        // Value the ERP never served.
        vec![
            selection("subjects", &["CS999"]),
            selection("examType", &["IMP"]),
            selection("remark", &[""]),
        ],
        // No subject chosen: empty registration never submits.
        vec![
            selection("subjects", &[]),
            selection("examType", &["IMP"]),
            selection("remark", &[""]),
        ],
        // Required select left empty.
        vec![
            selection("subjects", &["CS301"]),
            selection("examType", &[]),
            selection("remark", &[""]),
        ],
        // Field omitted entirely: defaults never submit silently.
        vec![
            selection("subjects", &["CS301"]),
            selection("examType", &["IMP"]),
        ],
        // Unknown field name.
        vec![
            selection("subjects", &["CS301"]),
            selection("examType", &["IMP"]),
            selection("remark", &[""]),
            selection("hackerField", &["x"]),
        ],
        // Duplicate selection entry.
        vec![
            selection("subjects", &["CS301"]),
            selection("subjects", &["CS302"]),
            selection("examType", &["IMP"]),
            selection("remark", &[""]),
        ],
    ] {
        assert!(
            client.prepare_improvement_exam(&bad).is_err(),
            "must refuse: {bad:?}"
        );
    }
    assert_eq!(transport.count_method(Method::Post), 0);
    // The form survives failed prepares; a valid one still works.
    assert!(client.prepare_improvement_exam(&good_selections()).is_ok());
}

#[tokio::test]
async fn already_registered_and_ambiguous_forms_never_submit() {
    // Already-registered wording, no form.
    let (transport, ()) = setup();
    transport.push_html(&format!(
        "<html><body>{MENU}<p>You have already registered for the improvement exam.</p></body></html>"
    ));
    let mut client = signed_in(Arc::clone(&transport)).await;
    assert_eq!(
        client.fetch_improvement_exam(NOW).await.expect("fetch"),
        ImprovementExamFetch::AlreadyRegistered
    );
    assert!(client.prepare_improvement_exam(&good_selections()).is_err());
    assert_eq!(transport.count_method(Method::Post), 0);

    // Two candidate POST forms: ambiguous, drift, no guess.
    let (transport, ()) = setup();
    transport.push_html(&format!(
        "<html><body>{MENU}\
         <form action=\"/enc-mock/a\" method=\"post\">{GOOD_FORM}</form>\
         <form action=\"/enc-mock/b\" method=\"post\">{GOOD_FORM}</form>\
         </body></html>"
    ));
    let mut client = signed_in(Arc::clone(&transport)).await;
    let err = client
        .fetch_improvement_exam(NOW)
        .await
        .expect_err("ambiguous");
    assert!(matches!(
        err,
        ClientError::Erp(ErpError::UnrecognisedLayout { .. })
    ));
    assert_eq!(transport.count_method(Method::Post), 0);

    // Two submit controls: which registers is a guess.
    let (transport, ()) = setup();
    transport.push_html(&form_page(
        &format!("{GOOD_FORM}<input type=\"submit\" name=\"btnDraft\" value=\"Save Draft\">"),
        "/enc-mock/improvement-submit",
    ));
    let mut client = signed_in(Arc::clone(&transport)).await;
    assert!(client.fetch_improvement_exam(NOW).await.is_err());
    assert_eq!(transport.count_method(Method::Post), 0);
}

#[tokio::test]
async fn rejected_wording_and_redirect_success_classify() {
    // Validation rejection wording.
    let (transport, ()) = setup();
    transport.push_html(&good_page());
    transport.push_html(&format!(
        "<html><body>{MENU}<p>Please select at least one subject.</p></body></html>"
    ));
    let mut client = signed_in(Arc::clone(&transport)).await;
    fetch_ready(&mut client).await;
    let prepared = client
        .prepare_improvement_exam(&good_selections())
        .expect("prepare");
    let outcome = client
        .submit_improvement_exam(prepared.confirmation, NOW)
        .await
        .expect("submit");
    assert_eq!(outcome, ImprovementSubmitOutcome::Rejected);
    assert_eq!(transport.count_method(Method::Post), 1);

    // POST → 302 → confirmation page (GET follow, one POST).
    let (transport, ()) = setup();
    transport.push_html(&good_page());
    transport.push_redirect("/enc-mock/improvement-done", Vec::new());
    transport.push_html(&success_page());
    let mut client = signed_in(Arc::clone(&transport)).await;
    fetch_ready(&mut client).await;
    let prepared = client
        .prepare_improvement_exam(&good_selections())
        .expect("prepare");
    let outcome = client
        .submit_improvement_exam(prepared.confirmation, NOW)
        .await
        .expect("submit");
    assert_eq!(outcome, ImprovementSubmitOutcome::Registered);
    assert_eq!(transport.count_method(Method::Post), 1);
    assert_eq!(transport.count_method(Method::Get), 3);
}

#[tokio::test]
async fn signed_out_fetch_sends_nothing() {
    let transport = Arc::new(ScriptedTransport::new());
    let mut client = ErpClient::new(Arc::clone(&transport), ErpClientConfig::default());
    let err = client
        .fetch_improvement_exam(NOW)
        .await
        .expect_err("signed out");
    assert!(matches!(err, ClientError::Erp(ErpError::SessionExpired)));
    assert!(transport.requests().is_empty());
}
