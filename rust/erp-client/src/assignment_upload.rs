//! Assignment Upload write path (Kunal's order, 22 Dec 2026:
//! submit-wale kaam app se asli submit hon; payment kabhi nahi;
//! asli submit test me bilkul nahi — mock only).
//!
//! Real known (docs/REAL-STRUCTURE-ANALYSIS-22DEC.md): the menu
//! carries `Academic > Student Related > Assignment Upload` and
//! `> Assignment Marks`. The upload form itself — fields, file
//! rules, post-submit behaviour — was **not captured**. So nothing
//! here invents a field name, a file type or a size limit: the
//! served form is the source of truth, exactly like login-form
//! discovery (`crate::login`).
//!
//! - **Discovery** ([`discover_assignment_upload_form`]): the one
//!   form carrying a file input, read as served — action (origin
//!   pinned), method, enctype, hidden fields, subject/assignment
//!   selects with their printed options, text/radio/checkbox
//!   fields, the file field and its `accept` attribute, and the
//!   constraints the page itself prints ("max 5 MB", "only PDF").
//!   Anything ambiguous — no file form, two file forms, two file
//!   inputs, a GET form, a non-multipart enctype, a password or
//!   payment-shaped field, a select served with no usable options
//!   (a subject→assignment cascade we have not captured) — is
//!   drift and refuses. The app never guesses a submission shape.
//! - **Caps, both**: a file must satisfy the form's printed rule
//!   (size and/or types, when printed) *and* the app's hard safety
//!   cap ([`HARD_MAX_FILE_BYTES`], [`HARD_DENIED_EXTENSIONS`]).
//!   When the page prints no rule, none is invented — the hard cap
//!   alone applies and [`AssignmentUploadForm::printed_constraints_found`]
//!   says so, so the UI can be honest about it.
//! - **One confirmation = one POST**: [`AssignmentUploadSession`]
//!   holds the prepared upload; confirming consumes it and sends
//!   exactly one multipart POST with `retry = false`. A second
//!   confirm (double-tap, replayed UI event) refuses before any
//!   request. There is no retry API.
//! - **Unknown outcome is terminal**: a sent-but-unconfirmed POST
//!   (timeout, dropped connection, 5xx, an unfollowed redirect, a
//!   session-expiry bounce, an unrecognised 200) ends as
//!   [`AssignmentUploadOutcome::Unconfirmed`] — the student checks
//!   Assignment Marks in the ERP. Nothing resubmits for them.
//!   Only a provably never-sent POST
//!   ([`AssignmentUploadOutcome::NotSent`]) may be prepared again,
//!   and only as a fresh, user-initiated confirmation.
//! - **Demo accounts never submit**: preparation refuses for a
//!   demo account before any validation or request.
//! - **Payment never**: navigation is by the Assignment Upload
//!   menu label only, and a form carrying payment-shaped fields
//!   refuses as drift.
//!
//! The caller owns session mechanics this module deliberately
//! does not duplicate: resolving the menu label through
//! [`crate::MenuMap`], GET-ing the page, and expiry handling. This
//! module takes the served HTML, then the transport + jar + origin
//! for the single POST. Form actions, hidden token values and file
//! bytes never appear in `Debug` or error text.

use std::fmt;

use erp_proto::http::{MAX_RESPONSE_BODY_BYTES, Method, Request};

use crate::cookies::CookieJar;
use crate::html::{Event, normalise_label, scan, visible_text};
use crate::login::page_has_login_form;
use crate::transport::{Transport, TransportErrorKind};
use crate::url::Origin;

/// Menu path of the upload page (recon-verified label; the href is
/// session-encrypted and resolved per session by label, never
/// stored). Assignment Marks is the read-back the student checks
/// after an unconfirmed outcome.
pub const ASSIGNMENT_UPLOAD_MENU_SECTION: &str = "Academic";
pub const ASSIGNMENT_UPLOAD_MENU_SUBSECTION: &str = "Student Related";
pub const ASSIGNMENT_UPLOAD_MENU_LABEL: &str = "Assignment Upload";
pub const ASSIGNMENT_MARKS_MENU_LABEL: &str = "Assignment Marks";

/// App hard safety cap on one uploaded file. This is **our** cap,
/// not an ERP rule: the ERP's printed limit (when it prints one)
/// applies on top of it, and the smaller of the two wins. It
/// exists so a mis-picked video cannot become a multi-hundred-MB
/// in-memory multipart body.
pub const HARD_MAX_FILE_BYTES: usize = 25 * 1024 * 1024;

/// Extensions the app never uploads, whatever the page prints.
/// Narrow on purpose: code archives (zip, jar) are legitimate
/// assignment material and stay allowed when the form allows them;
/// native executables/installers are not assignment material.
pub const HARD_DENIED_EXTENSIONS: &[&str] = &[
    "exe", "dll", "msi", "scr", "com", "cpl", "bat", "cmd", "ps1", "vbs", "vbe", "jse", "wsf",
    "wsh", "reg", "hta",
];

/// Most user fields / hidden fields / options discovery accepts.
/// A form past these is not the assignment form; it is drift.
const MAX_FIELDS: usize = 64;
const MAX_HIDDEN_FIELDS: usize = 64;
const MAX_OPTIONS_PER_FIELD: usize = 512;
/// Hard cap on one text field's value when the form prints no
/// `maxlength`.
const HARD_MAX_TEXT_CHARS: usize = 4_000;
/// Longest filename sent in the multipart part.
const MAX_FILENAME_CHARS: usize = 180;

/// Why discovery, preparation or confirmation refused. Messages
/// carry field labels only — never values, tokens or file names.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AssignmentUploadError {
    /// The served page is not a form this path can submit safely.
    /// Layout drift or an uncaptured shape; never a guess.
    #[error("couldn't read the ERP Assignment Upload form: {0}")]
    Drift(String),
    /// The student's selection/file does not satisfy the form.
    #[error("{0}")]
    Invalid(String),
    /// Demo accounts never submit.
    #[error("assignment upload is disabled on the demo account")]
    DemoDisabled,
    /// Submit is turned off app-wide (`WRITE_SUBMIT_ENABLED`).
    #[error("submitting is turned off in MITAOE Mate for now; nothing was submitted")]
    SubmitDisabled,
    /// This session already confirmed (or cancelled): a second
    /// submission from the same preparation is impossible.
    #[error("this assignment upload was already confirmed; prepare it again to submit")]
    AlreadyConfirmed,
}

fn drift(detail: impl Into<String>) -> AssignmentUploadError {
    AssignmentUploadError::Drift(detail.into())
}

fn invalid(detail: impl Into<String>) -> AssignmentUploadError {
    AssignmentUploadError::Invalid(detail.into())
}

/// The constraints the page itself prints. `None`/empty means the
/// page printed no such rule — never filled in by assumption.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrintedConstraints {
    /// Smallest printed size limit, in bytes, when the page
    /// prints one ("max 5 MB", "should not exceed 2 MB"). The
    /// smallest wins: the upload must satisfy every printed rule.
    pub max_bytes: Option<usize>,
    /// Printed allowed extensions, lowercased, no dot
    /// ("only PDF, DOCX" → `["pdf", "docx"]`).
    pub allowed_extensions: Vec<String>,
    /// The printed sentences the rules were read from, verbatim
    /// (trimmed, capped), for the confirmation UI to show.
    pub notes: Vec<String>,
}

/// One printed choice of a select/radio field, as served.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldOption {
    pub value: String,
    pub label: String,
    pub disabled: bool,
}

/// The kind of user field the served form carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UploadFieldKind {
    Select,
    Text,
    TextArea,
    Radio,
    Checkbox,
}

