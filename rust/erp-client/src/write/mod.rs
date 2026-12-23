//! Write actions: real submits from the app, form-discovery style.
//!
//! Kunal's order (22 Dec 2026): submitting from the app must be
//! real — bonafide, scholarship, branch change, document upload —
//! and payment never happens in the app. `Apply for Exam Fees` is
//! payment-adjacent: it is **excluded and flagged**, never a write
//! action here (see [`EXCLUDED_WRITE_LABELS`]; the menu layer
//! already refuses it via `erp_proto::pagespec::
//! is_excluded_menu_label`, and a descriptor for it cannot be
//! constructed — [`WriteActionDescriptor::new`] refuses excluded
//! labels).
//!
//! The five real menu items (docs/REAL-STRUCTURE-ANALYSIS-22DEC.md,
//! `Academic > Student Related`) each get their own module with its
//! own typed request/confirmation, over this shared seam:
//!
//! - [`bonafide`] — `Apply for Bonafide Certificate`
//! - [`document_upload`] — `Document Upload`
//! - [`scholarship`] — `Apply for Scholarship` and
//!   `Scholarship Registration` (two actions, two types; a draft
//!   for one can never prepare against the other's form)
//! - [`branch_change`] — `Apply for Branch Change`
//!
//! ## No captured form, no assumptions
//!
//! None of these forms has been captured yet, so **no field name,
//! option, or required-ness is hardcoded anywhere**. Like login
//! ([`crate::login`]), the form is discovered from the served page
//! exactly as a browser would submit it: action, method, enctype,
//! hidden fields verbatim, visible fields with their served
//! labels, options verbatim (value + label + selected/disabled),
//! required/read-only/disabled as served, constraints as served
//! (`maxlength`, `pattern`, `accept`, …). The UI renders the
//! discovered fields; the student fills them; the confirmation
//! shows the exact payload summary; one confirmation sends
//! exactly one POST.
//!
//! Anything the seam cannot model is a **loud error, never a
//! silent drop**: an unknown required control, a required field
//! with no label, multiple candidate POST forms, a GET form, a
//! password field (login bounce or an uncaptured confirmation
//! step), a choice that is not among the served options, a draft
//! naming a field the form does not have. Capture
//! (docs/WRITE-ACTIONS-CAPTURE-22DEC.md) is what turns each loud
//! error into a modelled shape — guessing is not an option.
//!
//! ## One confirmation = one POST; unknown outcome never retries
//!
//! [`Confirmation`] is not `Clone` and [`Confirmation::submit`]
//! consumes it, so double-submit is impossible by construction
//! (the UI must also take the confirmation out of its state on
//! tap — see the UI seam list in the capture doc). The request
//! bytes are frozen at prepare time; the summary the student
//! confirms is derived from those same values. The POST is
//! `retry: false` and is sent exactly once through the
//! [`WriteSession`] seam. Outcomes are honest about what is not
//! captured yet: a 2xx/3xx answer is
//! [`WriteOutcome::AnsweredUnverified`] (success wording is
//! uncaptured, so success is never claimed — the UI reads the
//! action page back), a sent-but-unanswered POST is
//! [`WriteOutcome::OutcomeUnknown`] and is **never retried**
//! (the student checks the ERP; a fresh attempt needs a fresh
//! form and a fresh confirmation), and only a never-sent failure
//! is [`WriteOutcome::NotSent`].
//!
//! ## Menu-visibility gating + capture states
//!
//! [`WRITE_REGISTRY`] is the full inventory (all 14 hub actions,
//! including the ones with their own modules) with each action's
//! capture state from the 22 Dec 2026 capture
//! (docs/WRITE-FORM-CAPTURE-22DEC.md): OD Apply captured,
//! Feedback Submission half-captured, Student Course
//! Registration and Grievance blank-bodied (pending, with the
//! reason), the rest uncaptured. The menu varies by account/role
//! — that capture's account had no Hostel Leave Apply, Assignment
//! Upload, Apply for Bonafide Certificate or Student Elective
//! Registration in its menu — so an action is offered only when
//! the account's discovered menu carries it
//! ([`visible_write_registry`], [`visible_write_action_seams`]).
//! Absent from the menu means hidden, never an assumed form; no
//! discovered menu means nothing is visible yet.
//!
//! ## Demo is disabled
//!
//! Write actions never run in demo mode: preparing with
//! [`WriteMode::Demo`] is refused before validation, and every
//! entry in [`WRITE_ACTION_SEAMS`] carries `demo_enabled: false`
//! for the UI to render disabled. No fake submit, ever.
//!
//! Values a student types (scholarship details, document names)
//! never appear in `Debug` or error text; the confirmation
//! summary is the one place values are shown, to the student
//! themselves, before they confirm.

pub mod bonafide;
pub mod branch_change;
pub mod document_upload;
pub mod scholarship;

use std::fmt;
use std::future::Future;
use std::marker::PhantomData;

use erp_proto::http::{Method, Request, Response};
use erp_proto::pagespec::is_excluded_menu_label;

use crate::html::{Event, scan};
use crate::login::page_has_login_form;
use crate::menu::MenuMap;
use crate::transport::{TransportError, TransportErrorKind};
use crate::url::Origin;

/// Menu labels that look like write actions but are payment and
/// therefore excluded forever (Kunal: payment kabhi nahi).
/// `Apply for Exam Fees` is the flagged one in this inventory:
/// it sits between bonafide and document upload in the real menu
/// and must never be navigated, discovered, or submitted.
pub const EXCLUDED_WRITE_LABELS: &[&str] =
    &["Apply for Exam Fees", "Online Payment", "Payment History"];

/// App-policy caps (not ERP facts — capture may tighten them;
/// they exist so a hostile or broken page/file cannot make the
/// app buffer or send unbounded data).
pub const MAX_WRITE_FIELDS: usize = 200;
pub const MAX_OPTIONS_PER_FIELD: usize = 1_000;
pub const MAX_TEXT_VALUE_BYTES: usize = 64 * 1024;
/// Per-file upload cap (app policy).
pub const MAX_UPLOAD_FILE_BYTES: usize = 8 * 1024 * 1024;
/// Total upload bytes across one submission (app policy).
pub const MAX_UPLOAD_TOTAL_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_FILES_PER_FIELD: usize = 5;
/// Whole request body cap (app policy).
pub const MAX_WRITE_BODY_BYTES: usize = 20 * 1024 * 1024;
/// A confirmation older than this must be re-prepared from a
/// fresh form (hidden tokens may rotate; app policy, not an ERP
/// measurement).
pub const MAX_CONFIRMATION_AGE_SECS: u64 = 600;

/// One write action's identity: its verbatim menu path. The only
/// constructor refuses excluded (payment) labels, so a descriptor
/// for `Apply for Exam Fees` cannot exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WriteActionDescriptor {
    pub id: &'static str,
    pub menu_section: &'static str,
    pub menu_subsection: &'static str,
    pub menu_label: &'static str,
}

impl WriteActionDescriptor {
    pub const fn new(
        id: &'static str,
        menu_section: &'static str,
        menu_subsection: &'static str,
        menu_label: &'static str,
    ) -> Self {
        // Const-context mirror of the exclusion list: the runtime
        // matcher is `is_excluded_menu_label` (fail-closed on
        // variants); this guards the literal labels at compile
        // time so an excluded descriptor is a build error.
        assert!(
            !const_str_eq(menu_label, "Apply for Exam Fees")
                && !const_str_eq(menu_label, "Online Payment")
                && !const_str_eq(menu_label, "Payment History"),
            "excluded payment label can never be a write action"
        );
        Self {
            id,
            menu_section,
            menu_subsection,
            menu_label,
        }
    }

    /// Runtime belt-and-braces: the fail-closed payment matcher
    /// must also clear this label.
    pub fn is_payment_excluded(&self) -> bool {
        is_excluded_menu_label(self.menu_section, self.menu_label)
    }
}

/// Byte-wise string equality usable in `const` context.
const fn const_str_eq(a: &str, b: &str) -> bool {
    let (mut a, mut b) = (a.as_bytes(), b.as_bytes());
    while let (Some((&a_first, a_rest)), Some((&b_first, b_rest))) =
        (a.split_first(), b.split_first())
    {
        if a_first != b_first {
            return false;
        }
        a = a_rest;
        b = b_rest;
    }
    a.is_empty() && b.is_empty()
}

/// Marker trait: one implementor per action, in its own module.
/// The generic seam types ([`DiscoveredForm`], [`Draft`],
/// [`Confirmation`]) are parameterised by the marker, so mixing
/// actions up is a compile error, not a runtime check.
pub trait WriteActionKind: Sized {
    const DESCRIPTOR: WriteActionDescriptor;

    /// Per-action form-shape check at discovery (e.g. document
    /// upload must actually carry a file field). Default: the
    /// shared rules are enough. Must not assume uncaptured
    /// fields — only refuse shapes that contradict the menu
    /// label itself.
    fn validate_form(_form: &DiscoveredForm<Self>) -> Result<(), WriteError> {
        Ok(())
    }

    /// Per-action draft check at prepare, after shared
    /// validation. Default: shared rules are enough.
    fn validate_values(
        _form: &DiscoveredForm<Self>,
        _values: &[(String, FieldValue)],
    ) -> Result<(), WriteError> {
        Ok(())
    }
}

/// Whether the app is running against the real ERP session or a
/// demo. Writes exist only in [`WriteMode::Real`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteMode {
    Real,
    Demo,
}

/// Why a write action could not be discovered, prepared, or sent.
/// Field names/labels appear (the student must be told which
/// field); typed values, hidden tokens, and form actions never do.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WriteError {
    #[error("{action} is disabled in demo mode; nothing was submitted")]
    DemoDisabled { action: &'static str },
    #[error("submitting {action} is turned off in MITAOE Mate for now; nothing was submitted")]
    SubmitDisabled { action: &'static str },
    #[error("{action}: no POST form found on the page (layout drift or session expired)")]
    NoPostForm { action: &'static str },
    #[error(
        "{action}: {count} candidate POST forms on the page; capture must identify the real one before submitting"
    )]
    AmbiguousForms { action: &'static str, count: usize },
    #[error("{action}: form action is off the ERP origin; refused")]
    OffPinAction { action: &'static str },
    #[error("{action}: form enctype {enctype:?} is not modelled; capture required")]
    UnsupportedEnctype {
        action: &'static str,
        enctype: String,
    },
    #[error(
        "{action}: control {name:?} of type {control_type:?} is not modelled; capture required, nothing submitted"
    )]
    UnsupportedControl {
        action: &'static str,
        name: String,
        control_type: String,
    },
    #[error(
        "{action}: a password field is present (login bounce or uncaptured step); nothing submitted"
    )]
    PasswordFieldPresent { action: &'static str },
    #[error("{action}: duplicate field name {name:?} cannot be modelled; capture required")]
    DuplicateField { action: &'static str, name: String },
    #[error("{action}: required field {name:?} has no label; capture required")]
    UnlabelledRequiredField { action: &'static str, name: String },
    #[error("{action}: required field {label:?} is empty")]
    MissingRequired { action: &'static str, label: String },
    #[error("{action}: draft names field {name:?} which the served form does not have")]
    UnknownField { action: &'static str, name: String },
    #[error("{action}: value for {label:?} is not one of the served options")]
    ChoiceNotServed { action: &'static str, label: String },
    #[error("{action}: wrong value kind for field {label:?}")]
    WrongValueKind { action: &'static str, label: String },
    #[error("{action}: field {label:?} violates its served constraint: {constraint}")]
    ConstraintViolated {
        action: &'static str,
        label: String,
        constraint: String,
    },
    #[error(
        "{action}: field {label:?} carries a served pattern constraint this build cannot evaluate; capture required"
    )]
    UnsupportedConstraint { action: &'static str, label: String },
    #[error("{action}: choose which submit button to use ({count} served)")]
    SubmitButtonChoiceRequired { action: &'static str, count: usize },
    #[error("{action}: submit button {name:?} is not among the served buttons")]
    UnknownSubmitButton { action: &'static str, name: String },
    #[error("{action}: file for {label:?} is {bytes} bytes, over the {cap}-byte app cap")]
    FileTooLarge {
        action: &'static str,
        label: String,
        bytes: usize,
        cap: usize,
    },
    #[error("{action}: file for {label:?} does not match the served accept list {accept:?}")]
    FileTypeNotAccepted {
        action: &'static str,
        label: String,
        accept: String,
    },
    #[error("{action}: file for {label:?} is empty or has no usable name")]
    FileUnusable { action: &'static str, label: String },
    #[error("{action}: confirmation is stale; re-open the form and confirm again")]
    ConfirmationStale { action: &'static str },
    #[error("{action}: {detail}")]
    Drift {
        action: &'static str,
        detail: String,
    },
}

/// What kind of control a served field is. Text-like kinds keep
/// the served `type` verbatim so the UI can pick the right
/// keyboard/input; unknown types are text, as browsers treat them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldKind {
    Text { input_type: String },
    TextArea,
    Select { multiple: bool },
    Radio,
    Checkbox { multiple: bool },
    File { multiple: bool },
}

/// One served option, verbatim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldOption {
    pub value: String,
    pub label: String,
    pub selected: bool,
    pub disabled: bool,
    /// Served `required` on this control itself. Matters for
    /// checkbox groups: HTML requires each required checkbox to
    /// be checked, not just one of the group. Always false for
    /// `<option>`s (required lives on the `<select>`).
    pub required: bool,
    /// `<optgroup label>`, when grouped.
    pub group: Option<String>,
}

/// One visible field as served. The UI renders exactly this:
/// label verbatim, options verbatim, required as served.
/// `Debug` redacts the served prefilled value (it can be the
/// student's own data); the struct fields stay readable for the UI.
#[derive(Clone, PartialEq, Eq)]
pub struct WriteField {
    pub name: String,
    pub kind: FieldKind,
    /// Served label (`<label for>`, wrapping `<label>`,
    /// `aria-label`, or placeholder), whitespace-collapsed.
    /// `None` only for optional fields (required + unlabelled is
    /// a loud discovery error).
    pub label: Option<String>,
    pub required: bool,
    pub disabled: bool,
    pub read_only: bool,
    /// Served prefilled value for text/textarea fields.
    pub prefilled: Option<String>,
    /// Served options for select/radio/checkbox fields.
    pub options: Vec<FieldOption>,
    /// Served `accept` list for file fields, verbatim.
    pub accept: Option<String>,
    pub max_length: Option<usize>,
    pub min_length: Option<usize>,
    /// Served `pattern`, verbatim. Present = prepare refuses
    /// loudly until capture models it (never send unchecked).
    pub pattern: Option<String>,
    pub min: Option<String>,
    pub max: Option<String>,
    pub step: Option<String>,
}

impl WriteField {
    pub fn display_label(&self) -> &str {
        self.label.as_deref().unwrap_or(&self.name)
    }
}

impl fmt::Debug for WriteField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WriteField")
            .field("name", &self.name)
            .field("kind", &self.kind)
            .field("label", &self.label)
            .field("required", &self.required)
            .field("disabled", &self.disabled)
            .field("read_only", &self.read_only)
            .field("prefilled", &self.prefilled.as_ref().map(|_| "<redacted>"))
            .field("options", &self.options.len())
            .field("accept", &self.accept)
            .finish_non_exhaustive()
    }
}

/// One served submit button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubmitButton {
    pub name: Option<String>,
    pub value: String,
    pub label: String,
}

/// The action's form as served, ready for the UI to render and
/// for a [`Draft`] to be prepared against. In-memory only: the
/// action URL and hidden values are session-scoped (`Debug`
/// redacts both).
pub struct DiscoveredForm<A: WriteActionKind> {
    action_url: String,
    page_url: String,
    multipart: bool,
    /// Served form `id`/`name`, for capture diagnostics.
    pub form_id: Option<String>,
    pub form_name: Option<String>,
    pub fields: Vec<WriteField>,
    hidden_fields: Vec<(String, String)>,
    pub submit_buttons: Vec<SubmitButton>,
    /// Unnamed / non-submitting controls seen and skipped by
    /// browser semantics — counted for capture, never silent.
    pub skipped_controls: usize,
    marker: PhantomData<A>,
}

impl<A: WriteActionKind> fmt::Debug for DiscoveredForm<A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DiscoveredForm")
            .field("action", &A::DESCRIPTOR.menu_label)
            .field("multipart", &self.multipart)
            .field(
                "fields",
                &self
                    .fields
                    .iter()
                    .map(|field| field.name.as_str())
                    .collect::<Vec<_>>(),
            )
            .field("hidden_field_count", &self.hidden_fields.len())
            .field("submit_buttons", &self.submit_buttons.len())
            .finish_non_exhaustive()
    }
}

impl<A: WriteActionKind> DiscoveredForm<A> {
    pub fn descriptor(&self) -> WriteActionDescriptor {
        A::DESCRIPTOR
    }

    pub fn hidden_field_count(&self) -> usize {
        self.hidden_fields.len()
    }

    pub fn field(&self, name: &str) -> Option<&WriteField> {
        self.fields.iter().find(|field| field.name == name)
    }
}

/// One file the student picked. Bytes are held only until the
/// one POST; `Debug` shows size only, never name or content.
pub struct UploadFile {
    pub file_name: String,
    pub content_type: Option<String>,
    pub bytes: Vec<u8>,
}

impl fmt::Debug for UploadFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Document names are the student's own data too: size only.
        f.debug_struct("UploadFile")
            .field("file_name", &"<redacted>")
            .field("bytes", &self.bytes.len())
            .finish_non_exhaustive()
    }
}

