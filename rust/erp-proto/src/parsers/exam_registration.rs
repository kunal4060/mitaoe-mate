//! EXAM REGISTRATION grid parser (Examination menu). Real structure
//! verified 22 Dec 2026 (docs/REAL-STRUCTURE-ANALYSIS-22DEC.md): a
//! label/value header, a Report button, and a table whose headers are
//! exactly `[All | Course Code | Course Name | Credit | Course Type |
//! Exam Type]` — there is NO Status column on the real page. The 13
//! captured rows each carried a checked DISABLED checkbox in the All
//! cell, every Exam Type was `Regular`, and the student was already
//! registered.
//!
//! Real extraction anchors only on that exact header row, in that
//! order and spelling (cell whitespace collapsed): a reordered,
//! renamed, extended (fee/personal/action column) or old
//! Status-anchored grid is layout drift, never a best-effort parse.
//! Course Code/Name map to the typed fields; Credit, Course Type and
//! Exam Type ride verbatim in `extra` under their printed headers.
//! The one registered state the capture verifies — exactly one
//! checked+disabled checkbox and no text in the All cell — derives
//! `status = "REGISTERED"`. Every other checkbox shape (unchecked
//! and/or enabled, missing, multiple, text beside the box) is
//! uncaptured: it is loud drift, never an invented `NOT REGISTERED`
//! and never a silent `None` (which downstream reads as not
//! registered). Capturing an unregistered page is what would let
//! those shapes mean something.
//!
//! Label/value header pairs printed before the grid (2/4/6-cell pair
//! rows whose labels carry `:` furniture or sit in `<th>` beside a
//! `<td>` value) are preserved generically: the row type has no
//! page-level generic field, so the surviving pairs ride at the head
//! of every row's `extra`, and a Semester/Session pair also fills the
//! typed page term. Personal pairs (student name, PRN/roll, contact,
//! …) and payment pairs are stripped, never stored; the Report
//! button is a write/report affordance and is never carried. An
//! empty grid therefore keeps only the typed term — generic header
//! pairs have no row to ride on (a type-level page field would fix
//! that; out of this parser's scope).
//!
//! Payment is permanently out of the app: no fee/payment column,
//! value or pay action ever reaches the cache. A body carrying the
//! mock marker still parses through the mock fixture format
//! (fallback for the fixture suite, whose invented rows do carry a
//! printed status); a body with neither the marker nor the exact
//! real header is layout drift, never a silent empty grid.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{
    MAX_BODY_BYTES, MAX_ROWS, MockRow, PageBudget, mock_page_attr, mock_rows,
};
use crate::term::MAX_TERM_LABEL_CHARS;
use crate::types::{ExamRegistrationData, ExamRegistrationRow, LabelValue};

pub const PAGE: &str = "exam_registration";

/// Row attributes that name the registration kind. The Exam Time Table
/// prints this column as Regular/Backlog (`data-regular-backlog` in
/// the mock encoding); the registration fixture labels it Exam Type.
/// Whichever spelling a capture uses, the value is preserved in
/// `extra` under its printed label — absent stays absent, never a
/// defaulted `Regular`.
const KIND_ATTRS: [(&str, &str); 5] = [
    ("regular-backlog", "Regular/Backlog"),
    ("exam-type", "Exam Type"),
    ("registration-kind", "Registration Kind"),
    ("registration-type", "Registration Type"),
    ("type", "Type"),
];

pub fn parse_exam_registration(
    html: &str,
    fetched_at_unix: u64,
) -> ErpResult<ExamRegistrationData> {
    if html.contains("MOCK FIXTURE") {
        parse_mock_exam_registration(html, fetched_at_unix)
    } else {
        parse_real_exam_registration(html, fetched_at_unix)
    }
}

/// Mock-fixture extraction (fallback; see module docs).
fn parse_mock_exam_registration(
    html: &str,
    fetched_at_unix: u64,
) -> ErpResult<ExamRegistrationData> {
    let mut budget = PageBudget::new();
    let mut rows = Vec::new();
    for row in mock_rows(PAGE, html, "exam-registration-row", &mut budget)? {
        // Fixture rows carry a printed status (the real grid derives
        // it from the All checkbox instead): a fixture row without
        // it is drift, and defaulting it to `None` would read
        // downstream as "not registered" (`is_registered` false).
        let status = row.require(PAGE, "status")?.to_string();
        // A payment state is not a registration status. Surfacing it
        // would put an exam-fee payment surface in the cache, and
        // rewriting it to a guessed registration state would invent
        // data — so it is loud drift, keeping the previous cache.
        if is_payment_text(&status) {
            return Err(ErpError::layout(
                PAGE,
                "exam registration status is a payment state, not a registration status",
            ));
        }
        let mut extra = row.fields(PAGE, &mut budget)?;
        extra.retain(|field| !is_payment_field(field) && !is_personal_field(field));
        for (attr, label) in KIND_ATTRS {
            if let Some(value) = row.get(attr)
                && !is_payment_text(value)
            {
                extra.push(LabelValue {
                    label: label.to_string(),
                    value: value.to_string(),
                });
            }
        }
        rows.push(ExamRegistrationRow {
            course_code: optional_identity(&row, "code")?,
            course_name: row.opt_string("course"),
            semester: optional_identity(&row, "semester")?,
            status: Some(status),
            extra,
        });
    }
    Ok(ExamRegistrationData {
        semester: optional_page_identity(html, "semester")?,
        session: optional_page_identity(html, "session")?,
        rows,
        fetched_at_unix,
    })
}

/// An optional identity value (course code, semester): absent or
/// blank stays `None` — never invented — but a printed value carrying
/// control characters is drift, exactly as a required identity is
/// refused by `MockRow::require_identity`. The value is never echoed
/// in the error.
fn optional_identity(row: &MockRow, key: &str) -> ErpResult<Option<String>> {
    match row.get(key) {
        None => Ok(None),
        Some(value) if value.chars().any(char::is_control) => Err(ErpError::layout(
            PAGE,
            format!("data-{key} identity contains control characters"),
        )),
        Some(value) => Ok(Some(value.to_string())),
    }
}

