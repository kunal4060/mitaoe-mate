//! Admit Card table parser (Examination > ADMIT CARD). Real structure
//! captured 22 Dec 2026 (`docs/REAL-STRUCTURE-ANALYSIS-22DEC.md`):
//! heading `Exam Hall Ticket`, table headers exactly
//! `[Session | Registration Type | Semester | Course | Exam Type |
//! Download]`, rows per semester (Sem I, Sem III seen), and a
//! `Hall Ticket` link in the Download cell. There is NO Seat No
//! column on the real page — an earlier recon assumption, now
//! removed: `seat_no` (and `course_code`, likewise not printed)
//! stays `None` on the real path, never invented. The card document
//! is a host download through the session, never parsed here, and
//! the Download link's href is never retained — only availability.
//!
//! Two extraction paths, same typed output and error contract:
//! - **Real HTML** (no mock marker): anchored on the
//!   `Exam Hall Ticket` heading plus the exact six-header sequence
//!   above, in order, no synonyms. Session / Registration Type /
//!   Semester ride verbatim in `extra` under their printed headers
//!   (the row type has no typed fields for them); Course and
//!   Exam Type map verbatim to `course_name` / `exam_name`. An
//!   additional column is tolerated only when it is a
//!   payment/personal/action/serial column, and then it is stripped;
//!   any other extra column (a Seat No column included) is layout
//!   drift. The empty state was not captured, so only a headers-only
//!   table parses empty — no guessed empty-state wording is an
//!   anchor, and a merged wording row is drift, not empty.
//! - **Mock fallback**: a body carrying the `MOCK FIXTURE` marker parses
//!   through the invented `data-*` fixture format (see mod docs), so
//!   the pinned fixture contract keeps working until redacted real
//!   captures replace it. Its `data-seat-no` is fixture-only; the
//!   real page prints no seat.
//!
//! Exam-fee/payment fields are never carried on either path: payment is
//! permanently out of the app, so a fee/payment column or pay action is
//! stripped instead of reaching the cache (same rule as the EXAM
//! REGISTRATION grid). Personal columns (student name, PRN/roll,
//! contact, ...) are likewise dropped on the real path: this page's
//! cache is the hall-ticket list, not an identity record, and no
//! credential or personal field is ever stored.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{
    MAX_BODY_BYTES, MockRow, PageBudget, has_mock_marker, mock_page_bool, mock_rows,
};
use crate::types::{AdmitCardData, AdmitCardRow, LabelValue};

pub const PAGE: &str = "admit_card";

pub fn parse_admit_card(html: &str, fetched_at_unix: u64) -> ErpResult<AdmitCardData> {
    if html.len() > MAX_BODY_BYTES {
        return Err(ErpError::layout(
            PAGE,
            format!("body exceeds {MAX_BODY_BYTES} byte parser cap"),
        ));
    }
    if has_mock_marker(html) {
        parse_mock(html, fetched_at_unix)
    } else {
        parse_real(html, fetched_at_unix)
    }
}

fn parse_mock(html: &str, fetched_at_unix: u64) -> ErpResult<AdmitCardData> {
    let mut budget = PageBudget::new();
    let mut rows = Vec::new();
    for row in mock_rows(PAGE, html, "admit-card-row", &mut budget)? {
        let mut extra = row.fields(PAGE, &mut budget)?;
        extra.retain(|field| !is_payment_field(field));
        let parsed = AdmitCardRow {
            course_code: optional_identity(&row, "code")?,
            course_name: row.opt_string("course"),
            exam_name: row.opt_string("exam"),
            seat_no: optional_identity(&row, "seat-no")?,
            extra,
        };
        // Every column is optional until an issued card verifies the
        // set, but a row carrying none of them (typed or generic) is
        // column drift, not a card: stored, it would count as
        // non-empty and replace a real card in the cache with a blank.
        // A payment field alone is not a card either — it is stripped
        // above, so such a row lands here blank and fails the same way.
        if parsed.course_code.is_none()
            && parsed.course_name.is_none()
            && parsed.exam_name.is_none()
            && parsed.seat_no.is_none()
            // Blank-valued generic fields are the same blank card as no
            // fields (`Centre=`), matching the OD/generic-row rule: a
            // labels-only row must not replace a real card in the cache.
            && parsed
                .extra
                .iter()
                .all(|field| field.value.trim().is_empty())
        {
            return Err(ErpError::layout(
                PAGE,
                "mock admit-card-row has no recognised fields",
            ));
        }
        rows.push(parsed);
    }
    Ok(AdmitCardData {
        rows,
        download_available: mock_page_bool(PAGE, html, "download-available")?,
        fetched_at_unix,
    })
}

/// An optional mock identity value (course code, seat no): absent or
/// blank stays `None` — never invented — but a printed value carrying
/// control characters is drift, exactly as a required identity is
/// refused by `MockRow::require_identity`; storing a control-laden
/// value would file the row under an identity nothing can join on
/// and pour raw controls into logs via `Debug`. The value is never
/// echoed in the error. (Mock path only: the real page prints
/// neither a course code nor a seat no.)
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