/// A value for one field, typed by control kind. A mismatch with
/// the served kind is a loud prepare error.
pub enum FieldValue {
    Text(String),
    Choice(String),
    Choices(Vec<String>),
    Checked(bool),
    File(UploadFile),
    Files(Vec<UploadFile>),
}

impl fmt::Debug for FieldValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Kind only: typed values are the student's own data.
        let kind = match self {
            FieldValue::Text(_) => "Text",
            FieldValue::Choice(_) => "Choice",
            FieldValue::Choices(_) => "Choices",
            FieldValue::Checked(_) => "Checked",
            FieldValue::File(_) => "File",
            FieldValue::Files(_) => "Files",
        };
        write!(f, "FieldValue::{kind}(<redacted>)")
    }
}

/// The student's filled values for one action, keyed by served
/// field name. Setting a field again replaces the earlier value
/// (UI editing); the confirmation freezes the final set.
pub struct Draft<A: WriteActionKind> {
    values: Vec<(String, FieldValue)>,
    submit_button: Option<String>,
    marker: PhantomData<A>,
}

impl<A: WriteActionKind> Default for Draft<A> {
    fn default() -> Self {
        Self::new()
    }
}

impl<A: WriteActionKind> Draft<A> {
    pub fn new() -> Self {
        Self {
            values: Vec::new(),
            submit_button: None,
            marker: PhantomData,
        }
    }

    fn set(&mut self, name: &str, value: FieldValue) -> &mut Self {
        self.values.retain(|(existing, _)| existing != name);
        self.values.push((name.to_string(), value));
        self
    }

    pub fn set_text(&mut self, name: &str, value: impl Into<String>) -> &mut Self {
        self.set(name, FieldValue::Text(value.into()))
    }

    pub fn set_choice(&mut self, name: &str, value: impl Into<String>) -> &mut Self {
        self.set(name, FieldValue::Choice(value.into()))
    }

    pub fn set_choices(&mut self, name: &str, values: Vec<String>) -> &mut Self {
        self.set(name, FieldValue::Choices(values))
    }

    pub fn set_checked(&mut self, name: &str, checked: bool) -> &mut Self {
        self.set(name, FieldValue::Checked(checked))
    }

    pub fn set_file(&mut self, name: &str, file: UploadFile) -> &mut Self {
        self.set(name, FieldValue::File(file))
    }

    pub fn set_files(&mut self, name: &str, files: Vec<UploadFile>) -> &mut Self {
        self.set(name, FieldValue::Files(files))
    }

    /// Which named submit button the student tapped, when the
    /// form serves more than one.
    pub fn set_submit_button(&mut self, name: &str) -> &mut Self {
        self.submit_button = Some(name.to_string());
        self
    }

    pub fn values(&self) -> &[(String, FieldValue)] {
        &self.values
    }
}

impl<A: WriteActionKind> fmt::Debug for Draft<A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Draft")
            .field("action", &A::DESCRIPTOR.menu_label)
            .field(
                "fields_set",
                &self
                    .values
                    .iter()
                    .map(|(name, _)| name.as_str())
                    .collect::<Vec<_>>(),
            )
            .finish_non_exhaustive()
    }
}

/// One line of the confirmation summary: exactly what will be
/// sent for this field, in served-label terms. `Debug` redacts
/// `display`: the summary is shown to the student, never logged.
#[derive(Clone, PartialEq, Eq)]
pub struct SummaryEntry {
    pub field_name: String,
    pub label: String,
    /// Display value: text verbatim, chosen option label
    /// verbatim, file name + size. Shown to the student only.
    pub display: String,
}

impl fmt::Debug for SummaryEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SummaryEntry")
            .field("field_name", &self.field_name)
            .field("label", &self.label)
            .field("display", &"<redacted>")
            .finish()
    }
}

/// What the student confirms: the action, every field's exact
/// display value, and the submit button. Derived from the same
/// values the frozen request body was built from. `Debug`
/// redacts every display value (see [`SummaryEntry`]).
#[derive(Clone, PartialEq, Eq)]
pub struct ConfirmationSummary {
    pub action_label: &'static str,
    pub entries: Vec<SummaryEntry>,
    pub hidden_field_count: usize,
    pub submit_button_label: Option<String>,
}

impl fmt::Debug for ConfirmationSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConfirmationSummary")
            .field("action_label", &self.action_label)
            .field("entries", &self.entries)
            .field("hidden_field_count", &self.hidden_field_count)
            .field("submit_button_label", &self.submit_button_label)
            .finish()
    }
}

/// A validated, frozen submission awaiting the student's final
/// confirmation tap. Not `Clone`; [`Confirmation::submit`]
/// consumes it — one confirmation, at most one POST.
pub struct Confirmation<A: WriteActionKind> {
    summary: ConfirmationSummary,
    request: Request,
    prepared_at_unix: u64,
    marker: PhantomData<A>,
}

impl<A: WriteActionKind> fmt::Debug for Confirmation<A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Confirmation")
            .field("action", &A::DESCRIPTOR.menu_label)
            .field("entries", &self.summary.entries.len())
            .field("body_bytes", &self.request.body.len())
            .finish_non_exhaustive()
    }
}

/// What one submitted POST turned out to be. Success wording is
/// uncaptured, so no variant claims success: the UI reads the
/// action page back after `AnsweredUnverified`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteOutcome {
    /// Nothing left the device. Safe to re-open the form and
    /// confirm again (never auto-retried here).
    NotSent,
    /// The POST may have reached the ERP; outcome unknown.
    /// **Never retry** — check the ERP first.
    OutcomeUnknown,
    /// Session bounced to login around the POST; whether it
    /// applied is unknown. **Never retry** blindly.
    SessionExpiredOutcomeUnknown,
    /// ERP answered 2xx/3xx. Wording unverified: read back.
    AnsweredUnverified { status: u16 },
    /// ERP answered another 4xx. Wording unverified: read back.
    RejectedUnverified { status: u16 },
}

/// The session seam one write POST travels through. The client
/// adapter (future wiring, listed in the capture doc's UI seam
/// list) must: pin the origin, attach session cookies, send
/// exactly once (never retry — `request.retry` is already
/// `false`), follow only same-host GET redirects after the POST,
/// cap the response body at `erp_proto::http::MAX_RESPONSE_BODY_BYTES`, and
/// never log the request body. Tests implement it with a mock.
pub trait WriteSession: Send + Sync {
    fn post_write(
        &self,
        request: Request,
    ) -> impl Future<Output = Result<Response, TransportError>> + Send;
}

impl<A: WriteActionKind> Confirmation<A> {
    pub fn summary(&self) -> &ConfirmationSummary {
        &self.summary
    }

    /// Send the one POST. Consumes the confirmation whatever
    /// happens: sent, not sent, or unknown — a second submit
    /// from the same confirmation is impossible by construction.
    pub async fn submit<S: WriteSession>(
        self,
        session: &S,
        now_unix: u64,
    ) -> Result<WriteOutcome, WriteError> {
        // The central switch first: while submit is disabled no
        // confirmation sends, whatever state it is in.
        if !crate::write_submit_allowed() {
            return Err(WriteError::SubmitDisabled {
                action: A::DESCRIPTOR.menu_label,
            });
        }
        // A clock that moved backwards (or a prepared_at in the
        // future) is stale too: saturating_sub would call it age 0
        // forever.
        if now_unix < self.prepared_at_unix
            || now_unix - self.prepared_at_unix > MAX_CONFIRMATION_AGE_SECS
        {
            return Err(WriteError::ConfirmationStale {
                action: A::DESCRIPTOR.menu_label,
            });
        }
        debug_assert_eq!(self.request.method, Method::Post);
        debug_assert!(!self.request.retry, "write POST is never retryable");
        match session.post_write(self.request).await {
            Ok(response) => Ok(classify_write_response(&response)),
            Err(error) => match error.kind {
                TransportErrorKind::NeverSent => Ok(WriteOutcome::NotSent),
                TransportErrorKind::SentUnknown | TransportErrorKind::TooLarge => {
                    Ok(WriteOutcome::OutcomeUnknown)
                }
                TransportErrorKind::InvalidRequest => Err(WriteError::Drift {
                    action: A::DESCRIPTOR.menu_label,
                    detail: "request could not be formed; nothing was sent".to_string(),
                }),
            },
        }
    }
}

/// Classify the POST's answer without claiming uncaptured
/// success wording. A login-form bounce means the session died
/// around the submit: outcome unknown, never a free retry.
fn classify_write_response(response: &Response) -> WriteOutcome {
    if response.status == 401 || response.status == 403 {
        return WriteOutcome::SessionExpiredOutcomeUnknown;
    }
    // 408: the server timed out waiting — the POST may already
    // have been applied, exactly like a 5xx. Never "rejected".
    if response.status == 408 || (500..600).contains(&response.status) {
        return WriteOutcome::OutcomeUnknown;
    }
    if let Some(html) = response.body_text()
        && page_has_login_form(&html)
    {
        return WriteOutcome::SessionExpiredOutcomeUnknown;
    }
    if (200..400).contains(&response.status) {
        WriteOutcome::AnsweredUnverified {
            status: response.status,
        }
    } else {
        WriteOutcome::RejectedUnverified {
            status: response.status,
        }
    }
}

// ---- form discovery -------------------------------------------------

type Attrs = Vec<(String, String)>;

fn attr<'a>(attrs: &'a Attrs, key: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
}

fn has_attr(attrs: &Attrs, key: &str) -> bool {
    attrs.iter().any(|(name, _)| name == key)
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Default)]
struct RawForm {
    action: Option<String>,
    method: Option<String>,
    enctype: Option<String>,
    id: Option<String>,
    name: Option<String>,
    controls: Vec<RawControl>,
}

enum RawControl {
    Input {
        attrs: Attrs,
        wrapping_label: Option<String>,
        fieldset_disabled: bool,
    },
    TextArea {
        attrs: Attrs,
        text: String,
        wrapping_label: Option<String>,
        fieldset_disabled: bool,
    },
    Select {
        attrs: Attrs,
        options: Vec<FieldOption>,
        wrapping_label: Option<String>,
        fieldset_disabled: bool,
    },
    Button {
        attrs: Attrs,
        text: String,
        fieldset_disabled: bool,
    },
}