/// Page-level counterpart of [`optional_identity`] for the term
/// identity (semester/session) the cache is filed under.
fn optional_page_identity(html: &str, key: &str) -> ErpResult<Option<String>> {
    match mock_page_attr(html, key) {
        None => Ok(None),
        Some(value) if value.chars().any(char::is_control) => Err(ErpError::layout(
            PAGE,
            format!("data-mock-{key} identity contains control characters"),
        )),
        Some(value) if value.chars().count() > MAX_TERM_LABEL_CHARS => Err(ErpError::layout(
            PAGE,
            format!("data-mock-{key} identity exceeds {MAX_TERM_LABEL_CHARS} characters"),
        )),
        Some(value) => Ok(Some(value)),
    }
}

/// Label tokens that name an exam-fee/payment column. Token matching
/// (not substring) keeps innocent labels such as `Feedback` or a
/// registration `Due Date` intact.
const PAYMENT_LABEL_TOKENS: &[&str] = &[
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
    "upi",
    "hdfc",
    "razorpay",
    "paytm",
    "phonepe",
    "gpay",
    "billing",
    "invoice",
    "amount",
    "balance",
];

/// Compact (separator-free) label shapes token matching would miss,
/// e.g. `OnlinePayment`, `PayNow`, `TotalDue`.
const PAYMENT_COMPACT_SHAPES: &[&str] = &[
    "payment",
    "paynow",
    "payfee",
    "feepay",
    "payonline",
    "onlinepay",
    "checkout",
    "gateway",
    "totaldue",
    "amountdue",
    "feedue",
    "feepaid",
];

