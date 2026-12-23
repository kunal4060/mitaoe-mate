//! Grievance filing (write action): form discovery, validation and
//! the one-confirmation-one-POST submission gate.
//!
//! Kunal's order (22 Dec 2026): submit-wale kaam app se asli submit
//! hon; payment kabhi nahi; test me dost ke account se asli submit
//! bilkul nahi — form tak bana ke dikhao, mock tests only.
//!
//! What is real today: the menu path Administration > Grievance
//! Redressal > Transaction exists (docs/REAL-STRUCTURE-ANALYSIS-22DEC.md).
//! The form itself — fields, categories, required marks, attachment
//! rules — was NOT captured, so nothing here hardcodes a field name,
//! a category, or an option. Like login ([`crate::login`]), the form
//! is read from the served page exactly as a browser would submit
//! it: action, method, enctype, hidden fields, every control with
//! its label, required flag and dropdown options verbatim. A form
//! that cannot be read unambiguously — an unknown required field, a
//! GET form, an off-origin action, a file field without multipart —
//! is a loud drift error, never a guess the student files into.
//! docs/GRIEVANCE-WRITE-CAPTURE.md is the checklist for the one
//! read-only real capture that confirms this discovery against the
//! live Transaction page (form GET only, never a test submit).
//!
//! Submission discipline (the whole point of this module):
//!
//! - **One confirmation = one POST.** A draft is validated into an
//!   immutable [`PreparedGrievance`]; the confirmation screen shows
//!   its [`ConfirmationSummary`] verbatim; [`GrievanceSubmission::
//!   confirm`] arms exactly one send and [`GrievanceSubmission::
//!   submit`] consumes it. A second submit — double-tap, retry
//!   loop, re-entrant call — finds no armed confirmation and sends
//!   nothing. Editing after confirmation means a new draft, a new
//!   preparation and a new confirmation.
//! - **Unknown outcome is never auto-retried.** A sent-unknown
//!   transport failure, an oversized response, a 5xx, or a bounce
//!   to the login form lands in [`SubmitOutcome::OutcomeUnknown`]:
//!   the grievance may already be filed, so the only next step is
//!   checking the grievance history, not sending again. Only a
//!   provably never-sent failure ([`SubmitOutcome::NotSent`]) may be
//!   re-armed, and only by the student confirming again explicitly.
//! - **Demo never submits.** A demo-mode submission validates and
//!   shows the confirmation, but `submit` refuses before any
//!   transport call. The UI seam ([`GrievanceUiModel`]) reports the
//!   same gate so the button renders disabled in demo.
//! - **Payment is refused by construction.** A form whose action or
//!   labels look like payment is rejected at discovery; this module
//!   has no payment path at all.
//!
//! Nothing here logs. The action URL (session-encrypted path),
//! hidden token values, the student's subject/description and the
//! attachment bytes never appear in `Debug` output.

use std::collections::BTreeMap;
use std::fmt;

use erp_proto::error::ErpError;
use erp_proto::http::{MAX_RESPONSE_BODY_BYTES, Method, Request, form_encode};
use serde::Serialize;

use crate::html::{Event, scan, visible_text};
use crate::login::page_has_login_form;
use crate::transport::{Transport, TransportErrorKind};
use crate::url::Origin;

/// Page name used in drift errors (matches the read-side history
/// parser's neighbourhood; filing itself is not a `PageSpec`).
pub const PAGE: &str = "grievance";

/// App-side attachment size cap: 5 MiB. This is OUR safety cap, not
/// a captured ERP limit (the real limit is on the capture checklist);
/// if the ERP's limit turns out smaller, its rejection is surfaced,
/// and this constant is then lowered to match — never raised past
/// what the ERP accepts without a capture saying so.
pub const MAX_ATTACHMENT_BYTES: usize = 5 * 1024 * 1024;
/// App-side text caps when the served form sets no `maxlength`.
/// Again ours, not the ERP's: they bound what one confirmation can
/// send, and a captured `maxlength` always wins when smaller.
pub const MAX_SUBJECT_CHARS: usize = 200;
pub const MAX_DESCRIPTION_CHARS: usize = 5_000;
pub const MAX_TEXT_FIELD_CHARS: usize = 1_000;

/// Discovery caps: a real grievance form is far below these; past
/// them the page is not the form we think it is.
const MAX_FIELDS: usize = 64;
const MAX_OPTIONS_PER_FIELD: usize = 512;
const MAX_HIDDEN_FIELDS: usize = 64;
const MAX_NAME_BYTES: usize = 128;
const MAX_LABEL_BYTES: usize = 256;
const MAX_OPTION_BYTES: usize = 512;
const MAX_HIDDEN_VALUE_BYTES: usize = 8 * 1024;
const MAX_FILENAME_BYTES: usize = 128;

/// What a discovered control is for. Roles are matched from the
/// served label/name/id/placeholder — never assumed present: a form
/// without a subject field simply has no [`FieldRole::Subject`]
/// field, and a draft carrying a subject then fails loudly instead
/// of silently dropping the student's words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldRole {
    Category,
    SubCategory,
    Subject,
    Description,
    Attachment,
    /// A real served field we render generically from its label,
    /// kind and options (declaration checkbox, location, date, …).
    Other,
}

/// The control kind, as served. `Select`/`Radio`/`Checkbox` carry
/// verbatim options; the rest are free input the UI renders by kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldKind {
    Text,
    TextArea,
    Select,
    Radio,
    Checkbox,
    File,
    Date,
    Number,
    Email,
    Tel,
}

/// One dropdown/radio/checkbox choice, verbatim as served: `value`
/// is what the POST carries, `label` is what the student reads.
/// Neither is invented, translated or reordered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FieldOption {
    pub value: String,
    pub label: String,
    pub disabled: bool,
}

/// One discovered control. `label` is the served label (label
/// element, aria-label, placeholder, or the preceding table-cell
/// text, in that order), whitespace-collapsed and stripped of a
/// trailing required asterisk. `prefilled` is the served default
/// value (selected option / input value / textarea text); it is
/// never shown in `Debug` (it can carry student data).
#[derive(Clone, PartialEq, Eq)]
pub struct GrievanceField {
    pub name: String,
    pub label: String,
    pub role: FieldRole,
    pub kind: FieldKind,
    pub required: bool,
    pub readonly: bool,
    pub options: Vec<FieldOption>,
    pub maxlength: Option<usize>,
    /// Verbatim `accept` entries for a file field (`.pdf`,
    /// `image/*`, …); empty when the form sets none.
    pub accept: Vec<String>,
    pub prefilled: Option<String>,
    /// DOM order within the form, for browser-faithful POST order.
    order: usize,
}

impl fmt::Debug for GrievanceField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GrievanceField")
            .field("name", &self.name)
            .field("label", &self.label)
            .field("role", &self.role)
            .field("kind", &self.kind)
            .field("required", &self.required)
            .field("options", &self.options.len())
            .field("has_prefilled", &self.prefilled.is_some())
            .finish_non_exhaustive()
    }
}

/// How the served form encodes its POST.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormEnctype {
    UrlEncoded,
    Multipart,
}

/// The grievance form as served. In-memory only: the action URL and
/// hidden values are session-scoped and never persisted or logged.
#[derive(Clone, PartialEq, Eq)]
pub struct GrievanceForm {
    /// Absolute, on-pin form action URL. Private: a caller
    /// mutating it after discovery could point the one POST (and
    /// the session cookie it carries) off the ERP origin.
    action: String,
    /// URL the form was served from (Referer on submit).
    page_url: String,
    pub enctype: FormEnctype,
    /// Visible controls in DOM order (hidden fields separate).
    pub fields: Vec<GrievanceField>,
    /// Hidden fields exactly as served (tokens included), with DOM
    /// order for interleaving into the POST body.
    hidden_fields: Vec<(usize, String, String)>,
    /// Named submit button, when the form has one (some portals
    /// require it in the POST body).
    pub submit_field: Option<(String, String)>,
    /// Submit button's visible label, for the UI button text.
    pub submit_label: Option<String>,
}

impl GrievanceForm {
    /// The discovered, on-pin action URL (read-only).
    pub fn action(&self) -> &str {
        &self.action
    }

    /// The page the form was served from (read-only).
    pub fn page_url(&self) -> &str {
        &self.page_url
    }

    pub fn field(&self, role: FieldRole) -> Option<&GrievanceField> {
        self.fields.iter().find(|field| field.role == role)
    }

    /// The UI schema for this form (see [`GrievanceFormSchema`]).
    pub fn schema(&self) -> GrievanceFormSchema {
        GrievanceFormSchema::from_form(self)
    }
}

impl fmt::Debug for GrievanceForm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GrievanceForm")
            .field("enctype", &self.enctype)
            .field("fields", &self.fields)
            .field(
                "hidden_field_names",
                &self
                    .hidden_fields
                    .iter()
                    .map(|(_, name, _)| name.as_str())
                    .collect::<Vec<_>>(),
            )
            .field("submit_label", &self.submit_label)
            .finish_non_exhaustive()
    }
}

// ---------------------------------------------------------------------
// Discovery
// ---------------------------------------------------------------------