/// Discover the action's form from the served page. Exactly one
/// candidate POST form must exist; zero or several is loud drift
/// (capture identifies the real form's marker — see the capture
/// doc). `page_url` is where the page came from, for resolving
/// the form action against the origin pin.
pub fn discover_write_form<A: WriteActionKind>(
    html: &str,
    page_url: &str,
    origin: &Origin,
) -> Result<DiscoveredForm<A>, WriteError> {
    let action = A::DESCRIPTOR.menu_label;
    if A::DESCRIPTOR.is_payment_excluded() {
        return Err(WriteError::Drift {
            action,
            detail: "descriptor is a payment label; refused".to_string(),
        });
    }
    let (forms, labels) = scan_forms(html);
    let candidates: Vec<&RawForm> = forms
        .iter()
        .filter(|form| {
            form.method
                .as_deref()
                .is_some_and(|method| method.eq_ignore_ascii_case("post"))
        })
        .collect();
    let form = match candidates.as_slice() {
        [] => return Err(WriteError::NoPostForm { action }),
        [only] => *only,
        many => {
            return Err(WriteError::AmbiguousForms {
                action,
                count: many.len(),
            });
        }
    };

    let enctype = form
        .enctype
        .as_deref()
        .unwrap_or("application/x-www-form-urlencoded")
        .trim()
        .to_ascii_lowercase();
    let multipart = match enctype.as_str() {
        "application/x-www-form-urlencoded" => false,
        "multipart/form-data" => true,
        other => {
            return Err(WriteError::UnsupportedEnctype {
                action,
                enctype: other.to_string(),
            });
        }
    };

    // The page URL itself must be on-pin: an empty/missing action
    // posts back to it, and it travels as the Referer either way.
    // Canonicalise through the pin (strips any fragment) instead
    // of trusting the caller's string verbatim.
    let page_url = origin
        .resolve(page_url, page_url)
        .ok_or(WriteError::OffPinAction { action })?;
    let action_url = match &form.action {
        Some(raw) if !raw.trim().is_empty() => origin
            .resolve(&page_url, raw)
            .ok_or(WriteError::OffPinAction { action })?,
        _ => page_url.clone(),
    };

    let mut fields: Vec<WriteField> = Vec::new();
    let mut hidden_fields: Vec<(String, String)> = Vec::new();
    let mut submit_buttons: Vec<SubmitButton> = Vec::new();
    let mut skipped_controls = 0usize;

    let push_field = |fields: &mut Vec<WriteField>, field: WriteField| {
        // Radio/checkbox groups merge by name; anything else
        // reusing a name cannot be modelled keyed by name.
        if let Some(existing) = fields.iter_mut().find(|f| f.name == field.name) {
            let mergeable = matches!(
                (&existing.kind, &field.kind),
                (FieldKind::Radio, FieldKind::Radio)
                    | (FieldKind::Checkbox { .. }, FieldKind::Checkbox { .. })
            );
            if mergeable {
                existing.required |= field.required;
                // Disabled is per-control: the group is disabled
                // only when every control in it is. Keeping the
                // first control's flag would drop enabled options
                // (or offer a group whose options are all disabled
                // individually — those stay disabled per-option).
                existing.disabled &= field.disabled;
                existing.options.extend(field.options);
                if existing.options.len() > 1 && matches!(existing.kind, FieldKind::Checkbox { .. })
                {
                    existing.kind = FieldKind::Checkbox { multiple: true };
                }
                return Ok(());
            }
            return Err(WriteError::DuplicateField {
                action,
                name: field.name.clone(),
            });
        }
        fields.push(field);
        Ok(())
    };

    for control in &form.controls {
        match control {
            RawControl::Input {
                attrs,
                wrapping_label,
                fieldset_disabled,
            } => {
                let input_type = attr(attrs, "type")
                    .unwrap_or("text")
                    .trim()
                    .to_ascii_lowercase();
                let name = attr(attrs, "name").filter(|n| !n.trim().is_empty());
                let disabled = *fieldset_disabled || has_attr(attrs, "disabled");
                match input_type.as_str() {
                    "hidden" => {
                        // Browsers never submit a disabled control,
                        // hidden included.
                        if let Some(name) = name.filter(|_| !disabled) {
                            hidden_fields.push((
                                name.to_string(),
                                attr(attrs, "value").unwrap_or_default().to_string(),
                            ));
                        } else {
                            skipped_controls += 1;
                        }
                    }
                    "password" => {
                        return Err(WriteError::PasswordFieldPresent { action });
                    }
                    "submit" => {
                        // A disabled submit button cannot be the
                        // clicked one (the <button> branch already
                        // honoured this; <input> did not).
                        if !disabled && has_submit_override(attrs) {
                            return Err(submit_override_error(action));
                        }
                        if disabled {
                            skipped_controls += 1;
                        } else {
                            submit_buttons.push(SubmitButton {
                                name: name.map(str::to_string),
                                value: attr(attrs, "value").unwrap_or_default().to_string(),
                                label: collapse(attr(attrs, "value").unwrap_or("Submit")),
                            });
                        }
                    }
                    "button" | "reset" => skipped_controls += 1,
                    "image" | "color" | "range" => {
                        return Err(WriteError::UnsupportedControl {
                            action,
                            name: name.unwrap_or_default().to_string(),
                            control_type: input_type,
                        });
                    }
                    "radio" | "checkbox" => {
                        let Some(name) = name else {
                            if is_required(attrs) {
                                return Err(WriteError::UnsupportedControl {
                                    action,
                                    name: String::new(),
                                    control_type: input_type,
                                });
                            }
                            skipped_controls += 1;
                            continue;
                        };
                        let value = attr(attrs, "value").unwrap_or("on").to_string();
                        let option_label = control_label(attrs, wrapping_label, &labels)
                            .unwrap_or_else(|| value.clone());
                        let field = WriteField {
                            name: name.to_string(),
                            kind: if input_type == "radio" {
                                FieldKind::Radio
                            } else {
                                FieldKind::Checkbox { multiple: false }
                            },
                            // Group label: legend/label-for handled
                            // at capture; per-option labels carry
                            // the meaning today.
                            label: None,
                            required: is_required(attrs),
                            disabled,
                            read_only: false,
                            prefilled: None,
                            options: vec![FieldOption {
                                value,
                                label: option_label,
                                selected: has_attr(attrs, "checked"),
                                disabled,
                                required: is_required(attrs),
                                group: None,
                            }],
                            accept: None,
                            max_length: None,
                            min_length: None,
                            pattern: None,
                            min: None,
                            max: None,
                            step: None,
                        };
                        push_field(&mut fields, field)?;
                    }
                    "file" => {
                        let Some(name) = name else {
                            if is_required(attrs) {
                                return Err(WriteError::UnsupportedControl {
                                    action,
                                    name: String::new(),
                                    control_type: input_type,
                                });
                            }
                            skipped_controls += 1;
                            continue;
                        };
                        if !multipart {
                            return Err(WriteError::Drift {
                                action,
                                detail: format!(
                                    "file field {name:?} in a non-multipart form; capture required"
                                ),
                            });
                        }
                        push_field(
                            &mut fields,
                            base_field(
                                attrs,
                                name,
                                FieldKind::File {
                                    multiple: has_attr(attrs, "multiple"),
                                },
                                wrapping_label,
                                &labels,
                                disabled,
                            ),
                        )?;
                    }
                    _ => {
                        // Text-like (unknown types are text in
                        // browsers), served type kept verbatim.
                        let Some(name) = name else {
                            if is_required(attrs) {
                                return Err(WriteError::UnsupportedControl {
                                    action,
                                    name: String::new(),
                                    control_type: input_type,
                                });
                            }
                            skipped_controls += 1;
                            continue;
                        };
                        let mut field = base_field(
                            attrs,
                            name,
                            FieldKind::Text { input_type },
                            wrapping_label,
                            &labels,
                            disabled,
                        );
                        field.prefilled = attr(attrs, "value").map(str::to_string);
                        push_field(&mut fields, field)?;
                    }
                }
            }
            RawControl::TextArea {
                attrs,
                text,
                wrapping_label,
                fieldset_disabled,
            } => {
                let Some(name) = attr(attrs, "name").filter(|n| !n.trim().is_empty()) else {
                    if is_required(attrs) {
                        return Err(WriteError::UnsupportedControl {
                            action,
                            name: String::new(),
                            control_type: "textarea".to_string(),
                        });
                    }
                    skipped_controls += 1;
                    continue;
                };
                let disabled = *fieldset_disabled || has_attr(attrs, "disabled");
                let mut field = base_field(
                    attrs,
                    name,
                    FieldKind::TextArea,
                    wrapping_label,
                    &labels,
                    disabled,
                );
                field.prefilled = Some(text.clone());
                push_field(&mut fields, field)?;
            }
            RawControl::Select {
                attrs,
                options,
                wrapping_label,
                fieldset_disabled,
            } => {
                let Some(name) = attr(attrs, "name").filter(|n| !n.trim().is_empty()) else {
                    if is_required(attrs) {
                        return Err(WriteError::UnsupportedControl {
                            action,
                            name: String::new(),
                            control_type: "select".to_string(),
                        });
                    }
                    skipped_controls += 1;
                    continue;
                };
                if options.len() > MAX_OPTIONS_PER_FIELD {
                    return Err(WriteError::Drift {
                        action,
                        detail: format!("field {name:?} serves too many options"),
                    });
                }
                let disabled = *fieldset_disabled || has_attr(attrs, "disabled");
                let mut field = base_field(
                    attrs,
                    name,
                    FieldKind::Select {
                        multiple: has_attr(attrs, "multiple"),
                    },
                    wrapping_label,
                    &labels,
                    disabled,
                );
                field.options = options.clone();
                push_field(&mut fields, field)?;
            }
            RawControl::Button {
                attrs,
                text,
                fieldset_disabled,
            } => {
                let button_type = attr(attrs, "type")
                    .unwrap_or("submit")
                    .trim()
                    .to_ascii_lowercase();
                if button_type == "submit" && !fieldset_disabled && !has_attr(attrs, "disabled") {
                    if has_submit_override(attrs) {
                        return Err(submit_override_error(action));
                    }
                    submit_buttons.push(SubmitButton {
                        name: attr(attrs, "name")
                            .filter(|n| !n.trim().is_empty())
                            .map(str::to_string),
                        value: attr(attrs, "value").unwrap_or_default().to_string(),
                        label: collapse(text),
                    });
                } else {
                    skipped_controls += 1;
                }
            }
        }
    }

    if fields.len() > MAX_WRITE_FIELDS
        || hidden_fields.len() > MAX_WRITE_FIELDS
        || submit_buttons.len() > MAX_WRITE_FIELDS
    {
        return Err(WriteError::Drift {
            action,
            detail: "form serves too many fields".to_string(),
        });
    }
    // Hidden values travel verbatim; cap their total at discovery
    // instead of building an over-cap body at prepare time.
    let hidden_bytes = hidden_fields.iter().fold(0usize, |total, (name, value)| {
        total.saturating_add(name.len()).saturating_add(value.len())
    });
    if hidden_bytes > MAX_WRITE_BODY_BYTES {
        return Err(WriteError::Drift {
            action,
            detail: "form serves too much hidden data".to_string(),
        });
    }
    for field in &fields {
        if field.options.len() > MAX_OPTIONS_PER_FIELD {
            return Err(WriteError::Drift {
                action,
                detail: format!("field {:?} serves too many options", field.name),
            });
        }
        // A required field the student cannot identify is not
        // submittable: loud, capture fixes the label shape.
        // Radio/checkbox groups carry per-option labels instead.
        if field.required
            && !field.disabled
            && field.label.is_none()
            && !matches!(field.kind, FieldKind::Radio | FieldKind::Checkbox { .. })
        {
            return Err(WriteError::UnlabelledRequiredField {
                action,
                name: field.name.clone(),
            });
        }
        if field.required
            && !field.disabled
            && matches!(field.kind, FieldKind::Select { .. } | FieldKind::Radio)
            && field.options.iter().all(|option| option.disabled)
        {
            return Err(WriteError::Drift {
                action,
                detail: format!(
                    "required field {:?} serves no selectable option",
                    field.name
                ),
            });
        }
    }

    // No enabled submit control: the served shape is not a
    // submittable form yet (e.g. a first-step selector page like
    // half-captured Feedback, or every button disabled).
    // Inventing an implicit submission would send a POST the
    // page never offered; loud instead.
    if submit_buttons.is_empty() {
        return Err(WriteError::Drift {
            action,
            detail: "form serves no enabled submit control; capture required".to_string(),
        });
    }

    let discovered = DiscoveredForm {
        action_url,
        page_url: page_url.to_string(),
        multipart,
        form_id: form.id.clone(),
        form_name: form.name.clone(),
        fields,
        hidden_fields,
        submit_buttons,
        skipped_controls,
        marker: PhantomData,
    };
    A::validate_form(&discovered)?;
    Ok(discovered)
}

/// `formaction`/`formmethod`/`formenctype` on the clicked submit
/// control override the form's own target/method/encoding in a
/// browser. The seam models only the form's, so an enabled submit
/// control carrying an override is loud drift — posting to the
/// form action anyway could send the payload somewhere the
/// served page never pointed this button (or miss where it did).
fn has_submit_override(attrs: &Attrs) -> bool {
    ["formaction", "formmethod", "formenctype"]
        .iter()
        .any(|key| has_attr(attrs, key))
}

fn submit_override_error(action: &'static str) -> WriteError {
    WriteError::Drift {
        action,
        detail: "a submit control overrides the form action/method/enctype                  (formaction/formmethod/formenctype); capture required"
            .to_string(),
    }
}

fn is_required(attrs: &Attrs) -> bool {
    has_attr(attrs, "required")
        || attr(attrs, "aria-required").is_some_and(|v| v.eq_ignore_ascii_case("true"))
}

/// Served label for a control: `<label for=id>` first, then a
/// wrapping `<label>`, then `aria-label`, then placeholder.
fn control_label(
    attrs: &Attrs,
    wrapping_label: &Option<String>,
    labels: &[(String, String)],
) -> Option<String> {
    if let Some(id) = attr(attrs, "id")
        && let Some((_, text)) = labels.iter().find(|(for_id, _)| for_id == id)
        && !text.is_empty()
    {
        return Some(text.clone());
    }
    if let Some(text) = wrapping_label
        && !text.is_empty()
    {
        return Some(text.clone());
    }
    for key in ["aria-label", "placeholder"] {
        if let Some(text) = attr(attrs, key) {
            let text = collapse(text);
            if !text.is_empty() {
                return Some(text);
            }
        }
    }
    None
}

fn base_field(
    attrs: &Attrs,
    name: &str,
    kind: FieldKind,
    wrapping_label: &Option<String>,
    labels: &[(String, String)],
    disabled: bool,
) -> WriteField {
    WriteField {
        name: name.to_string(),
        kind,
        label: control_label(attrs, wrapping_label, labels),
        required: is_required(attrs),
        disabled,
        read_only: has_attr(attrs, "readonly"),
        prefilled: None,
        options: Vec::new(),
        accept: attr(attrs, "accept").map(str::to_string),
        max_length: attr(attrs, "maxlength").and_then(|v| v.parse().ok()),
        min_length: attr(attrs, "minlength").and_then(|v| v.parse().ok()),
        pattern: attr(attrs, "pattern").map(str::to_string),
        min: attr(attrs, "min").map(str::to_string),
        max: attr(attrs, "max").map(str::to_string),
        step: attr(attrs, "step").map(str::to_string),
    }
}

type OpenSelect = Option<(Attrs, Vec<FieldOption>, Option<String>, bool)>;
type OpenOption = Option<(Attrs, String, Option<(String, bool)>)>;
type OpenTextArea = Option<(Attrs, String, Option<String>, bool)>;
type OpenButton = Option<(Attrs, String, bool)>;
type Orphans = Vec<(String, RawControl)>;

/// One `<option>`: the `label` attribute wins over its text as
/// the shown label (the value still defaults to the text), and a
/// disabled `<optgroup>` disables every option inside it.
fn make_option(attrs: &Attrs, text: &str, group: Option<(String, bool)>) -> FieldOption {
    let text_label = collapse(text);
    let label = attr(attrs, "label")
        .map(collapse)
        .filter(|label| !label.is_empty())
        .unwrap_or_else(|| text_label.clone());
    let (group_label, group_disabled) = match group {
        Some((label, disabled)) => (Some(label), disabled),
        None => (None, false),
    };
    FieldOption {
        value: attr(attrs, "value")
            .map(str::to_string)
            .unwrap_or(text_label),
        label,
        selected: has_attr(attrs, "selected"),
        disabled: has_attr(attrs, "disabled") || group_disabled,
        required: false,
        group: group_label,
    }
}

