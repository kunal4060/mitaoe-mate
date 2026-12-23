//! OD Apply write path: the one explicitly user-confirmed submit
//! (Kunal's decision, 22 Dec 2026: submit actions happen for real
//! from the app; payment never does).
//!
//! The real form was captured 22 Dec 2026
//! (docs/WRITE-FORM-CAPTURE-22DEC.md), at `Academic > Attendance
//! Management > OD Apply by Student`, exactly:
//!
//! - `* Session` — dropdown, current session preset
//! - `* OD / Leave Type` — dropdown: `Normal OD` | `Special OD`
//! - `* OD Leave Type` — dropdown: `Seek Leave` | `Event/Sports` |
//!   `Family Function/Rituals`
//! - `* OD Event` — dropdown, **options empty at capture**
//! - `* From Date` / `* To Date` — `dd/mm/yyyy` calendar fields
//! - `* Reason` — text
//! - `Upload Document` — file, not required
//! - Buttons `Submit` | `Cancel`; no table.
//!
//! The capture is labels/kinds/required-ness/option labels only —
//! no field name, option value or success wording was captured.
//! So, exactly like the login dance ([`crate::login`]), nothing
//! here hardcodes a field name, option value or success wording:
//! the form is discovered from the served page — action, method,
//! enctype, hidden tokens, every editable field with its
//! label/kind/required flag/options/prefilled value — and the app
//! renders that discovered schema for the student to fill. The
//! one captured format the app does enforce is the printed
//! `dd/mm/yyyy` on the From/To Date text fields (a served
//! `type="date"` field keeps the HTML-standard `yyyy-mm-dd`).
//! `OD Event` serving no options — as captured — is an unknown
//! required field: submission blocks loudly rather than invent
//! an event, until the served form actually offers options
//! (e.g. a dependent dropdown populated after OD Leave Type).
//!
//! Fail-closed rules, enforced by type rather than convention:
//!
//! - An unreadable or ambiguous form (no form, several candidate
//!   forms, a GET form, an off-origin action, a password field, no
//!   submit control, a file field without multipart) is drift
//!   (`UnrecognisedLayout`). A field name is never guessed.
//! - User values map **only** onto discovered fields. A value for
//!   an undiscovered field, a duplicate value, a choice outside
//!   the served options, or a changed read-only field is a loud
//!   validation error and nothing is sent.
//! - A required field the app cannot faithfully render or map
//!   (unsupported input type, no human label, a dropdown/radio
//!   with no options, a captcha or payment-looking field) blocks
//!   submission loudly, naming the field. The form may ask for
//!   something new; the app never submits around it.
//! - One user confirmation = one POST permit
//!   ([`OdSubmitGate`], the `AttemptGate` pattern): confirmation
//!   is bound to the fetched form instance, one submit in flight,
//!   the fetched form is consumed by the attempt, and an unknown
//!   outcome blocks any further submit until the student confirms
//!   they checked the ERP. There is no auto-retry anywhere: a
//!   never-sent attempt is the only retryable state, and it still
//!   needs a fresh confirmation.
//! - Outcome classification is wording-based and conservative:
//!   only strong success wording counts as submitted, recognised
//!   validation wording counts as rejected, and **everything else
//!   is unknown** — including a bare re-rendered form, a records
//!   list, a 5xx, or wording nobody has captured yet. Unknown
//!   means "check the ERP before doing anything", never "send it
//!   again".
//! - Attachments are capped by size and type (PDF/JPEG/PNG by
//!   extension, magic bytes and the form's own `accept`), whatever
//!   the form asks for. Executables and script-bearing types are
//!   refused even if `accept` allows them.
//!
//! Nothing here logs; hidden token values, the action URL and the
//! student's entered values never appear in `Debug` or errors
//! (field labels/names do — they are what the student must fix).

use std::collections::HashMap;
use std::fmt;

use erp_proto::error::ErpError;
use erp_proto::http::Request;

use crate::html::{Event, scan};
use crate::login::page_has_login_form;
use crate::url::Origin;

/// Largest OD attachment the app will send, whatever the form's
/// own limit is (the 22 Dec capture states no limit).
/// An OD proof document is a letter/photo/scan; 5 MiB is generous
/// for that and small enough that a mistaken video pick is refused
/// before it leaves the phone.
pub const MAX_OD_ATTACHMENT_BYTES: usize = 5 * 1024 * 1024;

/// Attachment extensions the app will send. Deliberately narrower
/// than any plausible `accept`: documents and photos only, never
/// executables, archives or script-bearing formats (SVG included).
pub const OD_ATTACHMENT_EXTENSIONS: &[&str] = &["pdf", "jpg", "jpeg", "png"];

/// What kind of control a discovered field is. `Unsupported` is a
/// field the app cannot faithfully render/map; when required it
/// blocks submission (see module docs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OdFieldKind {
    Text,
    Date,
    Time,
    DateTimeLocal,
    Number,
    Email,
    Tel,
    Url,
    TextArea,
    Select,
    MultiSelect,
    Radio,
    Checkbox,
    CheckboxGroup,
    File,
    Unsupported,
}

impl OdFieldKind {
    /// True for kinds whose value is a single free-text string.
    fn is_text_like(self) -> bool {
        matches!(
            self,
            OdFieldKind::Text
                | OdFieldKind::Date
                | OdFieldKind::Time
                | OdFieldKind::DateTimeLocal
                | OdFieldKind::Number
                | OdFieldKind::Email
                | OdFieldKind::Tel
                | OdFieldKind::Url
                | OdFieldKind::TextArea
        )
    }
}

/// One served option of a select/radio/checkbox-group field.
/// `value` is what the ERP receives; `label` is what the student
/// sees. Both come from the served form, never from the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OdFieldOption {
    pub value: String,
    pub label: String,
}

/// One editable field of the discovered OD form, as served. This
/// is the render schema: the app shows `label` (falling back to
/// `name`), a control for `kind`, `options` for choice kinds and
/// `prefilled` as the starting value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OdFormField {
    /// The served field name — the mapping key. Session-shaped
    /// names are possible; this never leaves the device except in
    /// the submit body itself.
    pub name: String,
    /// Human label as served (`<label>`, wrapping label,
    /// `aria-label`, the printed cell text before the control, or
    /// the placeholder). `None` when the form prints none.
    pub label: Option<String>,
    pub kind: OdFieldKind,
    /// The served `type` attribute, lowercased (`select` /
    /// `textarea` for those elements).
    pub input_type: String,
    /// Required as served: `required`, `aria-required`, a
    /// `required` class, or an asterisk in the printed label.
    pub required: bool,
    /// Read-only as served: submitted with its served value,
    /// never edited by the student.
    pub read_only: bool,
    /// Served starting value (text value, selected option,
    /// checked radio/checkbox value), when the form prints one.
    pub prefilled: Option<String>,
    /// Served starting choices for multi-select / checkbox-group.
    pub prefilled_choices: Vec<String>,
    /// Served options for select/radio/checkbox-group kinds.
    pub options: Vec<OdFieldOption>,
    /// The served `accept` attribute of a file field.
    pub accept: Option<String>,
    /// The served `maxlength`, when present.
    pub max_length: Option<usize>,
    pub placeholder: Option<String>,
}

impl OdFormField {
    /// What the student sees for this field.
    pub fn display_label(&self) -> &str {
        self.label.as_deref().unwrap_or(&self.name)
    }

    /// A required field the app cannot faithfully render or map.
    /// Its presence blocks submission loudly (module docs): the
    /// form is asking for something the app does not understand,
    /// and submitting around it could file a wrong application.
    pub fn is_unknown_required(&self) -> bool {
        if !self.required {
            return false;
        }
        // Read-only exempts only a field the app can faithfully
        // re-send as served. An unsupported (e.g. captcha/payment)
        // or option-less required field blocks even read-only:
        // re-sending its served value is exactly the improvisation
        // this gate exists to prevent.
        match self.kind {
            OdFieldKind::Unsupported => true,
            OdFieldKind::Select | OdFieldKind::MultiSelect | OdFieldKind::Radio => {
                self.options.iter().all(|option| option.value.is_empty())
                    || (self.label.is_none() && !self.read_only)
            }
            OdFieldKind::CheckboxGroup => {
                self.options.is_empty() || (self.label.is_none() && !self.read_only)
            }
            _ => self.label.is_none() && !self.read_only,
        }
    }
}

/// The discovered OD form as the app renders it. Carries no action
/// URL and no hidden token values — those stay in the client.
/// `form_id` binds the student's confirmation to this exact
/// fetched form instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OdFormSchema {
    pub form_id: u64,
    pub fields: Vec<OdFormField>,
    /// The served submit button's label, when it prints one.
    pub submit_label: Option<String>,
    /// Display labels of required fields the app does not
    /// understand yet; non-empty means submit is blocked.
    pub unknown_required_fields: Vec<String>,
}

impl OdFormSchema {
    pub fn has_attachment(&self) -> bool {
        self.fields
            .iter()
            .any(|field| field.kind == OdFieldKind::File)
    }

    pub fn submit_blocked(&self) -> bool {
        !self.unknown_required_fields.is_empty()
    }
}

/// How the served form encodes its POST body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OdEnctype {
    UrlEncoded,
    Multipart,
}

struct DiscoveredField {
    field: OdFormField,
    /// Document order, so the POST body follows the form.
    order: usize,
}

/// The OD Apply form as served. In-memory only: the action URL and
/// hidden token values are session-scoped and never persisted or
/// logged (`Debug` shows field names only).
pub struct OdApplyForm {
    action: String,
    page_url: String,
    enctype: OdEnctype,
    /// (name, value, document order) exactly as served.
    hidden_fields: Vec<(String, String, usize)>,
    fields: Vec<DiscoveredField>,
    /// Named submit button (name, value, document order).
    submit_field: Option<(String, String, usize)>,
    submit_label: Option<String>,
}

impl fmt::Debug for OdApplyForm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OdApplyForm")
            .field(
                "field_names",
                &self
                    .fields
                    .iter()
                    .map(|discovered| discovered.field.name.as_str())
                    .collect::<Vec<_>>(),
            )
            .field(
                "hidden_field_names",
                &self
                    .hidden_fields
                    .iter()
                    .map(|(name, _, _)| name.as_str())
                    .collect::<Vec<_>>(),
            )
            .finish_non_exhaustive()
    }
}

impl OdApplyForm {
    /// The render schema for this form, bound to `form_id`.
    pub fn schema(&self, form_id: u64) -> OdFormSchema {
        let fields: Vec<OdFormField> = self
            .fields
            .iter()
            .map(|discovered| discovered.field.clone())
            .collect();
        let unknown_required_fields = fields
            .iter()
            .filter(|field| field.is_unknown_required())
            .map(|field| field.display_label().to_string())
            .collect();
        OdFormSchema {
            form_id,
            fields,
            submit_label: self.submit_label.clone(),
            unknown_required_fields,
        }
    }
}

// ---------------------------------------------------------------------------
// Form discovery: the served page is the source of truth.
// ---------------------------------------------------------------------------

#[derive(Default)]
struct RawForm {
    action: Option<String>,
    method: Option<String>,
    enctype: Option<String>,
    /// A submit control carried formaction/formmethod/
    /// formenctype: the browser destination differs from the
    /// discovered action. Refused for the candidate form.
    submit_override: bool,
    elements: Vec<RawElement>,
    next_order: usize,
}

impl RawForm {
    fn order(&mut self) -> usize {
        let order = self.next_order;
        self.next_order += 1;
        order
    }

    fn editable_count(&self) -> usize {
        self.elements
            .iter()
            .filter(|element| matches!(element, RawElement::Field(_)))
            .count()
    }

    fn has_submit(&self) -> bool {
        self.elements
            .iter()
            .any(|element| matches!(element, RawElement::Submit { .. }))
    }
}

enum RawElement {
    Hidden {
        name: String,
        value: String,
        order: usize,
    },
    Field(Box<RawField>),
    Submit {
        name: Option<String>,
        value: String,
        label: Option<String>,
        /// `<input type="image">` submits click coordinates the
        /// app cannot faithfully reproduce.
        image: bool,
        order: usize,
    },
}

/// One submit control as served, lifted out of [`RawElement`]:
/// `(name, value, label, image, order)`.
type RawSubmit = (Option<String>, String, Option<String>, bool, usize);

/// One control as served, before radio/checkbox grouping and
/// label resolution.
struct RawField {
    name: Option<String>,
    id: String,
    kind: OdFieldKind,
    input_type: String,
    required: bool,
    read_only: bool,
    value: String,
    has_value: bool,
    checked: bool,
    options: Vec<RawOption>,
    accept: Option<String>,
    max_length: Option<usize>,
    placeholder: Option<String>,
    aria_label: Option<String>,
    wrapping_label: Option<usize>,
    preceding_text: Option<String>,
    /// Text printed right after a radio/checkbox: its option label
    /// in the `<input> Sports` layout.
    following_text: Option<String>,
    order: usize,
}

