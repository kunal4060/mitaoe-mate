//! Fees parser (Fees Details tab via Student Complete Detail,
//! read-only; the hostel ledger reuses it via `hostel_fees`). Two real
//! shapes (22 Dec 2026, docs/REAL-STRUCTURE-ANALYSIS-22DEC.md), no
//! assumption header and no summary on either:
//!
//! * Shape A (Student Complete Detail > Fees Details), exact 10
//!   columns: Academic Year | Semester | Fees Type | Receipt Date |
//!   Receipt No | Actual Fees | Paid | Fees Outstanding | Excess
//!   Fees | Cancelled. Receipt No is a link cell — its text is
//!   stored, its href never is. Cancelled is stored verbatim.
//! * Shape B (earlier check): Applied / Paid / Excess / Outstanding
//!   Amount columns (bare or `… Amount` prints), no receipt columns.
//!
//! Kunal's decision: fees are READ-ONLY DISPLAY. No payment in the
//! app (like Vitap Mate) — payment pages are never navigated or
//! parsed, and no gateway or pay action exists here.
//!
//! Extraction is anchored on EXACT normalised header names, never
//! substring matching: silent money corruption is the worst failure
//! here, and a substring anchor lets `Paid Date` hijack the Paid
//! amount column or a `Receipt …` column pose as an amount. Shape A
//! anchors only when all ten exact headers are present — any
//! A-specific header (`Actual Fees`, `Receipt No`, `Cancelled`, …)
//! without the full set is layout drift, never a partial parse that
//! silently drops the Cancelled flag. Shape B anchors on its four
//! exact amount headers. Extra columns (Sr. No., a Pay button, …)
//! and column order do not matter; unmapped columns — payment
//! affordances included — are dropped, never stored. A duplicated
//! mapped header is ambiguous and anchors nothing. A second
//! exact-anchored table (Due Date / Fine / Amount Due) supplies the
//! read-only instalment schedule when the page prints one. Rupee
//! prints (`1,10,000.00`, `₹…`) convert to paise exactly;
//! `-`/`Nil` in an amount cell is the ERP's zero. A Total footer
//! row is table furniture, never a data row. Bodies carrying the
//! mock marker still parse through the mock fixture format
//! (fallback for the fixture suite); a body with neither the marker
//! nor a recognised shape is layout drift, never a silent empty
//! ledger.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{MAX_BODY_BYTES, MAX_ROWS, PageBudget, mock_rows, short};
use crate::types::{FeeInstallment, FeeKind, FeeRow, FeeStatus};

pub const PAGE: &str = "fees";

pub fn parse_fees(html: &str, fetched_at_unix: u64) -> ErpResult<FeeStatus> {
    parse_fee_status(PAGE, FeeKind::Academic, html, fetched_at_unix)
}

/// Shared extraction for the academic and hostel ledgers; `page` names the
/// layout error, `kind` stamps the payload.
pub(crate) fn parse_fee_status(
    page: &str,
    kind: FeeKind,
    html: &str,
    fetched_at_unix: u64,
) -> ErpResult<FeeStatus> {
    if html.contains("MOCK FIXTURE") {
        parse_mock_fee_status(page, kind, html, fetched_at_unix)
    } else {
        parse_real_fee_status(page, kind, html, fetched_at_unix)
    }
}

/// Mock-fixture extraction (fallback; see module docs).
fn parse_mock_fee_status(
    page: &str,
    kind: FeeKind,
    html: &str,
    fetched_at_unix: u64,
) -> ErpResult<FeeStatus> {
    // One budget for both kinds: fee rows + instalments share the
    // page caps, they do not each get a fresh allowance.
    let mut budget = PageBudget::new();
    let mut rows = Vec::new();
    for row in mock_rows(page, html, "fee-row", &mut budget)? {
        let parsed = FeeRow {
            year: row.require(page, "year")?.to_string(),
            semester: row.opt_string("semester"),
            category: row.require(page, "category")?.to_string(),
            applied_paise: row.i64_field(page, "applied-paise")?,
            paid_paise: row.i64_field(page, "paid-paise")?,
            excess_paise: row.i64_field(page, "excess-paise")?,
            outstanding_paise: row.i64_field(page, "outstanding-paise")?,
            receipt_date: row
                .opt_string("receipt-date")
                .filter(|d| !d.trim().is_empty())
                .map(|d| normalise_date(d.trim())),
            receipt_no: row
                .opt_string("receipt-no")
                .filter(|n| !n.trim().is_empty()),
            cancelled: row.opt_string("cancelled").filter(|c| !c.trim().is_empty()),
        };
        validate_cancelled(page, parsed.cancelled.as_deref())?;
        // All four amount columns are magnitudes: a negative one is
        // column/sign drift, not a fee figure. Overpayment has its
        // own Excess column, so Outstanding never goes negative as a
        // credit figure either — a negative there beside a zero
        // Excess would read "cleared" off a drifted row.
        for (field, value) in [
            ("applied-paise", parsed.applied_paise),
            ("paid-paise", parsed.paid_paise),
            ("excess-paise", parsed.excess_paise),
            ("outstanding-paise", parsed.outstanding_paise),
        ] {
            if value < 0 {
                return Err(ErpError::layout(
                    page,
                    format!("data-{field} is negative: {value}"),
                ));
            }
        }
        rows.push(parsed);
    }
    let mut installments = Vec::new();
    for row in mock_rows(page, html, "fee-installment", &mut budget)? {
        let installment = FeeInstallment {
            label: row.opt_string("label"),
            due_date: row.opt_string("due-date"),
            fine_paise: row.opt_i64(page, "fine-paise")?,
            payable_paise: row.opt_i64(page, "payable-paise")?,
        };
        // Fine is a magnitude, like the fee-row columns above: a
        // negative fine is sign drift, and `is_cleared` treats any
        // fine <= 0 as no fine, so a sign-flipped fine beside a zero
        // payable would read "cleared" off a drifted row. Payable
        // stays signed (a negative amount due is a credit, as with
        // Balance/Total Due).
        if let Some(fine) = installment.fine_paise.filter(|fine| *fine < 0) {
            return Err(ErpError::layout(
                page,
                format!("data-fine-paise is negative: {fine}"),
            ));
        }
        // Each field is optional on its own, but an instalment with
        // none of them is column drift: stored, it renders as a blank
        // schedule line and `next_due_date`/`is_cleared` silently
        // ignore it, hiding the drift instead of failing loudly.
        // Zero fine/payable with no label or date is the same blank
        // line (a drifted grid's empty row): it carries no schedule
        // identity and nothing owed, yet `is_some` alone counted it
        // as data in the cache guard, so it could replace a real
        // ledger whose fee rows had vanished. A negative payable
        // alone is the same identity-less line (nothing owed, no
        // label/date to attach the credit to), so the bound is
        // <= 0, not == 0.
        if installment.label.is_none()
            && installment.due_date.is_none()
            && installment.fine_paise.is_none_or(|fine| fine == 0)
            && installment.payable_paise.is_none_or(|payable| payable <= 0)
        {
            return Err(ErpError::layout(
                page,
                "mock fee-installment row has no recognised fields",
            ));
        }
        installments.push(installment);
    }
    Ok(FeeStatus {
        kind,
        rows,
        installments,
        fetched_at_unix,
    })
}

