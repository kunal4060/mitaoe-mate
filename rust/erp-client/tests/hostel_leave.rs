//! Hostel Leave Apply write path — mock only.
//!
//! Every form below is invented. No real ERP page, no real
//! submit, no payment page: the scripted transport records what
//! would have been sent so the tests can prove one confirmation
//! = one POST, double-submit impossible, unknown outcome never
//! retried, demo never sends.

use std::sync::Arc;

use erp_client::cookies::CookieJar;
use erp_client::hostel_leave::{
    FieldKind, FlowState, HostelLeaveError, HostelLeaveFlow, HostelLeaveMode, SubmitOutcome,
    discover_form, fetch_form, submit,
};
use erp_client::mock::ScriptedTransport;
use erp_client::transport::TransportError;
use erp_client::url::Origin;
use erp_proto::http::Method;

const PAGE: &str = "https://mitaoe.mastersofterp.in/enc-session/hostel-leave";
const NOW: u64 = 1_800_000_000;

/// Invented leave form exercising the discovery surface: hidden
/// token, disabled printed fact, readonly field, printed-format
/// date, ISO date, select, radio group, checkbox group, single
/// required checkbox, textarea, named submit.
fn form_html() -> &'static str {
    r#"<html><body>
    <nav><a href="/enc/payment">Online Payment</a>
    <a href="/enc/leave">Hostel Leave Apply</a></nav>
    <h3>Hostel Leave Apply</h3>
    <form action="/enc-session/hostel-leave-submit" method="post">
      <input type="hidden" name="__token" value="tok-secret-1">
      <table>
      <tr><td>Room</td><td><input type="text" name="room" value="B-101" disabled></td></tr>
      <tr><td><label for="from">Leave From *</label></td>
          <td><input type="text" id="from" name="from_date" placeholder="dd/mm/yyyy" required></td></tr>
      <tr><td><label for="to">Leave To</label></td>
          <td><input type="date" id="to" name="to_date" required></td></tr>
      <tr><td>Leave Type</td><td>
          <select name="leave_type" required>
            <option value="">-- Select --</option>
            <option value="HOME">Home Visit</option>
            <option value="MED" selected>Medical</option>
          </select></td></tr>
      <tr><td>Travel Mode</td><td>
          <input type="radio" name="travel" value="BUS"> Bus
          <input type="radio" name="travel" value="TRAIN" checked> Train
      </td></tr>
      <tr><td>Facilities</td><td>
          <input type="checkbox" name="fac" value="MESS"> Mess Rebate
          <input type="checkbox" name="fac" value="LAUNDRY" checked> Laundry
      </td></tr>
      <tr><td><label for="reason">Reason *</label></td>
          <td><textarea id="reason" name="reason" maxlength="200"></textarea></td></tr>
      <tr><td>Guardian Phone</td>
          <td><input type="tel" name="phone" value="9000000000" readonly></td></tr>
      <tr><td colspan="2">
          <input type="checkbox" name="declare" value="YES" required>
          I confirm the details are correct
      </td></tr>
      </table>
      <input type="submit" name="btnSubmit" value="Apply Leave">
      <input type="reset" value="Clear">
    </form></body></html>"#
}

fn origin() -> Origin {
    Origin::erp()
}

fn filled_flow(mode: HostelLeaveMode) -> HostelLeaveFlow {
    let form = discover_form(form_html(), PAGE, &origin()).expect("discover");
    let mut flow = HostelLeaveFlow::new(form, mode);
    flow.set_value("from_date", vec!["2027-02-01".to_string()])
        .expect("from");
    flow.set_value("to_date", vec!["2027-02-05".to_string()])
        .expect("to");
    flow.set_value("reason", vec!["Family function".to_string()])
        .expect("reason");
    flow.set_value("declare", vec!["YES".to_string()])
        .expect("declare");
    flow
}

