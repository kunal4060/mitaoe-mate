//! Feedback Submission write action (Academic > FeedBack >
//! Feedback Submission; Academic > Student Related > Student
//! Course Feedback is a distinct menu item — docs/
//! REAL-STRUCTURE-ANALYSIS-22DEC.md).
//!
//! The form's fields, questions and rating scale were **not**
//! captured in recon, so nothing here invents them: the schema is
//! discovered from the served form exactly as a browser would
//! submit it — field names, hidden fields, printed labels,
//! printed option labels/values (the rating scale is whatever
//! options the ERP prints, verbatim, never a guessed 1–5),
//! prefilled/checked/selected defaults and the submit control.
//! Anything that cannot be read unambiguously is a loud error,
//! never a guess submitted on the student's behalf:
//!
//! - no candidate form, several candidate POST forms, a GET form,
//!   an off-origin action, a password (login bounce) or payment
//!   form, a file/multipart form, an unnamed answerable control,
//!   a choice group with no printed question, duplicate non-group
//!   field names, or several submit controls with no single one
//!   printed as the submit action;
//! - a field whose required-ness the page does not print
//!   ([`Requiredness::Unknown`]) left unanswered, a printed
//!   required field left unanswered, an answer naming a field or
//!   an option value the form never printed, or a validation rule
//!   this code cannot read (`data-val-*` other than required /
//!   length-max).
//!
//! One confirmation = one POST. [`PreparedFeedback`] is built from
//! the student's confirmed answers (with a verbatim summary for
//! the confirmation screen), carries a spent flag that is
//! checked-and-set before the single send, and is terminal after
//! any outcome — success, rejection, never-sent or
//! outcome-unknown. There is no auto-retry and no second submit
//! from the same confirmation; a fresh attempt needs a fresh
//! confirmation (and, after an unknown outcome, a read-back of
//! the feedback status first — the read side is
//! `erp_proto::parsers::feedback`, untouched by this module).
//! Success is claimed only from printed wording on the response,
//! returned verbatim; a redirect, a 5xx, a login bounce or an
//! unrecognised page is [`FeedbackOutcome::Unknown`], never
//! "probably submitted".
//!
//! Already-submitted / read-only pages surface their printed
//! message verbatim ([`FeedbackPageState`]) and offer no submit.
//! Demo mode renders the discovered schema with submit disabled
//! and refuses to prepare a submission at all. Payment is never
//! part of this path: a payment-shaped form refuses by type.
//!
//! Session wiring: this module owns discovery, validation and the
//! one-POST send over the [`Transport`] seam; the caller supplies
//! the session headers (cookie/referer) from the signed-in client
//! hop. Nothing here logs; hidden values, the action URL and the
//! student's answers never appear in `Debug` or error text.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Mutex;

use erp_proto::http::{MAX_RESPONSE_BODY_BYTES, Request};

use crate::html::{Event, scan};
use crate::login::page_has_login_form;
use crate::transport::{Transport, TransportErrorKind};
use crate::url::Origin;

/// Most answerable fields one feedback form may carry.
const MAX_FIELDS: usize = 200;
/// Most options one choice field may print.
const MAX_OPTIONS_PER_FIELD: usize = 100;
/// Most controls scanned in one form.
const MAX_CONTROLS: usize = 2_000;
/// Longest printed label/question kept; longer is drift, not a
/// question.
const MAX_LABEL_CHARS: usize = 2_000;
/// Longest free-text answer accepted when the form prints no
/// `maxlength` of its own.
const MAX_TEXT_ANSWER_CHARS: usize = 10_000;

/// Why a feedback write step refused. Messages are loud and
/// user-safe: they name the printed label at fault, never a hidden
/// value, the action URL or an answer's content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeedbackWriteError {
    /// The served page's form could not be read unambiguously.
    Discovery(String),
    /// The confirmed answers do not match the discovered schema.
    /// One entry per problem, each naming the printed label.
    Validation(Vec<String>),
    /// Demo mode: the schema renders, submit does not exist.
    DemoSubmitDisabled,
    /// Submit is turned off app-wide (`WRITE_SUBMIT_ENABLED`).
    SubmitDisabled,
    /// This confirmation already sent its one POST (or tried to).
    AlreadySpent,
}

impl fmt::Display for FeedbackWriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Discovery(detail) => {
                write!(f, "couldn't read the ERP feedback form: {detail}")
            }
            Self::Validation(problems) => {
                write!(f, "feedback not submitted: {}", problems.join("; "))
            }
            Self::DemoSubmitDisabled => {
                write!(f, "feedback submit is disabled in demo mode")
            }
            Self::SubmitDisabled => {
                write!(
                    f,
                    "submitting feedback is turned off in MITAOE Mate for now"
                )
            }
            Self::AlreadySpent => write!(
                f,
                "this confirmation already used its one submit; \
                 confirm again to make a new attempt"
            ),
        }
    }
}

impl std::error::Error for FeedbackWriteError {}

type WriteResult<T> = Result<T, FeedbackWriteError>;

fn discovery(detail: impl Into<String>) -> FeedbackWriteError {
    FeedbackWriteError::Discovery(detail.into())
}

/// What a discovered field is for, from its printed label. Role is
/// UI grouping only; submission mapping is always by the served
/// field name, so a mis-grouped field still submits correctly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedbackFieldRole {
    Course,
    Faculty,
    Question,
    Remarks,
    Other,
}

/// How the control collects its answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedbackFieldKind {
    /// Radio group or single `<select>`: exactly one printed
    /// option value.
    SingleChoice,
    /// Checkbox group or `<select multiple>`: any subset of the
    /// printed option values.
    MultiChoice,
    /// Text-like input or `<textarea>`.
    Text,
}

/// Whether the page itself says the field must be answered.
/// `Unknown` is not "optional": an unanswered unknown-required
/// field refuses loudly instead of guessing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Requiredness {
    Required,
    Optional,
    Unknown,
}

/// One printed option: the value submitted and the label shown,
/// both verbatim from the served form. The rating scale is
/// exactly this list — never synthesised.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedbackOption {
    pub value: String,
    pub label: String,
    pub disabled: bool,
}

/// The student's answer to one field, keyed by served field name.
/// `Debug` shows the shape only: answers never appear in logs.
#[derive(Clone, PartialEq, Eq)]
pub enum FeedbackAnswer {
    Choice(String),
    Choices(Vec<String>),
    Text(String),
}

impl fmt::Debug for FeedbackAnswer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Choice(_) => f.write_str("Choice(<redacted>)"),
            Self::Choices(values) => write!(f, "Choices({} values)", values.len()),
            Self::Text(text) => write!(f, "Text({} chars)", text.chars().count()),
        }
    }
}

/// One discovered field, ready to render and to map back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedbackField {
    /// Served field name (the POST key).
    pub name: String,
    /// Printed label/question, verbatim.
    pub label: String,
    pub role: FeedbackFieldRole,
    pub kind: FeedbackFieldKind,
    pub requiredness: Requiredness,
    /// Printed options for choice fields; empty for text.
    pub options: Vec<FeedbackOption>,
    /// Checked/selected/prefilled default as served, if any.
    pub prefilled: Option<FeedbackAnswer>,
    /// Printed `maxlength` for text fields, if any.
    pub max_length: Option<usize>,
    /// A validation rule this code cannot read was printed on the
    /// field; preparing a submission refuses rather than guess
    /// what it demands.
    pub unread_validation: bool,
}

/// Served order item, so the POST body is built in the order the
/// form printed its controls (hidden tokens included).
#[derive(Debug, Clone, PartialEq, Eq)]
enum SchemaItem {
    Hidden(usize),
    Field(usize),
    Submit,
}