#[derive(Clone)]
struct RawOption {
    value: String,
    has_value: bool,
    label: String,
    selected: bool,
    disabled: bool,
}

struct LabelCtx {
    index: usize,
    for_id: Option<String>,
    text: String,
}

struct SelectCtx {
    field: RawField,
    option: Option<RawOption>,
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn clean_label(text: &str) -> Option<String> {
    let label = collapse(text).trim_end_matches(':').trim().to_string();
    if label.is_empty() { None } else { Some(label) }
}

fn attr_flag(event: &Event, name: &str) -> bool {
    event.attr(name).is_some()
}

fn required_flag(event: &Event) -> bool {
    attr_flag(event, "required")
        || event
            .attr("aria-required")
            .is_some_and(|value| value.eq_ignore_ascii_case("true"))
        || event.attr("class").is_some_and(|class| {
            class
                .split_whitespace()
                .any(|token| token.eq_ignore_ascii_case("required"))
        })
}

fn valid_field_name(name: &str) -> bool {
    !name.trim().is_empty()
        && !name
            .chars()
            .any(|c| c.is_control() || c == '"' || c == '\'')
}

/// A captcha or payment-looking field in the OD form: mechanics
/// the app must never improvise (captcha solving is the login
/// flow's calibrated business; payment is excluded entirely).
/// Marked unsupported + required so submission blocks loudly.
fn looks_like_captcha_or_payment(name: &str, hints: &[Option<&str>]) -> bool {
    let haystack = format!(
        "{} {}",
        name.to_ascii_lowercase(),
        hints
            .iter()
            .filter_map(|hint| *hint)
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_lowercase()
    );
    [
        "captcha",
        "security code",
        "payment",
        "pay now",
        "card number",
        "cardnumber",
        "cvv",
    ]
    .iter()
    .any(|needle| haystack.contains(needle))
        // "upi" as a whole token only: a substring match blocks
        // innocent names like "grouping".
        || haystack
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|token| token == "upi")
        || crate::improvement_exam::payment_signal(&haystack).is_some()
}

fn input_kind(input_type: &str) -> OdFieldKind {
    match input_type {
        "text" | "" => OdFieldKind::Text,
        "date" => OdFieldKind::Date,
        "time" => OdFieldKind::Time,
        "datetime-local" => OdFieldKind::DateTimeLocal,
        "number" => OdFieldKind::Number,
        "email" => OdFieldKind::Email,
        "tel" => OdFieldKind::Tel,
        "url" => OdFieldKind::Url,
        "radio" => OdFieldKind::Radio,
        "checkbox" => OdFieldKind::Checkbox,
        "file" => OdFieldKind::File,
        _ => OdFieldKind::Unsupported,
    }
}

/// Read the OD Apply form from a served page. `page_url` is the
/// URL the page came from (for resolving the action). Every error
/// is drift: the form could not be read unambiguously, so nothing
/// may be submitted from a guess.
pub fn discover_od_apply_form(
    html: &str,
    page_url: &str,
    origin: &Origin,
) -> Result<OdApplyForm, ErpError> {
    if page_has_login_form(html) {
        return Err(ErpError::layout(
            "od_apply",
            "page is the login form, not the OD Apply form",
        ));
    }
    let mut events = scan(html);
    for name in ["option", "select", "textarea", "button", "label", "form"] {
        events.push(Event::EndTag {
            name: name.to_string(),
        });
    }
    let mut forms: Vec<RawForm> = Vec::new();
    let mut current: Option<RawForm> = None;
    let mut labels: Vec<LabelCtx> = Vec::new();
    let mut open_labels: Vec<usize> = Vec::new();
    let mut select: Option<SelectCtx> = None;
    let mut textarea: Option<RawField> = None;
    let mut button: Option<(Option<String>, String, usize, String)> = None;
    // Stacks, not depths: an enabled inner </fieldset> must not
    // re-enable controls inside a disabled outer one. (The
    // first-legend exception is not modelled: marking those
    // controls disabled is the no-submit direction.)
    let mut fieldset_disabled: Vec<bool> = Vec::new();
    let mut optgroup_disabled: Vec<bool> = Vec::new();
    let mut legend_text: Option<String> = None;
    let mut in_legend = false;
    let mut last_text: Option<String> = None;
    // Index into current form elements awaiting a following-text
    // option label (radio/checkbox `<input> Sports` layout).
    let mut awaiting_option_label = false;

    for event in &events {
        match event {
            Event::StartTag { name, .. } if name == "form" => {
                if current.is_some() {
                    continue;
                }
                current = Some(RawForm {
                    action: event.attr("action").map(str::to_string),
                    method: event.attr("method").map(str::to_string),
                    enctype: event.attr("enctype").map(str::to_string),
                    ..RawForm::default()
                });
                last_text = None;
                awaiting_option_label = false;
            }
            Event::EndTag { name } if name == "form" => {
                if let Some(mut ctx) = select.take() {
                    if let Some(option) = ctx.option.take() {
                        ctx.field.options.push(option);
                    }
                    if let Some(form) = current.as_mut() {
                        form.elements.push(RawElement::Field(Box::new(ctx.field)));
                    }
                }
                if let Some(field) = textarea.take()
                    && let Some(form) = current.as_mut()
                {
                    form.elements.push(RawElement::Field(Box::new(field)));
                }
                if let Some((field_name, value, order, text)) = button.take()
                    && let Some(form) = current.as_mut()
                {
                    form.elements.push(RawElement::Submit {
                        name: field_name,
                        label: clean_label(&text),
                        value,
                        image: false,
                        order,
                    });
                }
                if let Some(form) = current.take() {
                    forms.push(form);
                }
                last_text = None;
                awaiting_option_label = false;
            }
            Event::StartTag { name, .. } if name == "fieldset" => {
                fieldset_disabled.push(attr_flag(event, "disabled"));
            }
            Event::EndTag { name } if name == "fieldset" => {
                fieldset_disabled.pop();
            }
            Event::StartTag { name, .. } if name == "optgroup" => {
                optgroup_disabled.push(attr_flag(event, "disabled"));
            }
            Event::EndTag { name } if name == "optgroup" => {
                optgroup_disabled.pop();
            }
            Event::StartTag { name, .. } if name == "label" => {
                let index = labels.len();
                labels.push(LabelCtx {
                    index,
                    for_id: event.attr("for").map(str::to_string),
                    text: String::new(),
                });
                open_labels.push(index);
            }
            Event::EndTag { name } if name == "label" => {
                open_labels.pop();
            }
            Event::StartTag { name, .. } if name == "legend" => {
                in_legend = true;
                legend_text = Some(String::new());
            }
            Event::EndTag { name } if name == "legend" => {
                in_legend = false;
                if let Some(text) = legend_text.take() {
                    last_text = clean_label(&text);
                }
            }
            Event::StartTag { name, .. } if name == "input" => {
                let Some(form) = current.as_mut() else {
                    continue;
                };
                let input_type = event
                    .attr("type")
                    .unwrap_or("text")
                    .trim()
                    .to_ascii_lowercase();
                let order = form.order();
                awaiting_option_label = false;
                let control_disabled =
                    attr_flag(event, "disabled") || fieldset_disabled.iter().any(|d| *d);
                match input_type.as_str() {
                    "hidden" => {
                        if control_disabled {
                            // Browsers never submit disabled controls.
                        } else if let Some(field_name) =
                            event.attr("name").filter(|name| !name.trim().is_empty())
                        {
                            if !valid_field_name(field_name) {
                                return Err(ErpError::layout(
                                    "od_apply",
                                    "hidden field has an unusable name",
                                ));
                            }
                            form.elements.push(RawElement::Hidden {
                                name: field_name.to_string(),
                                value: event.attr("value").unwrap_or_default().to_string(),
                                order,
                            });
                        }
                    }
                    "submit" | "image" if control_disabled => {
                        last_text = None;
                    }
                    "submit" | "image" => {
                        if ["formaction", "formmethod", "formenctype"]
                            .iter()
                            .any(|attr| event.attr(attr).is_some())
                        {
                            form.submit_override = true;
                        }
                        let value = event.attr("value").unwrap_or_default().to_string();
                        form.elements.push(RawElement::Submit {
                            name: event.attr("name").map(str::to_string),
                            label: clean_label(&value),
                            value,
                            image: input_type == "image",
                            order,
                        });
                        last_text = None;
                    }
                    "button" | "reset" => {
                        last_text = None;
                    }
                    "password" => {
                        return Err(ErpError::layout(
                            "od_apply",
                            "form carries a password field; not the OD Apply form",
                        ));
                    }
                    _ => {
                        if control_disabled {
                            // A browser never submits a disabled
                            // control; it is not part of the form.
                            last_text = None;
                            continue;
                        }
                        let kind = input_kind(&input_type);
                        let is_choice_input =
                            matches!(kind, OdFieldKind::Radio | OdFieldKind::Checkbox);
                        form.elements.push(RawElement::Field(Box::new(RawField {
                            name: event.attr("name").map(str::to_string),
                            id: event.attr("id").unwrap_or_default().to_string(),
                            kind,
                            input_type,
                            required: required_flag(event),
                            read_only: attr_flag(event, "readonly"),
                            value: event.attr("value").unwrap_or_default().to_string(),
                            has_value: event.attr("value").is_some(),
                            checked: attr_flag(event, "checked"),
                            options: Vec::new(),
                            accept: event.attr("accept").map(str::to_string),
                            max_length: event
                                .attr("maxlength")
                                .and_then(|value| value.trim().parse().ok()),
                            placeholder: event.attr("placeholder").and_then(clean_label),
                            aria_label: event.attr("aria-label").and_then(clean_label),
                            wrapping_label: open_labels.last().copied(),
                            preceding_text: last_text.take(),
                            following_text: None,
                            order,
                        })));
                        awaiting_option_label = is_choice_input;
                        last_text = None;
                    }
                }
            }
            Event::StartTag { name, .. } if name == "select" => {
                let Some(form) = current.as_mut() else {
                    continue;
                };
                awaiting_option_label = false;
                // A nested <select> closes the open one in a
                // browser; flush it instead of overwriting (and
                // silently dropping) the first field.
                if let Some(mut ctx) = select.take() {
                    if let Some(option) = ctx.option.take() {
                        ctx.field.options.push(option);
                    }
                    form.elements.push(RawElement::Field(Box::new(ctx.field)));
                }
                if attr_flag(event, "disabled") || fieldset_disabled.iter().any(|d| *d) {
                    last_text = None;
                    continue;
                }
                let order = form.order();
                select = Some(SelectCtx {
                    field: RawField {
                        name: event.attr("name").map(str::to_string),
                        id: event.attr("id").unwrap_or_default().to_string(),
                        kind: if attr_flag(event, "multiple") {
                            OdFieldKind::MultiSelect
                        } else {
                            OdFieldKind::Select
                        },
                        input_type: "select".to_string(),
                        required: required_flag(event),
                        read_only: attr_flag(event, "readonly"),
                        value: String::new(),
                        has_value: false,
                        checked: false,
                        options: Vec::new(),
                        accept: None,
                        max_length: None,
                        placeholder: None,
                        aria_label: event.attr("aria-label").and_then(clean_label),
                        wrapping_label: open_labels.last().copied(),
                        preceding_text: last_text.take(),
                        following_text: None,
                        order,
                    },
                    option: None,
                });
                last_text = None;
            }
            Event::StartTag { name, .. } if name == "option" => {
                if let Some(ctx) = select.as_mut() {
                    if let Some(option) = ctx.option.take() {
                        ctx.field.options.push(option);
                    }
                    ctx.option = Some(RawOption {
                        value: event.attr("value").unwrap_or_default().to_string(),
                        has_value: event.attr("value").is_some(),
                        label: String::new(),
                        selected: attr_flag(event, "selected"),
                        disabled: attr_flag(event, "disabled")
                            || optgroup_disabled.iter().any(|d| *d),
                    });
                }
            }
            Event::EndTag { name } if name == "option" => {
                if let Some(ctx) = select.as_mut()
                    && let Some(option) = ctx.option.take()
                {
                    ctx.field.options.push(option);
                }
            }
            Event::EndTag { name } if name == "select" => {
                if let Some(mut ctx) = select.take() {
                    if let Some(option) = ctx.option.take() {
                        ctx.field.options.push(option);
                    }
                    if let Some(form) = current.as_mut() {
                        form.elements.push(RawElement::Field(Box::new(ctx.field)));
                    }
                }
            }
            Event::StartTag { name, .. } if name == "textarea" => {
                let Some(form) = current.as_mut() else {
                    continue;
                };
                awaiting_option_label = false;
                if let Some(field) = textarea.take() {
                    form.elements.push(RawElement::Field(Box::new(field)));
                }
                if attr_flag(event, "disabled") || fieldset_disabled.iter().any(|d| *d) {
                    last_text = None;
                    continue;
                }
                let order = form.order();
                textarea = Some(RawField {
                    name: event.attr("name").map(str::to_string),
                    id: event.attr("id").unwrap_or_default().to_string(),
                    kind: OdFieldKind::TextArea,
                    input_type: "textarea".to_string(),
                    required: required_flag(event),
                    read_only: attr_flag(event, "readonly"),
                    value: String::new(),
                    has_value: false,
                    checked: false,
                    options: Vec::new(),
                    accept: None,
                    max_length: event
                        .attr("maxlength")
                        .and_then(|value| value.trim().parse().ok()),
                    placeholder: event.attr("placeholder").and_then(clean_label),
                    aria_label: event.attr("aria-label").and_then(clean_label),
                    wrapping_label: open_labels.last().copied(),
                    preceding_text: last_text.take(),
                    following_text: None,
                    order,
                });
                last_text = None;
            }
            Event::EndTag { name } if name == "textarea" => {
                if let Some(field) = textarea.take()
                    && let Some(form) = current.as_mut()
                {
                    form.elements.push(RawElement::Field(Box::new(field)));
                }
            }
            Event::StartTag { name, .. } if name == "button" => {
                let Some(form) = current.as_mut() else {
                    continue;
                };
                awaiting_option_label = false;
                let button_type = event
                    .attr("type")
                    .unwrap_or("submit")
                    .trim()
                    .to_ascii_lowercase();
                if let Some((field_name, value, order, text)) = button.take() {
                    form.elements.push(RawElement::Submit {
                        name: field_name,
                        label: clean_label(&text),
                        value,
                        image: false,
                        order,
                    });
                }
                if button_type == "submit"
                    && !attr_flag(event, "disabled")
                    && !fieldset_disabled.iter().any(|d| *d)
                {
                    if ["formaction", "formmethod", "formenctype"]
                        .iter()
                        .any(|attr| event.attr(attr).is_some())
                    {
                        form.submit_override = true;
                    }
                    let order = form.order();
                    button = Some((
                        event.attr("name").map(str::to_string),
                        event.attr("value").unwrap_or_default().to_string(),
                        order,
                        String::new(),
                    ));
                }
                last_text = None;
            }
            Event::EndTag { name } if name == "button" => {
                if let Some((field_name, value, order, text)) = button.take()
                    && let Some(form) = current.as_mut()
                {
                    form.elements.push(RawElement::Submit {
                        name: field_name,
                        label: clean_label(&text),
                        value,
                        image: false,
                        order,
                    });
                }
                last_text = None;
            }
            Event::Text(text) => {
                let cleaned = collapse(text);
                if cleaned.is_empty() {
                    continue;
                }
                if in_legend {
                    if let Some(buffer) = legend_text.as_mut() {
                        buffer.push_str(text);
                        buffer.push(' ');
                    }
                    continue;
                }
                if let Some(ctx) = select.as_mut() {
                    if let Some(option) = ctx.option.as_mut() {
                        if !option.label.is_empty() {
                            option.label.push(' ');
                        }
                        option.label.push_str(&cleaned);
                    }
                    continue;
                }
                if let Some(field) = textarea.as_mut() {
                    field.value.push_str(text);
                    continue;
                }
                if let Some((_, _, _, buffer)) = button.as_mut() {
                    if !buffer.is_empty() {
                        buffer.push(' ');
                    }
                    buffer.push_str(&cleaned);
                    continue;
                }
                for index in &open_labels {
                    if let Some(label) = labels.iter_mut().find(|label| label.index == *index) {
                        if !label.text.is_empty() {
                            label.text.push(' ');
                        }
                        label.text.push_str(&cleaned);
                    }
                }
                if current.is_some() {
                    if awaiting_option_label {
                        if let Some(form) = current.as_mut()
                            && let Some(RawElement::Field(field)) = form.elements.last_mut()
                            && field.following_text.is_none()
                            && cleaned.chars().count() <= 80
                        {
                            field.following_text = clean_label(&cleaned);
                        }
                        awaiting_option_label = false;
                    }
                    // Printed cell/heading text before a control is
                    // its label candidate in table layouts. Long
                    // prose and the page title are not labels, and
                    // text inside a <label> belongs to that label,
                    // never to the next control.
                    if !open_labels.is_empty() {
                        continue;
                    }
                    let lower = cleaned.to_ascii_lowercase();
                    let is_page_title = lower.contains("od apply")
                        || lower.contains("apply for od")
                        || lower.contains("on duty");
                    if cleaned.chars().count() <= 80 && !is_page_title {
                        last_text = clean_label(&cleaned);
                    } else {
                        last_text = None;
                    }
                }
            }
            _ => {}
        }
    }
    if let Some(form) = current.take() {
        forms.push(form);
    }

    // Candidate = a form the student can actually fill and send.
    // A logout/search furniture form (submit only, or one text
    // box) does not compete with a real apply form; two real
    // candidates are ambiguous and therefore drift.
    let mut candidates: Vec<RawForm> = forms
        .into_iter()
        .filter(|form| form.editable_count() > 0 && form.has_submit())
        .collect();
    if candidates.is_empty() {
        return Err(ErpError::layout(
            "od_apply",
            "no fillable form with a submit control on the page",
        ));
    }
    if candidates.len() > 1 {
        let substantial: Vec<usize> = candidates
            .iter()
            .enumerate()
            .filter(|(_, form)| form.editable_count() >= 2)
            .map(|(index, _)| index)
            .collect();
        if substantial.len() == 1 {
            let keep = substantial.first().copied().unwrap_or_default();
            candidates = vec![candidates.swap_remove(keep)];
        } else {
            return Err(ErpError::layout(
                "od_apply",
                "several candidate forms on the page; cannot tell which is OD Apply",
            ));
        }
    }
    let form = candidates
        .into_iter()
        .next()
        .ok_or_else(|| ErpError::layout("od_apply", "form vanished"))?;

    // A write must POST. A GET (or method-less, which browsers
    // treat as GET) form would put the application in a URL; the
    // app refuses rather than adapts.
    match form.method.as_deref() {
        Some(method) if method.eq_ignore_ascii_case("post") => {}
        _ => {
            return Err(ErpError::layout(
                "od_apply",
                "OD form does not submit by POST",
            ));
        }
    }
    if form.submit_override {
        return Err(ErpError::layout(
            "od_apply",
            "submit control overrides the form action/method; refused",
        ));
    }
    let enctype = match form.enctype.as_deref() {
        None => OdEnctype::UrlEncoded,
        Some(value) if value.trim().is_empty() => OdEnctype::UrlEncoded,
        Some(value)
            if value
                .trim()
                .eq_ignore_ascii_case("application/x-www-form-urlencoded") =>
        {
            OdEnctype::UrlEncoded
        }
        Some(value) if value.trim().eq_ignore_ascii_case("multipart/form-data") => {
            OdEnctype::Multipart
        }
        Some(_) => {
            return Err(ErpError::layout(
                "od_apply",
                "OD form uses an encoding the app cannot reproduce",
            ));
        }
    };

    let action = match &form.action {
        Some(action) if !action.trim().is_empty() && !action.trim().starts_with('#') => origin
            .resolve(page_url, action)
            .ok_or_else(|| ErpError::layout("od_apply", "form action is off the ERP origin"))?,
        _ => origin
            .resolve(page_url, page_url)
            .ok_or_else(|| ErpError::layout("od_apply", "OD page is off the ERP origin"))?,
    };

    let pinned_page = origin
        .resolve(page_url, page_url)
        .ok_or_else(|| ErpError::layout("od_apply", "OD page is off the ERP origin"))?;
    finalise_form(form, labels, action, pinned_page, enctype)
}

