//! Revaluation Details tab parser (Student Complete Detail tab; the
//! Examination → Revaluation Form menu item is the write side and is
//! never parsed, applied or submitted here — this is the read side
//! only, and no apply/payment action is ever taken or stored).
//! Columns are unverified, so rows are generic label/value pairs
//! keyed by the printed header text, every field carried verbatim
//! (numbers included — nothing is parsed, normalised or invented),
//! with `Status` lifted only when present and unambiguous
//! (absent/blank/conflicting stays `None`).
//!
//! Extraction is a generic HTML table walk anchored on header *text*
//! (the real page HTML was not captured at recon, so no class/id/
//! layout is assumed): a header row naming a revaluation column
//! beside a course/status/marks/applied column — or a course/subject
//! column beside a status, marks or applied-on column, or marks
//! beside an applied-on column — opens the revaluation table, and
//! the rows after it (until the table ends, another widget's header
//! row appears, or a second anchored table starts) are records
//! mapped by column position, so column order and extra columns do
//! not matter. A header ending in `Status` (`Revaluation Status`,
//! `Application Status`) is stored under the canonical label
//! `Status` so the typed lift in [`crate::types::RecordRow`]
//! applies — except a payment/fee status, which stays verbatim and
//! is never lifted as the revaluation status; every other header is
//! kept verbatim. Blank and write-side columns (`Action`, `Apply`,
//! `Pay Now`, `Payment`, `Select`, …) are dropped: they carry the
//! apply/pay affordance, and no href, form-control value or hidden
//! field (viewstate/session tokens included) is ever stored — only
//! rendered cell text. A printed fee amount, if the tab shows one,
//! is read-only data and is carried verbatim like any other column;
//! paying it is never parsed or attempted. A recognised header with
//! zero data rows (or only a "no records" row) is a legitimately
//! empty list (nothing applied for); a body with no anchored header
//! — e.g. the login page a session expiry returns — is a layout
//! error, never a silent empty. Bodies carrying the mock marker
//! still parse through the mock fixture format (fallback for the
//! fixture suite; see `parsers::mod` docs).

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{
    MAX_ATTR_VALUE_BYTES, MAX_BODY_BYTES, MAX_ROWS, MAX_TOTAL_FIELDS, PageBudget, has_mock_marker,
    mock_record_rows,
};
use crate::types::{LabelValue, RecordRow, RevaluationData};

pub const PAGE: &str = "revaluation_details";

/// Most cells materialised from one row. A revaluation grid prints a
/// handful of columns; a wider row is some other widget's markup.
const MAX_CELLS_PER_ROW: usize = 64;
/// Widest `colspan` honoured when expanding a row to column
/// positions; larger spans are clamped, not trusted.
const MAX_COLSPAN: usize = 32;

pub fn parse_revaluation_details(html: &str, fetched_at_unix: u64) -> ErpResult<RevaluationData> {
    if html.len() > MAX_BODY_BYTES {
        return Err(ErpError::layout(
            PAGE,
            format!("body exceeds {MAX_BODY_BYTES} byte parser cap"),
        ));
    }
    if has_mock_marker(html) {
        let mut budget = PageBudget::new();
        return Ok(RevaluationData {
            rows: mock_record_rows(PAGE, html, "revaluation-row", &mut budget)?,
            fetched_at_unix,
        });
    }
    Ok(RevaluationData {
        rows: parse_real_table(html)?,
        fetched_at_unix,
    })
}

/// One table cell: rendered text (entities decoded, whitespace
/// collapsed), whether it was a `<th>`, and its clamped `colspan`.
struct Cell {
    text: String,
    header: bool,
    colspan: usize,
    rowspan: usize,
    /// Text exceeded the per-cell cap and was truncated; a truncated
    /// value must never be stored as if it were the printed one.
    oversized: bool,
}

