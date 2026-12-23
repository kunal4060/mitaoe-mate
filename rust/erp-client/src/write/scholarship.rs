//! `Apply for Scholarship` and `Scholarship Registration` write
//! actions — two distinct real menu items, two distinct types.
//!
//! Both live under `Academic > Student Related` (22 Dec 2026
//! check) and neither form is captured, so no field, scheme
//! name, or eligibility rule is assumed here: each served form
//! is discovered verbatim through the shared seam. The two
//! markers are separate on purpose — a registration draft can
//! never prepare against the apply form or vice versa, and
//! whether one is a prerequisite of the other is a capture
//! question, not an assumption. Scholarship values can be
//! sensitive (income, category, bank details if served): they
//! never appear in `Debug` or errors, only in the student's own
//! confirmation summary. Capture checklist:
//! docs/WRITE-ACTIONS-CAPTURE-22DEC.md §Scholarship.

use super::{Confirmation, DiscoveredForm, Draft, WriteActionDescriptor, WriteActionKind};

/// Marker type for `Apply for Scholarship`.
pub struct ScholarshipApply;

impl WriteActionKind for ScholarshipApply {
    const DESCRIPTOR: WriteActionDescriptor = WriteActionDescriptor::new(
        "scholarship-apply",
        "Academic",
        "Student Related",
        "Apply for Scholarship",
    );
}

pub type ScholarshipApplyForm = DiscoveredForm<ScholarshipApply>;
pub type ScholarshipApplyRequest = Draft<ScholarshipApply>;
pub type ScholarshipApplyConfirmation = Confirmation<ScholarshipApply>;

/// Marker type for `Scholarship Registration`.
pub struct ScholarshipRegistration;

impl WriteActionKind for ScholarshipRegistration {
    const DESCRIPTOR: WriteActionDescriptor = WriteActionDescriptor::new(
        "scholarship-registration",
        "Academic",
        "Student Related",
        "Scholarship Registration",
    );
}

pub type ScholarshipRegistrationForm = DiscoveredForm<ScholarshipRegistration>;
pub type ScholarshipRegistrationRequest = Draft<ScholarshipRegistration>;
pub type ScholarshipRegistrationConfirmation = Confirmation<ScholarshipRegistration>;

#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use super::super::*;
    use super::*;
    use crate::transport::TransportError;
    use crate::url::Origin;

    #[test]
    fn descriptors_are_two_distinct_verbatim_items_not_payment() {
        assert_eq!(
            ScholarshipApply::DESCRIPTOR.menu_label,
            "Apply for Scholarship"
        );
        assert_eq!(
            ScholarshipRegistration::DESCRIPTOR.menu_label,
            "Scholarship Registration"
        );
        assert_ne!(
            ScholarshipApply::DESCRIPTOR.id,
            ScholarshipRegistration::DESCRIPTOR.id
        );
        assert!(!ScholarshipApply::DESCRIPTOR.is_payment_excluded());
        assert!(!ScholarshipRegistration::DESCRIPTOR.is_payment_excluded());
    }

    #[tokio::test]
    async fn apply_one_confirmation_one_post() {
        let form: ScholarshipApplyForm =
            discover_write_form(generic_form_html(), PAGE_URL, &Origin::erp()).expect("form");
        let confirmation = form
            .prepare(filled_draft(), WriteMode::Real, NOW)
            .expect("prepare");
        assert_eq!(confirmation.summary().action_label, "Apply for Scholarship");
        let session = MockWriteSession::new();
        session.push_html(200, "<p>mock answer</p>");
        let outcome = confirmation.submit(&session, NOW).await.expect("submit");
        assert_eq!(outcome, WriteOutcome::AnsweredUnverified { status: 200 });
        assert_eq!(session.request_count(), 1);
        assert!(session.only_body().contains("fld_choice=opt_a"));
    }

    #[tokio::test]
    async fn registration_one_confirmation_one_post() {
        let form: ScholarshipRegistrationForm =
            discover_write_form(generic_form_html(), PAGE_URL, &Origin::erp()).expect("form");
        let confirmation = form
            .prepare(filled_draft(), WriteMode::Real, NOW)
            .expect("prepare");
        assert_eq!(
            confirmation.summary().action_label,
            "Scholarship Registration"
        );
        let session = MockWriteSession::new();
        session.push_html(302, "");
        let outcome = confirmation.submit(&session, NOW).await.expect("submit");
        assert_eq!(outcome, WriteOutcome::AnsweredUnverified { status: 302 });
        assert_eq!(session.request_count(), 1);
    }

    #[tokio::test]
    async fn apply_unknown_outcome_never_retries() {
        let form: ScholarshipApplyForm =
            discover_write_form(generic_form_html(), PAGE_URL, &Origin::erp()).expect("form");
        let session = MockWriteSession::new();
        session.push_error(TransportError::sent_unknown("mock timeout"));
        let outcome = form
            .prepare(filled_draft(), WriteMode::Real, NOW)
            .expect("prepare")
            .submit(&session, NOW)
            .await
            .expect("submit");
        assert_eq!(outcome, WriteOutcome::OutcomeUnknown);
        assert_eq!(session.request_count(), 1);
    }

    #[tokio::test]
    async fn registration_session_bounce_is_unknown_never_retry() {
        let form: ScholarshipRegistrationForm =
            discover_write_form(generic_form_html(), PAGE_URL, &Origin::erp()).expect("form");
        let session = MockWriteSession::new();
        session.push_html(
            200,
            "<form method='post'><input name='u'><input type='password' name='txt_password'></form>",
        );
        let outcome = form
            .prepare(filled_draft(), WriteMode::Real, NOW)
            .expect("prepare")
            .submit(&session, NOW)
            .await
            .expect("submit");
        assert_eq!(outcome, WriteOutcome::SessionExpiredOutcomeUnknown);
        assert_eq!(session.request_count(), 1);
    }

    #[test]
    fn both_demo_disabled_and_values_redacted_in_debug() {
        let apply: ScholarshipApplyForm =
            discover_write_form(generic_form_html(), PAGE_URL, &Origin::erp()).expect("form");
        assert!(matches!(
            apply.prepare(filled_draft(), WriteMode::Demo, NOW),
            Err(WriteError::DemoDisabled { .. })
        ));
        let registration: ScholarshipRegistrationForm =
            discover_write_form(generic_form_html(), PAGE_URL, &Origin::erp()).expect("form");
        assert!(matches!(
            registration.prepare(filled_draft(), WriteMode::Demo, NOW),
            Err(WriteError::DemoDisabled { .. })
        ));
        // Typed values never appear in Debug.
        let draft: ScholarshipApplyRequest = filled_draft();
        assert!(!format!("{draft:?}").contains("mock purpose"));
    }

    #[test]
    fn unknown_required_is_loud_for_both() {
        let html = r#"<form method="post" action="/enc-mock/s">
          <label>Mock Range <input type="range" name="fld_range" required></label>
        </form>"#;
        assert!(matches!(
            discover_write_form::<ScholarshipApply>(html, PAGE_URL, &Origin::erp()),
            Err(WriteError::UnsupportedControl { .. })
        ));
        assert!(matches!(
            discover_write_form::<ScholarshipRegistration>(html, PAGE_URL, &Origin::erp()),
            Err(WriteError::UnsupportedControl { .. })
        ));
    }
}
