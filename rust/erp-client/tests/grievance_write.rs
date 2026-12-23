//! Grievance write path against a scripted transport. Invented
//! form, invented categories, invented grievance — the real ERP is
//! never contacted and nothing is ever really submitted (Kunal,
//! 22 Dec 2026: dost ke account se asli submit bilkul nahi).

use std::sync::Arc;

use erp_client::grievance::{
    Attachment, FieldRole, GrievanceDraft, GrievanceSubmission, GrievanceUiModel, SubmissionMode,
    SubmitOutcome, SubmitRefusal, UnknownReason, discover_grievance_form, prepare,
};
use erp_client::mock::ScriptedTransport;
use erp_client::{Origin, TransportError};
use erp_proto::http::Method;

const PAGE_URL: &str = "https://mitaoe.mastersofterp.in/enc-session-1/transaction";

/// A plausible MasterSoft-shaped form (invented field names and
/// categories — the real ones are uncaptured, which is exactly why
/// discovery exists).
const FORM_PAGE: &str = r#"<!DOCTYPE html><html><body>
<h1>Grievance Redressal</h1>
<table><tr><th>Subject</th><th>Status</th></tr>
<tr><td>Old mock grievance</td><td>Resolved</td></tr></table>
<form action="/enc-session-1/transaction/save" method="post" enctype="multipart/form-data">
  <input type="hidden" name="_token" value="mock-token-9">
  <label for="cat">Category *</label>
  <select id="cat" name="ddlCategory" required>
    <option value="">-- Select Category --</option>
    <option value="ACA">Academic</option>
    <option value="HOS">Hostel &amp; Mess</option>
    <option value="EXM" disabled>Examination (closed)</option>
  </select>
  <label>Sub Category
    <select name="ddlSubCategory">
      <option value="">-- Select --</option>
      <option value="ATT">Attendance</option>
      <option value="MKS">Marks</option>
    </select>
  </label>
  <label for="sub">Subject *</label>
  <input type="text" id="sub" name="txtSubject" maxlength="120" required>
  <label for="desc">Description *</label>
  <textarea id="desc" name="txtDescription" required></textarea>
  <label for="att">Attachment</label>
  <input type="file" id="att" name="fileAttachment" accept=".pdf,.png,.jpg">
  <label><input type="checkbox" name="chkDeclare" value="Y" required> I declare this is true</label>
  <input type="submit" name="btnSubmit" value="Submit Grievance">
</form>
</body></html>"#;

fn form() -> erp_client::GrievanceForm {
    discover_grievance_form(FORM_PAGE, PAGE_URL, &Origin::erp()).expect("mock form discovers")
}

fn valid_draft() -> GrievanceDraft {
    GrievanceDraft {
        category: Some("HOS".to_string()),
        sub_category: Some("ATT".to_string()),
        subject: Some("Mess food quality".to_string()),
        description: Some("Dinner was cold on Monday.".to_string()),
        attachment: None,
        extra: vec![("chkDeclare".to_string(), vec!["Y".to_string()])],
    }
}

fn png() -> Attachment {
    Attachment {
        filename: "photo.png".to_string(),
        bytes: vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3],
    }
}

#[test]
fn discovery_reads_fields_options_and_required_verbatim() {
    let form = form();
    assert_eq!(form.fields.len(), 6);
    let category = form.field(FieldRole::Category).expect("category");
    assert!(category.required);
    assert_eq!(category.label, "Category");
    let options: Vec<(&str, &str, bool)> = category
        .options
        .iter()
        .map(|o| (o.value.as_str(), o.label.as_str(), o.disabled))
        .collect();
    assert_eq!(
        options,
        vec![
            ("", "-- Select Category --", false),
            ("ACA", "Academic", false),
            ("HOS", "Hostel & Mess", false),
            ("EXM", "Examination (closed)", true),
        ]
    );
    let subject = form.field(FieldRole::Subject).expect("subject");
    assert!(subject.required && subject.maxlength == Some(120));
    assert!(form.field(FieldRole::Description).expect("desc").required);
    let attachment = form.field(FieldRole::Attachment).expect("attachment");
    assert!(!attachment.required);
    assert_eq!(attachment.accept, vec![".pdf", ".png", ".jpg"]);
    assert_eq!(form.submit_label.as_deref(), Some("Submit Grievance"));
    // Schema seam carries the same verbatim options to the UI.
    let schema = form.schema();
    assert_eq!(schema.fields.len(), 6);
    assert_eq!(schema.fields[0].options[2].label, "Hostel & Mess");
}

