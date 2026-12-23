//! Hostel Leave Apply — the write path, built on form discovery.
//!
//! Kunal's order (22 Dec 2026): hostel leave submit must work from
//! the app for real; payment never, the hostel-fees/payment page
//! never; a real submit is never exercised in tests — mock only.
//!
//! What is actually known (docs/REAL-STRUCTURE-ANALYSIS-22DEC.md):
//! the menu item exists — `Academic > Student Related > Hostel
//! Leave Apply`. The form itself has **not** been captured: no
//! field name, label, option, date format or success wording is
//! known. So nothing here assumes any of them. The served form is
//! the source of truth, discovered verbatim at runtime exactly as
//! a browser would submit it (the login-form discipline in
//! [`crate::login`], generalised to a write form):
//!
//! - **Verbatim discovery.** Every field as served: name, id,
//!   label (`<label for>`, wrapping label, `aria-label`,
//!   placeholder, preceding printed text — kept separately, never
//!   merged into a guess), kind, required markers (`required`,
//!   `aria-required`, a printed `*`), disabled/readonly, prefilled
//!   values, and select/radio/checkbox options with their served
//!   values and labels. Hidden fields pass through untouched.
//! - **Date format from the printed page.** A date field's format
//!   is read from what the page prints (placeholder/label/value
//!   pattern such as `dd/mm/yyyy`), or is ISO for
//!   `<input type="date">` (the HTML spec format). A date-like
//!   field whose printed format cannot be read is a loud error —
//!   the app never guesses `dd/mm` vs `mm/dd` into a real leave
//!   application. The UI collects an ISO date; the POST carries
//!   the printed format.
//! - **Unknown means loud, never guessed.** An unrecognised field
//!   type (file upload, captcha, OTP, password, …), an unnamed
//!   required field, a duplicated editable name, multiple submit
//!   controls (Save Draft vs Submit — which one is "apply"?), a
//!   GET form, a multipart form, an off-pin action, or anything
//!   payment-shaped inside the form refuses discovery with a
//!   named error and sends nothing. The capture checklist in
//!   docs/HOSTEL-LEAVE-WRITE.md lists what a real capture must
//!   confirm; until then every unknown fails closed.
//! - **One confirmation = one POST.** The flow is
//!   edit → [`HostelLeaveFlow::prepare`] (validate + confirmation
//!   summary) → one move-only [`ConfirmationPermit`] →
//!   [`submit`]. The permit is consumed by value, editing after
//!   preparing invalidates it, and the flow state machine refuses
//!   a second confirm — double-submit is impossible by type and
//!   by state, not by UI discipline.
//! - **Unknown outcome is terminal.** If the POST may have reached
//!   the ERP but the answer is unreadable (timeout, dropped
//!   connection, 5xx, off-pin redirect, unrecognised wording),
//!   the outcome is `OutcomeUnknown`: no retry from this flow,
//!   ever — the student checks the leave status on the ERP
//!   instead of risking a duplicate application. Only a
//!   provably-never-sent POST (DNS/connect/TLS failure) returns
//!   to the confirmation step, because nothing was submitted.
//! - **Demo cannot submit.** [`HostelLeaveMode::Demo`] flows
//!   render and validate, but [`submit`] refuses before any
//!   request. Demo uses an invented fixture form; it never
//!   fetches the real page.
//!
//! Session ownership stays with the caller: [`fetch_form`] and
//! [`submit`] take the transport, origin pin and cookie jar the
//! signed-in client already owns (the hub wires two delegating
//! methods on `ErpClient`; this module is the hostel-leave write
//! surface only). Navigation to the page is by menu label through
//! `MenuMap` as everywhere else — the payment labels never enter
//! that map, and this module additionally refuses a payment-shaped
//! form/action if one is ever served under the leave label.
//! Hidden values, prefilled values, the action URL and submitted
//! values never appear in `Debug` or error text.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fmt;

use erp_proto::http::{MAX_RESPONSE_BODY_BYTES, Method, Request, Response};

use crate::cookies::CookieJar;
use crate::html::{Event, scan, visible_text};
use crate::login::page_has_login_form;
use crate::transport::{Transport, TransportErrorKind};
use crate::url::Origin;

/// The verified menu path (docs/REAL-STRUCTURE-ANALYSIS-22DEC.md).
/// The label is navigable: it is not a payment label and
/// `is_excluded_menu_label` keeps it resolvable (pinned by
/// erp-proto tests).
pub const HOSTEL_LEAVE_SECTION: &str = "Academic";
pub const HOSTEL_LEAVE_SUBSECTION: &str = "Student Related";
pub const HOSTEL_LEAVE_LABEL: &str = "Hostel Leave Apply";

const MAX_REDIRECT_HOPS: usize = 5;
const MAX_POST_REDIRECT_HOPS: usize = 3;

/// Whether this flow may ever send. Demo renders/validates only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostelLeaveMode {
    Real,
    Demo,
}

/// A printed date format, read from the page — never assumed.
///
/// `pattern` is the verbatim printed pattern (`dd/mm/yyyy`,
/// `yyyy-mm-dd`, `dd-Mon-yyyy`, …) for display in the UI and the
/// confirmation summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DateFormat {
    pattern: String,
    parts: [DatePart; 3],
    separator: char,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DatePart {
    Day,
    Month,
    MonthName,
    Year,
    Year2,
}

impl DateFormat {
    /// ISO `yyyy-mm-dd`: the `<input type="date">` wire format.
    pub fn iso() -> Self {
        Self {
            pattern: "yyyy-mm-dd".to_string(),
            parts: [DatePart::Year, DatePart::Month, DatePart::Day],
            separator: '-',
        }
    }

    pub fn pattern(&self) -> &str {
        &self.pattern
    }

    /// Render a validated calendar date in the printed format.
    pub fn render(&self, year: u32, month: u32, day: u32) -> String {
        let mut out = String::new();
        for (index, part) in self.parts.iter().enumerate() {
            if index > 0 {
                out.push(self.separator);
            }
            match part {
                DatePart::Day => out.push_str(&format!("{day:02}")),
                DatePart::Month => out.push_str(&format!("{month:02}")),
                DatePart::MonthName => out.push_str(month_name(month)),
                DatePart::Year => out.push_str(&format!("{year:04}")),
                DatePart::Year2 => out.push_str(&format!("{:02}", year % 100)),
            }
        }
        out
    }

    /// Parse a value printed in this format (a prefilled field).
    /// `None` when it does not match the format or is not a real
    /// calendar date.
    pub fn parse_printed(&self, value: &str) -> Option<(u32, u32, u32)> {
        let pieces: Vec<&str> = value.trim().split(self.separator).collect();
        if pieces.len() != 3 {
            return None;
        }
        let (mut year, mut month, mut day) = (None, None, None);
        for (part, piece) in self.parts.iter().zip(pieces.iter()) {
            let piece = piece.trim();
            // Printed shapes only: 1-2 digit day/month, 4-digit
            // year, 2-digit short year. "+5" or "20275" is not a
            // printed date, whatever `parse` accepts.
            let digits = |max: usize| {
                (!piece.is_empty()
                    && piece.len() <= max
                    && piece.bytes().all(|b| b.is_ascii_digit()))
                .then(|| piece.parse::<u32>().ok())
                .flatten()
            };
            match part {
                DatePart::Day => day = digits(2),
                DatePart::Month => month = digits(2),
                DatePart::MonthName => month = month_from_name(piece),
                DatePart::Year => {
                    year = (piece.len() == 4).then(|| digits(4)).flatten();
                }
                DatePart::Year2 => {
                    year = (piece.len() == 2)
                        .then(|| digits(2))
                        .flatten()
                        .map(|y| 2000 + y);
                }
            }
        }
        let (year, month, day) = (year?, month?, day?);
        valid_date(year, month, day).then_some((year, month, day))
    }
}

fn month_name(month: u32) -> &'static str {
    match month {
        1 => "Jan",
        2 => "Feb",
        3 => "Mar",
        4 => "Apr",
        5 => "May",
        6 => "Jun",
        7 => "Jul",
        8 => "Aug",
        9 => "Sep",
        10 => "Oct",
        11 => "Nov",
        _ => "Dec",
    }
}

fn month_from_name(name: &str) -> Option<u32> {
    // Exact abbreviation or full name only: "Marathon" is not
    // March, and a prefix match would read it as a date.
    let lower = name.to_ascii_lowercase();
    [
        ("jan", "january"),
        ("feb", "february"),
        ("mar", "march"),
        ("apr", "april"),
        ("may", "may"),
        ("jun", "june"),
        ("jul", "july"),
        ("aug", "august"),
        ("sep", "september"),
        ("oct", "october"),
        ("nov", "november"),
        ("dec", "december"),
    ]
    .iter()
    .position(|(abbr, full)| lower == *abbr || lower == *full)
    .map(|index| index as u32 + 1)
}

/// Real calendar date, leap years included.
pub fn valid_date(year: u32, month: u32, day: u32) -> bool {
    if !(1900..=2200).contains(&year) || !(1..=12).contains(&month) || day == 0 {
        return false;
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => {
            if leap {
                29
            } else {
                28
            }
        }
    };
    day <= days
}

/// Parse the UI's ISO date (`yyyy-mm-dd`, from a date picker).
fn parse_iso_date(value: &str) -> Option<(u32, u32, u32)> {
    let pieces: Vec<&str> = value.trim().split('-').collect();
    if pieces.len() != 3 {
        return None;
    }
    let year = pieces.first()?.parse::<u32>().ok()?;
    let month = pieces.get(1)?.parse::<u32>().ok()?;
    let day = pieces.get(2)?.parse::<u32>().ok()?;
    valid_date(year, month, day).then_some((year, month, day))
}

