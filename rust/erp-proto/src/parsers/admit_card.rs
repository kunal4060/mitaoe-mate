//! Admit Card table parser (Examination menu). Recon-verified: a table
//! with a Seat No column, empty in the recon session (no card issued yet
//! is a legitimate empty state). The card document is a host download
//! through the session, never parsed here. Mock extraction: see mod docs.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{PageBudget, mock_page_bool, mock_rows};
use crate::types::{AdmitCardData, AdmitCardRow};

pub const PAGE: &str = "admit_card";

pub fn parse_admit_card(html: &str, fetched_at_unix: u64) -> ErpResult<AdmitCardData> {
    let mut budget = PageBudget::new();
    let mut rows = Vec::new();
    for row in mock_rows(PAGE, html, "admit-card-row", &mut budget)? {
        let parsed = AdmitCardRow {
            course_code: row.opt_string("code"),
            course_name: row.opt_string("course"),
            exam_name: row.opt_string("exam"),
            seat_no: row.opt_string("seat-no"),
            extra: row.fields(PAGE, &mut budget)?,
        };
        // Every column is optional until an issued card verifies the
        // set, but a row carrying none of them (typed or generic) is
        // column drift, not a card: stored, it would count as
        // non-empty and replace a real card in the cache with a blank.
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
        // Generic-only columns still parse: the column set is unverified.
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"admit-card-row\" \
                    data-fields=\"Centre=Mock Hall\"></tr>";
        let data = parse_admit_card(html, 0).expect("extra-only row parses");
        assert_eq!(data.rows[0].extra.len(), 1);
    }
}