// ---------------------------------------------------------------------------
// Real HTML extraction: generic header-anchored table parsing.
//
// No HTML-parser dependency (same constraint as the mock scanner): a
// small tolerant tag scanner builds every table on the page (nested
// layout tables included, rows belong to the innermost table) and
// collects visible text for the heading anchor, then the admit-card
// table is chosen by the exact captured header sequence. ASP.NET
// GridView shapes are the target: `ctl00_..._gvAdmitCard` ids and
// `<th>` header rows.
// ---------------------------------------------------------------------------

/// Most tables materialised from one page (layout tables included).
const MAX_TABLES: usize = 512;
/// Most rows materialised across all tables on one page.
const MAX_TABLE_ROWS: usize = 10_000;
/// Most cells in one row (real rows print a handful of columns).
const MAX_CELLS_PER_ROW: usize = 256;
/// Longest cell text retained, in bytes.
const MAX_CELL_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone)]
struct Cell {
    text: String,
    rowspan: usize,
}

#[derive(Debug, Clone)]
struct Table {
    id: String,
    rows: Vec<Vec<Cell>>,
}

/// A clickable control that might offer the card download. The
/// link href is deliberately not retained at all (it can carry
/// session-encrypted path segments): only id/text/value decide
/// availability, and only availability is stored.
#[derive(Debug, Clone)]
struct Control {
    id: String,
    text: String,
    value: String,
    disabled: bool,
}

#[derive(Default)]
struct TableBuilder {
    id: String,
    rows: Vec<Vec<Cell>>,
    cur_row: Option<Vec<Cell>>,
    cur_cell: Option<(String, usize)>,
}

impl TableBuilder {
    fn finish_cell(&mut self) {
        if let Some((raw, rowspan)) = self.cur_cell.take() {
            let cell = Cell {
                text: clean_text(&raw),
                rowspan,
            };
            self.cur_row.get_or_insert_with(Vec::new).push(cell);
        }
    }

    fn finish_row(&mut self) {
        self.finish_cell();
        if let Some(row) = self.cur_row.take() {
            self.rows.push(row);
        }
    }
}

#[derive(Default)]
struct ControlBuilder {
    id: String,
    value: String,
    disabled: bool,
    text: String,
}

struct Scan {
    tables: Vec<Table>,
    controls: Vec<Control>,
    /// Visible page text carries the captured `Exam Hall Ticket`
    /// heading. The heading's element type was not captured, so the
    /// anchor is the exact phrase in visible text (script/style
    /// excluded), not a guessed tag.
    heading_found: bool,
}

/// Captured heading text (Examination > ADMIT CARD, 22 Dec 2026).
const HEADING: &str = "Exam Hall Ticket";

/// Captured header sequence, exact and in order. No synonyms: a
/// renamed, reordered, missing or additional data column is drift.
const EXACT_HEADERS: [&str; 6] = [
    "Session",
    "Registration Type",
    "Semester",
    "Course",
    "Exam Type",
    "Download",
];

