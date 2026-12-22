//! OD records parser (Academic > Attendance Management, read side
//! only). Real check (22 Dec 2026, docs/ERP-REAL-CHECK-2026-12-22.md):
//! that menu is **only the OD Apply form** — it carries no attendance
//! data, and applying for OD is a write that never happens here (no
//! submit, no payment, nothing is ever sent). This parser only reads
//! records/status if the page prints them.
//!
//! Extraction is header-anchored on the real record table: a header
//! row naming a Status column beside at least one OD-context column
//! (From/To date, Reason, application id, a date column) fixes the
//! column indices, so column order, extra columns and surrounding
//! page chrome do not matter. Columns beyond status were never
//! verified against a populated table, so every typed column is
//! optional (`None` when absent/blank, never invented) and unmapped
//! columns ride verbatim in `extra`; serial-number and action
//! columns are table furniture and are dropped, never stored.
//!
//! A page that is only the apply form (OD Apply title, a form, and
//! From/To/Reason field labels, with no record-table header) is a
//! recognised page with no records printed: legitimately empty, not
//! drift. But a header-like row that almost anchors (a Status column
//! with no OD context, or From/To/Reason with no Status) is drift —
//! it must fail loudly rather than let the form signature read the
//! page as "no records" and silently lose them. A body with neither
//! the table header nor the form signature (login, session-expired,
//! another page) is likewise layout drift, never a silent empty.
//! Bodies carrying the mock marker still parse through the mock
//! fixture format (fallback for the fixture suite).

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{MAX_BODY_BYTES, MAX_ROWS, PageBudget, mock_rows, short};
use crate::types::{LabelValue, OdRecord, OdRecordsData};

pub const PAGE: &str = "od_records";

pub fn parse_od_records(html: &str, fetched_at_unix: u64) -> ErpResult<OdRecordsData> {
    if html.contains("MOCK FIXTURE") {
        parse_mock_od_records(html, fetched_at_unix)
    } else {
        parse_real_od_records(html, fetched_at_unix)
    }
}

/// Mock-fixture extraction (fallback; see module docs).
fn parse_mock_od_records(html: &str, fetched_at_unix: u64) -> ErpResult<OdRecordsData> {
    let mut budget = PageBudget::new();
    let mut records = Vec::new();
    for row in mock_rows(PAGE, html, "od-record", &mut budget)? {
        let record = OdRecord {
            id: row.opt_string("id"),
            from_date: row.opt_string("from-date"),
            to_date: row.opt_string("to-date"),
            reason: row.opt_string("reason"),
            status: row.opt_string("status"),
            extra: row.fields(PAGE, &mut budget)?,
        };
        // Every column is individually optional (unverified beyond
        // status), but a row carrying none of them — and no generic
        // fields either — is a blank card, i.e. drift, not a record
        // (same rule as generic record rows).
        if record.id.is_none()
            && record.from_date.is_none()
            && record.to_date.is_none()
            && record.reason.is_none()
            && record.status.is_none()
            && record
                .extra
                .iter()
                .all(|field| field.value.trim().is_empty())
        {
            return Err(ErpError::layout(PAGE, "mock od-record row has no data"));
        }
        records.push(record);
    }
    Ok(OdRecordsData {
        records,
        fetched_at_unix,
    })
}

// ---------------------------------------------------------------------------
// Real-table extraction (header-anchored; see module docs).
// ---------------------------------------------------------------------------

/// Column indices fixed by one OD record-table header row, plus the
/// verbatim header labels (the `extra` labels for unmapped columns).
struct OdColumns {
    headers: Vec<String>,
    id: Option<usize>,
    from_date: Option<usize>,
    to_date: Option<usize>,
    reason: Option<usize>,
    status: usize,
}