#[test]
fn discovery_is_verbatim_fields_options_labels_required() {
    let form = discover_form(form_html(), PAGE, &origin()).expect("discover");
    assert_eq!(form.hidden_count(), 1);
    assert_eq!(form.submit_label.as_deref(), Some("Apply Leave"));
    // UI seam: hidden never renders; 9 visible fields in order.
    let ui: Vec<&str> = form
        .ui_fields()
        .iter()
        .map(|field| field.name.as_str())
        .collect();
    assert_eq!(
        ui,
        [
            "room",
            "from_date",
            "to_date",
            "leave_type",
            "travel",
            "fac",
            "reason",
            "phone",
            "declare"
        ]
    );
    let from = form.field("from_date").expect("from_date");
    assert_eq!(from.label.as_deref(), Some("Leave From *"));
    assert!(from.required);
    assert!(matches!(&from.kind, FieldKind::Date(format) if format.pattern() == "dd/mm/yyyy"));
    let to = form.field("to_date").expect("to_date");
    assert!(matches!(&to.kind, FieldKind::Date(format) if format.pattern() == "yyyy-mm-dd"));
    let leave_type = form.field("leave_type").expect("leave_type");
    assert_eq!(leave_type.options.len(), 3);
    assert_eq!(leave_type.options[1].value, "HOME");
    assert_eq!(leave_type.options[1].label, "Home Visit");
    assert_eq!(leave_type.prefilled, ["MED"], "served selected wins");
    let travel = form.field("travel").expect("travel");
    assert_eq!(travel.kind, FieldKind::RadioGroup);
    assert_eq!(travel.options[0].label, "Bus");
    assert_eq!(travel.prefilled, ["TRAIN"]);
    let fac = form.field("fac").expect("fac");
    assert_eq!(fac.kind, FieldKind::CheckboxGroup);
    assert_eq!(fac.prefilled, ["LAUNDRY"]);
    let declare = form.field("declare").expect("declare");
    assert_eq!(declare.kind, FieldKind::SingleCheckbox);
    assert!(declare.required);
    assert_eq!(
        declare.options[0].label,
        "I confirm the details are correct"
    );
    let room = form.field("room").expect("room");
    assert!(room.disabled && !room.editable());
    let phone = form.field("phone").expect("phone");
    assert!(phone.readonly && !phone.editable());
    // Secrets/personal prefilled values never in Debug.
    let shown = format!("{form:?}");
    assert!(!shown.contains("tok-secret-1"), "{shown}");
    assert!(!shown.contains("B-101"), "{shown}");
    assert!(!shown.contains("9000000000"), "{shown}");
    assert!(!shown.contains("enc-session"), "{shown}");
}

#[test]
fn unknown_and_ambiguous_forms_refuse_loudly() {
    let origin = origin();
    // No form at all.
    assert_eq!(
        discover_form("<html><body><p>hi</p></body></html>", PAGE, &origin),
        Err(HostelLeaveError::NoForm)
    );
    // GET form: leave details must never travel in a URL.
    let get = r#"<form method="get" action="/x">
        <input type="text" name="reason" required>
        <input type="submit" value="Apply"></form>"#;
    assert_eq!(
        discover_form(get, PAGE, &origin),
        Err(HostelLeaveError::NotPost)
    );
    // Two candidate POST forms: refuse to guess.
    let two = format!("{0}{0}", form_html());
    assert_eq!(
        discover_form(&two, PAGE, &origin),
        Err(HostelLeaveError::AmbiguousForm { count: 2 })
    );
    // Multipart (file upload shape): unsupported, loud.
    let multipart = r#"<form method="post" enctype="multipart/form-data" action="/x">
        <input type="text" name="reason" required>
        <input type="submit" value="Apply"></form>"#;
    assert!(matches!(
        discover_form(multipart, PAGE, &origin),
        Err(HostelLeaveError::UnsupportedEnctype { .. })
    ));
    // Off-pin action.
    let off_pin = r#"<form method="post" action="https://evil.example/x">
        <input type="text" name="reason" required>
        <input type="submit" value="Apply"></form>"#;
    assert_eq!(
        discover_form(off_pin, PAGE, &origin),
        Err(HostelLeaveError::OffPinAction)
    );
    // Two submit controls (draft vs apply): refuse to guess.
    let two_submits = r#"<form method="post" action="/x">
        <input type="text" name="reason" required>
        <input type="submit" name="draft" value="Save Draft">
        <input type="submit" name="apply" value="Apply"></form>"#;
    assert_eq!(
        discover_form(two_submits, PAGE, &origin),
        Err(HostelLeaveError::MultipleSubmitControls { count: 2 })
    );
    // No submit control.
    let no_submit = r#"<form method="post" action="/x">
        <input type="text" name="reason" required></form>"#;
    assert_eq!(
        discover_form(no_submit, PAGE, &origin),
        Err(HostelLeaveError::NoSubmitControl)
    );
    // Login bounce is session expiry, not a leave form.
    let login = r#"<form method="post" action="/login">
        <input type="text" name="user"><input type="password" name="txt_password">
        <input type="submit" value="Login"></form>"#;
    assert_eq!(
        discover_form(login, PAGE, &origin),
        Err(HostelLeaveError::SessionExpired)
    );
}