fn finalise_form(
    form: RawForm,
    labels: Vec<LabelCtx>,
    action: String,
    page_url: String,
    enctype: OdEnctype,
) -> Result<OdApplyForm, ErpError> {
    let labels_for: HashMap<&str, &str> = labels
        .iter()
        .filter_map(|label| {
            label
                .for_id
                .as_deref()
                .filter(|for_id| !for_id.is_empty())
                .map(|for_id| (for_id, label.text.as_str()))
        })
        .collect();
    let wrapping_text = |index: Option<usize>| -> Option<String> {
        index.and_then(|wanted| {
            labels
                .iter()
                .find(|label| label.index == wanted)
                .and_then(|label| clean_label(&label.text))
        })
    };

    let mut hidden_fields: Vec<(String, String, usize)> = Vec::new();
    let mut submits: Vec<RawSubmit> = Vec::new();
    let mut raw_fields: Vec<RawField> = Vec::new();
    for element in form.elements {
        match element {
            RawElement::Hidden { name, value, order } => {
                hidden_fields.push((name, value, order));
            }
            RawElement::Submit {
                name,
                value,
                label,
                image,
                order,
            } => submits.push((name, value, label, image, order)),
            RawElement::Field(field) => raw_fields.push(*field),
        }
    }

    // Which submit button files the application? One button is
    // unambiguous. Several need exactly one apply/submit-labelled
    // button; anything else is a guess and therefore drift.
    let submit = if submits.len() == 1 {
        submits.into_iter().next()
    } else {
        let hinted: Vec<_> = submits
            .into_iter()
            .filter(|(_, value, label, _, _)| {
                let text = format!(
                    "{} {}",
                    value.to_ascii_lowercase(),
                    label.as_deref().unwrap_or_default().to_ascii_lowercase()
                );
                // "save"/"send" are not hints: a Save Draft
                // button must never be guessed as the filing
                // button (capture is Submit | Cancel).
                ["submit", "apply"]
                    .iter()
                    .any(|needle| text.contains(needle))
            })
            .collect();
        if hinted.len() == 1 {
            hinted.into_iter().next()
        } else {
            return Err(ErpError::layout(
                "od_apply",
                "several submit buttons and none is unambiguously the apply button",
            ));
        }
    };
    let (submit_name, submit_value, submit_label, submit_image, submit_order) =
        submit.ok_or_else(|| ErpError::layout("od_apply", "no submit control"))?;
    if submit_image {
        return Err(ErpError::layout(
            "od_apply",
            "submit control is an image button the app cannot reproduce",
        ));
    }
    let submit_name = submit_name.filter(|name| !name.trim().is_empty());
    if let Some(name) = &submit_name
        && !valid_field_name(name)
    {
        return Err(ErpError::layout(
            "od_apply",
            "submit button has an unusable name",
        ));
    }
    let submit_field = submit_name.map(|name| (name, submit_value, submit_order));

    // Resolve labels, group radios/checkboxes by name, and reject
    // duplicate names the mapping cannot tell apart.
    let mut fields: Vec<DiscoveredField> = Vec::new();
    for raw in raw_fields {
        let Some(name) = raw.name.clone().filter(|name| valid_field_name(name)) else {
            if raw.required {
                return Err(ErpError::layout(
                    "od_apply",
                    "a required field has no usable name; it cannot be mapped",
                ));
            }
            // An unnamed optional control is never submitted by a
            // browser either; it is furniture, not a field.
            continue;
        };
        let for_label = if raw.id.is_empty() {
            None
        } else {
            labels_for
                .get(raw.id.as_str())
                .and_then(|text| clean_label(text))
        };
        let wrap_label = wrapping_text(raw.wrapping_label);
        let is_choice_input = matches!(raw.kind, OdFieldKind::Radio | OdFieldKind::Checkbox);
        // For a radio/checkbox the associated label names the
        // option; the field's own label is the printed text
        // before the group. For everything else the associated
        // label names the field.
        let (field_label, option_label) = if is_choice_input {
            (
                raw.preceding_text.clone(),
                for_label
                    .or(wrap_label)
                    .or_else(|| raw.following_text.clone())
                    .or_else(|| raw.aria_label.clone()),
            )
        } else {
            (
                for_label
                    .or(wrap_label)
                    .or_else(|| raw.aria_label.clone())
                    .or_else(|| raw.preceding_text.clone())
                    .or_else(|| raw.placeholder.clone()),
                None,
            )
        };
        let mut required = raw.required
            || field_label
                .as_deref()
                .is_some_and(|label| label.contains('*'));
        let mut kind = raw.kind;
        if looks_like_captcha_or_payment(
            &name,
            &[
                field_label.as_deref(),
                raw.placeholder.as_deref(),
                raw.aria_label.as_deref(),
            ],
        ) {
            kind = OdFieldKind::Unsupported;
            required = true;
        }
        // The required asterisk may lead (`* Session`, as the
        // 22 Dec capture prints it) or trail (`From Date *`).
        let label = field_label
            .map(|text| {
                text.trim()
                    .trim_start_matches('*')
                    .trim()
                    .trim_end_matches('*')
                    .trim()
                    .trim_end_matches(':')
                    .trim()
                    .to_string()
            })
            .filter(|text| !text.is_empty());

        if is_choice_input && kind != OdFieldKind::Unsupported {
            let option_value = if raw.has_value {
                raw.value.clone()
            } else {
                "on".to_string()
            };
            let option = OdFieldOption {
                label: option_label.unwrap_or_else(|| option_value.clone()),
                value: option_value.clone(),
            };
            if let Some(existing) = fields
                .iter_mut()
                .find(|discovered| discovered.field.name == name)
            {
                if existing.field.kind != raw.kind
                    && !(existing.field.kind == OdFieldKind::CheckboxGroup
                        && raw.kind == OdFieldKind::Checkbox)
                {
                    return Err(ErpError::layout(
                        "od_apply",
                        "one field name is used by two different controls",
                    ));
                }
                if existing
                    .field
                    .options
                    .iter()
                    .any(|earlier| earlier.value == option.value)
                {
                    return Err(ErpError::layout(
                        "od_apply",
                        "one field serves duplicate option values",
                    ));
                }
                existing.field.options.push(option);
                existing.field.required = existing.field.required || required;
                if raw.checked {
                    if existing.field.kind == OdFieldKind::Radio {
                        // Browser: the last checked radio wins.
                        existing.field.prefilled_choices.clear();
                        existing.field.prefilled = Some(option_value.clone());
                    }
                    existing.field.prefilled_choices.push(option_value);
                }
                if existing.field.label.is_none() {
                    existing.field.label = label;
                }
                if raw.kind == OdFieldKind::Checkbox && existing.field.options.len() > 1 {
                    existing.field.kind = OdFieldKind::CheckboxGroup;
                    existing.field.prefilled = None;
                }
                continue;
            }
            fields.push(DiscoveredField {
                field: OdFormField {
                    name,
                    label,
                    kind: raw.kind,
                    input_type: raw.input_type.clone(),
                    required,
                    read_only: raw.read_only,
                    prefilled: if raw.checked {
                        Some(option_value.clone())
                    } else {
                        None
                    },
                    prefilled_choices: if raw.checked {
                        vec![option_value]
                    } else {
                        Vec::new()
                    },
                    options: vec![option],
                    accept: None,
                    max_length: None,
                    placeholder: raw.placeholder.clone(),
                },
                order: raw.order,
            });
            continue;
        }

        if fields
            .iter()
            .any(|discovered| discovered.field.name == name)
        {
            return Err(ErpError::layout(
                "od_apply",
                "one field name is used by two different controls",
            ));
        }

        let (prefilled, prefilled_choices, options) = match kind {
            OdFieldKind::Select | OdFieldKind::MultiSelect => {
                // Disabled options are not choosable — except a
                // disabled *selected* one, whose value a browser
                // does submit (the preset-session shape). Dropping
                // it would silently preset the first usable option
                // instead, possibly the wrong session.
                let usable: Vec<&RawOption> = raw
                    .options
                    .iter()
                    .filter(|option| !option.disabled || option.selected)
                    .collect();
                // No value attribute: a browser submits the
                // option's text.
                let effective = |option: &RawOption| -> String {
                    if option.has_value {
                        option.value.clone()
                    } else {
                        clean_label(&option.label).unwrap_or_default()
                    }
                };
                let options: Vec<OdFieldOption> = usable
                    .iter()
                    .map(|option| OdFieldOption {
                        value: effective(option),
                        label: clean_label(&option.label).unwrap_or_else(|| effective(option)),
                    })
                    .collect();
                let chosen: Vec<String> = usable
                    .iter()
                    .filter(|option| option.selected)
                    .map(|option| effective(option))
                    .collect();
                // Browser semantics: a single-select with no
                // `selected` option submits its first usable
                // option — the captured Session dropdown presets
                // the current session exactly that way. An empty
                // placeholder value is no preset at all.
                let prefilled = if kind == OdFieldKind::Select {
                    // Several `selected`: the last one wins in a browser.
                    chosen
                        .last()
                        .cloned()
                        .or_else(|| usable.first().map(|option| effective(option)))
                        .filter(|value| !value.is_empty())
                } else {
                    None
                };
                (prefilled, chosen, options)
            }
            OdFieldKind::File => (None, Vec::new(), Vec::new()),
            _ => {
                let value = if kind == OdFieldKind::TextArea {
                    raw.value.trim().to_string()
                } else {
                    raw.value.clone()
                };
                (
                    if value.is_empty() { None } else { Some(value) },
                    Vec::new(),
                    Vec::new(),
                )
            }
        };

        for (idx, option) in options.iter().enumerate() {
            if options
                .get(..idx)
                .unwrap_or_default()
                .iter()
                .any(|earlier| earlier.value == option.value)
            {
                return Err(ErpError::layout(
                    "od_apply",
                    "one field serves duplicate option values",
                ));
            }
        }
        fields.push(DiscoveredField {
            field: OdFormField {
                name,
                label,
                kind,
                input_type: raw.input_type.clone(),
                required,
                read_only: raw.read_only,
                prefilled,
                prefilled_choices,
                options,
                accept: raw.accept.clone(),
                max_length: raw.max_length,
                placeholder: raw.placeholder.clone(),
            },
            order: raw.order,
        });
    }

    if fields.is_empty() {
        return Err(ErpError::layout("od_apply", "form has no mappable fields"));
    }
    // A hidden token or the submit button sharing an editable
    // field's name makes the POST body ambiguous.
    if hidden_fields.iter().any(|(name, _, _)| {
        fields
            .iter()
            .any(|discovered| &discovered.field.name == name)
    }) || submit_field.as_ref().is_some_and(|(name, _, _)| {
        fields
            .iter()
            .any(|discovered| &discovered.field.name == name)
            || hidden_fields.iter().any(|(hidden, _, _)| hidden == name)
    }) {
        return Err(ErpError::layout(
            "od_apply",
            "one field name is used by two different controls",
        ));
    }
    if enctype == OdEnctype::UrlEncoded
        && fields
            .iter()
            .any(|discovered| discovered.field.kind == OdFieldKind::File)
    {
        return Err(ErpError::layout(
            "od_apply",
            "form has a file field but does not encode as multipart",
        ));
    }

    Ok(OdApplyForm {
        action,
        page_url,
        enctype,
        hidden_fields,
        fields,
        submit_field,
        submit_label,
    })
}

