//! Admit-card cover-data parser. The card PDF itself is a host download
//! through the session, never parsed here. Mock stage: see mod docs.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{mock_page_attr, mock_rows};
use crate::types::AdmitCardData;

pub const PAGE: &str = "admit_card";

pub fn parse_admit_card(html: &str, fetched_at_unix: u64) -> ErpResult<AdmitCardData> {
    // Calling mock_rows validates the mock marker even though the cover
    // data rides on page attributes; an unrecognised layout still errors.
    let _ = mock_rows(PAGE, html, "admit-card")?;
    let download_available = match mock_page_attr(html, "download-available").as_deref() {
        None | Some("false") => false,
        Some("true") => true,
        Some(other) => {
            return Err(ErpError::layout(
                PAGE,
                format!("download-available is not a boolean: {other:?}"),
            ));
        }
    };
    Ok(AdmitCardData {
        exam_name: mock_page_attr(html, "exam-name"),
        student_name: mock_page_attr(html, "student-name"),
        prn: mock_page_attr(html, "prn"),
        seat_no: mock_page_attr(html, "seat-no"),
        centre: mock_page_attr(html, "centre"),
        reporting_min: match mock_page_attr(html, "reporting") {
            None => None,
            Some(raw) => Some(
                crate::parsers::mock_html::parse_hhmm(&raw).ok_or_else(|| {
                    ErpError::layout(PAGE, format!("bad reporting time: {raw:?}"))
                })?,
            ),
        },
        download_available,
        fetched_at_unix,
    })
}
