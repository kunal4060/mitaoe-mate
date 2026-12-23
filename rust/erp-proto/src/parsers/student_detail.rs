//! Student Complete Detail identity tabs parser. The real page
//! (22 Dec 2026 check, docs/REAL-STRUCTURE-ANALYSIS-22DEC.md) has
//! exactly 11 tabs in this order: Personal Details, Parents Details,
//! Fees Details, Course Registered, Attendance Details, Address
//! Details, Result Details, Previous Education, Educational Gap,
//! Internal Marks, Mentor-Mentee. This page covers the identity
//! tabs among them — Personal Details, Parents Details, Address
//! Details and Previous Education (required), plus Educational Gap
//! when it carries fields: a gap tab is legitimately empty for a
//! student with no gap, so an empty one is dropped, never drift,
//! and a populated one is kept rather than silently lost. Their
//! fields are carried as generic label/value sections, no invented
//! columns; sections come out in real tab order whatever order the
//! panes arrive in.
//!
//! Real extraction is heading-anchored: a panel heading (or a tab-pane
//! id, or the pane id the tab strip's own link for that tab names)
//! naming one of the identity tabs opens that section, and the
//! label/value table rows under it — two cells, or four cells as two
//! pairs, values printed as text or in a read-only input/select — become
//! its fields. A previous-education-style grid (an all-`<th>` header
//! row, or a header row naming exam/board/year/percentage-style
//! columns) carries each data row as fields labelled by the printed
//! headers, verbatim. `<dl>` dt/dd pairs under a heading are read the
//! same way.
//!
//! The other Student Complete Detail tabs are not this page: a heading
//! or pane naming Fees Details or any other tab closes the current
//! section and its rows are dropped, never parsed or stored (payment
//! is permanently out of the app, so the Fees Details pane in
//! particular never leaks into identity). Payment/credential-labelled
//! fields inside an identity section are stripped the same way. A body
//! carrying the mock marker still parses through the mock fixture format
//! (fallback for the fixture suite; see `parsers::mod` docs); a body
//! with neither the marker nor the required identity sections is layout
//! drift, and a login bounce (password field, no identity section) is
//! `SessionExpired`, never a silent empty identity.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{
    MAX_BODY_BYTES, MAX_FIELDS, MAX_ROWS, MAX_TOTAL_FIELDS, PageBudget, has_mock_marker, mock_rows,
};
use crate::types::{DetailSection, LabelValue, StudentDetailData};

pub const PAGE: &str = "student_detail";

/// All 11 Student Complete Detail tabs, exact names in exact real
/// order (22 Dec 2026 check). Nothing outside this list is a tab of
/// this page; earlier guessed tab names are pruned, not kept as
/// fallbacks.
const ALL_TABS: [&str; 11] = [
    "Personal Details",
    "Parents Details",
    "Fees Details",
    "Course Registered",
    "Attendance Details",
    "Address Details",
    "Result Details",
    "Previous Education",
    "Educational Gap",
    "Internal Marks",
    "Mentor-Mentee",
];

/// The identity tabs this page requires, in real tab order. Every
/// other Student Complete Detail tab has its own page — Fees Details
/// included, and payment is out of scope entirely — so a section
/// titled anything else is layout drift here, never an extra card
/// to render.
const IDENTITY_TABS: [&str; 4] = [
    "Personal Details",
    "Parents Details",
    "Address Details",
    "Previous Education",
];

/// The fifth identity tab, optional: Educational Gap sits between
/// Previous Education and Internal Marks on the real strip, and is
/// legitimately empty for a student with no gap. A populated gap
/// section is kept (it is identity data, not another page's); an
/// empty one is dropped. It never substitutes for a required tab.
const OPTIONAL_IDENTITY_TAB: &str = "Educational Gap";

/// Identity tabs in output order: the required four in real tab
/// order, the optional gap tab last (its real position among them).
const IDENTITY_ORDER: [&str; 5] = [
    "Personal Details",
    "Parents Details",
    "Address Details",
    "Previous Education",
    "Educational Gap",
];

/// The remaining real Student Complete Detail tabs, in real order.
/// On the real page these ride along in the tab strip and carry
/// their own panes; a heading/pane naming one closes the current
/// identity section and everything under it is dropped — in
/// particular the Fees Details pane is never parsed into identity.
const OTHER_TABS: [&str; 6] = [
    "Fees Details",
    "Course Registered",
    "Attendance Details",
    "Result Details",
    "Internal Marks",
    "Mentor-Mentee",
];

pub fn parse_student_detail(html: &str, fetched_at_unix: u64) -> ErpResult<StudentDetailData> {
    if html.len() > MAX_BODY_BYTES {
        return Err(ErpError::layout(
            PAGE,
            format!("body exceeds {MAX_BODY_BYTES} byte parser cap"),
        ));
    }
    if has_mock_marker(html) {
        parse_mock_student_detail(html, fetched_at_unix)
    } else {
        parse_real_student_detail(html, fetched_at_unix)
    }
}

/// Mock-fixture extraction (fallback; see module docs).
fn parse_mock_student_detail(html: &str, fetched_at_unix: u64) -> ErpResult<StudentDetailData> {
    let mut budget = PageBudget::new();
    let mut sections = parse_detail_sections(PAGE, html, "detail-section", &mut budget)?;
    // The mock path strips payment/credential fields exactly like
    // the real path: a fixture-shaped body must not be a way to
    // cache a fee or a secret inside an identity section.
    for section in &mut sections {
        section
            .fields
            .retain(|field| !is_stripped_field(&field.label));
        if section
            .fields
            .iter()
            .all(|field| field.value.trim().is_empty())
        {
            return Err(ErpError::layout(
                PAGE,
                "identity tab section has no data-fields",
            ));
        }
    }
    canonicalise_identity_tabs(&mut sections)?;
    Ok(StudentDetailData {
        sections,
        fetched_at_unix,
    })
}