fn tokens(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

fn compact(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// True when free text names a payment state/action rather than a
/// registration state or kind (`Fee Paid`, `Payment Pending`,
/// `Pay Now`). Used for the typed status and kind values, where the
/// whole value is the state — never for course names, where a word
/// like "Payment" is ordinary subject matter.
fn is_payment_text(text: &str) -> bool {
    let compact = compact(text);
    PAYMENT_COMPACT_SHAPES
        .iter()
        .any(|shape| compact.contains(shape))
        || tokens(text)
            .iter()
            .any(|token| PAYMENT_LABEL_TOKENS.contains(&token.as_str()))
}

/// True when a generic field is an exam-fee/payment column, a pay
/// action/link, or a payment state hiding under a neutral label
/// (`Remarks=Fee paid`), and so must not reach the cache. The one
/// exception is a subject label: a course named "Payment Systems"
/// is ordinary subject matter, not a payment surface.
fn is_payment_field(field: &LabelValue) -> bool {
    if is_payment_text(&field.label) {
        return true;
    }
    if !is_payment_text(&field.value) {
        return false;
    }
    // Only a plainly subject-naming label exempts the value: an
    // `Exam Type` / `Name` field carrying `Fee Paid` is a payment
    // state, not subject matter.
    !matches!(
        normalise_header(&field.label).as_str(),
        "course"
            | "subject"
            | "paper"
            | "course name"
            | "subject name"
            | "paper name"
            | "course title"
            | "subject title"
            | "title"
    )
}

/// Header/label comparison form: alphanumeric tokens, lowercased,
/// joined by one space (`Regular/Backlog` → `regular backlog`,
/// `Session :` → `session`). Stored text is never in this form.
fn normalise_header(text: &str) -> String {
    tokens(text).join(" ")
}

/// True when a label names the student rather than the exam
/// registration (student/candidate name, PRN/roll, contact, family,
/// …). Such a pair is identity data, not registration data, and is
/// stripped wherever it prints — header block or mock extra alike.
/// A bare `Name` counts (beside this grid it is at least as likely
/// the student's as a course's); `Course Name` does not.
fn is_personal_label(label: &str) -> bool {
    let normalised = normalise_header(label);
    if matches!(
        normalised.as_str(),
        "name"
            | "student name"
            | "candidate name"
            | "father name"
            | "mother name"
            | "guardian name"
            | "registration no"
            | "registration number"
            | "student id"
            | "candidate id"
            | "roll no"
            | "roll number"
    ) {
        return true;
    }
    tokens(label).iter().any(|token| {
        matches!(
            token.as_str(),
            "student"
                | "candidate"
                | "prn"
                | "roll"
                | "enrollment"
                | "enrolment"
                | "email"
                | "mobile"
                | "phone"
                | "contact"
                | "dob"
                | "birth"
                | "address"
                | "aadhaar"
                | "aadhar"
                | "photo"
                | "photograph"
                | "signature"
                | "gender"
                | "caste"
                | "religion"
                | "father"
                | "mother"
                | "guardian"
                | "blood"
                | "username"
                | "password"
        )
    })
}

fn is_personal_field(field: &LabelValue) -> bool {
    is_personal_label(&field.label)
}

/// Write/report affordance labels (`Report`, `Register`, …): the
/// button itself is never read, and a pair wearing its label is
/// chrome, not a header field.
fn is_action_label(label: &str) -> bool {
    matches!(
        normalise_header(label).as_str(),
        "report"
            | "submit"
            | "register"
            | "action"
            | "actions"
            | "select"
            | "all"
            | "download"
            | "print"
    )
}

// ---------------------------------------------------------------------------
// Real-layout extraction: exact-header HTML table parsing.
//
// A purpose-built table scanner, not a general HTML parser: it only
// materialises `<tr>` rows of `<td>`/`<th>` cells — text, header-ness
// and the checked/disabled state of any checkbox inside the cell
// (comments and raw-text elements are skipped, so lookalike markup
// in a script can invent no registrations; `display:none` content
// and unselected dropdown options are not printed text and are not
// read; no id, value or href is ever materialised) — tracks the
// innermost enclosing table, and notes password inputs (the login
// bounce). Caps mirror the mock path: body size, row count, cell
// count/text — a hostile body fails typed, never allocates unbounded.
// ---------------------------------------------------------------------------

/// The real grid's headers, exact and in order (22 Dec 2026 capture).
/// This row — and only this row — anchors the grid: no Status column
/// exists on the real page, so the old Status anchor is gone.
const REAL_HEADERS: [&str; 6] = [
    "All",
    "Course Code",
    "Course Name",
    "Credit",
    "Course Type",
    "Exam Type",
];

/// Most label/value header pairs preserved; the real block prints a
/// handful, so more is a different page wearing this grid.
const MAX_HEADER_FIELDS: usize = 64;

fn is_exact_header(row: &RealRow) -> bool {
    row.raw_cells == REAL_HEADERS.len()
        && row.cells.len() == REAL_HEADERS.len()
        && row.cells.iter().all(|cell| cell.rowspan == 1)
        && row
            .cells
            .iter()
            .zip(REAL_HEADERS)
            .all(|(cell, header)| cell.text == header)
}

fn parse_real_exam_registration(
    html: &str,
    fetched_at_unix: u64,
) -> ErpResult<ExamRegistrationData> {
    if html.len() > MAX_BODY_BYTES {
        return Err(ErpError::layout(
            PAGE,
            format!("body exceeds {MAX_BODY_BYTES} byte parser cap"),
        ));
    }
    let scan = scan_table_rows(html)?;

    let header_indices: Vec<usize> = scan
        .rows
        .iter()
        .enumerate()
        .filter(|(_, row)| is_exact_header(row))
        .map(|(index, _)| index)
        .collect();
    let Some(&first_header) = header_indices.first() else {
        // No exact grid at all. A password field means the session
        // bounced to the login page — SessionExpired (sign in
        // again), not layout drift.
        if scan.has_password_input {
            return Err(ErpError::SessionExpired);
        }
        return Err(ErpError::layout(
            PAGE,
            "no exam registration grid with the exact headers \
             [All | Course Code | Course Name | Credit | Course Type | Exam Type] found",
        ));
    };

    // The label/value header block prints before the grid; pairs
    // after it (footer chrome, another widget) are not this page's
    // header and are never read.
    let header_fields = label_value_header_fields(scan.rows.get(..first_header).unwrap_or(&[]))?;
    let (semester, session) = typed_term(&header_fields)?;

    // Walk the rows in printed order; an exact header activates its
    // table's grid (a paging repeat or a split grid re-activates the
    // same exact shape), and following rows of an active table are
    // its data rows. Rows of other tables — nav, filters, a nested
    // table inside a cell — are not this grid.
    let mut active_tables: Vec<usize> = Vec::new();
    let mut rows = Vec::new();
    for (index, row) in scan.rows.iter().enumerate() {
        if header_indices.contains(&index) {
            if !active_tables.contains(&row.table) {
                active_tables.push(row.table);
            }
            continue;
        }
        if !active_tables.contains(&row.table) {
            continue;
        }
        if let Some(parsed) = parse_real_row(row, &header_fields)? {
            rows.push(parsed);
        }
    }
    Ok(ExamRegistrationData {
        semester,
        session,
        rows,
        fetched_at_unix,
    })
}

/// Generic label/value pairs from the header block before the grid:
/// 2/4/6-cell pair rows whose every label is non-empty and either
/// carries `:` furniture or sits in a `<th>` beside a `<td>` value
/// (the pair shape; a plain two-cell chrome row — menu, title —
/// does not qualify). Labels keep their printed spelling minus the
/// `:` furniture, values are verbatim, exact duplicates collapse to
/// one, and personal/payment/action pairs are stripped, never
/// stored. A surviving pair carrying control characters is drift;
/// its text is never echoed.
fn label_value_header_fields(rows: &[RealRow]) -> ErpResult<Vec<LabelValue>> {
    let mut fields: Vec<LabelValue> = Vec::new();
    for row in rows {
        if row.raw_cells != row.cells.len()
            || !matches!(row.cells.len(), 2 | 4 | 6)
            || row.cells.iter().any(|cell| cell.rowspan != 1)
        {
            continue;
        }
        let pairs: Vec<(&RealCell, &RealCell)> = row
            .cells
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[label, value]| (label, value))
            .collect();
        let pair_shaped = pairs.iter().all(|(label, value)| {
            !clean_label(&label.text).is_empty()
                && (label.text.trim_end().ends_with(':') || (label.is_header && !value.is_header))
        });
        if !pair_shaped {
            continue;
        }
        for (label, value) in pairs {
            let field = LabelValue {
                label: clean_label(&label.text),
                value: value.text.clone(),
            };
            if is_personal_field(&field)
                || is_payment_field(&field)
                || is_action_label(&field.label)
            {
                continue;
            }
            if field.label.chars().any(char::is_control)
                || field.value.chars().any(char::is_control)
            {
                return Err(ErpError::layout(
                    PAGE,
                    "exam registration header field contains control characters",
                ));
            }
            if fields.contains(&field) {
                continue;
            }
            if fields.len() >= MAX_HEADER_FIELDS {
                return Err(ErpError::layout(
                    PAGE,
                    format!(
                        "more than {MAX_HEADER_FIELDS} label/value header fields — \
                         refusing unbounded parse"
                    ),
                ));
            }
            fields.push(field);
        }
    }
    Ok(fields)
}

/// A printed label minus its `:` furniture (`Session :` → `Session`);
/// spelling and case otherwise verbatim.
fn clean_label(text: &str) -> String {
    text.trim().trim_end_matches(':').trim().to_string()
}

/// Page semester/session from the header pairs, when printed under
/// those labels; absent stays `None`, never invented from the rows.
/// Conflicting repeats are ambiguous — drift, never first-wins —
/// and a present-but-malformed term (control characters, overlong)
/// can never form a term identity, so it is drift too. The value is
/// never echoed.
fn typed_term(fields: &[LabelValue]) -> ErpResult<(Option<String>, Option<String>)> {
    let mut semester: Option<String> = None;
    let mut session: Option<String> = None;
    for field in fields {
        let (slot, kind) = match normalise_header(&field.label).as_str() {
            "semester" | "sem" => (&mut semester, "semester"),
            "session" | "academic session" => (&mut session, "session"),
            _ => continue,
        };
        if field.value.is_empty() {
            continue;
        }
        if field.value.chars().any(char::is_control) {
            return Err(ErpError::layout(
                PAGE,
                format!("{kind} header identity contains control characters"),
            ));
        }
        if field.value.chars().count() > MAX_TERM_LABEL_CHARS {
            return Err(ErpError::layout(
                PAGE,
                format!("{kind} header identity exceeds {MAX_TERM_LABEL_CHARS} characters"),
            ));
        }
        match slot {
            Some(existing) if *existing != field.value => {
                return Err(ErpError::layout(
                    PAGE,
                    format!("conflicting printed {kind} header labels"),
                ));
            }
            _ => *slot = Some(field.value.clone()),
        }
    }
    Ok((semester, session))
}

/// One data row of the exact grid; `None` for structural rows
/// (blank spacers, the empty-template/pager single-cell shape).
fn parse_real_row(
    row: &RealRow,
    header_fields: &[LabelValue],
) -> ErpResult<Option<ExamRegistrationRow>> {
    if row
        .cells
        .iter()
        .all(|cell| cell.text.is_empty() && cell.checkboxes.is_empty())
    {
        return Ok(None);
    }
    if row.raw_cells == 1 {
        let text = row
            .cells
            .first()
            .map(|cell| cell.text.as_str())
            .unwrap_or_default();
        // A single cell spanning the grid is the empty template, a
        // pager or a footnote — structural, not a registration. A
        // lone unspanned cell is a drifted data row: loud, never
        // silently dropped.
        if row.first_colspan >= REAL_HEADERS.len() || is_empty_message(text) || is_pager_text(text)
        {
            return Ok(None);
        }
    }
    if row.cells.iter().any(|cell| cell.rowspan != 1) {
        return Err(ErpError::layout(
            PAGE,
            "exam registration row carries a rowspan cell — columns would shift",
        ));
    }
    if row.cells.len() != REAL_HEADERS.len() || row.raw_cells != REAL_HEADERS.len() {
        return Err(ErpError::layout(
            PAGE,
            format!(
                "exam registration row has {} cells, exact header has {}",
                row.raw_cells,
                REAL_HEADERS.len()
            ),
        ));
    }
    let cell = |index: usize| row.cells.get(index);
    // The All cell: the capture verifies exactly one shape —
    // checked+disabled, no text — and that shape alone derives the
    // registered state. Every other shape is uncaptured and loud
    // drift (see module docs); the shape is named, never a value.
    let Some(all) = cell(0) else {
        return Err(ErpError::layout(
            PAGE,
            "exam registration row has no All cell",
        ));
    };
    if !all.text.is_empty() {
        return Err(ErpError::layout(
            PAGE,
            "exam registration All cell carries text beside its checkbox — \
             uncaptured shape, registered state not derived",
        ));
    }
    match all.checkboxes.as_slice() {
        [checkbox] if checkbox.checked && checkbox.disabled => {}
        [] => {
            return Err(ErpError::layout(
                PAGE,
                "exam registration All cell has no checkbox — \
                 uncaptured shape, registered state not derived",
            ));
        }
        [checkbox] => {
            let shape = match (checkbox.checked, checkbox.disabled) {
                (true, false) => "checked and enabled",
                (false, true) => "unchecked and disabled",
                _ => "unchecked and enabled",
            };
            return Err(ErpError::layout(
                PAGE,
                format!(
                    "exam registration All cell checkbox is {shape} — \
                     uncaptured shape, registered state not derived"
                ),
            ));
        }
        _ => {
            return Err(ErpError::layout(
                PAGE,
                "exam registration All cell has more than one checkbox — \
                 uncaptured shape, registered state not derived",
            ));
        }
    }
    let course_code = required_cell(cell(1), "Course Code")?.to_string();
    let course_name = required_cell(cell(2), "Course Name")?.to_string();
    // Header pairs first (generic page context; see module docs),
    // then Credit / Course Type / Exam Type verbatim under their
    // printed headers. A payment state hiding in one of those
    // values is stripped, never carried.
    let mut extra: Vec<LabelValue> = header_fields.to_vec();
    for (index, header) in [(3, "Credit"), (4, "Course Type"), (5, "Exam Type")] {
        let field = LabelValue {
            label: header.to_string(),
            value: required_cell(cell(index), header)?.to_string(),
        };
        if !is_payment_text(&field.value) && !is_payment_field(&field) {
            extra.push(field);
        }
    }
    Ok(Some(ExamRegistrationRow {
        course_code: Some(course_code),
        course_name: Some(course_name),
        // No semester column on the real grid; the page term rides
        // on the payload, not invented onto each row.
        semester: None,
        status: Some("REGISTERED".to_string()),
        extra,
    }))
}

/// A required printed cell: blank is column drift (the real grid
/// prints every column on every row), and a value carrying control
/// characters is drift; the value is never echoed.
fn required_cell<'a>(cell: Option<&'a RealCell>, column: &str) -> ErpResult<&'a str> {
    let text = cell.map(|cell| cell.text.as_str()).unwrap_or_default();
    if text.is_empty() {
        return Err(ErpError::layout(
            PAGE,
            format!("exam registration row has a blank {column} cell"),
        ));
    }
    if text.chars().any(char::is_control) {
        return Err(ErpError::layout(
            PAGE,
            format!("{column} identity contains control characters"),
        ));
    }
    Ok(text)
}