// ---------------------------------------------------------------------------
// Real-table extraction (header-anchored; see module docs).
// ---------------------------------------------------------------------------

/// Column indices fixed by one fees header row.
#[derive(Clone, Copy)]
struct FeeColumns {
    year: Option<usize>,
    semester: Option<usize>,
    category: Option<usize>,
    applied: usize,
    paid: usize,
    excess: usize,
    outstanding: usize,
    receipt_date: Option<usize>,
    receipt_no: Option<usize>,
    cancelled: Option<usize>,
}

/// Column indices fixed by one instalment-schedule header row.
#[derive(Clone, Copy)]
struct InstallmentColumns {
    label: Option<usize>,
    due_date: Option<usize>,
    fine: Option<usize>,
    payable: Option<usize>,
}

#[derive(Clone, Copy)]
enum TableMode {
    None,
    Fees(FeeColumns),
    Installments(InstallmentColumns),
}

/// Header text reduced to lowercase alphanumerics, so spacing and
/// punctuation (`Outstanding&nbsp;Amount`, `Sr. No.`) do not matter
/// — but the reduced name must then match EXACTLY, never by
/// substring.
fn norm_header(cell: &str) -> String {
    cell.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Exact normalised-header lookup: `Some(Some(idx))` for exactly one
/// match across `names`, `Some(None)` for none, `None` for an
/// ambiguous duplicate (two `Paid Amount` columns, or both `Paid`
/// and `Paid Amount`) — ambiguity anchors nothing, because picking
/// the first money column by position is silent corruption.
fn exact_col(norms: &[String], names: &[&str]) -> Option<Option<usize>> {
    let mut found = None;
    for (idx, norm) in norms.iter().enumerate() {
        if names.contains(&norm.as_str()) {
            if found.is_some() {
                return None;
            }
            found = Some(idx);
        }
    }
    Some(found)
}

/// Headers that only shape A prints. Any one of them commits the
/// table to shape A: the full exact 10-column set must then be
/// present, so a drifted A table can never fall through to shape B
/// and silently drop Receipt/Cancelled.
const SHAPE_A_MARKERS: &[&str] = &[
    "feestype",
    "receiptdate",
    "receiptno",
    "actualfees",
    "feesoutstanding",
    "excessfees",
    "cancelled",
];

/// A header row anchors the fees table only as one of the two real
/// shapes, by exact normalised names (see module docs). A
/// Total/Paid/Balance summary header (which neither real shape
/// prints) never anchors; neither does a `Paid Date` / `Receipt …`
/// decoy beside the real amount columns.
fn fee_columns(cells: &[String]) -> Option<FeeColumns> {
    let norms: Vec<String> = cells.iter().map(|c| norm_header(c)).collect();
    if norms.iter().any(|n| SHAPE_A_MARKERS.contains(&n.as_str())) {
        // Shape A: all ten exact headers, each exactly once.
        return Some(FeeColumns {
            year: Some(exact_col(&norms, &["academicyear"])??),
            semester: Some(exact_col(&norms, &["semester"])??),
            category: Some(exact_col(&norms, &["feestype"])??),
            receipt_date: Some(exact_col(&norms, &["receiptdate"])??),
            receipt_no: Some(exact_col(&norms, &["receiptno"])??),
            applied: exact_col(&norms, &["actualfees"])??,
            paid: exact_col(&norms, &["paid"])??,
            outstanding: exact_col(&norms, &["feesoutstanding"])??,
            excess: exact_col(&norms, &["excessfees"])??,
            cancelled: Some(exact_col(&norms, &["cancelled"])??),
        });
    }
    // Shape B: the four exact amount headers (bare or `… Amount`),
    // plus exact optional identity columns. No guessing a category
    // or year out of unmapped cells.
    Some(FeeColumns {
        year: exact_col(&norms, &["academicyear", "year"])?,
        semester: exact_col(&norms, &["semester", "sem"])?,
        category: exact_col(
            &norms,
            &[
                "feecategory",
                "feetype",
                "category",
                "particulars",
                "particular",
                "feehead",
                "description",
            ],
        )?,
        applied: exact_col(&norms, &["appliedamount", "applied"])??,
        paid: exact_col(&norms, &["paidamount", "paid"])??,
        excess: exact_col(&norms, &["excessamount", "excess"])??,
        outstanding: exact_col(&norms, &["outstandingamount", "outstanding"])??,
        receipt_date: None,
        receipt_no: None,
        cancelled: None,
    })
}

/// The instalment schedule anchors on exact headers too: a Due Date
/// column, or an Instalment column beside a fine/payable column.
/// `Paid Date`, `Pay Now` and gateway columns match nothing here
/// and are dropped.
fn installment_columns(cells: &[String]) -> Option<InstallmentColumns> {
    let norms: Vec<String> = cells.iter().map(|c| norm_header(c)).collect();
    let due_date = exact_col(&norms, &["duedate"])?;
    let label = exact_col(
        &norms,
        &["installment", "instalment", "particular", "particulars"],
    )?;
    let fine = exact_col(&norms, &["fine", "fineamount", "latefee", "latefeeamount"])?;
    let payable = exact_col(
        &norms,
        &[
            "amountdue",
            "dueamount",
            "payable",
            "payableamount",
            "amountpayable",
            "installmentamount",
            "instalmentamount",
        ],
    )?;
    if due_date.is_none() && !(label.is_some() && (fine.is_some() || payable.is_some())) {
        return None;
    }
    Some(InstallmentColumns {
        label,
        due_date,
        fine,
        payable,
    })
}

/// The Cancelled flag's only observed domain is YES/NO (NO on every
/// real row). Stored verbatim; anything else is drift — guessing
/// whether an unknown flag voids the row would silently corrupt
/// the outstanding sum either way.
fn validate_cancelled(page: &str, cancelled: Option<&str>) -> ErpResult<()> {
    match cancelled {
        None => Ok(()),
        Some(flag)
            if flag.trim().eq_ignore_ascii_case("yes")
                || flag.trim().eq_ignore_ascii_case("no") =>
        {
            Ok(())
        }
        Some(flag) => Err(ErpError::layout(
            page,
            format!("Cancelled flag is not YES/NO: {:?}", short(flag)),
        )),
    }
}

fn parse_real_fee_status(
    page: &str,
    kind: FeeKind,
    html: &str,
    fetched_at_unix: u64,
) -> ErpResult<FeeStatus> {
    if html.len() > MAX_BODY_BYTES {
        return Err(ErpError::layout(
            page,
            format!("body exceeds {MAX_BODY_BYTES} byte parser cap"),
        ));
    }
    let mut mode = TableMode::None;
    let mut anchored = false;
    let mut table_index = 0usize;
    let mut fees_table: Option<usize> = None;
    let mut installment_table: Option<usize> = None;
    let mut rows: Vec<FeeRow> = Vec::new();
    let mut installments: Vec<FeeInstallment> = Vec::new();
    for event in table_events(page, html)? {
        match event {
            TableEvent::TableStart => {
                mode = TableMode::None;
                table_index += 1;
            }
            TableEvent::Row(cells, has_rowspan) => {
                if let Some(cols) = fee_columns(&cells) {
                    if has_rowspan {
                        return Err(ErpError::layout(
                            page,
                            "fees header row carries a rowspan cell",
                        ));
                    }
                    // A second ledger table would double-count
                    // every amount; a repeated header inside the
                    // same table (paging) is fine.
                    if fees_table.is_some_and(|first| first != table_index) {
                        return Err(ErpError::layout(
                            page,
                            "more than one fees table on the page — refusing to merge ledgers",
                        ));
                    }
                    fees_table = Some(table_index);
                    mode = TableMode::Fees(cols);
                    anchored = true;
                    continue;
                }
                if let Some(cols) = installment_columns(&cells) {
                    if has_rowspan {
                        return Err(ErpError::layout(
                            page,
                            "instalment header row carries a rowspan cell",
                        ));
                    }
                    if installment_table.is_some_and(|first| first != table_index) {
                        return Err(ErpError::layout(
                            page,
                            "more than one instalment table on the page — refusing to merge schedules",
                        ));
                    }
                    installment_table = Some(table_index);
                    mode = TableMode::Installments(cols);
                    continue;
                }
                if has_rowspan && !matches!(mode, TableMode::None) {
                    // A spanned money cell shifts the next row's
                    // amounts into the wrong columns.
                    return Err(ErpError::layout(
                        page,
                        "fees/instalment row carries a rowspan cell",
                    ));
                }
                if rows.len() + installments.len() >= MAX_ROWS {
                    return Err(ErpError::layout(
                        page,
                        format!("more than {MAX_ROWS} rows on one page — refusing unbounded parse"),
                    ));
                }
                match mode {
                    TableMode::None => {}
                    TableMode::Fees(cols) => {
                        if let Some(row) = parse_fee_row(page, &cells, cols)? {
                            rows.push(row);
                        }
                    }
                    TableMode::Installments(cols) => {
                        if let Some(inst) = parse_installment_row(page, &cells, cols)? {
                            installments.push(inst);
                        }
                    }
                }
            }
        }
    }
    if !anchored {
        return Err(ErpError::layout(
            page,
            "no recognised fees header row (shape A exact 10 columns, or shape B Applied/Paid/Excess/Outstanding Amount)",
        ));
    }
    Ok(FeeStatus {
        kind,
        rows,
        installments,
        fetched_at_unix,
    })
}

/// One data row under a fees header; `None` for title/footnote/total
/// rows that ride inside the table. Neither real shape prints a
/// summary, so a Total footer row is never a fee row and never
/// stored as one.
fn parse_fee_row(page: &str, cells: &[String], cols: FeeColumns) -> ErpResult<Option<FeeRow>> {
    if is_filler_row(cells) {
        return Ok(None);
    }
    // A Total label in any identity column (year/semester/category)
    // is a footer, wherever the label sits — checked before the
    // amounts, whose footer cells may be blank or summed. Exact, so
    // a category literally named "Total Fee" still parses.
    for idx in [cols.year, cols.semester, cols.category]
        .into_iter()
        .flatten()
    {
        if let Some(cell) = cells.get(idx)
            && matches!(
                norm_header(cell).as_str(),
                "total" | "grandtotal" | "totalamount"
            )
        {
            return Ok(None);
        }
    }
    // Every mapped column must be present in the row — a row short
    // of its Cancelled/Receipt cell is drift, not a row with the
    // flag silently absent.
    let widest = [
        Some(cols.applied),
        Some(cols.paid),
        Some(cols.excess),
        Some(cols.outstanding),
        cols.year,
        cols.semester,
        cols.category,
        cols.receipt_date,
        cols.receipt_no,
        cols.cancelled,
    ]
    .into_iter()
    .flatten()
    .max()
    .unwrap_or(0);
    if cells.len() <= widest {
        return Err(ErpError::layout(
            page,
            format!(
                "fee row has {} cells, header needs {}: {:?}",
                cells.len(),
                widest + 1,
                short(&cells.join(" | "))
            ),
        ));
    }
    let amount = |idx: usize, name: &str| -> ErpResult<i64> {
        let cell = cells.get(idx).map_or("", String::as_str);
        parse_money_paise(cell).ok_or_else(|| {
            ErpError::layout(
                page,
                format!("{name} cell is not an amount: {:?}", short(cell)),
            )
        })
    };
    let text = |idx: Option<usize>| -> Option<String> {
        idx.and_then(|i| cells.get(i))
            .filter(|c| !c.is_empty())
            .cloned()
    };
    let parsed = FeeRow {
        year: text(cols.year).unwrap_or_default(),
        semester: text(cols.semester),
        category: text(cols.category).unwrap_or_default(),
        applied_paise: amount(cols.applied, "Actual/Applied Fees")?,
        paid_paise: amount(cols.paid, "Paid")?,
        excess_paise: amount(cols.excess, "Excess")?,
        outstanding_paise: amount(cols.outstanding, "Outstanding")?,
        // Receipt Date normalised like every ERP date here; Receipt
        // No is the link TEXT only — cell extraction strips tags,
        // so the session href never reaches the payload.
        receipt_date: text(cols.receipt_date).map(|d| normalise_date(&d)),
        receipt_no: text(cols.receipt_no),
        // Verbatim, case and all; validated just below.
        cancelled: text(cols.cancelled),
    };
    validate_cancelled(page, parsed.cancelled.as_deref())?;
    // Identity columns the header printed must print a value: a
    // blank Academic Year / Fees Type stored as "" (or a blank
    // Cancelled stored as absent) files the money under no term /
    // category and silently drops the void flag the column exists
    // to carry. Receipt cells may legitimately be blank (unpaid).
    for (idx, name, value) in [
        (cols.year, "Academic Year", Some(parsed.year.as_str())),
        (cols.category, "Fees Type", Some(parsed.category.as_str())),
        (cols.cancelled, "Cancelled", parsed.cancelled.as_deref()),
    ] {
        if idx.is_some() && value.is_none_or(|v| v.trim().is_empty()) {
            return Err(ErpError::layout(
                page,
                format!("fee row has a blank {name} cell"),
            ));
        }
    }
    // Same magnitude rule as the mock path: overpayment prints in
    // Excess, so a negative in any of the four columns is drift —
    // including Outstanding, which never prints as a credit.
    for (name, value) in [
        ("Actual/Applied Fees", parsed.applied_paise),
        ("Paid", parsed.paid_paise),
        ("Excess", parsed.excess_paise),
        ("Outstanding", parsed.outstanding_paise),
    ] {
        if value < 0 {
            return Err(ErpError::layout(
                page,
                format!("{name} amount is negative: {value}"),
            ));
        }
    }
    Ok(Some(parsed))
}

/// One instalment-schedule row; `None` for filler/total rows. Empty
/// cells are absent (`None`), never zero — same rule as the mock path.
fn parse_installment_row(
    page: &str,
    cells: &[String],
    cols: InstallmentColumns,
) -> ErpResult<Option<FeeInstallment>> {
    if is_filler_row(cells) {
        return Ok(None);
    }
    // A Total label in the instalment label column is a footer
    // wherever that column sits — `is_filler_row` only sees the
    // first two printed cells, and a summed footer stored as an
    // instalment would double the amount due.
    if let Some(label) = cols.label.and_then(|i| cells.get(i))
        && matches!(
            norm_header(label).as_str(),
            "total" | "grandtotal" | "totalamount"
        )
    {
        return Ok(None);
    }
    let text = |idx: Option<usize>| -> Option<String> {
        idx.and_then(|i| cells.get(i))
            .filter(|c| !c.is_empty())
            .cloned()
    };
    let money = |idx: Option<usize>, name: &str| -> ErpResult<Option<i64>> {
        match text(idx) {
            None => Ok(None),
            Some(raw) => parse_money_paise(&raw).map(Some).ok_or_else(|| {
                ErpError::layout(
                    page,
                    format!("instalment {name} cell is not an amount: {:?}", short(&raw)),
                )
            }),
        }
    };
    let installment = FeeInstallment {
        label: text(cols.label),
        due_date: text(cols.due_date).map(|d| normalise_date(&d)),
        fine_paise: money(cols.fine, "Fine")?,
        payable_paise: money(cols.payable, "Amount Due")?,
    };
    if let Some(fine) = installment.fine_paise.filter(|fine| *fine < 0) {
        return Err(ErpError::layout(
            page,
            format!("instalment fine is negative: {fine}"),
        ));
    }
    if installment.label.is_none()
        && installment.due_date.is_none()
        && installment.fine_paise.is_none_or(|fine| fine == 0)
        && installment.payable_paise.is_none_or(|payable| payable <= 0)
    {
        return Err(ErpError::layout(
            page,
            "instalment row has no recognised fields",
        ));
    }
    Ok(Some(installment))
}

/// Title/footnote/merged rows (one distinct non-empty cell) and
/// Total rows are table furniture, not data.
fn is_filler_row(cells: &[String]) -> bool {
    let distinct: Vec<&String> = cells.iter().filter(|c| !c.is_empty()).collect();
    if distinct.len() <= 1
        || distinct
            .first()
            .is_some_and(|first| distinct.iter().all(|c| c == first))
    {
        return true;
    }
    // Exact, so a category literally named "Total Fee" still parses.
    distinct.iter().take(2).any(|cell| {
        matches!(
            norm_header(cell).as_str(),
            "total" | "grandtotal" | "totalamount"
        )
    })
}

/// A rupee print to exact paise: `1,10,000.00`, `₹55000`, `Rs. 500.5`,
/// `-`/`Nil` (the ERP's zero). Blank, >2 fraction digits, exponents
/// and overflow are not amounts — `None`, and the caller fails loudly
/// rather than rounding or guessing.
fn parse_money_paise(raw: &str) -> Option<i64> {
    let mut text = raw.trim();
    if matches!(text, "-" | "–" | "—") || text.eq_ignore_ascii_case("nil") {
        return Some(0);
    }
    for prefix in ["₹", "Rs.", "Rs", "INR"] {
        if let Some(rest) = text.strip_prefix(prefix) {
            text = rest.trim_start();
            break;
        }
    }
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest.trim_start()),
        None => (false, text),
    };
    let cleaned: String = digits.chars().filter(|c| *c != ',' && *c != ' ').collect();
    let (int_part, frac_part) = match cleaned.split_once('.') {
        Some((int_part, frac_part)) => (int_part, frac_part),
        None => (cleaned.as_str(), ""),
    };
    if int_part.is_empty()
        || !int_part.bytes().all(|b| b.is_ascii_digit())
        || frac_part.len() > 2
        || !frac_part.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let rupees: i64 = int_part.parse().ok()?;
    let paise_frac: i64 = match frac_part.len() {
        0 => 0,
        1 => frac_part.parse::<i64>().ok()? * 10,
        _ => frac_part.parse().ok()?,
    };
    let total = rupees.checked_mul(100)?.checked_add(paise_frac)?;
    Some(if negative { -total } else { total })
}