/// The required identity tabs each exactly once, the optional
/// Educational Gap at most once, nothing else — then sorted into
/// real tab order (titles stay verbatim). A missing required tab is
/// a partial identity, a duplicate is ambiguous identity (two
/// Personal Details sections could carry conflicting DOBs — never
/// first-wins), and an unknown title means the page shape changed.
/// Error text names only our expected tabs and counts: the
/// page-controlled title is never echoed.
fn canonicalise_identity_tabs(sections: &mut [DetailSection]) -> ErpResult<()> {
    if sections.len() != IDENTITY_TABS.len() && sections.len() != IDENTITY_ORDER.len() {
        return Err(ErpError::layout(
            PAGE,
            format!(
                "expected {} identity tabs ({} with {OPTIONAL_IDENTITY_TAB:?}), found {} sections",
                IDENTITY_TABS.len(),
                IDENTITY_ORDER.len(),
                sections.len()
            ),
        ));
    }
    for section in sections.iter() {
        if identity_tab(&section.title).is_none() {
            return Err(ErpError::layout(
                PAGE,
                "section title is not a Student Complete Detail identity tab",
            ));
        }
    }
    for tab in IDENTITY_TABS {
        let count = sections
            .iter()
            .filter(|section| identity_tab(&section.title) == Some(tab))
            .count();
        if count != 1 {
            return Err(ErpError::layout(
                PAGE,
                format!("identity tab {tab:?} appears {count} times, expected exactly once"),
            ));
        }
    }
    let gap_count = sections
        .iter()
        .filter(|section| identity_tab(&section.title) == Some(OPTIONAL_IDENTITY_TAB))
        .count();
    if gap_count > 1 {
        return Err(ErpError::layout(
            PAGE,
            format!(
                "identity tab {OPTIONAL_IDENTITY_TAB:?} appears {gap_count} times, expected at most once"
            ),
        ));
    }
    sections.sort_by_key(|section| {
        IDENTITY_ORDER
            .iter()
            .position(|tab| identity_tab(&section.title) == Some(tab))
            .unwrap_or(IDENTITY_ORDER.len())
    });
    Ok(())
}

/// Generic titled sections of one mock kind (shared with the mentor tab).
pub(crate) fn parse_detail_sections(
    page: &str,
    html: &str,
    kind: &str,
    budget: &mut PageBudget,
) -> ErpResult<Vec<DetailSection>> {
    let mut sections = Vec::new();
    for row in mock_rows(page, html, kind, budget)? {
        let fields = row.fields(page, budget)?;
        if fields.iter().all(|field| field.value.trim().is_empty()) {
            // A titled section with no fields — or only blank values
            // (`Name=;PRN=`) — is drift, not a blank card to render
            // (same rule as generic record rows).
            return Err(ErpError::layout(
                page,
                format!("mock {kind} section has no data-fields"),
            ));
        }
        sections.push(DetailSection {
            title: row.require(page, "title")?.to_string(),
            fields,
        });
    }
    Ok(sections)
}

// ---------------------------------------------------------------------------
// Real-layout extraction (heading-anchored label/value; see module docs).
// ---------------------------------------------------------------------------

/// Title comparison form: lowercased, punctuation folded to spaces,
/// whitespace collapsed — `Mentor-Mentee`, `PERSONAL  DETAILS:` and
/// `Personal&nbsp;Details` all land on their tab name. Stored titles
/// stay verbatim; only matching uses this form.
fn norm_title(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The identity tab a title names (required or optional), canonical
/// spelling, or `None` for any other title.
fn identity_tab(text: &str) -> Option<&'static str> {
    let norm = norm_title(text);
    IDENTITY_ORDER
        .iter()
        .find(|tab| norm_title(tab) == norm)
        .copied()
}

/// The Student Complete Detail tab a title names, canonical
/// spelling, or `None` for any other title.
fn any_tab(text: &str) -> Option<&'static str> {
    let norm = norm_title(text);
    ALL_TABS.iter().find(|tab| norm_title(tab) == norm).copied()
}

fn is_other_tab(text: &str) -> bool {
    let norm = norm_title(text);
    OTHER_TABS.iter().any(|tab| norm_title(tab) == norm)
        // Any payment/fee-headed panel, however the ERP spells it
        // (`Fee Details` singular included), closes the section:
        // its rows are never read into the identity tab before it.
        || norm
            .split(' ')
            .any(|word| matches!(word, "payment" | "fee" | "fees"))
}

/// Label as stored: printed text minus the label furniture (`Name :`,
/// `Name*`) — the label itself stays verbatim otherwise.
fn clean_label(text: &str) -> String {
    text.trim().trim_end_matches([':', '*']).trim().to_string()
}

/// Label tokens that name a payment or credential column, stripped
/// even inside an identity section (mirrors `profile`): payment is
/// permanently out of the app and a secret printed on a drifted page
/// must not reach the cache. Token matching keeps innocent labels
/// intact — a postal `PIN` is not a credential, `Feedback` is not a fee.
const STRIPPED_LABEL_TOKENS: &[&str] = &[
    "fee",
    "fees",
    "payment",
    "payments",
    "pay",
    "payable",
    "paid",
    "unpaid",
    "receipt",
    "receipts",
    "transaction",
    "transactions",
    "gateway",
    "checkout",
    "amount",
    "balance",
    "upi",
    "hdfc",
    "bank",
    "ifsc",
    "account",
    "invoice",
    "billing",
    "refund",
    "cvv",
    "username",
    "userid",
    "login",
    "password",
    "passwd",
    "passphrase",
    "passcode",
    "passkey",
    "otp",
    "totp",
    "pwd",
    "auth",
    "cookie",
    "csrf",
    "bearer",
    "secret",
    "token",
    "credential",
    "credentials",
];

const STRIPPED_LABEL_MARKERS: &[&str] = &[
    "password",
    "passphrase",
    "passcode",
    "passkey",
    "credential",
    "apikey",
    "privatekey",
    "accesskey",
    "secretkey",
    // Glued spellings (`PaymentStatus`, `BankAccount`, `UserName`)
    // token matching alone would let into an identity section.
    "payment",
    "transaction",
    "receipt",
    "checkout",
    "gateway",
    "bankaccount",
    "accountnumber",
    "accountno",
    "ifsccode",
    "feeamount",
    "feespaid",
    "feepaid",
    "amountpaid",
    "amountdue",
    "payable",
    "unpaid",
    "upiid",
    "creditcard",
    "debitcard",
    "cardnumber",
    "username",
    "userid",
    "loginid",
    "otpcode",
    "sessionid",
    "accesstoken",
    "authtoken",
    "sessiontoken",
    "clientsecret",
    "appsecret",
    "sharedsecret",
    "csrftoken",
    "sessionkey",
    "userpasswd",
    "loginpassword",
];

/// Adjacent label-token pairs that name a payment/credential field
/// (`API Key`, `User Name`, `Credit Card`, `Amount Due`, …), mirroring
/// `profile`: neither token alone is stripped, so token matching
/// alone let these into an identity section.
const STRIPPED_LABEL_PAIRS: &[(&str, &str)] = &[
    ("pass", "word"),
    ("login", "pin"),
    ("atm", "pin"),
    ("security", "answer"),
    ("api", "key"),
    ("private", "key"),
    ("access", "key"),
    ("secret", "key"),
    ("auth", "key"),
    ("user", "name"),
    ("user", "id"),
    ("login", "id"),
    ("session", "id"),
    ("session", "token"),
    ("credit", "card"),
    ("debit", "card"),
    ("card", "number"),
    ("amount", "due"),
    ("amount", "paid"),
    ("amount", "payable"),
    ("amount", "outstanding"),
    ("amount", "balance"),
];

