//! Improvement Exam Registration write action (Kunal's order,
//! 22 Dec 2026): the submit happens in the app for real, but a
//! payment step never does — if the served form (or the response
//! to submitting it) is payment-shaped, the app refuses, flags it,
//! and sends the student to the ERP portal instead. No payment
//! page is ever opened, followed or rendered.
//!
//! The form itself was **not** captured in recon — only the menu
//! item is real (`Examination > Student Related > Improvement
//! Exam Registration`, docs/REAL-STRUCTURE-ANALYSIS-22DEC.md).
//! So nothing about the form is assumed: fields, subject options,
//! labels, the submit control and the action are discovered from
//! the served page verbatim, exactly as a browser would submit
//! them, and anything unreadable or ambiguous is drift
//! (`UnrecognisedLayout`), never a guess. The capture checklist
//! for confirming this against the real page is
//! docs/IMPROVEMENT-EXAM-REGISTRATION.md.
//!
//! Safety contract, enforced here and in
//! [`crate::ErpClient::submit_improvement_exam`]:
//!
//! - **Payment-shaped ⇒ refuse + flag.** The form action, field
//!   names/labels, option labels/values, submit/button labels and
//!   the visible text *inside the form* are scanned; a fee / pay /
//!   amount / gateway-shaped signal anywhere in them refuses the
//!   whole registration before any POST. (Scoped to the form: the
//!   portal menu's own "Online Payment" anchor sits on every page
//!   and must not false-flag every registration.)
//! - **Confirmation summary is mandatory.** Preparing validates
//!   the student's selections against the served options verbatim
//!   and returns a summary (served labels, chosen option labels
//!   verbatim) plus a single-use confirmation token. There is no
//!   submit path that skips preparing.
//! - **One confirmation = one POST.** The token is consumed
//!   before the request is sent, is not `Clone`, and is bound to
//!   the prepared selections; a second submit — double-tap,
//!   retry, stale token — refuses without sending.
//! - **Unknown outcome is terminal.** If the POST may have
//!   reached the ERP but the answer cannot be classified, the
//!   outcome is `OutcomeUnknown`: never retried automatically,
//!   the student checks the ERP. A 307/308 (which would re-POST)
//!   is unknown too; redirects are followed as GET only, and a
//!   payment-shaped redirect is refused, never followed.
//! - **Demo never submits.** The UI seam disables this action for
//!   the demo account (features/exams `ImprovementExamSeam.kt`);
//!   this layer additionally only ever runs inside an
//!   authenticated session the menu resolved.

use std::collections::HashMap;
use std::fmt;

use erp_proto::error::ErpError;

use crate::html::{Event, scan, visible_text};
use crate::url::Origin;

/// The real menu path (docs/REAL-STRUCTURE-ANALYSIS-22DEC.md).
/// Navigation is by these labels through the session menu map;
/// the href itself is session-encrypted and never stored.
pub const IMPROVEMENT_MENU_PATH: (&str, &str, &str) = (
    "Examination",
    "Student Related",
    "Improvement Exam Registration",
);

/// Guidance shown with every payment flag: the fee step, when one
/// exists, happens on the ERP — never in the app.
pub const PAYMENT_GUIDANCE: &str = "This registration needs a fee/payment step on the ERP. \
    The app never opens payment pages — please complete it on the ERP portal.";

/// Where a payment-shaped signal was seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaymentSignal {
    /// The form's `action` URL.
    FormAction,
    /// A field name, id, label or placeholder.
    Field,
    /// A subject/option label or value.
    Option,
    /// The submit control or another button inside the form.
    SubmitControl,
    /// Visible text inside the form (e.g. a printed fee amount).
    FormText,
    /// A redirect `Location` (fetch or post-submit).
    Redirect,
    /// The page the fetch landed on.
    LandedPage,
    /// The response body after submitting.
    Response,
}

/// A refused-because-payment flag. `matched` is the signal token
/// or phrase only (never a URL, hidden value or page text);
/// `label` is the served field/button/option label verbatim when
/// the signal came from one, so the UI can show what tripped it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaymentFlag {
    pub signal: PaymentSignal,
    pub matched: String,
    pub label: Option<String>,
    pub guidance: &'static str,
}

impl PaymentFlag {
    fn new(signal: PaymentSignal, matched: String, label: Option<String>) -> Self {
        Self {
            signal,
            matched,
            label,
            guidance: PAYMENT_GUIDANCE,
        }
    }
}

/// One served option, verbatim: the `value` a browser would POST
/// and the label the ERP printed for it (whitespace collapsed,
/// wording untouched).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImprovementOption {
    pub value: String,
    pub label: String,
    /// Served pre-selected / pre-checked.
    pub default_selected: bool,
    pub disabled: bool,
}

/// The kind of a served field the student can fill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImprovementFieldKind {
    /// Same-name checkboxes: any number of options.
    CheckboxGroup,
    /// Same-name radios: at most one option.
    RadioGroup,
    /// A `<select>`; `multiple` mirrors the served attribute.
    Select { multiple: bool },
    /// A text-like `<input>` (served `type` verbatim) or
    /// `<textarea>` (`input_type == "textarea"`).
    Text {
        input_type: String,
        placeholder: Option<String>,
        max_length: Option<usize>,
    },
}

/// One fillable field as served. Hidden fields are deliberately
/// absent: they are carried verbatim into the POST by the client
/// and their values (session tokens) never reach the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImprovementField {
    /// Served field name, verbatim — the selection key.
    pub name: String,
    /// Served label verbatim, or the field name when the page
    /// printed no label we could associate.
    pub label: String,
    pub kind: ImprovementFieldKind,
    pub required: bool,
    /// Served options for choice kinds; empty for text.
    pub options: Vec<ImprovementOption>,
    /// Served default for text kinds.
    pub default_value: Option<String>,
}

/// The discovered form as the UI may see it: fillable fields and
/// the submit control's served label. No action URL, no hidden
/// values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImprovementExamFormView {
    pub fields: Vec<ImprovementField>,
    pub submit_label: String,
}

/// What fetching the Improvement Exam Registration page found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImprovementExamFetch {
    /// A readable, non-payment form is ready to fill.
    Ready(ImprovementExamFormView),
    /// The served page/form is payment-shaped: refused, flagged,
    /// nothing was or will be submitted from this fetch.
    PaymentRequired(PaymentFlag),
    /// The ERP says this student is already registered (no form
    /// served). Wording markers are generic until captured —
    /// see the capture checklist.
    AlreadyRegistered,
}

/// The student's choices for one field: served option `value`s
/// verbatim for choice kinds, the typed text (one entry) for
/// text kinds. Every fillable field needs an entry (empty
/// `values` only where the served field allows it) — defaults
/// are never silently submitted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImprovementSelection {
    pub field_name: String,
    pub values: Vec<String>,
}

