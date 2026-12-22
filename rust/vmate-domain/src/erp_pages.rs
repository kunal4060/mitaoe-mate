//! Screen-ready MITAOE ERP page records handed to Kotlin over BoltFFI
//! (docs/DATA-LAYER-BRIDGE.md, FFI increment). These live in
//! `vmate-domain` — below `vmate-core`, like the legacy `vtop-analytics`
//! records — because [`crate::policy::page_state::PageContent`] holds
//! them and the dependency runs core → domain, never back. The
//! conversion from parsed `erp-proto` payloads stays in
//! `vmate_core::erp_bridge` (which re-exports these types, so bridge
//! callers keep one path); derived display values are resolved there at
//! read time, never cached, and an absent optional stays `None`.
//!
//! Fees are read-only display, permanently: no pay action, gateway or
//! hand-off field exists in these records, and the ERP payment pages are
//! never navigated. A notice's `attachment_url` is always `None` —
//! attachment URLs are never stored; only the label survives and the
//! host re-discovers the target through the live session.

use serde::{Deserialize, Serialize};

/// One Fees Details row, amounts integer paise, read-only display.
/// Amount columns as the real ERP prints them (22 Dec 2026): Applied,
/// Paid, Excess, Outstanding Amount — no Total/Balance summary. The
/// receipt columns ride along verbatim (shape A only; `None` on
/// shape B / blank): receipt number is link *text*, its session href
/// is never stored, and a cancelled row is void — totals exclude it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ErpFeeRow {
    pub year: String,
    pub semester: Option<String>,
    pub category: String,
    pub applied_paise: i64,
    pub paid_paise: i64,
    pub excess_paise: i64,
    pub outstanding_paise: i64,
    /// Receipt Date as printed, ISO `YYYY-MM-DD` when parseable.
    #[serde(default)]
    pub receipt_date: Option<String>,
    /// Receipt No link text as printed; never the href.
    #[serde(default)]
    pub receipt_no: Option<String>,
    /// Cancelled flag verbatim as printed (e.g. `NO`).
    #[serde(default)]
    pub cancelled: Option<String>,
}

impl ErpFeeRow {
    /// True only for an exact `YES` Cancelled flag (case-insensitive),
    /// mirroring `erp-proto`'s `FeeRow::is_cancelled`: a cancelled
    /// receipt is void and must not count in any total.
    pub fn is_cancelled(&self) -> bool {
        self.cancelled
            .as_deref()
            .is_some_and(|flag| flag.trim().eq_ignore_ascii_case("yes"))
    }
}

/// One instalment's read-only schedule info. There is deliberately no
/// pay action, gateway or hand-off anywhere in these records: payment
/// is permanently out of the app (Kunal's decision); the ERP payment
/// pages are never navigated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ErpFeeInstallment {
    pub label: Option<String>,
    pub due_date: Option<String>,
    pub fine_paise: Option<i64>,
    pub payable_paise: Option<i64>,
}

/// A fee ledger (academic or hostel), ready to render, read-only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ErpFees {
    /// `Academic` or `Hostel`.
    pub kind: String,
    pub rows: Vec<ErpFeeRow>,
    pub installments: Vec<ErpFeeInstallment>,
    /// Derived sum of the ERP-printed Outstanding Amount column
    /// (paise); the ERP itself prints no summary total.
    pub outstanding_paise: i64,
    /// Every row and instalment settled (per-row, never netted).
    pub is_cleared: bool,
    /// Earliest due date with an amount still due, when one is printed.
    pub next_due_date: Option<String>,
    pub fetched_at_unix: u64,
}

/// One notice, ready to render. `attachment_url` is always `None`:
/// attachment URLs are never stored (session hrefs are re-discovered
/// live), only the label survives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ErpNotice {
    pub id: Option<String>,
    pub title: String,
    pub date: Option<String>,
    pub category: Option<String>,
    pub body: Option<String>,
    pub source: Option<String>,
    pub expires_on: Option<String>,
    pub has_attachment: bool,
    pub attachment_label: Option<String>,
    /// Always `None`, enforced on write and read alike: serialising
    /// never stores one (even if a caller built the record with `Some`),
    /// and a stored/tampered cache carrying a (session or payment)
    /// attachment URL must not revive it through deserialisation.
    #[serde(default, skip_serializing, skip_deserializing)]
    pub attachment_url: Option<String>,
}

/// The notices page, ready to render, ERP order kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ErpNotices {
    pub notices: Vec<ErpNotice>,
    pub fetched_at_unix: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fees_and_notices_records_serialise_round_trip() {
        // The serde shape is the bridge's pinned contract; moving the
        // records here for FFI must not change a single field name.
        let fees = ErpFees {
            kind: "Academic".into(),
            rows: vec![ErpFeeRow {
                year: "2026-27".into(),
                semester: Some("Sem 4".into()),
                category: "Tuition".into(),
                applied_paise: 10_000,
                paid_paise: 4_000,
                excess_paise: 0,
                outstanding_paise: 6_000,
                receipt_date: Some("2026-07-15".into()),
                receipt_no: Some("MOCK-RCPT-1".into()),
                cancelled: Some("NO".into()),
            }],
            installments: vec![ErpFeeInstallment {
                label: None,
                due_date: Some("2027-01-15".into()),
                fine_paise: None,
                payable_paise: Some(6_000),
            }],
            outstanding_paise: 6_000,
            is_cleared: false,
            next_due_date: Some("2027-01-15".into()),
            fetched_at_unix: 1_767_225_600,
        };
        let json = serde_json::to_string(&fees).unwrap();
        // Payment stays out of the record shape itself, not just the UI.
        for banned in ["pay_url", "gateway", "checkout", "hand_off", "handoff"] {
            assert!(!json.contains(banned), "fees record carries {banned}");
        }
        assert_eq!(serde_json::from_str::<ErpFees>(&json).unwrap(), fees);

        let notices = ErpNotices {
            notices: vec![ErpNotice {
                id: None,
                title: "Library hours".into(),
                date: None,
                category: None,
                body: None,
                source: None,
                expires_on: None,
                has_attachment: false,
                attachment_label: None,
                attachment_url: None,
            }],
            fetched_at_unix: 1_767_225_600,
        };
        assert_eq!(
            serde_json::from_str::<ErpNotices>(&serde_json::to_string(&notices).unwrap()).unwrap(),
            notices
        );

        // A cache file carrying an attachment URL does not revive it.
        let tampered = r#"{"notices":[{"id":null,"title":"T","date":null,"category":null,"body":null,"source":null,"expires_on":null,"has_attachment":true,"attachment_label":"Receipt","attachment_url":"https://erp.example/pay"}],"fetched_at_unix":1}"#;
        let read: ErpNotices = serde_json::from_str(tampered).unwrap();
        assert_eq!(read.notices[0].attachment_url, None);

        // Nor does writing one store it: a record built with `Some`
        // serialises without the URL at all.
        let mut built = notices;
        built.notices[0].attachment_url = Some("https://erp.example/pay".into());
        let written = serde_json::to_string(&built).unwrap();
        assert!(!written.contains("attachment_url"), "{written}");
        assert!(!written.contains("erp.example"), "{written}");
    }
}