/// The grid's empty-template wording (`No records found`, …).
fn is_empty_message(text: &str) -> bool {
    let normalised = normalise_header(text);
    [
        "no record",
        "no data",
        "no registration",
        "no exam",
        "no rows",
        "record not found",
        "data not found",
    ]
    .iter()
    .any(|prefix| normalised.starts_with(prefix))
}

/// A GridView pager row: page numbers only.
fn is_pager_text(text: &str) -> bool {
    !text.is_empty()
        && text
            .split_whitespace()
            .all(|part| part.bytes().all(|byte| byte.is_ascii_digit()))
}

/// Most cells materialised on one row (colspan-expanded).
const MAX_CELLS_PER_ROW: usize = 64;
/// Most cells materialised across one page parse.
const MAX_TOTAL_CELLS: usize = 100_000;
/// Longest cell text retained; a course name is far below this.
const MAX_CELL_BYTES: usize = 64 * 1024;
/// Deepest element nesting tracked (hidden-content suppression);
/// ASP.NET master pages nest far shallower.
const MAX_ELEMENT_DEPTH: usize = 512;

/// One printed checkbox inside a cell: only its checked/disabled
/// state — never its id, name or value.
#[derive(Clone, Copy)]
struct Checkbox {
    checked: bool,
    disabled: bool,
}