/// One user-fillable field (subject, assignment, title, …), as
/// served. Hidden fields are not user fields and never appear
/// here; they ride along exactly as served.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadField {
    pub name: String,
    /// Printed label for the UI (label element, aria-label,
    /// placeholder, or a humanised field name — in that order).
    pub label: String,
    pub kind: UploadFieldKind,
    pub required: bool,
    /// Printed choices for select/radio; empty otherwise.
    pub options: Vec<FieldOption>,
    /// Served `maxlength`, when printed on the control.
    pub max_length: Option<usize>,
    /// Value the form was served with (pre-selected option,
    /// pre-filled text), when any.
    pub initial: Option<String>,
    /// The value a checked checkbox submits (served `value`, or
    /// the HTML default `on`). Only for checkboxes.
    pub checkbox_value: Option<String>,
}

/// The Assignment Upload form as served. In-memory only: the
/// action URL and hidden token values are session-scoped and
/// never persisted or logged (`Debug` shows field names only).
#[derive(Clone, PartialEq, Eq)]
pub struct AssignmentUploadForm {
    action: String,
    pub file_field: String,
    pub file_label: String,
    /// Raw `accept` tokens as served (`.pdf`, `application/pdf`,
    /// `image/*`), lowercased. Empty when the form prints none.
    pub accept: Vec<String>,
    pub fields: Vec<UploadField>,
    hidden_fields: Vec<(String, String)>,
    submit_field: Option<(String, String)>,
    pub constraints: PrintedConstraints,
}

impl AssignmentUploadForm {
    /// True when the page printed a size and/or type rule. False
    /// means no rule was printed and none was invented: only the
    /// app hard cap applies, and the UI should say so.
    pub fn printed_constraints_found(&self) -> bool {
        self.constraints.max_bytes.is_some() || !self.constraints.allowed_extensions.is_empty()
    }

    /// The effective size cap: the smaller of the printed rule
    /// and the app hard cap.
    pub fn effective_max_bytes(&self) -> usize {
        self.constraints
            .max_bytes
            .map_or(HARD_MAX_FILE_BYTES, |printed| {
                printed.min(HARD_MAX_FILE_BYTES)
            })
    }
}

impl fmt::Debug for AssignmentUploadForm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AssignmentUploadForm")
            .field("file_field", &self.file_field)
            .field("accept", &self.accept)
            .field(
                "fields",
                &self
                    .fields
                    .iter()
                    .map(|f| f.name.as_str())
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
            .field("constraints", &self.constraints)
            .finish_non_exhaustive()
    }
}

// ---- discovery ---------------------------------------------------

#[derive(Default)]
struct RawControl {
    tag: String,
    input_type: String,
    name: Option<String>,
    id: String,
    value: String,
    checked: bool,
    disabled: bool,
    readonly: bool,
    formaction: Option<String>,
    /// formmethod/formenctype/formtarget/form present.
    submit_override: bool,
    /// An option was marked selected (even disabled/blank).
    selected_any: bool,
    required: bool,
    accept: String,
    placeholder: String,
    aria_label: String,
    max_length: Option<usize>,
    options: Vec<FieldOption>,
    text: String,
}

#[derive(Default)]
struct RawForm {
    action: Option<String>,
    method: Option<String>,
    enctype: Option<String>,
    controls: Vec<RawControl>,
    /// label[for] → printed text.
    labels_for: Vec<(String, String)>,
    /// Control name → wrapping <label> text.
    wrapping_labels: Vec<(String, String)>,
}