fn is_stripped_field(label: &str) -> bool {
    let tokens: Vec<String> = label
        .split(|c: char| !c.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    if tokens
        .iter()
        .any(|token| STRIPPED_LABEL_TOKENS.contains(&token.as_str()))
    {
        return true;
    }
    if tokens.windows(2).any(|pair| {
        matches!(pair, [first, second]
            if STRIPPED_LABEL_PAIRS.contains(&(first.as_str(), second.as_str())))
    }) {
        return true;
    }
    let glued: String = tokens.concat();
    STRIPPED_LABEL_MARKERS
        .iter()
        .any(|marker| glued.contains(marker))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Current {
    /// Page chrome / before the first tab panel: rows are dropped.
    None,
    /// Inside identity section `sections[i]`.
    Identity(usize),
    /// Inside another tab's panel (Fees/payment/…): rows dropped,
    /// never parsed.
    Ignored,
}

struct RealParser {
    sections: Vec<DetailSection>,
    current: Current,
    /// Printed headers of the grid currently being read, if any.
    grid: Option<Vec<String>>,
    total_fields: usize,
    rows: usize,
}

impl RealParser {
    fn new() -> Self {
        Self {
            sections: Vec::new(),
            current: Current::None,
            grid: None,
            total_fields: 0,
            rows: 0,
        }
    }

    /// A heading (or title row) naming a tab. `from_pane` marks a
    /// tab-pane id/class anchor: nested pane wrappers repeat the same
    /// anchor inside one panel, so a pane anchor for the section
    /// already open is furniture, while a repeated printed heading
    /// after fields is a second panel — duplicate drift downstream.
    fn on_title(&mut self, text: &str, from_pane: bool) {
        if let Some(tab) = identity_tab(text) {
            if let Current::Identity(i) = self.current
                && let Some(open) = self.sections.get(i)
                && identity_tab(&open.title) == Some(tab)
                && (from_pane || open.fields.is_empty())
            {
                // Pane wrapper + its printed heading, or a nested
                // wrapper: one panel, not two.
                return;
            }
            self.sections.push(DetailSection {
                title: if from_pane {
                    tab.to_string()
                } else {
                    text.trim().to_string()
                },
                fields: Vec::new(),
            });
            self.current = Current::Identity(self.sections.len() - 1);
            self.grid = None;
        } else if is_other_tab(text) {
            self.current = Current::Ignored;
            self.grid = None;
        } else {
            // A subsection heading inside a panel (`Permanent
            // Address` under Address Details): the tab stays open,
            // any grid ends.
            self.grid = None;
        }
    }

    fn push_field(&mut self, label: &str, value: &str) -> ErpResult<()> {
        let Current::Identity(i) = self.current else {
            return Ok(());
        };
        let label = clean_label(label);
        let value = value.trim().to_string();
        if label.is_empty() {
            if value.is_empty() {
                return Ok(());
            }
            // A value with no label is column drift; the value itself
            // (identity data) is never echoed.
            return Err(ErpError::layout(
                PAGE,
                "label/value row has a value with no label",
            ));
        }
        if is_stripped_field(&label) {
            return Ok(());
        }
        if label.chars().any(char::is_control) || value.chars().any(char::is_control) {
            return Err(ErpError::layout(
                PAGE,
                "label/value field contains control characters",
            ));
        }
        // Same per-cell cap the row scanner applies: a dt/dd or
        // input value must not bypass it into the cache.
        if label.len() > 64 * 1024 || value.len() > 64 * 1024 {
            return Err(ErpError::layout(PAGE, "label/value field exceeds size cap"));
        }
        let section_fields = self
            .sections
            .get(i)
            .map_or(0, |section| section.fields.len());
        if section_fields >= MAX_FIELDS {
            return Err(ErpError::layout(
                PAGE,
                format!("more than {MAX_FIELDS} fields in one identity tab"),
            ));
        }
        if self.total_fields >= MAX_TOTAL_FIELDS {
            return Err(ErpError::layout(
                PAGE,
                format!("more than {MAX_TOTAL_FIELDS} fields on one page"),
            ));
        }
        self.total_fields += 1;
        if let Some(section) = self.sections.get_mut(i) {
            section.fields.push(LabelValue { label, value });
        }
        Ok(())
    }

    fn on_pair(&mut self, label: &str, value: &str) -> ErpResult<()> {
        self.grid = None;
        self.push_field(label, value)
    }

    fn on_row(&mut self, cells: &[Cell]) -> ErpResult<()> {
        self.rows += 1;
        if self.rows > MAX_ROWS {
            return Err(ErpError::layout(
                PAGE,
                format!("more than {MAX_ROWS} rows on one page — refusing unbounded parse"),
            ));
        }
        let texts: Vec<&str> = cells.iter().map(|cell| cell.text.as_str()).collect();
        let distinct: Vec<&str> = texts.iter().copied().filter(|t| !t.is_empty()).collect();
        let all_same = distinct
            .first()
            .is_some_and(|first| distinct.iter().all(|t| t == first));
        if distinct.len() <= 1
            || (all_same
                && distinct.first().is_some_and(|title| {
                    identity_tab(title).is_some()
                        || is_other_tab(title)
                        || matches!(*title, "-" | "--" | "–" | "—")
                }))
        {
            // Title/filler row: a lone tab name anchors its panel,
            // anything else single-cell is table furniture. A
            // multi-cell row whose cells merely agree (`City |
            // City`) is data, not furniture, and falls through.
            if let Some(title) = distinct.first()
                && (identity_tab(title).is_some() || is_other_tab(title))
            {
                self.on_title(title, false);
            }
            return Ok(());
        }
        if !matches!(self.current, Current::Identity(_)) {
            // Chrome, search box, or another tab's panel (payment
            // included): dropped unread.
            return Ok(());
        }
        if cells
            .iter()
            .any(|cell| cell.colspan > 1 || cell.rowspan > 1)
        {
            // A merged label/value/grid cell repeats into pair
            // positions and misaligns every following field; this
            // parser does not carry merged cells, so fail loud
            // instead of filing values under the wrong labels.
            // (Merged title rows are handled above.)
            return Err(ErpError::layout(
                PAGE,
                "identity tab row uses colspan/rowspan — refusing to guess field alignment",
            ));
        }
        // Grid continuation: same width as the printed header, and
        // not label/value pairs (pair labels carry the `:` furniture
        // or sit in `<th>` beside `<td>` values).
        if let Some(headers) = self.grid.clone() {
            if cells.len() == headers.len() && !looks_like_pairs(cells) {
                for (header, cell) in headers.iter().zip(cells) {
                    self.push_field(header, &cell.text)?;
                }
                return Ok(());
            }
            self.grid = None;
        }
        if is_grid_header(cells) {
            self.grid = Some(texts.iter().map(|t| clean_label(t)).collect());
            return Ok(());
        }
        // Label/value pairs: 2 cells, or 4/6/… as repeated pairs. A
        // trailing lone cell rides as a blank-valued label rather
        // than being silently dropped.
        let (pairs, remainder) = texts.as_chunks::<2>();
        for [label, value] in pairs {
            self.push_field(label, value)?;
        }
        if let [lone] = remainder {
            self.push_field(lone, "")?;
        }
        Ok(())
    }
}

/// Pair-row shape: even width, every label cell non-empty and either
/// `:`-suffixed or a `<th>` beside a `<td>` value.
fn looks_like_pairs(cells: &[Cell]) -> bool {
    cells.len() >= 2
        && cells.len() % 2 == 0
        && cells.as_chunks::<2>().0.iter().all(|pair| {
            !pair[0].text.is_empty()
                && (pair[0].text.trim_end().ends_with(':')
                    || (pair[0].is_header && !pair[1].is_header))
        })
}

/// Previous-education-style grid header: at least three label-like cells,
/// either all `<th>` or naming at least two grid columns (exam/board/
/// year/percentage/…). A label/value row cannot qualify: its values
/// carry digits or its labels carry `:` furniture. The headers are
/// stored verbatim as field labels — detection vocabulary invents no
/// column.
fn is_grid_header(cells: &[Cell]) -> bool {
    const GRID_WORDS: &[&str] = &[
        "exam",
        "qualification",
        "board",
        "university",
        "year",
        "percentage",
        "percent",
        "marks",
        "division",
        "grade",
        "school",
        "college",
        "stream",
        "subject",
        "result",
        "session",
        "passing",
    ];
    if cells.len() < 3 || looks_like_pairs(cells) {
        return false;
    }
    let label_like = cells.iter().all(|cell| {
        let text = cell.text.trim();
        !text.is_empty()
            && text.len() <= 48
            && text.chars().any(char::is_alphabetic)
            && !text.chars().any(|c| c.is_ascii_digit())
            && !text.ends_with(':')
    });
    if !label_like {
        return false;
    }
    let mut norms: Vec<String> = cells.iter().map(|cell| norm_title(&cell.text)).collect();
    norms.sort();
    norms.dedup();
    if norms.len() != cells.len() {
        return false;
    }
    if cells.iter().all(|cell| cell.is_header) {
        return true;
    }
    cells
        .iter()
        .filter(|cell| {
            norm_title(&cell.text)
                .split(' ')
                .any(|word| GRID_WORDS.contains(&word))
        })
        .count()
        >= 2
}

fn parse_real_student_detail(html: &str, fetched_at_unix: u64) -> ErpResult<StudentDetailData> {
    if html.len() > MAX_BODY_BYTES {
        return Err(ErpError::layout(
            PAGE,
            format!("body exceeds {MAX_BODY_BYTES} byte parser cap"),
        ));
    }
    let scan = scan_events(html)?;
    let mut parser = RealParser::new();
    for event in &scan.events {
        match event {
            Event::Title(text, from_pane) => parser.on_title(text, *from_pane),
            Event::Row(cells) => parser.on_row(cells)?,
            Event::Pair(label, value) => parser.on_pair(label, value)?,
        }
    }
    if parser.sections.is_empty() && scan.has_password_input {
        // No identity panel and a password field: the session bounced
        // to the login page — sign in again, not layout drift.
        return Err(ErpError::SessionExpired);
    }
    // An empty Educational Gap pane (heading/pane anchor, no fields
    // or only blank values) is the legitimately-empty state, not
    // drift and not a blank card: drop it. A populated one stays.
    parser.sections.retain(|section| {
        identity_tab(&section.title) != Some(OPTIONAL_IDENTITY_TAB)
            || section
                .fields
                .iter()
                .any(|field| !field.value.trim().is_empty())
    });
    canonicalise_identity_tabs(&mut parser.sections)?;
    for section in &parser.sections {
        if section
            .fields
            .iter()
            .all(|field| field.value.trim().is_empty())
        {
            // A required tab with no fields, or only blank values,
            // is drift — the same rule as the mock path.
            return Err(ErpError::layout(
                PAGE,
                "identity tab section has no data-fields",
            ));
        }
    }
    Ok(StudentDetailData {
        sections: parser.sections,
        fetched_at_unix,
    })
}

// ---------------------------------------------------------------------------
// HTML scanning: headings, tab panes, table rows, dt/dd pairs.
// Plain scanning (no HTML dependency in this crate), mirroring the
// fees/attendance scanners: tag names match ASCII-case-insensitively,
// `>` inside quoted attributes does not end a tag, comments and
// script/style raw text are skipped so lookalike markup invents no
// sections, cell text has inner tags stripped and entities decoded.
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct Cell {
    text: String,
    is_header: bool,
    colspan: usize,
    rowspan: usize,
}

enum Event {
    /// Heading/title-row text, or a tab-pane anchor (`from_pane`).
    Title(String, bool),
    Row(Vec<Cell>),
    Pair(String, String),
}

struct Scan {
    events: Vec<Event>,
    has_password_input: bool,
}

fn scan_events(html: &str) -> ErpResult<Scan> {
    let lower = html.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    // Pane ids the tab strip itself names, so a pane with no printed
    // heading and an opaque id still anchors to its own tab — the
    // Fees Details pane closes identity even when only the strip
    // says which pane it is.
    let anchors = tab_link_anchors(html, &lower);
    let mut events = Vec::new();
    let mut has_password_input = false;
    let mut pending_dt: Option<String> = None;
    let mut i = 0;
    while i < bytes.len() {
        let Some(rel) = lower.get(i..).unwrap_or_default().find('<') else {
            break;
        };
        let start = i + rel;
        if lower.get(start..).unwrap_or_default().starts_with("<!--") {
            i = lower
                .get(start + 4..)
                .unwrap_or_default()
                .find("-->")
                .map_or(bytes.len(), |end| start + 4 + end + 3);
            continue;
        }
        let (name, closing) = tag_name(&lower, start);
        match (name, closing) {
            ("script" | "style" | "textarea" | "title" | "template" | "noscript", false) => {
                // Raw-text/inert content is never identity markup:
                // a templated or scripted fake panel invents no
                // section. The close must sit at a tag delimiter
                // (`</scriptx>` is script text, not a close).
                i = find_raw_close(&lower, start, name).unwrap_or(bytes.len());
                pending_dt = None;
            }
            ("input", false) => {
                let Some(end) = tag_end(html, start) else {
                    break;
                };
                if attr_value(html.get(start..=end).unwrap_or_default(), "type")
                    .is_some_and(|t| t.eq_ignore_ascii_case("password"))
                {
                    has_password_input = true;
                }
                i = end + 1;
            }
            ("h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "legend" | "caption", false) => {
                let Some(open_end) = tag_end(html, start) else {
                    break;
                };
                let body_start = open_end + 1;
                let close = format!("</{name}");
                let body_end = lower
                    .get(body_start..)
                    .unwrap_or_default()
                    .find(&close)
                    .map(|end| body_start + end)
                    .unwrap_or_else(|| {
                        // Unclosed heading: it ends where the next
                        // block begins, never swallowing the panel.
                        ["<table", "<tr", "<h1", "<h2", "<h3", "<h4", "<h5", "<h6"]
                            .iter()
                            .filter_map(|tag| lower.get(body_start..).unwrap_or_default().find(tag))
                            .min()
                            .map_or(bytes.len(), |next| body_start + next)
                    });
                let text = cell_text(html.get(body_start..body_end).unwrap_or_default());
                if !text.is_empty() {
                    events.push(Event::Title(text, false));
                    pending_dt = None;
                }
                i = body_end;
            }
            ("div" | "section" | "fieldset", false) => {
                let Some(end) = tag_end(html, start) else {
                    break;
                };
                let tag = html.get(start..=end).unwrap_or_default();
                let anchored = attr_value(tag, "id").and_then(|id| anchors.get(&id).copied());
                if let Some(title) = anchored.or_else(|| pane_title(tag)) {
                    events.push(Event::Title(title.to_string(), true));
                    pending_dt = None;
                }
                i = end + 1;
            }
            ("tr", false) => {
                let Some(open_end) = tag_end(html, start) else {
                    break;
                };
                let body_start = open_end + 1;
                let body_end = lower
                    .get(body_start..)
                    .unwrap_or_default()
                    .find("</tr")
                    .map(|end| body_start + end)
                    .unwrap_or_else(|| {
                        lower
                            .get(body_start..)
                            .unwrap_or_default()
                            .find("<tr")
                            .map_or(bytes.len(), |next| body_start + next)
                    });
                events.push(Event::Row(row_cells(
                    html.get(body_start..body_end).unwrap_or_default(),
                    lower.get(body_start..body_end).unwrap_or_default(),
                )?));
                // A dt left pending across a row/heading must not
                // pair with a dd in a later section.
                pending_dt = None;
                i = body_end;
            }
            ("dt", false) => {
                let Some((text, next)) = element_text(html, &lower, start, "dt", &["<dd"]) else {
                    break;
                };
                pending_dt = Some(text);
                i = next;
            }
            ("dd", false) => {
                let Some((text, next)) = element_text(html, &lower, start, "dd", &["<dt"]) else {
                    break;
                };
                if let Some(label) = pending_dt.take() {
                    events.push(Event::Pair(label, text));
                }
                i = next;
            }
            _ => {
                i = start + 1;
            }
        }
        if events.len() > MAX_ROWS {
            return Err(ErpError::layout(
                PAGE,
                format!("more than {MAX_ROWS} rows on one page — refusing unbounded parse"),
            ));
        }
    }
    Ok(Scan {
        events,
        has_password_input,
    })
}

/// Inner text of one `dt`/`dd` and the index to resume from.
fn element_text(
    html: &str,
    lower: &str,
    start: usize,
    name: &str,
    stops: &[&str],
) -> Option<(String, usize)> {
    let open_end = tag_end(html, start)?;
    let body_start = open_end + 1;
    let close = format!("</{name}");
    let body_end = lower
        .get(body_start..)
        .unwrap_or_default()
        .find(&close)
        .map(|end| body_start + end)
        .unwrap_or_else(|| {
            stops
                .iter()
                .filter_map(|tag| lower.get(body_start..).unwrap_or_default().find(tag))
                .min()
                .map_or(lower.len(), |next| body_start + next)
        });
    Some((
        cell_text(html.get(body_start..body_end).unwrap_or_default()),
        body_end,
    ))
}

/// Offset of `</name` at a tag delimiter at/after `from` in the
/// ASCII-lowercased body.
fn find_raw_close(lower: &str, from: usize, name: &str) -> Option<usize> {
    let needle = format!("</{name}");
    let mut search = from;
    while let Some(offset) = lower.get(search..).and_then(|tail| tail.find(&needle)) {
        let at = search + offset;
        if lower
            .as_bytes()
            .get(at + needle.len())
            .is_none_or(|byte| byte.is_ascii_whitespace() || matches!(byte, b'/' | b'>'))
        {
            return Some(at);
        }
        search = at + needle.len();
    }
    None
}

/// Pane ids named by the tab strip itself: a link/button whose whole
/// printed text is one of the 11 tab names and whose `href="#…"`,
/// `data-target`/`data-bs-target` or `aria-controls` names a pane
/// id. This is the strip's own declaration of which pane is which,
/// so it anchors a pane even when the pane prints no heading and
/// its id is opaque — the Fees Details pane in particular then
/// closes identity instead of leaking into the previous tab. A
/// page URL carrying a fragment is navigation, never a pane
/// reference. An id claimed by two different tabs is ambiguous and
/// anchors nothing (heading/pane-slug anchoring still applies).
/// Comments and script/style raw text are skipped, as in the main
/// scan, so a scripted fake strip invents no anchors.
fn tab_link_anchors(html: &str, lower: &str) -> std::collections::HashMap<String, &'static str> {
    let mut anchors: std::collections::HashMap<String, &'static str> =
        std::collections::HashMap::new();
    let mut ambiguous: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut i = 0;
    while i < lower.len() {
        let Some(rel) = lower.get(i..).unwrap_or_default().find('<') else {
            break;
        };
        let start = i + rel;
        if lower.get(start..).unwrap_or_default().starts_with("<!--") {
            i = lower
                .get(start + 4..)
                .unwrap_or_default()
                .find("-->")
                .map_or(lower.len(), |end| start + 4 + end + 3);
            continue;
        }
        let (name, closing) = tag_name(lower, start);
        if !closing
            && matches!(
                name,
                "script" | "style" | "textarea" | "title" | "template" | "noscript"
            )
        {
            i = find_raw_close(lower, start, name).unwrap_or(lower.len());
            continue;
        }
        if closing || !matches!(name, "a" | "button") {
            i = start + 1;
            continue;
        }
        let Some(open_end) = tag_end(html, start) else {
            break;
        };
        let tag = html.get(start..=open_end).unwrap_or_default();
        let reference = ["aria-controls", "data-target", "data-bs-target"]
            .iter()
            .find_map(|attr| attr_value(tag, attr))
            .and_then(|raw| fragment_id(&raw))
            .or_else(|| {
                attr_value(tag, "href")
                    .filter(|raw| raw.trim_start().starts_with('#'))
                    .and_then(|raw| fragment_id(&raw))
            });
        let body_start = open_end + 1;
        let close = format!("</{name}");
        let body_end = lower
            .get(body_start..)
            .unwrap_or_default()
            .find(&close)
            .map_or(lower.len(), |end| body_start + end);
        if let Some(id) = reference
            && let Some(tab) = any_tab(&cell_text(
                html.get(body_start..body_end).unwrap_or_default(),
            ))
            && !ambiguous.contains(&id)
        {
            match anchors.get(&id) {
                Some(existing) if *existing != tab => {
                    anchors.remove(&id);
                    ambiguous.insert(id);
                }
                Some(_) => {}
                None if anchors.len() < 32 => {
                    anchors.insert(id, tab);
                }
                None => {}
            }
        }
        i = body_end;
    }
    anchors
}

/// The element id a tab reference names: `#pane` and a bare `pane`
/// (aria-controls) both name `pane`. An id carrying whitespace
/// names nothing here.
fn fragment_id(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let id = raw.strip_prefix('#').unwrap_or(raw).trim();
    if id.is_empty() || id.len() > 256 || id.chars().any(char::is_whitespace) {
        None
    } else {
        Some(id.to_string())
    }
}

/// Tab identity of a pane wrapper: only elements that declare
/// themselves a tab panel (`tab-pane` class, `tabpanel` role, or a
/// `tab`-bearing id) anchor a section, so ordinary layout divs whose
/// ids merely mention a word invent nothing. ASP.NET generated ids
/// (`ctl00_..._tabPersonalDetails`) match on the glued tab slug.
fn pane_title(tag: &str) -> Option<&'static str> {
    let id = attr_value(tag, "id").unwrap_or_default();
    let class = attr_value(tag, "class").unwrap_or_default();
    let role = attr_value(tag, "role").unwrap_or_default();
    let id_glued: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    // A `tab`-bearing id: `tab` as its own token, not the inside of
    // `table`/`stable`/`adjustable`, which are layout ids.
    let id_has_tab_token = id_glued.match_indices("tab").any(|(at, _)| {
        !id_glued
            .get(at + 3..)
            .is_some_and(|rest| rest.starts_with("le") || rest.starts_with("let"))
    });
    let is_pane = class
        .split_whitespace()
        .any(|c| c.eq_ignore_ascii_case("tab-pane"))
        || role.eq_ignore_ascii_case("tabpanel")
        || id_has_tab_token;
    if !is_pane {
        return None;
    }
    let haystack = format!(
        "{} {}",
        id_glued,
        class
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || c.is_whitespace())
            .map(|c| c.to_ascii_lowercase())
            .collect::<String>()
    );
    let mut matched: Option<&'static str> = None;
    for tab in ALL_TABS.iter() {
        let slug: String = tab
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_lowercase())
            .collect();
        if haystack.contains(&slug) {
            if matched.is_some() {
                // A wrapper naming two tabs is ambiguous: anchor
                // nothing identity-shaped. Returning an other-tab
                // title closes the current section, so a Fees pane
                // inside the wrapper cannot leak into the identity
                // tab that happened to sort first.
                return Some("Fees Details");
            }
            matched = Some(tab);
        }
    }
    matched
}