struct RealCell {
    text: String,
    /// Printed as `<th>` (label/value pair shape).
    is_header: bool,
    checkboxes: Vec<Checkbox>,
    rowspan: usize,
}

struct RealRow {
    /// Colspan-expanded cells: a spanned cell is followed by empty
    /// fillers so indices line up with the header's.
    cells: Vec<RealCell>,
    /// Cells as printed, before colspan expansion.
    raw_cells: usize,
    first_colspan: usize,
    /// Innermost enclosing `<table>` (0 = row outside any table).
    table: usize,
}

struct RealScan {
    rows: Vec<RealRow>,
    has_password_input: bool,
}

struct RowBuilder {
    cells: Vec<RealCell>,
    raw_cells: usize,
    first_colspan: usize,
    table: usize,
}

/// A `<select>` inside a cell: only the selected option is printed
/// text. No selected option means the kind/status was not chosen —
/// absent, never defaulted to the first option (a defaulted
/// `Regular` would invent a registration kind).
#[derive(Default)]
struct SelectBuilder {
    chosen: Vec<String>,
    option_text: String,
    option_selected: bool,
    in_option: bool,
    multiple: bool,
}

impl SelectBuilder {
    fn finish_option(&mut self) {
        if self.in_option && self.option_selected {
            let text = cell_text(&self.option_text);
            if !text.is_empty() {
                if self.multiple {
                    self.chosen.push(text);
                } else {
                    // A single-select prints one value; with
                    // several `selected` prints the last is the
                    // rendered one, never a joined invention.
                    self.chosen = vec![text];
                }
            }
        }
        self.option_text.clear();
        self.option_selected = false;
        self.in_option = false;
    }
}

struct CellBuilder {
    text: String,
    is_header: bool,
    checkboxes: Vec<Checkbox>,
    colspan: usize,
    rowspan: usize,
    /// Depth of the row stack this cell belongs to (nested tables
    /// inside a cell push their own rows above it).
    row_depth: usize,
    select: Option<SelectBuilder>,
}

impl CellBuilder {
    fn push_text(&mut self, text: &str) -> ErpResult<()> {
        let target = match &mut self.select {
            Some(select) => {
                if !select.in_option {
                    return Ok(());
                }
                &mut select.option_text
            }
            None => &mut self.text,
        };
        if target.len() + text.len() > MAX_CELL_BYTES {
            return Err(ErpError::layout(
                PAGE,
                format!("table cell exceeds {MAX_CELL_BYTES} byte parser cap"),
            ));
        }
        target.push_str(text);
        Ok(())
    }

    fn finish_select(&mut self) {
        if let Some(mut select) = self.select.take() {
            select.finish_option();
            if !select.chosen.is_empty() {
                if !self.text.is_empty() && !self.text.ends_with(char::is_whitespace) {
                    self.text.push(' ');
                }
                self.text.push_str(&select.chosen.join(" "));
                self.text.push(' ');
            }
        }
    }
}

/// One attribute from a tag's attribute text: outer `None` = absent,
/// inner `None` = present without a value (`selected`, `hidden`).
/// Names match ASCII-case-insensitively; values may be
/// double-quoted, single-quoted or unquoted. Only `type`, `colspan`,
/// `selected`, `checked`, `disabled`, `hidden` and `style` are ever
/// read — never ids, names, values or hrefs, so no session/personal
/// data is materialised.
fn attr_lookup<'a>(attrs: &'a str, wanted: &str) -> Option<Option<&'a str>> {
    let bytes = attrs.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        while bytes
            .get(index)
            .is_some_and(|byte| byte.is_ascii_whitespace() || *byte == b'/')
        {
            index += 1;
        }
        if index >= bytes.len() {
            break;
        }
        let name_start = index;
        while bytes
            .get(index)
            .is_some_and(|byte| !byte.is_ascii_whitespace() && *byte != b'=' && *byte != b'/')
        {
            index += 1;
        }
        let name = attrs.get(name_start..index).unwrap_or_default();
        while bytes
            .get(index)
            .is_some_and(|byte| byte.is_ascii_whitespace())
        {
            index += 1;
        }
        let mut value: Option<&str> = None;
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
                    let start = index + 1;
                    let tail = attrs.get(start..).unwrap_or_default();
                    let end = tail.find(*quote as char).unwrap_or(tail.len());
                    value = tail.get(..end);
                    index = start + end + 1;
                }
                Some(_) => {
                    let start = index;
                    while bytes
                        .get(index)
                        .is_some_and(|byte| !byte.is_ascii_whitespace())
                    {
                        index += 1;
                    }
                    value = attrs.get(start..index);
                }
                None => value = Some(""),
            }
        }
        if name.eq_ignore_ascii_case(wanted) {
            return Some(value);
        }
    }
    None
}

/// Inline-hidden element (`hidden` attribute or
/// `display:none`/`visibility:hidden` style): its text is not
/// printed and must not be read as a column value.
fn is_hidden(attrs: &str) -> bool {
    if attr_lookup(attrs, "hidden").is_some() {
        return true;
    }
    attr_lookup(attrs, "style").flatten().is_some_and(|style| {
        let style = decode_cell_entities(style);
        let compact: String = style
            .chars()
            .filter(|ch| !ch.is_whitespace())
            .map(|ch| ch.to_ascii_lowercase())
            .collect();
        compact.contains("display:none") || compact.contains("visibility:hidden")
    })
}

/// `colspan` as printed: plain digits, capped at the row width cap;
/// anything else is one column (the width check catches drift).
fn colspan_of(attrs: &str) -> usize {
    attr_lookup(attrs, "colspan")
        .flatten()
        .and_then(|raw| {
            let decoded = decode_cell_entities(raw);
            let text = decoded.trim();
            (!text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()))
                .then(|| text.parse::<usize>().ok())
                .flatten()
        })
        .filter(|span| *span > 0)
        .map_or(1, |span| span.min(MAX_CELLS_PER_ROW))
}