#[test]
fn unknown_required_and_payment_shapes_refuse_loudly() {
    let origin = origin();
    // Required file upload: unknown, loud, named.
    let file = r#"<form method="post" action="/x">
        <label for="doc">Medical Certificate *</label>
        <input type="file" id="doc" name="certificate" required>
        <input type="submit" value="Apply"></form>"#;
    assert!(matches!(
        discover_form(file, PAGE, &origin),
        Err(HostelLeaveError::UnknownFieldType { ref name, .. }) if name == "certificate"
    ));
    // Captcha inside a leave form: loud unknown.
    let captcha = r#"<form method="post" action="/x">
        <input type="text" name="reason" required>
        <input type="text" name="captcha_answer" required>
        <input type="submit" value="Apply"></form>"#;
    assert!(matches!(
        discover_form(captcha, PAGE, &origin),
        Err(HostelLeaveError::UnknownFieldType { .. })
    ));
    // Unnamed required field.
    let unnamed = r#"<form method="post" action="/x">
        <label>Reason *</label><input type="text" required>
        <input type="submit" value="Apply"></form>"#;
    assert!(matches!(
        discover_form(unnamed, PAGE, &origin),
        Err(HostelLeaveError::UnnamedField { .. })
    ));
    // Duplicate editable name outside a group.
    let duplicate = r#"<form method="post" action="/x">
        <input type="text" name="reason" required>
        <input type="text" name="reason">
        <input type="submit" value="Apply"></form>"#;
    assert_eq!(
        discover_form(duplicate, PAGE, &origin),
        Err(HostelLeaveError::DuplicateField {
            name: "reason".to_string()
        })
    );
    // Payment-shaped form under the leave label: never.
    let payment = r#"<form method="post" action="/x">
        <label for="amt">Hostel Fees Amount</label>
        <input type="text" id="amt" name="amount" required>
        <input type="submit" value="Pay Now"></form>"#;
    assert!(matches!(
        discover_form(payment, PAGE, &origin),
        Err(HostelLeaveError::PaymentLikeForm { .. })
    ));
    // Select with no options.
    let empty_select = r#"<form method="post" action="/x">
        <select name="leave_type" required></select>
        <input type="submit" value="Apply"></form>"#;
    assert_eq!(
        discover_form(empty_select, PAGE, &origin),
        Err(HostelLeaveError::EmptyOptions {
            name: "leave_type".to_string()
        })
    );
}

#[test]
fn date_format_comes_from_the_printed_page_or_refuses() {
    let origin = origin();
    // Date-like label, no printed format anywhere: loud, no guess.
    let no_format = r#"<form method="post" action="/x">
        <label for="d">From Date *</label>
        <input type="text" id="d" name="from_date" required>
        <input type="submit" value="Apply"></form>"#;
    assert_eq!(
        discover_form(no_format, PAGE, &origin),
        Err(HostelLeaveError::UnknownDateFormat {
            name: "from_date".to_string()
        })
    );
    // Ambiguous prefilled value cannot disambiguate the format.
    let ambiguous = r#"<form method="post" action="/x">
        <label for="d">From Date *</label>
        <input type="text" id="d" name="from_date" value="01/02/2027" required>
        <input type="submit" value="Apply"></form>"#;
    assert!(matches!(
        discover_form(ambiguous, PAGE, &origin),
        Err(HostelLeaveError::UnknownDateFormat { .. })
    ));
    // Unambiguous prefilled value (25 cannot be a month) reads
    // day-first and seeds the UI in ISO.
    let unambiguous = r#"<form method="post" action="/x">
        <label for="d">From Date *</label>
        <input type="text" id="d" name="from_date" value="25/02/2027" required>
        <input type="submit" value="Apply"></form>"#;
    let form = discover_form(unambiguous, PAGE, &origin).expect("discover");
    let field = form.field("from_date").expect("from_date");
    assert!(matches!(&field.kind, FieldKind::Date(format) if format.pattern() == "dd/mm/yyyy"));
    assert_eq!(field.prefilled, ["2027-02-25"]);
    assert_eq!(field.prefilled_printed.as_deref(), Some("25/02/2027"));
    // Printed month-name format.
    let month_name = r#"<form method="post" action="/x">
        <label for="d">From Date (dd-Mon-yyyy) *</label>
        <input type="text" id="d" name="from_date" required>
        <input type="submit" value="Apply"></form>"#;
    let form = discover_form(month_name, PAGE, &origin).expect("discover");
    let field = form.field("from_date").expect("from_date");
    assert!(matches!(&field.kind, FieldKind::Date(format) if format.pattern() == "dd-Mon-yyyy"));
}