#[derive(Default)]
struct RawForm {
    action: Option<String>,
    method: Option<String>,
    enctype: Option<String>,
    controls: Vec<RawControl>,
    submit_field: Option<(String, String)>,
    submit_label: Option<String>,
    /// Every enabled submit control (label, name, value), so
    /// discovery can refuse Save-Draft-vs-Submit ambiguity
    /// instead of silently filing through the first button.
    submits: Vec<(String, Option<String>, String)>,
    has_password: bool,
    has_image_submit: bool,
    has_submit_override: bool,
}

#[derive(Clone)]
struct RawControl {
    tag: String, // input | select | textarea
    input_type: String,
    name: Option<String>,
    id: String,
    placeholder: String,
    aria_label: String,
    value: String,
    required: bool,
    readonly: bool,
    disabled: bool,
    maxlength: Option<usize>,
    accept: Vec<String>,
    options: Vec<FieldOption>,
    selected_value: Option<String>,
    /// An option was marked selected (even disabled/empty):
    /// browser defaulting to the first option must not then
    /// invent a different choice.
    selected_any: bool,
    multiple: bool,
    text_value: String,
    wrapping_label: String,
    preceding_text: String,
    following_text: String,
    checked: bool,
    order: usize,
}

impl RawControl {
    fn hint(&self, label: &str) -> String {
        format!(
            "{} {} {} {} {}",
            label,
            self.name.as_deref().unwrap_or_default(),
            self.id,
            self.placeholder,
            self.aria_label
        )
        .to_ascii_lowercase()
    }
}

/// Read the grievance form from a served Transaction page.
///
/// Errors are loud drift (`UnrecognisedLayout` on [`PAGE`]): no
/// grievance-like form (it may sit behind a New/Add button — capture
/// needed, see docs/GRIEVANCE-WRITE-CAPTURE.md), two equally likely
/// forms, a non-POST method, an off-origin or payment-looking
/// action, a file field without multipart encoding, an unknown
/// required field (required but unlabelled and unclassifiable, or a
/// required choice field with no enabled option), duplicate role
/// fields, or anything past the discovery caps. The client never
/// guesses a field name and files into the guess.
pub fn discover_grievance_form(
    html: &str,
    page_url: &str,
    origin: &Origin,
) -> Result<GrievanceForm, ErpError> {
    if html.len() > MAX_RESPONSE_BODY_BYTES {
        return Err(drift("page exceeds the response size cap"));
    }
    let forms = scan_forms(html);
    let mut candidates: Vec<(usize, RawForm)> = Vec::new();
    for form in forms {
        if form.has_password {
            continue; // the login form is never a grievance form
        }
        let score = candidate_score(&form);
        if score > 0 {
            candidates.push((score, form));
        }
    }
    candidates.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    let mut iter = candidates.into_iter();
    let Some((best_score, raw)) = iter.next() else {
        return Err(drift(
            "no grievance form on the page (capture needed: the form may be behind a New/Add button)",
        ));
    };
    if let Some((second_score, _)) = iter.next()
        && second_score == best_score
    {
        return Err(drift(
            "two equally grievance-like forms on the page; refusing to guess which one files",
        ));
    }
    build_form(raw, page_url, origin)
}

fn drift(detail: impl Into<String>) -> ErpError {
    ErpError::layout(PAGE, detail)
}

/// Grievance-likeness: distinct matched roles, with a textarea or
/// select required (a lone search box labelled "subject" is not a
/// filing form). Zero means not a candidate.
fn candidate_score(form: &RawForm) -> usize {
    let mut roles: Vec<FieldRole> = Vec::new();
    let mut has_long_input = false;
    for control in &form.controls {
        if control.tag == "textarea" || control.tag == "select" {
            has_long_input = true;
        }
        let role = classify(control, &control_label(control, &BTreeMap::new()));
        if role != FieldRole::Other && !roles.contains(&role) {
            roles.push(role);
        }
    }
    if !has_long_input || roles.is_empty() {
        return 0;
    }
    roles.len()
}

fn scan_forms(html: &str) -> Vec<RawForm> {
    let events = scan(html);
    // label[for] text, collected page-wide first (labels may sit
    // outside the form element in table layouts).
    let mut labels_for: BTreeMap<String, String> = BTreeMap::new();
    let mut label_stack: Vec<(Option<String>, String)> = Vec::new();
    let mut in_select_or_textarea = 0usize;
    for event in &events {
        match event {
            Event::StartTag { name, .. } if name == "label" => {
                label_stack.push((event.attr("for").map(str::to_string), String::new()));
            }
            Event::EndTag { name } if name == "label" => {
                if let Some((Some(target), text)) = label_stack.pop() {
                    let text = collapse_ws(&text);
                    if !text.is_empty() {
                        labels_for.entry(target).or_insert(text);
                    }
                }
            }
            Event::StartTag { name, .. } if name == "select" || name == "textarea" => {
                in_select_or_textarea += 1;
            }
            Event::EndTag { name } if name == "select" || name == "textarea" => {
                in_select_or_textarea = in_select_or_textarea.saturating_sub(1);
            }
            Event::Text(text) if in_select_or_textarea == 0 => {
                for (_, buf) in label_stack.iter_mut() {
                    if buf.len() < 1_024 {
                        buf.push_str(text);
                        buf.push(' ');
                    }
                }
            }
            _ => {}
        }
    }

    let mut forms: Vec<RawForm> = Vec::new();
    let mut current: Option<RawForm> = None;
    let mut order = 0usize;
    let mut last_text = String::new();
    // (label text so far, control count when the label opened):
    // text after a wrapped control ("<label><input> I declare…")
    // is only known when the label closes.
    let mut wrapping: Vec<(String, usize)> = Vec::new();
    let mut open_select: Option<RawControl> = None;
    let mut open_option: Option<(Option<String>, bool, bool, String)> = None;
    let mut open_textarea: Option<RawControl> = None;
    let mut open_button: Option<(Option<String>, String, String)> = None;
    // Disabled <fieldset>/<optgroup> disable their controls in a
    // browser; discovery must not offer or submit them.
    let mut fieldset_disabled: Vec<bool> = Vec::new();
    let mut optgroup_disabled = 0usize;

    let finish_option =
        |select: &mut Option<RawControl>,
         option: &mut Option<(Option<String>, bool, bool, String)>| {
            if let (Some(control), Some((value, disabled, selected, text))) =
                (select.as_mut(), option.take())
            {
                let label = collapse_ws(&text);
                let value = value.unwrap_or_else(|| label.clone());
                if selected {
                    control.selected_value = Some(value.clone());
                    control.selected_any = true;
                }
                control.options.push(FieldOption {
                    value,
                    label,
                    disabled,
                });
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
                order = 0;
                last_text.clear();
            }
            Event::EndTag { name } if name == "form" => {
                finish_option(&mut open_select, &mut open_option);
                if let (Some(form), Some(control)) = (current.as_mut(), open_select.take()) {
                    form.controls.push(control);
                }
                if let (Some(form), Some(control)) = (current.as_mut(), open_textarea.take()) {
                    form.controls.push(control);
                }
                last_text.clear();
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
            Event::StartTag { name, .. } if name == "label" => {
                let start = current.as_ref().map_or(0, |f| f.controls.len());
                wrapping.push((String::new(), start));
            }
            Event::EndTag { name } if name == "label" => {
                if let Some((text, start)) = wrapping.pop()
                    && let Some(form) = current.as_mut()
                {
                    for control in form.controls.iter_mut().skip(start) {
                        if control.wrapping_label.is_empty() {
                            control.wrapping_label = text.clone();
                        }
                    }
                }
            }
            Event::Text(text) => {
                let collapsed = collapse_ws(text);
                if let Some((_, _, _, buf)) = open_option.as_mut() {
                    if buf.len() < 1_024 {
                        buf.push_str(text);
                        buf.push(' ');
                    }
                } else if let Some(control) = open_textarea.as_mut() {
                    if control.text_value.len() < MAX_DESCRIPTION_CHARS + 1 {
                        control.text_value.push_str(text);
                    }
                } else if let Some((_, _, buf)) = open_button.as_mut() {
                    if buf.len() < 1_024 {
                        buf.push_str(text);
                        buf.push(' ');
                    }
                } else if !collapsed.is_empty() {
                    // Text right after a radio/checkbox is its
                    // option label (the preceding text is the
                    // question, shared by the whole group).
                    if let Some(form) = current.as_mut()
                        && let Some(last) = form.controls.last_mut()
                        && matches!(last.input_type.as_str(), "radio" | "checkbox")
                        && last.following_text.is_empty()
                    {
                        last.following_text = collapsed.clone();
                    }
                    last_text = collapsed.chars().take(1_024).collect();
                    for (buf, _) in wrapping.iter_mut() {
                        if buf.len() < 1_024 {
                            buf.push_str(text);
                            buf.push(' ');
                        }
                    }
                }
            }
            Event::StartTag { name, .. } if name == "select" => {
                if current.is_some() {
                    order += 1;
                    let mut control = raw_control(event, "select", order, &wrapping, &last_text);
                    control.disabled |= fieldset_disabled.iter().any(|d| *d);
                    if event.attr("form").is_some()
                        && let Some(form) = current.as_mut()
                    {
                        form.has_submit_override = true;
                    }
                    open_select = Some(control);
                }
            }
            Event::StartTag { name, .. } if name == "option" => {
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
                if let (Some(form), Some(control)) = (current.as_mut(), open_select.take()) {
                    form.controls.push(control);
                }
                last_text.clear();
            }
            Event::StartTag { name, .. } if name == "textarea" => {
                if current.is_some() {
                    order += 1;
                    let mut control = raw_control(event, "textarea", order, &wrapping, &last_text);
                    control.disabled |= fieldset_disabled.iter().any(|d| *d);
                    if event.attr("form").is_some()
                        && let Some(form) = current.as_mut()
                    {
                        form.has_submit_override = true;
                    }
                    open_textarea = Some(control);
                }
            }
            Event::EndTag { name } if name == "textarea" => {
                if let (Some(form), Some(control)) = (current.as_mut(), open_textarea.take()) {
                    form.controls.push(control);
                }
                last_text.clear();
            }
            Event::StartTag { name, .. } if name == "button" => {
                if let Some(form) = current.as_mut() {
                    // HTML: missing/invalid button type defaults
                    // to submit; only button/reset/menu do not.
                    let button_type = event
                        .attr("type")
                        .unwrap_or("submit")
                        .trim()
                        .to_ascii_lowercase();
                    let is_submit = !matches!(button_type.as_str(), "button" | "reset" | "menu");
                    if is_submit
                        && (event.attr("formaction").is_some()
                            || event.attr("formmethod").is_some()
                            || event.attr("formenctype").is_some()
                            || event.attr("formtarget").is_some()
                            || event.attr("form").is_some())
                    {
                        form.has_submit_override = true;
                    }
                    open_button = (is_submit && event.attr("disabled").is_none()).then(|| {
                        (
                            event.attr("name").map(str::to_string),
                            event.attr("value").unwrap_or_default().to_string(),
                            String::new(),
                        )
                    });
                }
            }
            Event::EndTag { name } if name == "button" => {
                if let (Some(form), Some((btn_name, btn_value, btn_text))) =
                    (current.as_mut(), open_button.take())
                {
                    let label = collapse_ws(&btn_text);
                    form.submits
                        .push((label.clone(), btn_name.clone(), btn_value.clone()));
                    if form.submit_label.is_none() && !label.is_empty() {
                        form.submit_label = Some(label);
                    }
                    if form.submit_field.is_none()
                        && let Some(btn_name) = btn_name.filter(|n| !n.trim().is_empty())
                    {
                        form.submit_field = Some((btn_name, btn_value));
                    }
                }
            }
            Event::StartTag { name, .. } if name == "input" => {
                let Some(form) = current.as_mut() else {
                    continue;
                };
                let input_type = event.attr("type").unwrap_or("text").to_ascii_lowercase();
                match input_type.as_str() {
                    "password" => form.has_password = true,
                    "image" => form.has_image_submit = true,
                    "submit" => {
                        if event.attr("formaction").is_some()
                            || event.attr("formmethod").is_some()
                            || event.attr("formenctype").is_some()
                            || event.attr("formtarget").is_some()
                            || event.attr("form").is_some()
                        {
                            form.has_submit_override = true;
                        }
                        if event.attr("disabled").is_some() {
                            // Browsers never submit a disabled
                            // button; do not invent its pair.
                        } else {
                            let label = collapse_ws(event.attr("value").unwrap_or_default());
                            form.submits.push((
                                label.clone(),
                                event
                                    .attr("name")
                                    .filter(|n| !n.trim().is_empty())
                                    .map(str::to_string),
                                event.attr("value").unwrap_or_default().to_string(),
                            ));
                            if form.submit_label.is_none() && !label.is_empty() {
                                form.submit_label = Some(label);
                            }
                            if form.submit_field.is_none()
                                && let Some(btn_name) =
                                    event.attr("name").filter(|n| !n.trim().is_empty())
                            {
                                form.submit_field = Some((
                                    btn_name.to_string(),
                                    event.attr("value").unwrap_or_default().to_string(),
                                ));
                            }
                        }
                    }
                    "reset" | "button" => {}
                    _ => {
                        order += 1;
                        if event.attr("form").is_some() {
                            form.has_submit_override = true;
                        }
                        let mut control = raw_control(event, "input", order, &wrapping, &last_text);
                        control.disabled |= fieldset_disabled.iter().any(|d| *d);
                        form.controls.push(control);
                        last_text.clear();
                    }
                }
            }
            _ => {}
        }
    }
    if let Some(form) = current.take() {
        forms.push(form);
    }
    // Attach label[for] text now that every control is known.
    for form in forms.iter_mut() {
        for control in form.controls.iter_mut() {
            if control.wrapping_label.is_empty()
                && let Some(text) = labels_for.get(&control.id)
            {
                control.wrapping_label = text.clone();
            }
        }
    }
    forms
}

