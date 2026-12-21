//! Hostel fees parser: read-only display type/parser retained, stamped
//! [`FeeKind::Hostel`], same verified columns as [`super::fees`]. Its
//! only recon-verified source was a payment menu item, which Kunal's
//! no-payment-in-app decision excludes from navigation, so the
//! `HOSTEL_FEES` page spec is disabled/out-of-scope (see `pagespec`)
//! until a read-only source for the hostel ledger is verified. Never
//! route this through a payment page.

use crate::error::ErpResult;
use crate::types::{FeeKind, FeeStatus};

pub const PAGE: &str = "hostel_fees";

pub fn parse_hostel_fees(html: &str, fetched_at_unix: u64) -> ErpResult<FeeStatus> {
    super::fees::parse_fee_status(PAGE, FeeKind::Hostel, html, fetched_at_unix)
}