/// Header text reduced to its alphanumeric core, lowercased:
/// `Revaluation Status`, `revaluation-status` and
/// `REVALUATIONSTATUS` all anchor the same column.
fn normalise_header(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// True for a header naming the revaluation/application status
/// itself (lifted as `Status`), as opposed to a payment/fee status,
/// which is a different fact and stays under its printed label.
fn is_status_header(norm: &str) -> bool {
    // A money status (`Paid Status`, `Amount Status`, `Transaction
    // Status`, …) is not the revaluation status and must never be
    // lifted as it.
    norm.ends_with("status")
        && ![
            "payment",
            "fee",
            "paid",
            "amount",
            "transaction",
            "bank",
            "receipt",
            "due",
            "balance",
            "invoice",
            "refund",
            "gateway",
            "upi",
            "checkout",
        ]
        .iter()
        .any(|marker| norm.contains(marker))
}

/// Write-side columns: the apply/pay/select affordance lives here.
/// Their cell text (an "Apply" / "Pay Now" link label, a checkbox)
/// is never stored — this parser is read-only.
fn is_write_column(norm: &str) -> bool {
    // Credential columns are dropped with the write-side ones: a
    // generic grid must never cache a secret printed beside the
    // revaluation columns.
    if [
        "password",
        "passwd",
        "passphrase",
        "passcode",
        "passkey",
        "credential",
        "apikey",
        "privatekey",
        "secretkey",
        "clientsecret",
        "csrftoken",
        "accesstoken",
        "authtoken",
        "sessiontoken",
        "sessionid",
        "username",
        "userid",
        "loginid",
        "otpcode",
    ]
    .iter()
    .any(|marker| norm.contains(marker))
        || matches!(
            norm,
            "otp"
                | "totp"
                | "pwd"
                | "cvv"
                | "token"
                | "secret"
                | "auth"
                | "cookie"
                | "csrf"
                | "bearer"
        )
    {
        return true;
    }
    matches!(
        norm,
        "action"
            | "actions"
            | "apply"
            | "applynow"
            | "pay"
            | "paynow"
            | "payment"
            | "select"
            | "checkbox"
            | "edit"
            | "delete"
            | "remove"
    ) || [
        // Glued affordance spellings (`ApplyForRevaluation`,
        // `PayFee`, `SelectAll`, `EditRecord`): the link/button
        // label is never stored. `payable…` is an amount column,
        // not an affordance, so `pay` alone does not prefix-match.
        "applyfor",
        "applynow",
        "paynow",
        "payfee",
        "payonline",
        "selectall",
        "editrecord",
        "deleterecord",
        "removerecord",
    ]
    .iter()
    .any(|prefix| norm.starts_with(prefix))
}

/// The stored column labels for a candidate header row (one per
/// expanded column position, empty for a dropped blank/write-side/
/// spanned-repeat column), or `None` when the row does not anchor a
/// revaluation table. Columns are unverified, so the anchor is the
/// shape a revaluation listing must have, not an exact column list:
/// a revaluation column beside anything record-like, a course/
/// subject column beside status/marks/applied-on, or marks beside
/// applied-on. A lone `Status`, lone `Course` or lone `Revaluation`
/// header is some other widget, not this table.
fn header_labels(cells: &[Cell], already_open: bool) -> Option<Vec<String>> {
    let expanded = expand(cells);
    let normalised: Vec<String> = expanded
        .iter()
        .map(|(cell, first)| {
            if *first {
                normalise_header(&cell.text)
            } else {
                String::new()
            }
        })
        .collect();
    let labelled = normalised.iter().filter(|h| !h.is_empty()).count();
    let any = |needle: &str| normalised.iter().any(|h| h.contains(needle));
    let has_revaluation = any("revaluation");
    // `paper` must not anchor on `Newspaper`; `marks` must not
    // anchor on `Remarks` (a remarks column beside a course is some
    // other grid, not a revaluation listing).
    let has_course = any("course")
        || any("subject")
        || normalised
            .iter()
            .any(|h| h.contains("paper") && !h.contains("newspaper"));
    let has_status = normalised.iter().any(|h| is_status_header(h));
    let has_marks = normalised
        .iter()
        .any(|h| h == "mark" || h.replace("remarks", "").contains("marks"));
    let has_applied =
        any("applied") || any("applicationdate") || any("applydate") || any("submitted");
    let has_exam = any("exam") || any("semester");
    // Anchor signals must sit in at least two distinct, header-short
    // cells: one data cell naming both a course and revaluation
    // ("Revaluation of Course X" beside "Approved") is a record,
    // not a header, and re-anchoring on it silently dropped the row
    // and remapped every row after it.
    let signal_cells = normalised
        .iter()
        .filter(|h| {
            !h.is_empty()
                && (h.contains("revaluation")
                    || h.contains("course")
                    || h.contains("subject")
                    || (h.contains("paper") && !h.contains("newspaper"))
                    || is_status_header(h)
                    || *h == "mark"
                    || h.replace("remarks", "").contains("marks")
                    || h.contains("applied")
                    || h.contains("submitted")
                    || h.contains("exam")
                    || h.contains("semester"))
        })
        .count();
    let header_short = expanded
        .iter()
        .all(|(cell, first)| !*first || cell.text.chars().count() <= 48);
    // Re-anchoring mid-table on a row carrying digits (a course
    // code, a mark) is a data row, not a second grid's header.
    let digit_row = cells
        .iter()
        .any(|cell| cell.text.chars().any(|c| c.is_ascii_digit()));
    let anchored = labelled >= 2
        && signal_cells >= 2
        && header_short
        && !(already_open && digit_row)
        && ((has_revaluation
            && (has_course || has_status || has_marks || has_applied || has_exam))
            || (has_course && (has_status || has_marks || has_applied))
            || (has_marks && has_applied));
    if !anchored {
        return None;
    }
    Some(
        expanded
            .iter()
            .zip(&normalised)
            .map(|((cell, first), norm)| {
                if !first || norm.is_empty() || is_write_column(norm) {
                    // Blank/write-side/spanned-repeat column: never
                    // stored.
                    String::new()
                } else if is_status_header(norm) {
                    // Canonical label so `RecordRow` lifts it; the
                    // printed qualifier (`Revaluation`,
                    // `Application`) is the one header word not kept
                    // verbatim.
                    "Status".to_string()
                } else {
                    cell.text.clone()
                }
            })
            .collect(),
    )
}

/// Cells expanded to column positions by `colspan`, each paired with
/// whether it is the first position its cell occupies (a spanned
/// value is stored once, under its first column). Bounded so a
/// hostile span cannot multiply retained text without limit.
fn expand(cells: &[Cell]) -> Vec<(&Cell, bool)> {
    let mut expanded = Vec::new();
    for cell in cells {
        for span in 0..cell.colspan.clamp(1, MAX_COLSPAN) {
            if expanded.len() >= MAX_CELLS_PER_ROW * 2 {
                return expanded;
            }
            expanded.push((cell, span == 0));
        }
    }
    expanded
}

/// Streaming state over the body's rows: outside the revaluation
/// table until an anchored header row opens it, collecting records
/// until the table ends or another header row takes over.
struct RevaluationTable {
    /// Stored labels of the current anchored header, per position.
    labels: Option<Vec<String>>,
    /// Printed header texts of that row, to recognise a repeat.
    header_texts: Vec<String>,
    found_header: bool,
    rows: Vec<RecordRow>,
    fields: usize,
    /// `<table>` nesting depth / anchored header depth: a nested
    /// table must not end the revaluation table or inject rows.
    depth: usize,
    header_depth: usize,
}

impl RevaluationTable {
    fn on_table_start(&mut self) {
        self.depth += 1;
    }

    fn on_table_end(&mut self) {
        self.depth = self.depth.saturating_sub(1);
        if self.depth < self.header_depth || self.header_depth == 0 {
            self.labels = None;
            self.header_texts.clear();
        }
    }

    fn on_row(&mut self, cells: &[Cell], truncated: bool) -> ErpResult<()> {
        if cells.iter().all(|cell| cell.text.is_empty()) {
            return Ok(());
        }
        if self.labels.is_some() && self.depth != self.header_depth {
            return Ok(());
        }
        if let Some(labels) = header_labels(cells, self.labels.is_some()) {
            // An anchored header opens (or re-opens, for a second
            // grid) the revaluation table. An oversized or truncated
            // header cell/row cannot anchor reliably: its text might
            // be naming a different column than it appears to.
            if truncated || cells.iter().any(|cell| cell.oversized) {
                return Err(ErpError::layout(
                    PAGE,
                    "revaluation table header exceeds parser size cap",
                ));
            }
            if cells.iter().any(|cell| cell.rowspan > 1) {
                return Err(ErpError::layout(
                    PAGE,
                    "revaluation table header uses rowspan — refusing to guess column alignment",
                ));
            }
            self.header_depth = self.depth;
            self.header_texts = expand(cells)
                .iter()
                .map(|(cell, _)| cell.text.clone())
                .collect();
            self.labels = Some(labels);
            self.found_header = true;
            return Ok(());
        }
        let Some(labels) = &self.labels else {
            return Ok(());
        };
        if cells.iter().any(|cell| cell.rowspan > 1) {
            return Err(ErpError::layout(
                PAGE,
                "revaluation table row uses rowspan — refusing to guess column alignment",
            ));
        }
        // The empty-grid row ("No records found" spanning the table)
        // is an empty list, not a record about nothing; a pager row
        // is navigation, not a record either. Neither can be a
        // record: the anchored header has at least two columns.
        if cells.len() == 1
            && cells
                .first()
                .is_some_and(|cell| is_no_records(&cell.text) || is_pager(&cell.text))
        {
            return Ok(());
        }
        if cells.len() == 1 {
            // One cell spanning the whole grid that is neither the
            // empty state nor a pager is a message row ("session
            // expired…"), never a record whose course is that
            // message — its colspan matching the header width does
            // not make it one.
            return Err(ErpError::layout(
                PAGE,
                "revaluation table has a single-cell message row that is not an empty state",
            ));
        }
        let expanded = expand(cells);
        // A repeated header row (paged grids re-print it) is not a
        // record whose course is called "Course".
        if expanded.len() == self.header_texts.len()
            && expanded
                .iter()
                .zip(&self.header_texts)
                .all(|((cell, _), header)| &cell.text == header)
        {
            return Ok(());
        }
        if cells.iter().all(|cell| cell.header) {
            // Another widget's header inside the same table markup:
            // the revaluation table is over.
            self.labels = None;
            self.header_texts.clear();
            return Ok(());
        }
        if truncated || expanded.len() != labels.len() {
            // A non-blank row that does not span the header's width
            // is column drift (or a message row this parser does not
            // recognise); guessing its columns could file a status
            // under the wrong course, so fail loudly.
            return Err(ErpError::layout(
                PAGE,
                format!(
                    "revaluation table row has {} cells, header has {}",
                    expanded.len(),
                    labels.len()
                ),
            ));
        }
        if self.rows.len() >= MAX_ROWS {
            return Err(ErpError::layout(
                PAGE,
                format!(
                    "more than {MAX_ROWS} revaluation rows on one page — refusing unbounded parse"
                ),
            ));
        }
        let mut fields = Vec::new();
        for ((cell, first), label) in expanded.iter().zip(labels.iter()) {
            if !first || label.is_empty() {
                continue;
            }
            if cell.oversized {
                return Err(ErpError::layout(
                    PAGE,
                    "revaluation table cell exceeds parser size cap",
                ));
            }
            if cell.text.chars().any(char::is_control) {
                return Err(ErpError::layout(
                    PAGE,
                    "revaluation table cell contains control characters",
                ));
            }
            self.fields += 1;
            if self.fields > MAX_TOTAL_FIELDS {
                return Err(ErpError::layout(
                    PAGE,
                    format!(
                        "more than {MAX_TOTAL_FIELDS} generic fields on one page — refusing unbounded parse"
                    ),
                ));
            }
            fields.push(LabelValue {
                label: label.clone(),
                value: cell.text.clone(),
            });
        }
        // Labels with every value blank are a blank card, not a
        // record — the same rule the mock path applies.
        if fields.iter().all(|field| field.value.trim().is_empty()) {
            return Err(ErpError::layout(
                PAGE,
                "revaluation table row has no data in any labelled column",
            ));
        }
        self.rows.push(RecordRow::new(fields));
        Ok(())
    }
}

fn is_no_records(text: &str) -> bool {
    // Word-boundary prefixes only: `Normal record …` / `Notable
    // result …` start with the letters "no" but are message rows,
    // not the empty state, and must not be silently swallowed.
    let normalised = normalise_header(text);
    [
        "norecord",
        "nodata",
        "norevaluation",
        "noapplication",
        "noresult",
        "notfound",
        "noentries",
        // Not bare "nothing": "Nothing is approved yet, contact…"
        // is a message row, not the empty state.
        "nothingfound",
        "nothingtodisplay",
        "nothingtoshow",
        "nothinghere",
    ]
    .iter()
    .any(|prefix| normalised.starts_with(prefix))
}

/// A pager footer ("1 2 3", "Page 1 of 4") spanning the grid.
fn is_pager(text: &str) -> bool {
    let normalised = normalise_header(text);
    !normalised.is_empty() && normalised.chars().all(|c| c.is_ascii_digit())
        || (normalised.starts_with("page")
            && normalised.get(4..).is_some_and(|rest| {
                // `Page 1` and `Page 1 of 4` (normalised `page1of4`).
                let digits =
                    |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_digit());
                digits(rest)
                    || rest
                        .split_once("of")
                        .is_some_and(|(page, total)| digits(page) && digits(total))
            }))
}

