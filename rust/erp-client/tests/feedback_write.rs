//! Feedback Submission write path: mock-only tests.
//!
//! Every page here is invented fixture HTML and every send goes to
//! the scripted in-memory transport — no real ERP, no real
//! account, no real submit. The rating options in the fixtures are
//! fixture wording, not a claimed real scale: the module must
//! carry whatever options are printed, verbatim.

use std::collections::BTreeMap;
use std::sync::Arc;

use erp_client::Origin;
use erp_client::feedback_write::{
    FeedbackAnswer, FeedbackFieldKind, FeedbackFieldRole, FeedbackMode, FeedbackOutcome,
    FeedbackPageState, FeedbackWriteError, Requiredness, discover_feedback_page,
};
use erp_client::mock::ScriptedTransport;
use erp_client::transport::TransportError;
use erp_proto::http::Method;

const PAGE: &str = "https://mitaoe.mastersofterp.in/enc/feedback-submission";

/// A served-form fixture: course select, faculty text, two radio
/// questions with printed option labels, optional remarks, hidden
/// token, named submit. Option wording is the fixture's own.
fn form_html() -> String {
    r#"<!DOCTYPE html><html><body>
    <h1>Feedback Submission</h1>
    <form action="/enc/feedback-submit" method="post">
      <input type="hidden" name="__token" value="tok-secret-1">
      <label for="course">Course *</label>
      <select id="course" name="ddlCourse" required>
        <option value="">-- Select Course --</option>
        <option value="CS301">CS301 Mock Systems</option>
        <option value="CS302" selected>CS302 Mock Networks</option>
      </select>
      <label for="faculty">Faculty Name *</label>
      <input type="text" id="faculty" name="txtFaculty" value="Mock Faculty">
      <table>
        <tr><td>How clear were the lectures?</td>
            <td><label><input type="radio" name="q1" value="A" required> Very clear</label>
                <label><input type="radio" name="q1" value="B"> Mostly clear</label>
                <label><input type="radio" name="q1" value="C"> Not clear</label></td></tr>
        <tr><td>How fair was the assessment?</td>
            <td><input type="radio" id="q2a" name="q2" value="X"><label for="q2a">Fair</label>
                <input type="radio" id="q2b" name="q2" value="Y" checked><label for="q2b">Unfair</label></td></tr>
      </table>
      <label for="remarks">Remarks (Optional)</label>
      <textarea id="remarks" name="txtRemarks" maxlength="200"></textarea>
      <input type="submit" name="btnSubmit" value="Submit Feedback">
    </form>
    </body></html>"#
        .to_string()
}

fn schema(html: &str) -> erp_client::feedback_write::FeedbackFormSchema {
    match discover_feedback_page(html, PAGE, &Origin::erp()).expect("discovery") {
        FeedbackPageState::Form(schema) => schema,
        other => panic!("expected a form, got {other:?}"),
    }
}

fn answers(pairs: &[(&str, FeedbackAnswer)]) -> BTreeMap<String, FeedbackAnswer> {
    pairs
        .iter()
        .map(|(name, answer)| (name.to_string(), answer.clone()))
        .collect()
}

fn full_answers() -> BTreeMap<String, FeedbackAnswer> {
    answers(&[
        ("ddlCourse", FeedbackAnswer::Choice("CS301".into())),
        ("txtFaculty", FeedbackAnswer::Text("Mock Faculty".into())),
        ("q1", FeedbackAnswer::Choice("B".into())),
        ("q2", FeedbackAnswer::Choice("X".into())),
        // remarks left blank: printed optional.
    ])
}