/// `DD-MM-YYYY` / `DD/MM/YYYY` to ISO; anything else stays verbatim
/// (the type's contract: ISO when parseable, else raw ERP text).
fn normalise_date(raw: &str) -> String {
    let parts: Vec<&str> = raw.split(['-', '/']).collect();
    if parts.len() == 3 {
        let nums: Option<Vec<u32>> = parts.iter().map(|p| p.trim().parse().ok()).collect();
        if let Some(nums) = nums
            && let [a, b, c] = nums.as_slice()
        {
            let (a, b, c) = (*a, *b, *c);
            // ISO already (YYYY-MM-DD): keep. DD-MM-YYYY: flip.
            // The day must exist in that month — `31-02-2026`
            // reformatted to `2026-02-31` would store a calendar
            // date that never occurred as if it were ISO truth;
            // an impossible date rides verbatim instead.
            let days_in_month = |year: u32, month: u32| match month {
                1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
                4 | 6 | 9 | 11 => 30,
                2 if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
                2 => 28,
                _ => 0,
            };
            if a >= 1970 && c >= 1 && c <= days_in_month(a, b) {
                return format!("{a:04}-{b:02}-{c:02}");
            }
            if c >= 1970 && a >= 1 && a <= days_in_month(c, b) {
                return format!("{c:04}-{b:02}-{a:02}");
            }
        }
    }
    raw.to_string()
}

