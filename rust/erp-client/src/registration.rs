//! Elective + course registration write seam — the strictest gate
//! in the app (Kunal, 22 Dec 2026: registration submit asli ho,
//! payment kabhi nahi, asli submit test me nahi — mock only).
//!
//! What is actually known (docs/REAL-STRUCTURE-ANALYSIS-22DEC.md):
//! the menu items `Student Elective Registration` and
//! `Student Course Registration` exist under
//! `Academic > Student Related`; the read-only `Course Registered`
//! tab showed 13 rows, all `Registered` / `Regular`; the exam
//! registration page showed already-registered courses as checked
//! **disabled** checkboxes. The registration *form* mechanics —
//! fields, options, window, confirmation wording, success wording
//! — were NOT captured. A wrong registration is academic damage,
//! so this module assumes nothing about them:
//!
//! - **Served form verbatim.** [`discover_registration_form`]
//!   reads the one POST form exactly as served: action (origin
//!   pinned), hidden fields, every selectable option with its
//!   verbatim label/value/disabled/checked state, the submit
//!   control. No field name, option or rule is hardcoded. Anything
//!   unreadable or ambiguous — zero or several candidate forms, a
//!   GET form, an unnamed or unlabelled option, a free-text /
//!   password / file control, a JS `onsubmit`, several submit
//!   buttons, a payment signal anywhere — is a typed refusal,
//!   never a guess. Payment is refused by type, again, here.
//! - **Already registered ⇒ no submit offered.** When every
//!   option is disabled and at least one is checked (the shape
//!   the exam page showed), the form state is
//!   [`RegistrationState::AlreadyRegistered`] and
//!   [`RegistrationForm::can_offer_submit`] is false; preparing a
//!   confirmation refuses. All-disabled-none-checked is
//!   [`RegistrationState::Closed`] (window not open), same rule.
//! - **Confirmation summary is mandatory.** There is no path
//!   from selection to POST except
//!   [`RegistrationAttempt::prepare`] (builds the verbatim
//!   [`RegistrationConfirmationSummary`] the student must see: selected
//!   options, already-registered options that this submit cannot
//!   change, initially-selected options being dropped, hidden
//!   field names) → [`RegistrationAttempt::confirm`] with the
//!   fingerprint of the summary actually displayed → one
//!   [`SubmitPermit`].
//! - **One confirmation = one POST.** The permit is consumed by
//!   value, is not `Clone`, and is bound to the exact payload
//!   fingerprint; a re-fetched/changed form invalidates it and
//!   forces a fresh summary + confirmation. The request is
//!   `retry: false`; the transport contract is one send.
//! - **Unknown outcome ⇒ never retry, loud warning.** A
//!   sent-but-unanswered POST, a redirect we refuse to follow
//!   (it could lead to a payment page), a session-expiry bounce,
//!   or a response whose wording is not a captured success
//!   marker all end terminal with [`UNKNOWN_OUTCOME_WARNING`]:
//!   do not submit again, check `Course Registered` in the ERP.
//!   There is deliberately **no retry method** in this API. The
//!   only non-terminal outcome is provably-never-sent, and even
//!   that consumes the permit: re-confirmation is mandatory.
//! - **Success is never claimed from hope.** Until the real
//!   success wording is captured (docs/REGISTRATION-WRITE-CAPTURE.md),
//!   [`SuccessMarkers`] is empty and every answered POST is
//!   [`RegistrationOutcome::UnverifiedResponse`] with the loud
//!   warning. Markers may only be filled from captured wording.
//!
//! Nothing here logs; the action URL and hidden values never
//! appear in `Debug` or errors. This module never navigates,
//! never pays, and is exercised in tests only against the
//! scripted mock transport — a real submit is the student's own
//! confirmed tap in the app, never a test.

use std::collections::{HashMap, HashSet};
use std::fmt;

use erp_proto::http::{MAX_RESPONSE_BODY_BYTES, Request};

use crate::html::{Event, normalise_label, scan, visible_text};
use crate::login::page_has_login_form;
use crate::transport::{Transport, TransportErrorKind};
use crate::url::Origin;

/// The warning shown, verbatim and unmissable, whenever a
/// registration POST may have been recorded but cannot be
/// confirmed. The UI must render it as a blocking state, not a
/// toast, and must not offer a retry next to it.
pub const UNKNOWN_OUTCOME_WARNING: &str = "STOP — do not submit again. \
    Your registration may already be recorded in the ERP, and submitting \
    again could register the wrong courses. Open Course Registered in \
    the ERP (or ask your department) and check what is recorded before \
    doing anything else.";

/// Which registration write path. The two menu items are the only
/// ones this seam will ever drive; exam registration is read-only
/// display (already-registered state) and improvement/scholarship
/// registration are out of scope until separately ordered+captured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistrationKind {
    Elective,
    Course,
}

impl RegistrationKind {
    /// The exact served menu label (real structure, 22 Dec 2026).
    pub fn menu_label(self) -> &'static str {
        match self {
            Self::Elective => "Student Elective Registration",
            Self::Course => "Student Course Registration",
        }
    }

    /// Full real menu path for label navigation. Never a heading
    /// (a section click jumps to Online Payment) and never a
    /// payment label.
    pub fn menu_path(self) -> (&'static str, &'static str, &'static str) {
        ("Academic", "Student Related", self.menu_label())
    }
}

/// Whether the served form may offer a submit at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistrationState {
    /// At least one enabled option: selection + confirmation may
    /// be offered (still behind the full gate).
    Open,
    /// Every option disabled, at least one checked: already
    /// registered. Submit is never offered in this state.
    AlreadyRegistered,
    /// Every option disabled, none checked: window closed / not
    /// open yet. Submit is never offered in this state.
    Closed,
}

/// How one option is chosen, as served.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ControlKind {
    #[default]
    Checkbox,
    Radio,
    Select,
}

/// One selectable option exactly as served. `label` is the
/// verbatim visible text the student reads (associated `<label>`,
/// `aria-label`, `<option>` text, or the enclosing table row's
/// cells joined with ` | ` — the exam page's checkbox-first-cell
/// shape); `value` is the verbatim submitted value. Neither is
/// renamed, translated or judged by the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistrationOption {
    /// Identity within this form instance (document order).
    pub id: usize,
    pub field_name: String,
    pub value: String,
    pub label: String,
    pub control: ControlKind,
    pub disabled: bool,
    /// Checked/selected as served, before the student touches it.
    pub initially_selected: bool,
}

/// Document-order payload slot, so the POST body is the browser's
/// body: hidden fields, chosen options and the submit control in
/// the order the form served them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PayloadSlot {
    Hidden(usize),
    Option(usize),
    Submit,
}

/// The registration form as served. In-memory only: the action
/// URL is session-scoped and hidden values are tokens; `Debug`
/// shows neither.
#[derive(Clone, PartialEq, Eq)]
pub struct RegistrationForm {
    pub kind: RegistrationKind,
    pub state: RegistrationState,
    /// Absolute, on-pin form action URL.
    pub action: String,
    /// Hidden fields exactly as served (tokens included).
    pub hidden_fields: Vec<(String, String)>,
    pub options: Vec<RegistrationOption>,
    /// The single named submit control, when the form has one.
    pub submit_field: Option<(String, String)>,
    /// A disabled-state header select-all checkbox was present
    /// (the exam page's `All` column shape). It is never an
    /// option and never submitted; captured behaviour must
    /// confirm what it does in the portal before any UI mimics it.
    pub has_header_select_all: bool,
    /// A submit control was served (named or not). Zero means a
    /// JS-driven submit this seam cannot reproduce: discovery
    /// still succeeds so already-registered/closed state can be
    /// shown, but preparing a confirmation refuses.
    pub has_submit_control: bool,
    payload_order: Vec<PayloadSlot>,
}