#[test]
fn discovery_refuses_get_offpin_payment_and_missing_forms() {
    let origin = Origin::erp();
    let get_form = FORM_PAGE.replace("method=\"post\"", "method=\"get\"");
    assert!(discover_grievance_form(&get_form, PAGE_URL, &origin).is_err());
    let off_pin = FORM_PAGE.replace(
        "action=\"/enc-session-1/transaction/save\"",
        "action=\"https://evil.example/save\"",
    );
    assert!(discover_grievance_form(&off_pin, PAGE_URL, &origin).is_err());
    let payment = FORM_PAGE.replace(
        "action=\"/enc-session-1/transaction/save\"",
        "action=\"/enc-session-1/online-payment\"",
    );
    assert!(discover_grievance_form(&payment, PAGE_URL, &origin).is_err());
    let no_form = "<html><body><h1>Grievance Redressal</h1><p>No form here.</p></body></html>";
    let err = discover_grievance_form(no_form, PAGE_URL, &origin).expect_err("no form");
    assert!(err.to_string().contains("capture needed"), "{err}");
    // File field without multipart: attachment would silently vanish.
    let urlencoded = FORM_PAGE.replace(" enctype=\"multipart/form-data\"", "");
    assert!(discover_grievance_form(&urlencoded, PAGE_URL, &origin).is_err());
}

#[test]
fn unknown_required_field_is_a_loud_error() {
    // Required, unlabelled, unclassifiable: we cannot ask the
    // student a question we cannot read.
    let page = FORM_PAGE.replace(
        "<input type=\"submit\"",
        "<input type=\"text\" name=\"txtMystery9\" required><input type=\"submit\"",
    );
    // preceding text is the declaration label, so strip labels too:
    let page = page.replace("I declare this is true", "");
    let err = discover_grievance_form(&page, PAGE_URL, &Origin::erp())
        .expect_err("unknown required must fail loudly");
    assert!(err.to_string().contains("capture needed"), "{err}");
}

#[test]
fn validation_enforces_required_options_and_lengths() {
    let form = form();
    assert!(prepare(&form, &valid_draft()).is_ok());

    let mut draft = valid_draft();
    draft.category = Some("NOPE".to_string());
    assert!(prepare(&form, &draft).is_err(), "invented category refused");

    let mut draft = valid_draft();
    draft.category = Some("EXM".to_string());
    assert!(prepare(&form, &draft).is_err(), "disabled option refused");

    let mut draft = valid_draft();
    draft.subject = Some("   ".to_string());
    assert!(prepare(&form, &draft).is_err(), "blank required subject");

    let mut draft = valid_draft();
    draft.subject = Some("x".repeat(121));
    assert!(prepare(&form, &draft).is_err(), "served maxlength wins");

    let mut draft = valid_draft();
    draft.extra.clear();
    assert!(prepare(&form, &draft).is_err(), "declaration required");

    let mut draft = valid_draft();
    draft.extra = vec![("txtSubject".to_string(), vec!["sneaky".to_string()])];
    assert!(
        prepare(&form, &draft).is_err(),
        "role field via extra refused"
    );
}

#[test]
fn attachment_caps_size_type_and_magic() {
    let form = form();
    let mut draft = valid_draft();
    draft.attachment = Some(png());
    assert!(prepare(&form, &draft).is_ok());

    let mut draft = valid_draft();
    draft.attachment = Some(Attachment {
        filename: "big.png".to_string(),
        bytes: {
            let mut bytes = vec![0x89, b'P', b'N', b'G'];
            bytes.resize(erp_client::grievance::MAX_ATTACHMENT_BYTES + 1, 0);
            bytes
        },
    });
    assert!(prepare(&form, &draft).is_err(), "over the size cap");

    let mut draft = valid_draft();
    draft.attachment = Some(Attachment {
        filename: "notes.docx".to_string(),
        bytes: b"PK\x03\x04rest".to_vec(),
    });
    assert!(prepare(&form, &draft).is_err(), "not in served accept");

    let mut draft = valid_draft();
    draft.attachment = Some(Attachment {
        filename: "photo.png".to_string(),
        bytes: b"MZ executable in disguise".to_vec(),
    });
    assert!(prepare(&form, &draft).is_err(), "magic mismatch refused");

    let mut draft = valid_draft();
    draft.attachment = Some(Attachment {
        filename: "../../etc/passwd.png".to_string(),
        bytes: png().bytes,
    });
    let prepared = prepare(&form, &draft).expect("path stripped");
    assert_eq!(
        prepared
            .summary()
            .attachment
            .as_ref()
            .map(|(n, _)| n.as_str()),
        Some("passwd.png")
    );
}