/// Read a printed date pattern out of a hint (placeholder, label,
/// title). Recognises token triples such as `dd/mm/yyyy`,
/// `mm-dd-yyyy`, `yyyy.mm.dd`, `dd-Mon-yyyy`, `d/m/yy` with one
/// consistent separator. Returns the format with the pattern
/// exactly as printed (case preserved from the hint).
fn date_format_from_hint(hint: &str) -> Option<DateFormat> {
    // A printed pattern sits in a short placeholder/label; an
    // unbounded hint would make the scan quadratic.
    if hint.len() > 512 {
        return None;
    }
    let bytes = hint.as_bytes();
    // Scan for a token start; try to read token sep token sep token.
    for start in 0..bytes.len() {
        let Some((first, mut cursor)) = read_date_token(hint, start) else {
            continue;
        };
        let Some(&sep_byte) = bytes.get(cursor) else {
            continue;
        };
        if !matches!(sep_byte, b'/' | b'-' | b'.' | b' ') {
            continue;
        }
        let separator = sep_byte as char;
        cursor += 1;
        let Some((second, next)) = read_date_token(hint, cursor) else {
            continue;
        };
        cursor = next;
        if bytes.get(cursor) != Some(&sep_byte) {
            continue;
        }
        cursor += 1;
        let Some((third, end)) = read_date_token(hint, cursor) else {
            continue;
        };
        let parts = [first, second, third];
        // Exactly one day, one month (numeric or named), one year.
        let days = parts.iter().filter(|p| **p == DatePart::Day).count();
        let months = parts
            .iter()
            .filter(|p| matches!(p, DatePart::Month | DatePart::MonthName))
            .count();
        let years = parts
            .iter()
            .filter(|p| matches!(p, DatePart::Year | DatePart::Year2))
            .count();
        if days == 1 && months == 1 && years == 1 {
            return Some(DateFormat {
                pattern: hint.get(start..end)?.to_string(),
                parts,
                separator,
            });
        }
    }
    None
}

/// Read one date token at `start`: `yyyy`, `yy`, `mmm`/`mon`,
/// `mm`/`m`, `dd`/`d`. Longest first so `yyyy` is not read as
/// `yy`+`yy`.
fn read_date_token(hint: &str, start: usize) -> Option<(DatePart, usize)> {
    let rest = hint.get(start..)?;
    let lower = rest.to_ascii_lowercase();
    for (token, part) in [
        ("yyyy", DatePart::Year),
        ("mmm", DatePart::MonthName),
        ("mon", DatePart::MonthName),
        ("yy", DatePart::Year2),
        ("mm", DatePart::Month),
        ("dd", DatePart::Day),
    ] {
        if lower.starts_with(token) {
            return Some((part, start + token.len()));
        }
    }
    // Single-letter tokens only when not part of a longer word.
    let first = lower.chars().next()?;
    let after = lower.chars().nth(1);
    if after.is_some_and(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    match first {
        'd' => Some((DatePart::Day, start + 1)),
        'm' => Some((DatePart::Month, start + 1)),
        _ => None,
    }
}

/// Infer a format from a prefilled printed value only when the
/// value itself is unambiguous (one component > 12 must be the
/// day, a 4-digit component must be the year). `01/02/2027` is
/// ambiguous and yields `None` — guessing it is how a leave lands
/// a month off.
fn date_format_from_value(value: &str) -> Option<DateFormat> {
    let value = value.trim();
    let separator = ['/', '-', '.']
        .into_iter()
        .find(|sep| value.matches(*sep).count() == 2)?;
    let pieces: Vec<&str> = value.split(separator).collect();
    if pieces.len() != 3 {
        return None;
    }
    let numbers: Vec<Option<u32>> = pieces
        .iter()
        .map(|p| p.trim().parse::<u32>().ok())
        .collect();
    let (a, b, c) = (
        numbers.first().copied()?,
        numbers.get(1).copied()?,
        numbers.get(2).copied()?,
    );
    let (a, b, c) = (a?, b?, c?);
    let year_at = |index: usize| pieces.get(index).is_some_and(|p| p.trim().len() == 4);
    let parts = if year_at(2) && a > 12 && b <= 12 {
        [DatePart::Day, DatePart::Month, DatePart::Year]
    } else if year_at(2) && b > 12 && a <= 12 {
        [DatePart::Month, DatePart::Day, DatePart::Year]
    } else if year_at(0) && c > 12 && b <= 12 {
        [DatePart::Year, DatePart::Month, DatePart::Day]
    } else if year_at(0) && b > 12 && c <= 12 {
        [DatePart::Year, DatePart::Day, DatePart::Month]
    } else {
        return None;
    };
    let _ = c;
    let pattern = parts
        .iter()
        .map(|part| match part {
            DatePart::Day => "dd",
            DatePart::Month => "mm",
            DatePart::MonthName => "Mon",
            DatePart::Year => "yyyy",
            DatePart::Year2 => "yy",
        })
        .collect::<Vec<_>>()
        .join(&separator.to_string());
    Some(DateFormat {
        pattern,
        parts,
        separator,
    })
}

/// What a served field is, in UI terms. The kind is discovered,
/// never assigned by name-guessing: a text field is a date field
/// only when the page prints a date format for it (or says
/// "date" and prints the format somewhere we can read — see
/// [`discover_form`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldKind {
    Hidden,
    Text,
    Multiline,
    Date(DateFormat),
    Time,
    Number,
    Email,
    Tel,
    Url,
    Select { multiple: bool },
    RadioGroup,
    CheckboxGroup,
    SingleCheckbox,
}

/// One served option, verbatim: the value that travels in the
/// POST and the label the student sees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldOption {
    pub value: String,
    pub label: String,
    pub selected: bool,
    pub disabled: bool,
}

/// One served field, verbatim. `prefilled` holds the served
/// value(s) (for a date field: the served value converted to ISO
/// for the UI; the printed original is in `prefilled_printed`).
/// Values are personal-adjacent (a prefilled name/room), so
/// `Debug` redacts them.
#[derive(Clone, PartialEq, Eq)]
pub struct HostelLeaveField {
    pub name: String,
    pub id: Option<String>,
    /// Explicit label text (`<label>`, `aria-label`), verbatim.
    pub label: Option<String>,
    /// Printed text immediately before the field, verbatim —
    /// kept separate from `label` so the UI can show it without
    /// the code pretending it is a label association.
    pub preceding_text: Option<String>,
    pub placeholder: Option<String>,
    pub kind: FieldKind,
    pub required: bool,
    /// Disabled fields render read-only and never travel in the
    /// POST (browser semantics). Readonly fields travel but the
    /// student cannot change them.
    pub disabled: bool,
    pub readonly: bool,
    pub prefilled: Vec<String>,
    pub prefilled_printed: Option<String>,
    pub options: Vec<FieldOption>,
    pub max_length: Option<usize>,
    pub pattern: Option<String>,
    pub min: Option<String>,
    pub max: Option<String>,
    pub step: Option<String>,
}

impl HostelLeaveField {
    pub fn editable(&self) -> bool {
        !self.disabled && !self.readonly && self.kind != FieldKind::Hidden
    }

    /// What the UI prints above the field: the explicit label if
    /// the page gave one, else the preceding printed text, else
    /// the placeholder, else the field name. Display fallback
    /// only — submission always uses the served name.
    pub fn display_label(&self) -> &str {
        self.label
            .as_deref()
            .or(self.preceding_text.as_deref())
            .or(self.placeholder.as_deref())
            .unwrap_or(&self.name)
    }
}

impl fmt::Debug for HostelLeaveField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HostelLeaveField")
            .field("name", &self.name)
            .field("label", &self.label)
            .field("kind", &self.kind)
            .field("required", &self.required)
            .field("disabled", &self.disabled)
            .field("readonly", &self.readonly)
            .field("prefilled_count", &self.prefilled.len())
            .field("options", &self.options.len())
            .finish_non_exhaustive()
    }
}

/// The discovered leave form. In-memory only: the action is a
/// session-scoped URL and hidden values are tokens; neither is
/// persisted or shown in `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct HostelLeaveForm {
    action: String,
    page_url: String,
    pub fields: Vec<HostelLeaveField>,
    /// The one submit control: `(name, value)` when named.
    submit: Option<(String, String)>,
    pub submit_label: Option<String>,
}

impl fmt::Debug for HostelLeaveForm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HostelLeaveForm")
            .field("fields", &self.fields)
            .field("submit_label", &self.submit_label)
            .field("hidden_count", &self.hidden_count())
            .finish_non_exhaustive()
    }
}

impl HostelLeaveForm {
    pub fn hidden_count(&self) -> usize {
        self.fields
            .iter()
            .filter(|field| field.kind == FieldKind::Hidden)
            .count()
    }

    pub fn field(&self, name: &str) -> Option<&HostelLeaveField> {
        self.fields.iter().find(|field| field.name == name)
    }

    /// UI seam: the fields the screen renders, in served order.
    /// Hidden fields never render; disabled fields render
    /// read-only (they are usually the ERP's own printed facts).
    pub fn ui_fields(&self) -> Vec<&HostelLeaveField> {
        self.fields
            .iter()
            .filter(|field| field.kind != FieldKind::Hidden)
            .collect()
    }
}

