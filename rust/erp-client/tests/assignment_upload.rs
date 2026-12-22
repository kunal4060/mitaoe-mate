//! Assignment Upload write path against a scripted transport.
//! Mock only: invented field names, invented session hrefs, no
//! network — the real ERP is never contacted, and no real
//! submission is ever made by any test (Kunal's order, 22 Dec
//! 2026). The served form in these fixtures is a shape to prove
//! discovery against, not a captured ERP form; capture is
//! docs/ASSIGNMENT-UPLOAD-CAPTURE.md.

use std::sync::Arc;

use erp_client::assignment_upload::{
    AssignmentSelection, AssignmentUploadError, AssignmentUploadOutcome, AssignmentUploadSession,
    HARD_MAX_FILE_BYTES, PickedAssignmentFile, discover_assignment_upload_form,
    prepare_assignment_upload,
};
use erp_client::mock::ScriptedTransport;
use erp_client::{CookieJar, Origin, TransportError};
use erp_proto::http::Method;

const NOW: u64 = 1_800_000_000;
const PAGE_URL: &str = "https://mitaoe.mastersofterp.in/enc-mock/assignment-upload";

/// A served-form shape: hidden token, subject + assignment
/// selects with printed options, a title text field, a file field
/// with accept, a named submit, and printed size/type rules.
const UPLOAD_PAGE: &str = r#"<!DOCTYPE html><html><body>
<h1>Assignment Upload</h1>
<p>Note: Maximum file size should not exceed 5 MB. Allowed formats: PDF, DOCX only.</p>
<form action="/enc-mock/assignment-upload/submit" method="post" enctype="multipart/form-data">
  <input type="hidden" name="_token" value="mock-token-1">
  <label for="subject">Subject</label>
  <select id="subject" name="ddlSubject" required>
    <option value="">-- Select Subject --</option>
    <option value="SUB1">Mock Subject One</option>
    <option value="SUB2">Mock Subject Two</option>
  </select>
  <label for="assignment">Assignment</label>
  <select id="assignment" name="ddlAssignment">
    <option value="">-- Select Assignment --</option>
    <option value="A1">Assignment 1</option>
    <option value="A2" disabled>Assignment 2 (closed)</option>
  </select>
  <label for="title">Title</label>
  <input type="text" id="title" name="txtTitle" maxlength="80">
  <label for="file">Upload File</label>
  <input type="file" id="file" name="fileUpload" accept=".pdf,.docx">
  <input type="submit" name="btnSubmit" value="Submit">
</form>
</body></html>"#;

fn origin() -> Origin {
    Origin::erp()
}

fn selection() -> AssignmentSelection {
    AssignmentSelection {
        values: vec![
            ("ddlSubject".to_string(), "SUB1".to_string()),
            ("ddlAssignment".to_string(), "A1".to_string()),
            ("txtTitle".to_string(), "Mock title".to_string()),
        ],
    }
}

fn pdf_file(bytes: usize) -> PickedAssignmentFile {
    PickedAssignmentFile {
        file_name: "mock-assignment.pdf".to_string(),
        bytes: vec![b'x'; bytes],
    }
}

fn prepared_session() -> AssignmentUploadSession {
    let form = discover_assignment_upload_form(UPLOAD_PAGE, PAGE_URL, &origin())
        .expect("mock form discovers");
    let prepared = prepare_assignment_upload(form, &selection(), pdf_file(1024), false)
        .expect("mock selection prepares");
    AssignmentUploadSession::new(prepared)
}

#[test]
fn discovery_reads_fields_options_and_printed_rules() {
    let form =
        discover_assignment_upload_form(UPLOAD_PAGE, PAGE_URL, &origin()).expect("discovers");
    assert_eq!(form.file_field, "fileUpload");
    assert_eq!(form.file_label, "Upload File");
    assert_eq!(form.accept, vec![".pdf".to_string(), ".docx".to_string()]);
    let names: Vec<&str> = form.fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["ddlSubject", "ddlAssignment", "txtTitle"]);
    let subject = &form.fields[0];
    assert_eq!(subject.label, "Subject");
    assert!(subject.required);
    assert_eq!(subject.options.len(), 3);
    assert_eq!(subject.options[1].label, "Mock Subject One");
    // Printed rules read from the page, not invented.
    assert_eq!(form.constraints.max_bytes, Some(5 * 1024 * 1024));
    assert_eq!(
        form.constraints.allowed_extensions,
        vec!["docx".to_string(), "pdf".to_string()]
    );
    assert!(form.printed_constraints_found());
    assert_eq!(form.effective_max_bytes(), 5 * 1024 * 1024);
    assert_eq!(form.fields[2].max_length, Some(80));
    // Debug never carries the action or the hidden token value.
    let shown = format!("{form:?}");
    assert!(!shown.contains("mock-token-1"), "{shown}");
    assert!(!shown.contains("enc-mock"), "{shown}");
}