/// Read the Assignment Upload form from the served page. See the
/// module docs for every refusal; all of them are drift, never a
/// guessed submission.
pub fn discover_assignment_upload_form(
    html: &str,
    page_url: &str,
    origin: &Origin,
) -> Result<AssignmentUploadForm, AssignmentUploadError> {
    if html.len() > MAX_RESPONSE_BODY_BYTES {
        return Err(drift("page exceeds the response size cap"));
    }
    let events = scan(html);
    let forms = collect_forms(&events);
    let with_file: Vec<&RawForm> = forms
        .iter()
        .filter(|form| {
            form.controls
                .iter()
                .any(|c| c.tag == "input" && c.input_type == "file")
        })
        .collect();
    let form = match with_file.as_slice() {
        [] => return Err(drift("no file upload form on the page")),
        [only] => *only,
        _ => return Err(drift("more than one file upload form on the page")),
    };

    let method = form.method.as_deref().unwrap_or_default();
    if !method.eq_ignore_ascii_case("post") {
        return Err(drift("upload form does not submit by POST"));
    }
    let enctype = form.enctype.as_deref().unwrap_or_default();
    if !enctype.trim().eq_ignore_ascii_case("multipart/form-data") {
        return Err(drift(
            "upload form is not multipart/form-data; file mechanics uncaptured",
        ));
    }
    let action_raw = form.action.as_deref().unwrap_or_default().trim();
    let action = if action_raw.is_empty() {
        origin.resolve(page_url, page_url)
    } else {
        origin.resolve(page_url, action_raw)
    }
    .ok_or_else(|| drift("upload form action leaves the ERP origin; refused"))?;
    // Payment never: the action itself must not be a payment
    // endpoint, whatever the fields look like.
    if is_payment_shaped(&action.to_ascii_lowercase()) {
        return Err(drift(
            "upload form action looks like a payment endpoint; payment is never submitted from the app",
        ));
    }

    let file_controls: Vec<&RawControl> = form
        .controls
        .iter()
        .filter(|c| c.tag == "input" && c.input_type == "file")
        .collect();
    let file_control = match file_controls.as_slice() {
        [only] => *only,
        _ => return Err(drift("upload form carries more than one file field")),
    };
    if file_control.disabled {
        return Err(drift("the file field is disabled on the served form"));
    }
    let file_field = file_control
        .name
        .clone()
        .filter(|name| valid_field_name(name))
        .ok_or_else(|| drift("the file field has no usable name"))?;

    if form.controls.len() > 1_024 {
        return Err(drift("upload form carries implausibly many controls"));
    }
    // Several enabled submit controls (Save Draft vs Submit):
    // which one uploads is a guess, so it is drift.
    let enabled_submits = form
        .controls
        .iter()
        .filter(|c| {
            !c.disabled
                && ((c.tag == "input" && c.input_type == "submit")
                    || (c.tag == "button"
                        && !matches!(c.input_type.as_str(), "button" | "reset" | "menu")))
        })
        .count();
    if enabled_submits > 1 {
        return Err(drift(
            "upload form prints several submit controls; refusing to guess which one uploads",
        ));
    }
    let mut fields: Vec<UploadField> = Vec::new();
    let mut hidden_fields: Vec<(String, String)> = Vec::new();
    let mut submit_field: Option<(String, String)> = None;
    for control in &form.controls {
        if !control.disabled && (control.formaction.is_some() || control.submit_override) {
            return Err(drift(
                "a control overrides the form action/method/enctype/target                  (formaction/formmethod/formenctype/formtarget/form); its mechanics are uncaptured",
            ));
        }
        if control.tag == "input" && control.input_type == "file" {
            continue;
        }
        if control.disabled {
            // Browsers never submit disabled controls; sending a
            // disabled hidden/select value would submit a form
            // shape the ERP never offered this student.
            continue;
        }
        let hint = format!(
            "{} {} {} {} {}",
            control.name.as_deref().unwrap_or_default(),
            control.id,
            control.placeholder,
            control.aria_label,
            if matches!(control.input_type.as_str(), "submit") || control.tag == "button" {
                control.value.as_str()
            } else {
                ""
            }
        )
        .to_ascii_lowercase();
        if is_payment_shaped(&hint) {
            return Err(drift(
                "form carries a payment-shaped field; payment is never submitted from the app",
            ));
        }
        match (control.tag.as_str(), control.input_type.as_str()) {
            ("input", "hidden") => {
                let name = control
                    .name
                    .clone()
                    .filter(|n| valid_field_name(n))
                    .ok_or_else(|| drift("a hidden field has no usable name"))?;
                hidden_fields.push((name, control.value.clone()));
            }
            ("input", "password") => {
                return Err(drift("form carries a password field; not an upload form"));
            }
            ("input", "image") => {
                return Err(drift(
                    "form submits via an image button; its mechanics are uncaptured",
                ));
            }
            ("input", "submit") | ("button", _) => {
                // A <button> whose type is not button/reset/menu
                // submits in a browser (invalid types default to
                // submit); the ambiguity check above already
                // refused several enabled submits.
                if control.tag == "button"
                    && matches!(control.input_type.as_str(), "button" | "reset" | "menu")
                {
                    continue;
                }
                if submit_field.is_none()
                    && let Some(name) = control.name.clone().filter(|n| valid_field_name(n))
                {
                    submit_field = Some((name, control.value.clone()));
                }
            }
            ("input", "button" | "reset") => {}
            ("input", "radio") => {
                let name = require_name(control)?;
                let option = FieldOption {
                    value: if control.value.is_empty() {
                        "on".to_string()
                    } else {
                        control.value.clone()
                    },
                    label: control_label(form, control),
                    disabled: control.disabled,
                };
                if let Some(existing) = fields
                    .iter_mut()
                    .find(|f| f.name == name && f.kind == UploadFieldKind::Radio)
                {
                    existing.options.push(option);
                    existing.required |= control.required;
                    if control.checked {
                        existing.initial = Some(option_value(control));
                    }
                } else {
                    fields.push(UploadField {
                        label: group_label(form, control),
                        name,
                        kind: UploadFieldKind::Radio,
                        required: control.required,
                        options: vec![option],
                        max_length: None,
                        initial: control.checked.then(|| option_value(control)),
                        checkbox_value: None,
                    });
                }
            }
            ("input", "checkbox") => {
                let name = require_name(control)?;
                fields.push(UploadField {
                    label: control_label(form, control),
                    name,
                    kind: UploadFieldKind::Checkbox,
                    required: control.required,
                    options: Vec::new(),
                    max_length: None,
                    initial: control.checked.then(|| option_value(control)),
                    checkbox_value: Some(option_value(control)),
                });
            }
            ("select", _) => {
                let name = require_name(control)?;
                let usable = control
                    .options
                    .iter()
                    .filter(|o| !o.disabled && !o.value.trim().is_empty())
                    .count();
                if usable == 0 {
                    // A subject→assignment cascade whose options
                    // load later (postback/AJAX) is uncaptured
                    // mechanics: refuse, never submit blind.
                    return Err(drift(format!(
                        "the {} list was served with no choices; its loading mechanics are uncaptured",
                        control_label(form, control)
                    )));
                }
                // Placeholder = a blank FIRST option (what a
                // browser shows/submits untouched), not a blank
                // option anywhere in the list.
                let has_placeholder = control
                    .options
                    .first()
                    .is_some_and(|o| o.value.trim().is_empty());
                let initial = control
                    .options
                    .iter()
                    .find(|o| !o.disabled && !o.value.trim().is_empty() && o.value == control.value)
                    .map(|o| o.value.clone())
                    .or_else(|| {
                        if has_placeholder || control.selected_any {
                            // A marked-selected option (even a
                            // disabled/blank one) is the served
                            // choice; do not replace it with the
                            // first enabled option.
                            None
                        } else {
                            control
                                .options
                                .iter()
                                .find(|o| !o.disabled && !o.value.trim().is_empty())
                                .map(|o| o.value.clone())
                        }
                    });
                fields.push(UploadField {
                    label: control_label(form, control),
                    name,
                    kind: UploadFieldKind::Select,
                    // Required is what the page prints, not
                    // inferred from a blank placeholder option.
                    required: control.required,
                    options: control.options.clone(),
                    max_length: None,
                    initial,
                    checkbox_value: None,
                });
            }
            ("textarea", _) if control.readonly => {
                let name = require_name(control)?;
                hidden_fields.push((name, control.text.clone()));
            }
            ("textarea", _) => {
                let name = require_name(control)?;
                fields.push(UploadField {
                    label: control_label(form, control),
                    name,
                    kind: UploadFieldKind::TextArea,
                    required: control.required,
                    options: Vec::new(),
                    max_length: control.max_length,
                    initial: (!control.text.trim().is_empty())
                        .then(|| control.text.trim().to_string()),
                    checkbox_value: None,
                });
            }
            ("input", _) if control.readonly => {
                // Readonly is the ERP's printed fact: it travels
                // exactly as served, never as an editable field.
                let name = require_name(control)?;
                hidden_fields.push((name, control.value.clone()));
            }
            ("input", _) => {
                // text/search/number/date/email/tel/url and the
                // no-type default: a typed value the student
                // supplies. Unknown types land here too — the
                // value is still just a string the form asked for.
                let name = require_name(control)?;
                fields.push(UploadField {
                    label: control_label(form, control),
                    name,
                    kind: UploadFieldKind::Text,
                    required: control.required,
                    options: Vec::new(),
                    max_length: control.max_length,
                    initial: (!control.value.is_empty()).then(|| control.value.clone()),
                    checkbox_value: None,
                });
            }
            _ => {}
        }
    }
    // A user field sharing the file field's, a hidden field's or
    // the submit button's name would put two parts with one name
    // in the body; which one the ERP reads is a guess.
    for field in &fields {
        if field.name == file_field
            || hidden_fields.iter().any(|(name, _)| name == &field.name)
            || submit_field
                .as_ref()
                .is_some_and(|(name, _)| name == &field.name)
        {
            return Err(drift(
                "upload form repeats a field name across hidden/file/submit controls",
            ));
        }
    }
    if hidden_fields.iter().any(|(name, _)| name == &file_field)
        || submit_field
            .as_ref()
            .is_some_and(|(name, _)| name == &file_field)
        || submit_field.as_ref().is_some_and(|(submit_name, _)| {
            hidden_fields.iter().any(|(name, _)| name == submit_name)
        })
    {
        return Err(drift(
            "upload form repeats a field name across hidden/file/submit controls",
        ));
    }
    if fields.len() > MAX_FIELDS || hidden_fields.len() > MAX_HIDDEN_FIELDS {
        return Err(drift("upload form carries implausibly many fields"));
    }
    for field in &fields {
        if field.options.len() > MAX_OPTIONS_PER_FIELD {
            return Err(drift(
                "a choice list on the upload form is implausibly long",
            ));
        }
        if fields.iter().filter(|f| f.name == field.name).count() > 1 {
            return Err(drift("upload form repeats a field name"));
        }
    }

    Ok(AssignmentUploadForm {
        action,
        file_label: control_label(form, file_control),
        file_field,
        accept: file_control
            .accept
            .split(',')
            .map(|token| token.trim().to_ascii_lowercase())
            .filter(|token| !token.is_empty())
            .collect(),
        fields,
        hidden_fields,
        submit_field,
        constraints: parse_printed_constraints(&visible_text(&events)),
    })
}

fn option_value(control: &RawControl) -> String {
    if control.value.is_empty() {
        "on".to_string()
    } else {
        control.value.clone()
    }
}

fn require_name(control: &RawControl) -> Result<String, AssignmentUploadError> {
    control
        .name
        .clone()
        .filter(|name| valid_field_name(name))
        .ok_or_else(|| drift("a form field has no usable name"))
}

/// Field names ride in multipart headers: no quotes, controls or
/// whitespace, bounded length. Anything else is not a name a
/// browser form would serve.
fn valid_field_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name.chars().all(|c| {
            !c.is_control() && !c.is_whitespace() && !matches!(c, '"' | '\'' | '\\' | ';' | '=')
        })
}