// ---------------------------------------------------------------------------
// Submission values: mapped only onto discovered fields.
// ---------------------------------------------------------------------------

/// One attachment the student picked for a file field. Bytes are
/// validated (size, extension, magic, the form's `accept`) at
/// submission build time; `Debug` shows sizes only.
#[derive(Clone, PartialEq, Eq)]
pub struct OdAttachment {
    pub file_name: String,
    pub content_type: String,
    pub bytes: Vec<u8>,
}

impl OdAttachment {
    pub fn new(
        file_name: impl Into<String>,
        content_type: impl Into<String>,
        bytes: Vec<u8>,
    ) -> Self {
        Self {
            file_name: file_name.into(),
            content_type: content_type.into(),
            bytes,
        }
    }
}

impl fmt::Debug for OdAttachment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OdAttachment")
            .field("bytes", &self.bytes.len())
            .field("content_type", &self.content_type)
            .finish_non_exhaustive()
    }
}

/// The student's value for one discovered field, typed by kind so
/// a choice cannot be smuggled into a text field or an attachment
/// into a dropdown.
#[derive(Clone, PartialEq, Eq)]
pub enum OdFieldValue {
    Text(String),
    Choice(String),
    Choices(Vec<String>),
    Checked(bool),
    Attachment(OdAttachment),
}

impl fmt::Debug for OdFieldValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Entered values are the student's application text;
        // lengths/kinds only.
        match self {
            OdFieldValue::Text(text) => {
                write!(f, "Text({} chars)", text.chars().count())
            }
            OdFieldValue::Choice(_) => write!(f, "Choice"),
            OdFieldValue::Choices(choices) => write!(f, "Choices({})", choices.len()),
            OdFieldValue::Checked(checked) => write!(f, "Checked({checked})"),
            OdFieldValue::Attachment(attachment) => {
                write!(f, "Attachment({attachment:?})")
            }
        }
    }
}

/// The student's filled form: (discovered field name, value)
/// pairs. Order does not matter; the POST body follows the served
/// form's document order.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct OdSubmission {
    pub values: Vec<(String, OdFieldValue)>,
}

impl OdSubmission {
    pub fn new(values: Vec<(String, OdFieldValue)>) -> Self {
        Self { values }
    }
}

impl fmt::Debug for OdSubmission {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OdSubmission")
            .field(
                "fields",
                &self
                    .values
                    .iter()
                    .map(|(name, _)| name.as_str())
                    .collect::<Vec<_>>(),
            )
            .finish()
    }
}

/// Why a submission was refused before anything was sent. Every
/// variant names the field the student must fix; none of them is
/// ever a silent drop or a guessed substitute.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OdValidationError {
    #[error(
        "the OD form has required field(s) the app does not understand yet: {}; \
         nothing was submitted",
        .0.join(", ")
    )]
    UnknownRequiredFields(Vec<String>),
    #[error("value supplied for a field that is not on the OD form: {0}; nothing was submitted")]
    UnknownField(String),
    #[error("two values supplied for the OD field: {0}; nothing was submitted")]
    DuplicateValue(String),
    #[error("the OD field \"{0}\" is required; nothing was submitted")]
    MissingRequired(String),
    #[error("the OD field \"{field}\" cannot take that value: {reason}; nothing was submitted")]
    InvalidValue { field: String, reason: String },
    #[error(
        "the attachment for \"{field}\" is over the {max_bytes}-byte limit; \
         nothing was submitted"
    )]
    AttachmentTooLarge { field: String, max_bytes: usize },
    #[error(
        "the attachment for \"{field}\" is not an allowed document/photo type; \
         nothing was submitted"
    )]
    AttachmentTypeNotAllowed { field: String },
}

fn invalid(field: &OdFormField, reason: &str) -> OdValidationError {
    OdValidationError::InvalidValue {
        field: field.display_label().to_string(),
        reason: reason.to_string(),
    }
}

enum Part {
    Text {
        name: String,
        value: String,
        order: usize,
    },
    File {
        name: String,
        attachment: Option<ValidatedAttachment>,
        order: usize,
    },
}

struct ValidatedAttachment {
    file_name: String,
    content_type: &'static str,
    bytes: Vec<u8>,
}

impl OdApplyForm {
    /// Build the one POST request for `submission`, or refuse
    /// loudly. Pure: sends nothing, so the client can validate
    /// before it asks the gate for the confirmation permit.
    pub fn build_request(&self, submission: &OdSubmission) -> Result<Request, OdValidationError> {
        let unknown_required: Vec<String> = self
            .fields
            .iter()
            .map(|discovered| &discovered.field)
            .filter(|field| field.is_unknown_required())
            .map(|field| field.display_label().to_string())
            .collect();
        if !unknown_required.is_empty() {
            return Err(OdValidationError::UnknownRequiredFields(unknown_required));
        }

        let mut supplied: HashMap<&str, &OdFieldValue> = HashMap::new();
        for (name, value) in &submission.values {
            if !self
                .fields
                .iter()
                .any(|discovered| discovered.field.name == *name)
            {
                return Err(OdValidationError::UnknownField(name.clone()));
            }
            if supplied.insert(name.as_str(), value).is_some() {
                return Err(OdValidationError::DuplicateValue(name.clone()));
            }
        }
        self.validate_date_range(&supplied)?;

        let mut parts: Vec<Part> = Vec::new();
        for (name, value, order) in &self.hidden_fields {
            parts.push(Part::Text {
                name: name.clone(),
                value: value.clone(),
                order: *order,
            });
        }
        for discovered in &self.fields {
            let field = &discovered.field;
            let value = supplied.get(field.name.as_str()).copied();
            self.field_parts(field, discovered.order, value, &mut parts)?;
        }
        if let Some((name, value, order)) = &self.submit_field {
            parts.push(Part::Text {
                name: name.clone(),
                value: value.clone(),
                order: *order,
            });
        }
        parts.sort_by_key(|part| match part {
            Part::Text { order, .. } | Part::File { order, .. } => *order,
        });

        let request = match self.enctype {
            OdEnctype::UrlEncoded => {
                let pairs: Vec<(&str, &str)> = parts
                    .iter()
                    .map(|part| match part {
                        Part::Text { name, value, .. } => (name.as_str(), value.as_str()),
                        // Discovery refuses file fields without
                        // multipart, so this arm is unreachable;
                        // encode the empty filename a browser
                        // would send rather than panicking.
                        Part::File { name, .. } => (name.as_str(), ""),
                    })
                    .collect();
                Request::form(self.action.clone(), &pairs)
            }
            OdEnctype::Multipart => multipart_request(self.action.clone(), &parts),
        };
        Ok(request.header("Referer", self.page_url.clone()))
    }

    /// Captured From/To Date pair: To before From is refused
    /// before anything is sent. Unparseable values are left to
    /// the per-field format check, which names the field.
    fn validate_date_range(
        &self,
        supplied: &HashMap<&str, &OdFieldValue>,
    ) -> Result<(), OdValidationError> {
        let effective = |role: OdDateRole| -> Option<(&OdFormField, (u32, u32, u32))> {
            let field = self
                .fields
                .iter()
                .map(|discovered| &discovered.field)
                .find(|field| od_date_role(field) == Some(role))?;
            let text = match supplied.get(field.name.as_str()) {
                Some(OdFieldValue::Text(text)) => text.clone(),
                Some(_) => return None,
                None => field.prefilled.clone().unwrap_or_default(),
            };
            let parsed = match field.kind {
                OdFieldKind::Date => parse_iso_date(text.trim()),
                OdFieldKind::Text => parse_dd_mm_yyyy(text.trim()),
                _ => None,
            }?;
            Some((field, parsed))
        };
        if let (Some((_, from)), Some((to_field, to))) =
            (effective(OdDateRole::From), effective(OdDateRole::To))
            && to < from
        {
            return Err(invalid(to_field, "the To Date is before the From Date"));
        }
        Ok(())
    }