/// Walk the body's table rows in document order, feeding each to
/// [`RevaluationTable`]. Comments and raw-text elements (script/
/// style/title/textarea) are text, never rows: a commented-out or
/// scripted table must not invent revaluation records, and a
/// textarea/select/input value is a form control, never stored
/// data. No anchored header anywhere is a layout error, never a
/// silent empty list.
fn parse_real_table(html: &str) -> ErpResult<Vec<RecordRow>> {
    let bytes = html.as_bytes();
    let lower = html.to_ascii_lowercase();
    let mut table = RevaluationTable {
        labels: None,
        header_texts: Vec::new(),
        found_header: false,
        rows: Vec::new(),
        fields: 0,
        depth: 0,
        header_depth: 0,
    };
    let mut row: Option<RowBuilder> = None;
    let mut cell: Option<CellBuilder> = None;
    // Inside a `<select>`, option text is a form control's choice
    // list, not rendered record data: none of it is stored.
    let mut in_select = false;
    let mut index = 0;
    while index < bytes.len() {
        if bytes.get(index) != Some(&b'<') {
            let end = lower
                .get(index..)
                .and_then(|tail| tail.find('<'))
                .map_or(bytes.len(), |offset| index + offset);
            if let (Some(builder), Some(text)) = (&mut cell, html.get(index..end))
                && !in_select
            {
                builder.push_text(text);
            }
            index = end;
            continue;
        }
        if lower
            .get(index..)
            .is_some_and(|tail| tail.starts_with("<!--"))
        {
            // `<!-->`, `<!--->` and `--!>` all end a comment in HTML;
            // an unterminated comment swallows the rest, as in HTML.
            let rest = lower.get(index + 4..).unwrap_or_default();
            if rest.starts_with('>') {
                index += 5;
            } else if rest.starts_with("->") {
                index += 6;
            } else {
                let end = [rest.find("-->"), rest.find("--!>")]
                    .into_iter()
                    .flatten()
                    .min();
                match end {
                    Some(end) => {
                        let closer = if rest.get(end..).is_some_and(|t| t.starts_with("--!>")) {
                            4
                        } else {
                            3
                        };
                        index += 4 + end + closer;
                    }
                    None => break,
                }
            }
            continue;
        }
        let Some(tag_end) = tag_end(bytes, index) else {
            break;
        };
        let inner = html.get(index + 1..tag_end).unwrap_or_default();
        let (closing, name) = tag_name(inner);
        if !closing
            && matches!(
                name.as_str(),
                "script" | "style" | "title" | "textarea" | "template" | "noscript"
            )
        {
            // Raw-text content is text until its closing tag; resume
            // at that tag so the loop consumes it as a plain close.
            // A textarea's content is a form value, never cell data.
            match find_raw_close(&lower, tag_end, &name) {
                Some(close) => index = close,
                None => break,
            }
            continue;
        }
        match (closing, name.as_str()) {
            (false, "tr") => {
                finish_cell(&mut row, &mut cell);
                finish_row(&mut table, &mut row)?;
                row = Some(RowBuilder::default());
                in_select = false;
            }
            (true, "tr") => {
                finish_cell(&mut row, &mut cell);
                finish_row(&mut table, &mut row)?;
                in_select = false;
            }
            (false, "td" | "th") => {
                if row.is_none() {
                    row = Some(RowBuilder::default());
                }
                finish_cell(&mut row, &mut cell);
                cell = Some(CellBuilder {
                    text: String::new(),
                    header: name == "th",
                    colspan: parse_span(inner, "colspan"),
                    rowspan: parse_span(inner, "rowspan"),
                    oversized: false,
                });
                in_select = false;
            }
            (true, "td" | "th") => {
                finish_cell(&mut row, &mut cell);
                in_select = false;
            }
            (false, "table") => table.on_table_start(),
            (true, "table") => {
                finish_cell(&mut row, &mut cell);
                finish_row(&mut table, &mut row)?;
                table.on_table_end();
                in_select = false;
            }
            (false, "select") => in_select = true,
            (true, "select") => in_select = false,
            (false, "br" | "div" | "p" | "li") => {
                if let Some(builder) = &mut cell {
                    builder.push_text(" ");
                }
            }
            // `input` (hidden viewstate, radios, submit buttons),
            // `option` and every other tag contribute no stored
            // text: attribute values are never cell data, so no
            // token, href or control value can reach the cache.
            _ => {}
        }
        index = tag_end + 1;
    }
    finish_cell(&mut row, &mut cell);
    finish_row(&mut table, &mut row)?;
    if table.found_header {
        Ok(table.rows)
    } else {
        Err(ErpError::layout(
            PAGE,
            "no revaluation table header (revaluation/course/subject beside status/marks/applied-on) found",
        ))
    }
}

