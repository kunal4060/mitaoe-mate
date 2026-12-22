//! `Apply for Bonafide Certificate` write action.
//!
//! Real menu item (`Academic > Student Related`, 22 Dec 2026
//! check); its form is **not captured**, so no field is assumed
//! here — the served form is discovered verbatim through the
//! shared seam ([`super::discover_write_form`]) and this module
//! only binds the action's identity and typed request/
//! confirmation. Capture checklist:
//! docs/WRITE-ACTIONS-CAPTURE-22DEC.md §Bonafide.

use super::{Confirmation, DiscoveredForm, Draft, WriteActionDescriptor, WriteActionKind};

/// Marker type: a bonafide draft can only prepare against a
/// bonafide form, and its confirmation only submits bonafide.
pub struct Bonafide;

impl WriteActionKind for Bonafide {
    const DESCRIPTOR: WriteActionDescriptor = WriteActionDescriptor::new(
        "bonafide",
        "Academic",
        "Student Related",
        "Apply for Bonafide Certificate",
    );
}

pub type BonafideForm = DiscoveredForm<Bonafide>;
pub type BonafideRequest = Draft<Bonafide>;
pub type BonafideConfirmation = Confirmation<Bonafide>;

#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use super::super::*;
    use super::*;
    use crate::transport::TransportError;
    use crate::url::Origin;

    fn discover(html: &str) -> Result<BonafideForm, WriteError> {
        discover_write_form(html, PAGE_URL, &Origin::erp())
    }

    #[test]
    fn descriptor_is_verbatim_menu_path_not_payment() {
        let descriptor = Bonafide::DESCRIPTOR;
        assert_eq!(descriptor.menu_section, "Academic");
        assert_eq!(descriptor.menu_subsection, "Student Related");
        assert_eq!(descriptor.menu_label, "Apply for Bonafide Certificate");
        assert!(!descriptor.is_payment_excluded());
    }

    #[test]
    fn discovers_served_fields_and_options_verbatim() {
        let form = discover(generic_form_html()).expect("form");
        assert_eq!(form.hidden_field_count(), 1);
        let names: Vec<&str> = form.fields.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["fld_purpose", "fld_choice", "fld_note"]);
        let purpose = form.field("fld_purpose").expect("purpose");
        assert_eq!(purpose.label.as_deref(), Some("Mock Purpose *"));
        assert!(purpose.required);
        assert_eq!(purpose.max_length, Some(40));
        let choice = form.field("fld_choice").expect("choice");
        let options: Vec<(&str, &str, bool)> = choice
            .options
            .iter()
            .map(|o| (o.value.as_str(), o.label.as_str(), o.disabled))
            .collect();
        assert_eq!(
            options,
            [
                ("", "-- Select --", false),
                ("opt_a", "Option A (verbatim)", false),
                ("opt_b", "Option B (disabled)", true),
            ]
        );
        assert_eq!(
            form.field("fld_note").expect("note").prefilled.as_deref(),
            Some("prefilled note")
        );
        // Hidden token value never leaks into Debug.
        assert!(!format!("{form:?}").contains("mock-token"));
    }

    #[tokio::test]
    async fn one_confirmation_one_post_exact_body() {
        let form = discover(generic_form_html()).expect("form");
        let confirmation = form
            .prepare(filled_draft(), WriteMode::Real, NOW)
            .expect("prepare");
        let summary = confirmation.summary();
        assert_eq!(summary.action_label, "Apply for Bonafide Certificate");
        assert_eq!(summary.entries.len(), 3);
        assert_eq!(summary.entries[1].display, "Option A (verbatim)");
        assert_eq!(summary.hidden_field_count, 1);

        let session = MockWriteSession::new();
        session.push_html(200, "<p>mock answer, wording unverified</p>");
        let outcome = confirmation.submit(&session, NOW).await.expect("submit");
        assert_eq!(outcome, WriteOutcome::AnsweredUnverified { status: 200 });
        assert_eq!(session.request_count(), 1);
        assert_eq!(
            session.only_body(),
            "fld_token=mock-token&fld_purpose=mock+purpose&fld_choice=opt_a\
             &fld_note=prefilled+note&fld_submit=Submit+Mock"
        );
        // The confirmation was consumed by submit: a second
        // submit from it does not compile, so double-submit is
        // impossible by construction.
    }

    #[tokio::test]
    async fn unknown_outcome_never_retries_and_not_sent_is_distinct() {
        let form = discover(generic_form_html()).expect("form");
        let session = MockWriteSession::new();
        session.push_error(TransportError::sent_unknown("mock timeout"));
        let outcome = form
            .prepare(filled_draft(), WriteMode::Real, NOW)
            .expect("prepare")
            .submit(&session, NOW)
            .await
            .expect("submit");
        assert_eq!(outcome, WriteOutcome::OutcomeUnknown);
        assert_eq!(session.request_count(), 1, "sent once, never retried");

        let session = MockWriteSession::new();
        session.push_error(TransportError::never_sent("mock offline"));
        let outcome = form
            .prepare(filled_draft(), WriteMode::Real, NOW)
            .expect("prepare")
            .submit(&session, NOW)
            .await
            .expect("submit");
        assert_eq!(outcome, WriteOutcome::NotSent);
        assert_eq!(session.request_count(), 1);
    }

    #[tokio::test]
    async fn stale_confirmation_sends_nothing() {
        let form = discover(generic_form_html()).expect("form");
        let session = MockWriteSession::new();
        let result = form
            .prepare(filled_draft(), WriteMode::Real, NOW)
            .expect("prepare")
            .submit(&session, NOW + MAX_CONFIRMATION_AGE_SECS + 1)
            .await;
        assert!(matches!(result, Err(WriteError::ConfirmationStale { .. })));
        assert_eq!(session.request_count(), 0);
    }

    #[test]
    fn demo_disabled_and_missing_required_is_loud() {
        let form = discover(generic_form_html()).expect("form");
        assert!(matches!(
            form.prepare(filled_draft(), WriteMode::Demo, NOW),
            Err(WriteError::DemoDisabled { .. })
        ));
        let mut draft = BonafideRequest::new();
        draft.set_choice("fld_choice", "opt_a");
        assert!(matches!(
            form.prepare(draft, WriteMode::Real, NOW),
            Err(WriteError::MissingRequired { .. })
        ));
    }
}
