//! Admit Card table parser (Examination menu). Recon-verified: a table
//! with a Seat No column, empty in the recon session (no card issued yet
//! is a legitimate empty state). The card document is a host download
//! through the session, never parsed here. Mock extraction: see mod docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::{mock_page_bool, mock_rows};
use crate::types::{AdmitCardData, AdmitCardRow};

pub const PAGE: &str = "admit_card";

pub fn parse_admit_card(html: &str, fetched_at_unix: u64) -> ErpResult<AdmitCardData> {
    let mut rows = Vec::new();
    for row in mock_rows(PAGE, html, "admit-card-row")? {
        rows.push(AdmitCardRow {
            course_code: row.opt_string("code"),
            course_name: row.opt_string("course"),
            exam_name: row.opt_string("exam"),
            seat_no: row.opt_string("seat-no"),
            extra: row.fields(),
        });
    }
    Ok(AdmitCardData {
        rows,
        download_available: mock_page_bool(PAGE, html, "download-available")?,
        fetched_at_unix,
    })
}