#[test]
fn discovery_carries_printed_fields_options_and_defaults_verbatim() {
    let schema = schema(&form_html());
    let names: Vec<&str> = schema.fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["ddlCourse", "txtFaculty", "q1", "q2", "txtRemarks"]);

    let course = &schema.fields[0];
    assert_eq!(course.label, "Course *");
    assert_eq!(course.role, FeedbackFieldRole::Course);
    assert_eq!(course.kind, FeedbackFieldKind::SingleChoice);
    assert_eq!(course.requiredness, Requiredness::Required);
    let course_options: Vec<(&str, &str)> = course
        .options
        .iter()
        .map(|o| (o.value.as_str(), o.label.as_str()))
        .collect();
    assert_eq!(
        course_options,
        [
            ("", "-- Select Course --"),
            ("CS301", "CS301 Mock Systems"),
            ("CS302", "CS302 Mock Networks"),
        ]
    );
    assert_eq!(
        course.prefilled,
        Some(FeedbackAnswer::Choice("CS302".into()))
    );

    let faculty = &schema.fields[1];
    assert_eq!(faculty.role, FeedbackFieldRole::Faculty);
    assert_eq!(
        faculty.prefilled,
        Some(FeedbackAnswer::Text("Mock Faculty".into()))
    );

    let q1 = &schema.fields[2];
    assert_eq!(q1.label, "How clear were the lectures?");
    assert_eq!(q1.role, FeedbackFieldRole::Question);
    assert_eq!(q1.requiredness, Requiredness::Required);
    let q1_options: Vec<(&str, &str)> = q1
        .options
        .iter()
        .map(|o| (o.value.as_str(), o.label.as_str()))
        .collect();
    assert_eq!(
        q1_options,
        [
            ("A", "Very clear"),
            ("B", "Mostly clear"),
            ("C", "Not clear")
        ]
    );
    assert_eq!(q1.prefilled, None);

    let q2 = &schema.fields[3];
    assert_eq!(q2.label, "How fair was the assessment?");
    // No required marker printed anywhere for q2: unknown, not optional.
    assert_eq!(q2.requiredness, Requiredness::Unknown);
    assert_eq!(q2.prefilled, Some(FeedbackAnswer::Choice("Y".into())));

    let remarks = &schema.fields[4];
    assert_eq!(remarks.role, FeedbackFieldRole::Remarks);
    assert_eq!(remarks.requiredness, Requiredness::Optional);
    assert_eq!(remarks.max_length, Some(200));

    // Hidden token values and the action never leak into Debug.
    let shown = format!("{schema:?}");
    assert!(!shown.contains("tok-secret-1"), "{shown}");
    assert!(!shown.contains("feedback-submit"), "{shown}");
}

#[test]
fn already_submitted_and_read_only_states_show_printed_wording() {
    let done = "<html><body><h1>Feedback Submission</h1>\
        <p>Feedback already submitted for this course.</p></body></html>";
    match discover_feedback_page(done, PAGE, &Origin::erp()).expect("state") {
        FeedbackPageState::AlreadySubmitted { printed_message } => {
            assert_eq!(
                printed_message,
                "Feedback already submitted for this course"
            );
        }
        other => panic!("expected already-submitted, got {other:?}"),
    }

    let disabled = r#"<html><body><p>Feedback window is closed.</p>
      <form action="/enc/x" method="post">
        <label>Course <select name="c" disabled>
          <option value="1">Mock</option></select></label>
        <input type="submit" value="Submit" disabled>
      </form></body></html>"#;
    match discover_feedback_page(disabled, PAGE, &Origin::erp()).expect("state") {
        FeedbackPageState::ReadOnly { printed_message } => {
            assert_eq!(
                printed_message.as_deref(),
                Some("Feedback window is closed")
            );
        }
        other => panic!("expected read-only, got {other:?}"),
    }

    // Terminal states render no submit, live or demo.
    for html in [done, disabled] {
        let state = discover_feedback_page(html, PAGE, &Origin::erp()).expect("state");
        for mode in [FeedbackMode::Live, FeedbackMode::Demo] {
            let model = state.ui_model(mode);
            assert!(!model.submit_enabled);
            assert!(model.fields.is_empty());
            assert!(model.printed_message.is_some());
        }
    }
}