    fn field_parts(
        &self,
        field: &OdFormField,
        order: usize,
        value: Option<&OdFieldValue>,
        parts: &mut Vec<Part>,
    ) -> Result<(), OdValidationError> {
        if field.read_only {
            // Submitted exactly as served. A student value that
            // differs is a mapping bug or tampering: refuse.
            if let Some(supplied) = value {
                let same = match supplied {
                    OdFieldValue::Text(text) | OdFieldValue::Choice(text) => {
                        field.prefilled.as_deref() == Some(text.as_str())
                            || (field.prefilled.is_none() && text.is_empty())
                    }
                    OdFieldValue::Choices(choices) => choices == &field.prefilled_choices,
                    OdFieldValue::Checked(checked) => *checked == field.prefilled.is_some(),
                    OdFieldValue::Attachment(_) => false,
                };
                if !same {
                    return Err(invalid(field, "the field is read-only in the ERP form"));
                }
            }
            return self.served_parts(field, order, parts);
        }

        match field.kind {
            kind if kind.is_text_like() => {
                let text = match value {
                    Some(OdFieldValue::Text(text)) => text.clone(),
                    Some(_) => return Err(invalid(field, "expected typed text")),
                    None => field.prefilled.clone().unwrap_or_default(),
                };
                validate_text(field, &text)?;
                parts.push(Part::Text {
                    name: field.name.clone(),
                    value: text,
                    order,
                });
                Ok(())
            }
            OdFieldKind::Select | OdFieldKind::Radio => {
                let choice = match value {
                    Some(OdFieldValue::Choice(choice)) => choice.clone(),
                    Some(OdFieldValue::Text(choice)) => choice.clone(),
                    Some(_) => return Err(invalid(field, "expected one of the served options")),
                    None => field.prefilled.clone().unwrap_or_default(),
                };
                if choice.is_empty() {
                    if field.required {
                        return Err(OdValidationError::MissingRequired(
                            field.display_label().to_string(),
                        ));
                    }
                    if field.kind == OdFieldKind::Radio {
                        // Unchecked radio group: a browser omits it.
                        return Ok(());
                    }
                    if !field.options.iter().any(|option| option.value.is_empty()) {
                        return Err(invalid(field, "that option is not on the served form"));
                    }
                } else if !field.options.iter().any(|option| option.value == choice) {
                    return Err(invalid(field, "that option is not on the served form"));
                }
                parts.push(Part::Text {
                    name: field.name.clone(),
                    value: choice,
                    order,
                });
                Ok(())
            }
            OdFieldKind::MultiSelect | OdFieldKind::CheckboxGroup => {
                let choices = match value {
                    Some(OdFieldValue::Choices(choices)) => choices.clone(),
                    Some(OdFieldValue::Choice(choice)) => vec![choice.clone()],
                    Some(_) => return Err(invalid(field, "expected served options")),
                    None => field.prefilled_choices.clone(),
                };
                let mut seen: Vec<&str> = Vec::new();
                for choice in &choices {
                    if seen.contains(&choice.as_str()) {
                        return Err(invalid(field, "the same option was chosen twice"));
                    }
                    seen.push(choice.as_str());
                    if !field.options.iter().any(|option| option.value == *choice) {
                        return Err(invalid(field, "that option is not on the served form"));
                    }
                }
                if field.required && choices.iter().all(|choice| choice.is_empty()) {
                    return Err(OdValidationError::MissingRequired(
                        field.display_label().to_string(),
                    ));
                }
                for choice in choices {
                    parts.push(Part::Text {
                        name: field.name.clone(),
                        value: choice,
                        order,
                    });
                }
                Ok(())
            }
            OdFieldKind::Checkbox => {
                let checked = match value {
                    Some(OdFieldValue::Checked(checked)) => *checked,
                    Some(_) => return Err(invalid(field, "expected checked or unchecked")),
                    None => field.prefilled.is_some(),
                };
                if field.required && !checked {
                    return Err(OdValidationError::MissingRequired(
                        field.display_label().to_string(),
                    ));
                }
                if checked {
                    let option_value = field
                        .options
                        .first()
                        .map(|option| option.value.clone())
                        .unwrap_or_else(|| "on".to_string());
                    parts.push(Part::Text {
                        name: field.name.clone(),
                        value: option_value,
                        order,
                    });
                }
                Ok(())
            }
            OdFieldKind::File => {
                let attachment = match value {
                    Some(OdFieldValue::Attachment(attachment)) => {
                        Some(validate_attachment(field, attachment)?)
                    }
                    Some(_) => return Err(invalid(field, "expected an attachment")),
                    None => None,
                };
                if attachment.is_none() && field.required {
                    return Err(OdValidationError::MissingRequired(
                        field.display_label().to_string(),
                    ));
                }
                parts.push(Part::File {
                    name: field.name.clone(),
                    attachment,
                    order,
                });
                Ok(())
            }
            OdFieldKind::Unsupported => {
                // Optional unsupported control: a browser would
                // submit its served value, so the app does the
                // same and never maps a student value onto it.
                // (Required unsupported already blocked above.)
                if value.is_some() {
                    return Err(invalid(field, "the app does not understand this field yet"));
                }
                self.served_parts(field, order, parts)
            }
            _ => Err(invalid(field, "unsupported field kind")),
        }
    }

    /// The parts a browser would send for the field untouched:
    /// its served value/choices, or nothing for an unchecked
    /// checkbox / unchosen file.
    fn served_parts(
        &self,
        field: &OdFormField,
        order: usize,
        parts: &mut Vec<Part>,
    ) -> Result<(), OdValidationError> {
        match field.kind {
            OdFieldKind::File => parts.push(Part::File {
                name: field.name.clone(),
                attachment: None,
                order,
            }),
            OdFieldKind::Checkbox => {
                if let Some(value) = &field.prefilled {
                    parts.push(Part::Text {
                        name: field.name.clone(),
                        value: value.clone(),
                        order,
                    });
                }
            }
            OdFieldKind::MultiSelect | OdFieldKind::CheckboxGroup => {
                for choice in &field.prefilled_choices {
                    parts.push(Part::Text {
                        name: field.name.clone(),
                        value: choice.clone(),
                        order,
                    });
                }
            }
            _ => parts.push(Part::Text {
                name: field.name.clone(),
                value: field.prefilled.clone().unwrap_or_default(),
                order,
            }),
        }
        Ok(())
    }
}

/// HTML-standard shape checks, plus the one captured ERP format:
/// the From/To Date fields are `dd/mm/yyyy` calendar fields
/// (docs/WRITE-FORM-CAPTURE-22DEC.md), so a text field carrying
/// one of those labels must hold a real `dd/mm/yyyy` date — the
/// value is sent exactly as entered, never reformatted.
/// `type="date"` values are `yyyy-mm-dd` by the HTML standard
/// itself. Every other text value is never second-guessed.
fn validate_text(field: &OdFormField, text: &str) -> Result<(), OdValidationError> {
    if field.required && text.trim().is_empty() {
        return Err(OdValidationError::MissingRequired(
            field.display_label().to_string(),
        ));
    }
    if let Some(max) = field.max_length
        && text.chars().count() > max
    {
        return Err(invalid(field, "longer than the form allows"));
    }
    if text.trim().is_empty() {
        return Ok(());
    }
    let valid = match field.kind {
        OdFieldKind::Date => valid_iso_date(text.trim()),
        OdFieldKind::Time => valid_time(text.trim()),
        OdFieldKind::DateTimeLocal => text
            .trim()
            .split_once('T')
            .is_some_and(|(date, time)| valid_iso_date(date) && valid_time(time)),
        OdFieldKind::Number => text
            .trim()
            .parse::<f64>()
            .is_ok_and(|number| number.is_finite()),
        OdFieldKind::Email => {
            let trimmed = text.trim();
            trimmed.split_once('@').is_some_and(|(local, domain)| {
                !local.is_empty() && domain.contains('.') && !domain.starts_with('.')
            })
        }
        OdFieldKind::Text if is_od_date_label(field) => parse_dd_mm_yyyy(text.trim()).is_some(),
        _ => true,
    };
    if valid {
        Ok(())
    } else if field.kind == OdFieldKind::Text && is_od_date_label(field) {
        Err(invalid(field, "enter the date as dd/mm/yyyy"))
    } else {
        Err(invalid(
            field,
            "the value is not in the form's expected format",
        ))
    }
}

/// The captured From/To Date labels (asterisk already stripped at
/// discovery), matched case/whitespace-insensitively.
fn is_od_date_label(field: &OdFormField) -> bool {
    matches!(
        od_date_role(field),
        Some(OdDateRole::From) | Some(OdDateRole::To)
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OdDateRole {
    From,
    To,
}

fn od_date_role(field: &OdFormField) -> Option<OdDateRole> {
    let label = field
        .label
        .as_deref()?
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    match label.as_str() {
        "from date" => Some(OdDateRole::From),
        "to date" => Some(OdDateRole::To),
        _ => None,
    }
}

/// Strict captured format: exactly `dd/mm/yyyy`, a real calendar
/// date. Returns `(year, month, day)` for ordering.
fn parse_dd_mm_yyyy(text: &str) -> Option<(u32, u32, u32)> {
    let parts: Vec<&str> = text.split('/').collect();
    let (day, month, year) = match parts.as_slice() {
        [day, month, year]
            if day.len() == 2
                && month.len() == 2
                && year.len() == 4
                && [day, month, year]
                    .iter()
                    .all(|part| part.chars().all(|c| c.is_ascii_digit())) =>
        {
            (
                day.parse::<u32>().ok()?,
                month.parse::<u32>().ok()?,
                year.parse::<u32>().ok()?,
            )
        }
        _ => return None,
    };
    valid_ymd(year, month, day).then_some((year, month, day))
}

fn valid_ymd(year: u32, month: u32, day: u32) -> bool {
    if !(1970..=2100).contains(&year) || !(1..=12).contains(&month) {
        return false;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if leap => 29,
        _ => 28,
    };
    (1..=days).contains(&day)
}

fn parse_iso_date(text: &str) -> Option<(u32, u32, u32)> {
    let parts: Vec<&str> = text.split('-').collect();
    if parts.len() != 3 {
        return None;
    }
    let (year, month, day) = (
        parts.first().and_then(|part| part.parse::<u32>().ok())?,
        parts.get(1).and_then(|part| part.parse::<u32>().ok())?,
        parts.get(2).and_then(|part| part.parse::<u32>().ok())?,
    );
    valid_ymd(year, month, day).then_some((year, month, day))
}

fn valid_iso_date(text: &str) -> bool {
    parse_iso_date(text).is_some()
}

fn valid_time(text: &str) -> bool {
    let parts: Vec<&str> = text.split(':').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return false;
    }
    let hour = parts.first().and_then(|part| part.parse::<u32>().ok());
    let minute = parts.get(1).and_then(|part| part.parse::<u32>().ok());
    let second = parts
        .get(2)
        .map_or(Some(0), |part| part.parse::<u32>().ok());
    matches!((hour, minute, second), (Some(h), Some(m), Some(s)) if h < 24 && m < 60 && s < 60)
}

fn attachment_kind(extension: &str, bytes: &[u8]) -> Option<&'static str> {
    match extension {
        "pdf" if bytes.starts_with(b"%PDF-") => Some("application/pdf"),
        "jpg" | "jpeg" if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) => Some("image/jpeg"),
        "png" if bytes.starts_with(b"\x89PNG\r\n\x1a\n") => Some("image/png"),
        _ => None,
    }
}