fn parse_real(html: &str, fetched_at_unix: u64) -> ErpResult<AdmitCardData> {
    let scan = scan_page(html)?;
    if !scan.heading_found {
        return Err(ErpError::layout(
            PAGE,
            format!("no '{HEADING}' heading found"),
        ));
    }
    let control_download = scan.controls.iter().any(is_download_control);

    // Candidate tables: a header row (within the first few rows, past
    // any merged title row) carrying the exact captured sequence.
    // Several qualifying tables: prefer an ASP.NET id naming the
    // admit card, then the larger table (ranking only — the id is
    // never an anchor by itself).
    let mut best: Option<(&Table, usize)> = None;
    for table in &scan.tables {
        let Some(header_idx) = header_row_index(table) else {
            continue;
        };
        let better = match best {
            None => true,
            Some((current, _)) => {
                let rank = |t: &Table| (id_names_admit_card(&t.id), t.rows.len());
                rank(table) > rank(current)
            }
        };
        if better {
            best = Some((table, header_idx));
        }
    }

    let Some((table, header_idx)) = best else {
        return Err(ErpError::layout(
            PAGE,
            format!(
                "no admit-card table found (exact headers [{}] required)",
                EXACT_HEADERS.join(" | ")
            ),
        ));
    };

    let headers = table
        .rows
        .get(header_idx)
        .map(|row| row.iter().map(|cell| cell.text.clone()).collect::<Vec<_>>())
        .unwrap_or_default();
    // header_row_index already proved this row qualifies.
    let kinds = column_kinds(&headers).unwrap_or_default();
    let mut rows = Vec::new();
    let mut row_download = false;
    let mut any_withheld = false;
    if table
        .rows
        .iter()
        .skip(header_idx)
        .any(|row| row.iter().any(|cell| cell.rowspan != 1))
    {
        // A spanned cell shifts every following row's columns;
        // the captured grid prints no rowspan, so it is drift,
        // never a shifted parse.
        return Err(ErpError::layout(
            PAGE,
            "admit-card table carries a rowspan cell",
        ));
    }
    for row in table.rows.iter().skip(header_idx + 1) {
        if row.iter().all(|cell| cell.text.is_empty()) {
            continue; // spacer row, not a hall ticket
        }
        if row.len() != headers.len() {
            // Includes a merged single-cell row: the empty-state
            // wording was not captured, so no guessed wording is
            // treated as empty — headers-only is the empty state.
            return Err(ErpError::layout(
                PAGE,
                format!(
                    "admit-card row has {} cells under a {}-column header",
                    row.len(),
                    headers.len()
                ),
            ));
        }
        // course_code and seat_no are not printed on the real page:
        // both stay None, never invented.
        let mut parsed = AdmitCardRow {
            course_code: None,
            course_name: None,
            exam_name: None,
            seat_no: None,
            extra: Vec::new(),
        };
        let mut offered_download = false;
        for (index, cell) in row.iter().enumerate() {
            let kind = kinds.get(index).copied().unwrap_or(ColumnKind::Drop);
            let value = cell.text.trim();
            match kind {
                ColumnKind::Session | ColumnKind::RegistrationType | ColumnKind::Semester => {
                    if value.is_empty() {
                        continue;
                    }
                    // Verbatim under the printed header (the exact
                    // captured label, not a normalised synonym).
                    let field = LabelValue {
                        label: EXACT_HEADERS
                            .get(kind.exact_index())
                            .copied()
                            .unwrap_or_default()
                            .to_string(),
                        value: value.to_string(),
                    };
                    if !is_payment_field(&field) {
                        parsed.extra.push(field);
                    }
                }
                ColumnKind::Course => {
                    parsed.course_name = non_blank(value);
                }
                ColumnKind::ExamType => {
                    parsed.exam_name = non_blank(value);
                }
                ColumnKind::Download => {
                    // The captured cell holds a `Hall Ticket` link;
                    // only its availability is kept, never the href
                    // (the scanner does not retain hrefs at all).
                    // A printed refusal (`Not Available`, `N/A`, …)
                    // is the opposite of an offer: any non-empty
                    // cell counting would claim a card download the
                    // ERP explicitly withholds.
                    let lower = value.to_ascii_lowercase();
                    let refused = matches!(
                        lower.as_str(),
                        "-" | "–"
                            | "—"
                            | "no"
                            | "na"
                            | "n/a"
                            | "nil"
                            | "none"
                            | "not available"
                            | "unavailable"
                            | "not issued"
                            | "not generated"
                            | "pending"
                    ) || [
                        // Refusal wording anywhere in the cell, not
                        // only as a prefix: `Hall Ticket Not
                        // Available` / `Download Unavailable` withhold
                        // the card exactly as `Not Available` does.
                        "not available",
                        "unavailable",
                        "not issued",
                        "not generated",
                        "no download",
                        "no hall ticket",
                        // Approval withheld is not an offer, however
                        // it is spelled: a NON-APPROVED /
                        // UN-REGISTERED card must never read as
                        // downloadable/approved.
                        "not approved",
                        "non-approved",
                        "non approved",
                        "un-approved",
                        "unapproved",
                        "not registered",
                        "un-registered",
                        "unregistered",
                        "rejected",
                        "denied",
                        "withheld",
                    ]
                    .iter()
                    .any(|phrase| lower.contains(phrase));
                    if !value.is_empty() && !refused {
                        offered_download = true;
                    }
                }
                ColumnKind::Drop => {}
            }
        }
        // A row whose own printed state withholds approval
        // (`Registration Type = UN-REGISTERED`, `Course =
        // NON-APPROVED`, …) offers no download even beside a
        // `Hall Ticket` link: the link text alone must not turn a
        // refused card into an approved/downloadable one.
        let withheld = parsed
            .extra
            .iter()
            .map(|field| field.value.as_str())
            .chain(parsed.course_name.as_deref())
            .chain(parsed.exam_name.as_deref())
            .any(|value| {
                let lower = value.to_ascii_lowercase();
                [
                    "not approved",
                    "non-approved",
                    "non approved",
                    "un-approved",
                    "unapproved",
                    "not registered",
                    "un-registered",
                    "unregistered",
                ]
                .iter()
                .any(|phrase| lower.contains(phrase))
            });
        if withheld {
            offered_download = false;
            any_withheld = true;
        }
        row_download = row_download || offered_download;
        if parsed.course_name.is_none() && parsed.exam_name.is_none() && parsed.extra.is_empty() {
            // A row whose only content was stripped (payment/personal
            // columns) or a bare download offer: the download is
            // state, but a contentless row stored as a hall ticket
            // would replace a real one in the cache with a blank.
            // Download-only rows are skipped; anything else is drift.
            if offered_download {
                continue;
            }
            return Err(ErpError::layout(
                PAGE,
                "admit-card row has no recognised fields",
            ));
        }
        rows.push(parsed);
    }

    Ok(AdmitCardData {
        rows,
        // A withheld row's own link is also a page control; it
        // must not re-offer through the control path what the row
        // path refused.
        download_available: row_download || (control_download && !any_withheld),
        fetched_at_unix,
    })
}