/// Everything that can refuse, loudly, before or instead of a
/// POST. Messages name the field/label at fault and carry no
/// submitted value, hidden token or URL.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HostelLeaveError {
    #[error("no hostel leave form found on the page; nothing was submitted")]
    NoForm,
    #[error(
        "{count} possible leave forms on the page; refusing to guess which one applies — nothing was submitted"
    )]
    AmbiguousForm { count: usize },
    #[error("the leave form does not submit by POST; refusing to send leave details in a URL")]
    NotPost,
    #[error("the leave form uses an encoding this app cannot submit ({enctype}); nothing was sent")]
    UnsupportedEnctype { enctype: String },
    #[error("the leave form points off the ERP origin; refusing to submit there")]
    OffPinAction,
    #[error(
        "the form under Hostel Leave Apply looks payment-shaped ({what}); payment is never done in this app — nothing was submitted"
    )]
    PaymentLikeForm { what: String },
    #[error(
        "field '{name}' is a {input_type} field this app cannot collect{required_note}; nothing was submitted"
    )]
    UnknownFieldType {
        name: String,
        input_type: String,
        required_note: &'static str,
    },
    #[error(
        "a field ({label}) has no name to submit under; refusing to silently drop it — nothing was submitted"
    )]
    UnnamedField { label: String },
    #[error(
        "field name '{name}' appears more than once outside a radio/checkbox group; refusing to guess"
    )]
    DuplicateField { name: String },
    #[error(
        "date field '{name}' does not print its date format; refusing to guess dd/mm vs mm/dd — nothing was submitted"
    )]
    UnknownDateFormat { name: String },
    #[error(
        "date field '{name}' is prefilled in a format the page does not print; refusing to guess"
    )]
    InvalidPrefilledDate { name: String },
    #[error("the leave form has no submit control this app can use; nothing was submitted")]
    NoSubmitControl,
    #[error(
        "a control overrides the leave form's action/method/enctype/target; refusing to guess — nothing was submitted"
    )]
    SubmitOverride,
    #[error(
        "the leave form has {count} submit controls; refusing to guess which one applies the leave — nothing was submitted"
    )]
    MultipleSubmitControls { count: usize },
    #[error("field '{name}' offers no options to choose from; nothing was submitted")]
    EmptyOptions { name: String },
    #[error("your ERP sign-in expired; sign in again — nothing was submitted")]
    SessionExpired,
    #[error("demo mode cannot submit a hostel leave application")]
    DemoDisabled,
    #[error("submitting is turned off in MITAOE Mate for now; nothing was submitted")]
    SubmitDisabled,
    #[error("'{name}' is not a field on the served leave form")]
    UnknownInputField { name: String },
    #[error("'{name}' is printed by the ERP and cannot be changed in the app")]
    NotEditable { name: String },
    #[error("check the form: {problems}")]
    Validation { problems: String },
    #[error("the form changed after confirmation was prepared; review and confirm again")]
    StaleConfirmation,
    #[error("this leave application was already submitted; it cannot be submitted twice")]
    AlreadySubmitted,
    #[error(
        "the application may have reached the ERP but the result is unknown ({reason}); do not submit again — check the leave status on the ERP"
    )]
    OutcomeUnknown { reason: String },
    #[error(
        "the ERP did not accept the application (HTTP {status}); reopen the form to see its message"
    )]
    RejectedByErp { status: u16 },
    #[error("the request never reached the ERP; nothing was submitted — you can confirm again")]
    NeverSent,
    #[error("the ERP answered HTTP {status} for the hostel leave page")]
    HttpStatus { status: u16 },
    #[error("the hostel leave page could not be read; nothing was submitted")]
    PageUnreadable,
}

// ---- discovery ---------------------------------------------------

#[derive(Default)]
struct RawForm {
    action: Option<String>,
    method: Option<String>,
    enctype: Option<String>,
    id: String,
    name: String,
    class: String,
    fields: Vec<RawField>,
    submits: Vec<RawSubmit>,
}

#[derive(Clone)]
struct RawSubmit {
    name: Option<String>,
    value: String,
    label: Option<String>,
    disabled: bool,
    /// formaction/formmethod/formenctype/formtarget/form present.
    override_attr: bool,
}