/// Tag name at `<` (lowercased input) and whether it closes.
fn tag_name(lower: &str, start: usize) -> (&str, bool) {
    let rest = lower.get(start + 1..).unwrap_or_default();
    let (rest, closing) = match rest.strip_prefix('/') {
        Some(rest) => (rest, true),
        None => (rest, false),
    };
    let end = rest
        .find(|c: char| !c.is_ascii_alphanumeric())
        .unwrap_or(rest.len());
    (rest.get(..end).unwrap_or_default(), closing)
}

/// Index of the `>` closing the tag at `start`, skipping quoted `>`.
fn tag_end(html: &str, start: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (offset, byte) in html.get(start..).unwrap_or_default().bytes().enumerate() {
        match quote {
            Some(open) if byte == open => quote = None,
            Some(_) => {}
            None if byte == b'"' || byte == b'\'' => quote = Some(byte),
            None if byte == b'>' => return Some(start + offset),
            None => {}
        }
    }
    None
}

/// One attribute's decoded value from a tag, name matched
/// ASCII-case-insensitively at an attribute position only: the word
/// inside a quoted value (`title=" id=fees"`) is not an attribute,
/// and `data-id` is not `id`. First occurrence wins, as in HTML.
fn attr_value(tag: &str, wanted: &str) -> Option<String> {
    parse_attrs(tag)
        .into_iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(wanted))
        .map(|(_, value)| value)
}