fn is_payment_shaped(hint: &str) -> bool {
    // Substring markers for compound names; short markers only as
    // whole tokens so "grouping" does not trip "upi".
    const SUBSTRINGS: &[&str] = &[
        "cardnumber",
        "card_number",
        "card-number",
        "creditcard",
        "debitcard",
        "payment",
        "paynow",
        "pay_now",
        "pay-now",
        "checkout",
        "hdfc",
        "amount",
    ];
    if SUBSTRINGS.iter().any(|marker| hint.contains(marker)) {
        return true;
    }
    hint.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|token| matches!(token, "cvv" | "upi" | "pay"))
}

/// Printed label for one control: label[for], wrapping label,
/// aria-label, placeholder, humanised name — first that exists.
fn control_label(form: &RawForm, control: &RawControl) -> String {
    if !control.id.is_empty()
        && let Some((_, text)) = form.labels_for.iter().find(|(id, _)| id == &control.id)
    {
        let label = clean_label(text);
        if !label.is_empty() {
            return label;
        }
    }
    if let Some(name) = &control.name
        && let Some((_, text)) = form.wrapping_labels.iter().find(|(n, _)| n == name)
    {
        let label = clean_label(text);
        if !label.is_empty() {
            return label;
        }
    }
    for candidate in [&control.aria_label, &control.placeholder] {
        let label = clean_label(candidate);
        if !label.is_empty() {
            return label;
        }
    }
    humanise_name(control.name.as_deref().unwrap_or_default())
}

/// Radio group label: the group has no single control label worth
/// showing per option, so the humanised name heads the group and
/// each option carries its own printed label.
fn group_label(form: &RawForm, control: &RawControl) -> String {
    let _ = form;
    humanise_name(control.name.as_deref().unwrap_or_default())
}

fn clean_label(raw: &str) -> String {
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed
        .trim()
        .trim_end_matches([':', '*'])
        .trim()
        .to_string();
    trimmed.chars().take(120).collect()
}

fn humanise_name(name: &str) -> String {
    let spaced: String = name
        .chars()
        .map(|c| if c == '_' || c == '-' { ' ' } else { c })
        .collect();
    let label = clean_label(&spaced);
    if label.is_empty() {
        "Field".to_string()
    } else {
        label
    }
}

/// Linear form collection over the scanner events: controls,
/// select options, textarea text, label associations. Nested
/// `<form>` starts are ignored, as browsers ignore them.
fn collect_forms(events: &[Event]) -> Vec<RawForm> {
    let mut forms: Vec<RawForm> = Vec::new();
    let mut current: Option<RawForm> = None;
    let mut open_select: Option<RawControl> = None;
    let mut open_option: Option<(Option<String>, bool, bool, String)> = None; // value, disabled, selected, text
    let mut open_textarea: Option<RawControl> = None;
    let mut open_label: Option<(Option<String>, String, Vec<String>)> = None; // for, text, control names inside
    let mut fieldset_disabled: Vec<bool> = Vec::new();
    let mut optgroup_disabled = 0usize;

    let finish_option =
        |select: &mut Option<RawControl>,
         option: &mut Option<(Option<String>, bool, bool, String)>| {
            if let (Some(sel), Some((value, disabled, selected, text))) =
                (select.as_mut(), option.take())
            {
                let label = clean_label(&text);
                // No `value` attribute: the option text is the
                // submitted value (HTML semantics), not "".
                let value = value.unwrap_or_else(|| label.clone());
                if selected {
                    sel.value = value.clone();
                    sel.selected_any = true;
                }
                sel.options.push(FieldOption {
                    label: if label.is_empty() {
                        value.clone()
                    } else {
                        label
                    },
                    value,
                    disabled,
                });
            }
        };

    for event in events {
        match event {
            Event::StartTag { name, .. } if name == "form" && current.is_none() => {
                current = Some(RawForm {
                    action: event.attr("action").map(str::to_string),
                    method: event.attr("method").map(str::to_string),
                    enctype: event.attr("enctype").map(str::to_string),
                    ..RawForm::default()
                });
            }
            Event::EndTag { name } if name == "form" => {
                finish_option(&mut open_select, &mut open_option);
                if let (Some(form), Some(sel)) = (current.as_mut(), open_select.take()) {
                    form.controls.push(sel);
                }
                if let (Some(form), Some(area)) = (current.as_mut(), open_textarea.take()) {
                    form.controls.push(area);
                }
                if let Some(form) = current.take() {
                    forms.push(form);
                }
            }
            Event::StartTag { name, .. } if name == "fieldset" => {
                fieldset_disabled.push(event.attr("disabled").is_some());
            }
            Event::EndTag { name } if name == "fieldset" => {
                fieldset_disabled.pop();
            }
            Event::StartTag { name, .. } if name == "optgroup" => {
                if event.attr("disabled").is_some() {
                    optgroup_disabled += 1;
                }
            }
            Event::EndTag { name } if name == "optgroup" => {
                optgroup_disabled = optgroup_disabled.saturating_sub(1);
            }
            Event::StartTag { name, .. } if name == "label" && current.is_some() => {
                open_label = Some((
                    event.attr("for").map(str::to_string),
                    String::new(),
                    Vec::new(),
                ));
            }
            Event::EndTag { name } if name == "label" => {
                if let (Some(form), Some((for_id, text, names))) =
                    (current.as_mut(), open_label.take())
                {
                    if let Some(id) = for_id {
                        form.labels_for.push((id, text.clone()));
                    }
                    for control_name in names {
                        form.wrapping_labels.push((control_name, text.clone()));
                    }
                }
            }
            Event::StartTag { name, .. }
                if (name == "input"
                    || name == "button"
                    || name == "select"
                    || name == "textarea")
                    && current.is_some() =>
            {
                let control = RawControl {
                    tag: name.clone(),
                    // No trim: `type=" file"` is an invalid type
                    // in a browser (a text field), and reading it
                    // as the file field would invent mechanics.
                    input_type: event.attr("type").unwrap_or_default().to_ascii_lowercase(),
                    name: event
                        .attr("name")
                        .map(str::trim)
                        .filter(|n| !n.is_empty())
                        .map(str::to_string),
                    id: event.attr("id").unwrap_or_default().trim().to_string(),
                    value: event.attr("value").unwrap_or_default().to_string(),
                    checked: event.attr("checked").is_some(),
                    disabled: event.attr("disabled").is_some()
                        || fieldset_disabled.iter().any(|d| *d),
                    readonly: event.attr("readonly").is_some(),
                    formaction: event.attr("formaction").map(str::to_string),
                    submit_override: ["formmethod", "formenctype", "formtarget", "form"]
                        .iter()
                        .any(|attr| event.attr(attr).is_some()),
                    selected_any: false,
                    required: event.attr("required").is_some()
                        || event
                            .attr("aria-required")
                            .is_some_and(|v| v.eq_ignore_ascii_case("true")),
                    accept: event.attr("accept").unwrap_or_default().to_string(),
                    placeholder: event.attr("placeholder").unwrap_or_default().to_string(),
                    aria_label: event.attr("aria-label").unwrap_or_default().to_string(),
                    max_length: event
                        .attr("maxlength")
                        .and_then(|v| v.trim().parse::<usize>().ok())
                        .filter(|n| *n > 0),
                    options: Vec::new(),
                    text: String::new(),
                };
                if let (Some((_, _, names)), Some(control_name)) =
                    (open_label.as_mut(), control.name.clone())
                {
                    names.push(control_name);
                }
                match name.as_str() {
                    "select" => open_select = Some(control),
                    "textarea" => open_textarea = Some(control),
                    _ => {
                        if let Some(form) = current.as_mut() {
                            form.controls.push(control);
                        }
                    }
                }
            }
            Event::StartTag { name, .. } if name == "option" && open_select.is_some() => {
                finish_option(&mut open_select, &mut open_option);
                open_option = Some((
                    event.attr("value").map(str::to_string),
                    event.attr("disabled").is_some() || optgroup_disabled > 0,
                    event.attr("selected").is_some(),
                    String::new(),
                ));
            }
            Event::EndTag { name } if name == "option" => {
                finish_option(&mut open_select, &mut open_option);
            }
            Event::EndTag { name } if name == "select" => {
                finish_option(&mut open_select, &mut open_option);
                if let (Some(form), Some(sel)) = (current.as_mut(), open_select.take()) {
                    form.controls.push(sel);
                }
            }
            Event::EndTag { name } if name == "textarea" => {
                if let (Some(form), Some(area)) = (current.as_mut(), open_textarea.take()) {
                    form.controls.push(area);
                }
            }
            Event::Text(text) => {
                match open_option.as_mut() {
                    Some((_, _, _, option_text)) => {
                        if option_text.len() < 2_048 {
                            option_text.push_str(text);
                        }
                    }
                    None => {
                        if let Some(area) = open_textarea.as_mut()
                            && area.text.len() < HARD_MAX_TEXT_CHARS + 1
                        {
                            area.text.push_str(text);
                        }
                    }
                }
                if let Some((_, label_text, _)) = open_label.as_mut()
                    && label_text.len() < 2_048
                {
                    label_text.push_str(text);
                    label_text.push(' ');
                }
            }
            _ => {}
        }
    }
    finish_option(&mut open_select, &mut open_option);
    if let (Some(form), Some(sel)) = (current.as_mut(), open_select.take()) {
        form.controls.push(sel);
    }
    if let (Some(form), Some(area)) = (current.as_mut(), open_textarea.take()) {
        form.controls.push(area);
    }
    if let Some(form) = current.take() {
        forms.push(form);
    }
    forms
}