#[derive(Clone)]
struct RawField {
    /// Served control: input type (lowercased), `select`, `textarea`.
    control: String,
    name: Option<String>,
    id: Option<String>,
    label: Option<String>,
    preceding_text: Option<String>,
    placeholder: Option<String>,
    title: Option<String>,
    value: String,
    checked: bool,
    required: bool,
    disabled: bool,
    readonly: bool,
    multiple: bool,
    max_length: Option<usize>,
    pattern: Option<String>,
    min: Option<String>,
    max: Option<String>,
    step: Option<String>,
    options: Vec<FieldOption>,
    /// Text printed right after a radio/checkbox (its usual label).
    following_text: Option<String>,
    /// `form` attribute present: browser ownership differs.
    override_attr: bool,
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn attr_flag(event: &Event, key: &str) -> bool {
    event.attr(key).is_some()
}

/// Discover the leave form from the served page, verbatim.
/// `page_url` is where the page came from (action resolution).
/// Every unknown is a named refusal — see module docs.
pub fn discover_form(
    html: &str,
    page_url: &str,
    origin: &Origin,
) -> Result<HostelLeaveForm, HostelLeaveError> {
    if html.len() > MAX_RESPONSE_BODY_BYTES {
        return Err(HostelLeaveError::PageUnreadable);
    }
    if page_has_login_form(html) {
        return Err(HostelLeaveError::SessionExpired);
    }
    let events = scan(html);
    // <label for="id">text</label> associations, page-wide.
    let mut labels_for: BTreeMap<String, String> = BTreeMap::new();
    let mut label_stack: Vec<(Option<String>, String)> = Vec::new();
    let mut forms: Vec<RawForm> = Vec::new();
    let mut current: Option<RawForm> = None;
    let mut last_text: Option<String> = None;
    // Open select/textarea/button being collected.
    let mut open_select: Option<RawField> = None;
    let mut open_option: Option<FieldOption> = None;
    let mut open_textarea: Option<RawField> = None;
    let mut open_button: Option<(RawSubmit, bool)> = None; // (submit, is_submit_type)
    // Radio/checkbox awaiting its following-text label:
    // (form field index) into current form's fields.
    let mut awaiting_following: Option<usize> = None;
    let mut fieldset_disabled: Vec<bool> = Vec::new();
    let mut optgroup_disabled = 0usize;

    for event in &events {
        match event {
            Event::StartTag { name, .. } if name == "fieldset" => {
                fieldset_disabled.push(attr_flag(event, "disabled"));
            }
            Event::EndTag { name } if name == "fieldset" => {
                fieldset_disabled.pop();
            }
            Event::StartTag { name, .. } if name == "optgroup" => {
                if attr_flag(event, "disabled") {
                    optgroup_disabled += 1;
                }
            }
            Event::EndTag { name } if name == "optgroup" => {
                optgroup_disabled = optgroup_disabled.saturating_sub(1);
            }
            Event::StartTag { name, .. } if name == "label" => {
                label_stack.push((event.attr("for").map(str::to_string), String::new()));
            }
            Event::EndTag { name } if name == "label" => {
                if let Some((for_id, text)) = label_stack.pop() {
                    let text = collapse(&text);
                    if let Some(for_id) = for_id
                        && !text.is_empty()
                    {
                        labels_for.entry(for_id).or_insert(text);
                    }
                }
            }
            Event::StartTag { name, .. } if name == "form" && current.is_none() => {
                current = Some(RawForm {
                    action: event.attr("action").map(str::to_string),
                    method: event.attr("method").map(str::to_string),
                    enctype: event.attr("enctype").map(str::to_string),
                    id: event.attr("id").unwrap_or_default().to_string(),
                    name: event.attr("name").unwrap_or_default().to_string(),
                    class: event.attr("class").unwrap_or_default().to_string(),
                    ..RawForm::default()
                });
                last_text = None;
                awaiting_following = None;
            }
            Event::EndTag { name } if name == "form" => {
                // Flush controls left open at </form> into THIS
                // form; leaking them into the next form would
                // submit another form's field.
                if let (Some(form), Some(mut select)) = (current.as_mut(), open_select.take()) {
                    if let Some(option) = open_option.take() {
                        select.options.push(option);
                    }
                    for option in &mut select.options {
                        option.label = collapse(&option.label);
                        if option.value == "\u{0}text-is-value" {
                            option.value = option.label.clone();
                        }
                    }
                    form.fields.push(select);
                }
                open_option = None;
                if let (Some(form), Some(textarea)) = (current.as_mut(), open_textarea.take()) {
                    form.fields.push(textarea);
                }
                if let (Some(form), Some((submit, is_submit))) =
                    (current.as_mut(), open_button.take())
                    && is_submit
                {
                    form.submits.push(submit);
                }
                if let Some(form) = current.take() {
                    forms.push(form);
                }
                awaiting_following = None;
            }
            Event::StartTag { name, .. } if name == "input" => {
                let Some(form) = current.as_mut() else {
                    continue;
                };
                let input_type = event.attr("type").unwrap_or("text").to_ascii_lowercase();
                match input_type.as_str() {
                    "submit" => {
                        form.submits.push(RawSubmit {
                            name: event.attr("name").map(str::to_string),
                            value: event.attr("value").unwrap_or_default().to_string(),
                            label: event
                                .attr("value")
                                .map(collapse)
                                .filter(|label| !label.is_empty()),
                            disabled: attr_flag(event, "disabled"),
                            override_attr: [
                                "formaction",
                                "formmethod",
                                "formenctype",
                                "formtarget",
                                "form",
                            ]
                            .iter()
                            .any(|attr| event.attr(attr).is_some()),
                        });
                        awaiting_following = None;
                    }
                    "reset" | "button" => {
                        awaiting_following = None;
                    }
                    _ => {
                        let wrapping = label_stack
                            .last()
                            .map(|(_, text)| collapse(text))
                            .filter(|text| !text.is_empty());
                        let field = RawField {
                            control: input_type.clone(),
                            name: event.attr("name").map(str::to_string),
                            id: event.attr("id").map(str::to_string),
                            label: event
                                .attr("aria-label")
                                .map(collapse)
                                .filter(|label| !label.is_empty())
                                .or(wrapping),
                            preceding_text: last_text.clone(),
                            placeholder: event.attr("placeholder").map(str::to_string),
                            title: event.attr("title").map(str::to_string),
                            value: event.attr("value").unwrap_or_default().to_string(),
                            checked: attr_flag(event, "checked"),
                            required: attr_flag(event, "required")
                                || event
                                    .attr("aria-required")
                                    .is_some_and(|v| v.eq_ignore_ascii_case("true")),
                            disabled: attr_flag(event, "disabled")
                                || fieldset_disabled.iter().any(|d| *d),
                            readonly: attr_flag(event, "readonly"),
                            multiple: false,
                            max_length: event
                                .attr("maxlength")
                                .and_then(|v| v.parse::<usize>().ok()),
                            pattern: event.attr("pattern").map(str::to_string),
                            min: event.attr("min").map(str::to_string),
                            max: event.attr("max").map(str::to_string),
                            step: event.attr("step").map(str::to_string),
                            options: Vec::new(),
                            following_text: None,
                            override_attr: event.attr("form").is_some(),
                        };
                        form.fields.push(field);
                        awaiting_following = if matches!(input_type.as_str(), "radio" | "checkbox")
                        {
                            Some(form.fields.len() - 1)
                        } else {
                            None
                        };
                    }
                }
            }
            Event::StartTag { name, .. } if name == "select" => {
                if current.is_some() {
                    let wrapping = label_stack
                        .last()
                        .map(|(_, text)| collapse(text))
                        .filter(|text| !text.is_empty());
                    open_select = Some(RawField {
                        control: "select".to_string(),
                        name: event.attr("name").map(str::to_string),
                        id: event.attr("id").map(str::to_string),
                        label: event
                            .attr("aria-label")
                            .map(collapse)
                            .filter(|label| !label.is_empty())
                            .or(wrapping),
                        preceding_text: last_text.clone(),
                        placeholder: None,
                        title: event.attr("title").map(str::to_string),
                        value: String::new(),
                        checked: false,
                        required: attr_flag(event, "required")
                            || event
                                .attr("aria-required")
                                .is_some_and(|v| v.eq_ignore_ascii_case("true")),
                        disabled: attr_flag(event, "disabled")
                            || fieldset_disabled.iter().any(|d| *d),
                        readonly: false,
                        multiple: attr_flag(event, "multiple"),
                        max_length: None,
                        pattern: None,
                        min: None,
                        max: None,
                        step: None,
                        options: Vec::new(),
                        following_text: None,
                        override_attr: event.attr("form").is_some(),
                    });
                }
                awaiting_following = None;
            }
            Event::StartTag { name, .. } if name == "option" => {
                if open_select.is_some() {
                    if let (Some(select), Some(option)) = (open_select.as_mut(), open_option.take())
                    {
                        select.options.push(option);
                    }
                    open_option = Some(FieldOption {
                        value: event.attr("value").unwrap_or_default().to_string(),
                        label: String::new(),
                        selected: attr_flag(event, "selected"),
                        disabled: attr_flag(event, "disabled") || optgroup_disabled > 0,
                    });
                    // Remember whether a value attribute was served:
                    // without one, the option text is the value.
                    if event.attr("value").is_none()
                        && let Some(option) = open_option.as_mut()
                    {
                        option.value = "\u{0}text-is-value".to_string();
                    }
                }
            }
            Event::EndTag { name } if name == "option" => {
                if let (Some(select), Some(option)) = (open_select.as_mut(), open_option.take()) {
                    select.options.push(option);
                }
            }
            Event::EndTag { name } if name == "select" => {
                if let (Some(select), Some(option)) = (open_select.as_mut(), open_option.take()) {
                    select.options.push(option);
                }
                if let (Some(form), Some(mut select)) = (current.as_mut(), open_select.take()) {
                    for option in &mut select.options {
                        option.label = collapse(&option.label);
                        if option.value == "\u{0}text-is-value" {
                            option.value = option.label.clone();
                        }
                    }
                    form.fields.push(select);
                }
            }
            Event::StartTag { name, .. } if name == "textarea" => {
                if current.is_some() {
                    let wrapping = label_stack
                        .last()
                        .map(|(_, text)| collapse(text))
                        .filter(|text| !text.is_empty());
                    open_textarea = Some(RawField {
                        control: "textarea".to_string(),
                        name: event.attr("name").map(str::to_string),
                        id: event.attr("id").map(str::to_string),
                        label: event
                            .attr("aria-label")
                            .map(collapse)
                            .filter(|label| !label.is_empty())
                            .or(wrapping),
                        preceding_text: last_text.clone(),
                        placeholder: event.attr("placeholder").map(str::to_string),
                        title: event.attr("title").map(str::to_string),
                        value: String::new(),
                        checked: false,
                        required: attr_flag(event, "required")
                            || event
                                .attr("aria-required")
                                .is_some_and(|v| v.eq_ignore_ascii_case("true")),
                        disabled: attr_flag(event, "disabled")
                            || fieldset_disabled.iter().any(|d| *d),
                        readonly: attr_flag(event, "readonly"),
                        multiple: false,
                        max_length: event
                            .attr("maxlength")
                            .and_then(|v| v.parse::<usize>().ok()),
                        pattern: None,
                        min: None,
                        max: None,
                        step: None,
                        options: Vec::new(),
                        following_text: None,
                        override_attr: event.attr("form").is_some(),
                    });
                }
                awaiting_following = None;
            }
            Event::EndTag { name } if name == "textarea" => {
                if let (Some(form), Some(textarea)) = (current.as_mut(), open_textarea.take()) {
                    form.fields.push(textarea);
                }
            }
            Event::StartTag { name, .. } if name == "button" => {
                if current.is_some() {
                    // A <button> without type submits (HTML default).
                    let button_type = event
                        .attr("type")
                        .unwrap_or("submit")
                        .trim()
                        .to_ascii_lowercase();
                    open_button = Some((
                        RawSubmit {
                            name: event.attr("name").map(str::to_string),
                            value: event.attr("value").unwrap_or_default().to_string(),
                            label: None,
                            disabled: attr_flag(event, "disabled"),
                            override_attr: [
                                "formaction",
                                "formmethod",
                                "formenctype",
                                "formtarget",
                                "form",
                            ]
                            .iter()
                            .any(|attr| event.attr(attr).is_some()),
                        },
                        !matches!(button_type.as_str(), "button" | "reset" | "menu"),
                    ));
                }
                awaiting_following = None;
            }
            Event::EndTag { name } if name == "button" => {
                if let (Some(form), Some((mut submit, is_submit))) =
                    (current.as_mut(), open_button.take())
                    && is_submit
                {
                    submit.label = submit
                        .label
                        .map(|label| collapse(&label))
                        .filter(|label| !label.is_empty());
                    form.submits.push(submit);
                }
            }
            Event::Text(text) => {
                let collapsed = collapse(text);
                if let Some((_, label_text)) = label_stack.last_mut()
                    && label_text.len() < 2_048
                {
                    label_text.push_str(text);
                    label_text.push(' ');
                }
                if let Some(option) = open_option.as_mut() {
                    if option.label.len() < 2_048 {
                        option.label.push_str(text);
                        option.label.push(' ');
                    }
                    continue;
                }
                if let Some(textarea) = open_textarea.as_mut() {
                    if textarea.value.len() < 10_001 {
                        textarea.value.push_str(text);
                    }
                    continue;
                }
                if let Some((submit, _)) = open_button.as_mut() {
                    let label = submit.label.get_or_insert_with(String::new);
                    label.push_str(text);
                    label.push(' ');
                    continue;
                }
                if collapsed.is_empty() {
                    continue;
                }
                if let Some(index) = awaiting_following.take()
                    && let Some(form) = current.as_mut()
                    && let Some(field) = form.fields.get_mut(index)
                    && field.following_text.is_none()
                {
                    field.following_text = Some(collapsed.clone());
                }
                if collapsed.chars().count() <= 160 {
                    last_text = Some(collapsed);
                }
            }
            Event::StartTag { .. } => {
                // Any other tag ends the "text right after the
                // checkbox" window.
                if !event.is_start("br") {
                    awaiting_following = None;
                }
            }
            Event::EndTag { .. } => {}
        }
    }
    if let Some(form) = current.take() {
        forms.push(form);
    }
    // Attach <label for> associations now that all are known.
    for form in &mut forms {
        for field in &mut form.fields {
            if field.label.is_none()
                && let Some(id) = &field.id
                && let Some(label) = labels_for.get(id)
            {
                field.label = Some(label.clone());
            }
        }
    }

    // Candidate: a POST form with at least one editable field and
    // a submit control. Exactly one, or loud.
    let is_candidate = |form: &RawForm| {
        form.method
            .as_deref()
            .is_some_and(|method| method.eq_ignore_ascii_case("post"))
            && form
                .fields
                .iter()
                .any(|field| field.control != "hidden" && !field.disabled)
            && form.submits.iter().any(|submit| !submit.disabled)
    };
    let candidates: Vec<&RawForm> = forms.iter().filter(|form| is_candidate(form)).collect();
    let raw = match candidates.len() {
        1 => candidates
            .first()
            .copied()
            .ok_or(HostelLeaveError::NoForm)?,
        0 => {
            // Diagnose loudly instead of a bare "no form".
            let editable = forms.iter().find(|form| {
                form.fields
                    .iter()
                    .any(|field| field.control != "hidden" && !field.disabled)
            });
            return Err(match editable {
                Some(form)
                    if !form
                        .method
                        .as_deref()
                        .is_some_and(|method| method.eq_ignore_ascii_case("post")) =>
                {
                    HostelLeaveError::NotPost
                }
                Some(form) if form.submits.iter().all(|submit| submit.disabled) => {
                    HostelLeaveError::NoSubmitControl
                }
                _ => HostelLeaveError::NoForm,
            });
        }
        count => return Err(HostelLeaveError::AmbiguousForm { count }),
    };

    if raw.fields.len() > 256 || raw.fields.iter().any(|field| field.options.len() > 512) {
        return Err(HostelLeaveError::PageUnreadable);
    }
    if raw.fields.iter().any(|field| field.override_attr)
        || raw.submits.iter().any(|submit| submit.override_attr)
    {
        return Err(HostelLeaveError::SubmitOverride);
    }
    if let Some(enctype) = &raw.enctype {
        let enctype = enctype.trim().to_ascii_lowercase();
        if !enctype.is_empty() && enctype != "application/x-www-form-urlencoded" {
            return Err(HostelLeaveError::UnsupportedEnctype { enctype });
        }
    }
    let enabled_submits: Vec<&RawSubmit> = raw
        .submits
        .iter()
        .filter(|submit| !submit.disabled)
        .collect();
    if enabled_submits.len() > 1 {
        return Err(HostelLeaveError::MultipleSubmitControls {
            count: enabled_submits.len(),
        });
    }
    let submit = enabled_submits
        .first()
        .map(|submit| (*submit).clone())
        .ok_or(HostelLeaveError::NoSubmitControl)?;

    // Action: missing/empty submits to the page itself (browser
    // semantics); anything else must resolve on-pin.
    let action = match raw.action.as_deref().map(str::trim) {
        None | Some("") => origin
            .resolve(page_url, page_url)
            .ok_or(HostelLeaveError::OffPinAction)?,
        Some(action) => origin
            .resolve(page_url, action)
            .ok_or(HostelLeaveError::OffPinAction)?,
    };
    payment_guard(&action, raw, &submit)?;

    let fields = build_fields(raw)?;
    Ok(HostelLeaveForm {
        action,
        page_url: page_url.to_string(),
        fields,
        submit: submit.name.map(|name| (name, submit.value)),
        submit_label: submit.label,
    })
}

/// Payment-never guard, scoped to the form itself (the page menu
/// legitimately prints "Online Payment" on every page, so page
/// text is never the signal). If the form served under the leave
/// label is payment-shaped, refuse: fees/payment are out of the
/// app permanently.
fn payment_guard(action: &str, raw: &RawForm, submit: &RawSubmit) -> Result<(), HostelLeaveError> {
    const NEEDLES: &[&str] = &[
        "payment",
        "paynow",
        "pay now",
        "checkout",
        "hdfc",
        "cardnumber",
        "card number",
        "cvv",
        "amount",
        "hostel fee",
        "hostel fees",
        "fees payable",
        "payable amount",
    ];
    let mut haystacks: Vec<String> = vec![
        action.to_ascii_lowercase(),
        raw.id.to_ascii_lowercase(),
        raw.name.to_ascii_lowercase(),
        raw.class.to_ascii_lowercase(),
        submit
            .label
            .clone()
            .unwrap_or_default()
            .to_ascii_lowercase(),
        submit.name.clone().unwrap_or_default().to_ascii_lowercase(),
    ];
    for field in &raw.fields {
        haystacks.push(field.name.clone().unwrap_or_default().to_ascii_lowercase());
        haystacks.push(field.label.clone().unwrap_or_default().to_ascii_lowercase());
        haystacks.push(
            field
                .preceding_text
                .clone()
                .unwrap_or_default()
                .to_ascii_lowercase(),
        );
    }
    for haystack in &haystacks {
        for needle in NEEDLES {
            if haystack.contains(needle) {
                return Err(HostelLeaveError::PaymentLikeForm {
                    what: (*needle).to_string(),
                });
            }
        }
    }
    Ok(())
}

/// Turn raw controls into verbatim fields: group radio/checkbox
/// controls by name, classify kinds, read printed date formats,
/// refuse unknowns loudly.
fn build_fields(raw: &RawForm) -> Result<Vec<HostelLeaveField>, HostelLeaveError> {
    let mut fields: Vec<HostelLeaveField> = Vec::new();
    for control in &raw.fields {
        let required = control.required
            || control
                .label
                .as_deref()
                .is_some_and(|label| label.contains('*'))
            || control
                .preceding_text
                .as_deref()
                .is_some_and(|text| text.contains('*'));
        // Radio/checkbox controls merge into their group field.
        if matches!(control.control.as_str(), "radio" | "checkbox") {
            let name = named(control, required)?;
            if fields.iter().any(|field| {
                field.name == name
                    && !matches!(
                        field.kind,
                        FieldKind::RadioGroup
                            | FieldKind::CheckboxGroup
                            | FieldKind::SingleCheckbox
                            | FieldKind::Hidden
                    )
            }) {
                return Err(HostelLeaveError::DuplicateField { name });
            }
            let value = if control.value.is_empty() {
                "on".to_string()
            } else {
                control.value.clone()
            };
            let option_label = control
                .label
                .clone()
                .or_else(|| control.following_text.clone())
                .unwrap_or_else(|| value.clone());
            if let Some(group) = fields.iter_mut().find(|field| {
                field.name == name
                    && matches!(
                        field.kind,
                        FieldKind::RadioGroup
                            | FieldKind::CheckboxGroup
                            | FieldKind::SingleCheckbox
                    )
            }) {
                // A second checkbox with the same name turns a
                // single checkbox into a group.
                if group.kind == FieldKind::SingleCheckbox && control.control == "checkbox" {
                    group.kind = FieldKind::CheckboxGroup;
                }
                if group.kind == FieldKind::RadioGroup && control.control != "radio" {
                    return Err(HostelLeaveError::DuplicateField { name });
                }
                if matches!(
                    group.kind,
                    FieldKind::CheckboxGroup | FieldKind::SingleCheckbox
                ) && control.control != "checkbox"
                {
                    return Err(HostelLeaveError::DuplicateField { name });
                }
                group.required = group.required || required;
                group.disabled = group.disabled && control.disabled;
                group.options.push(FieldOption {
                    value: value.clone(),
                    label: option_label,
                    selected: control.checked,
                    disabled: control.disabled,
                });
                if control.checked {
                    if group.kind == FieldKind::RadioGroup {
                        // Last checked wins in a browser; keeping
                        // both would fail validation on a form the
                        // ERP itself served.
                        group.prefilled = vec![value];
                    } else {
                        group.prefilled.push(value);
                    }
                }
                continue;
            }
            fields.push(HostelLeaveField {
                name,
                id: control.id.clone(),
                label: if control.control == "radio" {
                    control.preceding_text.clone()
                } else {
                    None
                },
                preceding_text: control.preceding_text.clone(),
                placeholder: None,
                kind: if control.control == "radio" {
                    FieldKind::RadioGroup
                } else {
                    FieldKind::SingleCheckbox
                },
                required,
                disabled: control.disabled,
                readonly: false,
                prefilled: if control.checked {
                    vec![value.clone()]
                } else {
                    Vec::new()
                },
                prefilled_printed: None,
                options: vec![FieldOption {
                    value,
                    label: option_label,
                    selected: control.checked,
                    disabled: control.disabled,
                }],
                max_length: None,
                pattern: None,
                min: None,
                max: None,
                step: None,
            });
            continue;
        }

        let name = named(control, required)?;
        if control.control != "hidden"
            && fields
                .iter()
                .any(|field| field.name == name && field.kind != FieldKind::Hidden)
        {
            return Err(HostelLeaveError::DuplicateField { name });
        }
        let field = build_single_field(control, name, required)?;
        fields.push(field);
    }
    // A checkbox group label: the printed text before the group.
    for field in &mut fields {
        if field.kind == FieldKind::CheckboxGroup && field.label.is_none() {
            field.label = field.preceding_text.clone();
        }
        if matches!(
            field.kind,
            FieldKind::Select { .. } | FieldKind::RadioGroup | FieldKind::CheckboxGroup
        ) && field.options.is_empty()
        {
            return Err(HostelLeaveError::EmptyOptions {
                name: field.name.clone(),
            });
        }
    }
    Ok(fields)
}

fn named(control: &RawField, _required: bool) -> Result<String, HostelLeaveError> {
    // An unnamed control cannot travel in a POST. Browsers skip
    // it silently; we refuse loudly instead — silently dropping a
    // served field is how a required-by-JS field goes missing.
    match control.name.as_deref().map(str::trim) {
        Some(name) if !name.is_empty() => Ok(name.to_string()),
        _ => Err(HostelLeaveError::UnnamedField {
            label: control
                .label
                .clone()
                .or_else(|| control.preceding_text.clone())
                .unwrap_or_else(|| control.control.clone()),
        }),
    }
}

fn build_single_field(
    control: &RawField,
    name: String,
    required: bool,
) -> Result<HostelLeaveField, HostelLeaveError> {
    // Captcha/OTP/password inside a leave form: we cannot collect
    // them honestly (no image seam, no credential in a leave
    // form), so they are loud unknowns, required or not.
    let hint = format!(
        "{} {} {}",
        name,
        control.id.clone().unwrap_or_default(),
        control.label.clone().unwrap_or_default()
    )
    .to_ascii_lowercase();
    let unknown = |input_type: &str| HostelLeaveError::UnknownFieldType {
        name: name.clone(),
        input_type: input_type.to_string(),
        required_note: if required { " (it is required)" } else { "" },
    };
    if hint.contains("captcha") {
        return Err(unknown("captcha"));
    }
    // Token-shaped only: "footprint" contains "otp".
    if hint
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|token| token == "otp" || token.starts_with("otp") || token.ends_with("otp"))
    {
        return Err(unknown("otp"));
    }