/// `rowspan` as printed: absent is 1, malformed is spanned.
fn rowspan_of(attrs: &str) -> usize {
    match attr_lookup(attrs, "rowspan") {
        None => 1,
        Some(raw) => raw
            .map(|value| decode_cell_entities(value))
            .and_then(|value| {
                let text = value.trim();
                (!text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()))
                    .then(|| text.parse::<usize>().ok())
                    .flatten()
            })
            .filter(|span| *span > 0)
            .unwrap_or(usize::MAX),
    }
}

/// Offset of the `>` closing the tag starting at `from`, skipping
/// `>` inside quoted attribute values; `None` when it never closes.
fn tag_close(html: &str, from: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (offset, byte) in html.get(from..)?.bytes().enumerate() {
        match quote {
            Some(open) if byte == open => quote = None,
            Some(_) => {}
            None if matches!(byte, b'"' | b'\'') => quote = Some(byte),
            None if byte == b'>' => return Some(from + offset),
            None => {}
        }
    }
    None
}

/// Case-insensitive search for an ASCII needle (raw-text close tags).
fn find_ascii_ci(haystack: &str, needle: &str, from: usize) -> Option<usize> {
    let bytes = haystack.as_bytes();
    let needle = needle.as_bytes();
    if needle.is_empty() || bytes.len() < needle.len() || from > bytes.len() - needle.len() {
        return None;
    }
    (from..=bytes.len() - needle.len()).find(|&index| {
        bytes
            .get(index..index + needle.len())
            .is_some_and(|part| part.eq_ignore_ascii_case(needle))
    })
}

/// Entity decoding for cell text: the named set ASP.NET emits plus
/// numeric references. Unknown entities ride verbatim; each entity
/// decodes exactly once (`&amp;lt;` stays the literal `&lt;`).
fn decode_cell_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    const NAMED: [(&str, char); 7] = [
        ("&lt;", '<'),
        ("&gt;", '>'),
        ("&quot;", '"'),
        ("&apos;", '\''),
        ("&#39;", '\''),
        ("&nbsp;", ' '),
        ("&amp;", '&'),
    ];
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find('&') {
        out.push_str(rest.get(..pos).unwrap_or_default());
        let tail = rest.get(pos..).unwrap_or_default();
        if let Some((entity, decoded)) = NAMED.iter().find(|(entity, _)| tail.starts_with(entity)) {
            out.push(*decoded);
            rest = tail.get(entity.len()..).unwrap_or_default();
        } else if let Some(numeric) = tail.strip_prefix("&#") {
            let (digits, radix) = match numeric.strip_prefix(['x', 'X']) {
                Some(hex) => (hex, 16),
                None => (numeric, 10),
            };
            let end = digits
                .find(|ch: char| !ch.is_ascii_alphanumeric())
                .unwrap_or(digits.len());
            let decoded = digits
                .get(..end)
                .filter(|part| {
                    !part.is_empty() && digits.get(end..).is_some_and(|t| t.starts_with(';'))
                })
                .and_then(|part| u32::from_str_radix(part, radix).ok())
                .and_then(char::from_u32);
            match decoded {
                Some(ch) => {
                    out.push(ch);
                    rest = digits.get(end + 1..).unwrap_or_default();
                }
                None => {
                    out.push('&');
                    rest = tail.get(1..).unwrap_or_default();
                }
            }
        } else {
            out.push('&');
            rest = tail.get(1..).unwrap_or_default();
        }
    }
    out.push_str(rest);
    out
}