/// Place a control: in the open form, or — when it carries a
/// `form="id"` association naming a different (or no open) form —
/// as an orphan to attach to that form, as browsers submit it.
/// Dropping an associated required control would submit without it.
fn push_control(current: &mut Option<RawForm>, orphans: &mut Orphans, control: RawControl) {
    let form_attr = match &control {
        RawControl::Input { attrs, .. }
        | RawControl::TextArea { attrs, .. }
        | RawControl::Select { attrs, .. }
        | RawControl::Button { attrs, .. } => attr(attrs, "form")
            .filter(|id| !id.trim().is_empty())
            .map(str::to_string),
    };
    match (current.as_mut(), form_attr) {
        (Some(form), None) => form.controls.push(control),
        (Some(form), Some(id)) if form.id.as_deref() == Some(id.as_str()) => {
            form.controls.push(control);
        }
        (_, Some(id)) => orphans.push((id, control)),
        (None, None) => {}
    }
}

fn finish_option(open_select: &mut OpenSelect, open_option: &mut OpenOption) {
    if let Some((attrs, text, group)) = open_option.take()
        && let Some((_, options, _, _)) = open_select.as_mut()
    {
        options.push(make_option(&attrs, &text, group));
    }
}

fn finish_select(
    current: &mut Option<RawForm>,
    orphans: &mut Orphans,
    open_select: &mut OpenSelect,
    open_option: &mut OpenOption,
    open_group: &mut Option<(String, bool)>,
) {
    finish_option(open_select, open_option);
    *open_group = None;
    if let Some((attrs, options, wrapping_label, fieldset_disabled)) = open_select.take() {
        push_control(
            current,
            orphans,
            RawControl::Select {
                attrs,
                options,
                wrapping_label,
                fieldset_disabled,
            },
        );
    }
}

/// Close every still-open control into the form. An unclosed
/// `<select>`/`<textarea>`/`<button>` at `</form>` or EOF is a
/// real control a browser submits; dropping it would submit the
/// form without a field the student never saw.
fn flush_open_controls(
    current: &mut Option<RawForm>,
    orphans: &mut Orphans,
    open_select: &mut OpenSelect,
    open_option: &mut OpenOption,
    open_group: &mut Option<(String, bool)>,
    open_textarea: &mut OpenTextArea,
    open_button: &mut OpenButton,
) {
    finish_select(current, orphans, open_select, open_option, open_group);
    if let Some((attrs, text, wrapping_label, fieldset_disabled)) = open_textarea.take() {
        push_control(
            current,
            orphans,
            RawControl::TextArea {
                attrs,
                text,
                wrapping_label,
                fieldset_disabled,
            },
        );
    }
    if let Some((attrs, text, fieldset_disabled)) = open_button.take() {
        push_control(
            current,
            orphans,
            RawControl::Button {
                attrs,
                text,
                fieldset_disabled,
            },
        );
    }
}

/// Linear scan into raw forms + page-wide `label for=` pairs.
/// Script/style bodies are already skipped by [`scan`].
fn scan_forms(html: &str) -> (Vec<RawForm>, Vec<(String, String)>) {
    let events = scan(html);
    let mut forms: Vec<RawForm> = Vec::new();
    let mut labels: Vec<(String, String)> = Vec::new();
    let mut current: Option<RawForm> = None;
    let mut orphans: Orphans = Vec::new();
    // Wrapping-label stack: (for_id, text-so-far, control counts
    // in the open form / orphans when the label opened; controls
    // seen inside are patched on label close by position).
    let mut label_stack: Vec<(Option<String>, String, usize, usize)> = Vec::new();
    let mut fieldset_stack: Vec<bool> = Vec::new();
    // Open select/option/textarea/button text capture.
    let mut open_select: OpenSelect = None;
    let mut open_option: OpenOption = None;
    let mut open_group: Option<(String, bool)> = None;
    let mut open_textarea: OpenTextArea = None;
    let mut open_button: OpenButton = None;

    fn wrapping(label_stack: &[(Option<String>, String, usize, usize)]) -> Option<String> {
        label_stack
            .last()
            .map(|(_, text, _, _)| collapse(text))
            .filter(|text| !text.is_empty())
    }

    for event in &events {
        match event {
            Event::StartTag { name, attrs, .. } => match name.as_str() {
                "form" => {
                    // A nested <form> start tag is ignored by
                    // browsers: its controls belong to the outer
                    // form. Splitting it out could turn an outer
                    // GET form's controls into a submittable POST.
                    if current.is_none() {
                        current = Some(RawForm {
                            action: attr(attrs, "action").map(str::to_string),
                            method: attr(attrs, "method").map(str::to_string),
                            enctype: attr(attrs, "enctype").map(str::to_string),
                            id: attr(attrs, "id").map(str::to_string),
                            name: attr(attrs, "name").map(str::to_string),
                            controls: Vec::new(),
                        });
                    }
                }
                "label" => {
                    let control_count = current.as_ref().map_or(0, |f| f.controls.len());
                    label_stack.push((
                        attr(attrs, "for").map(str::to_string),
                        String::new(),
                        control_count,
                        orphans.len(),
                    ));
                }
                "fieldset" => {
                    fieldset_stack.push(has_attr(attrs, "disabled"));
                }
                "input" => {
                    push_control(
                        &mut current,
                        &mut orphans,
                        RawControl::Input {
                            attrs: attrs.clone(),
                            wrapping_label: wrapping(&label_stack),
                            fieldset_disabled: fieldset_stack.iter().any(|disabled| *disabled),
                        },
                    );
                }
                "select" => {
                    // A second <select> while one is open closes
                    // the first in a browser; never overwrite it.
                    flush_open_controls(
                        &mut current,
                        &mut orphans,
                        &mut open_select,
                        &mut open_option,
                        &mut open_group,
                        &mut open_textarea,
                        &mut open_button,
                    );
                    open_select = Some((
                        attrs.clone(),
                        Vec::new(),
                        wrapping(&label_stack),
                        fieldset_stack.iter().any(|disabled| *disabled),
                    ));
                }
                "optgroup" => {
                    finish_option(&mut open_select, &mut open_option);
                    open_group = Some((
                        attr(attrs, "label").map(collapse).unwrap_or_default(),
                        has_attr(attrs, "disabled"),
                    ));
                }
                "option" => {
                    finish_option(&mut open_select, &mut open_option);
                    open_option = Some((attrs.clone(), String::new(), open_group.clone()));
                }
                "textarea" => {
                    flush_open_controls(
                        &mut current,
                        &mut orphans,
                        &mut open_select,
                        &mut open_option,
                        &mut open_group,
                        &mut open_textarea,
                        &mut open_button,
                    );
                    open_textarea = Some((
                        attrs.clone(),
                        String::new(),
                        wrapping(&label_stack),
                        fieldset_stack.iter().any(|disabled| *disabled),
                    ));
                }
                "button" => {
                    flush_open_controls(
                        &mut current,
                        &mut orphans,
                        &mut open_select,
                        &mut open_option,
                        &mut open_group,
                        &mut open_textarea,
                        &mut open_button,
                    );
                    open_button = Some((
                        attrs.clone(),
                        String::new(),
                        fieldset_stack.iter().any(|disabled| *disabled),
                    ));
                }
                _ => {}
            },
            Event::EndTag { name } => match name.as_str() {
                "form" => {
                    flush_open_controls(
                        &mut current,
                        &mut orphans,
                        &mut open_select,
                        &mut open_option,
                        &mut open_group,
                        &mut open_textarea,
                        &mut open_button,
                    );
                    if let Some(form) = current.take() {
                        forms.push(form);
                    }
                    // Unclosed label/fieldset state must not leak
                    // into the next form on the page.
                    label_stack.clear();
                    fieldset_stack.clear();
                }
                "label" => {
                    if let Some((for_id, text, control_count, orphan_count)) = label_stack.pop() {
                        let text = collapse(&text);
                        if let Some(for_id) = for_id
                            && !text.is_empty()
                        {
                            labels.push((for_id, text.clone()));
                        }
                        // Controls inside the label get its full
                        // text (the option label usually follows
                        // the input, so it is only complete now).
                        if !text.is_empty() {
                            let patch = |control: &mut RawControl| match control {
                                RawControl::Input { wrapping_label, .. }
                                | RawControl::TextArea { wrapping_label, .. }
                                | RawControl::Select { wrapping_label, .. } => {
                                    if wrapping_label.is_none() {
                                        *wrapping_label = Some(text.clone());
                                    }
                                }
                                RawControl::Button { .. } => {}
                            };
                            if let Some(form) = current.as_mut() {
                                for control in form.controls.iter_mut().skip(control_count) {
                                    patch(control);
                                }
                            }
                            for (_, control) in orphans.iter_mut().skip(orphan_count) {
                                patch(control);
                            }
                        }
                    }
                }
                "fieldset" => {
                    fieldset_stack.pop();
                }
                "option" => finish_option(&mut open_select, &mut open_option),
                "optgroup" => {
                    finish_option(&mut open_select, &mut open_option);
                    open_group = None;
                }
                "select" => finish_select(
                    &mut current,
                    &mut orphans,
                    &mut open_select,
                    &mut open_option,
                    &mut open_group,
                ),
                "textarea" => {
                    if let Some((attrs, text, wrapping_label, fieldset_disabled)) =
                        open_textarea.take()
                    {
                        push_control(
                            &mut current,
                            &mut orphans,
                            RawControl::TextArea {
                                attrs,
                                text,
                                wrapping_label,
                                fieldset_disabled,
                            },
                        );
                    }
                }
                "button" => {
                    if let Some((attrs, text, fieldset_disabled)) = open_button.take() {
                        push_control(
                            &mut current,
                            &mut orphans,
                            RawControl::Button {
                                attrs,
                                text,
                                fieldset_disabled,
                            },
                        );
                    }
                }
                _ => {}
            },
            Event::Text(text) => {
                // Option/textarea/button text is the control's
                // own content, not its wrapping label: including
                // it would label a select with all its options.
                if open_select.is_none()
                    && open_textarea.is_none()
                    && open_button.is_none()
                    && let Some((_, label_text, _, _)) = label_stack.last_mut()
                {
                    label_text.push_str(text);
                    label_text.push(' ');
                }
                if let Some((_, option_text, _)) = open_option.as_mut() {
                    option_text.push_str(text);
                }
                if let Some((_, area_text, _, _)) = open_textarea.as_mut() {
                    area_text.push_str(text);
                }
                if let Some((_, button_text, _)) = open_button.as_mut() {
                    button_text.push_str(text);
                }
            }
        }
    }
    flush_open_controls(
        &mut current,
        &mut orphans,
        &mut open_select,
        &mut open_option,
        &mut open_group,
        &mut open_textarea,
        &mut open_button,
    );
    if let Some(form) = current.take() {
        forms.push(form);
    }
    // Attach form="id" controls to the form they name (first
    // match, as browsers resolve duplicate ids).
    for (form_id, control) in orphans {
        if let Some(form) = forms
            .iter_mut()
            .find(|form| form.id.as_deref() == Some(form_id.as_str()))
        {
            form.controls.push(control);
        }
    }
    (forms, labels)
}

// ---- prepare: validate + freeze the exact payload -------------------

/// One payload part, in served field order.
enum Part {
    Text {
        name: String,
        value: String,
    },
    File {
        name: String,
        file_name: String,
        content_type: String,
        bytes: Vec<u8>,
    },
    /// Browser semantics for an unchosen optional file input in a
    /// multipart form: an empty file part.
    EmptyFile {
        name: String,
    },
}

impl<A: WriteActionKind> DiscoveredForm<A> {
    /// Validate the draft against the served form and freeze the
    /// exact request behind a confirmation summary. Demo mode is
    /// refused before anything else; nothing is sent here.
    pub fn prepare(
        &self,
        draft: Draft<A>,
        mode: WriteMode,
        now_unix: u64,
    ) -> Result<Confirmation<A>, WriteError> {
        let action = A::DESCRIPTOR.menu_label;
        if mode == WriteMode::Demo {
            return Err(WriteError::DemoDisabled { action });
        }
        if A::DESCRIPTOR.is_payment_excluded() {
            return Err(WriteError::Drift {
                action,
                detail: "descriptor is a payment label; refused".to_string(),
            });
        }
        // Draft must name only served, submittable fields. Hidden
        // fields are submitted verbatim as served and can never
        // be overridden from a draft.
        for (name, _) in &draft.values {
            match self.field(name) {
                None => {
                    return Err(WriteError::UnknownField {
                        action,
                        name: name.clone(),
                    });
                }
                Some(field) if field.disabled => {
                    return Err(WriteError::ConstraintViolated {
                        action,
                        label: field.display_label().to_string(),
                        constraint: "field is disabled as served".to_string(),
                    });
                }
                Some(_) => {}
            }
        }
        A::validate_values(self, &draft.values)?;

        let mut parts: Vec<Part> = Vec::new();
        for (name, value) in &self.hidden_fields {
            parts.push(Part::Text {
                name: name.clone(),
                value: value.clone(),
            });
        }
        let mut entries: Vec<SummaryEntry> = Vec::new();
        let mut total_file_bytes = 0usize;
        for field in &self.fields {
            if field.disabled {
                continue; // browsers never submit disabled fields
            }
            let value = draft
                .values
                .iter()
                .find(|(name, _)| name == &field.name)
                .map(|(_, value)| value);
            let (field_parts, display) =
                build_field_parts::<A>(field, value, &mut total_file_bytes)?;
            parts.extend(field_parts);
            entries.push(SummaryEntry {
                field_name: field.name.clone(),
                label: field.display_label().to_string(),
                display,
            });
        }

        // Submit button: exactly the clicked one, as a browser
        // sends it. More than one served button (named or not) =
        // the draft must say which named one was tapped; guessing
        // the only named one could send e.g. Delete's value when
        // an unnamed Save was tapped. Two buttons sharing one
        // name with different values cannot be told apart by
        // name at all: loud, never first-match.
        let chosen_button: Option<&SubmitButton> = match &draft.submit_button {
            Some(name) => {
                let matches: Vec<&SubmitButton> = self
                    .submit_buttons
                    .iter()
                    .filter(|button| button.name.as_deref() == Some(name.as_str()))
                    .collect();
                match matches.as_slice() {
                    [] => {
                        return Err(WriteError::UnknownSubmitButton {
                            action,
                            name: name.clone(),
                        });
                    }
                    [only] => Some(*only),
                    many => {
                        return Err(WriteError::SubmitButtonChoiceRequired {
                            action,
                            count: many.len(),
                        });
                    }
                }
            }
            None => match self.submit_buttons.as_slice() {
                [] => None,
                [only] => Some(only),
                many => {
                    return Err(WriteError::SubmitButtonChoiceRequired {
                        action,
                        count: many.len(),
                    });
                }
            },
        };
        if let Some(button) = chosen_button
            && let Some(name) = &button.name
        {
            parts.push(Part::Text {
                name: name.clone(),
                value: button.value.clone(),
            });
        }

        let request = build_request(self, parts)?;
        Ok(Confirmation {
            summary: ConfirmationSummary {
                action_label: action,
                entries,
                hidden_field_count: self.hidden_fields.len(),
                submit_button_label: chosen_button.map(|button| button.label.clone()),
            },
            request,
            prepared_at_unix: now_unix,
            marker: PhantomData,
        })
    }
}