/// The feedback form as served. In-memory only: the action URL and
/// hidden values are session-scoped and never persisted or logged
/// (`Debug` shows field names/labels only).
#[derive(Clone, PartialEq, Eq)]
pub struct FeedbackFormSchema {
    action: String,
    pub fields: Vec<FeedbackField>,
    hidden_fields: Vec<(String, String)>,
    submit_field: Option<(String, String)>,
    order: Vec<SchemaItem>,
    /// Printed already-submitted/status sentences found beside an
    /// enabled form (e.g. one course done, another pending),
    /// verbatim, for display above the form.
    pub printed_notices: Vec<String>,
}

impl fmt::Debug for FeedbackFormSchema {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FeedbackFormSchema")
            .field(
                "fields",
                &self
                    .fields
                    .iter()
                    .map(|field| (field.name.as_str(), field.label.as_str()))
                    .collect::<Vec<_>>(),
            )
            .field(
                "hidden_field_names",
                &self
                    .hidden_fields
                    .iter()
                    .map(|(name, _)| name.as_str())
                    .collect::<Vec<_>>(),
            )
            .field("printed_notices", &self.printed_notices)
            .finish_non_exhaustive()
    }
}

/// What the served Feedback Submission page turned out to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeedbackPageState {
    /// An enabled form, discovered as served.
    Form(FeedbackFormSchema),
    /// The ERP prints that feedback is already submitted; the
    /// message is its wording, verbatim. No submit is offered.
    AlreadySubmitted { printed_message: String },
    /// A form is printed but every answerable control is disabled
    /// (closed window, already recorded, …). The printed message
    /// is verbatim when the page carries one. No submit.
    ReadOnly { printed_message: Option<String> },
}

/// Live vs demo rendering of the discovered schema. Demo shows
/// the form exactly as discovered with submit disabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedbackMode {
    Live,
    Demo,
}

/// One field as the UI renders it: printed label and printed
/// options only — no hidden fields, no action, no invented scale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedbackUiField {
    pub name: String,
    pub label: String,
    pub role: FeedbackFieldRole,
    pub kind: FeedbackFieldKind,
    pub requiredness: Requiredness,
    pub options: Vec<FeedbackOption>,
    pub prefilled: Option<FeedbackAnswer>,
    pub max_length: Option<usize>,
}

/// The UI seam: everything a feedback screen needs, derived from
/// the discovered schema (or the verbatim already-submitted /
/// read-only message). `submit_enabled` is true only for a live,
/// enabled form; demo and terminal states render submit disabled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedbackUiModel {
    pub fields: Vec<FeedbackUiField>,
    pub printed_notices: Vec<String>,
    /// Verbatim already-submitted / read-only message, when the
    /// page is in a terminal state.
    pub printed_message: Option<String>,
    pub submit_enabled: bool,
    pub demo: bool,
}

impl FeedbackPageState {
    pub fn ui_model(&self, mode: FeedbackMode) -> FeedbackUiModel {
        let demo = mode == FeedbackMode::Demo;
        match self {
            Self::Form(schema) => FeedbackUiModel {
                fields: schema
                    .fields
                    .iter()
                    .map(|field| FeedbackUiField {
                        name: field.name.clone(),
                        label: field.label.clone(),
                        role: field.role,
                        kind: field.kind,
                        requiredness: field.requiredness,
                        options: field.options.clone(),
                        prefilled: field.prefilled.clone(),
                        max_length: field.max_length,
                    })
                    .collect(),
                printed_notices: schema.printed_notices.clone(),
                printed_message: None,
                submit_enabled: !demo,
                demo,
            },
            Self::AlreadySubmitted { printed_message } => FeedbackUiModel {
                fields: Vec::new(),
                printed_notices: Vec::new(),
                printed_message: Some(printed_message.clone()),
                submit_enabled: false,
                demo,
            },
            Self::ReadOnly { printed_message } => FeedbackUiModel {
                fields: Vec::new(),
                printed_notices: Vec::new(),
                printed_message: printed_message.clone(),
                submit_enabled: false,
                demo,
            },
        }
    }
}

// ---------------------------------------------------------------------
// Discovery: raw control walk
// ---------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RawKind {
    Hidden,
    Radio,
    Checkbox,
    Select {
        multiple: bool,
    },
    TextArea,
    Text,
    Submit,
    /// Non-submitting button/reset: ignored.
    Inert,
    /// Password/file/image/unknown: the form refuses.
    Forbidden,
}

#[derive(Clone)]
struct RawControl {
    kind: RawKind,
    input_type: String,
    name: Option<String>,
    id: String,
    value: String,
    checked: bool,
    disabled: bool,
    readonly: bool,
    formaction: Option<String>,
    /// `formmethod`/`formenctype`/`formtarget`/`form` present:
    /// the browser would submit differently (or elsewhere) than
    /// the form element says, so discovery refuses.
    submit_override: bool,
    required_attr: bool,
    aria_required: Option<bool>,
    data_val_required: bool,
    unread_validation: bool,
    max_length: Option<usize>,
    placeholder: String,
    /// Printed text immediately before this control (question /
    /// label cell), whitespace-collapsed.
    preceding_text: String,
    /// Printed text immediately after (radio/checkbox option
    /// label, button label), whitespace-collapsed.
    following_text: String,
    /// Index of the wrapping `<label>`, if any.
    wrapping_label: Option<usize>,
    options: Vec<RawOption>,
}

#[derive(Debug, Clone)]
struct RawOption {
    value: Option<String>,
    label: String,
    selected: bool,
    disabled: bool,
}

#[derive(Default)]
struct RawForm {
    /// More controls were served than discovery scans: the schema
    /// would be incomplete, so building it must refuse.
    controls_truncated: bool,
    action: Option<String>,
    method: Option<String>,
    enctype: Option<String>,
    controls: Vec<RawControl>,
    /// `<label for>` text by target id.
    labels_for: BTreeMap<String, String>,
    /// Wrapping-label texts by index.
    label_texts: Vec<String>,
}