#[test]
fn no_printed_rule_means_none_invented() {
    let page = UPLOAD_PAGE.replace(
        "<p>Note: Maximum file size should not exceed 5 MB. Allowed formats: PDF, DOCX only.</p>",
        "",
    );
    let form = discover_assignment_upload_form(&page, PAGE_URL, &origin()).expect("discovers");
    assert_eq!(form.constraints.max_bytes, None);
    assert!(form.constraints.allowed_extensions.is_empty());
    assert!(!form.printed_constraints_found());
    // Only the app hard cap applies.
    assert_eq!(form.effective_max_bytes(), HARD_MAX_FILE_BYTES);
}

#[test]
fn discovery_refuses_ambiguous_or_unsafe_forms() {
    let cases: Vec<(String, &str)> = vec![
        (
            "<html><body><p>No form here</p></body></html>".to_string(),
            "no file upload form",
        ),
        (
            UPLOAD_PAGE.replace("method=\"post\"", "method=\"get\""),
            "does not submit by POST",
        ),
        (
            UPLOAD_PAGE.replace("enctype=\"multipart/form-data\"", ""),
            "not multipart",
        ),
        (
            UPLOAD_PAGE.replace(
                "action=\"/enc-mock/assignment-upload/submit\"",
                "action=\"https://example.invalid/submit\"",
            ),
            "leaves the ERP origin",
        ),
        (
            UPLOAD_PAGE.replace(
                "<input type=\"submit\" name=\"btnSubmit\" value=\"Submit\">",
                "<input type=\"file\" name=\"secondFile\">\
                 <input type=\"submit\" name=\"btnSubmit\" value=\"Submit\">",
            ),
            "more than one file field",
        ),
        (
            format!(
                "{UPLOAD_PAGE}<form method=\"post\" enctype=\"multipart/form-data\">\
                 <input type=\"file\" name=\"other\"></form>"
            ),
            "more than one file upload form",
        ),
        (
            UPLOAD_PAGE.replace(
                "<input type=\"text\" id=\"title\" name=\"txtTitle\" maxlength=\"80\">",
                "<input type=\"text\" name=\"txtCardNumber\">",
            ),
            "payment-shaped",
        ),
        (
            UPLOAD_PAGE
                .replace("<option value=\"A1\">Assignment 1</option>", "")
                .replace(
                    "<option value=\"A2\" disabled>Assignment 2 (closed)</option>",
                    "",
                ),
            "no choices",
        ),
    ];
    for (page, marker) in cases {
        let error =
            discover_assignment_upload_form(&page, PAGE_URL, &origin()).expect_err("must refuse");
        assert!(
            matches!(error, AssignmentUploadError::Drift(_)),
            "{marker}: {error}"
        );
        assert!(error.to_string().contains(marker), "{marker}: {error}");
    }
}

#[test]
fn preparation_validates_selection_and_both_caps() {
    let form =
        || discover_assignment_upload_form(UPLOAD_PAGE, PAGE_URL, &origin()).expect("discovers");

    // Demo refuses first, even with a valid selection.
    assert_eq!(
        prepare_assignment_upload(form(), &selection(), pdf_file(10), true).unwrap_err(),
        AssignmentUploadError::DemoDisabled
    );

    // Missing required subject.
    let mut missing = selection();
    missing.values.retain(|(name, _)| name != "ddlSubject");
    assert!(matches!(
        prepare_assignment_upload(form(), &missing, pdf_file(10), false),
        Err(AssignmentUploadError::Invalid(_))
    ));

    // A value that is not a printed option, and a disabled option.
    for bad in ["SUB9", ""] {
        let mut sel = selection();
        sel.values[0].1 = bad.to_string();
        assert!(matches!(
            prepare_assignment_upload(form(), &sel, pdf_file(10), false),
            Err(AssignmentUploadError::Invalid(_))
        ));
    }
    let mut disabled = selection();
    disabled.values[1].1 = "A2".to_string();
    assert!(matches!(
        prepare_assignment_upload(form(), &disabled, pdf_file(10), false),
        Err(AssignmentUploadError::Invalid(_))
    ));

    // Unknown smuggled field.
    let mut smuggled = selection();
    smuggled
        .values
        .push(("isAdmin".to_string(), "1".to_string()));
    assert!(matches!(
        prepare_assignment_upload(form(), &smuggled, pdf_file(10), false),
        Err(AssignmentUploadError::Invalid(_))
    ));

    // Printed size cap (5 MB) bites before the hard cap.
    assert!(matches!(
        prepare_assignment_upload(form(), &selection(), pdf_file(5 * 1024 * 1024 + 1), false),
        Err(AssignmentUploadError::Invalid(_))
    ));

    // Printed type rule + accept: a zip is neither.
    let zip = PickedAssignmentFile {
        file_name: "mock.zip".to_string(),
        bytes: vec![b'x'; 10],
    };
    assert!(matches!(
        prepare_assignment_upload(form(), &selection(), zip, false),
        Err(AssignmentUploadError::Invalid(_))
    ));

    // Hard-denied executable, even renamed past the type rule it
    // still dies on the hard list first.
    let exe = PickedAssignmentFile {
        file_name: "mock.exe".to_string(),
        bytes: vec![b'x'; 10],
    };
    assert!(matches!(
        prepare_assignment_upload(form(), &selection(), exe, false),
        Err(AssignmentUploadError::Invalid(_))
    ));

    // Empty file.
    assert!(matches!(
        prepare_assignment_upload(form(), &selection(), pdf_file(0), false),
        Err(AssignmentUploadError::Invalid(_))
    ));
}