enum TableEvent {
    TableStart,
    /// Cell texts plus whether any cell carries a rowspan (the
    /// caller judges: a spanned cell in an anchored grid shifts
    /// every following row's columns).
    Row(Vec<String>, bool),
}

/// `<table>` starts and `<tr>` cell-text rows in document order.
/// Plain scanning (no HTML dependency in this crate): tag names match
/// ASCII-case-insensitively, `>` inside quoted attributes does not
/// end a tag, comments/scripts are skipped, cell text has inner tags
/// stripped and entities decoded. A new table resets the caller's
/// column mode, so an unrelated table's rows never inherit the fees
/// columns. Nested tables inside a cell are not unfolded — the outer
/// row ends at the first `</tr>`, which header anchoring then judges.
fn table_events(page: &str, html: &str) -> ErpResult<Vec<TableEvent>> {
    let lower = html.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut events = Vec::new();
    let mut row_events = 0usize;
    // Open elements with their hidden flag: hidden content is not
    // printed content, so a hidden ledger/grid (a template copy, a
    // collapsed duplicate) must never anchor or supply rows.
    let mut stack: Vec<(String, bool)> = Vec::new();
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
        if name.is_empty() {
            i = start + 1;
            continue;
        }
        let hidden_now = stack.iter().any(|(_, hidden)| *hidden);
        match (name, closing) {
            (
                "script" | "style" | "template" | "noscript" | "textarea" | "title" | "select"
                | "xmp" | "iframe" | "noembed" | "noframes",
                false,
            ) => {
                let close = format!("</{name}");
                i = lower
                    .get(start..)
                    .unwrap_or_default()
                    .find(&close)
                    .map_or(bytes.len(), |end| start + end);
            }
            (_, true) => {
                if let Some(position) = stack.iter().rposition(|(tag, _)| tag == name) {
                    stack.truncate(position);
                }
                i = tag_end(html, start).map_or(bytes.len(), |end| end + 1);
            }
            ("table", false) => {
                let end = tag_end(html, start).map_or(bytes.len(), |end| end + 1);
                let self_hidden =
                    is_hidden_tag(lower.get(start..end).unwrap_or_default());
                if !hidden_now && !self_hidden {
                    events.push(TableEvent::TableStart);
                }
                if stack.len() >= 512 {
                    return Err(ErpError::layout(
                        page,
                        "element nesting exceeds parser cap",
                    ));
                }
                stack.push((name.to_string(), self_hidden));
                i = end;
            }
            ("tr", false) => {
                let Some(open_end) = tag_end(html, start) else {
                    break;
                };
                let self_hidden =
                    is_hidden_tag(lower.get(start..open_end).unwrap_or_default());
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
                if !hidden_now && !self_hidden {
                    row_events += 1;
                    if row_events > MAX_ROWS {
                        return Err(ErpError::layout(
                            page,
                            format!(
                                "more than {MAX_ROWS} table rows on one page — refusing unbounded parse"
                            ),
                        ));
                    }
                    let (cells, has_rowspan) = row_cells(
                        html.get(body_start..body_end).unwrap_or_default(),
                        lower.get(body_start..body_end).unwrap_or_default(),
                    );
                    events.push(TableEvent::Row(cells, has_rowspan));
                }
                i = body_end;
            }
            _ => {
                // Jump the whole tag (quote-aware): a `<tr>` spelled
                // inside an attribute value is not a row.
                let end = tag_end(html, start).map_or(bytes.len(), |end| end + 1);
                const VOID: [&str; 14] = [
                    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta",
                    "param", "source", "track", "wbr",
                ];
                if !VOID.contains(&name) {
                    if stack.len() >= 512 {
                        return Err(ErpError::layout(
                            page,
                            "element nesting exceeds parser cap",
                        ));
                    }
                    let self_hidden =
                        is_hidden_tag(lower.get(start..end).unwrap_or_default());
                    stack.push((name.to_string(), self_hidden));
                }
                i = end;
            }
        }
    }
    Ok(events)
}