impl RawForm {
    fn answerable(&self) -> Vec<&RawControl> {
        self.controls
            .iter()
            .filter(|c| {
                matches!(
                    c.kind,
                    RawKind::Radio
                        | RawKind::Checkbox
                        | RawKind::Select { .. }
                        | RawKind::TextArea
                        | RawKind::Text
                )
            })
            .collect()
    }
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn attr_bool(event: &Event, name: &str) -> bool {
    // HTML boolean attributes are true by presence alone:
    // `disabled="false"` still disables in every browser, so
    // reading it as enabled would submit a disabled control.
    event.attr(name).is_some()
}

fn raw_control(event: &Event, kind: RawKind, input_type: &str) -> RawControl {
    let unread_validation = match event {
        Event::StartTag { attrs, .. } => attrs.iter().any(|(name, _)| {
            (name.starts_with("data-val-")
                && !matches!(
                    name.as_str(),
                    "data-val-required" | "data-val-length-max" | "data-val-length"
                ))
                // Native constraint attributes this code does not
                // evaluate: preparing must refuse rather than
                // submit a value the browser would have blocked.
                || matches!(name.as_str(), "pattern" | "minlength" | "min" | "max" | "step")
        }),
        _ => false,
    };
    RawControl {
        kind,
        input_type: input_type.to_string(),
        name: event
            .attr("name")
            .map(str::to_string)
            .filter(|name| !name.trim().is_empty()),
        id: event.attr("id").unwrap_or_default().to_string(),
        value: event.attr("value").unwrap_or_default().to_string(),
        checked: attr_bool(event, "checked"),
        disabled: attr_bool(event, "disabled"),
        readonly: attr_bool(event, "readonly"),
        formaction: event.attr("formaction").map(str::to_string),
        submit_override: ["formmethod", "formenctype", "formtarget", "form"]
            .iter()
            .any(|attr| event.attr(attr).is_some()),
        required_attr: attr_bool(event, "required"),
        aria_required: event
            .attr("aria-required")
            .map(|value| value.eq_ignore_ascii_case("true")),
        data_val_required: event.attr("data-val-required").is_some(),
        unread_validation,
        max_length: event
            .attr("maxlength")
            .and_then(|value| value.trim().parse::<usize>().ok())
            .or_else(|| {
                event
                    .attr("data-val-length-max")
                    .and_then(|value| value.trim().parse::<usize>().ok())
            }),
        placeholder: event.attr("placeholder").unwrap_or_default().to_string(),
        preceding_text: String::new(),
        following_text: String::new(),
        wrapping_label: None,
        options: Vec::new(),
    }
}

/// Walk the page once, collecting every form's controls with their
/// printed label context. Script/style bodies are already skipped
/// by the scanner; comments carry no controls.
fn collect_forms(html: &str) -> Vec<RawForm> {
    let events = scan(html);
    let mut forms: Vec<RawForm> = Vec::new();
    let mut current: Option<RawForm> = None;
    // Label context state, reset per form.
    let mut label_stack: Vec<(Option<String>, String, usize)> = Vec::new();
    let mut last_text = String::new();
    let mut pending_following: Option<usize> = None;
    let mut open_select: Option<usize> = None;
    let mut open_option: Option<RawOption> = None;
    let mut open_textarea: Option<usize> = None;
    let mut open_button: Option<usize> = None;
    // Browser disabled semantics beyond the control's own
    // attribute: a disabled <fieldset> disables its controls and
    // a disabled <optgroup> its options. Without this the schema
    // would offer (and submit) controls the browser never sends.
    let mut fieldset_disabled: Vec<bool> = Vec::new();
    let mut optgroup_disabled = 0usize;

    let finish_option =
        |form: &mut RawForm, select: Option<usize>, option: &mut Option<RawOption>| {
            if let (Some(idx), Some(mut opt)) = (select, option.take()) {
                opt.label = collapse(&opt.label);
                if let Some(control) = form.controls.get_mut(idx) {
                    control.options.push(opt);
                }
            }
        };

    for event in &events {
        match event {
            Event::StartTag { name, .. } if name == "form" && current.is_none() => {
                current = Some(RawForm {
                    action: event.attr("action").map(str::to_string),
                    method: event.attr("method").map(str::to_string),
                    enctype: event.attr("enctype").map(str::to_string),
                    ..RawForm::default()
                });
                label_stack.clear();
                last_text.clear();
                pending_following = None;
                open_select = None;
                open_option = None;
                open_textarea = None;
                open_button = None;
            }
            Event::EndTag { name } if name == "form" => {
                if let Some(mut form) = current.take() {
                    finish_option(&mut form, open_select, &mut open_option);
                    forms.push(form);
                }
                pending_following = None;
                open_select = None;
                open_textarea = None;
                open_button = None;
            }
            Event::StartTag { name, .. } if name == "fieldset" => {
                fieldset_disabled.push(attr_bool(event, "disabled"));
            }
            Event::EndTag { name } if name == "fieldset" => {
                fieldset_disabled.pop();
            }
            Event::StartTag { name, .. } if name == "optgroup" => {
                if attr_bool(event, "disabled") {
                    optgroup_disabled += 1;
                }
            }
            Event::EndTag { name } if name == "optgroup" => {
                optgroup_disabled = optgroup_disabled.saturating_sub(1);
            }
            Event::StartTag { name, .. } if name == "label" => {
                if let Some(form) = current.as_mut() {
                    let idx = form.label_texts.len();
                    form.label_texts.push(String::new());
                    label_stack.push((event.attr("for").map(str::to_string), String::new(), idx));
                }
            }
            Event::EndTag { name } if name == "label" => {
                if let Some(form) = current.as_mut()
                    && let Some((for_id, text, idx)) = label_stack.pop()
                {
                    let text = collapse(&text);
                    if let Some(slot) = form.label_texts.get_mut(idx) {
                        *slot = text.clone();
                    }
                    if let Some(for_id) = for_id.filter(|id| !id.is_empty()) {
                        form.labels_for.entry(for_id).or_insert(text);
                    }
                }
            }
            Event::StartTag { name, .. } if name == "input" => {
                let Some(form) = current.as_mut() else {
                    continue;
                };
                if form.controls.len() >= MAX_CONTROLS {
                    form.controls_truncated = true;
                    continue;
                }
                let input_type = event.attr("type").unwrap_or("text").to_ascii_lowercase();
                let kind = match input_type.as_str() {
                    "hidden" => RawKind::Hidden,
                    "radio" => RawKind::Radio,
                    "checkbox" => RawKind::Checkbox,
                    "submit" => RawKind::Submit,
                    "button" | "reset" => RawKind::Inert,
                    "text" | "number" | "email" | "tel" | "url" | "date" | "" => RawKind::Text,
                    // password, file, image, and anything unrecognised.
                    _ => RawKind::Forbidden,
                };
                let mut control = raw_control(event, kind, &input_type);
                control.preceding_text = last_text.clone();
                control.disabled |= fieldset_disabled.iter().any(|d| *d);
                control.wrapping_label = label_stack.last().map(|(_, _, idx)| *idx);
                form.controls.push(control);
                pending_following = Some(form.controls.len() - 1);
                open_button = None;
            }
            Event::StartTag { name, .. } if name == "select" => {
                let Some(form) = current.as_mut() else {
                    continue;
                };
                if form.controls.len() >= MAX_CONTROLS {
                    form.controls_truncated = true;
                    continue;
                }
                let multiple = attr_bool(event, "multiple");
                let mut control = raw_control(event, RawKind::Select { multiple }, "select");
                control.preceding_text = last_text.clone();
                control.disabled |= fieldset_disabled.iter().any(|d| *d);
                control.wrapping_label = label_stack.last().map(|(_, _, idx)| *idx);
                form.controls.push(control);
                open_select = Some(form.controls.len() - 1);
                pending_following = None;
            }
            Event::EndTag { name } if name == "select" => {
                if let Some(form) = current.as_mut() {
                    finish_option(form, open_select, &mut open_option);
                }
                open_select = None;
            }
            Event::StartTag { name, .. } if name == "option" => {
                if open_select.is_some() {
                    if let Some(form) = current.as_mut() {
                        finish_option(form, open_select, &mut open_option);
                    }
                    open_option = Some(RawOption {
                        value: event.attr("value").map(str::to_string),
                        label: String::new(),
                        selected: attr_bool(event, "selected"),
                        disabled: attr_bool(event, "disabled") || optgroup_disabled > 0,
                    });
                }
            }
            Event::EndTag { name } if name == "option" => {
                if let Some(form) = current.as_mut() {
                    finish_option(form, open_select, &mut open_option);
                }
            }
            Event::StartTag { name, .. } if name == "textarea" => {
                let Some(form) = current.as_mut() else {
                    continue;
                };
                if form.controls.len() >= MAX_CONTROLS {
                    form.controls_truncated = true;
                    continue;
                }
                let mut control = raw_control(event, RawKind::TextArea, "textarea");
                control.preceding_text = last_text.clone();
                control.disabled |= fieldset_disabled.iter().any(|d| *d);
                control.wrapping_label = label_stack.last().map(|(_, _, idx)| *idx);
                form.controls.push(control);
                open_textarea = Some(form.controls.len() - 1);
                pending_following = None;
            }
            Event::EndTag { name } if name == "textarea" => {
                open_textarea = None;
            }
            Event::StartTag { name, .. } if name == "button" => {
                let Some(form) = current.as_mut() else {
                    continue;
                };
                if form.controls.len() >= MAX_CONTROLS {
                    form.controls_truncated = true;
                    continue;
                }
                let button_type = event.attr("type").unwrap_or("submit").to_ascii_lowercase();
                let kind = match button_type.as_str() {
                    "submit" | "" => RawKind::Submit,
                    "button" | "reset" => RawKind::Inert,
                    _ => RawKind::Forbidden,
                };
                let mut control = raw_control(event, kind, "button");
                control.preceding_text = last_text.clone();
                control.disabled |= fieldset_disabled.iter().any(|d| *d);
                form.controls.push(control);
                open_button = Some(form.controls.len() - 1);
                pending_following = open_button;
            }
            Event::EndTag { name } if name == "button" => {
                open_button = None;
                pending_following = None;
            }
            Event::StartTag { name, .. }
                if matches!(name.as_str(), "td" | "th" | "tr" | "div" | "p" | "li") =>
            {
                // A block boundary ends an option's following label.
                if open_button.is_none() {
                    pending_following = None;
                }
            }
            Event::Text(text) => {
                let collapsed = collapse(text);
                if let Some(form) = current.as_mut() {
                    for (_, buffer, _) in label_stack.iter_mut() {
                        // Capped: nested labels over a huge page
                        // must not grow buffers quadratically.
                        if buffer.len() < 4_096 {
                            buffer.push(' ');
                            buffer.push_str(text);
                        }
                    }
                    if let Some(option) = open_option.as_mut() {
                        if option.label.len() < 4_096 {
                            option.label.push(' ');
                            option.label.push_str(text);
                        }
                    } else if let Some(idx) = open_textarea {
                        if let Some(control) = form.controls.get_mut(idx)
                            && control.value.len() < MAX_TEXT_ANSWER_CHARS + 1
                        {
                            control.value.push_str(text);
                        }
                    } else if let Some(idx) = pending_following
                        && let Some(control) = form.controls.get_mut(idx)
                    {
                        if control.following_text.len() < 4_096
                            && !control.following_text.is_empty()
                            && !collapsed.is_empty()
                        {
                            control.following_text.push(' ');
                        }
                        if control.following_text.len() < 4_096 {
                            control.following_text.push_str(&collapsed);
                        }
                    }
                }
                if !collapsed.is_empty() && open_option.is_none() {
                    // Capped: preceding_text is cloned per control,
                    // so an uncapped page-sized text node would be
                    // copied once per control (parser DoS). A label
                    // this long is refused by check_label anyway.
                    last_text = collapsed.chars().take(MAX_LABEL_CHARS + 1).collect();
                }
            }
            _ => {}
        }
    }
    if let Some(mut form) = current.take() {
        finish_option(&mut form, open_select, &mut open_option);
        forms.push(form);
    }
    forms
}

// ---------------------------------------------------------------------
// Discovery: printed-message extraction and schema building
// ---------------------------------------------------------------------

/// Printed sentences (verbatim, whitespace-collapsed) containing
/// any of `needles`, from the page's visible text. Text is split
/// at block boundaries first, so a heading never merges into the
/// message printed under it.
fn printed_sentences(html: &str, needles: &[&str]) -> Vec<String> {
    let mut blocks: Vec<String> = Vec::new();
    let mut buffer = String::new();
    for event in scan(html) {
        match &event {
            Event::Text(text) => {
                buffer.push(' ');
                buffer.push_str(text);
            }
            Event::StartTag { name, .. } | Event::EndTag { name }
                if matches!(
                    name.as_str(),
                    "p" | "div"
                        | "td"
                        | "th"
                        | "tr"
                        | "li"
                        | "br"
                        | "form"
                        | "table"
                        | "ul"
                        | "ol"
                        | "section"
                        | "article"
                        | "header"
                        | "footer"
                        | "legend"
                        | "fieldset"
                        | "h1"
                        | "h2"
                        | "h3"
                        | "h4"
                        | "h5"
                        | "h6"
                ) =>
            {
                if !collapse(&buffer).is_empty() {
                    blocks.push(std::mem::take(&mut buffer));
                } else {
                    buffer.clear();
                }
            }
            _ => {}
        }
    }
    if !collapse(&buffer).is_empty() {
        blocks.push(buffer);
    }
    let mut out: Vec<String> = Vec::new();
    for block in &blocks {
        for sentence in block.split(['.', '!', '?', '\n']) {
            let sentence = collapse(sentence);
            if sentence.is_empty() || sentence.chars().count() > MAX_LABEL_CHARS {
                continue;
            }
            let lower = sentence.to_ascii_lowercase();
            if needles.iter().any(|needle| lower.contains(needle)) && !out.contains(&sentence) {
                out.push(sentence);
            }
        }
    }
    out
}

/// The already-submitted sentence, when the page prints one.
fn already_submitted_message(html: &str) -> Option<String> {
    printed_sentences(
        html,
        &["already submitted", "already given", "already recorded"],
    )
    .into_iter()
    .find(|sentence| {
        let lower = sentence.to_ascii_lowercase();
        // "not already submitted" is the opposite claim.
        !lower.contains("not already")
            && !lower.contains("n't already")
            && (lower.contains("feedback") || lower.contains("submitted"))
    })
}

fn role_for(label: &str, kind: FeedbackFieldKind) -> FeedbackFieldRole {
    let lower = label.to_ascii_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|n| lower.contains(n));
    if has(&["course", "subject"]) {
        FeedbackFieldRole::Course
    } else if has(&["faculty", "teacher"]) {
        FeedbackFieldRole::Faculty
    } else if has(&["remark", "comment", "suggestion"])
        || (kind == FeedbackFieldKind::Text && has(&["feedback"]))
    {
        FeedbackFieldRole::Remarks
    } else {
        FeedbackFieldRole::Question
    }
}