#[test]
fn hard_cap_applies_when_printed_rule_is_larger() {
    let page = UPLOAD_PAGE.replace("5 MB", "500 MB");
    let form = discover_assignment_upload_form(&page, PAGE_URL, &origin()).expect("discovers");
    assert_eq!(form.effective_max_bytes(), HARD_MAX_FILE_BYTES);
    assert!(matches!(
        prepare_assignment_upload(form, &selection(), pdf_file(HARD_MAX_FILE_BYTES + 1), false),
        Err(AssignmentUploadError::Invalid(_))
    ));
}

#[tokio::test]
async fn one_confirmation_is_exactly_one_multipart_post() {
    let transport = Arc::new(ScriptedTransport::new());
    transport.push_html("<html><body>Assignment submitted successfully</body></html>");
    let mut session = prepared_session();
    let summary = session.summary().expect("summary before confirm").clone();
    assert_eq!(summary.file_name, "mock-assignment.pdf");
    assert!(summary.printed_constraints_found);
    assert!(
        summary
            .choices
            .contains(&("Subject".to_string(), "Mock Subject One".to_string()))
    );

    let mut jar = CookieJar::new(origin().host());
    let outcome = session
        .confirm_and_submit(&transport, &origin(), &mut jar, NOW)
        .await
        .expect("confirm runs");
    assert_eq!(outcome, AssignmentUploadOutcome::Confirmed);
    assert!(!outcome.may_retry_automatically());

    let requests = transport.requests();
    assert_eq!(requests.len(), 1, "exactly one request");
    assert_eq!(transport.count_method(Method::Post), 1);
    let request = &requests[0];
    assert!(!request.retry, "a write is never retryable");
    let content_type = request
        .headers
        .iter()
        .find(|(name, _)| name == "Content-Type")
        .map(|(_, value)| value.clone())
        .expect("multipart content type");
    assert!(
        content_type.starts_with("multipart/form-data; boundary="),
        "{content_type}"
    );
    let body = String::from_utf8_lossy(&request.body);
    for part in [
        "name=\"_token\"",
        "mock-token-1",
        "name=\"ddlSubject\"",
        "SUB1",
        "name=\"ddlAssignment\"",
        "name=\"btnSubmit\"",
        "name=\"fileUpload\"; filename=\"mock-assignment.pdf\"",
        "Content-Type: application/pdf",
    ] {
        assert!(body.contains(part), "missing {part} in multipart body");
    }
    assert_eq!(transport.remaining(), 0);
}

#[tokio::test]
async fn double_confirm_is_impossible() {
    let transport = Arc::new(ScriptedTransport::new());
    transport.push_html("<html><body>Uploaded successfully</body></html>");
    let mut session = prepared_session();
    let mut jar = CookieJar::new(origin().host());
    let first = session
        .confirm_and_submit(&transport, &origin(), &mut jar, NOW)
        .await
        .expect("first confirm");
    assert_eq!(first, AssignmentUploadOutcome::Confirmed);
    // Double-tap / replayed UI event: refuses, zero extra requests.
    let second = session
        .confirm_and_submit(&transport, &origin(), &mut jar, NOW)
        .await
        .expect_err("second confirm refuses");
    assert_eq!(second, AssignmentUploadError::AlreadyConfirmed);
    assert_eq!(transport.requests().len(), 1);
    assert!(session.summary().is_none());
}