// ---- printed constraints -----------------------------------------

/// Extensions a printed rule can name. A dictionary, so ordinary
/// words in a sentence ("only submit the file") never become a
/// type rule; only known file extensions count.
const KNOWN_EXTENSIONS: &[&str] = &[
    "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "rtf", "odt", "ods", "odp", "csv",
    "zip", "rar", "7z", "tar", "gz", "jpg", "jpeg", "png", "gif", "bmp", "webp", "svg", "mp3",
    "mp4", "wav", "mov", "c", "cpp", "h", "java", "py", "js", "ts", "html", "css", "json", "xml",
    "md", "tex", "ipynb", "sql", "jar", "apk",
];

/// Read size/type rules from the page's printed text. Conservative
/// by construction: a size counts only near file/upload/limit
/// wording, a type list only in a sentence carrying allowed/
/// format/extension/file-type wording. No rule printed → no rule
/// invented.
fn parse_printed_constraints(page_text: &str) -> PrintedConstraints {
    let mut constraints = PrintedConstraints::default();
    for sentence in split_sentences(page_text) {
        let lower = sentence.to_ascii_lowercase();
        let mut used = false;
        // A printed minimum ("at least 1 MB") is not a maximum:
        // reading it as one would refuse every valid upload.
        let minimum_wording = ["at least", "minimum", "min size", "not less than"]
            .iter()
            .any(|marker| lower.contains(marker))
            && !["max", "exceed", "not more than", "up to"]
                .iter()
                .any(|marker| lower.contains(marker));
        if has_size_context(&lower) && !minimum_wording {
            let mut found = sizes_in(&lower);
            // A range ("between 1 MB and 5 MB", "at least 1 MB,
            // max 5 MB") prints both ends; the maximum is the
            // largest, and taking the smallest would refuse
            // every valid upload over the minimum.
            let range_wording = lower.contains("between")
                || ["at least", "minimum", "not less than"]
                    .iter()
                    .any(|marker| lower.contains(marker));
            if range_wording && found.len() > 1 {
                found = vec![*found.iter().max().unwrap_or(&0)];
            }
            for bytes in found {
                constraints.max_bytes = Some(match constraints.max_bytes {
                    Some(existing) => existing.min(bytes),
                    None => bytes,
                });
                used = true;
            }
        }
        if has_type_context(&lower) {
            for ext in extensions_in(&lower) {
                if !constraints.allowed_extensions.contains(&ext) {
                    constraints.allowed_extensions.push(ext);
                }
                used = true;
            }
        }
        if used && constraints.notes.len() < 4 {
            let note: String = sentence.trim().chars().take(200).collect();
            if !note.is_empty() && !constraints.notes.contains(&note) {
                constraints.notes.push(note);
            }
        }
    }
    constraints.allowed_extensions.sort();
    constraints
}

fn split_sentences(text: &str) -> Vec<String> {
    // Split on sentence punctuation, but a '.' between digits is a
    // decimal ("2.5 MB"), not a sentence end.
    let chars: Vec<char> = text.chars().collect();
    let mut sentences = Vec::new();
    let mut current = String::new();
    for (i, c) in chars.iter().enumerate() {
        let decimal_point = *c == '.'
            && i > 0
            && chars.get(i - 1).is_some_and(|p| p.is_ascii_digit())
            && chars.get(i + 1).is_some_and(|n| n.is_ascii_digit());
        if matches!(c, '.' | ';' | '|' | '\n') && !decimal_point {
            if !current.trim().is_empty() {
                sentences.push(current.trim().to_string());
            }
            current.clear();
        } else {
            current.push(*c);
        }
    }
    if !current.trim().is_empty() {
        sentences.push(current.trim().to_string());
    }
    sentences
}

fn has_size_context(lower_sentence: &str) -> bool {
    [
        "file size",
        "size should",
        "size must",
        "max size",
        "maximum size",
        "exceed",
        "not more than",
        "up to",
        "limit",
        "upload",
        "file",
    ]
    .iter()
    .any(|marker| lower_sentence.contains(marker))
        && (lower_sentence.contains("max")
            || lower_sentence.contains("exceed")
            || lower_sentence.contains("limit")
            || lower_sentence.contains("up to")
            || lower_sentence.contains("not more than")
            || lower_sentence.contains("less than")
            || lower_sentence.contains("below")
            || lower_sentence.contains("size"))
}

fn has_type_context(lower_sentence: &str) -> bool {
    [
        "allowed format",
        "allowed file",
        "allowed type",
        "allowed extension",
        "file format",
        "file type",
        "file extension",
        "formats allowed",
        "types allowed",
        "only",
        "supported format",
        "supported file",
    ]
    .iter()
    .any(|marker| lower_sentence.contains(marker))
}

/// Every `number + unit` size in the sentence, in bytes. KB/MB/GB
/// are read as binary multiples (the portal convention the tests
/// pin); that is *looser* than a decimal reading, so the printed
/// sentence is shown verbatim on the confirmation screen and the
/// server's own check remains the backstop.
fn sizes_in(lower_sentence: &str) -> Vec<usize> {
    let bytes = lower_sentence.as_bytes();
    let mut sizes = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if !bytes.get(i).is_some_and(|b| b.is_ascii_digit()) {
            i += 1;
            continue;
        }
        let start = i;
        while bytes
            .get(i)
            .is_some_and(|b| b.is_ascii_digit() || *b == b'.' || *b == b',')
        {
            i += 1;
        }
        let number_text: String = lower_sentence
            .get(start..i)
            .unwrap_or_default()
            .replace(',', "");
        let mut j = i;
        while bytes.get(j).is_some_and(|b| *b == b' ') {
            j += 1;
        }
        let rest = lower_sentence.get(j..).unwrap_or_default();
        let unit: Option<(usize, f64)> = [
            ("kib", 1024.0),
            ("mib", 1024.0 * 1024.0),
            ("gib", 1024.0 * 1024.0 * 1024.0),
            ("kb", 1024.0),
            ("mb", 1024.0 * 1024.0),
            ("gb", 1024.0 * 1024.0 * 1024.0),
            ("bytes", 1.0),
            ("byte", 1.0),
        ]
        .iter()
        .find(|(name, _)| {
            rest.starts_with(name)
                && !rest
                    .get(name.len()..)
                    .and_then(|after| after.chars().next())
                    .is_some_and(|c| c.is_ascii_alphabetic())
        })
        .map(|(name, mult)| (name.len(), *mult));
        if let (Ok(number), Some((unit_len, mult))) = (number_text.parse::<f64>(), unit) {
            let total = number * mult;
            // A printed limit below 1 KiB or above 4 GiB is some
            // other number on the page, not an upload rule.
            if (1024.0..=4.0 * 1024.0 * 1024.0 * 1024.0).contains(&total) {
                sizes.push(total as usize);
            }
            i = j + unit_len;
        }
    }
    sizes
}