    let mut prefilled: Vec<String> = Vec::new();
    let mut prefilled_printed: Option<String> = None;
    let kind = match control.control.as_str() {
        "hidden" => {
            prefilled.push(control.value.clone());
            FieldKind::Hidden
        }
        "textarea" => {
            if !control.value.trim().is_empty() {
                prefilled.push(control.value.trim().to_string());
            }
            FieldKind::Multiline
        }
        "select" => {
            for option in &control.options {
                if option.selected && !option.disabled && !option.value.is_empty() {
                    prefilled.push(option.value.clone());
                }
            }
            if !control.multiple && prefilled.len() > 1 {
                // Single-select: last selected wins in a browser.
                prefilled = vec![prefilled.last().cloned().unwrap_or_default()];
            }
            // Browser semantics: a single select with nothing
            // marked selected submits its first enabled option.
            // When an option IS marked selected — even a disabled
            // or blank placeholder — that is the served choice;
            // falling back to the first enabled option would
            // apply for leave with a value nobody picked.
            if prefilled.is_empty()
                && !control.multiple
                && !control.options.iter().any(|option| option.selected)
                && let Some(first) = control
                    .options
                    .iter()
                    .find(|option| !option.disabled && !option.value.is_empty())
            {
                prefilled.push(first.value.clone());
            }
            FieldKind::Select {
                multiple: control.multiple,
            }
        }
        "date" => {
            let format = DateFormat::iso();
            if !control.value.trim().is_empty() {
                let parsed = parse_iso_date(&control.value)
                    .ok_or_else(|| HostelLeaveError::InvalidPrefilledDate { name: name.clone() })?;
                prefilled_printed = Some(control.value.trim().to_string());
                prefilled.push(format!("{:04}-{:02}-{:02}", parsed.0, parsed.1, parsed.2));
            }
            FieldKind::Date(format)
        }
        "time" => {
            if !control.value.trim().is_empty() {
                prefilled.push(control.value.trim().to_string());
            }
            FieldKind::Time
        }
        "number" => {
            if !control.value.trim().is_empty() {
                prefilled.push(control.value.trim().to_string());
            }
            FieldKind::Number
        }
        "email" => {
            if !control.value.is_empty() {
                prefilled.push(control.value.clone());
            }
            FieldKind::Email
        }
        "tel" => {
            if !control.value.is_empty() {
                prefilled.push(control.value.clone());
            }
            FieldKind::Tel
        }
        "url" => {
            if !control.value.is_empty() {
                prefilled.push(control.value.clone());
            }
            FieldKind::Url
        }
        "text" | "search" | "" => {
            // Date-like? The page must print the format.
            let printed = control
                .placeholder
                .as_deref()
                .and_then(date_format_from_hint)
                .or_else(|| control.label.as_deref().and_then(date_format_from_hint))
                .or_else(|| control.title.as_deref().and_then(date_format_from_hint))
                .or_else(|| {
                    control
                        .preceding_text
                        .as_deref()
                        .and_then(date_format_from_hint)
                });
            // Whole-word "date" only: "candidate"/"update" are
            // not date fields.
            let says_date = |text: &str| {
                // Whole-word "date", camelCase split too:
                // `txtFromDate` is a date field even when its
                // printed label is just "From".
                let mut spaced = String::new();
                let mut prev_lower = false;
                for c in text.chars() {
                    if c.is_ascii_uppercase() && prev_lower {
                        spaced.push(' ');
                    }
                    prev_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
                    spaced.push(c);
                }
                spaced
                    .to_ascii_lowercase()
                    .split(|c: char| !c.is_ascii_alphanumeric())
                    .any(|token| token == "date" || token == "dates")
            };
            let date_like = printed.is_some()
                || says_date(&hint)
                || control.label.as_deref().is_some_and(says_date)
                || control.preceding_text.as_deref().is_some_and(says_date);
            if date_like {
                let format = match printed {
                    Some(format) => format,
                    None => date_format_from_value(&control.value).ok_or_else(|| {
                        HostelLeaveError::UnknownDateFormat { name: name.clone() }
                    })?,
                };
                if !control.value.trim().is_empty() {
                    let parsed = format.parse_printed(&control.value).ok_or_else(|| {
                        HostelLeaveError::InvalidPrefilledDate { name: name.clone() }
                    })?;
                    prefilled_printed = Some(control.value.trim().to_string());
                    prefilled.push(format!("{:04}-{:02}-{:02}", parsed.0, parsed.1, parsed.2));
                }
                FieldKind::Date(format)
            } else {
                if !control.value.is_empty() {
                    prefilled.push(control.value.clone());
                }
                FieldKind::Text
            }
        }
        other => return Err(unknown(other)),
    };