fn requiredness(label: &str, controls: &[&RawControl]) -> Requiredness {
    let lower = label.to_ascii_lowercase();
    let marked_required = label.contains('*')
        || controls
            .iter()
            .any(|c| c.required_attr || c.data_val_required || c.aria_required == Some(true));
    if marked_required {
        return Requiredness::Required;
    }
    let marked_optional = lower.contains("optional")
        || (!controls.is_empty() && controls.iter().all(|c| c.aria_required == Some(false)));
    if marked_optional {
        Requiredness::Optional
    } else {
        Requiredness::Unknown
    }
}

/// Printed label for a single control: `<label for>`, wrapping
/// label, then the text printed before it. Empty when the page
/// prints none — the caller refuses rather than invent one.
fn control_label(form: &RawForm, control: &RawControl) -> String {
    if !control.id.is_empty()
        && let Some(label) = form.labels_for.get(&control.id)
        && !label.is_empty()
    {
        return label.clone();
    }
    if let Some(idx) = control.wrapping_label
        && let Some(label) = form.label_texts.get(idx)
        && !label.is_empty()
    {
        // A wrapping label around a choice control is the option
        // label; around a text/select it is the field label.
        if !matches!(control.kind, RawKind::Radio | RawKind::Checkbox) {
            return label.clone();
        }
    }
    control.preceding_text.clone()
}

/// Printed option label for a radio/checkbox: `<label for>`,
/// wrapping label, then the text printed after it, then the
/// value itself as printed (a bare numeric scale prints its
/// numbers as values with no separate label text).
fn option_label(form: &RawForm, control: &RawControl) -> String {
    if !control.id.is_empty()
        && let Some(label) = form.labels_for.get(&control.id)
        && !label.is_empty()
    {
        return label.clone();
    }
    if let Some(idx) = control.wrapping_label
        && let Some(label) = form.label_texts.get(idx)
        && !label.is_empty()
    {
        return label.clone();
    }
    if !control.following_text.is_empty() {
        return control.following_text.clone();
    }
    control.value.clone()
}

