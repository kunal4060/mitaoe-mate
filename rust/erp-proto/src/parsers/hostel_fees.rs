//! Hostel fees parser: read-only display type/parser retained, stamped
//! [`FeeKind::Hostel`], reusing the [`super::fees`] extraction.
//!
//! Extraction is the real-table shape, not the mock attributes: a
//! header row naming all four amount columns (Applied / Paid /
//! Excess / Outstanding) anchors the column indices, so column order,
//! extra columns (Sr. No., a Pay button column, …) and surrounding
//! page chrome do not matter; rupee prints convert to exact integer
//! paise, and a second header-anchored table (Due Date / Fine /
//! Amount Due) supplies the read-only instalment schedule when one is
//! printed. Bodies carrying the mock marker still parse through the
//! mock fixture format (fallback for the fixture suite); a body with
//! neither the marker nor the four-column header is layout drift
//! naming `hostel_fees`, never a silent empty/cleared ledger.
//!
//! Those columns are recon-verified only for the academic Fees Details
//! tab — whether any non-payment page prints hostel figures at all is
//! still unverified (docs/ERP-DATA-LAYER.md), so this shape is an
//! assumption to re-check against a real read-only hostel source, not
//! a verified hostel schema. Its only recon-verified source was a
//! payment menu item, which Kunal's no-payment-in-app decision
//! excludes from navigation, so the `HOSTEL_FEES` page spec stays
//! disabled/out-of-scope (see `pagespec`) until a read-only source for
//! the hostel ledger is verified — re-enabling is Kunal's decision,
//! flagged here, never done silently; this parser being real-shaped
//! does not enable anything. Never route this through a payment page,
//! and never store a payment field: [`FeeStatus`] has none, and
//! payment columns/buttons/attributes in the body are dropped, not
//! carried into the payload (pinned in
//! `tests/parser_hostel_fees.rs`).

use crate::error::ErpResult;
use crate::types::{FeeKind, FeeStatus};

pub const PAGE: &str = "hostel_fees";

pub fn parse_hostel_fees(html: &str, fetched_at_unix: u64) -> ErpResult<FeeStatus> {
    super::fees::parse_fee_status(PAGE, FeeKind::Hostel, html, fetched_at_unix)
}