fn raw_control(
    event: &Event,
    tag: &str,
    order: usize,
    wrapping: &[(String, usize)],
    last_text: &str,
) -> RawControl {
    let required = event.attr("required").is_some()
        || event
            .attr("aria-required")
            .is_some_and(|v| v.eq_ignore_ascii_case("true"));
    RawControl {
        tag: tag.to_string(),
        input_type: event.attr("type").unwrap_or("text").to_ascii_lowercase(),
        name: event.attr("name").map(str::to_string),
        id: event.attr("id").unwrap_or_default().to_string(),
        placeholder: event.attr("placeholder").unwrap_or_default().to_string(),
        aria_label: event.attr("aria-label").unwrap_or_default().to_string(),
        value: event.attr("value").unwrap_or_default().to_string(),
        required,
        readonly: event.attr("readonly").is_some(),
        disabled: event.attr("disabled").is_some(),
        maxlength: event
            .attr("maxlength")
            .and_then(|v| v.trim().parse::<usize>().ok())
            .filter(|n| *n > 0),
        accept: event
            .attr("accept")
            .map(|raw| {
                raw.split(',')
                    .map(|entry| entry.trim().to_ascii_lowercase())
                    .filter(|entry| !entry.is_empty())
                    .collect()
            })
            .unwrap_or_default(),
        options: Vec::new(),
        selected_value: None,
        selected_any: false,
        multiple: event.attr("multiple").is_some(),
        text_value: String::new(),
        wrapping_label: wrapping
            .last()
            .map(|(text, _)| text.clone())
            .unwrap_or_default(),
        preceding_text: last_text.to_string(),
        following_text: String::new(),
        checked: event.attr("checked").is_some(),
        order,
    }
}