impl fmt::Debug for RegistrationForm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RegistrationForm")
            .field("kind", &self.kind)
            .field("state", &self.state)
            .field(
                "hidden_field_names",
                &self
                    .hidden_fields
                    .iter()
                    .map(|(name, _)| name.as_str())
                    .collect::<Vec<_>>(),
            )
            .field("options", &self.options)
            .field("has_header_select_all", &self.has_header_select_all)
            .finish_non_exhaustive()
    }
}

impl RegistrationForm {
    /// The one question the UI asks before rendering any submit
    /// affordance. Already-registered and closed forms never
    /// offer submit — not disabled-but-visible, not offered.
    pub fn can_offer_submit(&self) -> bool {
        self.state == RegistrationState::Open
    }

    /// Options already recorded by the ERP (disabled + checked):
    /// shown in the summary as unchangeable by this submit.
    /// Disabled controls are not submitted by browsers, so they
    /// never enter the payload either.
    pub fn already_registered_options(&self) -> Vec<&RegistrationOption> {
        self.options
            .iter()
            .filter(|o| o.disabled && o.initially_selected)
            .collect()
    }
}

/// Why discovery, selection, confirmation or submit refused.
/// Every variant means **nothing was sent**. No variant echoes a
/// URL, token or page text wholesale.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RegistrationRefusal {
    #[error("no registration form on the served page; nothing was sent")]
    NoForm,
    #[error("{0} candidate forms on the served page; refusing to guess which registers")]
    AmbiguousForm(usize),
    #[error("registration form does not submit by POST; refusing")]
    NotPost,
    #[error("registration form action is off the ERP origin pin; refusing")]
    OffPinAction,
    #[error("registration form carries a payment signal; payment is never done in this app")]
    PaymentRefused,
    #[error("registration form has a {0} control the seam does not understand; refusing to guess")]
    UnrecognisedControl(&'static str),
    #[error("registration form is script-driven ({0}); mechanics not captured, refusing")]
    ScriptDriven(&'static str),
    #[error("a selectable option has no field name; it cannot be submitted verbatim")]
    UnnamedOption,
    #[error("a selectable option has no visible label; the student cannot confirm what it is")]
    UnlabelledOption,
    #[error("duplicate option identity in the served form; refusing to guess")]
    DuplicateOption,
    #[error("{0} submit controls in the served form; refusing to guess which registers")]
    AmbiguousSubmit(usize),
    #[error("already registered: every option is disabled and recorded; submit is not offered")]
    AlreadyRegistered,
    #[error("registration is not open: every option is disabled; submit is not offered")]
    Closed,
    #[error("selection is empty; there is nothing to confirm")]
    EmptySelection,
    #[error("selection names an option that is not in the served form")]
    UnknownOption,
    #[error("selection includes a disabled option; disabled options cannot be chosen or changed")]
    DisabledOptionSelected,
    #[error("selection picks two values of one radio group; a browser could not send that")]
    RadioConflict,
    #[error(
        "selection picks nothing from a served select; a browser would send its current option, so the choice must be explicit"
    )]
    SelectChoiceRequired,
    #[error("confirmation does not match the summary that was displayed; re-confirm")]
    ConfirmationMismatch,
    #[error("this attempt was already confirmed; one confirmation is one submit")]
    AlreadyConfirmed,
    #[error(
        "this attempt is finished; a new registration needs a fresh form, summary and confirmation"
    )]
    AttemptFinished,
    #[error(
        "the form changed after confirmation; the permit is void, re-confirm on a fresh summary"
    )]
    FormChangedAfterConfirmation,
    #[error("submitting is turned off in MITAOE Mate for now; nothing was submitted")]
    SubmitDisabled,
}

/// Payment words that must never appear in a form this seam
/// drives. The menu layer already refuses payment labels; this is
/// the form-level second line, because a registration page that
/// routes into payment is a page the app must not submit.
const PAYMENT_SIGNALS: &[&str] = &[
    "payment", "pay now", "paynow", "pay-now", "checkout", "razorpay", "paytm", "billdesk",
    "ccavenue",
];

fn has_payment_signal(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    PAYMENT_SIGNALS.iter().any(|signal| lower.contains(signal))
        || crate::improvement_exam::payment_signal(text).is_some()
}

#[derive(Default)]
struct RawOption {
    field_name: Option<String>,
    value: String,
    label: Option<String>,
    control: ControlKind,
    disabled: bool,
    initially_selected: bool,
    element_id: Option<String>,
    row_index: Option<usize>,
}

#[derive(Default)]
struct RawForm {
    action: Option<String>,
    method: Option<String>,
    identity_text: String,
    script_driven: Option<&'static str>,
    hidden: Vec<(String, String)>,
    options: Vec<RawOption>,
    submits: Vec<Option<(String, String)>>,
    unrecognised: Option<&'static str>,
    has_header_select_all: bool,
    payload_order: Vec<PayloadSlot>,
}

fn push_select_option(
    form: &mut RawForm,
    sel_name: Option<String>,
    sel_disabled: bool,
    sel_id: Option<String>,
    opt: (Option<String>, bool, bool, String),
    open_row: &Option<Vec<String>>,
    row_count: usize,
) {
    let (value, disabled, selected, text) = opt;
    let label = collapse(&text);
    // A placeholder option (explicit empty value) is the
    // "choose…" prompt, not a registrable choice; it is never
    // offered. An option with no value attribute submits its
    // label text in a browser, so that one is verbatim.
    if value.as_deref() == Some("") {
        return;
    }
    if value.is_none() && label.is_empty() {
        return;
    }
    let id = form.options.len();
    form.options.push(RawOption {
        field_name: sel_name,
        value: value.unwrap_or_else(|| label.clone()),
        label: (!label.is_empty()).then_some(label),
        control: ControlKind::Select,
        disabled: disabled || sel_disabled,
        initially_selected: selected,
        element_id: sel_id,
        row_index: open_row.as_ref().map(|_| row_count),
    });
    form.payload_order.push(PayloadSlot::Option(id));
}