    Ok(HostelLeaveField {
        name,
        id: control.id.clone(),
        label: control.label.clone(),
        preceding_text: control.preceding_text.clone(),
        placeholder: control.placeholder.clone(),
        kind,
        required,
        disabled: control.disabled,
        readonly: control.readonly,
        prefilled,
        prefilled_printed,
        options: control.options.clone(),
        max_length: control.max_length,
        pattern: control.pattern.clone(),
        min: control.min.clone(),
        max: control.max.clone(),
        step: control.step.clone(),
    })
}

// ---- flow: edit → confirm → one POST ------------------------------

/// Where the flow stands. Terminal states (`Submitted`,
/// `Rejected`, `OutcomeUnknown`) accept no further confirm: a
/// fresh application starts from a fresh form fetch, so a stale
/// hidden token can never be replayed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowState {
    Editing,
    AwaitingConfirmation,
    Submitting,
    Submitted,
    Rejected,
    OutcomeUnknown,
}

/// One confirmation-summary row: the served label and the value
/// as the student will send it (option labels verbatim; a date
/// shows ISO plus the printed format it travels in). Hidden
/// fields never appear as rows — only their count is shown.
#[derive(Clone, PartialEq, Eq)]
pub struct SummaryRow {
    pub label: String,
    pub display: String,
}

impl fmt::Debug for SummaryRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SummaryRow")
            .field("label", &self.label)
            .field("display_chars", &self.display.chars().count())
            .finish()
    }
}

/// The confirmation the UI shows before the one POST.
#[derive(Clone, PartialEq, Eq)]
pub struct ConfirmationSummary {
    pub rows: Vec<SummaryRow>,
    pub hidden_field_count: usize,
    pub submit_label: Option<String>,
}

impl fmt::Debug for ConfirmationSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConfirmationSummary")
            .field("rows", &self.rows)
            .field("hidden_field_count", &self.hidden_field_count)
            .field("submit_label", &self.submit_label)
            .finish()
    }
}

/// Move-only proof that the student confirmed this exact
/// prepared submission. Consumed by [`submit`]; cannot be
/// cloned, and editing the draft invalidates it by generation.
pub struct ConfirmationPermit {
    generation: u64,
    fingerprint: u64,
}

impl fmt::Debug for ConfirmationPermit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConfirmationPermit")
            .field("generation", &self.generation)
            .finish_non_exhaustive()
    }
}

struct Prepared {
    pairs: Vec<(String, String)>,
    fingerprint: u64,
}

/// The UI-facing flow. Owns the discovered form and the draft
/// values (seeded from the served prefilled values); the screen
/// renders [`HostelLeaveForm::ui_fields`], writes edits through
/// [`Self::set_value`], shows [`Self::prepare`]'s summary, and
/// hands the permit to [`submit`] on the student's confirm tap.
pub struct HostelLeaveFlow {
    form: HostelLeaveForm,
    mode: HostelLeaveMode,
    values: BTreeMap<String, Vec<String>>,
    state: FlowState,
    generation: u64,
    prepared: Option<Prepared>,
    /// A permit is already minted for this preparation: minting
    /// a second would let a pre-minted permit submit again after
    /// a never-sent outcome without a fresh confirmation.
    permit_minted: Cell<bool>,
}

impl fmt::Debug for HostelLeaveFlow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HostelLeaveFlow")
            .field("mode", &self.mode)
            .field("state", &self.state)
            .field("form", &self.form)
            .finish_non_exhaustive()
    }
}

impl HostelLeaveFlow {
    pub fn new(form: HostelLeaveForm, mode: HostelLeaveMode) -> Self {
        let values = form
            .fields
            .iter()
            .filter(|field| field.editable())
            .map(|field| (field.name.clone(), field.prefilled.clone()))
            .collect();
        Self {
            form,
            mode,
            values,
            state: FlowState::Editing,
            generation: 0,
            prepared: None,
            permit_minted: Cell::new(false),
        }
    }

    pub fn form(&self) -> &HostelLeaveForm {
        &self.form
    }

    pub fn mode(&self) -> HostelLeaveMode {
        self.mode
    }

    pub fn state(&self) -> FlowState {
        self.state
    }

    pub fn values(&self, name: &str) -> &[String] {
        self.values.get(name).map_or(&[], Vec::as_slice)
    }

    /// Record a student edit. Date fields take ISO
    /// (`yyyy-mm-dd`) from the picker; choice fields take served
    /// option values verbatim. Editing after `prepare`
    /// invalidates the prepared confirmation.
    pub fn set_value(&mut self, name: &str, values: Vec<String>) -> Result<(), HostelLeaveError> {
        match self.state {
            FlowState::Editing | FlowState::AwaitingConfirmation => {}
            FlowState::Submitting => return Err(HostelLeaveError::AlreadySubmitted),
            FlowState::Submitted | FlowState::Rejected | FlowState::OutcomeUnknown => {
                return Err(HostelLeaveError::AlreadySubmitted);
            }
        }
        let field = self
            .form
            .field(name)
            .ok_or_else(|| HostelLeaveError::UnknownInputField {
                name: name.to_string(),
            })?;
        if !field.editable() {
            return Err(HostelLeaveError::NotEditable {
                name: name.to_string(),
            });
        }
        self.values.insert(name.to_string(), values);
        self.generation = self.generation.wrapping_add(1);
        self.prepared = None;
        self.permit_minted.set(false);
        self.state = FlowState::Editing;
        Ok(())
    }

    /// Validate the whole draft against the served form and
    /// build the confirmation summary + the exact POST pairs.
    /// Any problem is loud and nothing is sent. Required means
    /// required as served; a choice must be one of the served
    /// options verbatim; a date must be a real calendar date.
    pub fn prepare(&mut self) -> Result<ConfirmationSummary, HostelLeaveError> {
        match self.state {
            FlowState::Editing | FlowState::AwaitingConfirmation => {}
            _ => return Err(HostelLeaveError::AlreadySubmitted),
        }
        let mut problems: Vec<String> = Vec::new();
        let mut pairs: Vec<(String, String)> = Vec::new();
        let mut rows: Vec<SummaryRow> = Vec::new();
        for field in &self.form.fields {
            if field.disabled {
                continue; // browsers never submit disabled fields
            }
            if field.kind == FieldKind::Hidden {
                for value in &field.prefilled {
                    pairs.push((field.name.clone(), value.clone()));
                }
                continue;
            }
            let values: Vec<String> = if field.editable() {
                self.values.get(&field.name).cloned().unwrap_or_default()
            } else {
                field.prefilled.clone()
            };
            match validate_field(field, &values) {
                Ok((field_pairs, display)) => {
                    pairs.extend(field_pairs);
                    rows.push(SummaryRow {
                        label: field.display_label().to_string(),
                        display,
                    });
                }
                Err(problem) => problems.push(problem),
            }
        }
        if !problems.is_empty() {
            return Err(HostelLeaveError::Validation {
                problems: problems.join("; "),
            });
        }
        if let Some((name, value)) = &self.form.submit {
            pairs.push((name.clone(), value.clone()));
        }
        let fingerprint = fingerprint_pairs(&self.form.action, &pairs);
        self.prepared = Some(Prepared { pairs, fingerprint });
        self.permit_minted.set(false);
        self.state = FlowState::AwaitingConfirmation;
        Ok(ConfirmationSummary {
            rows,
            hidden_field_count: self.form.hidden_count(),
            submit_label: self.form.submit_label.clone(),
        })
    }

    /// The one permit for the prepared submission. Only in
    /// `AwaitingConfirmation`; the permit dies on any edit.
    pub fn confirmation_permit(&self) -> Result<ConfirmationPermit, HostelLeaveError> {
        match self.state {
            FlowState::AwaitingConfirmation => {
                if self.permit_minted.get() {
                    return Err(HostelLeaveError::StaleConfirmation);
                }
                let prepared = self
                    .prepared
                    .as_ref()
                    .ok_or(HostelLeaveError::StaleConfirmation)?;
                self.permit_minted.set(true);
                Ok(ConfirmationPermit {
                    generation: self.generation,
                    fingerprint: prepared.fingerprint,
                })
            }
            FlowState::Submitted
            | FlowState::Rejected
            | FlowState::OutcomeUnknown
            | FlowState::Submitting => Err(HostelLeaveError::AlreadySubmitted),
            FlowState::Editing => Err(HostelLeaveError::StaleConfirmation),
        }
    }
}