fn build_request<A: WriteActionKind>(
    form: &DiscoveredForm<A>,
    parts: Vec<Part>,
) -> Result<Request, WriteError> {
    let action = A::DESCRIPTOR.menu_label;
    let mut request = if form.multipart {
        // A part name carrying a quote/control cannot be written
        // into Content-Disposition as served; stripping characters
        // would silently send a different field name than the
        // summary showed. Loud instead.
        let bad_name = parts.iter().any(|part| {
            let name = match part {
                Part::Text { name, .. } | Part::File { name, .. } | Part::EmptyFile { name } => {
                    name
                }
            };
            name.chars().any(|c| c.is_control() || c == '"')
        });
        if bad_name {
            return Err(WriteError::Drift {
                action,
                detail: "a field name cannot be represented in a multipart body; \
                         capture required"
                    .to_string(),
            });
        }
        let boundary = pick_boundary(&parts);
        let mut body: Vec<u8> = Vec::new();
        for part in &parts {
            body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
            match part {
                Part::Text { name, value } => {
                    body.extend_from_slice(
                        format!(
                            "Content-Disposition: form-data; name=\"{}\"\r\n\r\n",
                            disposition_escape(name)
                        )
                        .as_bytes(),
                    );
                    body.extend_from_slice(value.as_bytes());
                }
                Part::File {
                    name,
                    file_name,
                    content_type,
                    bytes,
                } => {
                    body.extend_from_slice(
                        format!(
                            "Content-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\nContent-Type: {}\r\n\r\n",
                            disposition_escape(name),
                            disposition_escape(file_name),
                            content_type
                        )
                        .as_bytes(),
                    );
                    body.extend_from_slice(bytes);
                }
                Part::EmptyFile { name } => {
                    body.extend_from_slice(
                        format!(
                            "Content-Disposition: form-data; name=\"{}\"; filename=\"\"\r\nContent-Type: application/octet-stream\r\n\r\n",
                            disposition_escape(name)
                        )
                        .as_bytes(),
                    );
                }
            }
            body.extend_from_slice(b"\r\n");
        }
        body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
        Request {
            method: Method::Post,
            url: form.action_url.clone(),
            headers: vec![(
                "Content-Type".to_string(),
                format!("multipart/form-data; boundary={boundary}"),
            )],
            body,
            retry: false,
        }
    } else {
        // File parts cannot exist here (discovery refuses file
        // fields in non-multipart forms); if one ever did, refuse
        // loudly rather than silently sending an empty value.
        let mut pairs: Vec<(String, String)> = Vec::with_capacity(parts.len());
        for part in parts {
            match part {
                Part::Text { name, value } => pairs.push((name, value)),
                Part::File { .. } | Part::EmptyFile { .. } => {
                    return Err(WriteError::Drift {
                        action,
                        detail: "file part in a non-multipart form; capture required".to_string(),
                    });
                }
            }
        }
        let refs: Vec<(&str, &str)> = pairs
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        Request::form(form.action_url.clone(), &refs)
    };
    if request.body.len() > MAX_WRITE_BODY_BYTES {
        return Err(WriteError::Drift {
            action,
            detail: "submission body over the app cap; nothing sent".to_string(),
        });
    }
    request
        .headers
        .push(("Referer".to_string(), form.page_url.clone()));
    Ok(request)
}

/// Deterministic boundary that does not occur in any part.
fn pick_boundary(parts: &[Part]) -> String {
    // The boundary must not occur anywhere in the body it
    // delimits — part names and file names included, not just
    // values/file bytes. Candidates stay bounded (RFC 2046 caps
    // a boundary at 70 chars): a crafted file full of the base
    // string plus a long run of one repeated character must not
    // push the candidate past the cap.
    for attempt in 0u32.. {
        let candidate = if attempt == 0 {
            "----mitaoe-mate-write-boundary".to_string()
        } else {
            format!("----mitaoe-mate-write-boundary-{attempt}")
        };
        let needle = candidate.as_bytes();
        let collides = parts.iter().any(|part| match part {
            Part::Text { name, value } => {
                contains_bytes(name.as_bytes(), needle) || contains_bytes(value.as_bytes(), needle)
            }
            Part::File {
                name,
                file_name,
                bytes,
                ..
            } => {
                contains_bytes(name.as_bytes(), needle)
                    || contains_bytes(file_name.as_bytes(), needle)
                    || contains_bytes(bytes, needle)
            }
            Part::EmptyFile { name } => contains_bytes(name.as_bytes(), needle),
        });
        if !collides {
            return candidate;
        }
    }
    unreachable!("boundary attempts are unbounded")
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

fn disposition_escape(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_control() && *c != '"')
        .collect()
}

/// The served option for a chosen value, preferring an enabled
/// one when a value is served twice (disabled + enabled): the
/// student can only have picked the enabled row, and its label
/// is the one the summary must show.
fn find_option<'a>(field: &'a WriteField, value: &str) -> Option<&'a FieldOption> {
    field
        .options
        .iter()
        .find(|option| option.value == value && !option.disabled)
        .or_else(|| field.options.iter().find(|option| option.value == value))
}

/// Validate one field's draft value (or served default) and
/// produce its payload parts + confirmation display. Every
/// mismatch is loud; nothing is coerced silently.
fn build_field_parts<A: WriteActionKind>(
    field: &WriteField,
    value: Option<&FieldValue>,
    total_file_bytes: &mut usize,
) -> Result<(Vec<Part>, String), WriteError> {
    let action = A::DESCRIPTOR.menu_label;
    let label = field.display_label().to_string();
    let missing = || WriteError::MissingRequired {
        action,
        label: label.clone(),
    };
    let wrong_kind = || WriteError::WrongValueKind {
        action,
        label: label.clone(),
    };

    match &field.kind {
        FieldKind::Text { .. } | FieldKind::TextArea => {
            let text = match value {
                Some(FieldValue::Text(text)) => text.clone(),
                Some(_) => return Err(wrong_kind()),
                None => field.prefilled.clone().unwrap_or_default(),
            };
            // Read-only means the served value (empty when none
            // was served) is the only submittable one.
            if field.read_only && text != field.prefilled.clone().unwrap_or_default() {
                return Err(WriteError::ConstraintViolated {
                    action,
                    label,
                    constraint: "field is read-only as served".to_string(),
                });
            }
            // A served pattern this build cannot evaluate refuses
            // any non-empty effective value — including a served
            // prefill the draft merely omitted. (Pattern applies
            // to text inputs; browsers ignore it elsewhere, and
            // an empty value is pattern-valid.)
            if matches!(field.kind, FieldKind::Text { .. })
                && field.pattern.is_some()
                && !text.is_empty()
            {
                return Err(WriteError::UnsupportedConstraint { action, label });
            }
            if field.required && text.is_empty() {
                return Err(missing());
            }
            if text.len() > MAX_TEXT_VALUE_BYTES {
                return Err(WriteError::ConstraintViolated {
                    action,
                    label,
                    constraint: "value over the app size cap".to_string(),
                });
            }
            let chars = text.chars().count();
            if let Some(max) = field.max_length
                && chars > max
            {
                return Err(WriteError::ConstraintViolated {
                    action,
                    label,
                    constraint: format!("served maxlength is {max}"),
                });
            }
            if let Some(min) = field.min_length
                && !text.is_empty()
                && chars < min
            {
                return Err(WriteError::ConstraintViolated {
                    action,
                    label,
                    constraint: format!("served minlength is {min}"),
                });
            }
            if let FieldKind::Text { input_type } = &field.kind
                && !text.is_empty()
            {
                validate_text_format::<A>(field, input_type, &text, &label)?;
            }
            Ok((
                vec![Part::Text {
                    name: field.name.clone(),
                    value: text.clone(),
                }],
                text,
            ))
        }
        FieldKind::Select { multiple: false } | FieldKind::Radio => {
            let chosen: Option<String> = match value {
                Some(FieldValue::Choice(choice)) => Some(choice.clone()),
                Some(_) => return Err(wrong_kind()),
                None => field
                    .options
                    .iter()
                    .find(|option| option.selected)
                    .map(|option| option.value.clone()),
            };
            let Some(chosen) = chosen else {
                if field.required {
                    return Err(missing());
                }
                // Optional, nothing selected as served: a browser
                // submits the first selectable option for select
                // (a disabled first option is not selectable),
                // nothing for radio.
                if matches!(field.kind, FieldKind::Select { .. })
                    && let Some(first) = field.options.iter().find(|option| !option.disabled)
                {
                    return Ok((
                        vec![Part::Text {
                            name: field.name.clone(),
                            value: first.value.clone(),
                        }],
                        first.label.clone(),
                    ));
                }
                return Ok((Vec::new(), String::new()));
            };
            let option =
                find_option(field, &chosen).ok_or_else(|| WriteError::ChoiceNotServed {
                    action,
                    label: label.clone(),
                })?;
            if option.disabled {
                return Err(WriteError::ChoiceNotServed { action, label });
            }
            if field.required && chosen.is_empty() {
                return Err(missing());
            }
            Ok((
                vec![Part::Text {
                    name: field.name.clone(),
                    value: chosen,
                }],
                option.label.clone(),
            ))
        }
        FieldKind::Select { multiple: true } | FieldKind::Checkbox { multiple: true } => {
            let chosen: Vec<String> = match value {
                Some(FieldValue::Choices(choices)) => choices.clone(),
                Some(FieldValue::Choice(choice)) => vec![choice.clone()],
                Some(_) => return Err(wrong_kind()),
                None => field
                    .options
                    .iter()
                    .filter(|option| option.selected)
                    .map(|option| option.value.clone())
                    .collect(),
            };
            // Required means at least one real choice: a lone
            // empty placeholder value does not satisfy it (the
            // single-choice branch already refused that).
            if field.required && chosen.iter().all(|choice| choice.is_empty()) {
                return Err(missing());
            }
            // Checkbox required is per-control in HTML: every
            // enabled required checkbox must itself be checked.
            // The merged group flag alone would let one ticked box
            // satisfy a second required declaration.
            if matches!(field.kind, FieldKind::Checkbox { .. })
                && field.options.iter().any(|option| {
                    option.required && !option.disabled && !chosen.contains(&option.value)
                })
            {
                return Err(missing());
            }
            // A draft naming the same value twice would send the
            // field twice for one ticked box: refuse, never
            // silently dedupe. (Served selected defaults are the
            // ERP's own shape and travel as served.)
            if value.is_some() {
                let mut seen: Vec<&str> = Vec::with_capacity(chosen.len());
                for choice in &chosen {
                    if seen.contains(&choice.as_str()) {
                        return Err(WriteError::ConstraintViolated {
                            action,
                            label: label.clone(),
                            constraint: "the same choice was selected twice".to_string(),
                        });
                    }
                    seen.push(choice.as_str());
                }
            }
            let mut parts = Vec::new();
            let mut displays = Vec::new();
            for choice in &chosen {
                let option =
                    find_option(field, choice).ok_or_else(|| WriteError::ChoiceNotServed {
                        action,
                        label: label.clone(),
                    })?;
                if option.disabled {
                    return Err(WriteError::ChoiceNotServed { action, label });
                }
                parts.push(Part::Text {
                    name: field.name.clone(),
                    value: choice.clone(),
                });
                displays.push(option.label.clone());
            }
            Ok((parts, displays.join(", ")))
        }
        FieldKind::Checkbox { multiple: false } => {
            let checked = match value {
                Some(FieldValue::Checked(checked)) => *checked,
                Some(FieldValue::Choice(choice)) => {
                    // Accept the served (enabled) option value as
                    // "checked"; a disabled option cannot be ticked.
                    match find_option(field, choice) {
                        Some(option) if !option.disabled => true,
                        _ => {
                            return Err(WriteError::ChoiceNotServed {
                                action,
                                label: label.clone(),
                            });
                        }
                    }
                }
                Some(_) => return Err(wrong_kind()),
                None => field.options.iter().any(|option| option.selected),
            };
            if field.required && !checked {
                return Err(missing());
            }
            let option = field.options.first();
            let display = option.map_or_else(
                || checked.to_string(),
                |option| {
                    if checked {
                        option.label.clone()
                    } else {
                        format!("{}: not checked", option.label)
                    }
                },
            );
            let parts = if checked {
                vec![Part::Text {
                    name: field.name.clone(),
                    value: option.map_or_else(|| "on".to_string(), |o| o.value.clone()),
                }]
            } else {
                Vec::new()
            };
            Ok((parts, display))
        }
        FieldKind::File { multiple } => {
            let files: Vec<&UploadFile> = match value {
                Some(FieldValue::File(file)) => vec![file],
                Some(FieldValue::Files(files)) => files.iter().collect(),
                Some(_) => return Err(wrong_kind()),
                None => Vec::new(),
            };
            if files.is_empty() {
                if field.required {
                    return Err(missing());
                }
                return Ok((
                    vec![Part::EmptyFile {
                        name: field.name.clone(),
                    }],
                    String::new(),
                ));
            }
            if !multiple && files.len() > 1 {
                return Err(WriteError::ConstraintViolated {
                    action,
                    label,
                    constraint: "field accepts one file as served".to_string(),
                });
            }
            if files.len() > MAX_FILES_PER_FIELD {
                return Err(WriteError::ConstraintViolated {
                    action,
                    label,
                    constraint: format!("at most {MAX_FILES_PER_FIELD} files per field (app cap)"),
                });
            }
            let mut parts = Vec::new();
            let mut displays = Vec::new();
            for file in files {
                let (part, display) = build_file_part::<A>(field, file, total_file_bytes)?;
                parts.push(part);
                displays.push(display);
            }
            Ok((parts, displays.join(", ")))
        }
    }
}