/// Read the registration form from a served page, verbatim.
///
/// `page_url` is where the page came from (the menu-label
/// navigation result); `kind` is which menu item led here. The
/// page must contain exactly one form carrying selectable
/// controls; that form must POST on-pin, carry no payment signal,
/// no script hook, no control this seam does not understand, and
/// every option must be named and visibly labelled. Anything
/// else is drift and refuses — capture first
/// (docs/REGISTRATION-WRITE-CAPTURE.md), then widen deliberately.
pub fn discover_registration_form(
    html: &str,
    page_url: &str,
    origin: &Origin,
    kind: RegistrationKind,
) -> Result<RegistrationForm, RegistrationRefusal> {
    let mut events = scan(html);
    // Browsers close unclosed option/select/form at EOF.
    for name in ["option", "select", "label", "form"] {
        events.push(Event::EndTag {
            name: name.to_string(),
        });
    }
    // A "Pay Now" affordance anywhere on the page refuses the
    // whole page. (The word "payment" alone does not: the served
    // menu itself lists Online Payment / Payment History, which
    // the menu layer already refuses to navigate.)
    if visible_text(&events)
        .to_ascii_lowercase()
        .contains("pay now")
    {
        return Err(RegistrationRefusal::PaymentRefused);
    }

    let mut forms: Vec<RawForm> = Vec::new();
    let mut current: Option<RawForm> = None;
    // label-for text, page-wide: id -> verbatim label.
    let mut labels_for: Vec<(String, String)> = Vec::new();
    let mut open_label: Option<(Option<String>, String, Vec<usize>)> = None;
    // Table-row context for checkbox-first-cell rows.
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut open_row: Option<Vec<String>> = None;
    let mut open_cell: Option<String> = None;
    let mut in_header_cell = false;
    // Select/option context.
    let mut open_select: Option<(Option<String>, bool, Option<String>)> = None;
    let mut open_option: Option<(Option<String>, bool, bool, String)> = None;
    // Disabled fieldset/optgroup stacks: controls inside them are
    // not submitted/choosable in a browser.
    let mut fieldset_disabled: Vec<bool> = Vec::new();
    let mut optgroup_disabled: Vec<bool> = Vec::new();

    let finish_row = |rows: &mut Vec<Vec<String>>, open_row: &mut Option<Vec<String>>| {
        if let Some(cells) = open_row.take() {
            rows.push(cells);
        }
    };

    for event in &events {
        match event {
            Event::StartTag { name, .. } if name == "form" => {
                if current.is_some() {
                    // Browsers ignore a nested <form> start tag;
                    // its controls belong to the outer form.
                    continue;
                }
                let mut form = RawForm {
                    action: event.attr("action").map(str::to_string),
                    method: event.attr("method").map(str::to_string),
                    identity_text: format!(
                        "{} {} {} {}",
                        event.attr("id").unwrap_or_default(),
                        event.attr("name").unwrap_or_default(),
                        event.attr("class").unwrap_or_default(),
                        event.attr("action").unwrap_or_default()
                    ),
                    ..RawForm::default()
                };
                if event.attr("onsubmit").is_some() {
                    form.script_driven = Some("onsubmit handler");
                }
                if event
                    .attr("enctype")
                    .is_some_and(|e| !e.eq_ignore_ascii_case("application/x-www-form-urlencoded"))
                {
                    form.unrecognised = Some("non-urlencoded enctype");
                }
                current = Some(form);
            }
            Event::EndTag { name } if name == "form" => {
                if let (Some(form), Some((sel_name, sel_disabled, sel_id)), Some(opt)) =
                    (current.as_mut(), open_select.clone(), open_option.take())
                {
                    push_select_option(
                        form,
                        sel_name,
                        sel_disabled,
                        sel_id,
                        opt,
                        &open_row,
                        rows.len(),
                    );
                }
                open_select = None;
                open_label = None;
                in_header_cell = false;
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
                if let Some((for_id, text, wrapped)) = open_label.take() {
                    let label = collapse(&text);
                    if !label.is_empty() {
                        // Wrapping label: its text usually follows
                        // the input, so assign it on close.
                        if let Some(form) = current.as_mut() {
                            for id in wrapped {
                                if let Some(option) = form.options.get_mut(id)
                                    && option.label.is_none()
                                {
                                    option.label = Some(label.clone());
                                }
                            }
                        }
                        if let Some(id) = for_id {
                            labels_for.push((id, label));
                        }
                    }
                }
            }
            Event::StartTag { name, .. } if name == "tr" => {
                finish_row(&mut rows, &mut open_row);
                open_row = Some(Vec::new());
            }
            Event::EndTag { name } if name == "tr" => {
                if let (Some(row), Some(cell)) = (open_row.as_mut(), open_cell.take()) {
                    let cell = collapse(&cell);
                    if !cell.is_empty() {
                        row.push(cell);
                    }
                }
                finish_row(&mut rows, &mut open_row);
                in_header_cell = false;
            }
            Event::StartTag { name, .. } if name == "td" || name == "th" => {
                if let (Some(row), Some(cell)) = (open_row.as_mut(), open_cell.take()) {
                    let cell = collapse(&cell);
                    if !cell.is_empty() {
                        row.push(cell);
                    }
                }
                open_cell = Some(String::new());
                in_header_cell = name == "th";
            }
            Event::EndTag { name } if name == "td" || name == "th" => {
                if let (Some(row), Some(cell)) = (open_row.as_mut(), open_cell.take()) {
                    let cell = collapse(&cell);
                    if !cell.is_empty() {
                        row.push(cell);
                    }
                }
                in_header_cell = false;
            }
            Event::StartTag { name, .. } if name == "select" => {
                if let Some(form) = current.as_mut() {
                    if event.attr("onchange").is_some() {
                        form.script_driven = Some("select onchange handler");
                    }
                    // Nested <select> closes the open one.
                    if let (Some((sel_name, sel_disabled, sel_id)), Some(opt)) =
                        (open_select.clone(), open_option.take())
                    {
                        push_select_option(
                            form,
                            sel_name,
                            sel_disabled,
                            sel_id,
                            opt,
                            &open_row,
                            rows.len(),
                        );
                    }
                    open_select = Some((
                        event.attr("name").map(str::to_string),
                        event.attr("disabled").is_some() || fieldset_disabled.iter().any(|d| *d),
                        event.attr("id").map(str::to_string),
                    ));
                }
            }
            Event::EndTag { name } if name == "select" => {
                if let (Some(form), Some((sel_name, sel_disabled, sel_id)), Some(opt)) =
                    (current.as_mut(), open_select.clone(), open_option.take())
                {
                    push_select_option(
                        form,
                        sel_name,
                        sel_disabled,
                        sel_id,
                        opt,
                        &open_row,
                        rows.len(),
                    );
                }
                open_select = None;
            }
            Event::StartTag { name, .. } if name == "option" => {
                if open_select.is_some() {
                    // An unclosed previous <option> ends here in a
                    // browser; finish it instead of dropping it.
                    if let (Some(form), Some((sel_name, sel_disabled, sel_id)), Some(opt)) =
                        (current.as_mut(), open_select.clone(), open_option.take())
                    {
                        push_select_option(
                            form,
                            sel_name,
                            sel_disabled,
                            sel_id,
                            opt,
                            &open_row,
                            rows.len(),
                        );
                    }
                    open_option = Some((
                        event.attr("value").map(str::to_string),
                        event.attr("disabled").is_some() || optgroup_disabled.iter().any(|d| *d),
                        event.attr("selected").is_some(),
                        String::new(),
                    ));
                }
            }
            Event::EndTag { name } if name == "option" => {
                if let (Some(form), Some((sel_name, sel_disabled, sel_id)), Some(opt)) =
                    (current.as_mut(), open_select.clone(), open_option.take())
                {
                    push_select_option(
                        form,
                        sel_name,
                        sel_disabled,
                        sel_id,
                        opt,
                        &open_row,
                        rows.len(),
                    );
                }
            }
            Event::StartTag { name, .. } if name == "input" => {
                if let Some(form) = current.as_mut() {
                    let input_type = event.attr("type").unwrap_or("text").to_ascii_lowercase();
                    if event.attr("onclick").is_some() && input_type != "reset" {
                        form.script_driven = Some("input onclick handler");
                    }
                    let control_disabled =
                        event.attr("disabled").is_some() || fieldset_disabled.iter().any(|d| *d);
                    if matches!(input_type.as_str(), "submit" | "image")
                        && ["formaction", "formmethod", "formenctype"]
                            .iter()
                            .any(|attr| event.attr(attr).is_some())
                    {
                        form.unrecognised = Some("submit formaction override");
                    }
                    match input_type.as_str() {
                        "hidden" => {
                            if !control_disabled
                                && let Some(field) = event.attr("name").filter(|n| !n.is_empty())
                            {
                                let idx = form.hidden.len();
                                form.hidden.push((
                                    field.to_string(),
                                    event.attr("value").unwrap_or_default().to_string(),
                                ));
                                form.payload_order.push(PayloadSlot::Hidden(idx));
                            }
                        }
                        "checkbox" | "radio" => {
                            if in_header_cell {
                                // The `All` header checkbox: never
                                // an option, never submitted.
                                form.has_header_select_all = true;
                            } else {
                                let id = form.options.len();
                                form.options.push(RawOption {
                                    field_name: event.attr("name").map(str::to_string),
                                    // HTML default checkbox value.
                                    value: event.attr("value").unwrap_or("on").to_string(),
                                    label: event
                                        .attr("aria-label")
                                        .map(collapse)
                                        .filter(|l| !l.is_empty())
                                        .or_else(|| {
                                            open_label
                                                .as_ref()
                                                .map(|(_, text, _)| collapse(text))
                                                .filter(|l| !l.is_empty())
                                        }),
                                    control: if input_type == "radio" {
                                        ControlKind::Radio
                                    } else {
                                        ControlKind::Checkbox
                                    },
                                    disabled: control_disabled,
                                    initially_selected: event.attr("checked").is_some(),
                                    element_id: event.attr("id").map(str::to_string),
                                    row_index: open_row.as_ref().map(|_| rows.len()),
                                });
                                form.payload_order.push(PayloadSlot::Option(id));
                                if let Some((_, _, wrapped)) = open_label.as_mut() {
                                    wrapped.push(id);
                                }
                            }
                        }
                        "submit" | "image" if control_disabled => {}
                        "submit" | "image" => {
                            let label = event
                                .attr("value")
                                .or_else(|| event.attr("alt"))
                                .unwrap_or_default()
                                .to_string();
                            if has_payment_signal(&label) {
                                form.identity_text.push_str(" payment");
                            }
                            form.submits
                                .push(event.attr("name").map(|n| (n.to_string(), label)));
                            form.payload_order.push(PayloadSlot::Submit);
                        }
                        "reset" | "button" => {}
                        "password" => form.unrecognised = Some("password"),
                        "file" => form.unrecognised = Some("file upload"),
                        _ => form.unrecognised = Some("free-text"),
                    }
                }
            }
            Event::StartTag { name, .. } if name == "button" => {
                if let Some(form) = current.as_mut() {
                    if event.attr("onclick").is_some() {
                        form.script_driven = Some("button onclick handler");
                    }
                    if event.attr("value").is_some_and(has_payment_signal) {
                        form.identity_text.push_str(" payment");
                    }
                    if ["formaction", "formmethod", "formenctype"]
                        .iter()
                        .any(|attr| event.attr(attr).is_some())
                    {
                        form.unrecognised = Some("submit formaction override");
                    }
                    let button_type = event.attr("type").unwrap_or("submit").to_ascii_lowercase();
                    if button_type == "submit"
                        && event.attr("disabled").is_none()
                        && !fieldset_disabled.iter().any(|d| *d)
                    {
                        form.submits.push(event.attr("name").map(|n| {
                            (
                                n.to_string(),
                                event.attr("value").unwrap_or_default().to_string(),
                            )
                        }));
                        form.payload_order.push(PayloadSlot::Submit);
                    }
                }
            }
            Event::StartTag { name, .. } if name == "textarea" => {
                if let Some(form) = current.as_mut() {
                    form.unrecognised = Some("free-text");
                }
            }
            Event::Text(text) => {
                if let Some((_, label_text, _)) = open_label.as_mut() {
                    label_text.push_str(text);
                    label_text.push(' ');
                }
                if let Some(cell) = open_cell.as_mut() {
                    cell.push_str(text);
                    cell.push(' ');
                }
                if let Some((_, _, _, option_text)) = open_option.as_mut() {
                    option_text.push_str(text);
                    option_text.push(' ');
                }
            }
            _ => {}
        }
    }
    if let Some(form) = current.take() {
        forms.push(form);
    }
    finish_row(&mut rows, &mut open_row);

    // Exactly one form may carry selectable controls. A page with
    // none is closed/drift; a page with several is ambiguous —
    // registering through the wrong one is academic damage.
    let mut candidates: Vec<RawForm> = forms
        .into_iter()
        .filter(|f| !f.options.is_empty())
        .collect();
    if candidates.is_empty() {
        return Err(RegistrationRefusal::NoForm);
    }
    if candidates.len() > 1 {
        return Err(RegistrationRefusal::AmbiguousForm(candidates.len()));
    }
    let raw = candidates.remove(0);

    if has_payment_signal(&raw.identity_text) {
        return Err(RegistrationRefusal::PaymentRefused);
    }
    if let Some(what) = raw.script_driven {
        return Err(RegistrationRefusal::ScriptDriven(what));
    }
    if let Some(what) = raw.unrecognised {
        return Err(RegistrationRefusal::UnrecognisedControl(what));
    }
    // Missing method means GET in HTML: a registration in a URL
    // (logs, history) is refused, never adapted.
    if !raw
        .method
        .as_deref()
        .is_some_and(|m| m.eq_ignore_ascii_case("post"))
    {
        return Err(RegistrationRefusal::NotPost);
    }
    if raw.submits.len() > 1 {
        return Err(RegistrationRefusal::AmbiguousSubmit(raw.submits.len()));
    }
    let has_submit_control = raw.submits.len() == 1;
    let action = match raw.action.as_deref().map(str::trim) {
        None | Some("") => origin
            .resolve(page_url, page_url)
            .ok_or(RegistrationRefusal::OffPinAction)?,
        Some(action) if action.starts_with('#') => origin
            .resolve(page_url, page_url)
            .ok_or(RegistrationRefusal::OffPinAction)?,
        Some(action) => origin
            .resolve(page_url, action)
            .ok_or(RegistrationRefusal::OffPinAction)?,
    };
    if has_payment_signal(&action) {
        return Err(RegistrationRefusal::PaymentRefused);
    }

    let mut labels_map: HashMap<&str, &str> = HashMap::new();
    for (id, label) in &labels_for {
        labels_map.entry(id.as_str()).or_insert(label.as_str());
    }
    let mut seen_options: HashSet<(String, String)> = HashSet::new();
    let mut options: Vec<RegistrationOption> = Vec::with_capacity(raw.options.len());
    for (id, option) in raw.options.into_iter().enumerate() {
        let field_name = option
            .field_name
            .filter(|n| !n.trim().is_empty())
            .ok_or(RegistrationRefusal::UnnamedOption)?;
        let label = option
            .label
            .or_else(|| {
                option.element_id.as_ref().and_then(|element_id| {
                    labels_map
                        .get(element_id.as_str())
                        .map(|label| label.to_string())
                })
            })
            .or_else(|| {
                option.row_index.and_then(|row| {
                    rows.get(row)
                        .filter(|cells| !cells.is_empty())
                        .map(|cells| cells.join(" | "))
                })
            })
            .filter(|l| !l.is_empty())
            .ok_or(RegistrationRefusal::UnlabelledOption)?;
        if !seen_options.insert((field_name.clone(), option.value.clone())) {
            return Err(RegistrationRefusal::DuplicateOption);
        }
        options.push(RegistrationOption {
            id,
            field_name,
            value: option.value,
            label,
            control: option.control,
            disabled: option.disabled,
            initially_selected: option.initially_selected,
        });
    }

    // Payment signal anywhere in the form this seam drives:
    // option labels/values/field names and hidden field names,
    // not only the form identity/submit label checked above.
    if raw.hidden.iter().any(|(name, _)| has_payment_signal(name))
        || options.iter().any(|o| {
            has_payment_signal(&o.label)
                || has_payment_signal(&o.value)
                || has_payment_signal(&o.field_name)
        })
    {
        return Err(RegistrationRefusal::PaymentRefused);
    }

    let state = if options.iter().any(|o| !o.disabled) {
        RegistrationState::Open
    } else if options.iter().any(|o| o.initially_selected) {
        RegistrationState::AlreadyRegistered
    } else {
        RegistrationState::Closed
    };

    Ok(RegistrationForm {
        kind,
        state,
        action,
        hidden_fields: raw.hidden,
        options,
        submit_field: raw.submits.into_iter().next().flatten(),
        has_header_select_all: raw.has_header_select_all,
        has_submit_control,
        payload_order: raw.payload_order,
    })
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// One verbatim line of the confirmation summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryLine {
    pub label: String,
    pub value: String,
    pub field_name: String,
}