/// Known extensions named in the sentence, as bare words or
/// dot-prefixed (`.pdf`, `pdf/docx`, `pdf, docx`).
fn extensions_in(lower_sentence: &str) -> Vec<String> {
    let mut found = Vec::new();
    for token in lower_sentence.split(|c: char| !c.is_ascii_alphanumeric()) {
        if KNOWN_EXTENSIONS.contains(&token) && !found.iter().any(|e: &String| e == token) {
            found.push(token.to_string());
        }
    }
    found
}

// ---- preparation -------------------------------------------------

/// The student's choices: field name → chosen value. Select/radio
/// values must be printed options; a checkbox present in the list
/// means checked (value must be the served checkbox value).
#[derive(Clone, Default, PartialEq, Eq)]
pub struct AssignmentSelection {
    pub values: Vec<(String, String)>,
}

impl fmt::Debug for AssignmentSelection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AssignmentSelection")
            .field(
                "field_names",
                &self
                    .values
                    .iter()
                    .map(|(name, _)| name.as_str())
                    .collect::<Vec<_>>(),
            )
            .finish()
    }
}

/// One file from the platform file picker (the picker seam: the
/// host reads the picked file's bytes and hands them over; the
/// content type is derived here from the extension, never trusted
/// from the picker). `Debug` shows the size only.
pub struct PickedAssignmentFile {
    pub file_name: String,
    pub bytes: Vec<u8>,
}

impl fmt::Debug for PickedAssignmentFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PickedAssignmentFile")
            .field("bytes", &self.bytes.len())
            .finish_non_exhaustive()
    }
}

/// What the confirmation screen shows: the chosen printed labels,
/// the file, and the printed rules — everything the student
/// confirms, nothing session-scoped.
#[derive(Clone, PartialEq, Eq)]
pub struct AssignmentUploadSummary {
    /// (field label, chosen printed label/value) in served order.
    pub choices: Vec<(String, String)>,
    pub file_name: String,
    pub file_bytes: usize,
    /// Printed rule sentences, verbatim; empty when the page
    /// printed none (the UI says so instead of inventing one).
    pub printed_notes: Vec<String>,
    pub printed_constraints_found: bool,
    pub effective_max_bytes: usize,
}

impl fmt::Debug for AssignmentUploadSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Choices and the filename are the student's; counts only.
        f.debug_struct("AssignmentUploadSummary")
            .field("choices", &self.choices.len())
            .field("file_bytes", &self.file_bytes)
            .field("printed_constraints_found", &self.printed_constraints_found)
            .finish_non_exhaustive()
    }
}

/// A validated upload, ready for the one confirmation. Consumed
/// by [`AssignmentUploadSession::confirm_and_submit`].
pub struct PreparedAssignmentUpload {
    form: AssignmentUploadForm,
    /// (field name, value) in served order, checkbox included
    /// only when checked.
    values: Vec<(String, String)>,
    file_name: String,
    file_bytes: Vec<u8>,
    content_type: String,
    pub summary: AssignmentUploadSummary,
}

impl fmt::Debug for PreparedAssignmentUpload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PreparedAssignmentUpload")
            .field("summary", &self.summary)
            .finish_non_exhaustive()
    }
}

/// Validate the student's selection + file against the served
/// form and both caps. Demo accounts refuse first, before any
/// validation. Nothing is sent here.
pub fn prepare_assignment_upload(
    form: AssignmentUploadForm,
    selection: &AssignmentSelection,
    file: PickedAssignmentFile,
    demo_account: bool,
) -> Result<PreparedAssignmentUpload, AssignmentUploadError> {
    if demo_account {
        return Err(AssignmentUploadError::DemoDisabled);
    }
    // Unknown or repeated names refuse: the POST carries exactly
    // the served fields, nothing smuggled in.
    for (name, _) in &selection.values {
        if !form.fields.iter().any(|f| &f.name == name) {
            return Err(invalid("a chosen field is not on the served form"));
        }
        if selection.values.iter().filter(|(n, _)| n == name).count() > 1 {
            return Err(invalid("a field was chosen more than once"));
        }
    }

    let mut values: Vec<(String, String)> = Vec::new();
    let mut choices: Vec<(String, String)> = Vec::new();
    for field in &form.fields {
        let chosen = selection
            .values
            .iter()
            .find(|(name, _)| name == &field.name)
            .map(|(_, value)| value.clone());
        match field.kind {
            UploadFieldKind::Select | UploadFieldKind::Radio => {
                // Absent = untouched: the served default travels,
                // as a browser would send it.
                let chosen = chosen.or_else(|| field.initial.clone());
                let Some(value) = chosen.filter(|v| !v.trim().is_empty()) else {
                    if field.required {
                        return Err(invalid(format!("choose {}", field.label)));
                    }
                    // An untouched optional select still travels
                    // (blank) as a browser sends it; a radio group
                    // with nothing chosen sends nothing.
                    if field.kind == UploadFieldKind::Select {
                        values.push((field.name.clone(), String::new()));
                    }
                    continue;
                };
                let option = field
                    .options
                    .iter()
                    .find(|o| o.value == value && !o.disabled)
                    .ok_or_else(|| {
                        invalid(format!(
                            "the chosen {} is not one of the printed choices",
                            field.label
                        ))
                    })?;
                choices.push((field.label.clone(), option.label.clone()));
                values.push((field.name.clone(), value));
            }
            UploadFieldKind::Text | UploadFieldKind::TextArea => {
                let value = chosen.or_else(|| field.initial.clone()).unwrap_or_default();
                if field.required && value.trim().is_empty() {
                    return Err(invalid(format!("fill in {}", field.label)));
                }
                let cap = field.max_length.map_or(HARD_MAX_TEXT_CHARS, |printed| {
                    printed.min(HARD_MAX_TEXT_CHARS)
                });
                if value.chars().count() > cap {
                    return Err(invalid(format!("{} is too long", field.label)));
                }
                if !value.is_empty() {
                    choices.push((field.label.clone(), value.clone()));
                }
                // A browser sends the field even when empty; an
                // omitted part is a different submission shape.
                values.push((field.name.clone(), value));
            }
            UploadFieldKind::Checkbox => {
                if let Some(value) = chosen {
                    let expected = field.checkbox_value.as_deref().unwrap_or("on");
                    if value != expected {
                        return Err(invalid(format!(
                            "the {} checkbox value is not the served one",
                            field.label
                        )));
                    }
                    choices.push((field.label.clone(), "Yes".to_string()));
                    values.push((field.name.clone(), value));
                } else if field.required {
                    return Err(invalid(format!("tick {}", field.label)));
                }
            }
        }
    }

    let (file_name, content_type) = validate_file(&form, &file)?;
    let summary = AssignmentUploadSummary {
        choices,
        file_name: file_name.clone(),
        file_bytes: file.bytes.len(),
        printed_notes: form.constraints.notes.clone(),
        printed_constraints_found: form.printed_constraints_found(),
        effective_max_bytes: form.effective_max_bytes(),
    };
    Ok(PreparedAssignmentUpload {
        form,
        values,
        file_name,
        file_bytes: file.bytes,
        content_type,
        summary,
    })
}