#[derive(Default)]
struct RowBuilder {
    cells: Vec<Cell>,
    /// More cells than the per-row cap: the row was cut, so it must
    /// not anchor a table or be stored as if complete.
    truncated: bool,
}

struct CellBuilder {
    text: String,
    header: bool,
    colspan: usize,
    rowspan: usize,
    oversized: bool,
}

impl CellBuilder {
    fn push_text(&mut self, raw: &str) {
        if self.oversized {
            return;
        }
        if self.text.len() + raw.len() > MAX_ATTR_VALUE_BYTES {
            self.oversized = true;
            return;
        }
        self.text.push_str(&decode_entities(raw));
    }

    fn finish(self) -> Cell {
        Cell {
            // Rendered text: whitespace runs (including the spaces
            // block tags contributed) collapse to single spaces.
            text: self.text.split_whitespace().collect::<Vec<_>>().join(" "),
            header: self.header,
            colspan: self.colspan,
            rowspan: self.rowspan,
            oversized: self.oversized,
        }
    }
}

fn finish_cell(row: &mut Option<RowBuilder>, cell: &mut Option<CellBuilder>) {
    if let Some(builder) = cell.take() {
        let row = row.get_or_insert_with(RowBuilder::default);
        if row.cells.len() < MAX_CELLS_PER_ROW {
            row.cells.push(builder.finish());
        } else {
            row.truncated = true;
        }
    }
}