/// What the student must see and confirm before any POST exists.
/// Built only by [`RegistrationAttempt::prepare`]; the UI renders
/// it whole — selected, already-registered (unchangeable), and
/// dropped initially-selected options are separate, labelled
/// sections, never merged into one reassuring list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistrationConfirmationSummary {
    pub kind: RegistrationKind,
    /// Exact menu label of the path being submitted.
    pub menu_label: &'static str,
    pub selected: Vec<SummaryLine>,
    pub already_registered: Vec<SummaryLine>,
    /// Enabled options the ERP served pre-selected that this
    /// selection drops. Dropping may deregister — uncaptured —
    /// so it is shown loudly, never silently.
    pub dropped_initially_selected: Vec<SummaryLine>,
    /// Hidden field names that will ride along (values are
    /// session tokens; names only, ever).
    pub hidden_field_names: Vec<String>,
    /// Binds this summary to the exact payload. The UI passes it
    /// back to [`RegistrationAttempt::confirm`]; any mismatch
    /// refuses.
    pub fingerprint: u64,
}

fn fingerprint(pairs: &[(String, String)], action: &str, options: &[RegistrationOption]) -> u64 {
    // FNV-1a over length-prefixed parts: field boundaries cannot
    // shift into a colliding payload.
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut feed = |bytes: &[u8]| {
        for byte in bytes {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    feed(action.len().to_string().as_bytes());
    feed(b":");
    feed(action.as_bytes());
    for (name, value) in pairs {
        feed(name.len().to_string().as_bytes());
        feed(b":");
        feed(name.as_bytes());
        feed(value.len().to_string().as_bytes());
        feed(b":");
        feed(value.as_bytes());
    }
    // Bind the displayed labels too: same payload under a changed
    // option label is not what the student confirmed.
    for option in options {
        for part in [&option.field_name, &option.value, &option.label] {
            feed(part.len().to_string().as_bytes());
            feed(b":");
            feed(part.as_bytes());
        }
        feed(if option.disabled { b"d" } else { b"e" });
        feed(if option.initially_selected {
            b"s"
        } else {
            b"u"
        });
    }
    hash
}

/// The exact payload pairs for a selection, in served document
/// order. Disabled options never enter it (browser semantics);
/// the header select-all never enters it.
fn payload_pairs(form: &RegistrationForm, selection: &[usize]) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    for slot in &form.payload_order {
        match slot {
            PayloadSlot::Hidden(idx) => {
                if let Some(pair) = form.hidden_fields.get(*idx) {
                    pairs.push(pair.clone());
                }
            }
            PayloadSlot::Option(idx) => {
                if selection.contains(idx)
                    && let Some(option) = form.options.get(*idx)
                {
                    pairs.push((option.field_name.clone(), option.value.clone()));
                }
            }
            PayloadSlot::Submit => {
                if let Some(pair) = &form.submit_field {
                    pairs.push(pair.clone());
                }
            }
        }
    }
    pairs
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    AwaitingConfirmation,
    Confirmed,
    NeedsReconfirmation,
    Finished,
}

/// One registration attempt: prepare (summary) → confirm (one
/// permit) → submit (one POST) → terminal. There is no retry,
/// no re-confirm of the same attempt after a sent POST, and no
/// way to submit without the summary having been built.
pub struct RegistrationAttempt {
    kind: RegistrationKind,
    selection: Vec<usize>,
    summary: RegistrationConfirmationSummary,
    phase: Phase,
}

impl fmt::Debug for RegistrationAttempt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RegistrationAttempt")
            .field("kind", &self.kind)
            .field("phase", &self.phase)
            .field("selected", &self.summary.selected.len())
            .finish_non_exhaustive()
    }
}