fn validate_attachment(
    field: &OdFormField,
    attachment: &OdAttachment,
) -> Result<ValidatedAttachment, OdValidationError> {
    if attachment.bytes.len() > MAX_OD_ATTACHMENT_BYTES {
        return Err(OdValidationError::AttachmentTooLarge {
            field: field.display_label().to_string(),
            max_bytes: MAX_OD_ATTACHMENT_BYTES,
        });
    }
    if attachment.bytes.is_empty() {
        return Err(invalid(field, "the attachment is empty"));
    }
    // Basename only, no quotes/CRLF: the name rides in a
    // Content-Disposition header and must not break out of it.
    let base = attachment
        .file_name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .trim();
    let file_name: String = base
        .chars()
        .filter(|c| !c.is_control() && *c != '"')
        .take(200)
        .collect();
    let extension = file_name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .unwrap_or_default();
    if file_name.is_empty() || !OD_ATTACHMENT_EXTENSIONS.contains(&extension.as_str()) {
        return Err(OdValidationError::AttachmentTypeNotAllowed {
            field: field.display_label().to_string(),
        });
    }
    let Some(content_type) = attachment_kind(&extension, &attachment.bytes) else {
        // Extension and magic bytes disagree: not the document it
        // claims to be.
        return Err(OdValidationError::AttachmentTypeNotAllowed {
            field: field.display_label().to_string(),
        });
    };
    // The picked type must agree too (a generic octet-stream from
    // the picker defers to extension + magic).
    let picked = attachment
        .content_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if !picked.is_empty()
        && picked != "application/octet-stream"
        && picked != content_type
        && !(picked == "image/jpg" && content_type == "image/jpeg")
    {
        return Err(OdValidationError::AttachmentTypeNotAllowed {
            field: field.display_label().to_string(),
        });
    }
    // The form's own `accept`, when served, narrows further.
    if let Some(accept) = &field.accept
        && accept.split(',').any(|token| !token.trim().is_empty())
    {
        let accepted = accept.split(',').any(|token| {
            let token = token.trim().to_ascii_lowercase();
            if let Some(ext) = token.strip_prefix('.') {
                ext == extension
            } else if token == "*/*" {
                true
            } else if let Some(prefix) = token.strip_suffix("/*") {
                content_type
                    .strip_prefix(prefix)
                    .is_some_and(|rest| rest.starts_with('/'))
            } else {
                token == content_type
            }
        });
        if !accepted {
            return Err(OdValidationError::AttachmentTypeNotAllowed {
                field: field.display_label().to_string(),
            });
        }
    }
    Ok(ValidatedAttachment {
        file_name,
        content_type,
        bytes: attachment.bytes.clone(),
    })
}

fn multipart_request(action: String, parts: &[Part]) -> Request {
    // Boundary absent from every part body, extended until it is:
    // deterministic, no randomness dependency, and a body that
    // contains the boundary cannot forge a part split.
    let mut boundary = "----mitaoemate-od-apply-boundary".to_string();
    let collides = |boundary: &str| {
        parts.iter().any(|part| match part {
            Part::Text { name, value, .. } => name.contains(boundary) || value.contains(boundary),
            Part::File {
                name, attachment, ..
            } => {
                name.contains(boundary)
                    || attachment.as_ref().is_some_and(|attachment| {
                        attachment
                            .bytes
                            .windows(boundary.len())
                            .any(|window| window == boundary.as_bytes())
                    })
            }
        })
    };
    while collides(&boundary) {
        boundary.push('x');
    }
    let mut body: Vec<u8> = Vec::new();
    for part in parts {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        match part {
            Part::Text { name, value, .. } => {
                body.extend_from_slice(
                    format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
                );
                body.extend_from_slice(value.as_bytes());
            }
            Part::File {
                name, attachment, ..
            } => match attachment {
                Some(attachment) => {
                    body.extend_from_slice(
                        format!(
                            "Content-Disposition: form-data; name=\"{name}\"; \
                             filename=\"{}\"\r\nContent-Type: {}\r\n\r\n",
                            attachment.file_name, attachment.content_type
                        )
                        .as_bytes(),
                    );
                    body.extend_from_slice(&attachment.bytes);
                }
                None => {
                    body.extend_from_slice(
                        format!(
                            "Content-Disposition: form-data; name=\"{name}\"; \
                             filename=\"\"\r\nContent-Type: application/octet-stream\r\n\r\n"
                        )
                        .as_bytes(),
                    );
                }
            },
        }
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    Request {
        method: erp_proto::http::Method::Post,
        url: action,
        headers: vec![(
            "Content-Type".to_string(),
            format!("multipart/form-data; boundary={boundary}"),
        )],
        body,
        retry: false,
    }
}

// ---------------------------------------------------------------------------
// One confirmation = one POST: the submit gate.
// ---------------------------------------------------------------------------

/// Why the gate refused a submit. Every refusal means nothing
/// was sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum OdGateRefusal {
    #[error("submitting is turned off in MITAOE Mate for now; nothing was submitted")]
    SubmitDisabled,
    #[error("OD submission needs the student's explicit confirmation")]
    ConfirmationRequired,
    #[error("an OD submission is already in flight")]
    SubmitInFlight,
    #[error(
        "the previous OD submission's outcome is unknown; check the ERP \
         records before submitting again"
    )]
    UnknownOutcomePending,
    #[error("the OD form changed since it was shown; review the fresh form before submitting")]
    StaleForm,
}

/// Proof that one confirmed OD submit may proceed. Consumed by
/// value when the outcome is recorded; not `Clone`/`Copy`, so one
/// confirmation cannot fan out into a retry loop.
#[derive(Debug)]
pub struct OdSubmitPermit {
    gate_id: u64,
    seq: u64,
    form_id: u64,
}

impl OdSubmitPermit {
    /// The fetched form instance this confirmation was bound to.
    pub fn form_id(&self) -> u64 {
        self.form_id
    }
}

fn next_od_gate_id() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// How a permitted submit ended, for gate bookkeeping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OdGateOutcome {
    Submitted,
    Rejected,
    Unknown,
    /// No request bytes left the device: the only state from
    /// which a fresh confirmation may submit again.
    NeverSent,
}

/// The single-submit OD gate (the `AttemptGate` pattern).
/// Deliberately not `Clone`: a cloned gate could issue a second
/// permit for the same confirmation.
#[derive(Debug)]
pub struct OdSubmitGate {
    gate_id: u64,
    next_seq: u64,
    in_flight_seq: u64,
    unknown_outcome_pending: bool,
}

impl Default for OdSubmitGate {
    fn default() -> Self {
        Self::new()
    }
}

impl OdSubmitGate {
    pub fn new() -> Self {
        Self {
            gate_id: next_od_gate_id(),
            next_seq: 0,
            in_flight_seq: 0,
            unknown_outcome_pending: false,
        }
    }

    pub fn submit_in_flight(&self) -> bool {
        self.in_flight_seq != 0
    }

    pub fn unknown_outcome_pending(&self) -> bool {
        self.unknown_outcome_pending
    }

    /// Issue the one permit for a student-confirmed submit of the
    /// fetched form `form_id`, or refuse with a typed reason.
    /// `user_confirmed` is the student's explicit confirm tap on
    /// the review step — a background or implicit submit is
    /// refused outright.
    pub fn confirm(
        &mut self,
        form_id: u64,
        user_confirmed: bool,
    ) -> Result<OdSubmitPermit, OdGateRefusal> {
        // The central switch first: no permit is minted while submit
        // is disabled, so the client's one POST cannot be reached.
        if !crate::write_submit_allowed() {
            return Err(OdGateRefusal::SubmitDisabled);
        }
        if !user_confirmed {
            return Err(OdGateRefusal::ConfirmationRequired);
        }
        if self.in_flight_seq != 0 {
            return Err(OdGateRefusal::SubmitInFlight);
        }
        if self.unknown_outcome_pending {
            return Err(OdGateRefusal::UnknownOutcomePending);
        }
        self.next_seq = self.next_seq.wrapping_add(1).max(1);
        self.in_flight_seq = self.next_seq;
        Ok(OdSubmitPermit {
            gate_id: self.gate_id,
            seq: self.in_flight_seq,
            form_id,
        })
    }

    pub(crate) fn record(&mut self, permit: OdSubmitPermit, outcome: OdGateOutcome) {
        if permit.gate_id != self.gate_id || permit.seq != self.in_flight_seq {
            return;
        }
        self.in_flight_seq = 0;
        if outcome == OdGateOutcome::Unknown {
            self.unknown_outcome_pending = true;
        }
    }

    /// The only exit from the unknown-outcome block: the student
    /// confirms they checked the ERP (records list / office) and
    /// knows whether the application landed. Acknowledging sends
    /// nothing; the next submit still needs its own confirmation
    /// on a freshly fetched form.
    pub fn acknowledge_unknown_outcome_checked(&mut self) {
        self.unknown_outcome_pending = false;
    }
}

// ---------------------------------------------------------------------------
// Outcome classification: success wording unknown = unknown outcome.
// ---------------------------------------------------------------------------

/// Why the ERP refused the application, when its wording says so.
/// Page text is never echoed (it can carry personal data); the
/// category is what the app can honestly report until the real
/// wording is captured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OdRejection {
    Validation,
    AlreadyApplied,
    NotAllowed,
    Other,
}

/// Why a sent submit's outcome could not be confirmed. Every
/// variant means the same student action: check the ERP records
/// before doing anything else. None of them is ever auto-retried.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OdUnknownReason {
    /// The final page carried no recognised success or rejection
    /// wording (uncaptured wording, a bare form re-render, a
    /// records list, maintenance…).
    WordingUnrecognised,
    ServerError,
    SessionExpired,
    Transport,
    RedirectNotFollowed,
    UnreadableResponse,
}

/// What one permitted OD submit did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OdApplyOutcome {
    /// Strong success wording: the ERP took the application.
    Submitted,
    /// Recognised refusal wording: the ERP did not take it; the
    /// student may correct and submit again from a fresh form.
    Rejected(OdRejection),
    /// Sent, outcome unconfirmed. Never auto-retry; the gate
    /// blocks further submits until the student checks the ERP.
    Unknown(OdUnknownReason),
}