/// File validation against the printed rule, the `accept`
/// attribute and the hard safety cap — all three must pass.
fn validate_file(
    form: &AssignmentUploadForm,
    file: &PickedAssignmentFile,
) -> Result<(String, String), AssignmentUploadError> {
    if file.bytes.is_empty() {
        return Err(invalid("the chosen file is empty"));
    }
    if let Some(printed) = form.constraints.max_bytes
        && file.bytes.len() > printed
    {
        return Err(invalid(
            "the chosen file is larger than the size limit printed on the ERP form",
        ));
    }
    if file.bytes.len() > HARD_MAX_FILE_BYTES {
        return Err(invalid(
            "the chosen file is larger than the app's safety limit for uploads",
        ));
    }
    let file_name = sanitise_file_name(&file.file_name)?;
    let extension = file_name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .filter(|ext| !ext.is_empty() && ext.len() <= 16);
    if let Some(ext) = &extension
        && HARD_DENIED_EXTENSIONS.contains(&ext.as_str())
    {
        return Err(invalid(
            "the app never uploads executable or installer files",
        ));
    }
    if !form.constraints.allowed_extensions.is_empty() {
        let allowed = extension
            .as_deref()
            .is_some_and(|ext| form.constraints.allowed_extensions.iter().any(|a| a == ext));
        if !allowed {
            return Err(invalid(
                "the chosen file type is not one of the types printed on the ERP form",
            ));
        }
    }
    // Executable magic under any extension: a renamed native
    // binary must not ride in as a "PDF" past the extension
    // rules above. (Full per-format sniffing is not done: code
    // archives and documents in many shapes are legitimate
    // assignment material when the form allows them.)
    if file.bytes.starts_with(b"MZ")
        || file.bytes.starts_with(&[0x7F, b'E', b'L', b'F'])
        || file.bytes.starts_with(&[0xFE, 0xED, 0xFA, 0xCE])
        || file.bytes.starts_with(&[0xCF, 0xFA, 0xED, 0xFE])
    {
        return Err(invalid(
            "the app never uploads executable or installer files",
        ));
    }
    let content_type = content_type_for(extension.as_deref());
    if !form.accept.is_empty() && !accept_matches(&form.accept, extension.as_deref(), &content_type)
    {
        return Err(invalid(
            "the chosen file type is not accepted by the ERP form",
        ));
    }
    Ok((file_name, content_type))
}

/// Basename only, no path, no quotes/controls, bounded length.
/// The student's own name is kept otherwise — the ERP may print
/// it back in Assignment Marks.
fn sanitise_file_name(raw: &str) -> Result<String, AssignmentUploadError> {
    let base = raw
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .trim()
        .trim_matches('.')
        .trim()
        .to_string();
    if base.is_empty() || base.chars().any(|c| c.is_control() || c == '"') {
        return Err(invalid("the chosen file has no usable name"));
    }
    if base.chars().count() <= MAX_FILENAME_CHARS {
        return Ok(base);
    }
    // Truncate the stem, keep the extension.
    let (stem, ext) = match base.rsplit_once('.') {
        Some((stem, ext)) if ext.len() <= 16 => (stem.to_string(), format!(".{ext}")),
        _ => (base.clone(), String::new()),
    };
    let keep = MAX_FILENAME_CHARS.saturating_sub(ext.chars().count());
    let truncated: String = stem.chars().take(keep).collect();
    Ok(format!("{truncated}{ext}"))
}

fn accept_matches(accept: &[String], extension: Option<&str>, content_type: &str) -> bool {
    accept.iter().any(|token| {
        if let Some(ext) = token.strip_prefix('.') {
            extension.is_some_and(|e| e == ext)
        } else if token == "*/*" {
            true
        } else if let Some(prefix) = token.strip_suffix("/*") {
            content_type
                .split('/')
                .next()
                .is_some_and(|kind| kind == prefix)
        } else if token.contains('/') {
            content_type == token
        } else {
            false
        }
    })
}

/// Content type derived from the extension — the picker's word
/// for the type is never trusted into the multipart part.
fn content_type_for(extension: Option<&str>) -> String {
    let kind = match extension {
        Some("pdf") => "application/pdf",
        Some("doc") => "application/msword",
        Some("docx") => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        Some("xls") => "application/vnd.ms-excel",
        Some("xlsx") => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        Some("ppt") => "application/vnd.ms-powerpoint",
        Some("pptx") => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        Some("csv") => "text/csv",
        Some("svg") => "image/svg+xml",
        Some("mp3") => "audio/mpeg",
        Some("mp4") => "video/mp4",
        Some("txt" | "md" | "c" | "cpp" | "h" | "java" | "py" | "js" | "ts" | "sql") => {
            "text/plain"
        }
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("png") => "image/png",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("html" | "htm") => "text/html",
        Some("css") => "text/css",
        Some("json") => "application/json",
        Some("xml") => "application/xml",
        Some("bmp") => "image/bmp",
        Some("zip") => "application/zip",
        Some("rar") => "application/vnd.rar",
        Some("7z") => "application/x-7z-compressed",
        _ => "application/octet-stream",
    };
    kind.to_string()
}

// ---- one confirmation = one POST ---------------------------------