/// One confirmation = one POST. Consumed by value in
/// [`RegistrationAttempt::submit`]; not `Clone`, no constructor
/// outside [`RegistrationAttempt::confirm`].
pub struct SubmitPermit {
    fingerprint: u64,
}

impl fmt::Debug for SubmitPermit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SubmitPermit").finish_non_exhaustive()
    }
}

impl RegistrationAttempt {
    /// Validate the student's selection against the served form
    /// and build the mandatory confirmation summary. Refuses —
    /// sending nothing — for already-registered/closed forms,
    /// empty/unknown/disabled selections and radio conflicts.
    /// Selection rules beyond HTML structure (min/max credits,
    /// prerequisites) are ERP rules, uncaptured: the seam does
    /// not invent them; the summary shows the selection verbatim
    /// for the student to judge.
    pub fn prepare(
        form: &RegistrationForm,
        selection: &[usize],
    ) -> Result<(Self, RegistrationConfirmationSummary), RegistrationRefusal> {
        match form.state {
            RegistrationState::AlreadyRegistered => {
                return Err(RegistrationRefusal::AlreadyRegistered);
            }
            RegistrationState::Closed => return Err(RegistrationRefusal::Closed),
            RegistrationState::Open => {}
        }
        if selection.is_empty() {
            return Err(RegistrationRefusal::EmptySelection);
        }
        if !form.has_submit_control {
            return Err(RegistrationRefusal::AmbiguousSubmit(0));
        }
        let mut chosen: Vec<&RegistrationOption> = Vec::with_capacity(selection.len());
        for id in selection {
            let option = form
                .options
                .get(*id)
                .ok_or(RegistrationRefusal::UnknownOption)?;
            if option.disabled {
                return Err(RegistrationRefusal::DisabledOptionSelected);
            }
            if chosen.iter().any(|o| o.id == option.id) {
                return Err(RegistrationRefusal::DuplicateOption);
            }
            // One value per radio/select group is HTML structure,
            // not an invented ERP rule: a browser cannot send two.
            if chosen.iter().any(|o| {
                o.field_name == option.field_name
                    && (option.control != ControlKind::Checkbox
                        || o.control != ControlKind::Checkbox)
            }) {
                return Err(RegistrationRefusal::RadioConflict);
            }
            chosen.push(option);
        }

        // A served select always submits its current option in a
        // browser; picking nothing from it would invent a payload
        // (omitted field) or a choice (default option). The
        // student chooses explicitly, or this refuses.
        {
            let mut select_groups: Vec<&str> = Vec::new();
            for option in &form.options {
                if option.control == ControlKind::Select
                    && !option.disabled
                    && !select_groups.contains(&option.field_name.as_str())
                {
                    select_groups.push(option.field_name.as_str());
                }
            }
            for group in select_groups {
                if !chosen
                    .iter()
                    .any(|o| o.control == ControlKind::Select && o.field_name == group)
                {
                    return Err(RegistrationRefusal::SelectChoiceRequired);
                }
            }
        }
        let line = |o: &RegistrationOption| SummaryLine {
            label: o.label.clone(),
            value: o.value.clone(),
            field_name: o.field_name.clone(),
        };
        let pairs = payload_pairs(form, selection);
        let summary = RegistrationConfirmationSummary {
            kind: form.kind,
            menu_label: form.kind.menu_label(),
            selected: chosen.iter().map(|o| line(o)).collect(),
            already_registered: form
                .already_registered_options()
                .iter()
                .map(|o| line(o))
                .collect(),
            dropped_initially_selected: form
                .options
                .iter()
                .filter(|o| !o.disabled && o.initially_selected && !selection.contains(&o.id))
                .map(line)
                .collect(),
            hidden_field_names: form
                .hidden_fields
                .iter()
                .map(|(name, _)| name.clone())
                .collect(),
            fingerprint: fingerprint(&pairs, &form.action, &form.options),
        };
        let attempt = Self {
            kind: form.kind,
            selection: selection.to_vec(),
            summary: summary.clone(),
            phase: Phase::AwaitingConfirmation,
        };
        Ok((attempt, summary))
    }