#[test]
fn validation_blocks_bad_drafts_before_any_post() {
    let form = discover_form(form_html(), PAGE, &origin()).expect("discover");
    let mut flow = HostelLeaveFlow::new(form, HostelLeaveMode::Real);
    // Required fields empty: loud list, still editing.
    let error = flow.prepare().expect_err("required");
    assert!(matches!(error, HostelLeaveError::Validation { .. }));
    assert_eq!(flow.state(), FlowState::Editing);
    // Unknown field / readonly override refuse at edit time.
    assert!(matches!(
        flow.set_value("nope", vec!["x".to_string()]),
        Err(HostelLeaveError::UnknownInputField { .. })
    ));
    assert!(matches!(
        flow.set_value("phone", vec!["1".to_string()]),
        Err(HostelLeaveError::NotEditable { .. })
    ));
    assert!(matches!(
        flow.set_value("room", vec!["C-1".to_string()]),
        Err(HostelLeaveError::NotEditable { .. })
    ));
    // Impossible calendar date and unserved option are caught.
    let mut flow = filled_flow(HostelLeaveMode::Real);
    flow.set_value("from_date", vec!["2027-02-31".to_string()])
        .expect("set");
    assert!(matches!(
        flow.prepare(),
        Err(HostelLeaveError::Validation { .. })
    ));
    let mut flow = filled_flow(HostelLeaveMode::Real);
    flow.set_value("leave_type", vec!["PARTY".to_string()])
        .expect("set");
    assert!(matches!(
        flow.prepare(),
        Err(HostelLeaveError::Validation { .. })
    ));
    // Leap day is a real date.
    let mut flow = filled_flow(HostelLeaveMode::Real);
    flow.set_value("from_date", vec!["2028-02-29".to_string()])
        .expect("set");
    flow.prepare().expect("leap day prepares");
}

#[tokio::test]
async fn one_confirmation_one_post_exact_body() {
    let transport = Arc::new(ScriptedTransport::new());
    transport.push_html("<html><body><p>Application submitted successfully.</p></body></html>");
    let mut jar = CookieJar::new(origin().host());
    let mut flow = filled_flow(HostelLeaveMode::Real);
    let summary = flow.prepare().expect("prepare");
    assert_eq!(summary.hidden_field_count, 1);
    assert_eq!(summary.submit_label.as_deref(), Some("Apply Leave"));
    // Date row shows ISO and the printed format it travels in.
    assert!(
        summary
            .rows
            .iter()
            .any(|row| row.display == "2027-02-01 (sent as 01/02/2027)"),
        "{summary:?}"
    );
    // Hidden token value is not in the summary.
    assert!(!format!("{summary:?}").contains("tok-secret-1"));
    let permit = flow.confirmation_permit().expect("permit");
    let outcome = submit(&transport, &origin(), &mut jar, &mut flow, permit, NOW)
        .await
        .expect("submit");
    assert_eq!(outcome, SubmitOutcome::Submitted);
    assert_eq!(flow.state(), FlowState::Submitted);
    assert_eq!(transport.count_method(Method::Post), 1);
    assert_eq!(transport.remaining(), 0);
    let requests = transport.requests();
    let body = String::from_utf8(requests[0].body.clone()).expect("utf8 body");
    assert!(!requests[0].retry, "leave POST is never retryable");
    for pair in [
        "__token=tok-secret-1",
        "from_date=01%2F02%2F2027",
        "to_date=2027-02-05",
        "leave_type=MED",
        "travel=TRAIN",
        "fac=LAUNDRY",
        "reason=Family+function",
        "phone=9000000000",
        "declare=YES",
        "btnSubmit=Apply+Leave",
    ] {
        assert!(body.contains(pair), "missing {pair} in {body}");
    }
    assert!(!body.contains("room="), "disabled never travels: {body}");
    // Double-submit is impossible: no second permit, no second POST.
    assert_eq!(
        flow.confirmation_permit().err(),
        Some(HostelLeaveError::AlreadySubmitted)
    );
    assert_eq!(transport.count_method(Method::Post), 1);
}