/// Terminal outcome of the one POST. Every variant is final for
/// this preparation; there is no automatic retry from any of
/// them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssignmentUploadOutcome {
    /// The ERP answered with success wording.
    Confirmed,
    /// The ERP says a submission already exists for this
    /// assignment. Nothing more to send; check Assignment Marks.
    AlreadySubmitted,
    /// The ERP refused the submission (printed error wording or
    /// a 4xx). Fix the cause, prepare again, confirm again —
    /// always user-initiated.
    RejectedByErp,
    /// The POST was sent (or may have been) but the outcome
    /// cannot be confirmed: timeout, dropped connection, 5xx,
    /// an unfollowed redirect, a session-expiry bounce, or an
    /// unrecognised answer. **Never resubmit blind** — check
    /// Assignment Marks in the ERP first.
    Unconfirmed { reason: &'static str },
    /// Provably nothing was sent (offline/DNS/connect failure,
    /// or the request could not be formed). The student may
    /// prepare and confirm again themselves; nothing retries
    /// automatically.
    NotSent { reason: &'static str },
}

impl AssignmentUploadOutcome {
    /// No outcome ever retries automatically. This exists so the
    /// UI contract is explicit and testable, not a convention.
    pub fn may_retry_automatically(&self) -> bool {
        false
    }

    /// Only a provably never-sent POST may be prepared again
    /// (fresh user confirmation). Everything else is checked in
    /// Assignment Marks first.
    pub fn may_prepare_again(&self) -> bool {
        matches!(
            self,
            AssignmentUploadOutcome::NotSent { .. } | AssignmentUploadOutcome::RejectedByErp
        )
    }
}

/// One prepared upload awaiting the student's confirmation.
/// Confirming consumes the preparation: double-taps, replayed UI
/// events and second confirms refuse before any request, so one
/// confirmation is exactly one POST — double-submit is
/// impossible from this type.
pub struct AssignmentUploadSession {
    prepared: Option<PreparedAssignmentUpload>,
}

impl AssignmentUploadSession {
    pub fn new(prepared: PreparedAssignmentUpload) -> Self {
        Self {
            prepared: Some(prepared),
        }
    }

    /// The confirmation summary, while still unconfirmed.
    pub fn summary(&self) -> Option<&AssignmentUploadSummary> {
        self.prepared.as_ref().map(|p| &p.summary)
    }

    /// Abandon before confirming. After confirming there is
    /// nothing to cancel — the POST already happened exactly once.
    pub fn cancel(&mut self) {
        self.prepared = None;
    }

    /// The one confirmation: build the multipart body from the
    /// served form and send exactly one POST (`retry = false`,
    /// redirect never followed — a redirect after a write is an
    /// unconfirmed outcome, not a hop to chase). Transport
    /// failure kinds map honestly: never-sent stays never-sent,
    /// anything after bytes may have left is unconfirmed.
    pub async fn confirm_and_submit<T: Transport>(
        &mut self,
        transport: &T,
        origin: &Origin,
        jar: &mut CookieJar,
        now_unix: u64,
    ) -> Result<AssignmentUploadOutcome, AssignmentUploadError> {
        // The central switch first, before the preparation is consumed.
        if !crate::write_submit_allowed() {
            return Err(AssignmentUploadError::SubmitDisabled);
        }
        let prepared = self
            .prepared
            .take()
            .ok_or(AssignmentUploadError::AlreadyConfirmed)?;
        // Re-pin the action at send time: discovery already
        // pinned it, and this proves it again before bytes leave.
        let Some(action) = origin.resolve(&origin.url_for_path("/"), &prepared.form.action) else {
            return Ok(AssignmentUploadOutcome::NotSent {
                reason: "the form action left the ERP origin; nothing was sent",
            });
        };
        let (boundary, body) = build_multipart(&prepared);
        let mut request = Request {
            method: Method::Post,
            url: action.clone(),
            headers: vec![(
                "Content-Type".to_string(),
                format!("multipart/form-data; boundary={boundary}"),
            )],
            body,
            retry: false,
        };
        let path = origin.path_of(&action);
        if let Some(cookie) = jar.cookie_header(origin.scheme(), origin.host(), &path, now_unix) {
            request.headers.push(("Cookie".to_string(), cookie));
        }
        let response = match transport.send(request, MAX_RESPONSE_BODY_BYTES).await {
            Ok(response) => response,
            Err(error) => {
                return Ok(match error.kind {
                    TransportErrorKind::NeverSent | TransportErrorKind::InvalidRequest => {
                        AssignmentUploadOutcome::NotSent {
                            reason: "the upload never left the device",
                        }
                    }
                    TransportErrorKind::SentUnknown | TransportErrorKind::TooLarge => {
                        AssignmentUploadOutcome::Unconfirmed {
                            reason: "the connection failed after sending; check Assignment Marks",
                        }
                    }
                });
            }
        };
        if !response.within_caps(MAX_RESPONSE_BODY_BYTES) {
            return Ok(AssignmentUploadOutcome::Unconfirmed {
                reason: "the ERP answer was unusable; check Assignment Marks",
            });
        }
        jar.store_from_response(origin.host(), &path, &response.set_cookies, now_unix);
        Ok(classify_outcome(response.status, &response.body))
    }
}

/// Wording classification of the POST answer. Marker phrases are
/// generic portal English, to be confirmed against captured
/// wording (docs/ASSIGNMENT-UPLOAD-CAPTURE.md); they classify,
/// they never echo page text. Anything unrecognised is
/// unconfirmed — never success by default, never a retry.
fn classify_outcome(status: u16, body: &[u8]) -> AssignmentUploadOutcome {
    if (300..400).contains(&status) {
        return AssignmentUploadOutcome::Unconfirmed {
            reason: "the ERP redirected after submit; check Assignment Marks",
        };
    }
    if status == 401 || status == 403 {
        return AssignmentUploadOutcome::Unconfirmed {
            reason: "the session expired around submit; sign in and check Assignment Marks",
        };
    }
    if (500..600).contains(&status) {
        return AssignmentUploadOutcome::Unconfirmed {
            reason: "the ERP answered with a server error; check Assignment Marks",
        };
    }
    if (400..500).contains(&status) {
        return AssignmentUploadOutcome::RejectedByErp;
    }
    let html = String::from_utf8_lossy(body);
    if page_has_login_form(&html) {
        return AssignmentUploadOutcome::Unconfirmed {
            reason: "the session expired around submit; sign in and check Assignment Marks",
        };
    }
    let text = normalise_label(&visible_text(&scan(&html)));
    let negated = [
        "not already submitted",
        "not already uploaded",
        "n't already submitted",
        "n't already uploaded",
    ]
    .iter()
    .any(|marker| text.contains(marker));
    if !negated
        && [
            "already submitted",
            "already uploaded",
            "submission already exists",
        ]
        .iter()
        .any(|marker| text.contains(marker))
    {
        return AssignmentUploadOutcome::AlreadySubmitted;
    }
    let success = [
        "uploaded successfully",
        "submitted successfully",
        "submission successful",
        "upload successful",
        "file uploaded",
        "assignment submitted",
        "successfully uploaded",
        "successfully submitted",
    ]
    .iter()
    .any(|marker| text.contains(marker));
    let failure = [
        "upload failed",
        "submission failed",
        "invalid file",
        "file size exceeds",
        "exceeds the maximum",
        "not allowed",
        "please select",
        "please choose",
        "file is too large",
        "unsupported file",
    ]
    .iter()
    .any(|marker| text.contains(marker));
    // Success wording beside failure/instruction wording (a
    // success banner over a re-printed form) proves neither.
    if failure && success {
        return AssignmentUploadOutcome::Unconfirmed {
            reason: "the ERP answer could not be confirmed; check Assignment Marks",
        };
    }
    if failure {
        return AssignmentUploadOutcome::RejectedByErp;
    }
    if success {
        return AssignmentUploadOutcome::Confirmed;
    }
    AssignmentUploadOutcome::Unconfirmed {
        reason: "the ERP answer could not be confirmed; check Assignment Marks",
    }
}

/// Multipart body exactly as a browser would send the served
/// form: hidden fields as served, the student's values, the
/// named submit button when served, then the file part. The
/// boundary is derived from the file bytes and lengthened until
/// it cannot appear inside them.
fn build_multipart(prepared: &PreparedAssignmentUpload) -> (String, Vec<u8>) {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in prepared
        .file_bytes
        .iter()
        .chain(prepared.file_name.as_bytes())
    {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let mut boundary = format!("----mitaoemate{hash:016x}");
    // The boundary must not occur inside any part — a text value
    // or filename carrying it would forge extra parts.
    let collides = |boundary: &str| {
        prepared.file_name.contains(boundary)
            || prepared
                .values
                .iter()
                .any(|(name, value)| name.contains(boundary) || value.contains(boundary))
            || prepared
                .form
                .hidden_fields
                .iter()
                .any(|(name, value)| name.contains(boundary) || value.contains(boundary))
            || prepared.form.file_field.contains(boundary)
            || prepared
                .form
                .submit_field
                .as_ref()
                .is_some_and(|(name, value)| name.contains(boundary) || value.contains(boundary))
            || prepared
                .file_bytes
                .windows(boundary.len())
                .any(|window| window == boundary.as_bytes())
    };
    while collides(&boundary) {
        boundary.push('x');
    }

    let mut body: Vec<u8> = Vec::new();
    let text_part = |body: &mut Vec<u8>, name: &str, value: &str| {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
        );
        body.extend_from_slice(value.as_bytes());
        body.extend_from_slice(b"\r\n");
    };
    for (name, value) in &prepared.form.hidden_fields {
        text_part(&mut body, name, value);
    }
    for (name, value) in &prepared.values {
        text_part(&mut body, name, value);
    }
    if let Some((name, value)) = &prepared.form.submit_field {
        text_part(&mut body, name, value);
    }
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        format!(
            "Content-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\n",
            prepared.form.file_field, prepared.file_name
        )
        .as_bytes(),
    );
    body.extend_from_slice(format!("Content-Type: {}\r\n\r\n", prepared.content_type).as_bytes());
    body.extend_from_slice(&prepared.file_bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (boundary, body)
}