/// Whether a tag carries a real attribute of this name (boolean
/// attributes included; the word inside a quoted value is not one).
fn has_attr(tag: &str, wanted: &str) -> bool {
    parse_attrs(tag)
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case(wanted))
}

/// Attributes of one tag as (name, entity-decoded value) pairs,
/// parsed positionally so quoted values are skipped whole.
fn parse_attrs(tag: &str) -> Vec<(String, String)> {
    let bytes = tag.as_bytes();
    let mut attrs = Vec::new();
    let mut index = 0;
    // Skip `<`, an optional `/`, and the tag name.
    if bytes.get(index) == Some(&b'<') {
        index += 1;
    }
    if bytes.get(index) == Some(&b'/') {
        index += 1;
    }
    while bytes
        .get(index)
        .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
    {
        index += 1;
    }
    while index < bytes.len() {
        while bytes
            .get(index)
            .is_some_and(|byte| byte.is_ascii_whitespace() || *byte == b'/')
        {
            index += 1;
        }
        match bytes.get(index) {
            None | Some(b'>') => break,
            Some(_) => {}
        }
        let name_start = index;
        while bytes
            .get(index)
            .is_some_and(|byte| !byte.is_ascii_whitespace() && !matches!(byte, b'=' | b'>' | b'/'))
        {
            index += 1;
        }
        if index == name_start {
            index += 1;
            continue;
        }
        let name = tag.get(name_start..index).unwrap_or_default().to_string();
        while bytes
            .get(index)
            .is_some_and(|byte| byte.is_ascii_whitespace())
        {
            index += 1;
        }
        let mut value = String::new();
        if bytes.get(index) == Some(&b'=') {
            index += 1;
            while bytes
                .get(index)
                .is_some_and(|byte| byte.is_ascii_whitespace())
            {
                index += 1;
            }
            match bytes.get(index) {
                Some(quote @ (b'"' | b'\'')) => {
                    let value_start = index + 1;
                    let end = bytes
                        .get(value_start..)
                        .and_then(|tail| tail.iter().position(|byte| byte == quote))
                        .map_or(bytes.len(), |offset| value_start + offset);
                    value = decode_entities(tag.get(value_start..end).unwrap_or_default());
                    index = (end + 1).min(bytes.len());
                }
                Some(_) => {
                    let value_start = index;
                    while bytes.get(index).is_some_and(|byte| {
                        !byte.is_ascii_whitespace()
                            && *byte != b'>'
                            && !(*byte == b'/' && bytes.get(index + 1) == Some(&b'>'))
                    }) {
                        index += 1;
                    }
                    value = decode_entities(tag.get(value_start..index).unwrap_or_default());
                }
                None => {}
            }
        }
        if attrs.len() < 256 {
            attrs.push((name, value));
        }
    }
    attrs
}