/// Header text reduced to lowercase alphanumerics, so `From Date`,
/// `From&nbsp;Date` and `From-Date` all anchor on the same name.
fn norm_header(cell: &str) -> String {
    cell.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn find_col(norms: &[String], taken: &[usize], pred: impl Fn(&str) -> bool) -> Option<usize> {
    norms
        .iter()
        .enumerate()
        .find(|(idx, norm)| !taken.contains(idx) && pred(norm))
        .map(|(idx, _)| idx)
}

fn is_status(norm: &str) -> bool {
    norm.contains("status") || norm == "approval" || norm == "state"
}

fn is_from(norm: &str) -> bool {
    matches!(
        norm,
        "fromdate" | "datefrom" | "from" | "startdate" | "odfromdate" | "leavefrom" | "fromdt"
    )
}

fn is_to(norm: &str) -> bool {
    matches!(
        norm,
        "todate" | "dateto" | "to" | "enddate" | "odtodate" | "leaveto" | "todt"
    )
}

fn is_reason(norm: &str) -> bool {
    matches!(
        norm,
        "reason" | "odreason" | "purpose" | "remarks" | "remark"
    )
}

fn is_id(norm: &str) -> bool {
    matches!(
        norm,
        "id" | "odid"
            | "applicationid"
            | "applicationno"
            | "applicationnumber"
            | "requestid"
            | "requestno"
            | "refno"
            | "referenceno"
    )
}

/// A date column that is not a typed From/To (Applied On, a lone
/// Date): OD context for anchoring, verbatim `extra` for the value —
/// its exact meaning is unverified, so it is never promoted to a
/// typed date.
fn is_date_context(norm: &str) -> bool {
    matches!(
        norm,
        "date"
            | "oddate"
            | "leavedate"
            | "appliedon"
            | "applieddate"
            | "applicationdate"
            | "applydate"
    )
}

/// Serial-number and action columns are table furniture: dropped,
/// never stored (an action cell is a button, not record data, and
/// this parser is read-only — nothing here is ever clicked).
fn is_furniture(norm: &str) -> bool {
    matches!(
        norm,
        "" | "srno"
            | "sno"
            | "serialno"
            | "serialnumber"
            | "no"
            | "index"
            | "action"
            | "actions"
            | "edit"
            | "delete"
            | "view"
            | "apply"
            | "operation"
            | "operations"
            | "pay"
            | "paynow"
    ) || norm.contains("action")
}

/// A header row anchors the OD record table only when it names a
/// Status column beside at least one OD-context column, at distinct
/// indices. A lone Status header (some other grid) never anchors.
fn od_columns(cells: &[String]) -> Option<OdColumns> {
    let norms: Vec<String> = cells.iter().map(|c| norm_header(c)).collect();
    let status = find_col(&norms, &[], is_status)?;
    let mut taken = vec![status];
    let from_date = find_col(&norms, &taken, is_from);
    taken.extend(from_date);
    let to_date = find_col(&norms, &taken, is_to);
    taken.extend(to_date);
    let reason = find_col(&norms, &taken, is_reason);
    taken.extend(reason);
    let id = find_col(&norms, &taken, is_id);
    taken.extend(id);
    let context = from_date.is_some()
        || to_date.is_some()
        || reason.is_some()
        || id.is_some()
        || find_col(&norms, &taken, is_date_context).is_some();
    if !context {
        return None;
    }
    Some(OdColumns {
        headers: cells.to_vec(),
        id,
        from_date,
        to_date,
        reason,
        status,
    })
}

/// A row that looks like an OD record header but does not anchor
/// (Status with no OD context, or From/To/Reason with no Status).
/// Its presence blocks the form-only empty read: records may be
/// printed under a drifted header, and failing loudly beats
/// silently reporting none. Form-layout rows (a label beside its
/// input, two non-empty cells at most) are not header-like, except
/// a Status label beside a value, which an apply form has no
/// business printing.
fn is_unanchored_header(cells: &[String]) -> bool {
    let norms: Vec<String> = cells.iter().map(|c| norm_header(c)).collect();
    let non_empty = norms.iter().filter(|n| !n.is_empty()).count();
    let has_status = norms.iter().any(|n| is_status(n));
    if has_status && non_empty >= 2 {
        return true;
    }
    if non_empty < 3 {
        return false;
    }
    let has_from = norms.iter().any(|n| is_from(n));
    let has_to = norms.iter().any(|n| is_to(n));
    let has_reason = norms.iter().any(|n| is_reason(n));
    let has_date = norms.iter().any(|n| is_date_context(n));
    (has_from && has_to) || (has_reason && (has_from || has_to || has_date))
}

fn parse_real_od_records(html: &str, fetched_at_unix: u64) -> ErpResult<OdRecordsData> {
    if html.len() > MAX_BODY_BYTES {
        return Err(ErpError::layout(
            PAGE,
            format!("body exceeds {MAX_BODY_BYTES} byte parser cap"),
        ));
    }
    let mut columns: Option<OdColumns> = None;
    let mut anchored = false;
    let mut unanchored_header = false;
    let mut records: Vec<OdRecord> = Vec::new();
    for event in table_events(html)? {
        match event {
            TableEvent::TableStart => columns = None,
            TableEvent::Row(cells) => {
                if let Some(cols) = od_columns(&cells) {
                    columns = Some(cols);
                    anchored = true;
                    continue;
                }
                if is_unanchored_header(&cells) {
                    // A drifted record header ends the current table's
                    // rows too: what follows is not read under the
                    // old columns.
                    unanchored_header = true;
                    columns = None;
                    continue;
                }
                if let Some(cols) = &columns {
                    if records.len() >= MAX_ROWS {
                        return Err(ErpError::layout(
                            PAGE,
                            format!(
                                "more than {MAX_ROWS} rows on one page — refusing unbounded parse"
                            ),
                        ));
                    }
                    if let Some(record) = parse_od_row(&cells, cols)? {
                        records.push(record);
                    }
                }
            }
        }
    }
    if anchored {
        return Ok(OdRecordsData {
            records,
            fetched_at_unix,
        });
    }
    if unanchored_header {
        return Err(ErpError::layout(
            PAGE,
            "OD record header without a Status + OD-context anchor (unrecognised OD layout)",
        ));
    }
    if is_od_apply_form(html) {
        // The verified real page: the apply form alone, no record
        // table printed. Recognised and legitimately empty — the
        // form is never submitted from here.
        return Ok(OdRecordsData {
            records: Vec::new(),
            fetched_at_unix,
        });
    }
    Err(ErpError::layout(
        PAGE,
        "no OD record-table header and no OD Apply form (unrecognised OD layout)",
    ))
}

/// The OD Apply form signature: an OD title, a `<form>`, and the
/// From/To/Reason field labels in the visible text. A login page
/// (password/captcha) never matches, and neither does a bare menu
/// link to OD Apply on some other page — the field labels must be
/// printed, not just the nav entry.
fn is_od_apply_form(html: &str) -> bool {
    let lower = html.to_ascii_lowercase();
    if !lower.contains("<form")
        || lower.contains("type=\"password\"")
        || lower.contains("type='password'")
        || lower.contains("type=password")
        || lower.contains("captcha")
    {
        return false;
    }
    let visible = norm_header(&cell_text(html));
    let title = visible.contains("odapply")
        || visible.contains("ondutyapply")
        || visible.contains("applyforod")
        || visible.contains("applyod");
    let from = ["fromdate", "datefrom", "startdate", "leavefrom", "odfrom"]
        .iter()
        .any(|label| visible.contains(label));
    let to = ["todate", "dateto", "enddate", "leaveto", "odto"]
        .iter()
        .any(|label| visible.contains(label));
    let reason = ["reason", "purpose", "remarks"]
        .iter()
        .any(|label| visible.contains(label));
    title && from && to && reason
}

/// One data row under an OD header; `None` for table furniture
/// (blank spacer rows, merged title / "no records" rows, rows
/// carrying only a serial number or an action button). A row
/// narrower than the header, or with non-empty cells beyond it, is
/// column drift and fails loudly — silently shifting values into
/// the wrong typed column would corrupt the record.
fn parse_od_row(cells: &[String], cols: &OdColumns) -> ErpResult<Option<OdRecord>> {
    if is_filler_row(cells) {
        return Ok(None);
    }
    if cells.len() < cols.headers.len() {
        return Err(ErpError::layout(
            PAGE,
            format!(
                "OD row has {} cells, header needs {}: {:?}",
                cells.len(),
                cols.headers.len(),
                short(&cells.join(" | "))
            ),
        ));
    }
    if cells
        .get(cols.headers.len()..)
        .unwrap_or_default()
        .iter()
        .any(|c| !c.is_empty())
    {
        return Err(ErpError::layout(
            PAGE,
            format!(
                "OD row has cells beyond the {}-column header: {:?}",
                cols.headers.len(),
                short(&cells.join(" | "))
            ),
        ));
    }
    let text = |idx: Option<usize>| -> Option<String> {
        idx.and_then(|i| cells.get(i))
            .filter(|c| !c.is_empty() && !matches!(c.as_str(), "-" | "–" | "—"))
            .cloned()
    };
    let mapped = [
        Some(cols.status),
        cols.id,
        cols.from_date,
        cols.to_date,
        cols.reason,
    ];
    let mut extra = Vec::new();
    for (idx, header) in cols.headers.iter().enumerate() {
        if mapped.contains(&Some(idx)) || is_furniture(&norm_header(header)) {
            continue;
        }
        if let Some(value) = text(Some(idx)) {
            extra.push(LabelValue {
                label: header.clone(),
                value,
            });
        }
    }
    let record = OdRecord {
        id: text(cols.id),
        from_date: text(cols.from_date).map(|d| normalise_date(&d)),
        to_date: text(cols.to_date).map(|d| normalise_date(&d)),
        reason: text(cols.reason),
        status: text(Some(cols.status)),
        extra,
    };
    if record.id.is_none()
        && record.from_date.is_none()
        && record.to_date.is_none()
        && record.reason.is_none()
        && record.status.is_none()
        && record.extra.is_empty()
    {
        // Only serial/action/dash cells: furniture, not a record
        // (and not drift — real grids print such spacer rows).
        return Ok(None);
    }
    Ok(Some(record))
}

/// Blank rows, merged one-cell rows (title, "No records found") and
/// repeated-cell rows are table furniture, not records.
fn is_filler_row(cells: &[String]) -> bool {
    let distinct: Vec<&String> = cells.iter().filter(|c| !c.is_empty()).collect();
    if distinct.len() <= 1
        || distinct
            .first()
            .is_some_and(|first| distinct.iter().all(|c| c == first))
    {
        return true;
    }
    let joined = norm_header(&distinct.iter().map(|c| c.as_str()).collect::<String>());
    distinct.len() <= 2
        && (joined.contains("norecords")
            || joined.contains("nodata")
            || joined.contains("notfound")
            || joined.contains("norecordfound"))
}

/// `DD-MM-YYYY` / `DD/MM/YYYY` to ISO; anything else stays verbatim
/// (the type's contract: ISO when parseable, else raw ERP text).
/// Status and reason are never rewritten at all.
fn normalise_date(raw: &str) -> String {
    let parts: Vec<&str> = raw.split(['-', '/']).collect();
    if parts.len() == 3 {
        let nums: Option<Vec<u32>> = parts.iter().map(|p| p.trim().parse().ok()).collect();
        if let Some(nums) = nums
            && let [a, b, c] = nums.as_slice()
        {
            let (a, b, c) = (*a, *b, *c);
            if a >= 1970 && (1..=12).contains(&b) && (1..=31).contains(&c) {
                return format!("{a:04}-{b:02}-{c:02}");
            }
            if c >= 1970 && (1..=12).contains(&b) && (1..=31).contains(&a) {
                return format!("{c:04}-{b:02}-{a:02}");
            }
        }
    }
    raw.to_string()
}

enum TableEvent {
    TableStart,
    Row(Vec<String>),
}

/// `<table>` starts and `<tr>` cell-text rows in document order.
/// Plain scanning (no HTML dependency in this crate): tag names match
/// ASCII-case-insensitively, `>` inside quoted attributes does not
/// end a tag, comments/scripts are skipped, cell text has inner tags
/// stripped and entities decoded. A new table resets the caller's
/// column mode, so an unrelated table's rows never inherit the OD
/// columns. Nested tables inside a cell are not unfolded — the outer
/// row ends at the first `</tr>`, which header anchoring then judges.
/// More than [`MAX_ROWS`] table rows on one page is refused rather
/// than materialised.
fn table_events(html: &str) -> ErpResult<Vec<TableEvent>> {
    let lower = html.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut events = Vec::new();
    let mut rows = 0usize;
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
            ("script" | "style", false) => {
                let close = format!("</{name}");
                i = lower
                    .get(start..)
                    .unwrap_or_default()
                    .find(&close)
                    .map_or(bytes.len(), |end| start + end);
            }
            ("table", false) => {
                events.push(TableEvent::TableStart);
                i = tag_end(html, start).map_or(bytes.len(), |end| end + 1);
            }
            ("tr", false) => {
                let Some(open_end) = tag_end(html, start) else {
                    break;
                };
                rows += 1;
                if rows > MAX_ROWS {
                    return Err(ErpError::layout(
                        PAGE,
                        format!("more than {MAX_ROWS} rows on one page — refusing unbounded parse"),
                    ));
                }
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
                events.push(TableEvent::Row(row_cells(
                    html.get(body_start..body_end).unwrap_or_default(),
                    lower.get(body_start..body_end).unwrap_or_default(),
                )));
                i = body_end;
            }
            _ => {
                i = start + 1;
            }
        }
    }
    Ok(events)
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