/// Rendered cell text: entities decoded, whitespace runs collapsed
/// (HTML rendering), trimmed. Everything else — spelling, case,
/// punctuation — verbatim.
fn cell_text(raw: &str) -> String {
    decode_cell_entities(raw)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

struct Scanner {
    rows: Vec<RealRow>,
    total_cells: usize,
    has_password_input: bool,
    /// Open elements: (tag name, inline-hidden).
    stack: Vec<(String, bool)>,
    tables: Vec<usize>,
    next_table: usize,
    open_rows: Vec<RowBuilder>,
    open_cells: Vec<CellBuilder>,
}

impl Scanner {
    fn new() -> Self {
        Scanner {
            rows: Vec::new(),
            total_cells: 0,
            has_password_input: false,
            stack: Vec::new(),
            tables: Vec::new(),
            next_table: 1,
            open_rows: Vec::new(),
            open_cells: Vec::new(),
        }
    }

    fn hidden(&self) -> bool {
        self.stack.iter().any(|(_, hidden)| *hidden)
    }

    fn push_text(&mut self, text: &str) -> ErpResult<()> {
        if self.hidden() {
            return Ok(());
        }
        if let Some(cell) = self.open_cells.last_mut() {
            cell.push_text(text)?;
        }
        Ok(())
    }

    fn start_row(&mut self) -> ErpResult<()> {
        if self.rows.len() + self.open_rows.len() >= MAX_ROWS {
            return Err(ErpError::layout(
                PAGE,
                format!("more than {MAX_ROWS} rows on one page — refusing unbounded parse"),
            ));
        }
        self.open_rows.push(RowBuilder {
            cells: Vec::new(),
            raw_cells: 0,
            first_colspan: 1,
            table: self.tables.last().copied().unwrap_or(0),
        });
        Ok(())
    }

    fn finish_cell(&mut self) -> ErpResult<()> {
        let Some(mut cell) = self.open_cells.pop() else {
            return Ok(());
        };
        cell.finish_select();
        if self.open_rows.is_empty() {
            self.start_row()?;
        }
        let Some(row) = self.open_rows.last_mut() else {
            return Ok(());
        };
        if row.cells.len() + cell.colspan > MAX_CELLS_PER_ROW {
            return Err(ErpError::layout(
                PAGE,
                format!("table row exceeds {MAX_CELLS_PER_ROW} cells — refusing unbounded parse"),
            ));
        }
        if self.total_cells + cell.colspan > MAX_TOTAL_CELLS {
            return Err(ErpError::layout(
                PAGE,
                format!(
                    "more than {MAX_TOTAL_CELLS} table cells on one page — refusing unbounded parse"
                ),
            ));
        }
        self.total_cells += cell.colspan;
        if row.raw_cells == 0 {
            row.first_colspan = cell.colspan;
        }
        row.raw_cells += 1;
        row.cells.push(RealCell {
            text: cell_text(&cell.text),
            is_header: cell.is_header,
            checkboxes: cell.checkboxes,
            rowspan: cell.rowspan,
        });
        for _ in 1..cell.colspan {
            row.cells.push(RealCell {
                text: String::new(),
                is_header: false,
                checkboxes: Vec::new(),
                rowspan: 1,
            });
        }
        Ok(())
    }

    fn finish_row(&mut self) -> ErpResult<()> {
        // Close any cells this row still has open (unclosed `<td>`
        // is legal HTML).
        while self
            .open_cells
            .last()
            .is_some_and(|cell| cell.row_depth == self.open_rows.len())
        {
            self.finish_cell()?;
        }
        let Some(row) = self.open_rows.pop() else {
            return Ok(());
        };
        if !row.cells.is_empty() {
            self.rows.push(RealRow {
                cells: row.cells,
                raw_cells: row.raw_cells,
                first_colspan: row.first_colspan,
                table: row.table,
            });
        }
        Ok(())
    }

    fn start_cell(&mut self, colspan: usize, rowspan: usize, is_header: bool) -> ErpResult<()> {
        // A new cell implicitly closes the previous one.
        if self
            .open_cells
            .last()
            .is_some_and(|cell| cell.row_depth == self.open_rows.len())
        {
            self.finish_cell()?;
        }
        if self.open_rows.is_empty() {
            self.start_row()?;
        }
        self.open_cells.push(CellBuilder {
            text: String::new(),
            is_header,
            checkboxes: Vec::new(),
            colspan,
            rowspan,
            row_depth: self.open_rows.len(),
            select: None,
        });
        Ok(())
    }
}

fn scan_table_rows(html: &str) -> ErpResult<RealScan> {
    const RAW_TEXT: [&str; 10] = [
        "script", "style", "textarea", "title", "xmp", "iframe", "noembed", "noframes", "template",
        "noscript",
    ];
    const VOID: [&str; 13] = [
        "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param",
        "source", "wbr",
    ];
    let bytes = html.as_bytes();
    let mut scanner = Scanner::new();
    let mut index = 0usize;

    while index < bytes.len() {
        let Some(lt) = html.get(index..).and_then(|tail| tail.find('<')) else {
            break;
        };
        let lt = index + lt;
        scanner.push_text(html.get(index..lt).unwrap_or_default())?;
        let tail = html.get(lt..).unwrap_or_default();
        if tail.starts_with("<!--") {
            // Comment content is text, never markup; an unterminated
            // comment swallows the rest, exactly as in HTML.
            match tail.get(4..).and_then(|rest| rest.find("-->")) {
                Some(end) => {
                    index = lt + 4 + end + 3;
                    continue;
                }
                None => break,
            }
        }
        if tail.starts_with("<!") || tail.starts_with("<?") {
            match tail.find('>') {
                Some(end) => {
                    index = lt + end + 1;
                    continue;
                }
                None => break,
            }
        }
        let mut name_start = lt + 1;
        let closing = bytes.get(name_start) == Some(&b'/');
        if closing {
            name_start += 1;
        }
        if !bytes
            .get(name_start)
            .is_some_and(|byte| byte.is_ascii_alphabetic())
        {
            // A stray `<` in text, not a tag.
            scanner.push_text("<")?;
            index = lt + 1;
            continue;
        }
        let mut name_end = name_start;
        while bytes
            .get(name_end)
            .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
        {
            name_end += 1;
        }
        let name = html
            .get(name_start..name_end)
            .unwrap_or_default()
            .to_ascii_lowercase();
        let Some(close) = tag_close(html, name_end) else {
            return Err(ErpError::layout(PAGE, "unterminated tag in page body"));
        };
        let attrs = html.get(name_end..close).unwrap_or_default();
        let self_closing = attrs.trim_end().ends_with('/');
        index = close + 1;

        if closing {
            match name.as_str() {
                "td" | "th" => {
                    if scanner
                        .open_cells
                        .last()
                        .is_some_and(|cell| cell.row_depth == scanner.open_rows.len())
                    {
                        scanner.finish_cell()?;
                    }
                }
                "tr" | "thead" | "tbody" | "tfoot" => {
                    let table = scanner.tables.last().copied().unwrap_or(0);
                    while scanner
                        .open_rows
                        .last()
                        .is_some_and(|row| row.table == table)
                    {
                        scanner.finish_row()?;
                    }
                }
                "table" => {
                    // Close rows of this table still open, then
                    // leave it.
                    let table = scanner.tables.last().copied().unwrap_or(0);
                    while scanner
                        .open_rows
                        .last()
                        .is_some_and(|row| row.table == table)
                    {
                        scanner.finish_row()?;
                    }
                    scanner.tables.pop();
                }
                "select" => {
                    if let Some(cell) = scanner.open_cells.last_mut() {
                        cell.finish_select();
                    }
                }
                "option" => {
                    if let Some(select) = scanner
                        .open_cells
                        .last_mut()
                        .and_then(|cell| cell.select.as_mut())
                    {
                        select.finish_option();
                    }
                }
                "div" | "p" | "li" => scanner.push_text(" ")?,
                _ => {}
            }
            if let Some(position) = scanner.stack.iter().rposition(|(tag, _)| *tag == name) {
                scanner.stack.truncate(position);
            }
            continue;
        }

        if name == "plaintext" {
            break;
        }
        if RAW_TEXT.contains(&name.as_str()) && !self_closing {
            // Raw-text content is text until its close tag: a fake
            // grid inside a script invents no registrations.
            let needle = format!("</{name}");
            match find_ascii_ci(html, &needle, index) {
                Some(end) => {
                    index = tag_close(html, end).map_or(bytes.len(), |close| close + 1);
                }
                None => break,
            }
            continue;
        }

        match name.as_str() {
            "input" => {
                let kind = attr_lookup(attrs, "type")
                    .flatten()
                    .map(|kind| decode_cell_entities(kind).trim().to_ascii_lowercase());
                if kind.as_deref() == Some("password") {
                    scanner.has_password_input = true;
                }
                // A visible checkbox inside a cell: record only its
                // checked/disabled state (the All cell's registered
                // derivation). A hidden box is not printed state.
                if kind.as_deref() == Some("checkbox")
                    && !scanner.hidden()
                    && !is_hidden(attrs)
                    && let Some(cell) = scanner.open_cells.last_mut()
                    // Only 0 / 1 / many matters downstream; cap the
                    // stored states so a hostile cell cannot grow
                    // the vec with the body.
                    && cell.checkboxes.len() < 2
                {
                    cell.checkboxes.push(Checkbox {
                        checked: attr_lookup(attrs, "checked").is_some(),
                        disabled: attr_lookup(attrs, "disabled").is_some(),
                    });
                }
            }
            "br" | "hr" => scanner.push_text(" ")?,
            "table" => {
                scanner.tables.push(scanner.next_table);
                scanner.next_table += 1;
            }
            "tr" => {
                // A new row implicitly closes the previous row of
                // the same table (unclosed `</tr>` is legal HTML);
                // an enclosing table's row stays open around a
                // nested table's rows.
                let table = scanner.tables.last().copied().unwrap_or(0);
                while scanner
                    .open_rows
                    .last()
                    .is_some_and(|row| row.table == table)
                {
                    scanner.finish_row()?;
                }
                scanner.start_row()?;
            }
            "thead" | "tbody" | "tfoot" => {
                let table = scanner.tables.last().copied().unwrap_or(0);
                while scanner
                    .open_rows
                    .last()
                    .is_some_and(|row| row.table == table)
                {
                    scanner.finish_row()?;
                }
            }
            "td" | "th" => {
                scanner.start_cell(colspan_of(attrs), rowspan_of(attrs), name == "th")?;
                if self_closing {
                    scanner.finish_cell()?;
                }
            }
            "select" => {
                if let Some(cell) = scanner.open_cells.last_mut()
                    && cell.select.is_none()
                {
                    cell.select = Some(SelectBuilder {
                        multiple: attr_lookup(attrs, "multiple").is_some(),
                        ..SelectBuilder::default()
                    });
                    if self_closing {
                        cell.finish_select();
                    }
                }
            }
            "option" => {
                if let Some(select) = scanner
                    .open_cells
                    .last_mut()
                    .and_then(|cell| cell.select.as_mut())
                {
                    select.finish_option();
                    select.in_option = true;
                    select.option_selected = attr_lookup(attrs, "selected").is_some();
                    if self_closing {
                        select.finish_option();
                    }
                }
            }
            "div" | "p" | "li" => scanner.push_text(" ")?,
            _ => {}
        }
        if self_closing && name == "tr" {
            scanner.finish_row()?;
        }
        if self_closing && name == "table" {
            scanner.tables.pop();
        }
        if !self_closing && !VOID.contains(&name.as_str()) {
            if scanner.stack.len() >= MAX_ELEMENT_DEPTH {
                return Err(ErpError::layout(
                    PAGE,
                    "element nesting exceeds parser cap — refusing unbounded parse",
                ));
            }
            let hidden = is_hidden(attrs);
            scanner.stack.push((name, hidden));
        }
    }
    // EOF: close whatever is still open (truncated-but-readable tail
    // rows still have to pass every column check downstream).
    while !scanner.open_rows.is_empty() {
        scanner.finish_row()?;
    }
    Ok(RealScan {
        rows: scanner.rows,
        has_password_input: scanner.has_password_input,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_without_status_is_drift_not_unregistered() {
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"exam-registration-row\" \
                    data-code=\"MOCK301\"></tr>";
        assert!(parse_exam_registration(html, 0).is_err());
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"exam-registration-row\" \
                    data-status=\"REGISTERED\"></tr>";
        let data = parse_exam_registration(html, 0).expect("status row parses");
        assert!(data.rows[0].is_registered());
    }

    #[test]
    fn real_grid_anchors_on_exact_headers_and_checked_disabled_box() {
        let html = "<table><tr><th>All</th><th>Course Code</th><th>Course Name</th>\
                    <th>Credit</th><th>Course Type</th><th>Exam Type</th></tr>\
                    <tr><td><input type=\"checkbox\" checked disabled></td>\
                    <td>MOCK301</td><td>Mock Structures</td><td>3</td>\
                    <td>Theory</td><td>Regular</td></tr></table>";
        let data = parse_exam_registration(html, 0).expect("real grid parses");
        assert_eq!(data.rows.len(), 1);
        assert!(data.rows[0].is_registered());
        assert_eq!(
            data.rows[0].extra,
            vec![
                LabelValue {
                    label: "Credit".to_string(),
                    value: "3".to_string(),
                },
                LabelValue {
                    label: "Course Type".to_string(),
                    value: "Theory".to_string(),
                },
                LabelValue {
                    label: "Exam Type".to_string(),
                    value: "Regular".to_string(),
                },
            ]
        );
        // The old Status-anchored shape anchors nothing: the real
        // page has no Status column.
        let html = "<table><tr><th>Course Code</th><th>Status</th></tr>\
                    <tr><td>MOCK301</td><td>REGISTERED</td></tr></table>";
        assert!(parse_exam_registration(html, 0).is_err());
        // An uncaptured checkbox shape derives nothing.
        let html = "<table><tr><th>All</th><th>Course Code</th><th>Course Name</th>\
                    <th>Credit</th><th>Course Type</th><th>Exam Type</th></tr>\
                    <tr><td><input type=\"checkbox\"></td><td>MOCK301</td>\
                    <td>Mock</td><td>3</td><td>Theory</td><td>Regular</td></tr></table>";
        assert!(parse_exam_registration(html, 0).is_err());
    }
}