/// A tag carrying the `hidden` attribute or an inline
/// `display:none` / `visibility:hidden` style (lowercased tag text).
fn is_hidden_tag(tag_lower: &str) -> bool {
    let squashed: String = tag_lower
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if squashed.contains("display:none") || squashed.contains("visibility:hidden") {
        return true;
    }
    let bytes = tag_lower.as_bytes();
    let mut from = 0;
    while let Some(rel) = tag_lower.get(from..).and_then(|tail| tail.find("hidden")) {
        let pos = from + rel;
        let before_ok = pos == 0
            || bytes
                .get(pos - 1)
                .is_some_and(|b| b.is_ascii_whitespace() || *b == b'/');
        let after_ok = bytes
            .get(pos + "hidden".len())
            .is_none_or(|b| b.is_ascii_whitespace() || matches!(b, b'=' | b'/' | b'>'));
        let in_quotes = {
            let mut quote: Option<u8> = None;
            for byte in bytes.get(..pos).unwrap_or_default() {
                match quote {
                    Some(open) if *byte == open => quote = None,
                    Some(_) => {}
                    None if matches!(byte, b'"' | b''') => quote = Some(*byte),
                    None => {}
                }
            }
            quote.is_some()
        };
        if before_ok && after_ok && !in_quotes {
            return true;
        }
        from = pos + "hidden".len();
    }
    false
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
/// any real ledger is drift the caller rejects via its length.
fn row_cells(body: &str, lower: &str) -> (Vec<String>, bool) {
    const MAX_CELLS: usize = 64;
    let mut cells = Vec::new();
    let mut has_rowspan = false;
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
        if span_attr(lower.get(start..open_end).unwrap_or_default(), "rowspan")
            .is_some_and(|rowspan| rowspan != 1)
        {
            has_rowspan = true;
        }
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
        // A spanned cell occupies its first column only; the rest
        // are empty placeholders. Repeating the text would copy one
        // merged amount into several money columns at once.
        cells.push(text);
        for _ in 1..span.min(MAX_CELLS - cells.len() + 1) {
            if cells.len() >= MAX_CELLS {
                break;
            }
            cells.push(String::new());
        }
        i = cell_end;
    }
    (cells, has_rowspan)
}

fn colspan(tag_lower: &str) -> usize {
    span_attr(tag_lower, "colspan").unwrap_or(1)
}

/// One span attribute's value: `None` absent, `usize::MAX` for a
/// present-but-malformed print (never silently one column/row).
fn span_attr(tag_lower: &str, attr_name: &str) -> Option<usize> {
    // Attribute-name boundary: `colspan` inside another attribute
    // name (`data-colspan`) or a quoted value (`title="colspan=9"`)
    // must not repeat this cell across columns — in a money/course
    // grid that silently overwrites neighbouring columns.
    let bytes = tag_lower.as_bytes();
    let mut from = 0;
    let rest = loop {
        let Some(rel) = tag_lower.get(from..).and_then(|tail| tail.find(attr_name)) else {
            return None;
        };
        let pos = from + rel;
        let before_ok = pos == 0
            || bytes
                .get(pos - 1)
                .is_some_and(|b| b.is_ascii_whitespace() || *b == b'/');
        let after = tag_lower
            .get(pos + attr_name.len()..)
            .unwrap_or_default()
            .trim_start();
        let in_quotes = {
            let mut quote: Option<u8> = None;
            for byte in bytes.get(..pos).unwrap_or_default() {
                match quote {
                    Some(open) if *byte == open => quote = None,
                    Some(_) => {}
                    None if matches!(byte, b'"' | b'\'') => quote = Some(*byte),
                    None => {}
                }
            }
            quote.is_some()
        };
        if before_ok && !in_quotes && after.starts_with('=') {
            break after;
        }
        from = pos + attr_name.len();
    };
    let Some(rest) = rest.strip_prefix('=') else {
        return Some(usize::MAX);
    };
    let rest = rest.trim_start().trim_start_matches(['"', '\'']);
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits
        .parse::<usize>()
        .ok()
        .filter(|span| *span > 0)
        .map_or(Some(usize::MAX), |span| Some(span.min(64)))
}

/// Visible text of a cell: tags stripped, entities decoded,
/// whitespace (including `&nbsp;`) collapsed to single spaces.
fn cell_text(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let mut out = String::with_capacity(html.len());
    let mut i = 0;
    while i < html.len() {
        match html.get(i..).unwrap_or_default().chars().next() {
            Some('<') => {
                let (name, closing) = tag_name(&lower, i);
                let end = tag_end(html, i).map_or(html.len(), |end| end + 1);
                let raw = matches!(
                    name,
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
                let hidden = !closing
                    && !name.is_empty()
                    && is_hidden_tag(lower.get(i..end).unwrap_or_default());
                if !closing && (raw || hidden) {
                    // Raw-text and hidden content inside a cell is
                    // not printed cell text: a scripted/hidden
                    // figure must not join the visible amount/name.
                    let close = format!("</{name}");
                    i = lower
                        .get(end..)
                        .and_then(|tail| tail.find(&close))
                        .map_or(html.len(), |pos| {
                            let close_at = end + pos;
                            tag_end(html, close_at).map_or(html.len(), |e| e + 1)
                        });
                } else {
                    i = end;
                }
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
    fn blank_installment_is_drift_not_a_schedule_line() {
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"fee-installment\"></tr>";
        assert!(parse_fees(html, 0).is_err());
        assert!(super::super::hostel_fees::parse_hostel_fees(html, 0).is_err());
        // Any one recognised field is enough.
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"fee-installment\" \
                    data-due-date=\"2027-01-15\"></tr>";
        let data = parse_fees(html, 0).expect("dated installment parses");
        assert_eq!(data.installments.len(), 1);
        // Zero amounts with no label/date are still a blank line,
        // not data that may replace a real ledger in the cache.
        for html in [
            "<!-- MOCK FIXTURE --><tr data-mock-row=\"fee-installment\" \
             data-fine-paise=\"0\" data-payable-paise=\"0\"></tr>",
            "<!-- MOCK FIXTURE --><tr data-mock-row=\"fee-installment\" \
             data-payable-paise=\"0\"></tr>",
            // A negative payable alone is the same identity-less
            // blank line, not data for the cache guard.
            "<!-- MOCK FIXTURE --><tr data-mock-row=\"fee-installment\" \
             data-payable-paise=\"-100\"></tr>",
        ] {
            assert!(parse_fees(html, 0).is_err(), "{html} must fail");
        }
        // A settled instalment keeps its identity: label/date plus
        // zero amounts parses, as does a positive amount alone.
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"fee-installment\" \
                    data-label=\"Mock Installment 1\" data-due-date=\"2026-08-01\" \
                    data-fine-paise=\"0\" data-payable-paise=\"0\"></tr>";
        assert_eq!(
            parse_fees(html, 0)
                .expect("settled installment parses")
                .installments
                .len(),
            1
        );
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"fee-installment\" \
                    data-payable-paise=\"100\"></tr>";
        assert!(parse_fees(html, 0).is_ok());
        // A labelled credit instalment (negative payable) keeps its
        // identity and still parses, like a credit balance row.
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"fee-installment\" \
                    data-label=\"Mock Installment 1\" data-due-date=\"2026-08-01\" \
                    data-fine-paise=\"0\" data-payable-paise=\"-100\"></tr>";
        assert!(parse_fees(html, 0).is_ok());
    }

    #[test]
    fn negative_fine_is_drift_not_a_cleared_instalment() {
        // Label/date/zero payable do not rescue a negative fine: it
        // is a magnitude, and `is_cleared` would treat it as no fine.
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"fee-installment\" \
                    data-label=\"Mock Installment 1\" data-due-date=\"2026-08-01\" \
                    data-fine-paise=\"-500\" data-payable-paise=\"0\"></tr>";
        assert!(parse_fees(html, 0).is_err());
        assert!(super::super::hostel_fees::parse_hostel_fees(html, 0).is_err());
    }

    #[test]
    fn negative_amount_columns_are_drift_excess_is_the_credit_column() {
        fn page(applied: i64, paid: i64, excess: i64, outstanding: i64) -> String {
            format!(
                "<!-- MOCK FIXTURE --><tr data-mock-row=\"fee-row\" data-year=\"2026-27\" \
                 data-category=\"Mock Tuition Fee\" data-applied-paise=\"{applied}\" \
                 data-paid-paise=\"{paid}\" data-excess-paise=\"{excess}\" \
                 data-outstanding-paise=\"{outstanding}\"></tr>"
            )
        }
        // Each of the four real amount columns negative on its own is
        // drift — including Outstanding: overpayment prints in Excess,
        // never as a negative Outstanding.
        assert!(parse_fees(&page(-1, 0, 0, 0), 0).is_err());
        assert!(parse_fees(&page(100, -1, 0, 0), 0).is_err());
        assert!(parse_fees(&page(100, 0, -1, 0), 0).is_err());
        assert!(parse_fees(&page(100, 150, 0, -50), 0).is_err());
        assert!(super::super::hostel_fees::parse_hostel_fees(&page(-1, 0, 0, 0), 0).is_err());
        // Overpaid row as the real page prints it: Excess carries the
        // credit, Outstanding is 0, and the ledger reads cleared.
        let data = parse_fees(&page(100, 150, 50, 0), 0).expect("excess row parses");
        assert_eq!(data.rows[0].excess_paise, 50);
        assert_eq!(data.rows[0].outstanding_paise, 0);
        assert!(data.is_cleared());
    }
    #[test]
    fn hidden_ledger_and_rowspan_shift_do_not_parse() {
        let header = "<table><tr><th>Academic Year</th><th>Semester</th><th>Fees Type</th><th>Receipt Date</th><th>Receipt No</th><th>Actual Fees</th><th>Paid</th><th>Fees Outstanding</th><th>Excess Fees</th><th>Cancelled</th></tr>";
        let row = "<tr><td>2026-27</td><td>III</td><td>Tuition</td><td>01-08-2026</td><td>R1</td><td>100.00</td><td>100.00</td><td>0</td><td>0</td><td>NO</td></tr></table>";
        // Hidden copy before the real ledger must not double-count.
        let html = format!("<div style=\"display:none\">{header}{row}</div>{header}{row}");
        let data = parse_fees(&html, 0).expect("visible ledger parses");
        assert_eq!(data.rows.len(), 1);
        // Rowspan shifts the next row's money columns: drift.
        let html = format!(
            "{header}<tr><td rowspan=\"2\">2026-27</td><td>III</td><td>Tuition</td><td>01-08-2026</td><td>R1</td><td>100.00</td><td>100.00</td><td>0</td><td>0</td><td>NO</td></tr>{row}"
        );
        assert!(parse_fees(&html, 0).is_err());
    }

    #[test]
    fn spanned_amount_and_blank_cancelled_are_drift() {
        let header = "<table><tr><th>Academic Year</th><th>Semester</th>            <th>Fees Type</th><th>Receipt Date</th><th>Receipt No</th>            <th>Actual Fees</th><th>Paid</th><th>Fees Outstanding</th>            <th>Excess Fees</th><th>Cancelled</th></tr>";
        // One merged amount cell must not copy into Paid as well.
        let html = format!(
            "{header}<tr><td>2026-27</td><td>III</td><td>Tuition</td>             <td>01-08-2026</td><td>R1</td><td colspan=\"2\">100.00</td>             <td>0</td><td>0</td><td>NO</td></tr></table>"
        );
        assert!(parse_fees(&html, 0).is_err(), "spanned amount must fail");
        // A blank Cancelled cell drops the void flag: drift.
        let html = format!(
            "{header}<tr><td>2026-27</td><td>III</td><td>Tuition</td>             <td>01-08-2026</td><td>R1</td><td>100.00</td><td>100.00</td>             <td>0</td><td>0</td><td></td></tr></table>"
        );
        assert!(parse_fees(&html, 0).is_err(), "blank cancelled must fail");
    }
}