/// Cell texts of one row body; `colspan` repeats the cell so column
/// indices stay aligned with the header. Capped: a row wider than
/// any real record table is drift the caller rejects via its length.
fn row_cells(body: &str, lower: &str) -> Vec<String> {
    const MAX_CELLS: usize = 64;
    let mut cells = Vec::new();
    let mut i = 0;
    while i < lower.len() && cells.len() < MAX_CELLS {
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
        let span = colspan(lower.get(start..open_end).unwrap_or_default());
        let cell_start = open_end + 1;
        // Cell ends at its close tag or the next cell/row tag.
        let mut cell_end = lower.len();
        let mut j = cell_start;
        while j < lower.len() {
            let Some(rel) = lower.get(j..).unwrap_or_default().find('<') else {
                break;
            };
            let tag_at = j + rel;
            let (inner, inner_closing) = tag_name(lower, tag_at);
            if (inner_closing && (inner == "td" || inner == "th" || inner == "tr"))
                || (!inner_closing && (inner == "td" || inner == "th" || inner == "tr"))
            {
                cell_end = tag_at;
                break;
            }
            j = tag_at + 1;
        }
        let text = cell_text(body.get(cell_start..cell_end).unwrap_or_default());
        for _ in 0..span.min(MAX_CELLS - cells.len()) {
            cells.push(text.clone());
        }
        i = cell_end;
    }
    cells
}