fn finish_row(table: &mut RevaluationTable, row: &mut Option<RowBuilder>) -> ErpResult<()> {
    if let Some(row) = row.take() {
        table.on_row(&row.cells, row.truncated)?;
    }
    Ok(())
}

/// Offset of `</name` at a tag delimiter at/after `from` in the
/// ASCII-lowercased body (`</scriptx>` is script text, not a close).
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

/// Offset of the `>` closing the tag starting at `start`, skipping
/// `>` inside quoted attribute values; `None` when it never closes.
fn tag_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (offset, byte) in bytes.get(start..)?.iter().enumerate() {
        match quote {
            Some(open) if *byte == open => quote = None,
            Some(_) => {}
            None if matches!(*byte, b'"' | b'\'') => quote = Some(*byte),
            None if *byte == b'>' => return Some(start + offset),
            None => {}
        }
    }
    None
}

/// `(is_closing, lowercased name)` for a tag's inner text. A stray
/// `<` in text yields an empty name and is ignored by the caller.
fn tag_name(inner: &str) -> (bool, String) {
    let inner = inner.trim_start();
    let (closing, rest) = match inner.strip_prefix('/') {
        Some(rest) => (true, rest.trim_start()),
        None => (false, inner),
    };
    let name: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase();
    (closing, name)
}