#[test]
fn discovery_refuses_ambiguous_or_unsafe_forms_loudly() {
    let origin = Origin::erp();
    let refuse = |html: &str, needle: &str| {
        let error = discover_feedback_page(html, PAGE, &origin).expect_err("must refuse");
        assert!(
            error.to_string().contains(needle),
            "{error} should mention {needle:?}"
        );
    };

    // Two candidate POST forms: never guess which submits.
    refuse(
        &format!("{}{}", form_html(), form_html()),
        "candidate feedback forms",
    );
    // GET form: answers must never travel in a URL.
    refuse(
        &form_html().replace("method=\"post\"", "method=\"get\""),
        "does not submit by POST",
    );
    // Off-origin action.
    refuse(
        &form_html().replace("/enc/feedback-submit", "https://evil.example/x"),
        "off the ERP origin",
    );
    // Login bounce.
    refuse(
        "<form method='post'><input name='u'>\
         <input type='password' name='txt_password'></form>",
        "login form was served",
    );
    // Payment-shaped form: never part of feedback.
    refuse(
        &form_html().replace("Submit Feedback", "Pay Now"),
        "payment-shaped",
    );
    // File upload / multipart: unread mechanics, refuse.
    refuse(
        &form_html().replace(
            "<input type=\"submit\"",
            "<input type=\"file\" name=\"f\"><input type=\"submit\"",
        ),
        "cannot collect",
    );
    // Unnamed answerable control cannot be mapped.
    refuse(&form_html().replace("name=\"q1\"", ""), "no field name");
    // No form and no already-submitted wording: loud, not empty.
    refuse("<p>maintenance</p>", "no feedback form");
    // Two submit controls, neither printed as the submit action.
    refuse(
        &form_html().replace(
            "<input type=\"submit\" name=\"btnSubmit\" value=\"Submit Feedback\">",
            "<input type=\"submit\" name=\"a\" value=\"Go\">\
             <input type=\"submit\" name=\"b\" value=\"Proceed\">",
        ),
        "submit controls",
    );
}

#[tokio::test]
async fn draft_and_submit_buttons_pick_only_the_printed_submit() {
    let html = form_html().replace(
        "<input type=\"submit\" name=\"btnSubmit\" value=\"Submit Feedback\">",
        "<input type=\"submit\" name=\"btnDraft\" value=\"Save Draft\">\
         <input type=\"submit\" name=\"btnSubmit\" value=\"Submit Feedback\">",
    );
    let schema = schema(&html);
    let prepared = schema
        .prepare(FeedbackMode::Live, &full_answers())
        .expect("prepare");
    let summary = prepared.summary();
    assert_eq!(summary.len(), 5);
    assert_eq!(summary[0].display.as_deref(), Some("CS301 Mock Systems"));
    assert_eq!(summary[2].display.as_deref(), Some("Mostly clear"));
    assert_eq!(summary[4].display, None, "optional remarks left blank");
    // The POST carries the printed submit pair, never the draft's.
    let transport = Arc::new(ScriptedTransport::new());
    transport.push_html("<p>Your feedback has been submitted successfully.</p>");
    prepared
        .submit(&transport, Vec::new())
        .await
        .expect("submit");
    let requests = transport.requests();
    let body = String::from_utf8_lossy(&requests[0].body);
    assert!(body.contains("btnSubmit=Submit+Feedback"), "{body}");
    assert!(!body.contains("btnDraft"), "{body}");
}

#[test]
fn validation_refuses_invented_missing_and_unknown_required_answers() {
    let schema = schema(&form_html());
    let refuse = |answers: &BTreeMap<String, FeedbackAnswer>, needle: &str| {
        let error = schema
            .prepare(FeedbackMode::Live, answers)
            .expect_err("must refuse");
        assert!(
            matches!(error, FeedbackWriteError::Validation(_)),
            "{error:?}"
        );
        assert!(
            error.to_string().contains(needle),
            "{error} should mention {needle:?}"
        );
    };

    // An invented rating value the form never printed.
    let mut invented = full_answers();
    invented.insert("q1".into(), FeedbackAnswer::Choice("5".into()));
    refuse(&invented, "not one of the printed options");

    // Missing printed-required answer (and no prefilled default).
    let mut missing = full_answers();
    missing.remove("q1");
    refuse(&missing, "printed as required");

    // q2 prints no required marker and its prefilled default is
    // overridden with blank: unknown-required refuses, never guesses.
    let mut unknown = full_answers();
    unknown.insert("q2".into(), FeedbackAnswer::Choice(String::new()));
    refuse(&unknown, "does not print whether it is required");

    // Answer for a field the form never printed.
    let mut extra = full_answers();
    extra.insert("q99".into(), FeedbackAnswer::Choice("A".into()));
    refuse(&extra, "never printed");

    // Wrong answer shape for the printed control.
    let mut shape = full_answers();
    shape.insert("q1".into(), FeedbackAnswer::Text("great".into()));
    refuse(&shape, "does not match the printed control");

    // Printed maxlength honoured.
    let mut long = full_answers();
    long.insert("txtRemarks".into(), FeedbackAnswer::Text("x".repeat(201)));
    refuse(&long, "200-character limit");
}