fn collapse_ws(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The label a student would read for this control, and whether the
/// label itself carries the required asterisk.
fn control_label(control: &RawControl, _labels: &BTreeMap<String, String>) -> String {
    for candidate in [
        control.wrapping_label.as_str(),
        control.aria_label.as_str(),
        control.placeholder.as_str(),
        control.preceding_text.as_str(),
    ] {
        let collapsed = collapse_ws(candidate);
        if !collapsed.is_empty() {
            return collapsed;
        }
    }
    String::new()
}

fn classify(control: &RawControl, label: &str) -> FieldRole {
    if control.tag == "input" && control.input_type == "file" {
        return FieldRole::Attachment;
    }
    let hint = control.hint(label);
    let compact: String = hint.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if compact.contains("subcategory") {
        return FieldRole::SubCategory;
    }
    if compact.contains("category")
        || compact.contains("grievancetype")
        || compact.contains("complainttype")
    {
        return FieldRole::Category;
    }
    if compact.contains("subject") || compact.contains("grievancetitle") {
        return FieldRole::Subject;
    }
    if compact.contains("description")
        || compact.contains("remarks")
        || compact.contains("grievancedetail")
        || compact.contains("complaintdetail")
        || (control.tag == "textarea"
            && (compact.contains("grievance") || compact.contains("complaint")))
    {
        return FieldRole::Description;
    }
    FieldRole::Other
}

fn kind_of(control: &RawControl) -> FieldKind {
    match control.tag.as_str() {
        "select" => FieldKind::Select,
        "textarea" => FieldKind::TextArea,
        _ => match control.input_type.as_str() {
            "file" => FieldKind::File,
            "radio" => FieldKind::Radio,
            "checkbox" => FieldKind::Checkbox,
            "date" | "datetime-local" | "month" | "week" | "time" => FieldKind::Date,
            "number" | "range" => FieldKind::Number,
            "email" => FieldKind::Email,
            "tel" => FieldKind::Tel,
            _ => FieldKind::Text,
        },
    }
}

fn build_form(
    mut raw: RawForm,
    page_url: &str,
    origin: &Origin,
) -> Result<GrievanceForm, ErpError> {
    if raw.controls.len() > 1_024 {
        return Err(drift("form carries implausibly many controls"));
    }
    // Several enabled submit controls (Save Draft vs Submit):
    // file through the single one printed as the filing action,
    // or refuse — never silently through the first button.
    if raw.submits.len() > 1 {
        let named: Vec<&(String, Option<String>, String)> = raw
            .submits
            .iter()
            .filter(|(label, _, _)| {
                let lower = label.to_ascii_lowercase();
                ["submit", "file", "register", "apply"]
                    .iter()
                    .any(|word| lower.contains(word))
                    && !lower.contains("draft")
                    && !lower.contains("save")
            })
            .collect();
        match named.as_slice() {
            [only] => {
                raw.submit_label = Some(only.0.clone());
                raw.submit_field = only.1.clone().map(|name| (name, only.2.clone()));
            }
            _ => {
                return Err(drift(
                    "form prints several submit controls with no single one labelled as the filing action; capture needed before filing",
                ));
            }
        }
    }
    if raw.has_submit_override {
        return Err(drift(
            "submit control overrides the form action/method/enctype; capture needed before filing",
        ));
    }
    if raw.has_image_submit {
        return Err(drift(
            "form submits via an image button; capture needed before filing is supported",
        ));
    }
    // A grievance POST must be a POST: a GET form would put the
    // student's complaint in the URL (logs, history, referrers).
    match raw.method.as_deref() {
        Some(method) if method.eq_ignore_ascii_case("post") => {}
        _ => return Err(drift("grievance form does not submit by POST")),
    }
    let enctype = match raw.enctype.as_deref() {
        None => FormEnctype::UrlEncoded,
        Some(value) if value.eq_ignore_ascii_case("application/x-www-form-urlencoded") => {
            FormEnctype::UrlEncoded
        }
        Some(value) if value.eq_ignore_ascii_case("multipart/form-data") => FormEnctype::Multipart,
        Some(_) => {
            return Err(drift(
                "grievance form uses an unsupported enctype; capture needed",
            ));
        }
    };
    let action = match raw.action.as_deref() {
        Some(action) if !action.trim().is_empty() => origin
            .resolve(page_url, action)
            .ok_or_else(|| drift("form action is off the ERP origin"))?,
        _ => origin
            .resolve(page_url, page_url)
            .ok_or_else(|| drift("form page is off the ERP origin"))?,
    };
    // Payment never: refuse a payment-looking target outright, even
    // on-pin. (Menu navigation already excludes payment labels; this
    // is the write-side belt.)
    let action_lower = action.to_ascii_lowercase();
    if ["payment", "pay-now", "paynow", "checkout"]
        .iter()
        .any(|needle| action_lower.contains(needle))
    {
        return Err(drift(
            "form action looks like a payment endpoint; refusing (payment is never built)",
        ));
    }

    let mut fields: Vec<GrievanceField> = Vec::new();
    let mut hidden_fields: Vec<(usize, String, String)> = Vec::new();
    for control in &raw.controls {
        if control.tag == "input" && control.input_type == "hidden" {
            if !control.disabled
                && let Some(name) = control.name.clone().filter(|n| !n.trim().is_empty())
            {
                check_len(&name, MAX_NAME_BYTES, "hidden field name")?;
                check_len(&control.value, MAX_HIDDEN_VALUE_BYTES, "hidden field value")?;
                hidden_fields.push((control.order, name, control.value.clone()));
            }
            continue;
        }
        if control.disabled {
            // Browsers never submit disabled controls. A required
            // disabled control is a contradiction we will not guess
            // through; an optional one is simply not part of filing.
            if control.required {
                return Err(drift(
                    "a required field is disabled; capture needed before filing",
                ));
            }
            continue;
        }
        // An input type this module cannot collect honestly
        // (color, range, search, month, …) is drift, not a text
        // field: a browser sanitises its value differently.
        if control.tag == "input"
            && !matches!(
                control.input_type.as_str(),
                "text"
                    | "number"
                    | "email"
                    | "tel"
                    | "url"
                    | "date"
                    | "datetime-local"
                    | "time"
                    | "radio"
                    | "checkbox"
                    | "file"
                    | ""
            )
        {
            return Err(drift(format!(
                "form carries a {} input this app cannot collect; capture needed before filing",
                control.input_type
            )));
        }
        if control.tag == "select" && control.multiple {
            return Err(drift(
                "form carries a multi-select field; capture needed before filing",
            ));
        }
        let name = control
            .name
            .clone()
            .filter(|n| !n.trim().is_empty())
            .ok_or_else(|| {
                drift(format!(
                    "a {} field has no name; capture needed before filing",
                    control.tag
                ))
            })?;
        check_len(&name, MAX_NAME_BYTES, "field name")?;
        let raw_label = control_label(control, &BTreeMap::new());
        let label_required = raw_label.contains('*');
        let label = collapse_ws(raw_label.trim_end_matches('*').trim());
        check_len(&label, MAX_LABEL_BYTES, "field label")?;
        let role = classify(control, &label);
        let kind = kind_of(control);
        let required = control.required || label_required;

        // Radio/checkbox groups share one name: merge into one field
        // whose options are the served choices, verbatim.
        if matches!(kind, FieldKind::Radio | FieldKind::Checkbox)
            && let Some(existing) = fields.iter_mut().find(|f| f.name == name && f.kind == kind)
        {
            existing.required = existing.required || required;
            let option_value = if control.value.is_empty() {
                "on".to_string()
            } else {
                control.value.clone()
            };
            check_len(&option_value, MAX_OPTION_BYTES, "option value")?;
            if existing.options.len() >= MAX_OPTIONS_PER_FIELD {
                return Err(drift("a choice field has implausibly many options"));
            }
            if control.checked {
                match kind {
                    // Radio group: the last checked wins, as in a
                    // browser.
                    FieldKind::Radio => existing.prefilled = Some(option_value.clone()),
                    // Several checked checkboxes share one name:
                    // the single-value prefilled cannot carry them
                    // all, and sending only the first would file a
                    // different grievance than the form printed.
                    _ if existing.prefilled.is_some() => {
                        return Err(drift(
                            "a checkbox group is served with several boxes checked;                              capture needed before filing",
                        ));
                    }
                    _ => existing.prefilled = Some(option_value.clone()),
                }
            }
            let option_label = if !control.following_text.is_empty() {
                control.following_text.clone()
            } else if label.is_empty() {
                control.value.clone()
            } else {
                label.clone()
            };
            check_len(&option_label, MAX_OPTION_BYTES, "option label")?;
            existing.options.push(FieldOption {
                value: option_value,
                label: option_label,
                disabled: false,
            });
            continue;
        }

        let mut options = control.options.clone();
        if matches!(kind, FieldKind::Radio | FieldKind::Checkbox) {
            options.push(FieldOption {
                value: if control.value.is_empty() {
                    "on".to_string()
                } else {
                    control.value.clone()
                },
                label: if !control.following_text.is_empty() {
                    control.following_text.clone()
                } else if label.is_empty() {
                    control.value.clone()
                } else {
                    label.clone()
                },
                disabled: false,
            });
        }
        if options.len() > MAX_OPTIONS_PER_FIELD {
            return Err(drift("a choice field has implausibly many options"));
        }
        for option in &options {
            check_len(&option.value, MAX_OPTION_BYTES, "option value")?;
            check_len(&option.label, MAX_OPTION_BYTES, "option label")?;
        }
        let prefilled = match kind {
            FieldKind::Select => {
                if control.selected_any {
                    // A selected-but-disabled/empty option is the
                    // served choice: never replace it with the
                    // first enabled option the student did not pick.
                    control.selected_value.clone().filter(|value| {
                        !value.is_empty()
                            && options.iter().any(|o| &o.value == value && !o.disabled)
                    })
                } else {
                    // Nothing marked selected: a browser submits
                    // the first enabled option.
                    options
                        .iter()
                        .find(|o| !o.disabled)
                        .map(|o| o.value.clone())
                        .filter(|value| !value.is_empty())
                }
            }
            FieldKind::TextArea => {
                let text = control.text_value.trim().to_string();
                (!text.is_empty()).then_some(text)
            }
            FieldKind::Radio | FieldKind::Checkbox => control.checked.then(|| {
                if control.value.is_empty() {
                    "on".to_string()
                } else {
                    control.value.clone()
                }
            }),
            FieldKind::File => None,
            _ => (!control.value.is_empty()).then(|| control.value.clone()),
        };
        fields.push(GrievanceField {
            name,
            label,
            role,
            kind,
            required,
            readonly: control.readonly,
            options,
            maxlength: control.maxlength,
            accept: control.accept.clone(),
            prefilled,
            order: control.order,
        });
    }

    if fields.len() > MAX_FIELDS || hidden_fields.len() > MAX_HIDDEN_FIELDS {
        return Err(drift("form has implausibly many fields"));
    }
    // Duplicate names outside radio/checkbox groups are ambiguous:
    // which value would the ERP read?
    let mut seen: Vec<&str> = Vec::new();
    for field in &fields {
        if seen.contains(&field.name.as_str()) {
            return Err(drift(format!(
                "field name '{}' appears twice; capture needed before filing",
                field.name
            )));
        }
        seen.push(field.name.as_str());
    }
    // One field per role (category vs sub-category are distinct).
    for role in [
        FieldRole::Category,
        FieldRole::SubCategory,
        FieldRole::Subject,
        FieldRole::Description,
        FieldRole::Attachment,
    ] {
        if fields.iter().filter(|f| f.role == role).count() > 1 {
            return Err(drift(format!(
                "two {role:?} fields on one form; capture needed before filing"
            )));
        }
    }
    if !fields.iter().any(|f| {
        matches!(
            f.role,
            FieldRole::Category | FieldRole::Subject | FieldRole::Description
        )
    }) {
        return Err(drift(
            "form carries no category, subject or description field",
        ));
    }
    // Unknown required = loud. A required field we can render
    // (label + kind + options) is fine; a required field with no
    // label and no role is a question we cannot ask the student.
    for field in &fields {
        if !field.required {
            continue;
        }
        if field.label.is_empty() && field.role == FieldRole::Other {
            return Err(drift(format!(
                "required field '{}' has no label and no known role; capture needed before filing",
                field.name
            )));
        }
        if matches!(field.kind, FieldKind::Select | FieldKind::Radio)
            && !field
                .options
                .iter()
                .any(|o| !o.disabled && !o.value.is_empty())
        {
            return Err(drift(format!(
                "required choice field '{}' has no enabled option; capture needed",
                field.name
            )));
        }
    }
    // A file field without multipart uploads only a filename in a
    // browser; filing that way would silently lose the attachment.
    if fields.iter().any(|f| f.kind == FieldKind::File) && enctype != FormEnctype::Multipart {
        return Err(drift(
            "form has an attachment field but is not multipart; capture needed before filing",
        ));
    }
    if let Some(label) = &raw.submit_label {
        let lower = label.to_ascii_lowercase();
        if lower.contains("pay") && lower.contains("now") {
            return Err(drift(
                "submit button looks like payment; refusing (payment is never built)",
            ));
        }
    }
    // Payment-shaped field labels/names refuse too (the module
    // doc promises action *or labels*): a card/CVV/UPI field on a
    // grievance form is not a grievance form.
    for field in &fields {
        let hint = format!("{} {}", field.name, field.label).to_ascii_lowercase();
        // Short markers as whole tokens only: "grouping" and
        // "occupier" contain "upi" and are not payment fields.
        let token_payment = hint
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|token| matches!(token, "cvv" | "upi"));
        if token_payment
            || [
                "cardnumber",
                "card_number",
                "card number",
                "credit card",
                "debit card",
                "payment",
                "paynow",
                "pay now",
                "amount payable",
            ]
            .iter()
            .any(|needle| hint.contains(needle))
        {
            return Err(drift(
                "form carries a payment-shaped field; refusing (payment is never built)",
            ));
        }
    }

    Ok(GrievanceForm {
        action,
        page_url: page_url.to_string(),
        enctype,
        fields,
        hidden_fields,
        submit_field: raw.submit_field,
        submit_label: raw.submit_label,
    })
}