fn check_label(label: &str, what: &str) -> WriteResult<()> {
    if label.is_empty() {
        return Err(discovery(format!(
            "{what} has no printed label; refusing to invent one"
        )));
    }
    if label.chars().count() > MAX_LABEL_CHARS {
        return Err(discovery(format!("{what} label exceeds the size cap")));
    }
    Ok(())
}

/// Build the schema from the one candidate form, or refuse.
fn build_schema(
    form: &RawForm,
    page_url: &str,
    origin: &Origin,
    printed_notices: Vec<String>,
) -> WriteResult<FeedbackFormSchema> {
    if let Some(enctype) = &form.enctype
        && !enctype.trim().is_empty()
        && !enctype
            .trim()
            .eq_ignore_ascii_case("application/x-www-form-urlencoded")
    {
        return Err(discovery("form enctype is not a plain form post; refusing"));
    }
    if form.controls_truncated {
        return Err(discovery(format!(
            "form prints more than {MAX_CONTROLS} controls; refusing an incomplete schema"
        )));
    }
    for control in &form.controls {
        if control.formaction.is_some() || control.submit_override {
            return Err(discovery(
                "a control overrides the form action/method/enctype/target                  (formaction/formmethod/formenctype/formtarget/form); refusing to guess its target",
            ));
        }
        if control.kind == RawKind::Forbidden {
            return Err(discovery(match control.input_type.as_str() {
                "file" => {
                    "form carries a file input this app cannot collect; refusing to submit around it"
                }
                "password" => {
                    "form carries a password input this app cannot collect; refusing to submit around it"
                }
                "image" => {
                    "form carries an image input this app cannot collect; refusing to submit around it"
                }
                _ => {
                    "form carries an input type this app cannot collect; refusing to submit around it"
                }
            }));
        }
    }
    let action = match &form.action {
        Some(action) if !action.trim().is_empty() => origin
            .resolve(page_url, action)
            .ok_or_else(|| discovery("form action is off the ERP origin"))?,
        _ => origin
            .resolve(page_url, page_url)
            .ok_or_else(|| discovery("form page is off the ERP origin"))?,
    };

    // Submit control: exactly one, or exactly one printed as the
    // submit action among several (draft/save buttons are not it).
    let submits: Vec<&RawControl> = form
        .controls
        .iter()
        .filter(|c| c.kind == RawKind::Submit && !c.disabled)
        .collect();
    let submit_label = |c: &RawControl| -> String {
        // An <input type=submit> is labelled by its value (the
        // text after it is the next question); a <button> by its
        // printed content.
        let printed = if c.input_type == "button" && !c.following_text.is_empty() {
            c.following_text.clone()
        } else {
            c.value.clone()
        };
        printed.to_ascii_lowercase()
    };
    let chosen_submit: Option<&RawControl> = match submits.len() {
        0 => {
            return Err(discovery("form prints no enabled submit control; refusing"));
        }
        1 => submits.first().copied(),
        _ => {
            let named: Vec<&RawControl> = submits
                .iter()
                .copied()
                .filter(|c| {
                    let label = submit_label(c);
                    label.contains("submit") && !label.contains("draft") && !label.contains("save")
                })
                .collect();
            match named.len() {
                1 => named.first().copied(),
                _ => {
                    return Err(discovery(format!(
                        "form prints {} submit controls with no single one \
                         labelled as the submit action; refusing to guess",
                        submits.len()
                    )));
                }
            }
        }
    };

    let mut fields: Vec<FeedbackField> = Vec::new();
    let mut hidden_fields: Vec<(String, String)> = Vec::new();
    let mut order: Vec<SchemaItem> = Vec::new();
    let mut submit_field: Option<(String, String)> = None;
    // Field index by served name, for radio/checkbox grouping.
    let mut group_index: BTreeMap<String, usize> = BTreeMap::new();

    for control in &form.controls {
        match control.kind {
            RawKind::Hidden => {
                if !control.disabled
                    && let Some(name) = &control.name
                {
                    order.push(SchemaItem::Hidden(hidden_fields.len()));
                    hidden_fields.push((name.clone(), control.value.clone()));
                }
            }
            RawKind::Submit => {
                if chosen_submit.is_some_and(|chosen| std::ptr::eq(chosen, control)) {
                    if let Some(name) = &control.name {
                        submit_field = Some((name.clone(), control.value.clone()));
                    }
                    order.push(SchemaItem::Submit);
                }
            }
            RawKind::Inert | RawKind::Forbidden => {}
            RawKind::Radio | RawKind::Checkbox => {
                if control.disabled {
                    continue;
                }
                let name = control
                    .name
                    .clone()
                    .ok_or_else(|| discovery("a choice control has no field name; refusing"))?;
                let option = FeedbackOption {
                    // A radio/checkbox with no value attribute
                    // submits "on" in a browser.
                    value: if control.value.is_empty() {
                        "on".to_string()
                    } else {
                        control.value.clone()
                    },
                    label: option_label(form, control),
                    disabled: false,
                };
                check_label(&option.label, "a printed option")?;
                if let Some(&idx) = group_index.get(&name) {
                    let Some(field) = fields.get_mut(idx) else {
                        return Err(discovery("choice group vanished"));
                    };
                    let expected = if control.kind == RawKind::Radio {
                        FeedbackFieldKind::SingleChoice
                    } else {
                        FeedbackFieldKind::MultiChoice
                    };
                    if field.kind != expected {
                        return Err(discovery(format!(
                            "field {name} mixes radio and checkbox controls; refusing"
                        )));
                    }
                    if field
                        .options
                        .iter()
                        .any(|existing| existing.value == option.value)
                    {
                        return Err(discovery(format!(
                            "field {name} prints an option value twice; refusing"
                        )));
                    }
                    if field.options.len() >= MAX_OPTIONS_PER_FIELD {
                        return Err(discovery(format!(
                            "field {name} prints more than {MAX_OPTIONS_PER_FIELD} options"
                        )));
                    }
                    field.options.push(option);
                    if control.checked {
                        field.prefilled = Some(match (expected, field.prefilled.take()) {
                            (
                                FeedbackFieldKind::MultiChoice,
                                Some(FeedbackAnswer::Choices(mut values)),
                            ) => {
                                values.push(control.value_or_on());
                                FeedbackAnswer::Choices(values)
                            }
                            (FeedbackFieldKind::MultiChoice, _) => {
                                FeedbackAnswer::Choices(vec![control.value_or_on()])
                            }
                            _ => FeedbackAnswer::Choice(control.value_or_on()),
                        });
                    }
                    field.unread_validation |= control.unread_validation;
                    // Required-ness can be marked on any member.
                    if requiredness(&field.label.clone(), &[control]) == Requiredness::Required {
                        field.requiredness = Requiredness::Required;
                    }
                } else {
                    if fields.len() >= MAX_FIELDS {
                        return Err(discovery(format!(
                            "form prints more than {MAX_FIELDS} fields"
                        )));
                    }
                    // The question is the text printed before the
                    // group's first control.
                    let label = control.preceding_text.clone();
                    check_label(&label, "a choice question")?;
                    let kind = if control.kind == RawKind::Radio {
                        FeedbackFieldKind::SingleChoice
                    } else {
                        FeedbackFieldKind::MultiChoice
                    };
                    let prefilled = control.checked.then(|| match kind {
                        FeedbackFieldKind::MultiChoice => {
                            FeedbackAnswer::Choices(vec![control.value_or_on()])
                        }
                        _ => FeedbackAnswer::Choice(control.value_or_on()),
                    });
                    group_index.insert(name.clone(), fields.len());
                    order.push(SchemaItem::Field(fields.len()));
                    fields.push(FeedbackField {
                        role: role_for(&label, kind),
                        requiredness: requiredness(&label, &[control]),
                        name,
                        label,
                        kind,
                        options: vec![option],
                        prefilled,
                        max_length: None,
                        unread_validation: control.unread_validation,
                    });
                }
            }
            RawKind::Select { multiple } => {
                if control.disabled {
                    continue;
                }
                let name = control
                    .name
                    .clone()
                    .ok_or_else(|| discovery("a select control has no field name; refusing"))?;
                if group_index.contains_key(&name) || fields.iter().any(|f| f.name == name) {
                    return Err(discovery(format!(
                        "field {name} is printed twice; refusing to guess which submits"
                    )));
                }
                if fields.len() >= MAX_FIELDS {
                    return Err(discovery(format!(
                        "form prints more than {MAX_FIELDS} fields"
                    )));
                }
                if control.options.is_empty() || control.options.len() > MAX_OPTIONS_PER_FIELD {
                    return Err(discovery(format!(
                        "select field {name} prints {} options; refusing",
                        control.options.len()
                    )));
                }
                let label = control_label(form, control);
                check_label(&label, "a select field")?;
                let options: Vec<FeedbackOption> = control
                    .options
                    .iter()
                    .map(|opt| FeedbackOption {
                        value: opt.value.clone().unwrap_or_else(|| opt.label.clone()),
                        label: opt.label.clone(),
                        disabled: opt.disabled,
                    })
                    .collect();
                for option in &options {
                    // A blank placeholder option (empty value,
                    // empty label) is a printed choice, not drift.
                    if !(option.value.is_empty() && option.label.is_empty()) {
                        check_label(&option.label, "a printed option")?;
                    }
                }
                let mut seen_values: Vec<&str> = Vec::new();
                for option in &options {
                    if seen_values.contains(&option.value.as_str()) {
                        return Err(discovery(format!(
                            "field {name} prints an option value twice; refusing"
                        )));
                    }
                    seen_values.push(option.value.as_str());
                }
                let selected: Vec<String> = control
                    .options
                    .iter()
                    .zip(&options)
                    .filter(|(raw, opt)| raw.selected && !opt.disabled)
                    .map(|(_, opt)| opt.value.clone())
                    .collect();
                let kind = if multiple {
                    FeedbackFieldKind::MultiChoice
                } else {
                    FeedbackFieldKind::SingleChoice
                };
                let prefilled = if multiple {
                    (!selected.is_empty()).then_some(FeedbackAnswer::Choices(selected))
                } else if let Some(last) = selected.last() {
                    // Single-select: the last selected option wins
                    // in a browser, not the first.
                    Some(FeedbackAnswer::Choice(last.clone()))
                } else {
                    // A browser submits the first enabled option
                    // when none is marked selected.
                    options
                        .iter()
                        .find(|opt| !opt.disabled)
                        .map(|opt| FeedbackAnswer::Choice(opt.value.clone()))
                };
                group_index.insert(name.clone(), fields.len());
                order.push(SchemaItem::Field(fields.len()));
                fields.push(FeedbackField {
                    role: role_for(&label, kind),
                    requiredness: requiredness(&label, &[control]),
                    name,
                    label,
                    kind,
                    options,
                    prefilled,
                    max_length: None,
                    unread_validation: control.unread_validation,
                });
            }
            RawKind::Text | RawKind::TextArea => {
                if control.readonly && !control.disabled {
                    // Readonly is the ERP's printed fact: it
                    // travels exactly as served, never editable.
                    if let Some(name) = &control.name {
                        order.push(SchemaItem::Hidden(hidden_fields.len()));
                        hidden_fields.push((name.clone(), control.value.clone()));
                    }
                    continue;
                }
                if control.disabled || control.input_type == "date" {
                    // A disabled text field is printed information,
                    // not an answer. A date input's semantics are
                    // unread here; refuse below if enabled.
                    if !control.disabled {
                        return Err(discovery(
                            "form carries a date input; refusing to guess its format",
                        ));
                    }
                    continue;
                }
                let name = control
                    .name
                    .clone()
                    .ok_or_else(|| discovery("a text control has no field name; refusing"))?;
                if fields.iter().any(|f| f.name == name) {
                    return Err(discovery(format!(
                        "field {name} is printed twice; refusing to guess which submits"
                    )));
                }
                if fields.len() >= MAX_FIELDS {
                    return Err(discovery(format!(
                        "form prints more than {MAX_FIELDS} fields"
                    )));
                }
                let label = control_label(form, control);
                let label = if label.is_empty() && !control.placeholder.is_empty() {
                    control.placeholder.clone()
                } else {
                    label
                };
                check_label(&label, "a text field")?;
                let prefilled = {
                    let value = collapse(&control.value);
                    (!value.is_empty()).then_some(FeedbackAnswer::Text(control.value.clone()))
                };
                group_index.insert(name.clone(), fields.len());
                order.push(SchemaItem::Field(fields.len()));
                fields.push(FeedbackField {
                    role: role_for(&label, FeedbackFieldKind::Text),
                    requiredness: requiredness(&label, &[control]),
                    name,
                    label,
                    kind: FeedbackFieldKind::Text,
                    options: Vec::new(),
                    prefilled,
                    max_length: control.max_length,
                    unread_validation: control.unread_validation,
                });
            }
        }
    }

    if fields.is_empty() {
        return Err(discovery("form prints no answerable fields; refusing"));
    }
    Ok(FeedbackFormSchema {
        action,
        fields,
        hidden_fields,
        submit_field,
        order,
        printed_notices,
    })
}

