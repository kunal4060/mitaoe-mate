//! Hostel fees parser (Academic → Online Payment Hostel, a separate menu
//! item and ledger from academic fees). Same verified columns as
//! [`super::fees`]; payload is stamped [`FeeKind::Hostel`].

use crate::error::ErpResult;
use crate::types::{FeeKind, FeeStatus};

pub const PAGE: &str = "hostel_fees";

pub fn parse_hostel_fees(html: &str, fetched_at_unix: u64) -> ErpResult<FeeStatus> {
    super::fees::parse_fee_status(PAGE, FeeKind::Hostel, html, fetched_at_unix)
}
