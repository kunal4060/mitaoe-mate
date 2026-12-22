//! `Apply for Branch Change` write action.
//!
//! Real menu item (`Academic > Student Related`, 22 Dec 2026
//! check); its form is **not captured**, so no branch list,
//! preference count, or eligibility rule is assumed here — the
//! served form (options verbatim, in served order) is
//! discovered through the shared seam and this module binds the
//! action's identity and typed request/confirmation. Branch
//! change is consequential and possibly one-shot per window:
//! the confirmation summary shows every chosen option label
//! verbatim before the single POST, and an unknown outcome is
//! never retried. Capture checklist:
//! docs/WRITE-ACTIONS-CAPTURE-22DEC.md §Branch Change.

use super::{Confirmation, DiscoveredForm, Draft, WriteActionDescriptor, WriteActionKind};

/// Marker type for branch change.
pub struct BranchChange;

impl WriteActionKind for BranchChange {
    const DESCRIPTOR: WriteActionDescriptor = WriteActionDescriptor::new(
        "branch-change",
        "Academic",
        "Student Related",
        "Apply for Branch Change",
    );
}

pub type BranchChangeForm = DiscoveredForm<BranchChange>;
pub type BranchChangeRequest = Draft<BranchChange>;
pub type BranchChangeConfirmation = Confirmation<BranchChange>;

#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use super::super::*;
    use super::*;
    use crate::transport::TransportError;
    use crate::url::Origin;

    /// Invented preference form: two required selects with
    /// verbatim mock options, in served order.
    fn preference_form_html() -> &'static str {
        r#"<html><body>
        <form action="/enc-mock/branch" method="post">
          <input type="hidden" name="fld_token" value="mock-token">
          <label for="b1">Mock First Preference</label>
          <select id="b1" name="fld_pref1" required>
            <option value="">-- Select --</option>
            <option value="br_a">Mock Branch A</option>
            <option value="br_b">Mock Branch B</option>
          </select>
          <label for="b2">Mock Second Preference</label>
          <select id="b2" name="fld_pref2" required>
            <option value="">-- Select --</option>
            <option value="br_a">Mock Branch A</option>
            <option value="br_b">Mock Branch B</option>
          </select>
          <input type="submit" name="fld_submit" value="Apply Mock">
        </form>
        </body></html>"#
    }

    fn discover(html: &str) -> Result<BranchChangeForm, WriteError> {
        discover_write_form(html, PAGE_URL, &Origin::erp())
    }

    #[test]
    fn descriptor_verbatim_not_payment_options_in_served_order() {
        assert_eq!(
            BranchChange::DESCRIPTOR.menu_label,
            "Apply for Branch Change"
        );
        assert!(!BranchChange::DESCRIPTOR.is_payment_excluded());
        let form = discover(preference_form_html()).expect("form");
        let labels: Vec<&str> = form
            .field("fld_pref1")
            .expect("pref1")
            .options
            .iter()
            .map(|o| o.label.as_str())
            .collect();
        assert_eq!(labels, ["-- Select --", "Mock Branch A", "Mock Branch B"]);
    }

    #[tokio::test]
    async fn one_confirmation_one_post_summary_shows_choices_verbatim() {
        let form = discover(preference_form_html()).expect("form");
        let mut draft = BranchChangeRequest::new();
        draft.set_choice("fld_pref1", "br_b");
        draft.set_choice("fld_pref2", "br_a");
        let confirmation = form.prepare(draft, WriteMode::Real, NOW).expect("prepare");
        let displays: Vec<&str> = confirmation
            .summary()
            .entries
            .iter()
            .map(|e| e.display.as_str())
            .collect();
        assert_eq!(displays, ["Mock Branch B", "Mock Branch A"]);
        let session = MockWriteSession::new();
        session.push_html(200, "<p>mock answer</p>");
        let outcome = confirmation.submit(&session, NOW).await.expect("submit");
        assert_eq!(outcome, WriteOutcome::AnsweredUnverified { status: 200 });
        assert_eq!(session.request_count(), 1);
        assert_eq!(
            session.only_body(),
            "fld_token=mock-token&fld_pref1=br_b&fld_pref2=br_a&fld_submit=Apply+Mock"
        );
    }

    #[test]
    fn unserved_or_missing_preference_is_loud() {
        let form = discover(preference_form_html()).expect("form");
        let mut draft = BranchChangeRequest::new();
        draft.set_choice("fld_pref1", "br_zzz");
        draft.set_choice("fld_pref2", "br_a");
        assert!(matches!(
            form.prepare(draft, WriteMode::Real, NOW),
            Err(WriteError::ChoiceNotServed { .. })
        ));
        let mut draft = BranchChangeRequest::new();
        draft.set_choice("fld_pref1", "br_a");
        assert!(matches!(
            form.prepare(draft, WriteMode::Real, NOW),
            Err(WriteError::MissingRequired { .. })
        ));
    }

    #[tokio::test]
    async fn unknown_outcome_never_retries() {
        let form = discover(preference_form_html()).expect("form");
        let mut draft = BranchChangeRequest::new();
        draft.set_choice("fld_pref1", "br_a");
        draft.set_choice("fld_pref2", "br_b");
        let session = MockWriteSession::new();
        session.push_error(TransportError::sent_unknown("mock timeout"));
        let outcome = form
            .prepare(draft, WriteMode::Real, NOW)
            .expect("prepare")
            .submit(&session, NOW)
            .await
            .expect("submit");
        assert_eq!(outcome, WriteOutcome::OutcomeUnknown);
        assert_eq!(session.request_count(), 1);
    }

    #[test]
    fn demo_disabled() {
        let form = discover(preference_form_html()).expect("form");
        let mut draft = BranchChangeRequest::new();
        draft.set_choice("fld_pref1", "br_a");
        draft.set_choice("fld_pref2", "br_b");
        assert!(matches!(
            form.prepare(draft, WriteMode::Demo, NOW),
            Err(WriteError::DemoDisabled { .. })
        ));
    }
}