    /// The student's explicit confirmation of the displayed
    /// summary. `displayed_fingerprint` is the fingerprint of the
    /// summary the UI actually rendered; a mismatch (stale screen,
    /// rebuilt form) refuses. Issues the one permit.
    pub fn confirm(
        &mut self,
        displayed_fingerprint: u64,
    ) -> Result<SubmitPermit, RegistrationRefusal> {
        match self.phase {
            Phase::AwaitingConfirmation => {}
            Phase::Confirmed => return Err(RegistrationRefusal::AlreadyConfirmed),
            Phase::NeedsReconfirmation | Phase::Finished => {
                return Err(RegistrationRefusal::AttemptFinished);
            }
        }
        if displayed_fingerprint != self.summary.fingerprint {
            return Err(RegistrationRefusal::ConfirmationMismatch);
        }
        self.phase = Phase::Confirmed;
        Ok(SubmitPermit {
            fingerprint: self.summary.fingerprint,
        })
    }

    /// Send the one confirmed POST. Consumes the permit whatever
    /// happens. `form` must be the same served form the summary
    /// was built from — a changed form voids the permit and
    /// sends nothing. `cookie_header` is the session jar's header
    /// for the action URL, supplied by the client; it is never
    /// logged. Redirects are never followed (the target could be
    /// a payment page); success is claimed only on captured
    /// [`SuccessMarkers`].
    pub async fn submit<T: Transport>(
        &mut self,
        transport: &T,
        form: &RegistrationForm,
        permit: SubmitPermit,
        cookie_header: Option<&str>,
        markers: &SuccessMarkers,
    ) -> Result<RegistrationOutcome, RegistrationRefusal> {
        // The central switch first, before the attempt is consumed.
        if !crate::write_submit_allowed() {
            return Err(RegistrationRefusal::SubmitDisabled);
        }
        if self.phase != Phase::Confirmed {
            return Err(RegistrationRefusal::AttemptFinished);
        }
        // The permit dies here, on every path below.
        self.phase = Phase::Finished;
        let pairs = payload_pairs(form, &self.selection);
        if form.kind != self.kind
            || fingerprint(&pairs, &form.action, &form.options) != permit.fingerprint
        {
            self.phase = Phase::NeedsReconfirmation;
            return Err(RegistrationRefusal::FormChangedAfterConfirmation);
        }
        // The action is a pub field: re-check the pin here so a
        // mutated form can never carry the session cookie
        // off-origin. ERP origin, or a loopback mock origin.
        let action_on_pin = Origin::erp()
            .resolve(&form.action, &form.action)
            .is_some_and(|resolved| resolved == form.action)
            || form
                .action
                .split_once("://")
                .and_then(|(scheme, rest)| {
                    let authority = rest.split(['/', '?']).next().unwrap_or_default();
                    Origin::parse(&format!("{scheme}://{authority}")).ok()
                })
                .is_some_and(|origin| {
                    origin.is_loopback_mock()
                        && origin
                            .resolve(&form.action, &form.action)
                            .is_some_and(|resolved| resolved == form.action)
                });
        if !action_on_pin {
            self.phase = Phase::NeedsReconfirmation;
            return Err(RegistrationRefusal::OffPinAction);
        }
        let pair_refs: Vec<(&str, &str)> = pairs
            .iter()
            .map(|(n, v)| (n.as_str(), v.as_str()))
            .collect();
        let mut request = Request::form(form.action.clone(), &pair_refs).once();
        if let Some(cookie) = cookie_header {
            request = request.header("Cookie", cookie);
        }
        match transport.send(request, MAX_RESPONSE_BODY_BYTES).await {
            Ok(response) => Ok(classify_response(
                response.status,
                &String::from_utf8_lossy(&response.body),
                markers,
            )),
            Err(error) => Ok(match error.kind {
                // Provably nothing left the device: the one
                // non-terminal outcome. The permit is still dead;
                // a fresh summary + confirmation is mandatory —
                // this API offers no retry to call instead.
                TransportErrorKind::NeverSent | TransportErrorKind::InvalidRequest => {
                    self.phase = Phase::NeedsReconfirmation;
                    RegistrationOutcome::NeverSent
                }
                TransportErrorKind::SentUnknown | TransportErrorKind::TooLarge => {
                    RegistrationOutcome::OutcomeUnknown {
                        warning: UNKNOWN_OUTCOME_WARNING,
                    }
                }
            }),
        }
    }
}

/// Captured ERP success wording. Empty until capture
/// (docs/REGISTRATION-WRITE-CAPTURE.md): with no markers, no
/// response is ever called success. Fill only from wording
/// actually seen on a real registration result page — never
/// from a guess, a fixture, or another portal.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SuccessMarkers {
    pub phrases: Vec<String>,
}

impl SuccessMarkers {
    pub fn uncaptured() -> Self {
        Self::default()
    }

    fn matches(&self, page_text: &str) -> bool {
        let phrases: Vec<String> = self
            .phrases
            .iter()
            .map(|phrase| normalise_label(phrase))
            .filter(|phrase| !phrase.is_empty())
            .collect();
        !phrases.is_empty()
            && phrases
                .iter()
                .all(|phrase| normalise_label(page_text).contains(phrase))
    }
}