#[tokio::test]
async fn unknown_outcome_never_retries() {
    for (script, marker) in [
        ("sent-unknown", "connection failed"),
        ("redirect", "redirected"),
        ("server-error", "server error"),
        ("unrecognised", "could not be confirmed"),
    ] {
        let transport = Arc::new(ScriptedTransport::new());
        match script {
            "sent-unknown" => {
                transport.push_error(TransportError::sent_unknown("mock timeout"));
            }
            "redirect" => {
                transport.push_redirect("/enc-mock/assignment-marks", Vec::new());
            }
            "server-error" => {
                transport.push_response(500, Vec::new(), Vec::new(), b"mock".to_vec());
            }
            _ => {
                transport.push_html("<html><body>Assignment Upload</body></html>");
            }
        }
        let mut session = prepared_session();
        let mut jar = CookieJar::new(origin().host());
        let outcome = session
            .confirm_and_submit(&transport, &origin(), &mut jar, NOW)
            .await
            .expect("confirm runs");
        match &outcome {
            AssignmentUploadOutcome::Unconfirmed { reason } => {
                assert!(reason.contains(marker), "{script}: {reason}");
            }
            other => panic!("{script}: expected Unconfirmed, got {other:?}"),
        }
        assert!(!outcome.may_retry_automatically());
        assert!(!outcome.may_prepare_again());
        // Exactly one POST left the device; nothing followed it.
        assert_eq!(transport.requests().len(), 1, "{script}");
        assert_eq!(transport.remaining(), 0, "{script}");
    }
}

#[tokio::test]
async fn never_sent_and_rejected_are_the_only_repreparable_outcomes() {
    // Never sent: offline before any bytes left.
    let transport = Arc::new(ScriptedTransport::new());
    transport.push_error(TransportError::never_sent("mock offline"));
    let mut session = prepared_session();
    let mut jar = CookieJar::new(origin().host());
    let outcome = session
        .confirm_and_submit(&transport, &origin(), &mut jar, NOW)
        .await
        .expect("confirm runs");
    assert!(matches!(outcome, AssignmentUploadOutcome::NotSent { .. }));
    assert!(outcome.may_prepare_again());
    assert!(!outcome.may_retry_automatically());
    assert_eq!(transport.requests().len(), 1);

    // ERP printed refusal.
    let transport = Arc::new(ScriptedTransport::new());
    transport.push_html("<html><body>Invalid file type. Upload failed.</body></html>");
    let mut session = prepared_session();
    let outcome = session
        .confirm_and_submit(&transport, &origin(), &mut jar, NOW)
        .await
        .expect("confirm runs");
    assert_eq!(outcome, AssignmentUploadOutcome::RejectedByErp);
    assert!(outcome.may_prepare_again());
    assert_eq!(transport.requests().len(), 1);

    // Already submitted: terminal, nothing more to send.
    let transport = Arc::new(ScriptedTransport::new());
    transport.push_html("<html><body>Assignment already submitted</body></html>");
    let mut session = prepared_session();
    let outcome = session
        .confirm_and_submit(&transport, &origin(), &mut jar, NOW)
        .await
        .expect("confirm runs");
    assert_eq!(outcome, AssignmentUploadOutcome::AlreadySubmitted);
    assert!(!outcome.may_prepare_again());
    assert_eq!(transport.requests().len(), 1);
}

#[tokio::test]
async fn cancel_before_confirm_sends_nothing() {
    let transport = Arc::new(ScriptedTransport::new());
    let mut session = prepared_session();
    session.cancel();
    let mut jar = CookieJar::new(origin().host());
    let error = session
        .confirm_and_submit(&transport, &origin(), &mut jar, NOW)
        .await
        .expect_err("cancelled session refuses");
    assert_eq!(error, AssignmentUploadError::AlreadyConfirmed);
    assert_eq!(transport.requests().len(), 0);
}

#[test]
fn filename_is_sanitised_to_basename() {
    let form =
        discover_assignment_upload_form(UPLOAD_PAGE, PAGE_URL, &origin()).expect("discovers");
    let file = PickedAssignmentFile {
        file_name: "../../mock dir/assignment.pdf".to_string(),
        bytes: vec![b'x'; 10],
    };
    let prepared = prepare_assignment_upload(form, &selection(), file, false).expect("prepares");
    assert_eq!(prepared.summary.file_name, "assignment.pdf");
}