fn non_blank(value: &str) -> Option<String> {
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

/// Index of the header row: the first of the first few rows carrying
/// the exact captured header sequence. Title rows merged above the
/// real header (a GridView caption shape) are skipped by scanning a
/// few rows deep.
fn header_row_index(table: &Table) -> Option<usize> {
    table.rows.iter().take(4).position(|row| {
        let headers: Vec<String> = row.iter().map(|cell| cell.text.clone()).collect();
        column_kinds(&headers).is_some()
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ColumnKind {
    Session,
    RegistrationType,
    Semester,
    Course,
    ExamType,
    Download,
    /// Payment, personal, action or serial column: never stored.
    Drop,
}

impl ColumnKind {
    /// Position in [`EXACT_HEADERS`] for the verbatim `extra` label.
    /// Only called for Session/RegistrationType/Semester.
    fn exact_index(self) -> usize {
        match self {
            ColumnKind::Session => 0,
            ColumnKind::RegistrationType => 1,
            ColumnKind::Semester => 2,
            _ => 0,
        }
    }
}

/// Column kinds for one header row, or `None` when the row is not
/// the captured table: the non-dropped columns must be exactly
/// [`EXACT_HEADERS`] in order (header text compared case-insensitively
/// after whitespace collapse; no synonyms, no reordering). An extra
/// column qualifies only as a stripped payment/personal/action/
/// serial column — any other extra column, a Seat No column
/// included, disqualifies the row.
fn column_kinds(headers: &[String]) -> Option<Vec<ColumnKind>> {
    let mut kinds = Vec::with_capacity(headers.len());
    let mut exact_seen: Vec<ColumnKind> = Vec::new();
    for header in headers {
        let kind = match EXACT_HEADERS
            .iter()
            .position(|exact| header.eq_ignore_ascii_case(exact))
        {
            Some(0) => ColumnKind::Session,
            Some(1) => ColumnKind::RegistrationType,
            Some(2) => ColumnKind::Semester,
            Some(3) => ColumnKind::Course,
            Some(4) => ColumnKind::ExamType,
            Some(_) => ColumnKind::Download,
            None if is_dropped_header(header) => ColumnKind::Drop,
            None => return None,
        };
        if kind != ColumnKind::Drop {
            exact_seen.push(kind);
        }
        kinds.push(kind);
    }
    let expected = [
        ColumnKind::Session,
        ColumnKind::RegistrationType,
        ColumnKind::Semester,
        ColumnKind::Course,
        ColumnKind::ExamType,
        ColumnKind::Download,
    ];
    if exact_seen == expected {
        Some(kinds)
    } else {
        None
    }
}

/// Headers stripped rather than stored when they appear beside the
/// exact columns: payment, personal, action or serial columns.
fn is_dropped_header(header: &str) -> bool {
    let compact = compact(header);
    compact.is_empty()
        || is_payment_text(header)
        || is_personal_header(header)
        || matches!(
            compact.as_str(),
            "action"
                | "actions"
                | "view"
                | "select"
                | "srno"
                | "sno"
                | "serialno"
                | "sr"
                | "details"
                | "print"
        )
}

/// Headers naming the student rather than the hall ticket. A bare
/// `Name` header is dropped too: it is at least as likely the
/// student's name as the course's, and personal data is never
/// stored on this page.
fn is_personal_header(header: &str) -> bool {
    let compact = compact(header);
    if compact == "name" || compact == "studentname" || compact == "candidatename" {
        return true;
    }
    tokens(header).iter().any(|token| {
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
    }) || matches!(
        compact.as_str(),
        "registrationno" | "registrationnumber" | "studentid" | "candidateid" | "rollno"
    )
}

/// ASP.NET id suffix: the segment after the last `_`
/// (`ctl00_ContentPlaceHolder1_gvAdmitCard` → `gvadmitcard`).
fn id_suffix(id: &str) -> String {
    id.rsplit('_').next().unwrap_or(id).to_ascii_lowercase()
}

fn id_names_admit_card(id: &str) -> bool {
    let suffix = id_suffix(id);
    suffix.contains("admit") || suffix.contains("hallticket")
}

/// True when a control offers the hall-ticket download. The captured
/// Download-cell link text is `Hall Ticket`; generic Download/Print
/// on this page also counts (it is the Admit Card page). Controls
/// naming payment or another document never do, and a disabled
/// control offers nothing. The href plays no part — it is not
/// retained (see [`Control`]).
fn is_download_control(control: &Control) -> bool {
    if control.disabled {
        return false;
    }
    let haystack = format!(
        "{} {} {}",
        id_suffix(&control.id),
        control.text.to_ascii_lowercase(),
        control.value.to_ascii_lowercase()
    );
    if is_payment_text(&haystack)
        || [
            "receipt",
            "syllabus",
            "timetable",
            "time table",
            "marksheet",
            "bonafide",
            "transcript",
            "result",
            // A control labelled with a refusal (`Hall Ticket Not
            // Available`) withholds the card; its `hall ticket`
            // wording must not count as the offer below.
            "not available",
            "unavailable",
            "not issued",
            "not generated",
            "not approved",
            "non-approved",
            "non approved",
            "un-approved",
            "unapproved",
            "not registered",
            "un-registered",
            "unregistered",
            "rejected",
            "denied",
            "withheld",
        ]
        .iter()
        .any(|other| haystack.contains(other))
    {
        return false;
    }
    haystack.contains("download")
        || haystack.contains("print")
        || haystack.contains("hall ticket")
        || haystack.contains("hallticket")
}

/// Entity-decode and whitespace-collapse cell/control text.
fn clean_text(raw: &str) -> String {
    decode_entities(raw)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn decode_entities(raw: &str) -> String {
    if !raw.contains('&') {
        return raw.to_string();
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(at) = rest.find('&') {
        let (before, tail) = rest.split_at(at);
        out.push_str(before);
        let Some(end) = tail.find(';').filter(|end| *end <= 10) else {
            out.push('&');
            rest = tail.strip_prefix('&').unwrap_or(tail);
            continue;
        };
        let entity = tail
            .strip_prefix('&')
            .and_then(|t| t.get(..end.saturating_sub(1)))
            .unwrap_or("");
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ => entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| {
                    entity
                        .strip_prefix('#')
                        .and_then(|dec| dec.parse::<u32>().ok())
                })
                .and_then(char::from_u32),
        };
        match decoded {
            Some(ch) => out.push(ch),
            None => {
                out.push('&');
                out.push_str(entity);
                out.push(';');
            }
        }
        rest = tail.get(end + 1..).unwrap_or("");
    }
    out.push_str(rest);
    out
}

/// Tolerant tag scanner: builds tables and download-candidate controls.
/// Script/style/textarea/select content is skipped; unclosed
/// table/row/cell tags are finalised at EOF or at the next sibling,
/// the way browsers recover GridView markup.
fn scan_page(html: &str) -> ErpResult<Scan> {
    let mut tables: Vec<Table> = Vec::new();
    let mut stack: Vec<TableBuilder> = Vec::new();
    let mut controls: Vec<Control> = Vec::new();
    let mut open_controls: Vec<ControlBuilder> = Vec::new();
    let mut skip_depth = 0usize;
    let mut element_stack: Vec<(String, bool)> = Vec::new();
    let mut total_rows = 0usize;
    // Visible text for the heading anchor, capped: the heading sits
    // at the top of the page, and the body cap already bounds work.
    let mut visible_text = String::new();

    let mut chars = html.char_indices().peekable();
    let mut text = String::new();
    while let Some((_, ch)) = chars.next() {
        if ch != '<' {
            text.push(ch);
            continue;
        }
        // Flush text before the tag.
        if skip_depth == 0 && !element_stack.iter().any(|(_, hidden)| *hidden) && !text.is_empty() {
            if visible_text.len() < 256 * 1024 {
                visible_text.push_str(&text);
                visible_text.push(' ');
            }
            push_text(&mut stack, &mut open_controls, &text)?;
        }
        text.clear();
        // Collect the tag, respecting quoted attribute values and
        // `<!-- -->` comments.
        let mut tag = String::new();
        let mut quote: Option<char> = None;
        let mut comment = false;
        for (_, c) in chars.by_ref() {
            if comment {
                tag.push(c);
                if tag.ends_with("-->") {
                    break;
                }
                continue;
            }
            match quote {
                Some(open) => {
                    tag.push(c);
                    if c == open {
                        quote = None;
                    }
                }
                None if c == '"' || c == '\'' => {
                    quote = Some(c);
                    tag.push(c);
                }
                None if c == '>' => break,
                None => {
                    tag.push(c);
                    if tag == "!--" {
                        comment = true;
                    }
                }
            }
        }
        handle_tag(
            &tag,
            &mut tables,
            &mut stack,
            &mut controls,
            &mut open_controls,
            &mut skip_depth,
            &mut total_rows,
            &mut element_stack,
        )?;
    }
    if skip_depth == 0 && !element_stack.iter().any(|(_, hidden)| *hidden) && !text.is_empty() {
        if visible_text.len() < 256 * 1024 {
            visible_text.push_str(&text);
            visible_text.push(' ');
        }
        push_text(&mut stack, &mut open_controls, &text)?;
    }
    while let Some(mut builder) = stack.pop() {
        builder.finish_row();
        total_rows += builder.rows.len();
        tables.push(Table {
            id: builder.id,
            rows: builder.rows,
        });
    }
    for builder in open_controls {
        controls.push(finish_control(builder));
    }
    if tables.len() > MAX_TABLES || total_rows > MAX_TABLE_ROWS {
        return Err(ErpError::layout(
            PAGE,
            "page carries more tables/rows than the parser cap",
        ));
    }
    let heading_found = clean_text(&visible_text)
        .to_ascii_lowercase()
        .contains(&HEADING.to_ascii_lowercase());
    Ok(Scan {
        tables,
        controls,
        heading_found,
    })
}

fn push_text(
    stack: &mut [TableBuilder],
    open_controls: &mut [ControlBuilder],
    text: &str,
) -> ErpResult<()> {
    if let Some(builder) = stack.last_mut()
        && let Some((raw, _)) = builder.cur_cell.as_mut()
    {
        if raw.len() + text.len() > MAX_CELL_BYTES {
            return Err(ErpError::layout(PAGE, "table cell exceeds parser cap"));
        }
        raw.push_str(text);
    }
    if let Some(control) = open_controls.last_mut()
        && control.text.len() + text.len() <= MAX_CELL_BYTES
    {
        control.text.push_str(text);
    }
    Ok(())
}

fn finish_control(builder: ControlBuilder) -> Control {
    Control {
        id: builder.id,
        text: clean_text(&builder.text),
        value: builder.value,
        disabled: builder.disabled,
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "the tag handler threads the scanner's seven mutable state pieces; bundling them into a struct would obscure the single-pass flow"
)]
fn handle_tag(
    tag: &str,
    tables: &mut Vec<Table>,
    stack: &mut Vec<TableBuilder>,
    controls: &mut Vec<Control>,
    open_controls: &mut Vec<ControlBuilder>,
    skip_depth: &mut usize,
    total_rows: &mut usize,
    element_stack: &mut Vec<(String, bool)>,
) -> ErpResult<()> {
    let inner = tag.trim();
    if inner.is_empty() || inner.starts_with('!') || inner.starts_with('?') {
        return Ok(());
    }
    let (closing, rest) = match inner.strip_prefix('/') {
        Some(rest) => (true, rest.trim_start()),
        None => (false, inner),
    };
    let name: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase();
    if name.is_empty() {
        return Ok(());
    }
    let self_closing = inner.ends_with('/');
    let skip_tag = matches!(
        name.as_str(),
        "script"
            | "style"
            | "textarea"
            | "select"
            | "template"
            | "noscript"
            | "title"
            | "xmp"
            | "iframe"
            | "noembed"
            | "noframes"
    );
    if *skip_depth > 0 {
        if skip_tag && closing {
            *skip_depth -= 1;
        } else if skip_tag && !self_closing {
            *skip_depth += 1;
        }
        return Ok(());
    }
    if skip_tag && !closing && !self_closing {
        *skip_depth = 1;
        return Ok(());
    }
    let attrs = if closing {
        Vec::new()
    } else {
        parse_attrs(rest.get(name.len()..).unwrap_or(""))
    };
    let attr = |key: &str| -> String {
        attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| decode_entities(v))
            .unwrap_or_default()
    };
    let has_attr = |key: &str| attrs.iter().any(|(k, _)| k == key);

    // Hidden content is not printed content: a hidden table must
    // not anchor the grid, a hidden heading must not satisfy the
    // anchor, and a hidden download control offers nothing.
    const VOID: [&str; 14] = [
        "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param",
        "source", "track", "wbr",
    ];
    if closing {
        let was_hidden = element_stack.iter().any(|(_, hidden)| *hidden);
        if let Some(position) = element_stack.iter().rposition(|(tag, _)| *tag == name) {
            element_stack.truncate(position);
        }
        if was_hidden {
            return Ok(());
        }
    } else {
        let style_compact: String = attr("style")
            .chars()
            .filter(|c| !c.is_whitespace())
            .map(|c| c.to_ascii_lowercase())
            .collect();
        let self_hidden = has_attr("hidden")
            || style_compact.contains("display:none")
            || style_compact.contains("visibility:hidden")
            || attr("class").split_whitespace().any(|token| {
                matches!(
                    token.to_ascii_lowercase().as_str(),
                    "d-none" | "sr-only" | "visually-hidden" | "hidden"
                )
            });
        let ancestor_hidden = element_stack.iter().any(|(_, hidden)| *hidden);
        if !VOID.contains(&name.as_str()) {
            if element_stack.len() >= 512 {
                return Err(ErpError::layout(PAGE, "element nesting exceeds parser cap"));
            }
            element_stack.push((name.clone(), self_hidden));
        }
        if ancestor_hidden || self_hidden {
            return Ok(());
        }
    }

    match name.as_str() {
        "table" => {
            if closing {
                if let Some(mut builder) = stack.pop() {
                    builder.finish_row();
                    *total_rows += builder.rows.len();
                    tables.push(Table {
                        id: builder.id,
                        rows: builder.rows,
                    });
                }
            } else {
                if stack.len() + tables.len() > MAX_TABLES {
                    return Err(ErpError::layout(PAGE, "more tables than the parser cap"));
                }
                stack.push(TableBuilder {
                    id: attr("id"),
                    ..TableBuilder::default()
                });
            }
        }
        "tr" => {
            if let Some(builder) = stack.last_mut() {
                builder.finish_row();
                if !closing {
                    builder.cur_row = Some(Vec::new());
                }
            }
        }
        "td" | "th" => {
            if let Some(builder) = stack.last_mut() {
                builder.finish_cell();
                if !closing {
                    if builder
                        .cur_row
                        .as_ref()
                        .is_some_and(|row| row.len() >= MAX_CELLS_PER_ROW)
                    {
                        return Err(ErpError::layout(PAGE, "table row exceeds parser cap"));
                    }
                    let rowspan = attr("rowspan")
                        .trim()
                        .parse::<usize>()
                        .ok()
                        .filter(|span| *span > 0)
                        .unwrap_or(if has_attr("rowspan") { usize::MAX } else { 1 });
                    builder.cur_cell = Some((String::new(), rowspan));
                }
            }
        }
        "br" => push_text(stack, open_controls, " ")?,
        "img" => {
            let alt = attr("alt");
            if !alt.is_empty() {
                push_text(stack, open_controls, &alt)?;
            }
        }
        "a" | "button" => {
            if closing {
                if let Some(builder) = open_controls.pop() {
                    controls.push(finish_control(builder));
                }
            } else {
                // The href is deliberately not read into the
                // control: it can carry session-encrypted segments
                // and only availability is ever kept.
                open_controls.push(ControlBuilder {
                    id: attr("id"),
                    value: attr("value"),
                    disabled: has_attr("disabled")
                        || attr("aria-disabled").trim().eq_ignore_ascii_case("true"),
                    text: String::new(),
                });
                if self_closing && let Some(builder) = open_controls.pop() {
                    controls.push(finish_control(builder));
                }
            }
        }
        "input" if !closing => {
            // Padded prints (`type=" password "`) are still the
            // credential/hidden control they name.
            let kind = attr("type").trim().to_ascii_lowercase();
            // A password input's value is a credential, never a
            // download offer to retain even transiently.
            if kind != "hidden" && kind != "password" {
                controls.push(Control {
                    id: attr("id"),
                    text: String::new(),
                    value: attr("value"),
                    disabled: has_attr("disabled")
                        || attr("aria-disabled").trim().eq_ignore_ascii_case("true"),
                });
            }
        }
        _ => {}
    }
    Ok(())
}

/// `name="value"` pairs from one tag's attribute text. Names lowercased;
/// values entity-decoded by the caller where needed.
fn parse_attrs(text: &str) -> Vec<(String, String)> {
    let mut attrs = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() || c == '/' {
            chars.next();
            continue;
        }
        let mut name = String::new();
        while let Some(&c) = chars.peek() {
            if c.is_whitespace() || c == '=' || c == '/' {
                break;
            }
            name.push(c);
            chars.next();
        }
        while chars.peek().is_some_and(|c| c.is_whitespace()) {
            chars.next();
        }
        let mut value = String::new();
        if chars.peek() == Some(&'=') {
            chars.next();
            while chars.peek().is_some_and(|c| c.is_whitespace()) {
                chars.next();
            }
            match chars.peek() {
                Some(&quote @ ('"' | '\'')) => {
                    chars.next();
                    for c in chars.by_ref() {
                        if c == quote {
                            break;
                        }
                        value.push(c);
                    }
                }
                _ => {
                    while let Some(&c) = chars.peek() {
                        if c.is_whitespace() || c == '/' {
                            break;
                        }
                        value.push(c);
                        chars.next();
                    }
                }
            }
        }
        if !name.is_empty() && attrs.len() < 64 {
            attrs.push((name.to_ascii_lowercase(), value));
        }
    }
    attrs
}

// ---------------------------------------------------------------------------
// Payment stripping (shared by both paths).
// ---------------------------------------------------------------------------

/// Label tokens that name an exam-fee/payment column. Token matching
/// (not substring) keeps innocent labels such as `Feedback` or a
/// `Due Date` intact. Mirrors the EXAM REGISTRATION grid's rule; a
/// shared helper belongs in `mock_html` when that file is next
/// touched, so the two lists cannot drift apart silently.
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

/// True when free text names a payment state/action rather than card
/// data (`Fee Paid`, `Payment Pending`, `Pay Now`).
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
    !tokens(&field.label).iter().any(|token| {
        matches!(
            token.as_str(),
            "course" | "subject" | "paper" | "exam" | "title" | "name"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_row_is_drift_not_a_card() {
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"admit-card-row\"></tr>";
        assert!(parse_admit_card(html, 0).is_err());
        // Labels with every value blank are still a blank card.
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"admit-card-row\" \
                    data-fields=\"Centre=;Seat=  \"></tr>";
        assert!(parse_admit_card(html, 0).is_err(), "blank extra must fail");
        // A payment field alone is not a card: it is stripped, and
        // the row left behind is blank drift, not a cached card.
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"admit-card-row\" \
                    data-fields=\"Fee Paid=Yes\"></tr>";
        assert!(parse_admit_card(html, 0).is_err(), "payment-only must fail");
        // Generic-only columns still parse: the column set is unverified.
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"admit-card-row\" \
                    data-fields=\"Centre=Mock Hall\"></tr>";
        let data = parse_admit_card(html, 0).expect("extra-only row parses");
        assert_eq!(data.rows[0].extra.len(), 1);
    }

    #[test]
    fn payment_fields_are_stripped_and_identity_controls_refused() {
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"admit-card-row\" \
                    data-seat-no=\"M-42\" \
                    data-fields=\"Centre=Mock Hall;Pay Now=Online\"></tr>";
        let data = parse_admit_card(html, 0).expect("seat row parses");
        assert_eq!(data.rows[0].extra.len(), 1);
        assert_eq!(data.rows[0].extra[0].label, "Centre");

        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"admit-card-row\" \
                    data-code=\"MOCK\u{1}301\" data-seat-no=\"M-42\"></tr>";
        assert!(parse_admit_card(html, 0).is_err(), "control code must fail");
    }

    #[test]
    fn real_exact_headers_two_rows_parse_verbatim() {
        // Captured shape (22 Dec 2026): heading, exact headers, one
        // row per semester, `Hall Ticket` link in Download. Values
        // invented; the href must not survive anywhere.
        let html = r#"<html><body><h2>Exam Hall Ticket</h2>
            <table id="ctl00_ContentPlaceHolder1_gvAdmitCard">
              <tr><th>Session</th><th>Registration Type</th><th>Semester</th>
                  <th>Course</th><th>Exam Type</th><th>Download</th></tr>
              <tr><td>DECEMBER 2025</td><td>Regular</td><td>I</td>
                  <td>Invented Course</td><td>Regular</td>
                  <td><a href="HallTicket.aspx?s=invented-secret">Hall Ticket</a></td></tr>
              <tr><td>DECEMBER 2026</td><td>Regular</td><td>III</td>
                  <td>Invented Course</td><td>Regular</td>
                  <td><a href="HallTicket.aspx?s=invented-secret">Hall Ticket</a></td></tr>
            </table></body></html>"#;
        let data = parse_admit_card(html, 7).expect("real table parses");
        assert!(data.download_available);
        assert_eq!(data.rows.len(), 2);
        // No Seat No / course-code column on the real page: both
        // stay None, never invented.
        assert_eq!(data.rows[0].seat_no, None);
        assert_eq!(data.rows[0].course_code, None);
        assert_eq!(data.rows[0].course_name.as_deref(), Some("Invented Course"));
        assert_eq!(data.rows[0].exam_name.as_deref(), Some("Regular"));
        assert_eq!(
            data.rows[0].extra,
            vec![
                LabelValue {
                    label: "Session".to_string(),
                    value: "DECEMBER 2025".to_string(),
                },
                LabelValue {
                    label: "Registration Type".to_string(),
                    value: "Regular".to_string(),
                },
                LabelValue {
                    label: "Semester".to_string(),
                    value: "I".to_string(),
                },
            ]
        );
        assert_eq!(data.rows[1].extra[2].value, "III");
    }

    #[test]
    fn real_headers_only_empty_and_old_seat_shape_is_drift() {
        // Empty state wording was not captured: headers-only is the
        // empty state, a guessed wording row is not an anchor.
        let html = r#"<h2>Exam Hall Ticket</h2><table>
            <tr><th>Session</th><th>Registration Type</th><th>Semester</th>
                <th>Course</th><th>Exam Type</th><th>Download</th></tr>
            </table>"#;
        let data = parse_admit_card(html, 0).expect("headers-only parses empty");
        assert!(data.rows.is_empty());
        assert!(!data.download_available);

        let html = r#"<h2>Exam Hall Ticket</h2><table>
            <tr><th>Session</th><th>Registration Type</th><th>Semester</th>
                <th>Course</th><th>Exam Type</th><th>Download</th></tr>
            <tr><td colspan="6">No records found</td></tr></table>"#;
        assert!(
            parse_admit_card(html, 0).is_err(),
            "guessed wording is drift"
        );

        // The old Seat No assumption: that table is not this page.
        let html = r#"<h2>Exam Hall Ticket</h2>
            <table id="ctl00_ContentPlaceHolder1_gvAdmitCard">
            <tr><th>Course Code</th><th>Seat No</th></tr>
            <tr><td>INV301</td><td>A-42</td></tr></table>"#;
        assert!(parse_admit_card(html, 0).is_err(), "seat table is drift");
        assert!(parse_admit_card("<html><body>hello</body></html>", 0).is_err());
    }
    #[test]
    fn non_approved_and_hidden_table_are_not_a_download() {
        let html = r#"<h2>Exam Hall Ticket</h2><table>
            <tr><th>Session</th><th>Registration Type</th><th>Semester</th>
                <th>Course</th><th>Exam Type</th><th>Download</th></tr>
            <tr><td>DECEMBER 2026</td><td>UN-REGISTERED</td><td>III</td>
                <td>Invented Course</td><td>Regular</td>
                <td><a href="x">Hall Ticket</a></td></tr>
            </table>"#;
        let data = parse_admit_card(html, 0).expect("row parses");
        assert!(!data.download_available, "UN-REGISTERED never approved");
        // A hidden copy of the grid anchors nothing.
        let html = r#"<h2>Exam Hall Ticket</h2><div style="display:none"><table>
            <tr><th>Session</th><th>Registration Type</th><th>Semester</th>
                <th>Course</th><th>Exam Type</th><th>Download</th></tr>
            </table></div>"#;
        assert!(parse_admit_card(html, 0).is_err());
    }

    #[test]
    fn refusal_wording_and_template_table_are_not_a_download() {
        // `Hall Ticket Not Available` withholds the card: neither
        // the cell nor the link control counts as an offer.
        let html = r#"<h2>Exam Hall Ticket</h2><table>
            <tr><th>Session</th><th>Registration Type</th><th>Semester</th>
                <th>Course</th><th>Exam Type</th><th>Download</th></tr>
            <tr><td>DECEMBER 2026</td><td>Regular</td><td>III</td>
                <td>Invented Course</td><td>Regular</td>
                <td><a href="x">Hall Ticket Not Available</a></td></tr>
            </table>"#;
        let data = parse_admit_card(html, 0).expect("refusal row parses");
        assert!(!data.download_available);
        // A template's table is never rendered: it anchors nothing.
        let html = r#"<h2>Exam Hall Ticket</h2><template><table>
            <tr><th>Session</th><th>Registration Type</th><th>Semester</th>
                <th>Course</th><th>Exam Type</th><th>Download</th></tr>
            </table></template>"#;
        assert!(parse_admit_card(html, 0).is_err());
    }
}