/// `colspan` value from a cell tag's attributes, read at an
/// attribute position (the same word inside a quoted value is not
/// an attribute); absent/malformed reads as 1.
fn parse_span(inner: &str, attr: &str) -> usize {
    let bytes = inner.as_bytes();
    let mut quote: Option<u8> = None;
    let mut index = 0;
    while index < bytes.len() {
        match quote {
            Some(open) if bytes.get(index) == Some(&open) => quote = None,
            Some(_) => {}
            None if matches!(bytes.get(index), Some(b'"' | b'\'')) => {
                quote = bytes.get(index).copied();
            }
            None => {
                let at_name = inner
                    .get(index..index + attr.len())
                    .is_some_and(|word| word.eq_ignore_ascii_case(attr));
                let before_ok = index == 0
                    || bytes
                        .get(index - 1)
                        .is_some_and(|b| b.is_ascii_whitespace() || *b == b'/');
                // The name must end here: `colspanfoo` is another
                // attribute, and must not shadow a real `colspan`
                // later in the tag by returning 1 early.
                let after_ok = bytes
                    .get(index + attr.len())
                    .is_none_or(|b| b.is_ascii_whitespace() || matches!(b, b'=' | b'/' | b'>'));
                if at_name && before_ok && after_ok {
                    let rest = inner.get(index + attr.len()..).unwrap_or_default();
                    let Some(rest) = rest.trim_start().strip_prefix('=') else {
                        return 1;
                    };
                    let digits: String = rest
                        .trim_start()
                        .trim_start_matches(['"', '\''])
                        .trim_start()
                        .chars()
                        .take_while(char::is_ascii_digit)
                        .collect();
                    return digits.parse().unwrap_or(1);
                }
            }
        }
        index += 1;
    }
    1
}

