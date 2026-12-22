//! `Document Upload` write action.
//!
//! Real menu item (`Academic > Student Related`, 22 Dec 2026
//! check); its form is **not captured**, so no document type,
//! field name, or size limit is assumed from the ERP — the
//! served form (including its `accept` list) is discovered
//! verbatim through the shared seam, and the caps enforced here
//! are app policy ([`super::MAX_UPLOAD_FILE_BYTES`] per file,
//! [`super::MAX_UPLOAD_TOTAL_BYTES`] total), tightened by
//! whatever `accept` the ERP serves. The only shape rule taken
//! from the menu label itself: the form must actually carry a
//! file field, and a submission must actually choose a file —
//! otherwise it is drift, loud, nothing sent. Capture checklist:
//! docs/WRITE-ACTIONS-CAPTURE-22DEC.md §Document Upload.

use super::{
    Confirmation, DiscoveredForm, Draft, FieldKind, FieldValue, WriteActionDescriptor,
    WriteActionKind, WriteError,
};

/// Marker type for document upload.
pub struct DocumentUpload;

impl WriteActionKind for DocumentUpload {
    const DESCRIPTOR: WriteActionDescriptor = WriteActionDescriptor::new(
        "document-upload",
        "Academic",
        "Student Related",
        "Document Upload",
    );

    fn validate_form(form: &DiscoveredForm<Self>) -> Result<(), WriteError> {
        if form
            .fields
            .iter()
            .any(|field| matches!(field.kind, FieldKind::File { .. }) && !field.disabled)
        {
            Ok(())
        } else {
            Err(WriteError::Drift {
                action: Self::DESCRIPTOR.menu_label,
                detail: "Document Upload form serves no file field; capture required".to_string(),
            })
        }
    }

    fn validate_values(
        _form: &DiscoveredForm<Self>,
        values: &[(String, FieldValue)],
    ) -> Result<(), WriteError> {
        let chose_file = values.iter().any(|(_, value)| match value {
            FieldValue::File(_) => true,
            FieldValue::Files(files) => !files.is_empty(),
            _ => false,
        });
        if chose_file {
            Ok(())
        } else {
            Err(WriteError::Drift {
                action: Self::DESCRIPTOR.menu_label,
                detail: "no file chosen; an empty upload is never submitted".to_string(),
            })
        }
    }
}

pub type DocumentUploadForm = DiscoveredForm<DocumentUpload>;
pub type DocumentUploadRequest = Draft<DocumentUpload>;
pub type DocumentUploadConfirmation = Confirmation<DocumentUpload>;