#[test]
fn confirmation_summary_is_verbatim_and_debug_is_redacted() {
    let form = form();
    let prepared = prepare(&form, &valid_draft()).expect("valid");
    let rows = &prepared.summary().rows;
    assert!(rows.contains(&("Category".to_string(), "Hostel & Mess".to_string())));
    assert!(rows.contains(&("Subject".to_string(), "Mess food quality".to_string())));
    let shown = format!("{prepared:?} {form:?}");
    for secret in [
        "mock-token-9",
        "Mess food quality",
        "Dinner was cold",
        "enc-session-1",
    ] {
        assert!(!shown.contains(secret), "{secret} leaked in {shown}");
    }
    // Editing the draft changes the digest: old confirmation is stale.
    let mut edited = valid_draft();
    edited.subject = Some("Different subject".to_string());
    let other = prepare(&form, &edited).expect("valid");
    assert_ne!(prepared.summary().digest, other.summary().digest);
}

#[test]
fn multipart_request_carries_served_fields_once() {
    let form = form();
    let mut draft = valid_draft();
    draft.attachment = Some(png());
    let prepared = prepare(&form, &draft).expect("valid");
    let request = prepared.build_request(Some("session=mock"));
    assert_eq!(request.method, Method::Post);
    assert!(!request.retry, "a grievance POST is never retryable");
    let body = String::from_utf8_lossy(&request.body);
    for needle in [
        "name=\"_token\"",
        "mock-token-9",
        "name=\"ddlCategory\"",
        "HOS",
        "name=\"txtSubject\"",
        "Mess food quality",
        "name=\"fileAttachment\"; filename=\"photo.png\"",
        "Content-Type: image/png",
        "name=\"btnSubmit\"",
        "Submit Grievance",
    ] {
        assert!(body.contains(needle), "{needle} missing from body");
    }
    assert!(
        request
            .headers
            .iter()
            .any(|(n, v)| n == "Cookie" && v == "session=mock")
    );
}

#[tokio::test]
async fn one_confirmation_is_exactly_one_post() {
    let transport = Arc::new(ScriptedTransport::new());
    transport.push_html(
        "<html><body>Grievance submitted successfully. Grievance Id: GRV-2026-42</body></html>",
    );
    let prepared = prepare(&form(), &valid_draft()).expect("valid");
    let mut submission = GrievanceSubmission::new(prepared, SubmissionMode::Live);

    // Not confirmed yet: refuses, sends nothing.
    assert_eq!(
        submission.submit(&transport, None).await,
        Err(SubmitRefusal::NotConfirmed)
    );
    assert_eq!(transport.count_method(Method::Post), 0);

    submission.confirm().expect("confirm");
    submission.confirm().expect("double-confirm is a no-op");
    let outcome = submission.submit(&transport, None).await.expect("submit");
    assert_eq!(
        outcome,
        SubmitOutcome::Accepted {
            reference: Some("GRV-2026-42".to_string())
        }
    );
    assert_eq!(transport.count_method(Method::Post), 1);

    // Double-submit: refused, still exactly one POST on the wire.
    assert_eq!(
        submission.submit(&transport, None).await,
        Err(SubmitRefusal::AlreadyFinished)
    );
    assert_eq!(transport.count_method(Method::Post), 1);
    assert_eq!(transport.remaining(), 0);
}

