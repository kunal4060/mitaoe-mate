//! Hostel fees parser: read-only display type/parser retained, stamped
//! [`FeeKind::Hostel`], reusing the [`super::fees`] extraction shape.
//! Those columns are recon-verified only for the academic Fees Details
//! tab — whether any non-payment page prints hostel figures at all is
//! still unverified (docs/ERP-DATA-LAYER.md), so this shape is an
//! assumption to re-check against a real read-only hostel source, not
//! a verified hostel schema. Its only recon-verified source was a
//! payment menu item, which Kunal's no-payment-in-app decision
//! excludes from navigation, so the `HOSTEL_FEES` page spec is
//! disabled/out-of-scope (see `pagespec`) until a read-only source for
//! the hostel ledger is verified — re-enabling is Kunal's decision,
//! flagged here, never done silently. Never route this through a
//! payment page, and never store a payment field: [`FeeStatus`] has
//! none, and payment-shaped attributes in the body are dropped, not
//! carried into the payload (pinned in
//! `tests/parser_hostel_fees.rs`).

use crate::error::ErpResult;
use crate::types::{FeeKind, FeeStatus};

pub const PAGE: &str = "hostel_fees";

pub fn parse_hostel_fees(html: &str, fetched_at_unix: u64) -> ErpResult<FeeStatus> {
    super::fees::parse_fee_status(PAGE, FeeKind::Hostel, html, fetched_at_unix)
}