fn fingerprint_pairs(action: &str, pairs: &[(String, String)]) -> u64 {
    // FNV-1a over action + pairs: ties a permit to the exact
    // bytes it confirmed, without storing them anywhere new.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut mix = |bytes: &[u8]| {
        for byte in bytes {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    mix(action.as_bytes());
    for (name, value) in pairs {
        mix(name.as_bytes());
        mix(&[0]);
        mix(value.as_bytes());
        mix(&[0xff]);
    }
    hash
}

/// Validate one field's draft values; on success return the POST
/// pairs it contributes and its confirmation display text.
fn validate_field(
    field: &HostelLeaveField,
    values: &[String],
) -> Result<(Vec<(String, String)>, String), String> {
    let label = field.display_label();
    let required_problem = || format!("{label} is required");
    let single = |values: &[String]| -> Result<Option<String>, String> {
        match values.len() {
            0 => Ok(None),
            1 => Ok(values.first().cloned()),
            _ => Err(format!("{label} takes one value")),
        }
    };
    match &field.kind {
        FieldKind::Hidden => Ok((Vec::new(), String::new())),
        FieldKind::Text
        | FieldKind::Multiline
        | FieldKind::Email
        | FieldKind::Tel
        | FieldKind::Url => {
            let value = single(values)?.unwrap_or_default();
            if field.required && value.trim().is_empty() {
                return Err(required_problem());
            }
            if let Some(max) = field.max_length
                && value.chars().count() > max
            {
                return Err(format!(
                    "{label} is longer than the ERP allows ({max} characters)"
                ));
            }
            if field.pattern.is_some() && !field.readonly && !value.trim().is_empty() {
                // The page prints a pattern rule this code cannot
                // evaluate; submitting anyway would send a value
                // the browser would have blocked, with a summary
                // claiming it validated.
                return Err(format!(
                    "{label} carries a format rule the app cannot verify; submit on the ERP"
                ));
            }
            if field.kind == FieldKind::Email && !value.trim().is_empty() {
                let mut parts = value.trim().split('@');
                let (local, domain) = (parts.next(), parts.next());
                if parts.next().is_some()
                    || local.is_none_or(str::is_empty)
                    || domain
                        .is_none_or(|d| !d.contains('.') || d.starts_with('.') || d.ends_with('.'))
                {
                    return Err(format!("{label} does not look like an email address"));
                }
            }
            Ok((vec![(field.name.clone(), value.clone())], value))
        }
        FieldKind::Date(format) => {
            let value = single(values)?.unwrap_or_default();
            if value.trim().is_empty() {
                if field.required {
                    return Err(required_problem());
                }
                return Ok((vec![(field.name.clone(), String::new())], String::new()));
            }
            let (year, month, day) = parse_iso_date(&value)
                .ok_or_else(|| format!("{label} is not a real calendar date"))?;
            let iso = format!("{year:04}-{month:02}-{day:02}");
            if let Some(min) = field.min.as_deref().filter(|m| parse_iso_date(m).is_some())
                && iso.as_str() < min
            {
                return Err(format!("{label} must be on or after {min}"));
            }
            if let Some(max) = field.max.as_deref().filter(|m| parse_iso_date(m).is_some())
                && iso.as_str() > max
            {
                return Err(format!("{label} must be on or before {max}"));
            }
            let printed = format.render(year, month, day);
            let display = if printed == value.trim() {
                printed.clone()
            } else {
                format!("{} (sent as {printed})", value.trim())
            };
            Ok((vec![(field.name.clone(), printed)], display))
        }
        FieldKind::Time => {
            let value = single(values)?.unwrap_or_default();
            if value.trim().is_empty() {
                if field.required {
                    return Err(required_problem());
                }
                return Ok((vec![(field.name.clone(), String::new())], String::new()));
            }
            if !valid_time(value.trim()) {
                return Err(format!("{label} is not a valid time"));
            }
            Ok((vec![(field.name.clone(), value.clone())], value))
        }
        FieldKind::Number => {
            let value = single(values)?.unwrap_or_default();
            if value.trim().is_empty() {
                if field.required {
                    return Err(required_problem());
                }
                return Ok((vec![(field.name.clone(), String::new())], String::new()));
            }
            let number: f64 = value
                .trim()
                .parse()
                .map_err(|_| format!("{label} must be a number"))?;
            if !number.is_finite() {
                // "NaN"/"inf" parse as f64 but a browser number
                // field would never submit them.
                return Err(format!("{label} must be a number"));
            }
            if let Some(min) = field.min.as_deref().and_then(|m| m.parse::<f64>().ok())
                && number < min
            {
                return Err(format!("{label} must be at least {min}"));
            }
            if let Some(max) = field.max.as_deref().and_then(|m| m.parse::<f64>().ok())
                && number > max
            {
                return Err(format!("{label} must be at most {max}"));
            }
            if let Some(step) = field
                .step
                .as_deref()
                .and_then(|m| m.parse::<f64>().ok())
                .filter(|step| *step > 0.0)
            {
                let base = field
                    .min
                    .as_deref()
                    .and_then(|m| m.parse::<f64>().ok())
                    .unwrap_or(0.0);
                let steps = (number - base) / step;
                if (steps - steps.round()).abs() > 1e-9 {
                    return Err(format!("{label} must be in steps of {step}"));
                }
            }
            Ok((vec![(field.name.clone(), value.clone())], value))
        }
        FieldKind::Select { multiple } => {
            if !multiple && values.len() > 1 {
                return Err(format!("{label} takes one choice"));
            }
            let chosen: Vec<&String> = values.iter().filter(|v| !v.is_empty()).collect();
            if field.required && chosen.is_empty() {
                return Err(required_problem());
            }
            let mut pairs = Vec::new();
            let mut displays = Vec::new();
            if chosen.is_empty()
                && !multiple
                && field.options.iter().any(|option| option.value.is_empty())
            {
                pairs.push((field.name.clone(), String::new()));
            }
            for value in chosen {
                if pairs
                    .iter()
                    .any(|(_, sent): &(String, String)| sent == value)
                {
                    return Err(format!("{label}: duplicate choice"));
                }
                let option = field
                    .options
                    .iter()
                    .find(|option| &option.value == value)
                    .ok_or_else(|| format!("{label}: that choice is not offered by the ERP"))?;
                if option.disabled {
                    return Err(format!("{label}: that choice is disabled by the ERP"));
                }
                pairs.push((field.name.clone(), value.clone()));
                displays.push(option.label.clone());
            }
            Ok((pairs, displays.join(", ")))
        }
        FieldKind::RadioGroup => {
            let value = single(values)?;
            match value {
                None => {
                    if field.required {
                        Err(required_problem())
                    } else {
                        Ok((Vec::new(), String::new()))
                    }
                }
                Some(value) => {
                    let option = field
                        .options
                        .iter()
                        .find(|option| option.value == value)
                        .ok_or_else(|| format!("{label}: that choice is not offered by the ERP"))?;
                    if option.disabled {
                        return Err(format!("{label}: that choice is disabled by the ERP"));
                    }
                    Ok((vec![(field.name.clone(), value)], option.label.clone()))
                }
            }
        }
        FieldKind::CheckboxGroup => {
            if field.required && values.is_empty() {
                return Err(required_problem());
            }
            let mut pairs = Vec::new();
            let mut displays = Vec::new();
            for value in values {
                if pairs
                    .iter()
                    .any(|(_, sent): &(String, String)| sent == value)
                {
                    return Err(format!("{label}: duplicate choice"));
                }
                let option = field
                    .options
                    .iter()
                    .find(|option| &option.value == value)
                    .ok_or_else(|| format!("{label}: that choice is not offered by the ERP"))?;
                if option.disabled {
                    return Err(format!("{label}: that choice is disabled by the ERP"));
                }
                pairs.push((field.name.clone(), value.clone()));
                displays.push(option.label.clone());
            }
            Ok((pairs, displays.join(", ")))
        }
        FieldKind::SingleCheckbox => {
            let option = field.options.first();
            match values.len() {
                0 => {
                    if field.required {
                        Err(required_problem())
                    } else {
                        Ok((Vec::new(), "No".to_string()))
                    }
                }
                1 => {
                    let value = values.first().cloned().unwrap_or_default();
                    if option.is_none_or(|option| option.value != value) {
                        return Err(format!("{label}: that choice is not offered by the ERP"));
                    }
                    if option.is_some_and(|option| option.disabled) {
                        return Err(format!("{label}: that choice is disabled by the ERP"));
                    }
                    let display =
                        option.map_or_else(|| "Yes".to_string(), |option| option.label.clone());
                    Ok((vec![(field.name.clone(), value)], display))
                }
                _ => Err(format!("{label} takes one value")),
            }
        }
    }
}

fn valid_time(value: &str) -> bool {
    let pieces: Vec<&str> = value.split(':').collect();
    if pieces.len() != 2 && pieces.len() != 3 {
        return false;
    }
    let hour = pieces.first().and_then(|p| p.parse::<u32>().ok());
    let minute = pieces.get(1).and_then(|p| p.parse::<u32>().ok());
    let second = pieces.get(2).map_or(Some(0), |p| p.parse::<u32>().ok());
    matches!((hour, minute, second), (Some(h), Some(m), Some(s)) if h < 24 && m < 60 && s < 60)
}

// ---- transport: fetch + the one POST -------------------------------

/// One hop through the caller's session: origin pin re-checked,
/// cookie header in, `Set-Cookie` into the jar, body cap
/// verified. Redirects are the caller's decision.
async fn hop<T: Transport>(
    transport: &T,
    origin: &Origin,
    jar: &mut CookieJar,
    mut request: Request,
    now_unix: u64,
) -> Result<Response, HopFailure> {
    let pinned = origin
        .resolve(&origin.url_for_path("/"), &request.url)
        .ok_or(HopFailure::OffPin)?;
    request.url = pinned;
    request.headers.retain(|(name, _)| {
        !matches!(
            name.to_ascii_lowercase().as_str(),
            "cookie" | "host" | "content-length" | "transfer-encoding"
        )
    });
    let path = origin.path_of(&request.url);
    if let Some(cookie) = jar.cookie_header(origin.scheme(), origin.host(), &path, now_unix) {
        request.headers.push(("Cookie".to_string(), cookie));
    }
    let response = transport
        .send(request, MAX_RESPONSE_BODY_BYTES)
        .await
        .map_err(|error| match error.kind {
            TransportErrorKind::NeverSent | TransportErrorKind::InvalidRequest => {
                HopFailure::NeverSent
            }
            TransportErrorKind::SentUnknown | TransportErrorKind::TooLarge => {
                HopFailure::SentUnknown
            }
        })?;
    if !response.within_caps(MAX_RESPONSE_BODY_BYTES) {
        return Err(HopFailure::SentUnknown);
    }
    jar.store_from_response(origin.host(), &path, &response.set_cookies, now_unix);
    Ok(response)
}

enum HopFailure {
    NeverSent,
    SentUnknown,
    OffPin,
}

/// Fetch the Hostel Leave Apply page (href resolved by menu label
/// through `MenuMap` by the caller) and discover its form.
/// Same-host redirects are followed; an expired session, a 5xx or
/// an unreadable form is loud and submits nothing.
pub async fn fetch_form<T: Transport>(
    transport: &T,
    origin: &Origin,
    jar: &mut CookieJar,
    menu_href: &str,
    now_unix: u64,
) -> Result<HostelLeaveForm, HostelLeaveError> {
    let mut current = origin
        .resolve(&origin.url_for_path("/"), menu_href)
        .ok_or(HostelLeaveError::OffPinAction)?;
    let mut last_status = 0u16;
    for _ in 0..=MAX_REDIRECT_HOPS {
        let response = hop(
            transport,
            origin,
            jar,
            Request::get(current.clone()),
            now_unix,
        )
        .await
        .map_err(|failure| match failure {
            HopFailure::NeverSent => HostelLeaveError::NeverSent,
            // A page GET that fails mid-read submitted nothing;
            // OutcomeUnknown is reserved for the application POST.
            HopFailure::SentUnknown => HostelLeaveError::PageUnreadable,
            HopFailure::OffPin => HostelLeaveError::OffPinAction,
        })?;
        last_status = response.status;
        if matches!(response.status, 301 | 302 | 303 | 307 | 308) {
            let Some(location) = response.header("location").map(str::to_string) else {
                return Err(HostelLeaveError::HttpStatus {
                    status: response.status,
                });
            };
            current = origin
                .resolve(&current, &location)
                .ok_or(HostelLeaveError::OffPinAction)?;
            continue;
        }
        if response.status == 401 || response.status == 403 {
            return Err(HostelLeaveError::SessionExpired);
        }
        if response.status != 200 {
            return Err(HostelLeaveError::HttpStatus {
                status: response.status,
            });
        }
        let html = response
            .body_text()
            .ok_or(HostelLeaveError::HttpStatus { status: 200 })?;
        return discover_form(&html, &current, origin);
    }
    Err(HostelLeaveError::HttpStatus {
        status: last_status,
    })
}

/// What a completed submit proved. Anything unproven is an
/// `OutcomeUnknown` error, never a guessed success.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubmitOutcome {
    /// The ERP answered with recognised success wording.
    Submitted,
}