/// Everything that can stop an OD submit, by phase. `Validation`
/// and `Refused` mean nothing was sent; `NeverSent` means no
/// bytes left the device; a sent-but-unconfirmed submit is
/// `Ok(OdApplyOutcome::Unknown)`, never an error to retry from.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OdApplyError {
    #[error(transparent)]
    Validation(#[from] OdValidationError),
    #[error(transparent)]
    Refused(#[from] OdGateRefusal),
    #[error("fetch the OD form before submitting")]
    NoFormFetched,
    #[error("the OD submission never left the device; nothing was submitted")]
    NeverSent,
    #[error(transparent)]
    Erp(#[from] ErpError),
}

/// Classify the final page after the OD POST (redirects already
/// followed same-host by the client). Conservative by design:
/// success needs strong wording, rejection needs recognised
/// refusal wording, everything else is unknown.
pub fn classify_od_apply_response(status: u16, html: &str) -> OdApplyOutcome {
    if (500..600).contains(&status) {
        return OdApplyOutcome::Unknown(OdUnknownReason::ServerError);
    }
    if status == 401 || status == 403 || page_has_login_form(html) {
        return OdApplyOutcome::Unknown(OdUnknownReason::SessionExpired);
    }
    // Text inside select/option/textarea/title is form furniture,
    // not outcome wording: a re-rendered form's "Please Select"
    // placeholder must not read as a validation rejection (that
    // would invite a duplicate resubmit of a maybe-filed OD).
    let text = {
        let mut depth = 0usize;
        let mut kept: Vec<String> = Vec::new();
        for event in scan(html) {
            match &event {
                Event::StartTag { name, .. }
                    if matches!(name.as_str(), "select" | "option" | "textarea" | "title") =>
                {
                    depth += 1;
                }
                Event::EndTag { name }
                    if matches!(name.as_str(), "select" | "option" | "textarea" | "title") =>
                {
                    depth = depth.saturating_sub(1);
                }
                Event::Text(text) if depth == 0 => kept.push(text.clone()),
                _ => {}
            }
        }
        kept.join(" ").to_ascii_lowercase()
    };
    let has = |needles: &[&str]| needles.iter().any(|needle| text.contains(needle));

    // Negated success ("not submitted successfully", "submission
    // failed") must never read as success.
    let negated = has(&[
        "not submitted",
        "not successfully",
        "never submitted",
        "not been submitted",
        "submission failed",
        "failed to submit",
        "could not be submitted",
        "unable to submit",
        "unsuccessful",
    ]);
    if !negated
        && (200..300).contains(&status)
        && has(&[
            "successfully submitted",
            "submitted successfully",
            "application submitted",
            "od applied successfully",
            "successfully applied",
            "request submitted",
            "application received",
            "od application submitted",
            "submitted for approval",
        ])
    {
        return OdApplyOutcome::Submitted;
    }
    if has(&[
        "already applied",
        "already exists",
        "duplicate application",
        "already submitted for",
    ]) {
        return OdApplyOutcome::Rejected(OdRejection::AlreadyApplied);
    }
    if has(&[
        "not allowed",
        "not permitted",
        "not eligible",
        "exceeds the maximum",
        "exceeds maximum",
    ]) {
        return OdApplyOutcome::Rejected(OdRejection::NotAllowed);
    }
    if has(&[
        "please enter",
        "please select",
        "please provide",
        "please upload",
        // "is/are required" deliberately absent: that is also
        // form boilerplate ("fields marked * are required") on a
        // bare re-render, which must stay Unknown, not Rejected.
        "invalid date",
        "invalid input",
        "invalid file",
        "file size",
        "validation failed",
        "submission failed",
        "failed to submit",
        "could not be submitted",
        "not submitted",
    ]) {
        return OdApplyOutcome::Rejected(OdRejection::Validation);
    }
    // Uncaptured wording, a bare form re-render, a records list:
    // the application may or may not have landed. Unknown, and
    // the gate blocks a blind second submit.
    OdApplyOutcome::Unknown(OdUnknownReason::WordingUnrecognised)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "https://mitaoe.mastersofterp.in/enc-session/od-apply";

    /// Invented field names on purpose: discovery must read them
    /// from the served form, so the fixture names are deliberately
    /// unlike anything the app could have hardcoded.
    const FORM_PAGE: &str = r#"<!DOCTYPE html><html><body>
    <h3>OD Apply by Student</h3>
    <form action="/enc-session/od-submit" method="post">
      <input type="hidden" name="__tok" value="mock-hidden-1">
      <table>
        <tr><td>Student Name</td>
            <td><input type="text" name="f_student" value="Mock Student" readonly></td></tr>
        <tr><td><label for="fromDt">From Date *</label></td>
            <td><input type="date" id="fromDt" name="f_from" required></td></tr>
        <tr><td>To Date *</td>
            <td><input type="date" name="f_to" required></td></tr>
        <tr><td>OD Type *</td>
            <td><select name="f_type" required>
              <option value="">Select</option>
              <option value="COMP">Competition</option>
              <option value="WS" selected>Workshop</option>
            </select></td></tr>
        <tr><td>Reason *</td>
            <td><textarea name="f_reason" maxlength="200" required></textarea></td></tr>
        <tr><td>Half Day</td>
            <td><label><input type="radio" name="f_half" value="FULL" checked> Full Day</label>
                <label><input type="radio" name="f_half" value="HALF"> Half Day</label></td></tr>
        <tr><td><label><input type="checkbox" name="f_decl" value="YES"> I declare this is correct</label></td></tr>
      </table>
      <input type="submit" name="btnGo" value="Submit">
    </form>
    </body></html>"#;

    fn discover(html: &str) -> OdApplyForm {
        discover_od_apply_form(html, PAGE, &Origin::erp()).expect("form discovers")
    }

    fn filled() -> OdSubmission {
        OdSubmission::new(vec![
            (
                "f_from".to_string(),
                OdFieldValue::Text("2027-01-09".to_string()),
            ),
            (
                "f_to".to_string(),
                OdFieldValue::Text("2027-01-10".to_string()),
            ),
            (
                "f_type".to_string(),
                OdFieldValue::Choice("COMP".to_string()),
            ),
            (
                "f_reason".to_string(),
                OdFieldValue::Text("Hackathon finals".to_string()),
            ),
            ("f_decl".to_string(), OdFieldValue::Checked(true)),
        ])
    }

    #[test]
    fn discovers_schema_as_served() {
        let form = discover(FORM_PAGE);
        let schema = form.schema(7);
        assert_eq!(schema.form_id, 7);
        assert_eq!(schema.submit_label.as_deref(), Some("Submit"));
        assert!(schema.unknown_required_fields.is_empty());
        assert!(!schema.has_attachment());
        let names: Vec<&str> = schema.fields.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "f_student",
                "f_from",
                "f_to",
                "f_type",
                "f_reason",
                "f_half",
                "f_decl"
            ]
        );
        let by_name = |name: &str| {
            schema
                .fields
                .iter()
                .find(|field| field.name == name)
                .expect(name)
        };
        let student = by_name("f_student");
        assert!(student.read_only);
        assert_eq!(student.prefilled.as_deref(), Some("Mock Student"));
        assert_eq!(student.label.as_deref(), Some("Student Name"));
        let from = by_name("f_from");
        assert_eq!(from.kind, OdFieldKind::Date);
        assert!(from.required);
        assert_eq!(from.label.as_deref(), Some("From Date"));
        let to = by_name("f_to");
        assert_eq!(to.label.as_deref(), Some("To Date"));
        let kind = by_name("f_type");
        assert_eq!(kind.kind, OdFieldKind::Select);
        assert_eq!(kind.prefilled.as_deref(), Some("WS"));
        assert_eq!(kind.options.len(), 3);
        assert_eq!(kind.options[1].label, "Competition");
        let reason = by_name("f_reason");
        assert_eq!(reason.kind, OdFieldKind::TextArea);
        assert_eq!(reason.max_length, Some(200));
        let half = by_name("f_half");
        assert_eq!(half.kind, OdFieldKind::Radio);
        assert_eq!(half.label.as_deref(), Some("Half Day"));
        assert_eq!(half.prefilled.as_deref(), Some("FULL"));
        assert_eq!(half.options[1].label, "Half Day");
        let decl = by_name("f_decl");
        assert_eq!(decl.kind, OdFieldKind::Checkbox);
        assert_eq!(decl.options[0].value, "YES");
        assert_eq!(decl.options[0].label, "I declare this is correct");
        // Hidden tokens and the action stay out of Debug/schema.
        let shown = format!("{form:?}");
        assert!(!shown.contains("mock-hidden-1"), "{shown}");
        assert!(!shown.contains("od-submit"), "{shown}");
    }

    #[test]
    fn builds_one_post_body_in_form_order() {
        let form = discover(FORM_PAGE);
        let request = form.build_request(&filled()).expect("builds");
        assert_eq!(request.method, erp_proto::http::Method::Post);
        assert!(!request.retry);
        assert_eq!(
            request.url,
            "https://mitaoe.mastersofterp.in/enc-session/od-submit"
        );
        let body = String::from_utf8_lossy(&request.body).to_string();
        assert_eq!(
            body,
            "__tok=mock-hidden-1&f_student=Mock+Student&f_from=2027-01-09\
             &f_to=2027-01-10&f_type=COMP&f_reason=Hackathon+finals\
             &f_half=FULL&f_decl=YES&btnGo=Submit"
        );
    }

    #[test]
    fn unreadable_forms_are_drift_never_a_guess() {
        let cases: [&str; 8] = [
            // No form at all.
            "<p>maintenance</p>",
            // GET form: a write must POST.
            "<form method='get'><input name='a'><input type='submit'></form>",
            // Method-less form is GET in a browser.
            "<form><input name='a'><input type='submit'></form>",
            // Off-origin action.
            "<form method='post' action='https://evil.example/x'>\
             <input name='a'><input type='submit'></form>",
            // Login form, not OD.
            "<form method='post'><input name='u'>\
             <input type='password' name='txt_password'><input type='submit'></form>",
            // No submit control (JS-only submit is unknowable).
            "<form method='post'><input name='a'>\
             <button type='button'>Go</button></form>",
            // Two substantial candidate forms.
            "<form method='post'><input name='a'><input name='b'>\
             <input type='submit'></form>\
             <form method='post'><input name='c'><input name='d'>\
             <input type='submit'></form>",
            // File field without multipart encoding.
            "<form method='post'><label>Proof <input type='file' name='f'></label>\
             <input type='submit'></form>",
        ];
        for html in cases {
            assert!(
                discover_od_apply_form(html, PAGE, &Origin::erp()).is_err(),
                "{html}"
            );
        }
    }

    #[test]
    fn furniture_forms_do_not_compete_with_the_apply_form() {
        let html = format!(
            "<form method='post' action='/logout'>\
             <input type='submit' value='Logout'></form>{FORM_PAGE}"
        );
        let schema = discover(&html).schema(1);
        assert_eq!(schema.fields.len(), 7);
    }

    #[test]
    fn unknown_required_field_blocks_loudly() {
        // Required field of a kind the app cannot map.
        let html = FORM_PAGE.replace(
            "<input type=\"submit\"",
            "<label>Slot Colour <input type=\"color\" name=\"f_colour\" required></label>\
             <input type=\"submit\"",
        );
        let form = discover(&html);
        let schema = form.schema(1);
        assert_eq!(schema.unknown_required_fields, ["Slot Colour"]);
        assert!(schema.submit_blocked());
        assert_eq!(
            form.build_request(&filled()),
            Err(OdValidationError::UnknownRequiredFields(vec![
                "Slot Colour".to_string()
            ]))
        );
        // Required dropdown with no usable options.
        let html = FORM_PAGE.replace(
            "<input type=\"submit\"",
            "<label>Batch <select name=\"f_batch\" required>\
             <option value=\"\">Select</option></select></label>\
             <input type=\"submit\"",
        );
        let form = discover(&html);
        assert_eq!(form.schema(1).unknown_required_fields, ["Batch"]);
        assert!(form.build_request(&filled()).is_err());
        // A captcha-looking field blocks too: never improvised.
        let html = FORM_PAGE.replace(
            "<input type=\"submit\"",
            "<label>Enter Captcha <input type=\"text\" name=\"f_cap\"></label>\
             <input type=\"submit\"",
        );
        let form = discover(&html);
        assert_eq!(form.schema(1).unknown_required_fields, ["Enter Captcha"]);
        assert!(form.build_request(&filled()).is_err());
    }

    #[test]
    fn mapping_refusals_name_the_field_and_send_nothing() {
        let form = discover(FORM_PAGE);
        // Value for a field that is not on the served form.
        let mut values = filled().values;
        values.push(("f_invented".to_string(), OdFieldValue::Text("x".into())));
        assert_eq!(
            form.build_request(&OdSubmission::new(values)),
            Err(OdValidationError::UnknownField("f_invented".to_string()))
        );
        // Duplicate value for one field.
        let mut values = filled().values;
        values.push((
            "f_from".to_string(),
            OdFieldValue::Text("2027-01-11".into()),
        ));
        assert_eq!(
            form.build_request(&OdSubmission::new(values)),
            Err(OdValidationError::DuplicateValue("f_from".to_string()))
        );
        // Missing required reason.
        let values: Vec<_> = filled()
            .values
            .into_iter()
            .filter(|(name, _)| name != "f_reason")
            .collect();
        assert_eq!(
            form.build_request(&OdSubmission::new(values)),
            Err(OdValidationError::MissingRequired("Reason".to_string()))
        );
        // Choice outside the served options.
        let mut values = filled().values;
        for (name, value) in &mut values {
            if name == "f_type" {
                *value = OdFieldValue::Choice("INVENTED".into());
            }
        }
        assert!(matches!(
            form.build_request(&OdSubmission::new(values)),
            Err(OdValidationError::InvalidValue { .. })
        ));
        // Impossible date in a date field.
        let mut values = filled().values;
        for (name, value) in &mut values {
            if name == "f_from" {
                *value = OdFieldValue::Text("2027-02-31".into());
            }
        }
        assert!(matches!(
            form.build_request(&OdSubmission::new(values)),
            Err(OdValidationError::InvalidValue { .. })
        ));
        // Changing a read-only field.
        let mut values = filled().values;
        values.push((
            "f_student".to_string(),
            OdFieldValue::Text("Someone Else".into()),
        ));
        assert!(matches!(
            form.build_request(&OdSubmission::new(values)),
            Err(OdValidationError::InvalidValue { .. })
        ));
    }

    const FILE_FORM: &str = r#"<h3>OD Apply by Student</h3>
    <form action="/enc-session/od-submit" method="post" enctype="multipart/form-data">
      <input type="hidden" name="__tok" value="mock-hidden-2">
      <label>Reason * <textarea name="f_reason" required></textarea></label>
      <label>Proof Document <input type="file" name="f_proof" accept=".pdf,image/*"></label>
      <button type="submit" name="btnGo" value="go">Apply</button>
    </form>"#;

    fn with_attachment(attachment: OdAttachment) -> OdSubmission {
        OdSubmission::new(vec![
            (
                "f_reason".to_string(),
                OdFieldValue::Text("Workshop".into()),
            ),
            ("f_proof".to_string(), OdFieldValue::Attachment(attachment)),
        ])
    }

    #[test]
    fn attachment_caps_size_and_type() {
        let form = discover(FILE_FORM);
        assert!(form.schema(1).has_attachment());
        // A real PDF under the cap builds a multipart body.
        let pdf = OdAttachment::new("proof.pdf", "application/pdf", b"%PDF-1.4 mock".to_vec());
        let request = form
            .build_request(&with_attachment(pdf))
            .expect("pdf builds");
        let content_type = request
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
            .map(|(_, value)| value.clone())
            .unwrap_or_default();
        assert!(
            content_type.starts_with("multipart/form-data; boundary="),
            "{content_type}"
        );
        let body = String::from_utf8_lossy(&request.body).to_string();
        assert!(body.contains("name=\"__tok\""), "{body}");
        assert!(body.contains("filename=\"proof.pdf\""), "{body}");
        assert!(body.contains("Content-Type: application/pdf"), "{body}");
        assert!(body.contains("name=\"btnGo\""), "{body}");
        // No attachment on an optional file field: empty filename
        // part, exactly as a browser sends it.
        let bare = OdSubmission::new(vec![(
            "f_reason".to_string(),
            OdFieldValue::Text("Workshop".into()),
        )]);
        let request = form.build_request(&bare).expect("bare builds");
        assert!(String::from_utf8_lossy(&request.body).contains("filename=\"\""));
        // Over the size cap.
        let mut big = b"%PDF-".to_vec();
        big.resize(MAX_OD_ATTACHMENT_BYTES + 1, b'x');
        assert_eq!(
            form.build_request(&with_attachment(OdAttachment::new(
                "proof.pdf",
                "application/pdf",
                big,
            ))),
            Err(OdValidationError::AttachmentTooLarge {
                field: "Proof Document".to_string(),
                max_bytes: MAX_OD_ATTACHMENT_BYTES,
            })
        );
        // Executable extension, whatever accept says.
        assert!(matches!(
            form.build_request(&with_attachment(OdAttachment::new(
                "proof.exe",
                "application/octet-stream",
                b"MZ mock".to_vec(),
            ))),
            Err(OdValidationError::AttachmentTypeNotAllowed { .. })
        ));
        // PDF extension, non-PDF bytes.
        assert!(matches!(
            form.build_request(&with_attachment(OdAttachment::new(
                "proof.pdf",
                "application/pdf",
                b"not a pdf".to_vec(),
            ))),
            Err(OdValidationError::AttachmentTypeNotAllowed { .. })
        ));
        // A PNG the form's accept allows (image/*) builds.
        let png = OdAttachment::new("proof.png", "image/png", b"\x89PNG\r\n\x1a\nmock".to_vec());
        assert!(form.build_request(&with_attachment(png)).is_ok());
    }

    #[test]
    fn outcome_classification_is_conservative() {
        let cases: [(u16, &str, OdApplyOutcome); 9] = [
            (
                200,
                "<p>Your OD application submitted successfully.</p>",
                OdApplyOutcome::Submitted,
            ),
            (
                200,
                "<p>Application submitted for approval.</p>",
                OdApplyOutcome::Submitted,
            ),
            (
                200,
                "<p>Please enter the reason.</p>",
                OdApplyOutcome::Rejected(OdRejection::Validation),
            ),
            (
                200,
                "<p>You have already applied for this date.</p>",
                OdApplyOutcome::Rejected(OdRejection::AlreadyApplied),
            ),
            (
                200,
                "<p>OD is not allowed during examinations.</p>",
                OdApplyOutcome::Rejected(OdRejection::NotAllowed),
            ),
            // Negated success is a rejection, never a success.
            (
                200,
                "<p>Your application was not submitted successfully.</p>",
                OdApplyOutcome::Rejected(OdRejection::Validation),
            ),
            // Bare form re-render with uncaptured wording: unknown.
            (
                200,
                "<h3>OD Apply by Student</h3><form method='post'>\
                 <label>Reason</label><textarea name='r'></textarea></form>",
                OdApplyOutcome::Unknown(OdUnknownReason::WordingUnrecognised),
            ),
            // A records list alone proves nothing about this submit.
            (
                200,
                "<table><tr><th>Status</th></tr><tr><td>Pending</td></tr></table>",
                OdApplyOutcome::Unknown(OdUnknownReason::WordingUnrecognised),
            ),
            (
                503,
                "<p>Service unavailable</p>",
                OdApplyOutcome::Unknown(OdUnknownReason::ServerError),
            ),
        ];
        for (status, html, expected) in cases {
            assert_eq!(
                classify_od_apply_response(status, html),
                expected,
                "{status} {html}"
            );
        }
        // Login bounce: session expired, outcome still unknown.
        assert_eq!(
            classify_od_apply_response(
                200,
                "<form method='post'><input name='u'>\
                 <input type='password' name='txt_password'></form>"
            ),
            OdApplyOutcome::Unknown(OdUnknownReason::SessionExpired)
        );
    }

    /// The form exactly as captured 22 Dec 2026
    /// (docs/WRITE-FORM-CAPTURE-22DEC.md): labels, kinds,
    /// required flags and option labels verbatim; field names and
    /// option values invented, because discovery must read those
    /// from the served page. Session presets the current session
    /// (first option, no `selected`), OD Event serves no options,
    /// Upload Document is optional, Submit and Cancel are both
    /// submit-type buttons.
    const CAPTURED_FORM: &str = r#"<h3>OD Apply by Student</h3>
    <form action="/enc-session/od-submit" method="post" enctype="multipart/form-data">
      <input type="hidden" name="__tok" value="mock-hidden-3">
      <label>* Session
        <select name="x_session" required>
          <option value="sess-cur">2026-27</option>
          <option value="sess-prev">2025-26</option>
        </select></label>
      <label>* OD / Leave Type
        <select name="x_od_type" required>
          <option value="od-normal">Normal OD</option>
          <option value="od-special">Special OD</option>
        </select></label>
      <label>* OD Leave Type
        <select name="x_leave_type" required>
          <option value="lt-seek">Seek Leave</option>
          <option value="lt-event">Event/Sports</option>
          <option value="lt-family">Family Function/Rituals</option>
        </select></label>
      <label>* OD Event
        <select name="x_event" required></select></label>
      <label>* From Date
        <input type="text" name="x_from" placeholder="dd/mm/yyyy" required></label>
      <label>* To Date
        <input type="text" name="x_to" placeholder="dd/mm/yyyy" required></label>
      <label>* Reason <input type="text" name="x_reason" required></label>
      <label>Upload Document <input type="file" name="x_doc"></label>
      <input type="submit" name="btnSubmit" value="Submit">
      <input type="submit" name="btnCancel" value="Cancel">
    </form>"#;

    fn captured_values() -> Vec<(String, OdFieldValue)> {
        vec![
            (
                "x_od_type".to_string(),
                OdFieldValue::Choice("od-special".into()),
            ),
            (
                "x_leave_type".to_string(),
                OdFieldValue::Choice("lt-event".into()),
            ),
            (
                "x_from".to_string(),
                OdFieldValue::Text("09/01/2027".into()),
            ),
            ("x_to".to_string(), OdFieldValue::Text("10/01/2027".into())),
            (
                "x_reason".to_string(),
                OdFieldValue::Text("Inter-college finals".into()),
            ),
        ]
    }

    #[test]
    fn captured_form_schema_matches_capture_exactly() {
        let form = discover(CAPTURED_FORM);
        let schema = form.schema(3);
        let shape: Vec<(&str, OdFieldKind, bool)> = schema
            .fields
            .iter()
            .map(|field| (field.display_label(), field.kind, field.required))
            .collect();
        assert_eq!(
            shape,
            [
                ("Session", OdFieldKind::Select, true),
                ("OD / Leave Type", OdFieldKind::Select, true),
                ("OD Leave Type", OdFieldKind::Select, true),
                ("OD Event", OdFieldKind::Select, true),
                ("From Date", OdFieldKind::Text, true),
                ("To Date", OdFieldKind::Text, true),
                ("Reason", OdFieldKind::Text, true),
                ("Upload Document", OdFieldKind::File, false),
            ]
        );
        let options = |label: &str| -> Vec<&str> {
            schema
                .fields
                .iter()
                .find(|field| field.display_label() == label)
                .expect(label)
                .options
                .iter()
                .map(|option| option.label.as_str())
                .collect()
        };
        assert_eq!(options("OD / Leave Type"), ["Normal OD", "Special OD"]);
        assert_eq!(
            options("OD Leave Type"),
            ["Seek Leave", "Event/Sports", "Family Function/Rituals"]
        );
        // Captured empty: no option is invented for OD Event.
        assert!(options("OD Event").is_empty());
        // Session preset: first served option, as a browser sends.
        let session = &schema.fields[0];
        assert_eq!(session.prefilled.as_deref(), Some("sess-cur"));
        assert!(schema.has_attachment());
        // Submit is the apply button; Cancel is never chosen.
        assert_eq!(schema.submit_label.as_deref(), Some("Submit"));
        // Empty required OD Event blocks submission loudly.
        assert_eq!(schema.unknown_required_fields, ["OD Event"]);
        assert!(schema.submit_blocked());
        assert_eq!(
            form.build_request(&OdSubmission::new(captured_values())),
            Err(OdValidationError::UnknownRequiredFields(vec![
                "OD Event".to_string()
            ]))
        );
    }

    #[test]
    fn captured_form_builds_verbatim_once_event_options_are_served() {
        // Same captured form, OD Event now serving options (the
        // dependent-dropdown case): values go out exactly as
        // served/entered, Session preset rides along unsupplied,
        // optional Upload Document sends the empty filename part,
        // and Cancel never appears in the body.
        let html = CAPTURED_FORM.replace(
            "<select name=\"x_event\" required></select>",
            "<select name=\"x_event\" required>\
             <option value=\"ev-1\">Mock Event One</option></select>",
        );
        let form = discover(&html);
        assert!(!form.schema(1).submit_blocked());
        let mut values = captured_values();
        values.push(("x_event".to_string(), OdFieldValue::Choice("ev-1".into())));
        let request = form
            .build_request(&OdSubmission::new(values))
            .expect("builds");
        let body = String::from_utf8_lossy(&request.body).to_string();
        for part in [
            "name=\"x_session\"\r\n\r\nsess-cur",
            "name=\"x_od_type\"\r\n\r\nod-special",
            "name=\"x_leave_type\"\r\n\r\nlt-event",
            "name=\"x_event\"\r\n\r\nev-1",
            "name=\"x_from\"\r\n\r\n09/01/2027",
            "name=\"x_to\"\r\n\r\n10/01/2027",
            "name=\"x_reason\"\r\n\r\nInter-college finals",
            "name=\"x_doc\"; filename=\"\"",
            "name=\"btnSubmit\"\r\n\r\nSubmit",
        ] {
            assert!(body.contains(part), "{part} missing from {body}");
        }
        assert!(!body.contains("btnCancel"), "{body}");
        assert!(!body.contains("Cancel"), "{body}");

        // Captured dd/mm/yyyy is enforced as entered: ISO order,
        // an impossible day, and To before From all refuse.
        for (from, to) in [
            ("2027-01-09", "10/01/2027"),
            ("31/02/2027", "10/03/2027"),
            ("9/1/2027", "10/01/2027"),
            ("10/01/2027", "09/01/2027"),
        ] {
            let mut values = captured_values();
            values.push(("x_event".to_string(), OdFieldValue::Choice("ev-1".into())));
            for (name, value) in &mut values {
                if name == "x_from" {
                    *value = OdFieldValue::Text(from.into());
                }
                if name == "x_to" {
                    *value = OdFieldValue::Text(to.into());
                }
            }
            assert!(
                matches!(
                    form.build_request(&OdSubmission::new(values)),
                    Err(OdValidationError::InvalidValue { .. })
                ),
                "{from}..{to} must refuse"
            );
        }
    }

    #[test]
    fn rerendered_form_furniture_is_unknown_not_rejected() {
        // "Please Select" placeholder + required-fields boilerplate
        // on a bare re-render must stay Unknown (gate blocks a
        // duplicate resubmit), never Rejected.
        let html = "<p>Fields marked * are required</p><form method='post'>\
            <select name='x'><option value=''>Please Select</option></select>\
            <input type='submit' value='Submit'></form>";
        assert_eq!(
            classify_od_apply_response(200, html),
            OdApplyOutcome::Unknown(OdUnknownReason::WordingUnrecognised)
        );
    }

    #[test]
    fn disabled_selected_option_keeps_served_preset() {
        let html = r#"<form action="/enc/submit" method="post">
          <label>Session * <select name="f_session" required>
            <option value="2025" >Old Session</option>
            <option value="2026" selected disabled>Current Session</option>
          </select></label>
          <label>Reason * <input type="text" name="f_reason" required></label>
          <input type="submit" name="go" value="Submit">
        </form>"#;
        let form = discover(html);
        let schema = form.schema(1);
        let session = schema
            .fields
            .iter()
            .find(|field| field.name == "f_session")
            .expect("session field");
        assert_eq!(session.prefilled.as_deref(), Some("2026"));
    }

    #[test]
    fn gate_one_confirmation_one_permit() {
        let mut gate = OdSubmitGate::new();
        // No confirmation: refused, nothing in flight.
        assert_eq!(
            gate.confirm(1, false).unwrap_err(),
            OdGateRefusal::ConfirmationRequired
        );
        assert!(!gate.submit_in_flight());
        // Confirmed: one permit; a second confirm while in flight
        // is refused (double-submit impossible at the gate too).
        let permit = gate.confirm(1, true).expect("permit");
        assert_eq!(permit.form_id(), 1);
        assert_eq!(
            gate.confirm(1, true).unwrap_err(),
            OdGateRefusal::SubmitInFlight
        );
        // Unknown outcome blocks the next submit until the
        // student confirms they checked the ERP.
        gate.record(permit, OdGateOutcome::Unknown);
        assert!(gate.unknown_outcome_pending());
        assert_eq!(
            gate.confirm(2, true).unwrap_err(),
            OdGateRefusal::UnknownOutcomePending
        );
        gate.acknowledge_unknown_outcome_checked();
        let permit = gate.confirm(2, true).expect("permit after ack");
        // Never-sent clears the gate for a fresh confirmation.
        gate.record(permit, OdGateOutcome::NeverSent);
        assert!(!gate.unknown_outcome_pending());
        let permit = gate.confirm(2, true).expect("permit after never-sent");
        gate.record(permit, OdGateOutcome::Submitted);
        assert!(!gate.submit_in_flight());
    }
}