#[tokio::test]
async fn edit_after_prepare_invalidates_the_permit() {
    let transport = Arc::new(ScriptedTransport::new());
    let mut jar = CookieJar::new(origin().host());
    let mut flow = filled_flow(HostelLeaveMode::Real);
    flow.prepare().expect("prepare");
    let stale = flow.confirmation_permit().expect("permit");
    flow.set_value("reason", vec!["Changed".to_string()])
        .expect("edit");
    let error = submit(&transport, &origin(), &mut jar, &mut flow, stale, NOW)
        .await
        .expect_err("stale permit refused");
    assert_eq!(error, HostelLeaveError::StaleConfirmation);
    assert_eq!(transport.count_method(Method::Post), 0);
}

#[tokio::test]
async fn demo_mode_never_sends() {
    let transport = Arc::new(ScriptedTransport::new());
    let mut jar = CookieJar::new(origin().host());
    let mut flow = filled_flow(HostelLeaveMode::Demo);
    flow.prepare().expect("demo prepares for display");
    let permit = flow.confirmation_permit().expect("permit");
    let error = submit(&transport, &origin(), &mut jar, &mut flow, permit, NOW)
        .await
        .expect_err("demo refuses");
    assert_eq!(error, HostelLeaveError::DemoDisabled);
    assert_eq!(transport.requests().len(), 0);
}

#[tokio::test]
async fn unknown_outcome_is_terminal_and_never_retried() {
    let transport = Arc::new(ScriptedTransport::new());
    transport.push_error(TransportError::sent_unknown("timeout"));
    let mut jar = CookieJar::new(origin().host());
    let mut flow = filled_flow(HostelLeaveMode::Real);
    flow.prepare().expect("prepare");
    let permit = flow.confirmation_permit().expect("permit");
    let error = submit(&transport, &origin(), &mut jar, &mut flow, permit, NOW)
        .await
        .expect_err("unknown");
    assert!(matches!(error, HostelLeaveError::OutcomeUnknown { .. }));
    assert_eq!(flow.state(), FlowState::OutcomeUnknown);
    assert_eq!(transport.count_method(Method::Post), 1);
    // No path back to a second POST from this flow.
    assert_eq!(
        flow.confirmation_permit().err(),
        Some(HostelLeaveError::AlreadySubmitted)
    );
    assert!(flow.prepare().is_err());
    assert_eq!(transport.count_method(Method::Post), 1);
}

#[tokio::test]
async fn never_sent_returns_to_confirmation() {
    let transport = Arc::new(ScriptedTransport::new());
    transport.push_error(TransportError::never_sent("dns"));
    transport.push_html("<html><body><p>Leave applied successfully.</p></body></html>");
    let mut jar = CookieJar::new(origin().host());
    let mut flow = filled_flow(HostelLeaveMode::Real);
    flow.prepare().expect("prepare");
    let permit = flow.confirmation_permit().expect("permit");
    let error = submit(&transport, &origin(), &mut jar, &mut flow, permit, NOW)
        .await
        .expect_err("never sent");
    assert_eq!(error, HostelLeaveError::NeverSent);
    assert_eq!(flow.state(), FlowState::AwaitingConfirmation);
    // Same confirmation, tapped again: now it lands, exactly once.
    let permit = flow.confirmation_permit().expect("permit again");
    submit(&transport, &origin(), &mut jar, &mut flow, permit, NOW)
        .await
        .expect("second tap lands");
    assert_eq!(flow.state(), FlowState::Submitted);
    assert_eq!(transport.remaining(), 0);
}