fn build_file_part<A: WriteActionKind>(
    field: &WriteField,
    file: &UploadFile,
    total_file_bytes: &mut usize,
) -> Result<(Part, String), WriteError> {
    let action = A::DESCRIPTOR.menu_label;
    let label = field.display_label().to_string();
    if file.bytes.is_empty() {
        return Err(WriteError::FileUnusable { action, label });
    }
    if file.bytes.len() > MAX_UPLOAD_FILE_BYTES {
        return Err(WriteError::FileTooLarge {
            action,
            label,
            bytes: file.bytes.len(),
            cap: MAX_UPLOAD_FILE_BYTES,
        });
    }
    *total_file_bytes = total_file_bytes.saturating_add(file.bytes.len());
    if *total_file_bytes > MAX_UPLOAD_TOTAL_BYTES {
        return Err(WriteError::FileTooLarge {
            action,
            label,
            bytes: *total_file_bytes,
            cap: MAX_UPLOAD_TOTAL_BYTES,
        });
    }
    let file_name =
        sanitise_file_name(&file.file_name).ok_or_else(|| WriteError::FileUnusable {
            action,
            label: label.clone(),
        })?;
    // Normalise "type/subtype; parameters" to the bare mime type
    // a browser sends for a picked file. A value that is not
    // exactly token/token (e.g. a bare "pdf") is not a mime type:
    // it must neither satisfy the served accept list nor travel
    // as a bogus Content-Type header.
    let normalised_mime = file
        .content_type
        .as_deref()
        .map(|mime| mime.split(';').next().unwrap_or_default().trim())
        .filter(|mime| {
            let token = |part: &str| {
                !part.is_empty()
                    && part
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '+' | '_'))
            };
            match mime.split_once('/') {
                Some((kind, subtype)) => token(kind) && token(subtype),
                None => false,
            }
        });
    if let Some(accept) = &field.accept
        && !accept_matches(accept, &file_name, normalised_mime)
    {
        return Err(WriteError::FileTypeNotAccepted {
            action,
            label,
            accept: accept.clone(),
        });
    }
    let content_type = normalised_mime
        .unwrap_or("application/octet-stream")
        .to_string();
    let display = format!("{file_name} ({} bytes)", file.bytes.len());
    Ok((
        Part::File {
            name: field.name.clone(),
            file_name,
            content_type,
            bytes: file.bytes.clone(),
        },
        display,
    ))
}

/// Basename only, no path, no quotes/control: the name that will
/// actually be sent is the name the summary shows.
fn sanitise_file_name(raw: &str) -> Option<String> {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or_default().trim();
    let cleaned: String = base
        .chars()
        .filter(|c| !c.is_control() && *c != '"')
        .collect();
    let cleaned = cleaned.trim().to_string();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        None
    } else {
        Some(cleaned)
    }
}

/// Served `accept` check: extension tokens match the file name,
/// mime tokens match the picked file's type (exact or `type/*`).
fn accept_matches(accept: &str, file_name: &str, content_type: Option<&str>) -> bool {
    let lower_name = file_name.to_ascii_lowercase();
    // A picked file's type may carry parameters; compare bare.
    let mime = content_type.map(|mime| {
        mime.split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
    });
    accept.split(',').map(str::trim).any(|token| {
        if token.is_empty() {
            return false;
        }
        if token == "*/*" || token == "*" {
            return true;
        }
        if let Some(extension) = token.strip_prefix('.') {
            // A bare "." token matches nothing a browser would.
            return !extension.is_empty()
                && lower_name.ends_with(&format!(".{}", extension.to_ascii_lowercase()));
        }
        let Some(mime) = &mime else {
            return false;
        };
        let token = token.to_ascii_lowercase();
        if let Some(prefix) = token.strip_suffix("/*") {
            mime.starts_with(&format!("{prefix}/"))
        } else {
            mime == &token
        }
    })
}

/// A real calendar date in `YYYY-MM-DD` shape, as (y, m, d).
fn parse_date(text: &str) -> Option<(u32, u32, u32)> {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes.get(4) != Some(&b'-') || bytes.get(7) != Some(&b'-') {
        return None;
    }
    let digits = |part: &str| -> Option<u32> {
        part.chars()
            .all(|c| c.is_ascii_digit())
            .then(|| part.parse().ok())
            .flatten()
    };
    let (year, month, day) = (
        digits(text.get(0..4)?)?,
        digits(text.get(5..7)?)?,
        digits(text.get(8..10)?)?,
    );
    if year == 0 || !(1..=12).contains(&month) {
        return None;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    (1..=days).contains(&day).then_some((year, month, day))
}

fn valid_time(text: &str) -> bool {
    let (main, fraction_ok) = match text.split_once('.') {
        Some((main, fraction)) => (
            main,
            !fraction.is_empty() && fraction.chars().all(|c| c.is_ascii_digit()),
        ),
        None => (text, true),
    };
    let parts: Vec<&str> = main.split(':').collect();
    let two_digits = |part: &str, max: u32| {
        part.len() == 2
            && part.chars().all(|c| c.is_ascii_digit())
            && part.parse::<u32>().is_ok_and(|value| value <= max)
    };
    fraction_ok
        && (parts.len() == 2 || parts.len() == 3)
        && parts.first().is_some_and(|part| two_digits(part, 23))
        && parts.get(1).is_some_and(|part| two_digits(part, 59))
        && (parts.len() == 2 || parts.get(2).is_some_and(|part| two_digits(part, 59)))
}

/// Format + served min/max checks for typed inputs a browser
/// would block. Anything stricter is capture's job, not a guess.
fn validate_text_format<A: WriteActionKind>(
    field: &WriteField,
    input_type: &str,
    text: &str,
    label: &str,
) -> Result<(), WriteError> {
    let action = A::DESCRIPTOR.menu_label;
    let violated = |constraint: &str| WriteError::ConstraintViolated {
        action,
        label: label.to_string(),
        constraint: constraint.to_string(),
    };
    match input_type {
        "number" => {
            // f64 parsing alone accepts NaN/inf spellings a
            // browser number field can never hold.
            let value: f64 = text
                .parse()
                .ok()
                .filter(|value: &f64| value.is_finite())
                .ok_or_else(|| violated("served as a number field"))?;
            if let Some(min) = field.min.as_deref().and_then(|min| min.parse::<f64>().ok())
                && min.is_finite()
                && value < min
            {
                return Err(violated("below the served minimum"));
            }
            if let Some(max) = field.max.as_deref().and_then(|max| max.parse::<f64>().ok())
                && max.is_finite()
                && value > max
            {
                return Err(violated("above the served maximum"));
            }
        }
        "date" => {
            let date =
                parse_date(text).ok_or_else(|| violated("served as a date field (YYYY-MM-DD)"))?;
            if let Some(min) = field.min.as_deref().and_then(parse_date)
                && date < min
            {
                return Err(violated("before the served minimum date"));
            }
            if let Some(max) = field.max.as_deref().and_then(parse_date)
                && date > max
            {
                return Err(violated("after the served maximum date"));
            }
        }
        "month" => {
            let valid = text.len() == 7
                && text.as_bytes().get(4) == Some(&b'-')
                && text
                    .get(..4)
                    .unwrap_or_default()
                    .chars()
                    .all(|c| c.is_ascii_digit())
                && text
                    .get(5..)
                    .unwrap_or_default()
                    .parse::<u32>()
                    .is_ok_and(|month| (1..=12).contains(&month));
            if !valid {
                return Err(violated("served as a month field (YYYY-MM)"));
            }
        }
        "week" => {
            let valid = text.len() == 8
                && text.as_bytes().get(4) == Some(&b'-')
                && text.as_bytes().get(5) == Some(&b'W')
                && text
                    .get(..4)
                    .unwrap_or_default()
                    .chars()
                    .all(|c| c.is_ascii_digit())
                && text
                    .get(6..)
                    .unwrap_or_default()
                    .parse::<u32>()
                    .is_ok_and(|week| (1..=53).contains(&week));
            if !valid {
                return Err(violated("served as a week field (YYYY-Www)"));
            }
        }
        "time" => {
            if !valid_time(text) {
                return Err(violated("served as a time field (HH:MM)"));
            }
        }
        "datetime-local" => {
            let valid = text
                .split_once('T')
                .is_some_and(|(date, time)| parse_date(date).is_some() && valid_time(time));
            if !valid {
                return Err(violated("served as a date-time field"));
            }
        }
        "email" => {
            let valid = !text.chars().any(|c| c.is_whitespace() || c.is_control())
                && match text.split_once('@') {
                    Some((local, domain)) => {
                        !local.is_empty()
                            && !domain.is_empty()
                            && !domain.contains('@')
                            && domain.split('.').all(|part| {
                                !part.is_empty()
                                    && !part.starts_with('-')
                                    && !part.ends_with('-')
                                    && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                            })
                    }
                    None => false,
                };
            if !valid {
                return Err(violated("served as an email field"));
            }
        }
        "url" => {
            let valid = !text.chars().any(|c| c.is_whitespace() || c.is_control())
                && text.split_once(':').is_some_and(|(scheme, rest)| {
                    !scheme.is_empty()
                        && scheme
                            .chars()
                            .next()
                            .is_some_and(|c| c.is_ascii_alphabetic())
                        && scheme
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
                        && !rest.is_empty()
                });
            if !valid {
                return Err(violated("served as a URL field"));
            }
        }
        _ => {}
    }
    Ok(())
}

// ---- registry / UI seam list ----------------------------------------

/// One row of the UI seam list: everything the app shell needs to
/// offer an action without knowing its form. The screen renders
/// the discovered form verbatim, shows the confirmation summary,
/// submits once, then reads back. Demo renders every row
/// disabled (`demo_enabled: false`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WriteActionSeam {
    pub descriptor: WriteActionDescriptor,
    /// Proposed app route for the action screen.
    pub ui_route: &'static str,
    pub demo_enabled: bool,
    /// What the UI does after `AnsweredUnverified`: re-open the
    /// action's menu page and show its served status verbatim.
    pub read_back: &'static str,
}

/// The complete write-action inventory in real menu order.
/// `Apply for Exam Fees` is deliberately absent — payment-adjacent,
/// excluded and flagged (see [`EXCLUDED_WRITE_LABELS`]).
pub const WRITE_ACTION_SEAMS: &[WriteActionSeam] = &[
    WriteActionSeam {
        descriptor: bonafide::Bonafide::DESCRIPTOR,
        ui_route: "write/bonafide",
        demo_enabled: false,
        read_back: "re-open Apply for Bonafide Certificate and show its served status",
    },
    WriteActionSeam {
        descriptor: document_upload::DocumentUpload::DESCRIPTOR,
        ui_route: "write/document-upload",
        demo_enabled: false,
        read_back: "re-open Document Upload and show its served document list/status",
    },
    WriteActionSeam {
        descriptor: scholarship::ScholarshipApply::DESCRIPTOR,
        ui_route: "write/scholarship-apply",
        demo_enabled: false,
        read_back: "re-open Apply for Scholarship and show its served status",
    },
    WriteActionSeam {
        descriptor: scholarship::ScholarshipRegistration::DESCRIPTOR,
        ui_route: "write/scholarship-registration",
        demo_enabled: false,
        read_back: "re-open Scholarship Registration and show its served status",
    },
    WriteActionSeam {
        descriptor: branch_change::BranchChange::DESCRIPTOR,
        ui_route: "write/branch-change",
        demo_enabled: false,
        read_back: "re-open Apply for Branch Change and show its served status",
    },
];

/// How far one write action's form capture got (22 Dec 2026,
/// docs/WRITE-FORM-CAPTURE-22DEC.md). Anything but
/// [`WriteCaptureState::FormCaptured`] is pending: the action may
/// be listed (when the account's menu carries it) but never
/// opened as an assumed form, filled or submitted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteCaptureState {
    /// Form captured (labels/kinds/required/option labels). The
    /// seam still discovers the served form verbatim — capture
    /// never becomes hardcoded field names or values.
    FormCaptured { note: &'static str },
    /// Capture started but the form could not be read whole.
    HalfCaptured { reason: &'static str },
    /// The page served header/sidebar only, body blank.
    BlankBody { reason: &'static str },
    /// No capture yet.
    NotCaptured,
}

impl WriteCaptureState {
    /// Pending = listed honestly, never openable/submittable.
    pub fn is_pending(&self) -> bool {
        !matches!(self, WriteCaptureState::FormCaptured { .. })
    }

    /// Why it is pending (or the capture note), for the UI.
    pub fn reason(&self) -> Option<&'static str> {
        match self {
            WriteCaptureState::FormCaptured { note } => Some(note),
            WriteCaptureState::HalfCaptured { reason }
            | WriteCaptureState::BlankBody { reason } => Some(reason),
            WriteCaptureState::NotCaptured => None,
        }
    }
}

/// One row of the full write registry: every ERP write action the
/// app knows, its verbatim menu path, and its capture state. The
/// five actions with a seam in this module also appear in
/// [`WRITE_ACTION_SEAMS`]; the rest have their own modules
/// ([`crate::od_apply`], [`crate::hostel_leave`],
/// [`crate::assignment_upload`], [`crate::feedback_write`],
/// [`crate::grievance`], [`crate::registration`],
/// [`crate::improvement_exam`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WriteRegistryEntry {
    pub id: &'static str,
    pub descriptor: WriteActionDescriptor,
    pub capture_state: WriteCaptureState,
}

impl WriteRegistryEntry {
    /// Menu-visibility gate: offered only when this account's
    /// discovered menu actually carries the item. The menu
    /// varies by account/role (22 Dec 2026 capture: Hostel Leave
    /// Apply, Assignment Upload, Apply for Bonafide Certificate
    /// and Student Elective Registration were absent from that
    /// account's menu) — absent means hidden, never an assumed
    /// form. No discovered menu yet means nothing is visible.
    pub fn visible_in(&self, menu: &MenuMap) -> bool {
        menu.contains(
            self.descriptor.menu_section,
            self.descriptor.menu_subsection,
            self.descriptor.menu_label,
        )
    }
}

impl WriteActionSeam {
    /// Same menu-visibility gate as [`WriteRegistryEntry`].
    pub fn visible_in(&self, menu: &MenuMap) -> bool {
        menu.contains(
            self.descriptor.menu_section,
            self.descriptor.menu_subsection,
            self.descriptor.menu_label,
        )
    }
}

const fn registry_entry(
    id: &'static str,
    section: &'static str,
    subsection: &'static str,
    label: &'static str,
    capture_state: WriteCaptureState,
) -> WriteRegistryEntry {
    WriteRegistryEntry {
        id,
        descriptor: WriteActionDescriptor::new(id, section, subsection, label),
        capture_state,
    }
}