fn check_len(value: &str, cap: usize, what: &str) -> Result<(), ErpError> {
    if value.len() > cap {
        return Err(drift(format!("{what} exceeds the discovery cap")));
    }
    Ok(())
}

// ---------------------------------------------------------------------
// Draft + validation
// ---------------------------------------------------------------------

/// One attachment the student picked. Bytes are held only until the
/// one POST is sent; `Debug` shows size and extension only (the
/// filename itself can be personal).
#[derive(Clone, PartialEq, Eq)]
pub struct Attachment {
    pub filename: String,
    pub bytes: Vec<u8>,
}

impl fmt::Debug for Attachment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Attachment")
            .field("extension", &extension_of(&self.filename))
            .field("size", &self.bytes.len())
            .finish_non_exhaustive()
    }
}

/// What the student typed/picked, by role. `extra` carries generic
/// ([`FieldRole::Other`]) field values by served field name. A role
/// value for a field the form does not have is an error, never a
/// silent drop.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct GrievanceDraft {
    pub category: Option<String>,
    pub sub_category: Option<String>,
    pub subject: Option<String>,
    pub description: Option<String>,
    pub attachment: Option<Attachment>,
    pub extra: Vec<(String, Vec<String>)>,
}

/// Lengths only: the subject/description are the student's words
/// and must never ride into a log line via `Debug`.
impl fmt::Debug for GrievanceDraft {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GrievanceDraft")
            .field("has_category", &self.category.is_some())
            .field("has_sub_category", &self.sub_category.is_some())
            .field(
                "subject_chars",
                &self.subject.as_ref().map(|v| v.chars().count()),
            )
            .field(
                "description_chars",
                &self.description.as_ref().map(|v| v.chars().count()),
            )
            .field("has_attachment", &self.attachment.is_some())
            .field("extra_fields", &self.extra.len())
            .finish()
    }
}

/// The confirmation screen's content: every value that will be
/// sent, with served labels and chosen option labels verbatim.
/// Hidden tokens are not shown (they are not the student's words);
/// the attachment row is name + size.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct ConfirmationSummary {
    pub rows: Vec<(String, String)>,
    pub attachment: Option<(String, usize)>,
    /// Short digest binding the confirmation to this exact payload;
    /// any edit produces a different prepared grievance (and the UI
    /// must ask again). Not a secret, not persisted.
    pub digest: String,
}

impl fmt::Debug for ConfirmationSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Rows are the student's subject/description: labels and
        // lengths only, never the words.
        f.debug_struct("ConfirmationSummary")
            .field(
                "rows",
                &self
                    .rows
                    .iter()
                    .map(|(label, value)| (label.as_str(), value.chars().count()))
                    .collect::<Vec<_>>(),
            )
            .field("has_attachment", &self.attachment.is_some())
            .field("digest", &self.digest)
            .finish()
    }
}

/// A validated, immutable grievance ready for confirmation. The
/// only way to obtain one is [`prepare`]; the only way to send one
/// is through [`GrievanceSubmission`]'s confirm-then-submit gate.
/// Not `Clone`: a cloned preparation could be confirmed twice
/// and file the same grievance twice.
pub struct PreparedGrievance {
    form: GrievanceForm,
    /// (DOM order, name, values) for every visible field being sent.
    values: Vec<(usize, String, Vec<String>)>,
    attachment: Option<(String, Attachment)>, // (field name, file)
    summary: ConfirmationSummary,
}

impl PreparedGrievance {
    pub fn summary(&self) -> &ConfirmationSummary {
        &self.summary
    }
}

impl fmt::Debug for PreparedGrievance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PreparedGrievance")
            .field(
                "field_names",
                &self
                    .values
                    .iter()
                    .map(|(_, name, _)| name.as_str())
                    .collect::<Vec<_>>(),
            )
            .field("has_attachment", &self.attachment.is_some())
            .field("digest", &self.summary.digest)
            .finish_non_exhaustive()
    }
}

fn invalid(message: impl Into<String>) -> ErpError {
    ErpError::InvalidArgument(message.into())
}