/// Cell texts of one row body; `colspan` repeats the cell so pair
/// positions stay aligned (a merged title cell repeats into the
/// distinct-cell check). Wider than any real detail row is drift,
/// never silent truncation of identity fields.
fn row_cells(body: &str, lower: &str) -> ErpResult<Vec<Cell>> {
    const MAX_CELLS: usize = 64;
    let mut cells = Vec::new();
    let mut i = 0;
    while i < lower.len() {
        let Some(rel) = lower.get(i..).unwrap_or_default().find('<') else {
            break;
        };
        let start = i + rel;
        let (name, closing) = tag_name(lower, start);
        if closing || (name != "td" && name != "th") {
            i = start + 1;
            continue;
        }
        let Some(open_end) = tag_end(body, start) else {
            break;
        };
        let span = span_attr(lower.get(start..open_end).unwrap_or_default(), "colspan");
        let rowspan = span_attr(lower.get(start..open_end).unwrap_or_default(), "rowspan");
        let cell_start = open_end + 1;
        let mut cell_end = lower.len();
        let mut j = cell_start;
        while j < lower.len() {
            let Some(rel) = lower.get(j..).unwrap_or_default().find('<') else {
                break;
            };
            let tag_at = j + rel;
            let (inner, _) = tag_name(lower, tag_at);
            if inner == "td" || inner == "th" || inner == "tr" {
                cell_end = tag_at;
                break;
            }
            j = tag_at + 1;
        }
        let text = cell_text(body.get(cell_start..cell_end).unwrap_or_default());
        if text.len() > 64 * 1024 {
            return Err(ErpError::layout(PAGE, "label/value cell exceeds size cap"));
        }
        for _ in 0..span {
            if cells.len() >= MAX_CELLS {
                return Err(ErpError::layout(
                    PAGE,
                    format!("label/value row wider than {MAX_CELLS} cells"),
                ));
            }
            cells.push(Cell {
                text: text.clone(),
                is_header: name == "th",
                colspan: span,
                rowspan,
            });
        }
        i = cell_end;
    }
    Ok(cells)
}