/// The full write registry, in hub display order (mirrors the
/// `features/write` catalog ids). Capture states are the 22 Dec
/// 2026 capture (docs/WRITE-FORM-CAPTURE-22DEC.md): OD Apply
/// captured whole (OD Event options empty), Feedback Submission
/// half-captured, Student Course Registration and Grievance
/// blank-bodied, everything else uncaptured. Visibility is
/// per-account via [`visible_write_registry`] — this list alone
/// never offers an action.
pub const WRITE_REGISTRY: &[WriteRegistryEntry] = &[
    registry_entry(
        "od-apply",
        "Academic",
        "Attendance Management",
        "OD Apply by Student",
        WriteCaptureState::FormCaptured {
            note: "form captured 22 Dec 2026; OD Event options were empty, \
                   so submit stays blocked until the served form offers options",
        },
    ),
    registry_entry(
        "hostel-leave-apply",
        "Academic",
        "Student Related",
        "Hostel Leave Apply",
        WriteCaptureState::NotCaptured,
    ),
    registry_entry(
        "feedback-submission",
        "Academic",
        "FeedBack",
        "Feedback Submission",
        WriteCaptureState::HalfCaptured {
            reason: "half-captured 22 Dec 2026: Student ID/Name, Session, Scheme, \
                     Semester labels and an empty Session dropdown only; no submit \
                     button or table before Session is selected",
        },
    ),
    registry_entry(
        "student-course-feedback",
        "Academic",
        "Student Related",
        "Student Course Feedback",
        WriteCaptureState::NotCaptured,
    ),
    registry_entry(
        "grievance",
        "Administration",
        "Grievance Redressal",
        "Transaction",
        WriteCaptureState::BlankBody {
            reason: "blank body 22 Dec 2026: Grievance Transaction served \
                     header/sidebar only, no form to capture",
        },
    ),
    registry_entry(
        "bonafide",
        "Academic",
        "Student Related",
        "Apply for Bonafide Certificate",
        WriteCaptureState::NotCaptured,
    ),
    registry_entry(
        "document-upload",
        "Academic",
        "Student Related",
        "Document Upload",
        WriteCaptureState::NotCaptured,
    ),
    registry_entry(
        "assignment-upload",
        "Academic",
        "Student Related",
        "Assignment Upload",
        WriteCaptureState::NotCaptured,
    ),
    registry_entry(
        "scholarship-apply",
        "Academic",
        "Student Related",
        "Apply for Scholarship",
        WriteCaptureState::NotCaptured,
    ),
    registry_entry(
        "scholarship-registration",
        "Academic",
        "Student Related",
        "Scholarship Registration",
        WriteCaptureState::NotCaptured,
    ),
    registry_entry(
        "branch-change",
        "Academic",
        "Student Related",
        "Apply for Branch Change",
        WriteCaptureState::NotCaptured,
    ),
    registry_entry(
        "elective-registration",
        "Academic",
        "Student Related",
        "Student Elective Registration",
        WriteCaptureState::NotCaptured,
    ),
    registry_entry(
        "course-registration",
        "Academic",
        "Student Related",
        "Student Course Registration",
        WriteCaptureState::BlankBody {
            reason: "blank body 22 Dec 2026: Student Course Registration served \
                     header/sidebar only, even after reload, no form to capture",
        },
    ),
    registry_entry(
        "improvement-exam-registration",
        "Examination",
        "Student Related",
        "Improvement Exam Registration",
        WriteCaptureState::NotCaptured,
    ),
];

/// The write actions this account's menu actually offers, in
/// registry order. An action absent from the discovered menu is
/// hidden — never listed on assumption, never an assumed form.
pub fn visible_write_registry(menu: &MenuMap) -> Vec<&'static WriteRegistryEntry> {
    WRITE_REGISTRY
        .iter()
        // Defence in depth: a payment label must never be offered
        // even if one were ever added to the registry by mistake.
        .filter(|entry| !entry.descriptor.is_payment_excluded() && entry.visible_in(menu))
        .collect()
}

/// The seam rows this account's menu actually offers (e.g.
/// bonafide is hidden on an account whose menu lacks it).
pub fn visible_write_action_seams(menu: &MenuMap) -> Vec<&'static WriteActionSeam> {
    WRITE_ACTION_SEAMS
        .iter()
        .filter(|seam| !seam.descriptor.is_payment_excluded() && seam.visible_in(menu))
        .collect()
}

/// Mock session + invented fixtures for the write modules' tests.
/// No network, no real field names: every fixture field is an
/// invented `fld_*` name, because the real forms are uncaptured.
#[cfg(test)]
pub(crate) mod test_support {
    use std::sync::Mutex;

    use super::*;

    pub const PAGE_URL: &str = "https://mitaoe.mastersofterp.in/enc-mock/action-page";
    pub const NOW: u64 = 1_800_000_000;

    pub struct MockWriteSession {
        steps: Mutex<Vec<Result<Response, TransportError>>>,
        pub requests: Mutex<Vec<Request>>,
    }

    impl MockWriteSession {
        pub fn new() -> Self {
            Self {
                steps: Mutex::new(Vec::new()),
                requests: Mutex::new(Vec::new()),
            }
        }

        pub fn push_html(&self, status: u16, html: &str) -> &Self {
            self.steps.lock().unwrap().push(Ok(Response {
                status,
                headers: vec![("Content-Type".to_string(), "text/html".to_string())],
                set_cookies: Vec::new(),
                body: html.as_bytes().to_vec(),
            }));
            self
        }

        pub fn push_error(&self, error: TransportError) -> &Self {
            self.steps.lock().unwrap().push(Err(error));
            self
        }

        pub fn request_count(&self) -> usize {
            self.requests.lock().unwrap().len()
        }

        pub fn only_body(&self) -> String {
            let requests = self.requests.lock().unwrap();
            assert_eq!(requests.len(), 1, "exactly one POST");
            String::from_utf8_lossy(&requests[0].body).into_owned()
        }
    }

    impl WriteSession for MockWriteSession {
        async fn post_write(&self, request: Request) -> Result<Response, TransportError> {
            self.requests.lock().unwrap().push(request);
            let mut steps = self.steps.lock().unwrap();
            if steps.is_empty() {
                return Err(TransportError::never_sent("mock: unscripted write POST"));
            }
            steps.remove(0)
        }
    }