#[test]
fn demo_mode_renders_schema_with_submit_disabled_and_refuses_prepare() {
    let state = discover_feedback_page(&form_html(), PAGE, &Origin::erp()).expect("state");
    let demo = state.ui_model(FeedbackMode::Demo);
    assert!(demo.demo);
    assert!(!demo.submit_enabled);
    assert_eq!(demo.fields.len(), 5);
    assert_eq!(demo.fields[2].label, "How clear were the lectures?");
    assert_eq!(demo.fields[2].options.len(), 3);

    let live = state.ui_model(FeedbackMode::Live);
    assert!(live.submit_enabled);
    assert!(!live.demo);

    let schema = schema(&form_html());
    let error = schema
        .prepare(FeedbackMode::Demo, &full_answers())
        .expect_err("demo must refuse");
    assert_eq!(error, FeedbackWriteError::DemoSubmitDisabled);
}

#[tokio::test]
async fn one_confirmation_sends_exactly_one_post_with_mapped_pairs() {
    let schema = schema(&form_html());
    let prepared = schema
        .prepare(FeedbackMode::Live, &full_answers())
        .expect("prepare");
    let transport = Arc::new(ScriptedTransport::new());
    transport.push_html(
        "<html><body><p>Your feedback has been submitted successfully.</p></body></html>",
    );

    let outcome = prepared
        .submit(&transport, vec![("Cookie".into(), "session=mock".into())])
        .await
        .expect("submit");
    assert_eq!(
        outcome,
        FeedbackOutcome::Submitted {
            printed_message: "Your feedback has been submitted successfully".to_string()
        }
    );
    assert_eq!(transport.count_method(Method::Post), 1);
    assert_eq!(transport.remaining(), 0);

    let requests = transport.requests();
    let request = &requests[0];
    assert!(!request.retry, "a submit POST is never retryable");
    assert_eq!(
        request.url,
        "https://mitaoe.mastersofterp.in/enc/feedback-submit"
    );
    // Served order: hidden, fields in printed order, submit last.
    // Optional blank remarks sends empty, as a browser would.
    assert_eq!(
        String::from_utf8_lossy(&request.body),
        "__token=tok-secret-1&ddlCourse=CS301&txtFaculty=Mock+Faculty\
         &q1=B&q2=X&txtRemarks=&btnSubmit=Submit+Feedback"
    );
    assert!(
        request
            .headers
            .iter()
            .any(|(name, value)| name == "Cookie" && value == "session=mock")
    );

    // Double-submit from the same confirmation: refused, no POST.
    let error = prepared
        .submit(&transport, Vec::new())
        .await
        .expect_err("second submit must refuse");
    assert_eq!(error, FeedbackWriteError::AlreadySpent);
    assert_eq!(transport.count_method(Method::Post), 1);
}

#[tokio::test]
async fn unknown_outcome_is_terminal_and_never_auto_retried() {
    let schema = schema(&form_html());
    let prepared = schema
        .prepare(FeedbackMode::Live, &full_answers())
        .expect("prepare");
    let transport = Arc::new(ScriptedTransport::new());
    transport.push_error(TransportError::sent_unknown("timeout"));

    let outcome = prepared
        .submit(&transport, Vec::new())
        .await
        .expect("submit");
    assert!(
        matches!(outcome, FeedbackOutcome::Unknown { .. }),
        "{outcome:?}"
    );
    assert_eq!(transport.count_method(Method::Post), 1);

    // No retry from this confirmation, whatever the caller does.
    assert_eq!(
        prepared.submit(&transport, Vec::new()).await,
        Err(FeedbackWriteError::AlreadySpent)
    );
    assert_eq!(transport.count_method(Method::Post), 1);
    assert_eq!(transport.remaining(), 0);
}