/// Decode the entities a rendered cell can carry, exactly once
/// (`&amp;lt;` stays the literal text `&lt;`). Unknown entities are
/// kept verbatim rather than dropped.
fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find('&') {
        out.push_str(rest.get(..pos).unwrap_or_default());
        let tail = rest.get(pos..).unwrap_or_default();
        let decoded = tail
            .get(1..)
            .and_then(|after| {
                after
                    .find(';')
                    .filter(|end| *end <= 10)
                    .map(|end| (after, end))
            })
            .and_then(|(after, end)| {
                let entity = after.get(..end)?;
                let ch = match entity {
                    "amp" => '&',
                    "lt" => '<',
                    "gt" => '>',
                    "quot" => '"',
                    "apos" => '\'',
                    "nbsp" => ' ',
                    _ => {
                        let code = entity.strip_prefix('#')?;
                        let value = match code.strip_prefix(['x', 'X']) {
                            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                            None => code.parse().ok()?,
                        };
                        char::from_u32(value)?
                    }
                };
                Some((ch, end + 2))
            });
        match decoded {
            Some((ch, consumed)) => {
                out.push(ch);
                rest = tail.get(consumed..).unwrap_or_default();
            }
            None => {
                out.push('&');
                rest = tail.get(1..).unwrap_or_default();
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_row_naming_course_and_revaluation_is_not_a_header() {
        let html = "<table><tr><th>Course</th><th>Revaluation Status</th></tr>\
                    <tr><td>Revaluation of Course Mock</td><td>Approved</td></tr>\
                    <tr><td>Mock Course</td><td>Pending</td></tr></table>";
        let data = parse_revaluation_details(html, 0).expect("parses");
        assert_eq!(data.rows.len(), 2);
        assert_eq!(data.rows[0].status.as_deref(), Some("Approved"));
    }

    #[test]
    fn credential_column_is_never_stored() {
        let html = "<table><tr><th>Course</th><th>Status</th><th>Password</th></tr>\
                    <tr><td>Mock Course</td><td>Pending</td><td>invented-secret</td></tr></table>";
        let data = parse_revaluation_details(html, 0).expect("parses");
        assert_eq!(data.rows.len(), 1);
        assert!(
            data.rows[0]
                .fields
                .iter()
                .all(|field| !field.value.contains("invented-secret"))
        );
    }
}