#[tokio::test]
async fn unknown_outcome_is_terminal_and_never_retried() {
    for (script, expected) in [
        (
            Err(TransportError::sent_unknown("timeout waiting for answer")),
            SubmitOutcome::OutcomeUnknown {
                reason: UnknownReason::SentUnknown,
            },
        ),
        (
            Ok((500, "<html><body>Server Error</body></html>")),
            SubmitOutcome::OutcomeUnknown {
                reason: UnknownReason::ServerError(500),
            },
        ),
        (
            Ok((
                200,
                "<html><body><form><input type=\"password\" name=\"txt_password\"></form></body></html>",
            )),
            SubmitOutcome::OutcomeUnknown {
                reason: UnknownReason::SessionExpired,
            },
        ),
    ] {
        let transport = Arc::new(ScriptedTransport::new());
        match script {
            Ok((status, html)) => {
                transport.push_response(
                    status,
                    vec![("Content-Type".into(), "text/html".into())],
                    Vec::new(),
                    html.as_bytes().to_vec(),
                );
            }
            Err(error) => {
                transport.push_error(error);
            }
        }
        let prepared = prepare(&form(), &valid_draft()).expect("valid");
        let mut submission = GrievanceSubmission::new(prepared, SubmissionMode::Live);
        submission.confirm().expect("confirm");
        assert_eq!(
            submission.submit(&transport, None).await.expect("submit"),
            expected
        );
        // No retry path: confirm and submit both refuse, one POST total.
        assert_eq!(submission.confirm(), Err(SubmitRefusal::AlreadyFinished));
        assert_eq!(
            submission.submit(&transport, None).await,
            Err(SubmitRefusal::AlreadyFinished)
        );
        assert_eq!(transport.count_method(Method::Post), 1);
    }
}

#[tokio::test]
async fn never_sent_may_be_reconfirmed_explicitly() {
    let transport = Arc::new(ScriptedTransport::new());
    transport.push_error(TransportError::never_sent("dns failed"));
    transport.push_html("<html><body>Complaint registered successfully</body></html>");
    let prepared = prepare(&form(), &valid_draft()).expect("valid");
    let mut submission = GrievanceSubmission::new(prepared, SubmissionMode::Live);
    submission.confirm().expect("confirm");
    let outcome = submission.submit(&transport, None).await.expect("submit");
    assert!(matches!(outcome, SubmitOutcome::NotSent { .. }));
    // Still needs a fresh explicit confirmation — no auto-retry.
    assert_eq!(
        submission.submit(&transport, None).await,
        Err(SubmitRefusal::NotConfirmed)
    );
    assert_eq!(transport.count_method(Method::Post), 1);
    submission.confirm().expect("re-confirm");
    let outcome = submission.submit(&transport, None).await.expect("resubmit");
    assert!(matches!(outcome, SubmitOutcome::Accepted { .. }));
    assert_eq!(transport.count_method(Method::Post), 2);
}

#[tokio::test]
async fn rejected_and_unverified_are_distinct() {
    let transport = Arc::new(ScriptedTransport::new());
    transport.push_html("<html><body>Please select Category. Subject is required.</body></html>");
    transport.push_redirect("/enc-session-1/transaction", Vec::new());
    for expected_is_rejected in [true, false] {
        let prepared = prepare(&form(), &valid_draft()).expect("valid");
        let mut submission = GrievanceSubmission::new(prepared, SubmissionMode::Live);
        submission.confirm().expect("confirm");
        let outcome = submission.submit(&transport, None).await.expect("submit");
        if expected_is_rejected {
            assert!(
                matches!(outcome, SubmitOutcome::Rejected { .. }),
                "{outcome:?}"
            );
        } else {
            assert_eq!(outcome, SubmitOutcome::SubmittedUnverified);
        }
    }
    assert_eq!(transport.count_method(Method::Post), 2);
}

#[tokio::test]
async fn demo_submit_is_disabled_and_sends_nothing() {
    let form = form();
    let ui = GrievanceUiModel::demo(&form);
    assert!(!ui.submit_enabled(true, true));
    assert!(ui.submit_disabled_reason().is_some());
    assert!(GrievanceUiModel::live(&form).submit_enabled(true, true));
    assert!(!GrievanceUiModel::live(&form).submit_enabled(true, false));

    let transport = Arc::new(ScriptedTransport::new());
    let prepared = prepare(&form, &valid_draft()).expect("valid");
    let mut submission = GrievanceSubmission::new(prepared, SubmissionMode::Demo);
    submission.confirm().expect("demo may confirm");
    assert_eq!(
        submission.submit(&transport, None).await,
        Err(SubmitRefusal::DemoDisabled)
    );
    assert_eq!(transport.requests().len(), 0);
}