/// Validate a draft against the discovered form. Every served
/// required field must be satisfied, every choice value must be a
/// verbatim served option, text respects the served `maxlength`
/// (or our cap when none is served), and the attachment respects
/// the size/type caps. Nothing is sent here.
pub fn prepare(
    form: &GrievanceForm,
    draft: &GrievanceDraft,
) -> Result<PreparedGrievance, ErpError> {
    // Role values for fields the form does not carry: loud, so the
    // student's words are never silently dropped.
    for (role, value, what) in [
        (FieldRole::Category, &draft.category, "category"),
        (FieldRole::SubCategory, &draft.sub_category, "sub-category"),
        (FieldRole::Subject, &draft.subject, "subject"),
        (FieldRole::Description, &draft.description, "description"),
    ] {
        if value.as_deref().is_some_and(|v| !v.trim().is_empty()) && form.field(role).is_none() {
            return Err(invalid(format!(
                "the ERP form has no {what} field; refusing to drop what you wrote"
            )));
        }
    }
    if draft.attachment.is_some() && form.field(FieldRole::Attachment).is_none() {
        return Err(invalid(
            "the ERP form has no attachment field; refusing to drop your file",
        ));
    }
    for (name, _) in &draft.extra {
        if draft.extra.iter().filter(|(n, _)| n == name).count() > 1 {
            return Err(invalid(format!(
                "'{name}' was supplied more than once; refusing to drop one"
            )));
        }
        match form.fields.iter().find(|f| &f.name == name) {
            None => {
                return Err(invalid(format!("'{name}' is not a field on the ERP form")));
            }
            Some(field) if field.role != FieldRole::Other => {
                return Err(invalid(format!(
                    "'{name}' is the {:?} field; set it by role, not as an extra",
                    field.role
                )));
            }
            Some(_) => {}
        }
    }

    let mut values: Vec<(usize, String, Vec<String>)> = Vec::new();
    let mut rows: Vec<(String, String)> = Vec::new();
    let mut attachment: Option<(String, Attachment)> = None;

    for field in &form.fields {
        let label = display_label(field);
        match field.role {
            FieldRole::Attachment => match (&draft.attachment, field.required) {
                (Some(file), _) => {
                    let checked = check_attachment(field, file)?;
                    rows.push((
                        label,
                        format!("{} ({} bytes)", checked.filename, checked.bytes.len()),
                    ));
                    attachment = Some((field.name.clone(), checked));
                }
                (None, true) => {
                    return Err(invalid(format!("{label} is required")));
                }
                (None, false) => {}
            },
            FieldRole::Category
            | FieldRole::SubCategory
            | FieldRole::Subject
            | FieldRole::Description => {
                let raw = match field.role {
                    FieldRole::Category => &draft.category,
                    FieldRole::SubCategory => &draft.sub_category,
                    FieldRole::Subject => &draft.subject,
                    _ => &draft.description,
                };
                let value = raw.as_deref().map(str::trim).filter(|v| !v.is_empty());
                if field.readonly && value.is_some_and(|v| Some(v) != field.prefilled.as_deref()) {
                    return Err(invalid(format!(
                        "{label} is fixed by the ERP and cannot be changed"
                    )));
                }
                match value {
                    Some(value) => {
                        let display = check_value(field, value)?;
                        values.push((field.order, field.name.clone(), vec![value.to_string()]));
                        rows.push((label, display));
                    }
                    None if field.required => {
                        return Err(invalid(format!("{label} is required")));
                    }
                    None => {
                        // Optional and untouched: send the served
                        // default exactly as a browser would, or an
                        // empty value for text-like fields.
                        if let Some(prefilled) = &field.prefilled {
                            // Sent, so shown: the summary is every
                            // value that will travel.
                            let display =
                                check_value(field, prefilled).unwrap_or_else(|_| prefilled.clone());
                            rows.push((label.clone(), display));
                            values.push((field.order, field.name.clone(), vec![prefilled.clone()]));
                        } else if matches!(
                            field.kind,
                            FieldKind::Text
                                | FieldKind::TextArea
                                | FieldKind::Date
                                | FieldKind::Number
                                | FieldKind::Email
                                | FieldKind::Tel
                        ) {
                            values.push((field.order, field.name.clone(), vec![String::new()]));
                        }
                    }
                }
            }
            FieldRole::Other => {
                let supplied: Vec<String> = draft
                    .extra
                    .iter()
                    .find(|(name, _)| name == &field.name)
                    .map(|(_, values)| values.clone())
                    .unwrap_or_default();
                let supplied: Vec<String> = supplied
                    .into_iter()
                    .map(|v| v.trim().to_string())
                    .filter(|v| !v.is_empty())
                    .collect();
                if supplied.is_empty() {
                    if let Some(prefilled) = &field.prefilled {
                        let display =
                            check_value(field, prefilled).unwrap_or_else(|_| prefilled.clone());
                        rows.push((label.clone(), display));
                        values.push((field.order, field.name.clone(), vec![prefilled.clone()]));
                    } else if field.required {
                        return Err(invalid(format!("{label} is required")));
                    }
                    continue;
                }
                if field.readonly {
                    return Err(invalid(format!(
                        "{label} is fixed by the ERP and cannot be changed"
                    )));
                }
                let mut displays = Vec::new();
                for value in &supplied {
                    displays.push(check_value(field, value)?);
                }
                if !matches!(field.kind, FieldKind::Checkbox) && supplied.len() > 1 {
                    return Err(invalid(format!("{label} takes one value")));
                }
                rows.push((label, displays.join(", ")));
                values.push((field.order, field.name.clone(), supplied));
            }
        }
    }

    let digest = payload_digest(form, &values, attachment.as_ref());
    let summary = ConfirmationSummary {
        rows,
        attachment: attachment
            .as_ref()
            .map(|(_, file)| (file.filename.clone(), file.bytes.len())),
        digest,
    };
    Ok(PreparedGrievance {
        form: form.clone(),
        values,
        attachment,
        summary,
    })
}

fn display_label(field: &GrievanceField) -> String {
    if field.label.is_empty() {
        match field.role {
            FieldRole::Category => "Category".to_string(),
            FieldRole::SubCategory => "Sub-category".to_string(),
            FieldRole::Subject => "Subject".to_string(),
            FieldRole::Description => "Description".to_string(),
            FieldRole::Attachment => "Attachment".to_string(),
            FieldRole::Other => field.name.clone(),
        }
    } else {
        field.label.clone()
    }
}

/// Validate one value against its field; returns the display form
/// for the confirmation screen (the verbatim option label for
/// choice fields, the value itself for free text).
fn check_value(field: &GrievanceField, value: &str) -> Result<String, ErpError> {
    let label = display_label(field);
    if matches!(
        field.kind,
        FieldKind::Select | FieldKind::Radio | FieldKind::Checkbox
    ) {
        let option = field
            .options
            .iter()
            .find(|o| o.value == value)
            .ok_or_else(|| {
                invalid(format!(
                    "that value is not one of the ERP's {label} options"
                ))
            })?;
        if option.disabled {
            return Err(invalid(format!(
                "the ERP's {label} option '{}' is disabled",
                option.label
            )));
        }
        if field.required && value.is_empty() {
            return Err(invalid(format!("{label} is required")));
        }
        return Ok(option.label.clone());
    }
    if value
        .chars()
        .any(|c| c.is_control() && c != '\n' && c != '\t')
    {
        return Err(invalid(format!("{label} contains control characters")));
    }
    let app_cap = match field.role {
        FieldRole::Subject => MAX_SUBJECT_CHARS,
        FieldRole::Description => MAX_DESCRIPTION_CHARS,
        _ => MAX_TEXT_FIELD_CHARS,
    };
    // A smaller served maxlength wins; a larger one does not
    // raise the app cap.
    let cap = field
        .maxlength
        .map_or(app_cap, |served| served.min(app_cap));
    if value.chars().count() > cap {
        return Err(invalid(format!(
            "{label} is longer than the {cap}-character limit"
        )));
    }
    Ok(value.to_string())
}

fn extension_of(filename: &str) -> String {
    filename
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_default()
}

/// Attachment gate: size cap, served `accept` honoured verbatim,
/// our allowlist when the form sets none, executable types refused
/// regardless, and magic bytes checked for pdf/png/jpeg so a
/// renamed executable cannot ride in as a "photo". Returns the
/// attachment with a sanitised filename.
fn check_attachment(field: &GrievanceField, file: &Attachment) -> Result<Attachment, ErpError> {
    let label = display_label(field);
    if file.bytes.is_empty() {
        return Err(invalid(format!("{label} file is empty")));
    }
    if file.bytes.len() > MAX_ATTACHMENT_BYTES {
        return Err(invalid(format!(
            "{label} file is {} bytes; the limit is {MAX_ATTACHMENT_BYTES} bytes",
            file.bytes.len()
        )));
    }
    let filename = sanitise_filename(&file.filename)
        .ok_or_else(|| invalid(format!("{label} filename is not usable")))?;
    let ext = extension_of(&filename);
    const NEVER: &[&str] = &[
        "exe", "bat", "cmd", "sh", "ps1", "js", "mjs", "html", "htm", "xhtml", "svg", "php", "asp",
        "aspx", "jsp", "jar", "apk", "msi", "dll", "scr", "com", "vbs", "vbe", "jse", "wsf", "wsh",
        "hta", "pif", "gadget", "reg", "lnk", "url", "scf", "cpl", "inf", "msc", "msp", "chm",
        "docm", "xlsm", "pptm", "iso", "img",
    ];
    if NEVER.contains(&ext.as_str()) {
        return Err(invalid(format!(
            "{label} file type '.{ext}' is never accepted"
        )));
    }
    if field.accept.is_empty() {
        // No served rule captured: our conservative allowlist.
        if !matches!(ext.as_str(), "pdf" | "png" | "jpg" | "jpeg") {
            return Err(invalid(format!(
                "{label} accepts PDF or photo (png/jpg) files; '.{ext}' is not one"
            )));
        }
    } else if !accept_matches(&field.accept, &ext) {
        return Err(invalid(format!(
            "{label} accepts {}; '.{ext}' is not one",
            field.accept.join(", ")
        )));
    }
    let magic_ok = match ext.as_str() {
        "pdf" => file.bytes.starts_with(b"%PDF-"),
        "png" => file.bytes.starts_with(&[0x89, b'P', b'N', b'G']),
        "jpg" | "jpeg" => file.bytes.starts_with(&[0xFF, 0xD8, 0xFF]),
        _ => true, // served-accept types we cannot sniff: extension is the rule
    };
    if !magic_ok {
        return Err(invalid(format!(
            "{label} file content does not match its '.{ext}' type"
        )));
    }
    Ok(Attachment {
        filename,
        bytes: file.bytes.clone(),
    })
}

fn accept_matches(accept: &[String], ext: &str) -> bool {
    let mime = match ext {
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "txt" => "text/plain",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        _ => "",
    };
    accept.iter().any(|entry| {
        entry == "*/*"
            || entry == &format!(".{ext}")
            || (!mime.is_empty() && entry == mime)
            || (entry.ends_with("/*")
                && !mime.is_empty()
                && mime.starts_with(entry.trim_end_matches('*')))
    })
}

fn sanitise_filename(raw: &str) -> Option<String> {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or_default().trim();
    let cleaned: String = base
        .chars()
        .filter(|c| !c.is_control() && *c != '"' && *c != '\'')
        .collect();
    let cleaned = cleaned.trim().trim_start_matches('.').to_string();
    if cleaned.is_empty() || cleaned.len() > MAX_FILENAME_BYTES {
        return None;
    }
    Some(cleaned)
}