impl RawControl {
    fn value_or_on(&self) -> String {
        if self.value.is_empty() {
            "on".to_string()
        } else {
            self.value.clone()
        }
    }
}

/// Discover the Feedback Submission page state from its served
/// HTML. `page_url` is the URL the page came from (menu-resolved,
/// session-encrypted; used only to resolve the form action
/// on-origin, never stored in the schema's `Debug`).
pub fn discover_feedback_page(
    html: &str,
    page_url: &str,
    origin: &Origin,
) -> WriteResult<FeedbackPageState> {
    if html.len() > MAX_RESPONSE_BODY_BYTES {
        return Err(discovery("page exceeds the response size cap"));
    }
    if page_has_login_form(html) {
        return Err(discovery(
            "the login form was served instead of the feedback form \
             (session expired?); refusing",
        ));
    }
    let forms = collect_forms(html);
    // Payment-shaped forms refuse by type, wherever they appear:
    // feedback submission never routes through payment.
    for form in &forms {
        let action = form
            .action
            .as_deref()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let labels: Vec<String> = form
            .controls
            .iter()
            .map(|c| {
                format!(
                    "{} {} {} {}",
                    c.name.as_deref().unwrap_or_default(),
                    c.preceding_text,
                    c.following_text,
                    c.value
                )
                .to_ascii_lowercase()
            })
            .collect();
        let payment_shaped = [
            "payment", "paynow", "pay-now", "pay_now", "checkout", "hdfc", "gateway",
        ]
        .iter()
        .any(|needle| action.contains(needle))
            || labels.iter().any(|label| {
                [
                    "pay now",
                    "card number",
                    "cardnumber",
                    "card_number",
                    "credit card",
                    "debit card",
                    "cvv",
                    "upi id",
                    "amount payable",
                    "online payment",
                ]
                .iter()
                .any(|needle| label.contains(needle))
            });
        if payment_shaped {
            return Err(discovery(
                "a payment-shaped form was served on the feedback page; \
                 refusing (payment is never part of feedback)",
            ));
        }
    }

    let candidates: Vec<&RawForm> = forms
        .iter()
        .filter(|form| !form.answerable().is_empty())
        .collect();
    let post_candidates: Vec<&RawForm> = candidates
        .iter()
        .copied()
        .filter(|form| {
            form.method
                .as_deref()
                .is_some_and(|method| method.eq_ignore_ascii_case("post"))
        })
        .collect();

    if post_candidates.len() > 1 {
        return Err(discovery(format!(
            "page prints {} candidate feedback forms; refusing to guess which submits",
            post_candidates.len()
        )));
    }
    let Some(form) = post_candidates.first().copied() else {
        if !candidates.is_empty() {
            return Err(discovery(
                "the feedback form does not submit by POST; refusing \
                 to put answers in a URL",
            ));
        }
        if let Some(message) = already_submitted_message(html) {
            return Ok(FeedbackPageState::AlreadySubmitted {
                printed_message: message,
            });
        }
        return Err(discovery(
            "no feedback form and no already-submitted message on the page",
        ));
    };

    let answerable = form.answerable();
    if answerable.iter().all(|c| c.disabled) {
        if let Some(message) = already_submitted_message(html) {
            return Ok(FeedbackPageState::AlreadySubmitted {
                printed_message: message,
            });
        }
        let printed_message =
            printed_sentences(html, &["feedback", "closed", "not available", "submitted"])
                .into_iter()
                .next();
        return Ok(FeedbackPageState::ReadOnly { printed_message });
    }

    let notices: Vec<String> = already_submitted_message(html).into_iter().collect();
    Ok(FeedbackPageState::Form(build_schema(
        form, page_url, origin, notices,
    )?))
}