#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use super::super::*;
    use super::*;
    use crate::transport::TransportError;
    use crate::url::Origin;

    /// Invented multipart upload form: hidden token, required
    /// select (document kind, verbatim options), required file
    /// with a served accept list, named submit button.
    fn upload_form_html() -> &'static str {
        r#"<html><body>
        <form action="/enc-mock/upload" method="post" enctype="multipart/form-data">
          <input type="hidden" name="fld_token" value="mock-token">
          <label for="d1">Mock Document Kind</label>
          <select id="d1" name="fld_kind" required>
            <option value="">-- Select --</option>
            <option value="kind_a">Kind A (verbatim)</option>
          </select>
          <label for="d2">Mock File</label>
          <input type="file" id="d2" name="fld_file" required accept=".pdf,image/*">
          <input type="submit" name="fld_submit" value="Upload Mock">
        </form>
        </body></html>"#
    }

    fn discover(html: &str) -> Result<DocumentUploadForm, WriteError> {
        discover_write_form(html, PAGE_URL, &Origin::erp())
    }

    fn draft_with(file: UploadFile) -> DocumentUploadRequest {
        let mut draft = DocumentUploadRequest::new();
        draft.set_choice("fld_kind", "kind_a");
        draft.set_file("fld_file", file);
        draft
    }

    fn pdf(bytes: Vec<u8>) -> UploadFile {
        UploadFile {
            file_name: "mock-doc.pdf".to_string(),
            content_type: Some("application/pdf".to_string()),
            bytes,
        }
    }

    #[test]
    fn descriptor_verbatim_and_file_field_required_by_label() {
        assert_eq!(DocumentUpload::DESCRIPTOR.menu_label, "Document Upload");
        assert!(!DocumentUpload::DESCRIPTOR.is_payment_excluded());
        // A "Document Upload" page with no file field is drift.
        assert!(matches!(
            discover(generic_form_html()),
            Err(WriteError::Drift { .. })
        ));
        let form = discover(upload_form_html()).expect("form");
        let file = form.field("fld_file").expect("file field");
        assert_eq!(file.accept.as_deref(), Some(".pdf,image/*"));
        assert!(file.required);
    }

    #[tokio::test]
    async fn one_confirmation_one_multipart_post_exact_parts() {
        let form = discover(upload_form_html()).expect("form");
        let confirmation = form
            .prepare(draft_with(pdf(b"%PDF-mock".to_vec())), WriteMode::Real, NOW)
            .expect("prepare");
        assert_eq!(
            confirmation.summary().entries[1].display,
            "mock-doc.pdf (9 bytes)"
        );
        let session = MockWriteSession::new();
        session.push_html(200, "<p>mock answer</p>");
        let outcome = confirmation.submit(&session, NOW).await.expect("submit");
        assert_eq!(outcome, WriteOutcome::AnsweredUnverified { status: 200 });
        assert_eq!(session.request_count(), 1);
        let body = session.only_body();
        for expected in [
            "name=\"fld_token\"\r\n\r\nmock-token",
            "name=\"fld_kind\"\r\n\r\nkind_a",
            "name=\"fld_file\"; filename=\"mock-doc.pdf\"",
            "Content-Type: application/pdf",
            "%PDF-mock",
            "name=\"fld_submit\"\r\n\r\nUpload Mock",
        ] {
            assert!(body.contains(expected), "missing {expected:?} in body");
        }
        let requests = session.requests.lock().unwrap();
        assert!(!requests[0].retry, "upload POST is never retryable");
        assert!(
            requests[0]
                .headers
                .iter()
                .any(|(name, value)| name == "Content-Type"
                    && value.starts_with("multipart/form-data; boundary="))
        );
    }

    #[test]
    fn file_caps_accept_and_empty_are_loud() {
        let form = discover(upload_form_html()).expect("form");
        // Over the per-file app cap.
        assert!(matches!(
            form.prepare(
                draft_with(pdf(vec![0u8; MAX_UPLOAD_FILE_BYTES + 1])),
                WriteMode::Real,
                NOW
            ),
            Err(WriteError::FileTooLarge { .. })
        ));
        // Served accept list enforced verbatim.
        let exe = UploadFile {
            file_name: "mock.exe".to_string(),
            content_type: Some("application/octet-stream".to_string()),
            bytes: b"MZ".to_vec(),
        };
        assert!(matches!(
            form.prepare(draft_with(exe), WriteMode::Real, NOW),
            Err(WriteError::FileTypeNotAccepted { .. })
        ));
        // Empty file refused.
        assert!(matches!(
            form.prepare(draft_with(pdf(Vec::new())), WriteMode::Real, NOW),
            Err(WriteError::FileUnusable { .. })
        ));
        // No file chosen: never an empty upload.
        let mut draft = DocumentUploadRequest::new();
        draft.set_choice("fld_kind", "kind_a");
        assert!(form.prepare(draft, WriteMode::Real, NOW).is_err());
        // Path in the picked name is stripped to the basename
        // that will actually be sent (and shown in summary).
        let pathed = UploadFile {
            file_name: "../../mock-doc.pdf".to_string(),
            content_type: Some("application/pdf".to_string()),
            bytes: b"%PDF".to_vec(),
        };
        let confirmation = form
            .prepare(draft_with(pathed), WriteMode::Real, NOW)
            .expect("prepare");
        assert_eq!(
            confirmation.summary().entries[1].display,
            "mock-doc.pdf (4 bytes)"
        );
    }

    #[tokio::test]
    async fn unknown_outcome_never_retries() {
        let form = discover(upload_form_html()).expect("form");
        let session = MockWriteSession::new();
        session.push_error(TransportError::sent_unknown("mock timeout"));
        let outcome = form
            .prepare(draft_with(pdf(b"%PDF".to_vec())), WriteMode::Real, NOW)
            .expect("prepare")
            .submit(&session, NOW)
            .await
            .expect("submit");
        assert_eq!(outcome, WriteOutcome::OutcomeUnknown);
        assert_eq!(session.request_count(), 1);
    }

    #[test]
    fn demo_disabled() {
        let form = discover(upload_form_html()).expect("form");
        assert!(matches!(
            form.prepare(draft_with(pdf(b"%PDF".to_vec())), WriteMode::Demo, NOW),
            Err(WriteError::DemoDisabled { .. })
        ));
    }
}