fn payload_digest(
    form: &GrievanceForm,
    values: &[(usize, String, Vec<String>)],
    attachment: Option<&(String, Attachment)>,
) -> String {
    // FNV-1a over the canonical payload: binds one confirmation to
    // one exact set of values. Not a security hash — the gate is
    // the state machine, this only detects "edited after confirm".
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |bytes: &[u8]| {
        for byte in bytes {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    };
    feed(form.action.as_bytes());
    for (_, name, vals) in values {
        feed(name.as_bytes());
        for value in vals {
            feed(value.as_bytes());
        }
    }
    if let Some((name, file)) = attachment {
        feed(name.as_bytes());
        feed(file.filename.as_bytes());
        feed(&file.bytes);
    }
    format!("{hash:016x}")
}

// ---------------------------------------------------------------------
// Request building
// ---------------------------------------------------------------------

impl PreparedGrievance {
    /// The one POST this confirmation may send. `retry` is false:
    /// a grievance submitted twice is two grievances. Field order
    /// follows the served DOM order (hidden tokens interleaved as
    /// served, submit button last), exactly as a browser sends it.
    pub fn build_request(&self, cookie_header: Option<&str>) -> Request {
        let form = &self.form;
        // (order, name, value, file)
        let mut parts: Vec<(usize, String, String, Option<Attachment>)> = Vec::new();
        for (order, name, value) in &form.hidden_fields {
            parts.push((*order, name.clone(), value.clone(), None));
        }
        for (order, name, vals) in &self.values {
            for value in vals {
                parts.push((*order, name.clone(), value.clone(), None));
            }
        }
        if let Some((name, file)) = &self.attachment {
            let order = form
                .fields
                .iter()
                .find(|f| &f.name == name)
                .map_or(usize::MAX - 1, |f| f.order);
            parts.push((order, name.clone(), String::new(), Some(file.clone())));
        }
        parts.sort_by_key(|(order, _, _, _)| *order);
        if let Some((name, value)) = &form.submit_field {
            parts.push((usize::MAX, name.clone(), value.clone(), None));
        }

        let mut request = match form.enctype {
            FormEnctype::UrlEncoded => {
                let pairs: Vec<(&str, &str)> = parts
                    .iter()
                    .map(|(_, name, value, _)| (name.as_str(), value.as_str()))
                    .collect();
                Request {
                    method: Method::Post,
                    url: form.action.clone(),
                    headers: vec![(
                        "Content-Type".into(),
                        "application/x-www-form-urlencoded".into(),
                    )],
                    body: form_encode(&pairs).into_bytes(),
                    retry: false,
                }
            }
            FormEnctype::Multipart => {
                let boundary = multipart_boundary(&parts);
                let mut body: Vec<u8> = Vec::new();
                for (_, name, value, file) in &parts {
                    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
                    match file {
                        Some(file) => {
                            body.extend_from_slice(
                                format!(
                                    "Content-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\n",
                                    escape_disposition(name),
                                    escape_disposition(&file.filename)
                                )
                                .as_bytes(),
                            );
                            body.extend_from_slice(
                                format!(
                                    "Content-Type: {}\r\n\r\n",
                                    content_type_of(&file.filename)
                                )
                                .as_bytes(),
                            );
                            body.extend_from_slice(&file.bytes);
                        }
                        None => {
                            body.extend_from_slice(
                                format!(
                                    "Content-Disposition: form-data; name=\"{}\"\r\n\r\n",
                                    escape_disposition(name)
                                )
                                .as_bytes(),
                            );
                            body.extend_from_slice(value.as_bytes());
                        }
                    }
                    body.extend_from_slice(b"\r\n");
                }
                body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
                Request {
                    method: Method::Post,
                    url: form.action.clone(),
                    headers: vec![(
                        "Content-Type".into(),
                        format!("multipart/form-data; boundary={boundary}"),
                    )],
                    body,
                    retry: false,
                }
            }
        };
        request = request.header("Referer", form.page_url.clone());
        if let Some(cookie) = cookie_header.filter(|c| !c.is_empty()) {
            request = request.header("Cookie", cookie.to_string());
        }
        request.once()
    }
}

fn escape_disposition(value: &str) -> String {
    value
        .chars()
        .filter(|c| !c.is_control() && *c != '"' && *c != '\\')
        .collect()
}

fn content_type_of(filename: &str) -> &'static str {
    match extension_of(filename).as_str() {
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "txt" => "text/plain",
        _ => "application/octet-stream",
    }
}

fn multipart_boundary(parts: &[(usize, String, String, Option<Attachment>)]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for (_, name, value, file) in parts {
        for byte in name.bytes().chain(value.bytes()) {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        if let Some(file) = file {
            for byte in &file.bytes {
                hash ^= u64::from(*byte);
                hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
    }
    let mut boundary = format!("----mitaoemate{hash:016x}");
    // The boundary must not occur inside the payload.
    let collides = |boundary: &str| {
        parts.iter().any(|(_, name, value, file)| {
            name.contains(boundary)
                || value.contains(boundary)
                || file.as_ref().is_some_and(|f| {
                    f.filename.contains(boundary)
                        || f.bytes
                            .windows(boundary.len())
                            .any(|w| w == boundary.as_bytes())
                })
        })
    };
    while collides(&boundary) {
        boundary.push('x');
    }
    boundary
}

// ---------------------------------------------------------------------
// Submission gate: one confirmation = one POST
// ---------------------------------------------------------------------

/// Live filing vs demo. Demo validates and confirms but its submit
/// refuses before any transport call — demo data must never reach
/// the ERP, and a demo account must never file a real grievance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubmissionMode {
    Live,
    Demo,
}

/// Why a submit call itself was refused (nothing was sent).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SubmitRefusal {
    #[error("grievance is not confirmed yet")]
    NotConfirmed,
    #[error(
        "this grievance was already submitted; check the grievance history instead of sending again"
    )]
    AlreadyFinished,
    #[error("demo mode: submitting is disabled")]
    DemoDisabled,
    #[error("submitting is turned off in MITAOE Mate for now; nothing was submitted")]
    SubmitDisabled,
}

