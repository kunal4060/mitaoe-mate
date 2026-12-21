//! OD Apply record-table parser (Academic menu). Recon-verified: an
//! application form plus a record table with status. This is the read
//! side; submitting the form is a write action. Columns beyond status
//! ride in `extra`. Mock extraction: see `parsers::mod` docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::mock_rows;
use crate::types::{OdRecord, OdRecordsData};

pub const PAGE: &str = "od_records";

pub fn parse_od_records(html: &str, fetched_at_unix: u64) -> ErpResult<OdRecordsData> {
    let mut records = Vec::new();
    for row in mock_rows(PAGE, html, "od-record")? {
        records.push(OdRecord {
            id: row.opt_string("id"),
            from_date: row.opt_string("from-date"),
            to_date: row.opt_string("to-date"),
            reason: row.opt_string("reason"),
            status: row.opt_string("status"),
            extra: row.fields(),
        });
    }
    Ok(OdRecordsData {
        records,
        fetched_at_unix,
    })
}