/// One summary line: the served field label and the chosen
/// option labels (or typed text) verbatim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImprovementSummaryLine {
    pub field_label: String,
    pub chosen: Vec<String>,
}

/// The mandatory pre-submit summary the student confirms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImprovementConfirmationSummary {
    pub lines: Vec<ImprovementSummaryLine>,
    pub submit_label: String,
}

/// Single-use confirmation token: one prepared summary, one
/// POST. Not `Clone`, fields private, consumed by value on
/// submit — a double-submit cannot even be expressed with the
/// same token, and a stale/second token refuses in the client.
pub struct ImprovementConfirmation {
    pub(crate) id: u64,
    pub(crate) digest: u64,
}

impl fmt::Debug for ImprovementConfirmation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ImprovementConfirmation")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

/// A prepared registration: show `summary`, and only on the
/// student's explicit confirm hand `confirmation` to submit.
pub struct PreparedImprovementExam {
    pub summary: ImprovementConfirmationSummary,
    pub confirmation: ImprovementConfirmation,
}

impl fmt::Debug for PreparedImprovementExam {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PreparedImprovementExam")
            .field("summary", &self.summary)
            .field("confirmation", &self.confirmation)
            .finish()
    }
}

/// Terminal outcome of the one POST (or of refusing it). Every
/// variant is final for that confirmation: nothing here retries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImprovementSubmitOutcome {
    /// The ERP confirmed the registration in its response.
    Registered,
    /// The ERP says the student was already registered.
    AlreadyRegistered,
    /// A fee/payment step is required. `post_sent` says whether
    /// the registration POST had already gone out when the flag
    /// tripped (response/redirect) versus refused before sending
    /// (form-shaped). Either way no payment page was opened;
    /// the student finishes on the ERP.
    PaymentRequired { flag: PaymentFlag, post_sent: bool },
    /// The ERP rejected the submission (validation/4xx wording).
    /// Re-fetching a fresh form is the student's next step —
    /// never an automatic resend of this one.
    Rejected,
    /// No request bytes left the device. The confirmation is
    /// still consumed: re-fetch, re-confirm, then submit.
    NotSent,
    /// The POST may have reached the ERP but the outcome cannot
    /// be confirmed. Never retried; check the ERP first.
    OutcomeUnknown,
}

// ---- payment-shaped detection -----------------------------------

/// Single tokens that make a field/action/label payment-shaped.
/// Matched on whole tokens (camelCase and punctuation split), so
/// "feedback" never trips "fee" and "payload" never trips "pay".
const PAYMENT_TOKENS: &[&str] = &[
    "pay",
    "pays",
    "paid",
    "payable",
    "payment",
    "payments",
    "fee",
    "fees",
    "amount",
    "price",
    "pricing",
    "charge",
    "charges",
    "upi",
    "cvv",
    "checkout",
    "gateway",
    "challan",
    "razorpay",
    "paytm",
    "phonepe",
    "billing",
    "invoice",
    "wallet",
    "refund",
    "dues",
    "transaction",
    "transactions",
    "ifsc",
    "netbanking",
    "paynow",
    "payonline",
    "onlinepayment",
    "paymentgateway",
    "examfee",
    "examfees",
    "proceedtopay",
];

/// Multi-token phrases, matched on the token stream.
const PAYMENT_PHRASES: &[&[&str]] = &[
    &["credit", "card"],
    &["debit", "card"],
    &["card", "number"],
    &["net", "banking"],
    &["bank", "account"],
    &["exam", "fee"],
    &["exam", "fees"],
];

/// Split into lowercase word tokens: camelCase boundaries
/// (`txtExamFee` → txt/exam/fee, `PAYNow` → pay/now),
/// letter/digit boundaries, and any non-alphanumeric separator.
fn tokens(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut prev: Option<char> = None;
    for ch in text.chars() {
        // Fold lookalikes to ASCII first: fullwidth or accented
        // "payment" is still payment; combining marks drop.
        let ch = match ch {
            '\u{ff01}'..='\u{ff5e}' => {
                char::from_u32(u32::from(ch) - 0xfee0).unwrap_or(ch)
            }
            '\u{0300}'..='\u{036f}' => continue,
            'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
            'À'..='Å' | 'Ā' | 'Ă' | 'Ą' => 'A',
            'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
            'È'..='Ë' | 'Ē' | 'Ĕ' | 'Ė' | 'Ę' | 'Ě' => 'E',
            'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => 'i',
            'Ì'..='Ï' | 'Ĩ' | 'Ī' | 'Ĭ' | 'Į' | 'İ' => 'I',
            'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => 'o',
            'Ò'..='Ö' | 'Ø' | 'Ō' | 'Ŏ' | 'Ő' => 'O',
            'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
            'Ù'..='Ü' | 'Ũ' | 'Ū' | 'Ŭ' | 'Ů' | 'Ű' | 'Ų' => 'U',
            'ý' | 'ÿ' => 'y',
            'Ý' => 'Y',
            'ñ' => 'n',
            'Ñ' => 'N',
            'ç' | 'ć' | 'č' => 'c',
            'Ç' | 'Ć' | 'Č' => 'C',
            other => other,
        };
        if !ch.is_ascii_alphanumeric() {
            if !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
            prev = None;
            continue;
        }
        if let Some(p) = prev {
            let boundary = (p.is_ascii_lowercase() && ch.is_ascii_uppercase())
                || (p.is_ascii_alphabetic() && ch.is_ascii_digit())
                || (p.is_ascii_digit() && ch.is_ascii_alphabetic())
                || (p.is_ascii_uppercase()
                    && ch.is_ascii_lowercase()
                    && current.chars().count() > 1);
            if boundary {
                // `PAYNow`: the acronym run ends one char back.
                if p.is_ascii_uppercase() && ch.is_ascii_lowercase() {
                    let last = current.pop().unwrap_or_default();
                    if !current.is_empty() {
                        out.push(std::mem::take(&mut current));
                    }
                    current.push(last);
                } else if !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                }
            }
        }
        current.push(ch.to_ascii_lowercase());
        prev = Some(ch);
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// The payment signal in `text`, if any: the matched token or
/// phrase. A printed currency amount (`₹500`, `Rs. 500`,
/// `500 INR`) is payment-shaped even with no fee/pay word.
pub fn payment_signal(text: &str) -> Option<String> {
    if text.contains('₹') {
        return Some("₹".to_string());
    }
    let toks = tokens(text);
    for phrase in PAYMENT_PHRASES {
        if toks.windows(phrase.len()).any(|window| {
            window
                .iter()
                .map(String::as_str)
                .eq(phrase.iter().copied())
        }) {
            return Some(phrase.join(" "));
        }
    }
    for (i, tok) in toks.iter().enumerate() {
        if PAYMENT_TOKENS.contains(&tok.as_str()) {
            return Some(tok.clone());
        }
        // Currency amount: rs/inr beside a number.
        if matches!(tok.as_str(), "rs" | "inr") {
            let numeric = |t: Option<&String>| {
                t.is_some_and(|t| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit()))
            };
            if numeric(toks.get(i + 1)) || (i > 0 && numeric(toks.get(i - 1))) {
                return Some(format!("{tok} amount"));
            }
        }
    }
    None
}