fn colspan(tag_lower: &str) -> usize {
    let Some(pos) = tag_lower.find("colspan") else {
        return 1;
    };
    let rest = tag_lower
        .get(pos + "colspan".len()..)
        .unwrap_or_default()
        .trim_start();
    let Some(rest) = rest.strip_prefix('=') else {
        return 1;
    };
    let rest = rest.trim_start().trim_start_matches(['"', '\'']);
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse::<usize>().unwrap_or(1).clamp(1, 64)
}

/// Visible text of a fragment: tags stripped, entities decoded,
/// whitespace (including `&nbsp;`) collapsed to single spaces.
fn cell_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut i = 0;
    while i < html.len() {
        match html.get(i..).unwrap_or_default().chars().next() {
            Some('<') => {
                i = tag_end(html, i).map_or(html.len(), |end| end + 1);
                out.push(' ');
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

    #[test]
    fn blank_od_row_is_drift_not_a_record() {
        for html in [
            "<!-- MOCK FIXTURE --><tr data-mock-row=\"od-record\">",
            "<!-- MOCK FIXTURE --><tr data-mock-row=\"od-record\" data-status=\"  \" \
             data-fields=\"Applied On=\">",
        ] {
            assert!(parse_od_records(html, 0).is_err(), "{html} must fail");
        }
        // Status alone, or generic fields alone, is a real record.
        for html in [
            "<!-- MOCK FIXTURE --><tr data-mock-row=\"od-record\" data-status=\"Pending\">",
            "<!-- MOCK FIXTURE --><tr data-mock-row=\"od-record\" \
             data-fields=\"Applied On=2026-12-01\">",
        ] {
            let data = parse_od_records(html, 0).expect("record parses");
            assert_eq!(data.records.len(), 1);
        }
    }

    #[test]
    fn form_only_page_is_empty_and_unanchored_header_is_drift() {
        let form = "<html><body><h3>OD Apply</h3><form method=\"post\">\
                    <label>From Date</label><input type=\"date\">\
                    <label>To Date</label><input type=\"date\">\
                    <label>Reason</label><textarea></textarea>\
                    <button type=\"submit\">Submit</button></form></body></html>";
        let data = parse_od_records(form, 0).expect("form-only page parses empty");
        assert!(data.records.is_empty());
        // Same form plus a Status-only grid: records may be printed
        // under a drifted header — never read as empty.
        let drifted = format!(
            "{form}<table><tr><th>Sr. No.</th><th>Status</th></tr>\
             <tr><td>1</td><td>Approved</td></tr></table>"
        );
        assert!(parse_od_records(&drifted, 0).is_err());
    }
}