fn span_attr(tag_lower: &str, attr: &str) -> usize {
    // Attribute position only: `colspan=64` inside a quoted title or
    // a `data-colspan` attribute must not repeat the cell.
    let Some(value) = attr_value(tag_lower, attr) else {
        return 1;
    };
    let digits: String = value
        .trim()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse::<usize>().unwrap_or(1).clamp(1, 64)
}

/// Visible text of a cell/heading: tags stripped, entities decoded,
/// whitespace (including `&nbsp;`) collapsed. A read-only input's
/// printed value and a select's selected option are the value the
/// student sees, so they count as text; hidden/submit/password
/// inputs carry no display value and contribute nothing.
fn cell_text(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let mut out = String::with_capacity(html.len());
    let mut i = 0;
    while i < html.len() {
        match html.get(i..).unwrap_or_default().chars().next() {
            Some('<') => {
                let (name, closing) = tag_name(&lower, i);
                let end = tag_end(html, i).map_or(html.len(), |end| end + 1);
                if !closing && name == "input" {
                    let tag = html.get(i..end).unwrap_or_default();
                    let kind = attr_value(tag, "type").unwrap_or_default();
                    // Allowlist, trimmed: a denylist read
                    // `type="hidden "` (trailing space) and any
                    // invented secret-bearing type as printed text.
                    if matches!(
                        kind.trim().to_ascii_lowercase().as_str(),
                        "" | "text"
                            | "email"
                            | "tel"
                            | "number"
                            | "date"
                            | "search"
                            | "url"
                            | "readonly"
                    ) && let Some(value) = attr_value(tag, "value")
                    {
                        out.push(' ');
                        out.push_str(&value);
                        out.push(' ');
                    }
                    i = end;
                } else if !closing && name == "select" {
                    let close = lower
                        .get(end..)
                        .unwrap_or_default()
                        .find("</select")
                        .map_or(html.len(), |rel| end + rel);
                    out.push(' ');
                    out.push_str(&selected_option_text(
                        html.get(end..close).unwrap_or_default(),
                    ));
                    out.push(' ');
                    i = tag_end(html, close).map_or(html.len(), |e| e + 1);
                } else if !closing && (name == "script" || name == "style") {
                    let close_tag = format!("</{name}");
                    i = lower
                        .get(end..)
                        .unwrap_or_default()
                        .find(&close_tag)
                        .map_or(html.len(), |rel| end + rel);
                } else {
                    out.push(' ');
                    i = end;
                }
            }
            Some('&') => {
                let (decoded, consumed) = decode_entity(html.get(i..).unwrap_or_default());
                out.push(decoded);
                i += consumed;
            }
            Some(c) => {
                out.push(c);
                i += c.len_utf8();
            }
            None => break,
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The option a select displays: the `selected` one, else the first.
fn selected_option_text(options_html: &str) -> String {
    let lower = options_html.to_ascii_lowercase();
    let mut first: Option<String> = None;
    let mut i = 0;
    while i < lower.len() {
        let Some(rel) = lower.get(i..).unwrap_or_default().find("<option") else {
            break;
        };
        let start = i + rel;
        // `<optionx>` is not an option.
        if !lower
            .as_bytes()
            .get(start + "<option".len())
            .is_none_or(|byte| byte.is_ascii_whitespace() || matches!(byte, b'/' | b'>'))
        {
            i = start + "<option".len();
            continue;
        }
        let Some(open_end) = tag_end(options_html, start) else {
            break;
        };
        let body_start = open_end + 1;
        let body_end = lower
            .get(body_start..)
            .unwrap_or_default()
            .find("</option")
            .map(|end| body_start + end)
            .unwrap_or_else(|| {
                lower
                    .get(body_start..)
                    .unwrap_or_default()
                    .find("<option")
                    .map_or(lower.len(), |next| body_start + next)
            });
        let text = cell_text(options_html.get(body_start..body_end).unwrap_or_default());
        if has_attr(
            options_html.get(start..=open_end).unwrap_or_default(),
            "selected",
        ) {
            return text;
        }
        if first.is_none() {
            first = Some(text);
        }
        i = body_end;
    }
    first.unwrap_or_default()
}

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(rest.get(..at).unwrap_or_default());
        let (decoded, consumed) = decode_entity(rest.get(at..).unwrap_or_default());
        out.push(decoded);
        rest = rest.get(at + consumed..).unwrap_or_default();
    }
    out.push_str(rest);
    out
}

/// One entity at the head of `text`; unknown entities stay literal.
fn decode_entity(text: &str) -> (char, usize) {
    const NAMED: [(&str, char); 7] = [
        ("&nbsp;", '\u{a0}'),
        ("&amp;", '&'),
        ("&lt;", '<'),
        ("&gt;", '>'),
        ("&quot;", '"'),
        ("&apos;", '\''),
        ("&#39;", '\''),
    ];
    for (entity, decoded) in NAMED {
        if text.starts_with(entity) {
            return (decoded, entity.len());
        }
    }
    if let Some(rest) = text.strip_prefix("&#")
        && let Some(semi) = rest.find(';').filter(|end| *end <= 8)
    {
        let code = rest.get(..semi).unwrap_or_default();
        let value = match code.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok(),
            None => code.parse::<u32>().ok(),
        };
        if let Some(c) = value.and_then(char::from_u32) {
            return (c, 2 + semi + 1);
        }
    }
    ('&', 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parsers::mentor::parse_mentor;

    /// One section row carrying the per-row maximum of 256 generic
    /// fields (~1.1 KiB of body per row).
    fn section_row(kind: &str) -> String {
        section_row_titled(kind, "T")
    }

    fn section_row_titled(kind: &str, title: &str) -> String {
        format!(
            "<tr data-mock-row=\"{kind}\" data-title=\"{title}\" data-fields=\"{}\">",
            "a=b;".repeat(256)
        )
    }

    #[test]
    fn detail_section_fields_share_the_page_total_cap() {
        // Normal body (the required identity tabs) parses and retains
        // every field.
        let html = format!(
            "<!-- MOCK FIXTURE -->{}",
            IDENTITY_TABS
                .iter()
                .map(|tab| section_row_titled("detail-section", tab))
                .collect::<String>()
        );
        let data = parse_student_detail(&html, 0).expect("small detail page parses");
        assert_eq!(data.sections.len(), 4);
        assert_eq!(data.sections[0].fields.len(), 256);

        // Crafted body: 500 sections x 256 fields = 128_000 fields
        // from ~0.54 MiB, over MAX_TOTAL_FIELDS (100_000) while every
        // per-row/per-kind cap is respected. Before the shared budget
        // this materialised all 128k LabelValues (~3.9M from a full
        // 16 MiB body). Must now fail safe with a layout error — for
        // the mentor tab too, which shares this helper.
        let html = format!(
            "<!-- MOCK FIXTURE -->{}",
            section_row("detail-section").repeat(500)
        );
        assert!(html.len() < 16 * 1024 * 1024);
        assert!(parse_student_detail(&html, 0).is_err());

        let html = format!(
            "<!-- MOCK FIXTURE -->{}",
            section_row("mentor-section").repeat(500)
        );
        assert!(parse_mentor(&html, 0).is_err());
    }

    #[test]
    fn section_with_only_blank_values_is_drift() {
        // Labels present, every value blank: a blank card, not data —
        // it must not parse as a non-empty section over good cache.
        let html = "<!-- MOCK FIXTURE --><div data-mock-row=\"detail-section\" \
                    data-title=\"Personal Details\" data-fields=\"Name=;PRN=  \"></div>";
        assert!(parse_student_detail(html, 0).is_err());
        // One real value among blanks is a section (full required page).
        let html = "<!-- MOCK FIXTURE -->\
            <div data-mock-row=\"detail-section\" data-title=\"Personal Details\" \
                 data-fields=\"Name=Mock;PRN=\"></div>\
            <div data-mock-row=\"detail-section\" data-title=\"Parents Details\" \
                 data-fields=\"Father Name=Mock Father\"></div>\
            <div data-mock-row=\"detail-section\" data-title=\"Address Details\" \
                 data-fields=\"City=Mock City\"></div>\
            <div data-mock-row=\"detail-section\" data-title=\"Previous Education\" \
                 data-fields=\"Exam=Mock HSC\"></div>";
        let data = parse_student_detail(html, 0).expect("section parses");
        assert_eq!(data.sections.len(), 4);
    }

    #[test]
    fn mock_fields_are_stripped_and_attr_values_are_positional() {
        // A fee/secret field inside a mock identity section is
        // stripped exactly as on the real path.
        let html = "<!-- MOCK FIXTURE -->\
            <div data-mock-row=\"detail-section\" data-title=\"Personal Details\" \
                 data-fields=\"Name=Mock;Fee Amount=100;API Key=secret\"></div>\
            <div data-mock-row=\"detail-section\" data-title=\"Parents Details\" \
                 data-fields=\"Father Name=Mock Father\"></div>\
            <div data-mock-row=\"detail-section\" data-title=\"Address Details\" \
                 data-fields=\"City=Mock City\"></div>\
            <div data-mock-row=\"detail-section\" data-title=\"Previous Education\" \
                 data-fields=\"Exam=Mock HSC\"></div>";
        let data = parse_student_detail(html, 0).expect("parses");
        let labels: Vec<&str> = data.sections[0]
            .fields
            .iter()
            .map(|field| field.label.as_str())
            .collect();
        assert_eq!(labels, vec!["Name"]);
        // Quoted-value fakes name no attribute; `type="hidden "`
        // (trailing space) is still a hidden input, never text.
        assert_eq!(
            attr_value("<div title=\" id=fees\" id=\"real\">", "id").as_deref(),
            Some("real")
        );
        assert_eq!(cell_text("<input type=\"hidden \" value=\"secret\">"), "");
        assert_eq!(cell_text("<input type=\"text\" value=\"Mock\">"), "Mock");
        // A label/value row whose cells agree is data, not furniture.
        assert!(!is_stripped_field("City"));
    }
}