// ---------------------------------------------------------------------
// Confirmation: validate answers, build the one POST
// ---------------------------------------------------------------------

/// One confirmation-screen line: printed label → chosen printed
/// option label / entered text. `None` display = left blank
/// (only possible for a printed-optional field).
#[derive(Clone, PartialEq, Eq)]
pub struct FeedbackSummaryLine {
    pub label: String,
    pub display: Option<String>,
}

impl fmt::Debug for FeedbackSummaryLine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FeedbackSummaryLine")
            .field("label", &self.label)
            .field(
                "display_chars",
                &self.display.as_ref().map(|d| d.chars().count()),
            )
            .finish()
    }
}

/// A confirmed submission, ready for its one POST. Not `Clone`:
/// one confirmation cannot fan out into two sends, and the spent
/// flag makes even a shared reference single-use.
pub struct PreparedFeedback {
    action: String,
    pairs: Vec<(String, String)>,
    summary: Vec<FeedbackSummaryLine>,
    spent: Mutex<bool>,
}

impl fmt::Debug for PreparedFeedback {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Answers and hidden values never appear in Debug.
        f.debug_struct("PreparedFeedback")
            .field("pair_count", &self.pairs.len())
            .field("summary_lines", &self.summary.len())
            .finish_non_exhaustive()
    }
}

impl FeedbackFormSchema {
    /// Validate the student's answers against the discovered
    /// schema and build the single submission. `answers` is keyed
    /// by served field name; a field with a prefilled default and
    /// no explicit answer keeps its printed default (shown in the
    /// summary). Demo mode refuses here, before any request
    /// exists.
    pub fn prepare(
        &self,
        mode: FeedbackMode,
        answers: &BTreeMap<String, FeedbackAnswer>,
    ) -> WriteResult<PreparedFeedback> {
        if mode == FeedbackMode::Demo {
            return Err(FeedbackWriteError::DemoSubmitDisabled);
        }
        let mut problems: Vec<String> = Vec::new();
        for name in answers.keys() {
            if !self.fields.iter().any(|field| &field.name == name) {
                problems.push(format!(
                    "answer names field {name}, which the form never printed"
                ));
            }
        }

        // Effective answer per field, validated.
        let mut effective: Vec<Option<FeedbackAnswer>> = Vec::with_capacity(self.fields.len());
        for field in &self.fields {
            if field.unread_validation {
                problems.push(format!(
                    "\"{}\" carries a validation rule the app cannot read; \
                     refusing to guess what it demands",
                    field.label
                ));
            }
            let answer = answers
                .get(&field.name)
                .cloned()
                .or_else(|| field.prefilled.clone());
            let answered = match &answer {
                None => false,
                Some(FeedbackAnswer::Choice(value)) => !value.is_empty(),
                Some(FeedbackAnswer::Choices(values)) => !values.is_empty(),
                Some(FeedbackAnswer::Text(text)) => !text.trim().is_empty(),
            };
            if !answered {
                match field.requiredness {
                    Requiredness::Required => problems.push(format!(
                        "\"{}\" is printed as required but has no answer",
                        field.label
                    )),
                    Requiredness::Unknown => problems.push(format!(
                        "\"{}\" does not print whether it is required; \
                         refusing to guess — answer it or submit on the ERP",
                        field.label
                    )),
                    Requiredness::Optional => {}
                }
                effective.push(None);
                continue;
            }
            let Some(answer) = answer else {
                effective.push(None);
                continue;
            };
            match (field.kind, &answer) {
                (FeedbackFieldKind::SingleChoice, FeedbackAnswer::Choice(value)) => {
                    match field.options.iter().find(|opt| &opt.value == value) {
                        None => problems.push(format!(
                            "\"{}\": that value is not one of the printed options",
                            field.label
                        )),
                        Some(option) if option.disabled => problems.push(format!(
                            "\"{}\": option \"{}\" is printed disabled",
                            field.label, option.label
                        )),
                        Some(_) => {}
                    }
                }
                (FeedbackFieldKind::MultiChoice, FeedbackAnswer::Choices(values)) => {
                    let mut seen: Vec<&String> = Vec::new();
                    for value in values {
                        if seen.contains(&value) {
                            problems.push(format!("\"{}\": a value was chosen twice", field.label));
                        }
                        seen.push(value);
                        match field.options.iter().find(|opt| &opt.value == value) {
                            None => problems.push(format!(
                                "\"{}\": that value is not one of the printed options",
                                field.label
                            )),
                            Some(option) if option.disabled => problems.push(format!(
                                "\"{}\": option \"{}\" is printed disabled",
                                field.label, option.label
                            )),
                            Some(_) => {}
                        }
                    }
                }
                (FeedbackFieldKind::Text, FeedbackAnswer::Text(text)) => {
                    let cap = field
                        .max_length
                        .unwrap_or(MAX_TEXT_ANSWER_CHARS)
                        .min(MAX_TEXT_ANSWER_CHARS);
                    if text.chars().count() > cap {
                        problems.push(format!(
                            "\"{}\" answer exceeds the {cap}-character limit",
                            field.label
                        ));
                    }
                    if text
                        .chars()
                        .any(|c| c.is_control() && c != '\n' && c != '\t')
                    {
                        problems.push(format!(
                            "\"{}\" answer contains control characters",
                            field.label
                        ));
                    }
                }
                _ => problems.push(format!(
                    "\"{}\" answer shape does not match the printed control",
                    field.label
                )),
            }
            effective.push(Some(answer));
        }
        if !problems.is_empty() {
            return Err(FeedbackWriteError::Validation(problems));
        }

        // POST pairs in served order, exactly as a browser sends
        // them: hidden tokens, answered fields (text/select always
        // present, radio only when chosen, checkbox per chosen
        // value), the chosen submit control.
        let mut pairs: Vec<(String, String)> = Vec::new();
        for item in &self.order {
            match item {
                SchemaItem::Hidden(idx) => {
                    if let Some((name, value)) = self.hidden_fields.get(*idx) {
                        pairs.push((name.clone(), value.clone()));
                    }
                }
                SchemaItem::Submit => {
                    if let Some((name, value)) = &self.submit_field {
                        pairs.push((name.clone(), value.clone()));
                    }
                }
                SchemaItem::Field(idx) => {
                    let (Some(field), Some(answer)) = (self.fields.get(*idx), effective.get(*idx))
                    else {
                        continue;
                    };
                    match (field.kind, answer) {
                        (_, Some(FeedbackAnswer::Choice(value))) => {
                            pairs.push((field.name.clone(), value.clone()));
                        }
                        (_, Some(FeedbackAnswer::Choices(values))) => {
                            for value in values {
                                pairs.push((field.name.clone(), value.clone()));
                            }
                        }
                        (_, Some(FeedbackAnswer::Text(text))) => {
                            pairs.push((field.name.clone(), text.clone()));
                        }
                        (FeedbackFieldKind::Text, None) => {
                            pairs.push((field.name.clone(), String::new()));
                        }
                        (FeedbackFieldKind::SingleChoice, None)
                            if field.options.iter().any(|opt| opt.value.is_empty()) =>
                        {
                            // Printed-optional select left on its
                            // blank option: a browser sends it empty.
                            pairs.push((field.name.clone(), String::new()));
                        }
                        _ => {}
                    }
                }
            }
        }

        let summary = self
            .fields
            .iter()
            .zip(&effective)
            .map(|(field, answer)| FeedbackSummaryLine {
                label: field.label.clone(),
                display: match answer {
                    None => None,
                    Some(FeedbackAnswer::Choice(value)) => field
                        .options
                        .iter()
                        .find(|opt| &opt.value == value)
                        .map(|opt| opt.label.clone()),
                    Some(FeedbackAnswer::Choices(values)) => Some(
                        values
                            .iter()
                            .filter_map(|value| {
                                field
                                    .options
                                    .iter()
                                    .find(|opt| &opt.value == value)
                                    .map(|opt| opt.label.as_str())
                            })
                            .collect::<Vec<_>>()
                            .join(", "),
                    ),
                    Some(FeedbackAnswer::Text(text)) => Some(text.clone()),
                },
            })
            .collect();

        Ok(PreparedFeedback {
            action: self.action.clone(),
            pairs,
            summary,
            spent: Mutex::new(false),
        })
    }
}