    /// Invented generic write form: hidden token, required text,
    /// required select with verbatim options, optional textarea,
    /// one named submit button.
    pub fn generic_form_html() -> &'static str {
        r#"<html><body>
        <form id="mockForm" action="/enc-mock/submit" method="post">
          <input type="hidden" name="fld_token" value="mock-token">
          <label for="f1">Mock Purpose *</label>
          <input type="text" id="f1" name="fld_purpose" required maxlength="40">
          <label for="f2">Mock Choice</label>
          <select id="f2" name="fld_choice" required>
            <option value="">-- Select --</option>
            <option value="opt_a">Option A (verbatim)</option>
            <option value="opt_b" disabled>Option B (disabled)</option>
          </select>
          <label>Mock Note <textarea name="fld_note">prefilled note</textarea></label>
          <input type="submit" name="fld_submit" value="Submit Mock">
        </form>
        </body></html>"#
    }

    pub fn filled_draft<A: WriteActionKind>() -> Draft<A> {
        let mut draft = Draft::new();
        draft.set_text("fld_purpose", "mock purpose");
        draft.set_choice("fld_choice", "opt_a");
        draft
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::*;
    use super::*;

    type BonafideForm = DiscoveredForm<bonafide::Bonafide>;

    fn discover(html: &str) -> Result<BonafideForm, WriteError> {
        discover_write_form(html, PAGE_URL, &Origin::erp())
    }

    #[test]
    fn registry_is_five_actions_demo_disabled_exam_fees_excluded() {
        assert_eq!(WRITE_ACTION_SEAMS.len(), 5);
        let labels: Vec<&str> = WRITE_ACTION_SEAMS
            .iter()
            .map(|seam| seam.descriptor.menu_label)
            .collect();
        assert_eq!(
            labels,
            [
                "Apply for Bonafide Certificate",
                "Document Upload",
                "Apply for Scholarship",
                "Scholarship Registration",
                "Apply for Branch Change",
            ]
        );
        assert!(WRITE_ACTION_SEAMS.iter().all(|seam| !seam.demo_enabled));
        assert!(
            WRITE_ACTION_SEAMS
                .iter()
                .all(|seam| !seam.descriptor.is_payment_excluded())
        );
        // The flagged payment-adjacent item is excluded by the
        // fail-closed matcher and absent from the inventory.
        assert!(EXCLUDED_WRITE_LABELS.contains(&"Apply for Exam Fees"));
        assert!(is_excluded_menu_label("Academic", "Apply for Exam Fees"));
        assert!(!labels.contains(&"Apply for Exam Fees"));
    }

    /// Menu shaped like the 22 Dec 2026 capture account: OD,
    /// Feedback, Course Registration and Grievance present;
    /// Hostel Leave Apply, Assignment Upload, Apply for Bonafide
    /// Certificate and Student Elective Registration absent.
    fn captured_account_menu(extra_student_related: &str) -> MenuMap {
        let html = format!(
            r#"<html><body>
            <div>Academic</div>
            <div>Student Related</div>
            <a href="/enc/student-profile-update">Student Profile Update</a>
            <a href="/enc/course-registration">Student Course Registration</a>
            <a href="/enc/document-upload">Document Upload</a>
            <a href="/enc/scholarship-apply">Apply for Scholarship</a>
            <a href="/enc/scholarship-registration">Scholarship Registration</a>
            <a href="/enc/branch-change">Apply for Branch Change</a>
            {extra_student_related}
            <div>FeedBack</div>
            <a href="/enc/feedback-submission">Feedback Submission</a>
            <div>Attendance Management</div>
            <a href="/enc/od-apply">OD Apply by Student</a>
            <div>Administration</div>
            <div>Grievance Redressal</div>
            <a href="/enc/grievance">Transaction</a>
            </body></html>"#
        );
        MenuMap::discover(&html, PAGE_URL, &Origin::erp())
    }

    #[test]
    fn menu_gating_hides_actions_absent_from_this_account() {
        let menu = captured_account_menu("");
        let visible: Vec<&str> = visible_write_registry(&menu)
            .iter()
            .map(|entry| entry.id)
            .collect();
        // Present in this account's menu: listed (pending or not).
        for id in [
            "od-apply",
            "feedback-submission",
            "grievance",
            "course-registration",
            "document-upload",
            "scholarship-apply",
            "scholarship-registration",
            "branch-change",
        ] {
            assert!(visible.contains(&id), "{id} in {visible:?}");
        }
        // Absent from this account's menu (22 Dec capture): hidden,
        // never an assumed form.
        for id in [
            "hostel-leave-apply",
            "assignment-upload",
            "bonafide",
            "elective-registration",
            "student-course-feedback",
            "improvement-exam-registration",
        ] {
            assert!(!visible.contains(&id), "{id} must hide in {visible:?}");
        }
        // The seam list gates the same way: bonafide hidden here.
        let seams: Vec<&str> = visible_write_action_seams(&menu)
            .iter()
            .map(|seam| seam.descriptor.id)
            .collect();
        assert!(!seams.contains(&"bonafide"), "{seams:?}");
        assert_eq!(seams.len(), 4, "{seams:?}");

        // Another account whose menu does carry them: visible.
        let menu = captured_account_menu(
            r#"<a href="/enc/hostel-leave">Hostel Leave Apply</a>
               <a href="/enc/assignment-upload">Assignment Upload</a>
               <a href="/enc/bonafide">Apply for Bonafide Certificate</a>
               <a href="/enc/elective">Student Elective Registration</a>"#,
        );
        let visible: Vec<&str> = visible_write_registry(&menu)
            .iter()
            .map(|entry| entry.id)
            .collect();
        for id in [
            "hostel-leave-apply",
            "assignment-upload",
            "bonafide",
            "elective-registration",
        ] {
            assert!(visible.contains(&id), "{id} in {visible:?}");
        }
        assert_eq!(visible_write_action_seams(&menu).len(), 5);

        // No discovered menu yet: nothing is assumed visible.
        assert!(visible_write_registry(&MenuMap::default()).is_empty());
        assert!(visible_write_action_seams(&MenuMap::default()).is_empty());
    }

    #[test]
    fn registry_capture_states_match_22dec_capture() {
        assert_eq!(WRITE_REGISTRY.len(), 14);
        let state = |id: &str| {
            WRITE_REGISTRY
                .iter()
                .find(|entry| entry.id == id)
                .unwrap_or_else(|| panic!("{id}"))
                .capture_state
        };
        // OD captured whole; the empty OD Event options ride in
        // the note, submit blocked at the seam, not here.
        assert!(matches!(
            state("od-apply"),
            WriteCaptureState::FormCaptured { .. }
        ));
        assert!(!state("od-apply").is_pending());
        assert!(
            state("od-apply")
                .reason()
                .is_some_and(|note| note.contains("OD Event"))
        );
        // Feedback half-captured: pending, with the reason.
        assert!(matches!(
            state("feedback-submission"),
            WriteCaptureState::HalfCaptured { .. }
        ));
        assert!(state("feedback-submission").is_pending());
        assert!(
            state("feedback-submission")
                .reason()
                .is_some_and(|reason| reason.contains("half-captured"))
        );
        // Blank-body pages: pending, with the reason.
        for id in ["course-registration", "grievance"] {
            assert!(
                matches!(state(id), WriteCaptureState::BlankBody { .. }),
                "{id}"
            );
            assert!(state(id).is_pending(), "{id}");
            assert!(
                state(id)
                    .reason()
                    .is_some_and(|reason| reason.contains("blank body")),
                "{id}"
            );
        }
        // The menu-absent four are uncaptured, not assumed.
        for id in [
            "hostel-leave-apply",
            "assignment-upload",
            "bonafide",
            "elective-registration",
        ] {
            assert_eq!(state(id), WriteCaptureState::NotCaptured, "{id}");
            assert!(state(id).is_pending(), "{id}");
        }
        // No payment action can enter the registry either.
        assert!(
            WRITE_REGISTRY
                .iter()
                .all(|entry| !entry.descriptor.is_payment_excluded())
        );
        assert!(
            !WRITE_REGISTRY
                .iter()
                .any(|entry| EXCLUDED_WRITE_LABELS.contains(&entry.descriptor.menu_label))
        );
    }

    #[test]
    fn ambiguous_get_password_and_offpin_forms_are_loud() {
        // Two candidate POST forms: capture must identify the real one.
        let two = format!(
            "{}{}",
            generic_form_html(),
            "<form action='/enc-mock/other' method='post'><input name='x'></form>"
        );
        assert!(matches!(
            discover(&two),
            Err(WriteError::AmbiguousForms { count: 2, .. })
        ));
        // GET-only form is never a write form.
        assert!(matches!(
            discover("<form method='get'><input name='x'></form>"),
            Err(WriteError::NoPostForm { .. })
        ));
        // Password field: login bounce / uncaptured step.
        assert!(matches!(
            discover(
                "<form method='post' action='/enc-mock/s'><input type='password' name='p'></form>"
            ),
            Err(WriteError::PasswordFieldPresent { .. })
        ));
        // Off-pin action refused.
        assert!(matches!(
            discover("<form method='post' action='https://evil.example/s'><input name='x'></form>"),
            Err(WriteError::OffPinAction { .. })
        ));
        // Unknown required control (color) is loud, never dropped.
        assert!(matches!(
            discover(
                "<form method='post' action='/enc-mock/s'>\
                 <label>Shade <input type='color' name='fld_shade' required></label></form>"
            ),
            Err(WriteError::UnsupportedControl { .. })
        ));
        // Required field with no label is loud.
        assert!(matches!(
            discover(
                "<form method='post' action='/enc-mock/s'>\
                 <input type='text' name='fld_x' required></form>"
            ),
            Err(WriteError::UnlabelledRequiredField { .. })
        ));
    }

    #[test]
    fn draft_validation_is_loud_and_sends_nothing() {
        let form = discover(generic_form_html()).expect("form");
        // Unknown field in draft.
        let mut draft = filled_draft();
        draft.set_text("fld_nope", "x");
        assert!(matches!(
            form.prepare(draft, WriteMode::Real, NOW),
            Err(WriteError::UnknownField { .. })
        ));
        // Hidden field cannot be overridden.
        let mut draft = filled_draft();
        draft.set_text("fld_token", "forged");
        assert!(matches!(
            form.prepare(draft, WriteMode::Real, NOW),
            Err(WriteError::UnknownField { .. })
        ));
        // Choice not among served options / disabled option.
        for bad in ["opt_zzz", "opt_b", ""] {
            let mut draft = Draft::new();
            draft.set_text("fld_purpose", "mock purpose");
            draft.set_choice("fld_choice", bad);
            assert!(
                form.prepare(draft, WriteMode::Real, NOW).is_err(),
                "choice {bad:?} must refuse"
            );
        }
        // Missing required text; maxlength violated.
        let mut draft = Draft::new();
        draft.set_choice("fld_choice", "opt_a");
        assert!(matches!(
            form.prepare(draft, WriteMode::Real, NOW),
            Err(WriteError::MissingRequired { .. })
        ));
        let mut draft = filled_draft();
        draft.set_text("fld_purpose", "x".repeat(41));
        assert!(matches!(
            form.prepare(draft, WriteMode::Real, NOW),
            Err(WriteError::ConstraintViolated { .. })
        ));
        // Demo refused before validation.
        assert!(matches!(
            form.prepare(filled_draft(), WriteMode::Demo, NOW),
            Err(WriteError::DemoDisabled { .. })
        ));
    }

    #[test]
    fn multiple_submit_buttons_must_be_chosen() {
        let html = r#"<form method="post" action="/enc-mock/s">
          <label>Mock Purpose <input type="text" name="fld_purpose" required></label>
          <input type="submit" name="fld_save" value="Save">
          <input type="submit" name="fld_send" value="Send">
        </form>"#;
        let form = discover(html).expect("form");
        let mut draft = Draft::new();
        draft.set_text("fld_purpose", "mock purpose");
        assert!(matches!(
            form.prepare(draft, WriteMode::Real, NOW),
            Err(WriteError::SubmitButtonChoiceRequired { count: 2, .. })
        ));
        let mut draft = Draft::new();
        draft.set_text("fld_purpose", "mock purpose");
        draft.set_submit_button("fld_send");
        let confirmation = form.prepare(draft, WriteMode::Real, NOW).expect("prepare");
        assert_eq!(
            confirmation.summary().submit_button_label.as_deref(),
            Some("Send")
        );
        // One named + one unnamed button is still a choice: the
        // unnamed one might be what was tapped.
        let html = r#"<form method="post" action="/enc-mock/s">
          <label>Mock Purpose <input type="text" name="fld_purpose" required></label>
          <input type="submit" value="Save">
          <input type="submit" name="fld_send" value="Send">
        </form>"#;
        let form = discover(html).expect("form");
        let mut draft = Draft::new();
        draft.set_text("fld_purpose", "mock purpose");
        assert!(matches!(
            form.prepare(draft, WriteMode::Real, NOW),
            Err(WriteError::SubmitButtonChoiceRequired { count: 2, .. })
        ));
        // Two buttons sharing one name cannot be told apart.
        let html = r#"<form method="post" action="/enc-mock/s">
          <label>Mock Purpose <input type="text" name="fld_purpose" required></label>
          <input type="submit" name="fld_act" value="Save">
          <input type="submit" name="fld_act" value="Delete">
        </form>"#;
        let form = discover(html).expect("form");
        let mut draft = Draft::new();
        draft.set_text("fld_purpose", "mock purpose");
        draft.set_submit_button("fld_act");
        assert!(matches!(
            form.prepare(draft, WriteMode::Real, NOW),
            Err(WriteError::SubmitButtonChoiceRequired { count: 2, .. })
        ));
    }

    #[test]
    fn debug_never_carries_typed_or_prefilled_values() {
        let form = discover(generic_form_html()).expect("form");
        let note = form.field("fld_note").expect("note");
        assert!(!format!("{note:?}").contains("prefilled note"));
        assert_eq!(
            note.label.as_deref(),
            Some("Mock Note"),
            "textarea content is not its wrapping label"
        );
        let confirmation = form
            .prepare(filled_draft(), WriteMode::Real, NOW)
            .expect("prepare");
        let shown = format!("{:?} {:?}", confirmation.summary(), confirmation);
        assert!(!shown.contains("mock purpose"), "{shown}");
        let file = UploadFile {
            file_name: "secret-document.pdf".to_string(),
            content_type: None,
            bytes: vec![1, 2, 3],
        };
        assert!(!format!("{file:?}").contains("secret-document"));
    }

    #[tokio::test]
    async fn disabled_hidden_and_submit_never_travel() {
        let html = r#"<form method="post" action="/enc-mock/s">
          <input type="hidden" name="fld_token" value="live-token">
          <input type="hidden" name="fld_dead" value="dead-token" disabled>
          <label>Mock Purpose <input type="text" name="fld_purpose" required></label>
          <input type="submit" name="fld_dead_btn" value="Delete" disabled>
          <input type="submit" name="fld_send" value="Send">
        </form>"#;
        let form = discover(html).expect("form");
        assert_eq!(form.hidden_field_count(), 1);
        assert_eq!(form.submit_buttons.len(), 1);
        let mut draft = Draft::new();
        draft.set_text("fld_purpose", "mock purpose");
        let session = MockWriteSession::new();
        session.push_html(200, "<p>ok</p>");
        form.prepare(draft, WriteMode::Real, NOW)
            .expect("prepare")
            .submit(&session, NOW)
            .await
            .expect("submit");
        assert_eq!(
            session.only_body(),
            "fld_token=live-token&fld_purpose=mock+purpose&fld_send=Send"
        );
    }

    #[test]
    fn empty_action_still_requires_on_pin_page_url() {
        let html = r#"<form method="post">
          <label>Mock Purpose <input type="text" name="fld_purpose" required></label>
          <input type="submit" value="Send">
        </form>"#;
        assert!(matches!(
            discover_write_form::<bonafide::Bonafide>(
                html,
                "https://evil.example/steal",
                &Origin::erp()
            ),
            Err(WriteError::OffPinAction { .. })
        ));
        assert!(discover(html).is_ok());
    }

    #[test]
    fn scanner_keeps_unclosed_nested_and_associated_controls() {
        // Unclosed select at </form>, disabled optgroup, and a
        // form="id" control outside the form element.
        let html = r#"<form id="mockForm" method="post" action="/enc-mock/s">
          <label>Mock Choice <select name="fld_choice" required>
            <optgroup label="Closed" disabled>
              <option value="opt_closed">Closed Option</option>
            </optgroup>
            <option value="opt_open" label="Open Label">Open Text</option>
          <input type="submit" value="Send">
        </form>
        <label>Mock Extra <input type="text" name="fld_extra" form="mockForm"></label>"#;
        let form = discover(html).expect("form");
        let choice = form.field("fld_choice").expect("unclosed select kept");
        assert_eq!(choice.label.as_deref(), Some("Mock Choice"));
        assert!(choice.options[0].disabled, "optgroup disabled");
        assert_eq!(choice.options[1].label, "Open Label");
        assert!(form.field("fld_extra").is_some(), "form= control attached");
        let mut draft = Draft::new();
        draft.set_choice("fld_choice", "opt_closed");
        assert!(form.prepare(draft, WriteMode::Real, NOW).is_err());

        // A nested form start is ignored: outer GET wins, so no
        // POST form is discovered from the inner tag.
        let nested = r#"<form method="get" action="/enc-mock/search">
          <form method="post" action="/enc-mock/s">
          <label>Mock Purpose <input type="text" name="fld_purpose" required></label>
        </form>"#;
        assert!(matches!(
            discover(nested),
            Err(WriteError::NoPostForm { .. })
        ));
    }

    #[test]
    fn readonly_pattern_and_typed_constraints_are_enforced() {
        // Read-only with no served value cannot be filled in.
        let html = r#"<form method="post" action="/enc-mock/s">
          <label>Mock Code <input type="text" name="fld_code" readonly></label>
          <input type="submit" value="Send">
        </form>"#;
        let form = discover(html).expect("form");
        let mut draft = Draft::new();
        draft.set_text("fld_code", "forged");
        assert!(form.prepare(draft, WriteMode::Real, NOW).is_err());

        // Pattern refuses a served prefill even when omitted.
        let html = r#"<form method="post" action="/enc-mock/s">
          <label>Mock Code <input type="text" name="fld_code" pattern="[0-9]+" value="123"></label>
          <input type="submit" value="Send">
        </form>"#;
        let form = discover(html).expect("form");
        assert!(matches!(
            form.prepare(Draft::new(), WriteMode::Real, NOW),
            Err(WriteError::UnsupportedConstraint { .. })
        ));

        // Number finiteness + served min/max; real calendar dates.
        let html = r#"<form method="post" action="/enc-mock/s">
          <label>Mock Count <input type="number" name="fld_count" min="2" max="5" required></label>
          <label>Mock Day <input type="date" name="fld_day" min="2027-01-01" required></label>
          <input type="submit" value="Send">
        </form>"#;
        let form = discover(html).expect("form");
        for (count, day) in [
            ("NaN", "2027-02-01"),
            ("inf", "2027-02-01"),
            ("1", "2027-02-01"),
            ("6", "2027-02-01"),
            ("3", "2027-02-31"),
            ("3", "2026-12-31"),
            ("3", "2027-2-01"),
        ] {
            let mut draft = Draft::new();
            draft.set_text("fld_count", count);
            draft.set_text("fld_day", day);
            assert!(
                form.prepare(draft, WriteMode::Real, NOW).is_err(),
                "{count} {day} must refuse"
            );
        }
        let mut draft = Draft::new();
        draft.set_text("fld_count", "3");
        draft.set_text("fld_day", "2028-02-29");
        assert!(form.prepare(draft, WriteMode::Real, NOW).is_ok());
    }

    #[test]
    fn multiple_choice_duplicates_and_empty_required_refuse() {
        let html = r#"<form method="post" action="/enc-mock/s">
          <label>Mock Picks <select name="fld_picks" multiple required>
            <option value="">-- Select --</option>
            <option value="a">A</option>
            <option value="b">B</option>
          </select></label>
          <input type="submit" value="Send">
        </form>"#;
        let form = discover(html).expect("form");
        for picks in [vec!["".to_string()], vec!["a".into(), "a".into()]] {
            let mut draft = Draft::new();
            draft.set_choices("fld_picks", picks);
            assert!(form.prepare(draft, WriteMode::Real, NOW).is_err());
        }
        let mut draft = Draft::new();
        draft.set_choices("fld_picks", vec!["a".into(), "b".into()]);
        assert!(form.prepare(draft, WriteMode::Real, NOW).is_ok());
    }

    #[tokio::test]
    async fn future_prepared_confirmation_is_stale_and_408_is_unknown() {
        let form = discover(generic_form_html()).expect("form");
        let session = MockWriteSession::new();
        let error = form
            .prepare(filled_draft(), WriteMode::Real, NOW + 10_000)
            .expect("prepare")
            .submit(&session, NOW)
            .await
            .expect_err("future confirmation is stale");
        assert!(matches!(error, WriteError::ConfirmationStale { .. }));
        assert_eq!(session.request_count(), 0);

        let session = MockWriteSession::new();
        session.push_html(408, "<p>timeout</p>");
        let outcome = form
            .prepare(filled_draft(), WriteMode::Real, NOW)
            .expect("prepare")
            .submit(&session, NOW)
            .await
            .expect("submit");
        assert_eq!(outcome, WriteOutcome::OutcomeUnknown);
    }

    #[test]
    fn no_submit_and_submit_overrides_are_loud() {
        // No submit control at all: never invent a submission.
        assert!(matches!(
            discover(
                "<form method='post' action='/enc-mock/s'>                 <label>Mock Purpose <input type='text' name='fld_purpose' required></label></form>"
            ),
            Err(WriteError::Drift { .. })
        ));
        // Only a disabled submit control: same.
        assert!(matches!(
            discover(
                "<form method='post' action='/enc-mock/s'>                 <label>Mock Purpose <input type='text' name='fld_purpose' required></label>                 <input type='submit' value='Send' disabled></form>"
            ),
            Err(WriteError::Drift { .. })
        ));
        // formaction/formmethod/formenctype on an enabled submit
        // control override the form in a browser: loud, whether
        // the override points off-pin or elsewhere on-pin.
        for html in [
            "<form method='post' action='/enc-mock/s'>             <label>Mock Purpose <input type='text' name='fld_purpose' required></label>             <input type='submit' value='Send' formaction='https://evil.example/steal'></form>",
            "<form method='post' action='/enc-mock/s'>             <label>Mock Purpose <input type='text' name='fld_purpose' required></label>             <button type='submit' formaction='/enc-mock/other'>Send</button></form>",
            "<form method='post' action='/enc-mock/s'>             <label>Mock Purpose <input type='text' name='fld_purpose' required></label>             <input type='submit' value='Send' formmethod='get'></form>",
            "<form method='post' action='/enc-mock/s'>             <label>Mock Purpose <input type='text' name='fld_purpose' required></label>             <input type='submit' value='Send' formenctype='text/plain'></form>",
        ] {
            assert!(
                matches!(discover(html), Err(WriteError::Drift { .. })),
                "{html}"
            );
        }
        // A disabled override button cannot be clicked: the
        // enabled plain submit still discovers.
        assert!(
            discover(
                "<form method='post' action='/enc-mock/s'>                 <label>Mock Purpose <input type='text' name='fld_purpose' required></label>                 <input type='submit' value='Delete' formaction='/enc-mock/delete' disabled>                 <input type='submit' value='Send'></form>"
            )
            .is_ok()
        );
    }

    #[test]
    fn each_required_checkbox_must_be_checked() {
        let html = r#"<form method="post" action="/enc-mock/s">
          <label><input type="checkbox" name="fld_declare" value="a" required> Mock A</label>
          <label><input type="checkbox" name="fld_declare" value="b" required> Mock B</label>
          <label><input type="checkbox" name="fld_declare" value="c"> Mock C</label>
          <input type="submit" value="Send">
        </form>"#;
        let form = discover(html).expect("form");
        // One of two required declarations ticked: browser blocks.
        let mut draft = Draft::new();
        draft.set_choices("fld_declare", vec!["a".into(), "c".into()]);
        assert!(matches!(
            form.prepare(draft, WriteMode::Real, NOW),
            Err(WriteError::MissingRequired { .. })
        ));
        let mut draft = Draft::new();
        draft.set_choices("fld_declare", vec!["a".into(), "b".into()]);
        assert!(form.prepare(draft, WriteMode::Real, NOW).is_ok());
    }

    #[test]
    fn accept_wildcard_and_mime_parameters_match() {
        assert!(accept_matches("*/*", "mock.bin", None));
        assert!(accept_matches(
            "application/pdf",
            "mock.pdf",
            Some("application/pdf; charset=binary")
        ));
        assert!(!accept_matches(".", "mock.", None));
    }
}