/// True when `text` (a URL, label, field name, …) is
/// payment-shaped. Fail-closed by design: a false flag sends
/// the student to the ERP; a missed one would open a payment
/// step in the app, which must never happen.
pub fn is_payment_shaped(text: &str) -> bool {
    payment_signal(text).is_some()
}

// ---- form discovery ----------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum InternalKind {
    Hidden,
    CheckboxGroup,
    RadioGroup,
    Select {
        multiple: bool,
    },
    Text {
        input_type: String,
        placeholder: Option<String>,
        max_length: Option<usize>,
    },
    /// Readonly text: served value is submitted as-is, shown in
    /// the summary, never edited.
    Fixed,
}

#[derive(Clone)]
pub(crate) struct InternalField {
    pub name: String,
    pub label: String,
    pub kind: InternalKind,
    pub required: bool,
    pub options: Vec<ImprovementOption>,
    /// Hidden/fixed/text default value, verbatim as served.
    pub value: Option<String>,
}

impl fmt::Debug for InternalField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // `value` can be a hidden session token: never in Debug.
        f.debug_struct("InternalField")
            .field("name", &self.name)
            .field("label", &self.label)
            .field("kind", &self.kind)
            .field("required", &self.required)
            .field("options", &self.options.len())
            .finish_non_exhaustive()
    }
}

/// The discovered form, client-internal: action URL and hidden
/// values are session-scoped, never persisted or logged.
#[derive(Clone)]
pub(crate) struct InternalForm {
    pub action: String,
    pub page_url: String,
    pub fields: Vec<InternalField>,
    pub submit: Option<(String, String)>,
    pub submit_label: String,
    pub fingerprint: u64,
}

impl fmt::Debug for InternalForm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InternalForm")
            .field(
                "field_names",
                &self
                    .fields
                    .iter()
                    .map(|f| f.name.as_str())
                    .collect::<Vec<_>>(),
            )
            .field("submit_label", &self.submit_label)
            .finish_non_exhaustive()
    }
}

impl InternalForm {
    pub fn view(&self) -> ImprovementExamFormView {
        ImprovementExamFormView {
            fields: self
                .fields
                .iter()
                .filter_map(|field| {
                    let kind = match &field.kind {
                        InternalKind::Hidden | InternalKind::Fixed => return None,
                        InternalKind::CheckboxGroup => ImprovementFieldKind::CheckboxGroup,
                        InternalKind::RadioGroup => ImprovementFieldKind::RadioGroup,
                        InternalKind::Select { multiple } => ImprovementFieldKind::Select {
                            multiple: *multiple,
                        },
                        InternalKind::Text {
                            input_type,
                            placeholder,
                            max_length,
                        } => ImprovementFieldKind::Text {
                            input_type: input_type.clone(),
                            placeholder: placeholder.clone(),
                            max_length: *max_length,
                        },
                    };
                    Some(ImprovementField {
                        name: field.name.clone(),
                        label: field.label.clone(),
                        kind,
                        required: field.required,
                        options: field.options.clone(),
                        default_value: field.value.clone(),
                    })
                })
                .collect(),
            submit_label: self.submit_label.clone(),
        }
    }
}

pub(crate) enum Discovered {
    Ready(Box<InternalForm>),
    PaymentRequired(PaymentFlag),
    AlreadyRegistered,
}