/// What one POST came back as. Only [`SubmitOutcome::NotSent`] may
/// be re-armed (by a fresh explicit confirmation); every other
/// outcome is terminal for this submission object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubmitOutcome {
    /// The ERP printed a success message. `reference` is the
    /// grievance/complaint id when the page prints one.
    Accepted { reference: Option<String> },
    /// The ERP answered without a recognisable success or error
    /// (redirect, blank form again, unfamiliar wording). It may
    /// have filed: check the history, never auto-resend.
    SubmittedUnverified,
    /// The ERP refused the filing and said why (its wording,
    /// capped and sanitised). Nothing was filed; the student may
    /// fix the draft and confirm a new submission.
    Rejected { message: String },
    /// The outcome cannot be known from here (sent-unknown, 5xx,
    /// session bounce). The grievance may already exist: check the
    /// history before even thinking of filing again.
    OutcomeUnknown { reason: UnknownReason },
    /// Provably never sent (no bytes left the device). The only
    /// outcome a fresh confirmation may retry.
    NotSent { message: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnknownReason {
    SentUnknown,
    ResponseTooLarge,
    ServerError(u16),
    SessionExpired,
}

/// The submission state machine. `&mut self` plus consuming the
/// armed confirmation makes double-submit impossible in safe code:
/// the second call finds [`SubmitRefusal::AlreadyFinished`] (or
/// `NotConfirmed`) and sends nothing.
pub struct GrievanceSubmission {
    mode: SubmissionMode,
    state: SubmissionState,
}

enum SubmissionState {
    AwaitingConfirmation(PreparedGrievance),
    Confirmed(PreparedGrievance),
    Sending,
    NotSent(PreparedGrievance),
    Finished(SubmitOutcome),
}

impl GrievanceSubmission {
    pub fn new(prepared: PreparedGrievance, mode: SubmissionMode) -> Self {
        Self {
            mode,
            state: SubmissionState::AwaitingConfirmation(prepared),
        }
    }

    pub fn summary(&self) -> Option<&ConfirmationSummary> {
        match &self.state {
            SubmissionState::AwaitingConfirmation(p)
            | SubmissionState::Confirmed(p)
            | SubmissionState::NotSent(p) => Some(p.summary()),
            SubmissionState::Sending | SubmissionState::Finished(_) => None,
        }
    }

    /// The student confirmed the summary exactly as shown. Arms
    /// exactly one POST. Confirming again (double-tap on the
    /// confirm button) is a no-op, not a second arm.
    pub fn confirm(&mut self) -> Result<(), SubmitRefusal> {
        match std::mem::replace(&mut self.state, SubmissionState::Sending) {
            SubmissionState::AwaitingConfirmation(p) | SubmissionState::NotSent(p) => {
                self.state = SubmissionState::Confirmed(p);
                Ok(())
            }
            SubmissionState::Confirmed(p) => {
                self.state = SubmissionState::Confirmed(p);
                Ok(())
            }
            SubmissionState::Finished(outcome) => {
                self.state = SubmissionState::Finished(outcome);
                Err(SubmitRefusal::AlreadyFinished)
            }
            SubmissionState::Sending => Err(SubmitRefusal::NotConfirmed),
        }
    }

    /// Send the one armed POST. Refuses (sending nothing) when not
    /// confirmed, already finished, or in demo mode. The transport
    /// is called at most once per confirmation, and an unknown
    /// outcome is terminal — there is no retry path in this type.
    pub async fn submit<T: Transport>(
        &mut self,
        transport: &T,
        cookie_header: Option<&str>,
    ) -> Result<SubmitOutcome, SubmitRefusal> {
        // The central switch first, before any state is consumed.
        if !crate::write_submit_allowed() {
            return Err(SubmitRefusal::SubmitDisabled);
        }
        if self.mode == SubmissionMode::Demo {
            return Err(SubmitRefusal::DemoDisabled);
        }
        let prepared = match std::mem::replace(&mut self.state, SubmissionState::Sending) {
            SubmissionState::Confirmed(p) => p,
            SubmissionState::AwaitingConfirmation(p) => {
                self.state = SubmissionState::AwaitingConfirmation(p);
                return Err(SubmitRefusal::NotConfirmed);
            }
            SubmissionState::NotSent(p) => {
                self.state = SubmissionState::NotSent(p);
                return Err(SubmitRefusal::NotConfirmed);
            }
            SubmissionState::Finished(outcome) => {
                self.state = SubmissionState::Finished(outcome);
                return Err(SubmitRefusal::AlreadyFinished);
            }
            SubmissionState::Sending => return Err(SubmitRefusal::NotConfirmed),
        };
        let request = prepared.build_request(cookie_header);
        let outcome = match transport.send(request, MAX_RESPONSE_BODY_BYTES).await {
            Ok(response) => {
                if !response.within_caps(MAX_RESPONSE_BODY_BYTES) {
                    SubmitOutcome::OutcomeUnknown {
                        reason: UnknownReason::ResponseTooLarge,
                    }
                } else {
                    let html = response.body_text().unwrap_or_default();
                    classify_submit_response(response.status, &html)
                }
            }
            Err(error) => match error.kind {
                TransportErrorKind::NeverSent | TransportErrorKind::InvalidRequest => {
                    SubmitOutcome::NotSent {
                        message: error.message,
                    }
                }
                TransportErrorKind::SentUnknown => SubmitOutcome::OutcomeUnknown {
                    reason: UnknownReason::SentUnknown,
                },
                TransportErrorKind::TooLarge => SubmitOutcome::OutcomeUnknown {
                    reason: UnknownReason::ResponseTooLarge,
                },
            },
        };
        self.state = match &outcome {
            // Never sent: keep the prepared grievance so a fresh
            // explicit confirmation can arm one more POST.
            SubmitOutcome::NotSent { .. } => SubmissionState::NotSent(prepared),
            _ => SubmissionState::Finished(outcome.clone()),
        };
        Ok(outcome)
    }
}

/// Classify the POST's answer. Wording-based and conservative: an
/// unrecognised 2xx/3xx is `SubmittedUnverified`, never a claimed
/// success and never a licence to resend. The success/error phrases
/// are generic portal English until the capture checklist confirms
/// MasterSoft's exact wording.
pub fn classify_submit_response(status: u16, html: &str) -> SubmitOutcome {
    if status == 401 || status == 403 || page_has_login_form(html) {
        return SubmitOutcome::OutcomeUnknown {
            reason: UnknownReason::SessionExpired,
        };
    }
    if (500..600).contains(&status) {
        return SubmitOutcome::OutcomeUnknown {
            reason: UnknownReason::ServerError(status),
        };
    }
    if (400..500).contains(&status) {
        // A refusal status is a refusal even when the page template
        // carries success wording from an earlier filing.
        return SubmitOutcome::Rejected {
            message: format!("ERP refused the filing (HTTP {status})"),
        };
    }
    let text = visible_text(&scan(html));
    let lower = text.to_ascii_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|n| lower.contains(n));
    let negated = [
        "not successfully",
        "n't successfully",
        "not submitted",
        "n't submitted",
    ]
    .iter()
    .any(|marker| lower.contains(marker));
    let success = !negated
        && has(&[
            "successfully submitted",
            "submitted successfully",
            "grievance submitted",
            "complaint registered",
            "grievance registered",
            "successfully registered",
            "thank you for your grievance",
        ]);
    let rejection = has(&[
        "please select",
        "please enter",
        "is required",
        "are required",
        "invalid",
        "failed to submit",
        "submission failed",
        "error occurred",
        "already exists",
        "file size",
        "file type not allowed",
    ]);
    // Success beside rejection wording (a banner over a
    // re-printed form) proves neither.
    if success && !rejection {
        return SubmitOutcome::Accepted {
            reference: extract_reference(&text),
        };
    }
    if rejection && !success {
        return SubmitOutcome::Rejected {
            message: sanitise_message(&text),
        };
    }
    // Redirect, fresh form, unfamiliar wording: it may have filed.
    SubmitOutcome::SubmittedUnverified
}

/// Pull a printed grievance/complaint/reference id out of the
/// success page, when one is labelled. Bounded and token-shaped;
/// anything else is `None`, never a guess.
fn extract_reference(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    for label in [
        "grievance id",
        "grievance no",
        "complaint id",
        "complaint no",
        "reference id",
        "reference no",
        "ticket id",
        "ticket no",
    ] {
        if let Some(pos) = lower.find(label) {
            let tail = text.get(pos + label.len()..).unwrap_or_default();
            let token: String = tail
                .trim_start_matches(|c: char| !c.is_ascii_alphanumeric())
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '/')
                .take(32)
                .collect();
            if token.len() >= 3 && token.chars().any(|c| c.is_ascii_digit()) {
                return Some(token);
            }
        }
    }
    None
}

fn sanitise_message(text: &str) -> String {
    // Only the rejection sentence, never the whole page: the
    // page around it can print the student's name/regno.
    const MARKERS: &[&str] = &[
        "please select",
        "please enter",
        "is required",
        "are required",
        "invalid",
        "failed to submit",
        "submission failed",
        "error occurred",
        "already exists",
        "file size",
        "file type not allowed",
    ];
    let sentence = text
        .split(['.', '!', '?', '\n'])
        .map(collapse_ws)
        .find(|sentence| {
            let lower = sentence.to_ascii_lowercase();
            MARKERS.iter().any(|marker| lower.contains(marker))
        })
        .unwrap_or_default();
    let cleaned: String = sentence
        .chars()
        .filter(|c| !c.is_control())
        .take(300)
        .collect();
    let cleaned = collapse_ws(&cleaned);
    if cleaned.is_empty() {
        "ERP refused the filing without a readable message".to_string()
    } else {
        cleaned
    }
}

// ---------------------------------------------------------------------
// UI seam
// ---------------------------------------------------------------------

/// One field as the UI renders it: served label, kind, required
/// flag and verbatim options. No hidden fields, no prefilled
/// values, no action URL — the schema is safe to hand to Kotlin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SchemaField {
    pub name: String,
    pub label: String,
    pub role: FieldRole,
    pub kind: FieldKind,
    pub required: bool,
    pub readonly: bool,
    pub options: Vec<FieldOption>,
    pub maxlength: Option<usize>,
    pub accept: Vec<String>,
}

/// The discovered form as a renderable schema. The UI builds its
/// inputs from this and nothing else: categories come from the
/// served options, never from a list baked into the app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GrievanceFormSchema {
    pub fields: Vec<SchemaField>,
    pub submit_label: Option<String>,
    pub max_attachment_bytes: usize,
}

impl GrievanceFormSchema {
    pub fn from_form(form: &GrievanceForm) -> Self {
        Self {
            fields: form
                .fields
                .iter()
                .map(|field| SchemaField {
                    name: field.name.clone(),
                    label: display_label(field),
                    role: field.role,
                    kind: field.kind,
                    required: field.required,
                    readonly: field.readonly,
                    options: field.options.clone(),
                    maxlength: field.maxlength,
                    accept: field.accept.clone(),
                })
                .collect(),
            submit_label: form.submit_label.clone(),
            max_attachment_bytes: MAX_ATTACHMENT_BYTES,
        }
    }
}

/// UI-side gate mirroring [`GrievanceSubmission`]: the submit
/// button is enabled only for a valid, confirmed, live (non-demo)
/// grievance. In demo the form renders and validates, but submit
/// stays disabled with a reason the UI shows verbatim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrievanceUiModel {
    pub schema: GrievanceFormSchema,
    pub demo: bool,
}

impl GrievanceUiModel {
    pub fn live(form: &GrievanceForm) -> Self {
        Self {
            schema: form.schema(),
            demo: false,
        }
    }

    pub fn demo(form: &GrievanceForm) -> Self {
        Self {
            schema: form.schema(),
            demo: true,
        }
    }

    pub fn submit_enabled(&self, draft_valid: bool, confirmed: bool) -> bool {
        !self.demo && draft_valid && confirmed
    }

    pub fn submit_disabled_reason(&self) -> Option<&'static str> {
        self.demo
            .then_some("Demo mode — submitting is disabled. Sign in with your ERP account to file.")
    }
}