#[tokio::test]
async fn redirect_server_error_and_unreadable_answers_are_unknown_not_success() {
    for (status, body) in [
        (302, ""),
        (500, "boom"),
        (200, "<html><body><p>Welcome back.</p></body></html>"),
        (
            200,
            "<form method='post'><input name='u'>\
             <input type='password' name='txt_password'></form>",
        ),
    ] {
        let schema = schema(&form_html());
        let prepared = schema
            .prepare(FeedbackMode::Live, &full_answers())
            .expect("prepare");
        let transport = Arc::new(ScriptedTransport::new());
        transport.push_response(status, Vec::new(), Vec::new(), body.as_bytes().to_vec());
        let outcome = prepared
            .submit(&transport, Vec::new())
            .await
            .expect("submit");
        assert!(
            matches!(outcome, FeedbackOutcome::Unknown { .. }),
            "HTTP {status} body {body:?} => {outcome:?}"
        );
        assert_eq!(transport.count_method(Method::Post), 1);
    }
}

#[tokio::test]
async fn printed_rejection_and_never_sent_are_reported_honestly() {
    let schema = schema(&form_html());

    let prepared = schema
        .prepare(FeedbackMode::Live, &full_answers())
        .expect("prepare");
    let transport = Arc::new(ScriptedTransport::new());
    transport
        .push_html("<html><body><p>Please select an option for every question.</p></body></html>");
    assert_eq!(
        prepared
            .submit(&transport, Vec::new())
            .await
            .expect("submit"),
        FeedbackOutcome::Rejected {
            printed_message: "Please select an option for every question".to_string()
        }
    );
    assert_eq!(transport.count_method(Method::Post), 1);

    let prepared = schema
        .prepare(FeedbackMode::Live, &full_answers())
        .expect("prepare");
    let transport = Arc::new(ScriptedTransport::new());
    transport.push_error(TransportError::never_sent("dns"));
    assert_eq!(
        prepared
            .submit(&transport, Vec::new())
            .await
            .expect("submit"),
        FeedbackOutcome::NeverSent
    );
    // Even never-sent is terminal for this confirmation.
    assert_eq!(
        prepared.submit(&transport, Vec::new()).await,
        Err(FeedbackWriteError::AlreadySpent)
    );
    assert_eq!(transport.count_method(Method::Post), 1);
}

#[tokio::test]
async fn checkbox_groups_map_each_chosen_printed_value_once() {
    let html = r#"<html><body>
      <form action="/enc/fb" method="post">
        <p>Which facilities did you use? *</p>
        <label><input type="checkbox" name="fac" value="lib" required> Library</label>
        <label><input type="checkbox" name="fac" value="lab" checked> Labs</label>
        <label><input type="checkbox" name="fac" value="gym"> Gym</label>
        <button type="submit" name="btn" value="send">Submit</button>
      </form></body></html>"#;
    let schema = schema(html);
    assert_eq!(schema.fields.len(), 1);
    assert_eq!(schema.fields[0].kind, FeedbackFieldKind::MultiChoice);
    assert_eq!(
        schema.fields[0].prefilled,
        Some(FeedbackAnswer::Choices(vec!["lab".into()]))
    );

    let prepared = schema
        .prepare(
            FeedbackMode::Live,
            &answers(&[(
                "fac",
                FeedbackAnswer::Choices(vec!["lib".into(), "gym".into()]),
            )]),
        )
        .expect("prepare");
    assert_eq!(
        prepared.summary()[0].display.as_deref(),
        Some("Library, Gym")
    );
    let transport = Arc::new(ScriptedTransport::new());
    transport.push_html("<p>Feedback submitted. Thank you.</p>");
    let outcome = prepared
        .submit(&transport, Vec::new())
        .await
        .expect("submit");
    assert!(matches!(outcome, FeedbackOutcome::Submitted { .. }));
    let requests = transport.requests();
    assert_eq!(
        String::from_utf8_lossy(&requests[0].body),
        "fac=lib&fac=gym&btn=send"
    );
}