/// How the one POST ended. Every variant except
/// [`Self::NeverSent`] and [`Self::ConfirmedByErpWording`] is
/// terminal-with-warning: the UI shows
/// [`UNKNOWN_OUTCOME_WARNING`] as a blocking state and offers no
/// retry, ever. Verification is read-only: re-open
/// `Course Registered` and compare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistrationOutcome {
    /// The ERP answered with every captured success phrase.
    /// Reachable only after capture fills [`SuccessMarkers`].
    ConfirmedByErpWording { status: u16 },
    /// The ERP answered, but the wording is not captured success
    /// wording. Registration may or may not be recorded.
    UnverifiedResponse { status: u16, warning: &'static str },
    /// Sent, outcome unknown (timeout / dropped / over-cap).
    OutcomeUnknown { warning: &'static str },
    /// A redirect came back and was not followed: its target is
    /// unverified and could be a payment page. May be recorded.
    RedirectNotFollowed { status: u16, warning: &'static str },
    /// The POST bounced to login / 401 / 403. Whether the ERP
    /// recorded anything before the bounce is unprovable.
    SessionExpiredUnknown { warning: &'static str },
    /// Provably never sent. Nothing was recorded by this attempt;
    /// re-confirmation on a fresh summary is still mandatory.
    NeverSent,
}

impl RegistrationOutcome {
    /// True when the UI must show the loud warning and offer no
    /// further submit for this attempt.
    pub fn needs_loud_warning(&self) -> bool {
        !matches!(self, Self::ConfirmedByErpWording { .. } | Self::NeverSent)
    }
}

fn classify_response(status: u16, body: &str, markers: &SuccessMarkers) -> RegistrationOutcome {
    if (300..400).contains(&status) {
        return RegistrationOutcome::RedirectNotFollowed {
            status,
            warning: UNKNOWN_OUTCOME_WARNING,
        };
    }
    if status == 401 || status == 403 || page_has_login_form(body) {
        return RegistrationOutcome::SessionExpiredUnknown {
            warning: UNKNOWN_OUTCOME_WARNING,
        };
    }
    if status == 200 && markers.matches(&visible_text(&scan(body))) {
        return RegistrationOutcome::ConfirmedByErpWording { status };
    }
    RegistrationOutcome::UnverifiedResponse {
        status,
        warning: UNKNOWN_OUTCOME_WARNING,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin() -> Origin {
        Origin::parse("http://127.0.0.1:9").expect("loopback origin")
    }

    const PAGE: &str = "http://127.0.0.1:9/enc/form";

    fn discover(html: &str) -> Result<RegistrationForm, RegistrationRefusal> {
        discover_registration_form(html, PAGE, &origin(), RegistrationKind::Elective)
    }

    #[test]
    fn menu_labels_are_the_real_served_labels() {
        assert_eq!(
            RegistrationKind::Elective.menu_path(),
            (
                "Academic",
                "Student Related",
                "Student Elective Registration"
            )
        );
        assert_eq!(
            RegistrationKind::Course.menu_path(),
            ("Academic", "Student Related", "Student Course Registration")
        );
    }

    #[test]
    fn table_checkbox_rows_keep_verbatim_labels_and_header_all_is_not_an_option() {
        let form = discover(
            r#"<form method="post" action="/enc/save">
                 <input type="hidden" name="tok" value="t1">
                 <table>
                   <tr><th><input type="checkbox" name="all"></th><th>Course Code</th><th>Course Name</th></tr>
                   <tr><td><input type="checkbox" name="elective" value="E1"></td><td>XX1001</td><td>Invented Elective One</td></tr>
                   <tr><td><input type="checkbox" name="elective" value="E2" checked disabled></td><td>XX1002</td><td>Invented Elective Two</td></tr>
                 </table>
                 <input type="submit" name="save" value="Register">
               </form>"#,
        )
        .expect("form");
        assert_eq!(form.state, RegistrationState::Open);
        assert!(form.can_offer_submit());
        assert!(form.has_header_select_all);
        assert_eq!(form.options.len(), 2);
        assert_eq!(form.options[0].label, "XX1001 | Invented Elective One");
        assert_eq!(form.options[0].value, "E1");
        assert!(form.options[1].disabled && form.options[1].initially_selected);
        assert_eq!(form.already_registered_options().len(), 1);
        assert_eq!(form.hidden_fields, vec![("tok".into(), "t1".into())]);
        assert_eq!(form.submit_field, Some(("save".into(), "Register".into())));
        // Action/hidden values never leak into Debug.
        let debug = format!("{form:?}");
        assert!(!debug.contains("/enc/save") && !debug.contains("t1"));
    }

    #[test]
    fn already_registered_and_closed_forms_never_offer_submit() {
        let already = discover(
            r#"<form method="post" action="/enc/save">
                 <label><input type="checkbox" name="c" value="1" checked disabled> Invented A</label>
                 <label><input type="checkbox" name="c" value="2" checked disabled> Invented B</label>
                 <input type="submit" value="Register">
               </form>"#,
        )
        .expect("form");
        assert_eq!(already.state, RegistrationState::AlreadyRegistered);
        assert!(!already.can_offer_submit());
        assert_eq!(
            RegistrationAttempt::prepare(&already, &[0]).unwrap_err(),
            RegistrationRefusal::AlreadyRegistered
        );

        let closed = discover(
            r#"<form method="post" action="/enc/save">
                 <label><input type="checkbox" name="c" value="1" disabled> Invented A</label>
                 <input type="submit" value="Register">
               </form>"#,
        )
        .expect("form");
        assert_eq!(closed.state, RegistrationState::Closed);
        assert!(!closed.can_offer_submit());
        assert_eq!(
            RegistrationAttempt::prepare(&closed, &[0]).unwrap_err(),
            RegistrationRefusal::Closed
        );
    }

    #[test]
    fn discovery_refuses_everything_uncaptured_or_ambiguous() {
        // No form / two candidate forms.
        assert_eq!(
            discover("<p>closed</p>").unwrap_err(),
            RegistrationRefusal::NoForm
        );
        let two = r#"<form method="post" action="/a"><label><input type="checkbox" name="x" value="1">A</label></form>
                     <form method="post" action="/b"><label><input type="checkbox" name="y" value="2">B</label></form>"#;
        assert_eq!(
            discover(two).unwrap_err(),
            RegistrationRefusal::AmbiguousForm(2)
        );
        // GET / missing method.
        let get = r#"<form action="/a"><label><input type="checkbox" name="x" value="1">A</label></form>"#;
        assert_eq!(discover(get).unwrap_err(), RegistrationRefusal::NotPost);
        // Off-pin action.
        let off = r#"<form method="post" action="https://other.example/save"><label><input type="checkbox" name="x" value="1">A</label></form>"#;
        assert_eq!(
            discover(off).unwrap_err(),
            RegistrationRefusal::OffPinAction
        );
        // Payment signal in action, submit label, page wording.
        let pay = r#"<form method="post" action="/enc/payment/save"><label><input type="checkbox" name="x" value="1">A</label></form>"#;
        assert_eq!(
            discover(pay).unwrap_err(),
            RegistrationRefusal::PaymentRefused
        );
        let pay2 = r#"<form method="post" action="/enc/save"><label><input type="checkbox" name="x" value="1">A</label><input type="submit" value="Pay Now"></form>"#;
        assert_eq!(
            discover(pay2).unwrap_err(),
            RegistrationRefusal::PaymentRefused
        );
        // Password / free-text / script hook / unnamed / unlabelled / duplicate / two submits.
        let pwd = r#"<form method="post" action="/a"><label><input type="checkbox" name="x" value="1">A</label><input type="password" name="txt_password"></form>"#;
        assert_eq!(
            discover(pwd).unwrap_err(),
            RegistrationRefusal::UnrecognisedControl("password")
        );
        let text = r#"<form method="post" action="/a"><label><input type="checkbox" name="x" value="1">A</label><input type="text" name="remark"></form>"#;
        assert_eq!(
            discover(text).unwrap_err(),
            RegistrationRefusal::UnrecognisedControl("free-text")
        );
        let script = r#"<form method="post" action="/a" onsubmit="return check()"><label><input type="checkbox" name="x" value="1">A</label></form>"#;
        assert_eq!(
            discover(script).unwrap_err(),
            RegistrationRefusal::ScriptDriven("onsubmit handler")
        );
        let unnamed = r#"<form method="post" action="/a"><label><input type="checkbox" value="1">A</label></form>"#;
        assert_eq!(
            discover(unnamed).unwrap_err(),
            RegistrationRefusal::UnnamedOption
        );
        let unlabelled =
            r#"<form method="post" action="/a"><input type="checkbox" name="x" value="1"></form>"#;
        assert_eq!(
            discover(unlabelled).unwrap_err(),
            RegistrationRefusal::UnlabelledOption
        );
        let dup = r#"<form method="post" action="/a"><label><input type="checkbox" name="x" value="1">A</label><label><input type="checkbox" name="x" value="1">B</label></form>"#;
        assert_eq!(
            discover(dup).unwrap_err(),
            RegistrationRefusal::DuplicateOption
        );
        let submits = r#"<form method="post" action="/a"><label><input type="checkbox" name="x" value="1">A</label><input type="submit" name="s1" value="Save"><input type="submit" name="s2" value="Register"></form>"#;
        assert_eq!(
            discover(submits).unwrap_err(),
            RegistrationRefusal::AmbiguousSubmit(2)
        );
    }

    #[test]
    fn summary_shows_selected_already_registered_and_dropped_verbatim() {
        let form = discover(
            r#"<form method="post" action="/enc/save">
                 <input type="hidden" name="tok" value="t1">
                 <label for="e1">Invented Elective One</label>
                 <input id="e1" type="checkbox" name="elective" value="E1">
                 <label><input type="checkbox" name="elective" value="E2" checked> Invented Elective Two</label>
                 <label><input type="checkbox" name="elective" value="E3" checked disabled> Invented Elective Three</label>
                 <input type="submit" name="save" value="Register">
               </form>"#,
        )
        .expect("form");
        let (_attempt, summary) = RegistrationAttempt::prepare(&form, &[0]).expect("prepare");
        assert_eq!(summary.menu_label, "Student Elective Registration");
        assert_eq!(summary.selected.len(), 1);
        assert_eq!(summary.selected[0].label, "Invented Elective One");
        assert_eq!(summary.already_registered.len(), 1);
        assert_eq!(summary.already_registered[0].value, "E3");
        assert_eq!(summary.dropped_initially_selected.len(), 1);
        assert_eq!(summary.dropped_initially_selected[0].value, "E2");
        assert_eq!(summary.hidden_field_names, vec!["tok".to_string()]);
        // Payload: hidden + chosen + submit; disabled/dropped absent.
        assert_eq!(
            payload_pairs(&form, &[0]),
            vec![
                ("tok".into(), "t1".into()),
                ("elective".into(), "E1".into()),
                ("save".into(), "Register".into()),
            ]
        );
    }

    #[test]
    fn placeholder_option_is_not_a_choice_and_payment_option_refuses() {
        let form = discover(
            r#"<form method="post" action="/enc/save">
                 <select name="c"><option value="">Choose</option>
                 <option value="E1">Invented Elective</option></select>
                 <input type="submit" value="Register"></form>"#,
        )
        .expect("form");
        assert_eq!(form.options.len(), 1);
        assert_eq!(form.options[0].value, "E1");
        let pay = r#"<form method="post" action="/enc/save"><label><input type="checkbox" name="x" value="1">Exam Fee 500</label></form>"#;
        assert_eq!(
            discover(pay).unwrap_err(),
            RegistrationRefusal::PaymentRefused
        );
    }

    #[test]
    fn selection_validation_is_structural_and_strict() {
        let form = discover(
            r#"<form method="post" action="/enc/save">
                 <label><input type="radio" name="slot" value="A"> Slot A</label>
                 <label><input type="radio" name="slot" value="B"> Slot B</label>
                 <label><input type="checkbox" name="c" value="1" disabled> Locked</label>
                 <input type="submit" value="Register">
               </form>"#,
        )
        .expect("form");
        assert_eq!(
            RegistrationAttempt::prepare(&form, &[]).unwrap_err(),
            RegistrationRefusal::EmptySelection
        );
        assert_eq!(
            RegistrationAttempt::prepare(&form, &[99]).unwrap_err(),
            RegistrationRefusal::UnknownOption
        );
        assert_eq!(
            RegistrationAttempt::prepare(&form, &[2]).unwrap_err(),
            RegistrationRefusal::DisabledOptionSelected
        );
        assert_eq!(
            RegistrationAttempt::prepare(&form, &[0, 1]).unwrap_err(),
            RegistrationRefusal::RadioConflict
        );
        assert_eq!(
            RegistrationAttempt::prepare(&form, &[0, 0]).unwrap_err(),
            RegistrationRefusal::DuplicateOption
        );
    }

    #[test]
    fn confirm_binds_to_displayed_summary_and_issues_one_permit() {
        let form = discover(
            r#"<form method="post" action="/enc/save">
                 <label><input type="checkbox" name="c" value="1"> Invented A</label>
                 <input type="submit" value="Register">
               </form>"#,
        )
        .expect("form");
        let (mut attempt, summary) = RegistrationAttempt::prepare(&form, &[0]).expect("prepare");
        assert_eq!(
            attempt.confirm(summary.fingerprint ^ 1).unwrap_err(),
            RegistrationRefusal::ConfirmationMismatch
        );
        let _permit = attempt.confirm(summary.fingerprint).expect("confirm");
        assert_eq!(
            attempt.confirm(summary.fingerprint).unwrap_err(),
            RegistrationRefusal::AlreadyConfirmed
        );
    }

    #[test]
    fn select_choice_must_be_explicit_and_fragment_action_is_page() {
        let form = discover(
            r##"<form method="post" action="#top">
                 <select name="slot"><option value="">Choose</option>
                 <option value="A">Slot A</option></select>
                 <label><input type="checkbox" name="c" value="1"> Invented A</label>
                 <input type="submit" value="Register"></form>"##,
        )
        .expect("form");
        assert_eq!(form.action, PAGE);
        // Picking only the checkbox omits the select a browser
        // would always send: refuse, never invent the payload.
        assert_eq!(
            RegistrationAttempt::prepare(&form, &[1]).unwrap_err(),
            RegistrationRefusal::SelectChoiceRequired
        );
        assert!(RegistrationAttempt::prepare(&form, &[0, 1]).is_ok());
    }

    #[test]
    fn uncaptured_markers_never_claim_success() {
        let markers = SuccessMarkers::uncaptured();
        let outcome = classify_response(200, "<p>Registered successfully</p>", &markers);
        assert!(matches!(
            outcome,
            RegistrationOutcome::UnverifiedResponse { status: 200, .. }
        ));
        assert!(outcome.needs_loud_warning());
        // Only captured wording (all phrases) may confirm.
        let captured = SuccessMarkers {
            phrases: vec!["Invented captured phrase".into()],
        };
        assert!(matches!(
            classify_response(200, "<p>invented captured phrase</p>", &captured),
            RegistrationOutcome::ConfirmedByErpWording { status: 200 }
        ));
        assert!(matches!(
            classify_response(302, "", &captured),
            RegistrationOutcome::RedirectNotFollowed { status: 302, .. }
        ));
        assert!(matches!(
            classify_response(
                200,
                r#"<form><input type="password" name="txt_password"></form>"#,
                &captured
            ),
            RegistrationOutcome::SessionExpiredUnknown { .. }
        ));
    }
}