/// Send the one confirmed POST. Consumes the permit; the flow
/// state machine makes a second send impossible, demo refuses
/// before any request, and an unknown outcome is terminal (no
/// retry — see module docs). Only a provably-never-sent POST
/// returns the flow to `AwaitingConfirmation`.
pub async fn submit<T: Transport>(
    transport: &T,
    origin: &Origin,
    jar: &mut CookieJar,
    flow: &mut HostelLeaveFlow,
    permit: ConfirmationPermit,
    now_unix: u64,
) -> Result<SubmitOutcome, HostelLeaveError> {
    // The central switch first, before the permit is consumed.
    if !crate::write_submit_allowed() {
        return Err(HostelLeaveError::SubmitDisabled);
    }
    if flow.mode == HostelLeaveMode::Demo {
        flow.permit_minted.set(false);
        return Err(HostelLeaveError::DemoDisabled);
    }
    match flow.state {
        FlowState::AwaitingConfirmation => {}
        FlowState::Submitting
        | FlowState::Submitted
        | FlowState::Rejected
        | FlowState::OutcomeUnknown => return Err(HostelLeaveError::AlreadySubmitted),
        FlowState::Editing => return Err(HostelLeaveError::StaleConfirmation),
    }
    let prepared = flow
        .prepared
        .take()
        .ok_or(HostelLeaveError::StaleConfirmation)?;
    if permit.generation != flow.generation || permit.fingerprint != prepared.fingerprint {
        flow.prepared = Some(prepared);
        flow.permit_minted.set(false);
        return Err(HostelLeaveError::StaleConfirmation);
    }
    flow.state = FlowState::Submitting;
    let pairs: Vec<(&str, &str)> = prepared
        .pairs
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let mut request = Request::form(flow.form.action.clone(), &pairs)
        .header("Referer", flow.form.page_url.clone());
    debug_assert_eq!(request.method, Method::Post);
    debug_assert!(!request.retry, "a leave POST is never retryable");

    let response = match hop(transport, origin, jar, request.clone(), now_unix).await {
        Ok(response) => response,
        Err(HopFailure::NeverSent) => {
            // Provably nothing was submitted: the same
            // confirmation may be tapped again.
            request.body.fill(0);
            flow.prepared = Some(prepared);
            flow.permit_minted.set(false);
            flow.state = FlowState::AwaitingConfirmation;
            return Err(HostelLeaveError::NeverSent);
        }
        Err(HopFailure::SentUnknown) => {
            request.body.fill(0);
            flow.state = FlowState::OutcomeUnknown;
            return Err(HostelLeaveError::OutcomeUnknown {
                reason: "the connection dropped after sending".to_string(),
            });
        }
        Err(HopFailure::OffPin) => {
            request.body.fill(0);
            flow.prepared = Some(prepared);
            flow.permit_minted.set(false);
            flow.state = FlowState::AwaitingConfirmation;
            return Err(HostelLeaveError::OffPinAction);
        }
    };
    request.body.fill(0);
    classify_submit_response(transport, origin, jar, flow, response, now_unix).await
}

async fn classify_submit_response<T: Transport>(
    transport: &T,
    origin: &Origin,
    jar: &mut CookieJar,
    flow: &mut HostelLeaveFlow,
    mut response: Response,
    now_unix: u64,
) -> Result<SubmitOutcome, HostelLeaveError> {
    // Follow the post-submit redirect chain with GET hops (the
    // POST itself is never re-sent). An off-pin or unreadable
    // hop leaves the outcome unknown: the POST already happened.
    let mut current = flow.form.action.clone();
    for _ in 0..MAX_POST_REDIRECT_HOPS {
        if matches!(response.status, 307 | 308) {
            flow.state = FlowState::OutcomeUnknown;
            return Err(HostelLeaveError::OutcomeUnknown {
                reason: "the ERP redirected in a way that would repeat the application".to_string(),
            });
        }
        if !matches!(response.status, 301..=303) {
            break;
        }
        let Some(location) = response.header("location").map(str::to_string) else {
            break;
        };
        let Some(next) = origin.resolve(&current, &location) else {
            flow.state = FlowState::OutcomeUnknown;
            return Err(HostelLeaveError::OutcomeUnknown {
                reason: "the ERP redirected off its own origin after submitting".to_string(),
            });
        };
        match hop(transport, origin, jar, Request::get(next.clone()), now_unix).await {
            Ok(next_response) => {
                response = next_response;
                current = next;
            }
            Err(_) => {
                flow.state = FlowState::OutcomeUnknown;
                return Err(HostelLeaveError::OutcomeUnknown {
                    reason: "the result page could not be read after submitting".to_string(),
                });
            }
        }
    }

    let unknown = |flow: &mut HostelLeaveFlow, reason: &str| {
        flow.state = FlowState::OutcomeUnknown;
        HostelLeaveError::OutcomeUnknown {
            reason: reason.to_string(),
        }
    };
    if response.status == 401 || response.status == 403 {
        // The session died around the submit; whether the leave
        // was recorded cannot be told from here.
        return Err(unknown(flow, "the session expired around the submit"));
    }
    if matches!(response.status, 400 | 409 | 422) {
        flow.state = FlowState::Rejected;
        return Err(HostelLeaveError::RejectedByErp {
            status: response.status,
        });
    }
    if response.status != 200 {
        return Err(unknown(
            flow,
            &format!("the ERP answered HTTP {}", response.status),
        ));
    }
    let Some(html) = response.body_text() else {
        return Err(unknown(flow, "the result page was unreadable"));
    };
    if page_has_login_form(&html) {
        return Err(unknown(flow, "the session expired around the submit"));
    }
    let text = visible_text(&scan(&html)).to_ascii_lowercase();
    // Generic portal wording until a capture verifies the real
    // success/error text (docs/HOSTEL-LEAVE-WRITE.md checklist).
    // Both markers or neither = unknown, never a guessed success.
    const SUCCESS: &[&str] = &[
        "successfully submitted",
        "submitted successfully",
        "application submitted",
        "successfully applied",
        "leave applied",
        "request submitted",
        "saved successfully",
    ];
    const REJECTION: &[&str] = &[
        "please enter",
        "please select",
        "is required",
        "are required",
        "invalid",
        "already applied",
        "already exists",
        "not allowed",
        "failed",
        "error",
    ];
    // "not successfully submitted" contains the success marker;
    // a negation anywhere near it is never a success claim.
    let negated = [
        "not successfully",
        "n't successfully",
        "not submitted",
        "n't submitted",
    ]
    .iter()
    .any(|marker| text.contains(marker));
    let success = !negated && SUCCESS.iter().any(|marker| text.contains(marker));
    let rejection = REJECTION.iter().any(|marker| text.contains(marker));
    match (success, rejection) {
        (true, false) => {
            flow.state = FlowState::Submitted;
            Ok(SubmitOutcome::Submitted)
        }
        (false, true) => {
            flow.state = FlowState::Rejected;
            Err(HostelLeaveError::RejectedByErp { status: 200 })
        }
        _ => Err(unknown(
            flow,
            "the ERP's answer was not recognised as success or rejection",
        )),
    }
}