/// What the one POST's outcome is known to be. Only printed
/// wording makes it `Submitted` or `Rejected`; everything else is
/// honestly `Unknown` (read the status back, never auto-retry).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeedbackOutcome {
    /// The ERP printed a success / already-submitted message,
    /// verbatim.
    Submitted { printed_message: String },
    /// The ERP printed a rejection/validation message, verbatim.
    Rejected { printed_message: String },
    /// No request bytes left the device; nothing was submitted.
    /// Still terminal for this confirmation — re-confirm to retry.
    NeverSent,
    /// The POST may have reached the ERP but its outcome cannot
    /// be read (timeout, redirect, 5xx, login bounce, unrecognised
    /// page). Never auto-retried; read the feedback status back.
    Unknown { reason: String },
}

impl PreparedFeedback {
    /// Confirmation-screen lines, printed labels → chosen printed
    /// option labels / entered text.
    pub fn summary(&self) -> &[FeedbackSummaryLine] {
        &self.summary
    }

    /// Send the one POST. `session_headers` carries the signed-in
    /// session's cookie/referer from the client hop; header values
    /// are never logged or echoed. A second call — concurrent or
    /// after any outcome — refuses with
    /// [`FeedbackWriteError::AlreadySpent`] and sends nothing.
    pub async fn submit<T: Transport>(
        &self,
        transport: &T,
        session_headers: Vec<(String, String)>,
    ) -> WriteResult<FeedbackOutcome> {
        // The central switch first, before the confirmation is spent.
        if !crate::write_submit_allowed() {
            return Err(FeedbackWriteError::SubmitDisabled);
        }
        {
            let mut spent = self
                .spent
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if *spent {
                return Err(FeedbackWriteError::AlreadySpent);
            }
            *spent = true;
        }
        let pair_refs: Vec<(&str, &str)> = self
            .pairs
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        let mut request = Request::form(self.action.clone(), &pair_refs).once();
        for (name, value) in session_headers {
            request = request.header(name, value);
        }
        let response = match transport.send(request, MAX_RESPONSE_BODY_BYTES).await {
            Ok(response) => response,
            Err(error) => {
                return Ok(match error.kind {
                    TransportErrorKind::NeverSent | TransportErrorKind::InvalidRequest => {
                        FeedbackOutcome::NeverSent
                    }
                    TransportErrorKind::SentUnknown | TransportErrorKind::TooLarge => {
                        FeedbackOutcome::Unknown {
                            reason: "the submit may have reached the ERP; \
                                     check the feedback status before trying again"
                                .to_string(),
                        }
                    }
                });
            }
        };
        if !response.within_caps(MAX_RESPONSE_BODY_BYTES) {
            return Ok(FeedbackOutcome::Unknown {
                reason: "the ERP's answer was too large to read; \
                         check the feedback status before trying again"
                    .to_string(),
            });
        }
        Ok(classify_submit_response(response.status, &response.body))
    }
}

/// Classify the POST response. Printed wording decides; status
/// alone never claims success.
fn classify_submit_response(status: u16, body: &[u8]) -> FeedbackOutcome {
    if (300..400).contains(&status) {
        return FeedbackOutcome::Unknown {
            reason: format!(
                "the ERP answered the submit with a redirect (HTTP {status}); \
                 check the feedback status before trying again"
            ),
        };
    }
    if !(200..300).contains(&status) {
        return FeedbackOutcome::Unknown {
            reason: format!(
                "the ERP answered the submit with HTTP {status}; \
                 check the feedback status before trying again"
            ),
        };
    }
    let html = String::from_utf8_lossy(body);
    if page_has_login_form(&html) {
        return FeedbackOutcome::Unknown {
            reason: "the session expired around the submit; \
                     check the feedback status before trying again"
                .to_string(),
        };
    }
    let already = already_submitted_message(&html);
    let success = printed_sentences(
        &html,
        &[
            "successfully submitted",
            "submitted successfully",
            "feedback submitted",
            "successfully recorded",
            "thank you for your feedback",
            "feedback has been submitted",
            "feedback has been recorded",
        ],
    );
    let success = success.into_iter().find(|sentence| {
        let lower = sentence.to_ascii_lowercase();
        !lower.contains("not successfully") && !lower.contains("not submitted")
    });
    let rejection = printed_sentences(
        &html,
        &[
            "please select",
            "please enter",
            "is required",
            "required field",
            "validation failed",
            "could not be submitted",
            "not submitted",
        ],
    );
    let rejection = rejection.into_iter().next();
    // Success wording beside validation wording (a banner for
    // another course over a re-printed form) proves neither:
    // claiming Submitted there would tell the student a rejected
    // feedback landed.
    if (already.is_some() || success.is_some()) && rejection.is_some() {
        return FeedbackOutcome::Unknown {
            reason: "the ERP's answer carries both success and validation wording; \
                     check the feedback status before trying again"
                .to_string(),
        };
    }
    if let Some(message) = already.or(success) {
        return FeedbackOutcome::Submitted {
            printed_message: message,
        };
    }
    if let Some(message) = rejection {
        return FeedbackOutcome::Rejected {
            printed_message: message,
        };
    }
    FeedbackOutcome::Unknown {
        reason: "the ERP's answer to the submit could not be read; \
                 check the feedback status before trying again"
            .to_string(),
    }
}