fn layout(detail: impl Into<String>) -> ErpError {
    ErpError::layout("improvement_exam_registration", detail)
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn fnv(parts: &[&str]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for byte in part.bytes().chain(std::iter::once(0xff)) {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    hash
}

/// One raw control as scanned, before grouping/labelling.
#[derive(Default, Clone)]
struct RawControl {
    tag: String, // input | select | textarea | button | anchor
    input_type: String,
    name: Option<String>,
    id: String,
    value: String,
    has_value: bool,
    label_hint: String, // aria-label / title / placeholder
    required: bool,
    disabled: bool,
    readonly: bool,
    checked: bool,
    multiple: bool,
    max_length: Option<usize>,
    options: Vec<ImprovementOption>,
    text: String, // button/anchor/textarea text
    href: String,
    wrapping_label: String,
    following_text: String,
    preceding_text: String,
    /// formaction/formmethod/formenctype on a submit control.
    form_override: bool,
}

#[derive(Default)]
struct RawForm {
    action: Option<String>,
    method: String,
    enctype: String,
    controls: Vec<RawControl>,
    text: String,
}

/// Discover the registration form from the served page. See the
/// module docs: verbatim or drift, payment-shaped ⇒ flag.
pub(crate) fn discover(
    html: &str,
    page_url: &str,
    origin: &Origin,
) -> Result<Discovered, ErpError> {
    let mut events = scan(html);
    // Browsers close unclosed elements at EOF; mirror that so an
    // unclosed select/button/label is read, not dropped.
    for name in [
        "option", "select", "textarea", "button", "a", "label", "form",
    ] {
        events.push(Event::EndTag {
            name: name.to_string(),
        });
    }
    let mut forms: Vec<RawForm> = Vec::new();
    let mut current: Option<RawForm> = None;
    let mut label_for: HashMap<String, String> = HashMap::new();
    // Open-element scratch: (kind, buffer, extra)
    let mut open_label: Option<(Option<String>, String, Vec<usize>)> = None;
    let mut open_select: Option<RawControl> = None;
    let mut open_option: Option<(Option<String>, bool, bool, String)> = None;
    let mut open_textarea: Option<RawControl> = None;
    let mut open_button: Option<RawControl> = None;
    let mut open_anchor: Option<RawControl> = None;
    let mut last_text = String::new();
    let mut awaiting_following: Option<usize> = None;
    let mut fieldset_disabled: Vec<bool> = Vec::new();
    let mut optgroup_disabled: Vec<bool> = Vec::new();

    let finish_option =
        |select: &mut Option<RawControl>,
         option: &mut Option<(Option<String>, bool, bool, String)>| {
            if let (Some(sel), Some((value, selected, disabled, text))) =
                (select.as_mut(), option.take())
            {
                let label = collapse(&text);
                sel.options.push(ImprovementOption {
                    value: value.unwrap_or_else(|| label.clone()),
                    label,
                    default_selected: selected,
                    disabled,
                });
            }
        };

    for event in &events {
        match event {
            Event::StartTag { name, .. } if name == "form" => {
                if current.is_none() {
                    current = Some(RawForm {
                        action: event.attr("action").map(str::to_string),
                        method: event
                            .attr("method")
                            .unwrap_or_default()
                            .to_ascii_lowercase(),
                        enctype: event
                            .attr("enctype")
                            .unwrap_or_default()
                            .to_ascii_lowercase(),
                        controls: Vec::new(),
                        text: String::new(),
                    });
                    last_text.clear();
                    awaiting_following = None;
                }
            }
            Event::EndTag { name } if name == "form" => {
                // Flush controls left unclosed inside the form
                // instead of dropping served fields.
                finish_option(&mut open_select, &mut open_option);
                if let Some(form) = current.as_mut() {
                    for control in [
                        open_select.take(),
                        open_textarea.take(),
                        open_button.take(),
                        open_anchor.take(),
                    ]
                    .into_iter()
                    .flatten()
                    {
                        form.controls.push(control);
                    }
                }
                if let Some(form) = current.take() {
                    forms.push(form);
                }
                awaiting_following = None;
                open_label = None;
            }
            Event::StartTag { name, .. } if name == "fieldset" => {
                fieldset_disabled.push(event.attr("disabled").is_some());
            }
            Event::EndTag { name } if name == "fieldset" => {
                fieldset_disabled.pop();
            }
            Event::StartTag { name, .. } if name == "optgroup" => {
                optgroup_disabled.push(event.attr("disabled").is_some());
            }
            Event::EndTag { name } if name == "optgroup" => {
                optgroup_disabled.pop();
            }
            Event::StartTag { name, .. } if name == "label" => {
                open_label = Some((
                    event.attr("for").map(str::to_string),
                    String::new(),
                    Vec::new(),
                ));
            }
            Event::EndTag { name } if name == "label" => {
                if let Some((for_id, text, control_idxs)) = open_label.take() {
                    let text = collapse(&text);
                    if let Some(id) = for_id.filter(|id| !id.is_empty()) {
                        label_for.entry(id).or_insert_with(|| text.clone());
                    }
                    if let Some(form) = current.as_mut() {
                        for idx in control_idxs {
                            if let Some(control) = form.controls.get_mut(idx)
                                && control.wrapping_label.is_empty()
                            {
                                control.wrapping_label = text.clone();
                            }
                        }
                    }
                }
            }
            Event::Text(text) => {
                let collapsed = collapse(text);
                if let Some((_, buffer, _)) = open_label.as_mut() {
                    buffer.push_str(text);
                    buffer.push(' ');
                }
                if let Some((_, _, _, buffer)) = open_option.as_mut() {
                    buffer.push_str(text);
                    buffer.push(' ');
                } else if let Some(area) = open_textarea.as_mut() {
                    area.text.push_str(text);
                } else if let Some(button) = open_button.as_mut() {
                    button.text.push_str(text);
                    button.text.push(' ');
                } else if let Some(anchor) = open_anchor.as_mut() {
                    anchor.text.push_str(text);
                    anchor.text.push(' ');
                }
                if let Some(form) = current.as_mut()
                    && !collapsed.is_empty()
                {
                    form.text.push_str(&collapsed);
                    form.text.push(' ');
                    if let Some(idx) = awaiting_following.take()
                        && let Some(control) = form.controls.get_mut(idx)
                        && control.following_text.is_empty()
                    {
                        control.following_text = collapsed.clone();
                    }
                    last_text = collapsed;
                }
            }
            Event::StartTag { name, .. } => {
                if current.is_none() {
                    continue;
                }
                // Any new tag ends the "text right after the
                // checkbox" window.
                if name != "br" {
                    awaiting_following = None;
                }
                let attr = |key: &str| event.attr(key).unwrap_or_default().to_string();
                let has = |key: &str| event.attr(key).is_some();
                let mut control = RawControl {
                    tag: name.clone(),
                    input_type: attr("type").to_ascii_lowercase(),
                    name: event.attr("name").map(str::to_string),
                    id: attr("id"),
                    value: attr("value"),
                    has_value: has("value"),
                    label_hint: [attr("aria-label"), attr("title"), attr("placeholder")]
                        .into_iter()
                        .find(|hint| !hint.trim().is_empty())
                        .unwrap_or_default(),
                    required: has("required"),
                    disabled: has("disabled") || fieldset_disabled.iter().any(|d| *d),
                    form_override: ["formaction", "formmethod", "formenctype"]
                        .iter()
                        .any(|attr| has(attr)),
                    readonly: has("readonly"),
                    checked: has("checked"),
                    multiple: has("multiple"),
                    max_length: event.attr("maxlength").and_then(|v| v.parse().ok()),
                    preceding_text: last_text.clone(),
                    ..RawControl::default()
                };
                match name.as_str() {
                    "input" => {
                        if control.input_type.is_empty() {
                            control.input_type = "text".to_string();
                        }
                        if let Some(form) = current.as_mut() {
                            let idx = form.controls.len();
                            let is_choice =
                                matches!(control.input_type.as_str(), "checkbox" | "radio");
                            form.controls.push(control);
                            if is_choice {
                                awaiting_following = Some(idx);
                            }
                            if let Some((_, _, idxs)) = open_label.as_mut() {
                                idxs.push(idx);
                            }
                        }
                    }
                    "select" => {
                        finish_option(&mut open_select, &mut open_option);
                        if let Some(old) = open_select.take()
                            && let Some(form) = current.as_mut()
                        {
                            form.controls.push(old);
                        }
                        open_select = Some(control);
                        if let Some((_, _, idxs)) = open_label.as_mut()
                            && let Some(form) = current.as_ref()
                        {
                            idxs.push(form.controls.len());
                        }
                    }
                    "option" => {
                        finish_option(&mut open_select, &mut open_option);
                        open_option = Some((
                            event.attr("value").map(str::to_string),
                            has("selected"),
                            has("disabled") || optgroup_disabled.iter().any(|d| *d),
                            String::new(),
                        ));
                    }
                    "textarea" => {
                        if let Some(old) = open_textarea.take()
                            && let Some(form) = current.as_mut()
                        {
                            form.controls.push(old);
                        }
                        open_textarea = Some(control);
                        if let Some((_, _, idxs)) = open_label.as_mut()
                            && let Some(form) = current.as_ref()
                        {
                            idxs.push(form.controls.len());
                        }
                    }
                    "button" => {
                        if control.input_type.is_empty() {
                            control.input_type = "submit".to_string();
                        }
                        if let Some(old) = open_button.take()
                            && let Some(form) = current.as_mut()
                        {
                            form.controls.push(old);
                        }
                        open_button = Some(control);
                    }
                    "a" => {
                        control.href = attr("href");
                        if let Some(old) = open_anchor.take()
                            && let Some(form) = current.as_mut()
                        {
                            form.controls.push(old);
                        }
                        open_anchor = Some(control);
                    }
                    _ => {}
                }
            }
            Event::EndTag { name } => {
                if current.is_none() {
                    continue;
                }
                let finished = match name.as_str() {
                    "option" => {
                        finish_option(&mut open_select, &mut open_option);
                        None
                    }
                    "select" => {
                        finish_option(&mut open_select, &mut open_option);
                        open_select.take()
                    }
                    "textarea" => open_textarea.take(),
                    "button" => open_button.take(),
                    "a" => open_anchor.take(),
                    _ => None,
                };
                if let Some(control) = finished
                    && let Some(form) = current.as_mut()
                {
                    form.controls.push(control);
                }
            }
        }
    }
    if let Some(form) = current.take() {
        forms.push(form);
    }

    // Candidate = POST form with at least one named fillable
    // field. Search/logout forms are GET or field-less and drop
    // out; more than one candidate is ambiguous, never a guess.
    let is_fillable = |c: &RawControl| {
        c.name.as_deref().is_some_and(|n| !n.is_empty())
            && !c.disabled
            && match c.tag.as_str() {
                "select" | "textarea" => true,
                "input" => !matches!(
                    c.input_type.as_str(),
                    "hidden" | "submit" | "reset" | "button" | "image"
                ),
                _ => false,
            }
    };
    let candidates: Vec<&RawForm> = forms
        .iter()
        .filter(|form| form.method == "post" && form.controls.iter().any(is_fillable))
        .collect();
    // Payment scan first, before ambiguity/multipart/already
    // handling: a payment-shaped form refuses as payment even if
    // it is also otherwise unreadable or not the only candidate.
    for candidate in &candidates {
        if let Some(flag) = payment_scan(candidate, &label_for) {
            return Ok(Discovered::PaymentRequired(flag));
        }
    }
    let form = match candidates.as_slice() {
        [only] => *only,
        [] => {
            for any_form in &forms {
                if let Some(flag) = payment_scan(any_form, &label_for) {
                    return Ok(Discovered::PaymentRequired(flag));
                }
            }
            let text = visible_text(&events).to_ascii_lowercase();
            if already_registered_wording(&text) {
                return Ok(Discovered::AlreadyRegistered);
            }
            return Err(layout(
                "no POST registration form with fillable fields was served; \
                 form capture needed before this action can run",
            ));
        }
        _ => {
            return Err(layout(format!(
                "{} candidate POST forms served; which one registers is \
                 ambiguous and needs capture, not a guess",
                candidates.len()
            )));
        }
    };
    if !form.enctype.trim().is_empty()
        && form.enctype.trim() != "application/x-www-form-urlencoded"
    {
        return Err(layout(
            "registration form enctype is not modelled; unsupported until captured",
        ));
    }

    // Action: missing = the page itself (browser rule); resolved
    // against the origin pin, off-pin is drift.
    let action = match form.action.as_deref().map(str::trim) {
        None | Some("") => origin
            .resolve(page_url, page_url)
            .ok_or_else(|| layout("registration page is off the ERP origin; refused"))?,
        Some(raw) if raw.starts_with('#') => origin
            .resolve(page_url, page_url)
            .ok_or_else(|| layout("registration page is off the ERP origin; refused"))?,
        Some(raw) => origin
            .resolve(page_url, raw)
            .ok_or_else(|| layout("registration form action leaves the ERP origin; refused"))?,
    };

    // Submit control: exactly one. Zero = JS-driven submit we
    // cannot reproduce; two = which one registers is a guess.
    let submits: Vec<&RawControl> = form
        .controls
        .iter()
        .filter(|c| {
            !c.disabled
                && ((c.tag == "input" && c.input_type == "submit")
                    || (c.tag == "button" && c.input_type == "submit"))
        })
        .collect();
    let submit_control = match submits.as_slice() {
        [only] => *only,
        [] => {
            return Err(layout(
                "registration form has no submit control; submit mechanics need capture",
            ));
        }
        _ => {
            return Err(layout(format!(
                "registration form has {} submit controls; which one registers \
                 needs capture, not a guess",
                submits.len()
            )));
        }
    };
    if submit_control.form_override {
        return Err(layout(
            "submit control overrides the form action/method; refused",
        ));
    }
    let submit_label = control_label(submit_control, &label_for)
        .filter(|label| !label.is_empty())
        .unwrap_or_else(|| "Submit".to_string());
    let submit = submit_control
        .name
        .clone()
        .filter(|name| !name.is_empty())
        .map(|name| (name, submit_control.value.clone()));

    // Build fields in served order, grouping same-name
    // checkboxes/radios into one choice field.
    let mut fields: Vec<InternalField> = Vec::new();
    for control in &form.controls {
        if control.disabled {
            continue; // browsers do not submit disabled controls
        }
        match control.tag.as_str() {
            "input" if matches!(control.input_type.as_str(), "submit" | "reset" | "button") => {}
            "button" | "a" => {}
            "input" if matches!(control.input_type.as_str(), "password" | "file" | "image") => {
                return Err(layout(format!(
                    "registration form carries a {} input; unsupported until captured",
                    control.input_type
                )));
            }
            "input" if control.input_type == "hidden" => {
                let name = named(control)?;
                if fields
                    .iter()
                    .any(|f| f.name == name && f.kind != InternalKind::Hidden)
                {
                    return Err(layout("duplicate field name served"));
                }
                fields.push(InternalField {
                    name,
                    label: String::new(),
                    kind: InternalKind::Hidden,
                    required: false,
                    options: Vec::new(),
                    value: Some(control.value.clone()),
                });
            }
            "input" if matches!(control.input_type.as_str(), "checkbox" | "radio") => {
                let name = named(control)?;
                let option = ImprovementOption {
                    value: if control.has_value {
                        control.value.clone()
                    } else {
                        "on".to_string()
                    },
                    label: option_label(control, &label_for),
                    default_selected: control.checked,
                    disabled: false,
                };
                let kind = if control.input_type == "checkbox" {
                    InternalKind::CheckboxGroup
                } else {
                    InternalKind::RadioGroup
                };
                match fields.iter_mut().find(|f| f.name == name) {
                    Some(existing) => {
                        if existing.kind != kind {
                            return Err(layout(
                                "a field mixes checkbox and radio inputs",
                            ));
                        }
                        if existing.options.iter().any(|o| o.value == option.value) {
                            return Err(layout(
                                "a field serves a duplicate option value",
                            ));
                        }
                        existing.required |= control.required;
                        existing.options.push(option);
                    }
                    None => fields.push(InternalField {
                        label: group_label(control, &label_for, &name),
                        name,
                        kind,
                        required: control.required,
                        options: vec![option],
                        value: None,
                    }),
                }
            }
            "select" => {
                let name = named(control)?;
                if fields.iter().any(|f| f.name == name) {
                    return Err(layout("duplicate field name served"));
                }
                if control.options.is_empty() {
                    return Err(layout(format!("select field {name} serves no options")));
                }
                for (idx, option) in control.options.iter().enumerate() {
                    if control.options[..idx]
                        .iter()
                        .any(|earlier| earlier.value == option.value)
                    {
                        return Err(layout("a field serves a duplicate option value"));
                    }
                }
                fields.push(InternalField {
                    label: field_label(control, &label_for, &name),
                    name,
                    kind: InternalKind::Select {
                        multiple: control.multiple,
                    },
                    required: control.required,
                    options: control.options.clone(),
                    value: None,
                });
            }
            "textarea" | "input" => {
                let name = named(control)?;
                if fields.iter().any(|f| f.name == name) {
                    return Err(layout("duplicate field name served"));
                }
                let (input_type, default) = if control.tag == "textarea" {
                    ("textarea".to_string(), collapse(&control.text))
                } else {
                    (control.input_type.clone(), control.value.clone())
                };
                let kind = if control.readonly {
                    InternalKind::Fixed
                } else {
                    InternalKind::Text {
                        input_type,
                        placeholder: (!control.label_hint.is_empty())
                            .then(|| control.label_hint.clone()),
                        max_length: control.max_length,
                    }
                };
                fields.push(InternalField {
                    label: field_label(control, &label_for, &name),
                    name,
                    kind,
                    required: control.required,
                    options: Vec::new(),
                    value: Some(default),
                });
            }
            _ => {}
        }
    }
    if !fields.iter().any(|f| {
        matches!(
            f.kind,
            InternalKind::CheckboxGroup
                | InternalKind::RadioGroup
                | InternalKind::Select { .. }
                | InternalKind::Text { .. }
        )
    }) {
        return Err(layout("registration form serves no fillable fields"));
    }

    let mut fingerprint_parts: Vec<&str> = vec![action.as_str(), submit_label.as_str()];
    if let Some((submit_name, submit_value)) = &submit {
        fingerprint_parts.push(submit_name.as_str());
        fingerprint_parts.push(submit_value.as_str());
    }
    for field in &fields {
        fingerprint_parts.push(field.name.as_str());
        fingerprint_parts.push(field.label.as_str());
        if let Some(value) = &field.value {
            fingerprint_parts.push(value.as_str());
        }
        for option in &field.options {
            fingerprint_parts.push(option.value.as_str());
            fingerprint_parts.push(option.label.as_str());
        }
    }
    Ok(Discovered::Ready(Box::new(InternalForm {
        fingerprint: fnv(&fingerprint_parts),
        page_url: origin
            .resolve(page_url, page_url)
            .unwrap_or_else(|| action.clone()),
        action,
        fields,
        submit,
        submit_label,
    })))
}

fn named(control: &RawControl) -> Result<String, ErpError> {
    control
        .name
        .clone()
        .filter(|name| !name.is_empty())
        .ok_or_else(|| layout("registration form serves an unnamed field; capture needed"))
}

fn control_label(control: &RawControl, label_for: &HashMap<String, String>) -> Option<String> {
    if !control.id.is_empty()
        && let Some(label) = label_for.get(&control.id)
        && !label.is_empty()
    {
        return Some(label.clone());
    }
    for candidate in [
        control.wrapping_label.as_str(),
        control.text.as_str(),
        control.value.as_str(),
        control.label_hint.as_str(),
    ] {
        let candidate = collapse(candidate);
        if !candidate.is_empty() {
            return Some(candidate);
        }
    }
    None
}

fn option_label(control: &RawControl, label_for: &HashMap<String, String>) -> String {
    if !control.id.is_empty()
        && let Some(label) = label_for.get(&control.id)
        && !label.is_empty()
    {
        return label.clone();
    }
    for candidate in [
        control.wrapping_label.as_str(),
        control.following_text.as_str(),
        control.label_hint.as_str(),
        control.value.as_str(),
    ] {
        let candidate = collapse(candidate);
        if !candidate.is_empty() {
            return candidate;
        }
    }
    String::new()
}

fn field_label(control: &RawControl, label_for: &HashMap<String, String>, name: &str) -> String {
    if !control.id.is_empty()
        && let Some(label) = label_for.get(&control.id)
        && !label.is_empty()
    {
        return label.clone();
    }
    for candidate in [
        control.wrapping_label.as_str(),
        control.label_hint.as_str(),
        control.preceding_text.as_str(),
    ] {
        let candidate = collapse(candidate);
        if !candidate.is_empty() {
            return candidate;
        }
    }
    name.to_string()
}

/// Group label for a checkbox/radio group: the text printed
/// before the group, else the field name. (The wrapping/following
/// text of the first option is that option's label, not the
/// group's.)
fn group_label(control: &RawControl, label_for: &HashMap<String, String>, name: &str) -> String {
    let _ = label_for;
    let preceding = collapse(&control.preceding_text);
    if preceding.is_empty() {
        name.to_string()
    } else {
        preceding
    }
}

/// Scan everything inside the candidate form for a payment
/// shape. Hidden field *names* are scanned (a `fee_amount`
/// hidden field is a fee step); hidden *values* never are
/// (session tokens can contain any substring).
fn payment_scan(form: &RawForm, label_for: &HashMap<String, String>) -> Option<PaymentFlag> {
    if let Some(action) = form.action.as_deref()
        && let Some(matched) = payment_signal(action)
    {
        return Some(PaymentFlag::new(PaymentSignal::FormAction, matched, None));
    }
    for control in &form.controls {
        if let Some(associated) = label_for.get(&control.id)
            && let Some(matched) = payment_signal(associated)
        {
            return Some(PaymentFlag::new(
                PaymentSignal::Field,
                matched,
                Some(collapse(associated)),
            ));
        }
        let is_submitish = matches!(control.input_type.as_str(), "submit" | "button" | "reset")
            || control.tag == "button"
            || control.tag == "a";
        let is_choice = matches!(control.input_type.as_str(), "checkbox" | "radio");
        // For a checkbox/radio the wrapping/following text is the
        // option's printed label, not the field's.
        let labelled: [(&str, PaymentSignal); 7] = [
            (
                control.name.as_deref().unwrap_or_default(),
                PaymentSignal::Field,
            ),
            (control.id.as_str(), PaymentSignal::Field),
            (control.label_hint.as_str(), PaymentSignal::Field),
            (
                control.wrapping_label.as_str(),
                if is_choice {
                    PaymentSignal::Option
                } else if is_submitish {
                    PaymentSignal::SubmitControl
                } else {
                    PaymentSignal::Field
                },
            ),
            (
                control.following_text.as_str(),
                if is_choice {
                    PaymentSignal::Option
                } else {
                    PaymentSignal::Field
                },
            ),
            (
                control.text.as_str(),
                if is_submitish {
                    PaymentSignal::SubmitControl
                } else {
                    PaymentSignal::Field
                },
            ),
            (
                control.href.as_str(),
                if is_submitish {
                    PaymentSignal::SubmitControl
                } else {
                    PaymentSignal::Field
                },
            ),
        ];
        for (text, signal) in labelled {
            if let Some(matched) = payment_signal(text) {
                let label = [
                    control.text.as_str(),
                    control.wrapping_label.as_str(),
                    control.following_text.as_str(),
                    control.label_hint.as_str(),
                ]
                .into_iter()
                .map(collapse)
                .find(|label| !label.is_empty());
                return Some(PaymentFlag::new(signal, matched, label));
            }
        }
        // A submit/button's served value is its printed label.
        if is_submitish && let Some(matched) = payment_signal(&control.value) {
            return Some(PaymentFlag::new(
                PaymentSignal::SubmitControl,
                matched,
                Some(collapse(&control.value)),
            ));
        }
        for option in &control.options {
            for text in [option.label.as_str(), option.value.as_str()] {
                if let Some(matched) = payment_signal(text) {
                    return Some(PaymentFlag::new(
                        PaymentSignal::Option,
                        matched,
                        Some(option.label.clone()),
                    ));
                }
            }
        }
    }
    if let Some(matched) = payment_signal(&form.text) {
        return Some(PaymentFlag::new(PaymentSignal::FormText, matched, None));
    }
    None
}

// ---- prepare: validate + summary ---------------------------------

/// Validate selections against the served form and build the
/// confirmation summary plus the exact POST pairs (served field
/// order, chosen values in served option order, hidden/fixed
/// verbatim, submit control last as a browser sends it).
/// What [`validate_and_build`] hands back: the confirmation summary
/// the student reads, the exact POST pairs in served order, and the
/// digest binding the one confirmation to those pairs.
pub(crate) type ValidatedImprovement = (ImprovementConfirmationSummary, Vec<(String, String)>, u64);

pub(crate) fn validate_and_build(
    form: &InternalForm,
    selections: &[ImprovementSelection],
) -> Result<ValidatedImprovement, ErpError> {
    let invalid = |detail: String| ErpError::InvalidArgument(detail);
    let mut seen: Vec<&str> = Vec::new();
    for selection in selections {
        if seen.contains(&selection.field_name.as_str()) {
            return Err(invalid(format!(
                "duplicate selection for field {}",
                selection.field_name
            )));
        }
        seen.push(selection.field_name.as_str());
        let known = form.fields.iter().any(|f| {
            f.name == selection.field_name
                && !matches!(f.kind, InternalKind::Hidden | InternalKind::Fixed)
        });
        if !known {
            return Err(invalid(format!(
                "selection names a field the ERP did not serve: {}",
                selection.field_name
            )));
        }
    }

    let mut pairs: Vec<(String, String)> = Vec::new();
    let mut lines: Vec<ImprovementSummaryLine> = Vec::new();
    let mut any_choice_selected = false;
    let mut has_choice_field = false;
    let mut any_checkbox_selected = false;
    let mut has_checkbox_group = false;
    for field in &form.fields {
        match &field.kind {
            InternalKind::Hidden => {
                pairs.push((field.name.clone(), field.value.clone().unwrap_or_default()));
            }
            InternalKind::Fixed => {
                let value = field.value.clone().unwrap_or_default();
                pairs.push((field.name.clone(), value.clone()));
                lines.push(ImprovementSummaryLine {
                    field_label: field.label.clone(),
                    chosen: vec![value],
                });
            }
            InternalKind::CheckboxGroup
            | InternalKind::RadioGroup
            | InternalKind::Select { .. } => {
                has_choice_field = true;
                let multiple = matches!(field.kind, InternalKind::CheckboxGroup)
                    || matches!(field.kind, InternalKind::Select { multiple: true });
                let selection = selections
                    .iter()
                    .find(|s| s.field_name == field.name)
                    .ok_or_else(|| {
                        invalid(format!(
                            "no selection given for field {} ({}); defaults are never \
                             submitted silently",
                            field.name, field.label
                        ))
                    })?;
                if !multiple && selection.values.len() > 1 {
                    return Err(invalid(format!(
                        "field {} takes one choice, {} given",
                        field.name,
                        selection.values.len()
                    )));
                }
                if field.required
                    && selection.values.iter().all(|value| value.is_empty())
                {
                    return Err(invalid(format!(
                        "field {} ({}) is required by the ERP form",
                        field.name, field.label
                    )));
                }
                if matches!(field.kind, InternalKind::Select { multiple: false })
                    && selection.values.is_empty()
                {
                    // A browser always submits a single-select's
                    // current option; omitting it would invent a
                    // payload the form never sends. Choose the
                    // placeholder/first option explicitly.
                    return Err(invalid(format!(
                        "field {} ({}) needs one served option chosen",
                        field.name, field.label
                    )));
                }
                let mut chosen_labels: Vec<String> = Vec::new();
                // Served option order, whatever order the UI sent.
                for option in &field.options {
                    if selection.values.contains(&option.value) {
                        if option.disabled {
                            return Err(invalid(format!(
                                "option {} of field {} is disabled on the ERP form",
                                option.label, field.name
                            )));
                        }
                        pairs.push((field.name.clone(), option.value.clone()));
                        chosen_labels.push(option.label.clone());
                    }
                }
                for value in &selection.values {
                    if !field.options.iter().any(|o| &o.value == value) {
                        return Err(invalid(format!(
                            "value {value} was not served as an option of field {}",
                            field.name
                        )));
                    }
                    if selection.values.iter().filter(|v| *v == value).count() > 1 {
                        return Err(invalid(format!(
                            "value {value} selected twice for field {}",
                            field.name
                        )));
                    }
                }
                let chose_real = selection.values.iter().any(|value| !value.is_empty());
                if matches!(field.kind, InternalKind::CheckboxGroup) {
                    has_checkbox_group = true;
                    if chose_real {
                        any_checkbox_selected = true;
                    }
                }
                if chose_real {
                    any_choice_selected = true;
                }
                lines.push(ImprovementSummaryLine {
                    field_label: field.label.clone(),
                    chosen: chosen_labels,
                });
            }
            InternalKind::Text { max_length, .. } => {
                let selection = selections
                    .iter()
                    .find(|s| s.field_name == field.name)
                    .ok_or_else(|| {
                        invalid(format!(
                            "no value given for field {} ({}); defaults are never \
                             submitted silently",
                            field.name, field.label
                        ))
                    })?;
                if selection.values.len() > 1 {
                    return Err(invalid(format!(
                        "field {} takes one value, {} given",
                        field.name,
                        selection.values.len()
                    )));
                }
                let value = selection.values.first().cloned().unwrap_or_default();
                if field.required && value.trim().is_empty() {
                    return Err(invalid(format!(
                        "field {} ({}) is required by the ERP form",
                        field.name, field.label
                    )));
                }
                if let Some(max) = max_length
                    && value.chars().count() > *max
                {
                    return Err(invalid(format!(
                        "field {} exceeds the served maxlength {max}",
                        field.name
                    )));
                }
                pairs.push((field.name.clone(), value.clone()));
                lines.push(ImprovementSummaryLine {
                    field_label: field.label.clone(),
                    chosen: vec![value],
                });
            }
        }
    }
    // An empty registration never submits: with a checkbox group
    // served (the subject-list shape), at least one box must be
    // ticked even if another select was filled; otherwise at
    // least one choice overall. Capture verifies whether a real
    // optional checkbox group exists (checklist).
    if (has_checkbox_group && !any_checkbox_selected) || (has_choice_field && !any_choice_selected)
    {
        return Err(invalid(
            "no subject/option selected; an empty registration is never submitted".to_string(),
        ));
    }
    if let Some((name, value)) = &form.submit {
        pairs.push((name.clone(), value.clone()));
    }
    let fingerprint = form.fingerprint.to_string();
    let digest = {
        let mut digest_parts: Vec<&str> = vec![fingerprint.as_str()];
        for (name, value) in &pairs {
            digest_parts.push(name.as_str());
            digest_parts.push(value.as_str());
        }
        fnv(&digest_parts)
    };
    Ok((
        ImprovementConfirmationSummary {
            lines,
            submit_label: form.submit_label.clone(),
        },
        pairs,
        digest,
    ))
}

// ---- response classification --------------------------------------

fn already_registered_wording(lower_text: &str) -> bool {
    [
        "already registered",
        "already applied",
        "registration already done",
        "already submitted",
    ]
    .iter()
    .any(|marker| lower_text.contains(marker))
}

pub(crate) enum ResponseClass {
    Registered,
    AlreadyRegistered,
    PaymentRequired(PaymentFlag),
    Rejected,
    Unknown,
}

/// Classify the post-submit page. Payment wording wins (a fee
/// due after a successful registration still flags and sends the
/// student to the ERP), but the portal menu's own payment labels
/// are stripped first — they sit on every page. Success needs
/// explicit wording; anything unrecognised is `Unknown`, never
/// assumed success. Markers are generic portal English until the
/// real wording is captured (capture checklist).
pub(crate) fn classify_response(html: &str) -> ResponseClass {
    // Exclude form furniture (select/option/textarea/title text):
    // a re-rendered form's "Please Select" placeholder is not a
    // rejection, and treating it as one invites a duplicate
    // resubmit of a maybe-recorded registration.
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
        kept.join(" ")
    };
    let lower = text.to_ascii_lowercase();
    let mut stripped = lower.clone();
    for menu_label in ["online payment", "payment history", "apply for exam fees"] {
        stripped = stripped.replace(menu_label, " ");
    }
    if let Some(matched) = payment_signal(&stripped) {
        return ResponseClass::PaymentRequired(PaymentFlag::new(
            PaymentSignal::Response,
            matched,
            None,
        ));
    }
    if already_registered_wording(&lower)
        && !lower.contains("not already registered")
        && !lower.contains("not already applied")
    {
        return ResponseClass::AlreadyRegistered;
    }
    if [
        "registration failed",
        "submission failed",
        "not registered",
        "not successfully",
        "unsuccessful",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
    {
        return ResponseClass::Rejected;
    }
    if [
        "successfully registered",
        "registration successful",
        "registered successfully",
        "successfully submitted",
        "submission successful",
        "application submitted",
        "registration completed",
        "successfully applied",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
    {
        return ResponseClass::Registered;
    }
    if [
        "registration failed",
        "submission failed",
        "not registered",
        "invalid selection",
        "please select",
        "error occurred",
        "unable to register",
        "registration closed",
        "not eligible",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
    {
        return ResponseClass::Rejected;
    }
    ResponseClass::Unknown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payment_lookalikes_and_placeholder_choice_refuse() {
        assert!(is_payment_shaped("Ｐａｙｍｅｎｔ"));
        assert!(is_payment_shaped("pàymént"));
        // Required select answered with the empty placeholder is
        // not a registration.
        let form = InternalForm {
            action: "https://mitaoe.mastersofterp.in/enc".to_string(),
            page_url: "https://mitaoe.mastersofterp.in/enc".to_string(),
            fields: vec![InternalField {
                name: "subject".to_string(),
                label: "Subject".to_string(),
                kind: InternalKind::Select { multiple: false },
                required: true,
                options: vec![
                    ImprovementOption {
                        value: String::new(),
                        label: "Please Select".to_string(),
                        default_selected: true,
                        disabled: false,
                    },
                    ImprovementOption {
                        value: "S1".to_string(),
                        label: "Subject One".to_string(),
                        default_selected: false,
                        disabled: false,
                    },
                ],
                value: None,
            }],
            submit: None,
            submit_label: "Register".to_string(),
            fingerprint: 1,
        };
        let placeholder = [ImprovementSelection {
            field_name: "subject".to_string(),
            values: vec![String::new()],
        }];
        assert!(validate_and_build(&form, &placeholder).is_err());
        // A re-rendered form's placeholder option is not a rejection.
        assert!(matches!(
            classify_response(
                "<form><select><option>Please Select</option></select></form>"
            ),
            ResponseClass::Unknown
        ));
    }

    #[test]
    fn payment_tokens_match_whole_words_only() {
        for text in [
            "Pay Now",
            "txtExamFee",
            "btnPAYNow",
            "fee_amount",
            "Online Payment",
            "Amount Payable",
            "₹500",
            "Rs. 500",
            "500 INR",
            "credit card number",
            "UPI ID",
            "checkout",
            "/enc/pay-fee",
            "paynow",
            "examfee",
        ] {
            assert!(is_payment_shaped(text), "{text}");
        }
        for text in [
            "Feedback Submission",
            "payload",
            "Subject Selection",
            "Data Structures",
            "Improvement Exam Registration",
            "Semester 5",
            "Select subjects",
            "card", // admit-card shaped, not payment alone
            "bank", // alone, not bank account
        ] {
            assert!(!is_payment_shaped(text), "{text}");
        }
    }
}
