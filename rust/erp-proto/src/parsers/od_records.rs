//! OD Apply record-table parser (Academic menu). Recon-verified: an
//! application form plus a record table with status. This is the read
//! side; submitting the form is a write action. Columns beyond status
//! ride in `extra`. A recognised page with no record rows is
//! legitimately empty (never applied); an unrecognised body is layout
//! drift, and every absent/blank column is `None`, never invented.
//! Mock extraction: see `parsers::mod` docs.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{PageBudget, mock_rows};
use crate::types::{OdRecord, OdRecordsData};

pub const PAGE: &str = "od_records";

pub fn parse_od_records(html: &str, fetched_at_unix: u64) -> ErpResult<OdRecordsData> {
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
}