#[tokio::test]
async fn rejection_and_unrecognised_answers_are_not_success() {
    // ERP validation wording: rejected, terminal.
    let transport = Arc::new(ScriptedTransport::new());
    transport.push_html("<html><body><p>Please enter a valid reason. Error.</p></body></html>");
    let mut jar = CookieJar::new(origin().host());
    let mut flow = filled_flow(HostelLeaveMode::Real);
    flow.prepare().expect("prepare");
    let permit = flow.confirmation_permit().expect("permit");
    let error = submit(&transport, &origin(), &mut jar, &mut flow, permit, NOW)
        .await
        .expect_err("rejected");
    assert_eq!(error, HostelLeaveError::RejectedByErp { status: 200 });
    assert_eq!(flow.state(), FlowState::Rejected);
    assert_eq!(transport.count_method(Method::Post), 1);

    // Unrecognised 200: outcome unknown, never "probably done".
    let transport = Arc::new(ScriptedTransport::new());
    transport.push_html("<html><body><p>Welcome back.</p></body></html>");
    let mut jar = CookieJar::new(origin().host());
    let mut flow = filled_flow(HostelLeaveMode::Real);
    flow.prepare().expect("prepare");
    let permit = flow.confirmation_permit().expect("permit");
    let error = submit(&transport, &origin(), &mut jar, &mut flow, permit, NOW)
        .await
        .expect_err("unknown");
    assert!(matches!(error, HostelLeaveError::OutcomeUnknown { .. }));
    assert_eq!(flow.state(), FlowState::OutcomeUnknown);

    // 5xx after POST: may have been recorded — unknown, no retry.
    let transport = Arc::new(ScriptedTransport::new());
    transport.push_response(500, Vec::new(), Vec::new(), b"boom".to_vec());
    let mut jar = CookieJar::new(origin().host());
    let mut flow = filled_flow(HostelLeaveMode::Real);
    flow.prepare().expect("prepare");
    let permit = flow.confirmation_permit().expect("permit");
    let error = submit(&transport, &origin(), &mut jar, &mut flow, permit, NOW)
        .await
        .expect_err("unknown");
    assert!(matches!(error, HostelLeaveError::OutcomeUnknown { .. }));
    assert_eq!(transport.count_method(Method::Post), 1);
}

#[tokio::test]
async fn post_redirect_followed_once_with_get() {
    let transport = Arc::new(ScriptedTransport::new());
    transport.push_redirect("/enc-session/hostel-leave-done", Vec::new());
    transport.push_html("<html><body><p>Request submitted successfully.</p></body></html>");
    let mut jar = CookieJar::new(origin().host());
    let mut flow = filled_flow(HostelLeaveMode::Real);
    flow.prepare().expect("prepare");
    let permit = flow.confirmation_permit().expect("permit");
    submit(&transport, &origin(), &mut jar, &mut flow, permit, NOW)
        .await
        .expect("submitted via redirect");
    assert_eq!(transport.count_method(Method::Post), 1);
    assert_eq!(transport.count_method(Method::Get), 1);
    assert_eq!(transport.remaining(), 0);

    // Off-pin redirect after POST: unknown, never followed.
    let transport = Arc::new(ScriptedTransport::new());
    transport.push_redirect("https://evil.example/done", Vec::new());
    let mut jar = CookieJar::new(origin().host());
    let mut flow = filled_flow(HostelLeaveMode::Real);
    flow.prepare().expect("prepare");
    let permit = flow.confirmation_permit().expect("permit");
    let error = submit(&transport, &origin(), &mut jar, &mut flow, permit, NOW)
        .await
        .expect_err("unknown");
    assert!(matches!(error, HostelLeaveError::OutcomeUnknown { .. }));
    assert_eq!(transport.requests().len(), 1, "off-pin hop never sent");
}

#[tokio::test]
async fn fetch_form_uses_session_and_refuses_expiry() {
    let transport = Arc::new(ScriptedTransport::new());
    transport.push_html(form_html());
    let mut jar = CookieJar::new(origin().host());
    let form = fetch_form(&transport, &origin(), &mut jar, PAGE, NOW)
        .await
        .expect("fetch");
    assert_eq!(form.ui_fields().len(), 9);
    assert_eq!(transport.count_method(Method::Get), 1);
    assert_eq!(transport.count_method(Method::Post), 0);

    // Expired session bounce: loud, no form, no POST.
    let transport = Arc::new(ScriptedTransport::new());
    transport.push_html(
        "<form method='post' action='/login'><input type='password' name='txt_password'>\
         <input type='submit' value='Login'></form>",
    );
    let mut jar = CookieJar::new(origin().host());
    let error = fetch_form(&transport, &origin(), &mut jar, PAGE, NOW)
        .await
        .expect_err("expired");
    assert_eq!(error, HostelLeaveError::SessionExpired);
    assert_eq!(transport.count_method(Method::Post), 0);
}
