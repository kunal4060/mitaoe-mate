//! The MITAOE ERP data-layer bridge: parsed `erp-proto` page payloads to
//! the app's cache and to screen-ready domain records.
//!
//! Path (docs/DATA-LAYER-BRIDGE.md): a transport body is parsed by the
//! page's [`PageSpec`] into its typed `erp-proto` payload, the
//! [`cache_guard`] decides whether that outcome may replace the cache,
//! and a stored payload is wrapped in a stamped JSON envelope at the
//! spec's `cache_path`. Screens never read the envelope: on read, the
//! payload is converted into the clean MITAOE domain records below
//! (`ErpAttendance`, `ErpTimetable`, `ErpFees`, `ErpNotices`) — derived
//! display values (ERP-printed percent preferred, fee balance/due sums,
//! cleared/next-due verdicts, weekday slot order) are computed at read
//! time, never cached, so a derivation fix never needs a cache migration.
//!
//! This is the clean analogue of the legacy path (`vtop-proto` payloads
//! cached as JSON, `vtop-analytics` records handed to FFI): no legacy
//! VTOP shape is reused, and nothing here logs in, fetches, or touches
//! the network — [`ingest`] takes an already-fetched body, so the whole
//! bridge is testable from fixtures with no ERP session. Fees stay
//! read-only display: no pay/gateway/hand-off field exists in the
//! domain records or the cached payload.
//!
//! Not yet wired: BoltFFI exports + generated Kotlin bindings, the
//! `PageId`/`PageContent` variants, and screen consumption. Those land
//! with the FFI increment (docs/DATA-LAYER-BRIDGE.md gap list); until
//! then these records are the typed contract that increment exposes.

use std::fmt;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use erp_proto::cache_guard::{
    CacheDecision, ExistingCache, KeepReason, PageStamp, SyncGeneration, decide_for_spec,
};
use erp_proto::error::ErpError;
use erp_proto::pagespec::{PageSpec, Query};
use erp_proto::term::TermKey;
use erp_proto::types::{
    AttendanceData, FeeKind, FeeStatus, NoticesData, OdRule, TimetableData, Weekday,
};

/// Why a cache envelope was refused. Distinct from [`ErpError`] (a fetch/
/// parse outcome): these mean the stored bytes are not this page's
/// current-schema payload, so the caller refetches instead of rendering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BridgeError {
    /// Stored JSON does not decode as an envelope for this page.
    Corrupt { page: &'static str },
    /// Envelope names a different page than the spec asked for.
    WrongPage {
        expected: &'static str,
        found: String,
    },
    /// Payload was stamped under another parser schema version.
    SchemaMismatch {
        page: &'static str,
        stamped: u32,
        current: u32,
    },
    /// Payload belongs to another term than the one being read.
    WrongTerm { page: &'static str },
    /// Encoding a payload to JSON failed (never expected for these types).
    Encode { page: &'static str },
    /// The spec refused the query (term-scoped page without a term,
    /// missing popup argument, …) before any cache path existed.
    Query(ErpError),
}

impl fmt::Display for BridgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BridgeError::Corrupt { page } => write!(f, "cached {page} payload is corrupt"),
            BridgeError::WrongPage { expected, found } => {
                write!(f, "cached payload is for {found}, not {expected}")
            }
            BridgeError::SchemaMismatch {
                page,
                stamped,
                current,
            } => write!(
                f,
                "cached {page} payload schema {stamped} != current {current}"
            ),
            BridgeError::WrongTerm { page } => {
                write!(f, "cached {page} payload belongs to another term")
            }
            BridgeError::Encode { page } => write!(f, "could not encode {page} payload"),
            BridgeError::Query(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for BridgeError {}

/// The on-disk cache shape for one ERP page: which page, its provenance
/// [`PageStamp`] (term, sync generation, fetch time, parser schema),
/// and the typed `erp-proto` payload verbatim. No session href, cookie
/// or credential ever enters this envelope.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErpCacheEnvelope<T> {
    pub page: String,
    pub stamp: PageStamp,
    pub payload: T,
}

/// Wraps `payload` in its stamped envelope JSON for `spec`.
pub fn encode_cache<T: Serialize>(
    spec: &PageSpec<T>,
    term: Option<&TermKey>,
    generation: SyncGeneration,
    fetched_at_unix: u64,
    payload: &T,
) -> Result<String, BridgeError> {
    let envelope = ErpCacheEnvelope {
        page: spec.name.to_string(),
        stamp: PageStamp {
            term: term.cloned(),
            generation,
            fetched_at_unix,
            schema_version: spec.schema_version,
        },
        payload,
    };
    serde_json::to_string(&envelope).map_err(|_| BridgeError::Encode { page: spec.name })
}

/// Reads a stored envelope back for `spec`, refusing corrupt bytes, a
/// different page, a stale parser schema, or another term's payload.
/// `expected_term` is the term being read (`None` for global pages); a
/// term-scoped spec read without one is a caller bug, refused as
/// [`BridgeError::WrongTerm`] rather than serving whichever term's
/// payload happens to be on disk.
pub fn decode_cache<T: DeserializeOwned>(
    spec: &PageSpec<T>,
    expected_term: Option<&TermKey>,
    json: &str,
) -> Result<ErpCacheEnvelope<T>, BridgeError> {
    let envelope: ErpCacheEnvelope<T> =
        serde_json::from_str(json).map_err(|_| BridgeError::Corrupt { page: spec.name })?;
    if envelope.page != spec.name {
        return Err(BridgeError::WrongPage {
            expected: spec.name,
            found: envelope.page,
        });
    }
    if envelope.stamp.schema_mismatch(spec.schema_version) {
        return Err(BridgeError::SchemaMismatch {
            page: spec.name,
            stamped: envelope.stamp.schema_version,
            current: spec.schema_version,
        });
    }
    if spec.term_scoped && envelope.stamp.term.as_ref() != expected_term {
        return Err(BridgeError::WrongTerm { page: spec.name });
    }
    Ok(envelope)
}

/// What the sync layer should do with one fetched body. The caller owns
/// the actual file write (atomically, temp + rename, at `cache_path`)
/// and the fetch itself; this seam owns parse + guard + envelope, so
/// both are testable without a session.
#[derive(Debug, Clone, PartialEq)]
pub enum IngestOutcome<T> {
    /// Write `json` at `cache_path`. `suspect_empty` marks a first-fetch
    /// empty parse on a page expected to carry data: stored for its
    /// freshness stamp, never presented as confirmed-empty.
    Store {
        cache_path: String,
        json: String,
        suspect_empty: bool,
        payload: T,
    },
    /// Keep the existing cache exactly as-is; surface `reason`.
    KeepExisting { reason: KeepReason },
    /// No cache to protect and the fetch/parse failed: surface `error`.
    Reject { error: ErpError },
}

/// Parses `body` for `spec` and decides, against the `existing` cache
/// JSON (`None` = nothing stored), whether it may replace the cache.
/// A corrupt/wrong-schema existing envelope counts as absent: it holds
/// no renderable data worth protecting from a fresh parse.
pub fn ingest<T>(
    spec: &PageSpec<T>,
    query: &Query<'_>,
    generation: SyncGeneration,
    fetched_at_unix: u64,
    existing: Option<&str>,
    body: &str,
) -> Result<IngestOutcome<T>, BridgeError>
where
    T: Serialize + DeserializeOwned,
{
    let cache_path = spec.cache_path(query).map_err(BridgeError::Query)?;
    let existing_state = match existing {
        None => ExistingCache::Absent,
        Some(json) => match decode_cache(spec, query.term, json) {
            Ok(envelope) if spec.is_empty(&envelope.payload) => ExistingCache::Empty,
            Ok(_) => ExistingCache::NonEmpty,
            Err(_) => ExistingCache::Absent,
        },
    };
    let outcome = (spec.parse)(body, fetched_at_unix);
    Ok(match decide_for_spec(spec, existing_state, outcome) {
        CacheDecision::Store(payload) => IngestOutcome::Store {
            json: encode_cache(spec, query.term, generation, fetched_at_unix, &payload)?,
            cache_path,
            suspect_empty: false,
            payload,
        },
        CacheDecision::StoreSuspectEmpty(payload) => IngestOutcome::Store {
            json: encode_cache(spec, query.term, generation, fetched_at_unix, &payload)?,
            cache_path,
            suspect_empty: true,
            payload,
        },
        CacheDecision::KeepExisting(reason) => IngestOutcome::KeepExisting { reason },
        CacheDecision::Reject(error) => IngestOutcome::Reject { error },
    })
}

// ---------------------------------------------------------------------------
// Screen-ready domain records. Clean MITAOE shapes: derived display
// values are resolved here (once, in Rust) so Kotlin renders, never
// recomputes. `Option` still means "the ERP did not show it", never 0.
// ---------------------------------------------------------------------------

/// One course's attendance line, ready to render.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErpAttendanceCourse {
    pub course_code: String,
    pub course_name: String,
    /// `Theory` / `Lab` / the ERP's verbatim label.
    pub course_type: String,
    pub classes_total: u32,
    pub classes_present: u32,
    pub classes_absent: u32,
    pub classes_od: u32,
    /// Percent to display: the ERP-printed figure when present and sane,
    /// else the conservative present-only computed figure.
    pub display_percent: Option<f32>,
    /// Present + absent + OD equals total; `false` is a consistency
    /// warning for the screen, never a reason to blank it.
    pub counts_add_up: bool,
    /// Planner verdicts, withheld (`None`) while whether the ERP counts
    /// OD as attended is unmeasured (`OdRule::Unknown`): a guessed rule
    /// must never tell a student they may skip into detention.
    pub skippable: Option<u32>,
    pub classes_needed: Option<u32>,
}

/// The attendance page, ready to render.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErpAttendance {
    pub semester: Option<String>,
    pub session: Option<String>,
    pub summary_total: u32,
    pub summary_present: u32,
    pub summary_absent: u32,
    pub summary_od: u32,
    pub summary_percent: Option<f32>,
    /// Summary boxes equal the sum of the course rows (warning if not).
    pub summary_matches_courses: bool,
    pub courses: Vec<ErpAttendanceCourse>,
    pub fetched_at_unix: u64,
}

impl From<&AttendanceData> for ErpAttendance {
    fn from(data: &AttendanceData) -> Self {
        Self {
            semester: data.semester.clone(),
            session: data.session.clone(),
            summary_total: data.summary.total,
            summary_present: data.summary.present,
            summary_absent: data.summary.absent,
            summary_od: data.summary.od,
            summary_percent: data.summary.percent,
            summary_matches_courses: data.summary_matches_courses(),
            courses: data
                .courses
                .iter()
                .map(|course| ErpAttendanceCourse {
                    course_code: course.course_code.clone(),
                    course_name: course.course_name.clone(),
                    course_type: course.course_type.label().to_string(),
                    classes_total: course.classes_total,
                    classes_present: course.classes_present,
                    classes_absent: course.classes_absent,
                    classes_od: course.classes_od,
                    display_percent: course.percent(),
                    counts_add_up: course.counts_add_up(),
                    skippable: course.skippable_with_rule(
                        erp_proto::types::ATTENDANCE_THRESHOLD_PERCENT,
                        OdRule::Unknown,
                    ),
                    classes_needed: course.classes_needed_with_rule(
                        erp_proto::types::ATTENDANCE_THRESHOLD_PERCENT,
                        OdRule::Unknown,
                    ),
                })
                .collect(),
            fetched_at_unix: data.fetched_at_unix,
        }
    }
}

/// One weekly timetable slot, ready to render. The ERP supplies slot +
/// course code only: no faculty/room fields exist here to invent, and
/// `course_name` stays `None` until a Course Registered join fills it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErpTimetableSlot {
    /// `Mon` … `Sun`.
    pub weekday: String,
    pub slot_label: String,
    pub start_min: Option<u16>,
    pub end_min: Option<u16>,
    pub course_code: String,
    pub course_name: Option<String>,
}

/// The timetable page, slots ordered Mon→Sun then by start time
/// (unparseable slot labels last within their day, label order kept).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErpTimetable {
    pub semester: Option<String>,
    pub session: Option<String>,
    pub slots: Vec<ErpTimetableSlot>,
    pub fetched_at_unix: u64,
}

fn weekday_rank(day: Weekday) -> u8 {
    match day {
        Weekday::Mon => 0,
        Weekday::Tue => 1,
        Weekday::Wed => 2,
        Weekday::Thu => 3,
        Weekday::Fri => 4,
        Weekday::Sat => 5,
        Weekday::Sun => 6,
    }
}

fn weekday_label(day: Weekday) -> &'static str {
    match day {
        Weekday::Mon => "Mon",
        Weekday::Tue => "Tue",
        Weekday::Wed => "Wed",
        Weekday::Thu => "Thu",
        Weekday::Fri => "Fri",
        Weekday::Sat => "Sat",
        Weekday::Sun => "Sun",
    }
}

impl From<&TimetableData> for ErpTimetable {
    fn from(data: &TimetableData) -> Self {
        let mut ordered: Vec<&erp_proto::types::TimetableSlot> = data.slots.iter().collect();
        // Stable sort: equal keys keep ERP order.
        ordered.sort_by_key(|slot| {
            (
                weekday_rank(slot.weekday),
                slot.start_min.unwrap_or(u16::MAX),
            )
        });
        Self {
            semester: data.semester.clone(),
            session: data.session.clone(),
            slots: ordered
                .into_iter()
                .map(|slot| ErpTimetableSlot {
                    weekday: weekday_label(slot.weekday).to_string(),
                    slot_label: slot.slot_label.clone(),
                    start_min: slot.start_min,
                    end_min: slot.end_min,
                    course_code: slot.course_code.clone(),
                    course_name: slot.course_name.clone(),
                })
                .collect(),
            fetched_at_unix: data.fetched_at_unix,
        }
    }
}

/// One Fees Details row, amounts integer paise, read-only display.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErpFeeRow {
    pub year: String,
    pub semester: Option<String>,
    pub category: String,
    pub total_paise: i64,
    pub paid_paise: i64,
    pub balance_paise: i64,
    pub concession_paise: i64,
    pub refund_paise: i64,
    pub total_due_paise: i64,
}

/// One instalment's read-only schedule info. There is deliberately no
/// pay action, gateway or hand-off anywhere in these records: payment
/// is permanently out of the app (Kunal's decision); the ERP payment
/// pages are never navigated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErpFeeInstallment {
    pub label: Option<String>,
    pub due_date: Option<String>,
    pub fine_paise: Option<i64>,
    pub payable_paise: Option<i64>,
}

/// A fee ledger (academic or hostel), ready to render, read-only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErpFees {
    /// `Academic` or `Hostel`.
    pub kind: String,
    pub rows: Vec<ErpFeeRow>,
    pub installments: Vec<ErpFeeInstallment>,
    /// Sum of the ERP-printed row balances / Total Due column (paise).
    pub balance_paise: i64,
    pub total_due_paise: i64,
    /// Every row and instalment settled (per-row, never netted).
    pub is_cleared: bool,
    /// Earliest due date with an amount still due, when one is printed.
    pub next_due_date: Option<String>,
    pub fetched_at_unix: u64,
}

impl From<&FeeStatus> for ErpFees {
    fn from(data: &FeeStatus) -> Self {
        Self {
            kind: match data.kind {
                FeeKind::Academic => "Academic".to_string(),
                FeeKind::Hostel => "Hostel".to_string(),
            },
            rows: data
                .rows
                .iter()
                .map(|row| ErpFeeRow {
                    year: row.year.clone(),
                    semester: row.semester.clone(),
                    category: row.category.clone(),
                    total_paise: row.total_paise,
                    paid_paise: row.paid_paise,
                    balance_paise: row.balance_paise,
                    concession_paise: row.concession_paise,
                    refund_paise: row.refund_paise,
                    total_due_paise: row.total_due_paise,
                })
                .collect(),
            installments: data
                .installments
                .iter()
                .map(|installment| ErpFeeInstallment {
                    label: installment.label.clone(),
                    due_date: installment.due_date.clone(),
                    fine_paise: installment.fine_paise,
                    payable_paise: installment.payable_paise,
                })
                .collect(),
            balance_paise: data.balance_paise(),
            total_due_paise: data.total_due_paise(),
            is_cleared: data.is_cleared(),
            next_due_date: data.next_due_date().map(str::to_string),
            fetched_at_unix: data.fetched_at_unix,
        }
    }
}

/// One notice, ready to render. `attachment_url` is only ever a plain
/// public https URL: session-discovered hrefs are dropped by the parser
/// before the payload (and therefore this record) exists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
    pub attachment_url: Option<String>,
}

/// The notices page, ready to render, ERP order kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErpNotices {
    pub notices: Vec<ErpNotice>,
    pub fetched_at_unix: u64,
}

impl From<&NoticesData> for ErpNotices {
    fn from(data: &NoticesData) -> Self {
        Self {
            notices: data
                .notices
                .iter()
                .map(|notice| ErpNotice {
                    id: notice.id.clone(),
                    title: notice.title.clone(),
                    date: notice.date.clone(),
                    category: notice.category.clone(),
                    body: notice.body.clone(),
                    source: notice.source.clone(),
                    expires_on: notice.expires_on.clone(),
                    has_attachment: notice.attachment.is_some(),
                    attachment_label: notice
                        .attachment
                        .as_ref()
                        .and_then(|attachment| attachment.label.clone()),
                    attachment_url: notice
                        .attachment
                        .as_ref()
                        .and_then(|attachment| attachment.url.clone()),
                })
                .collect(),
            fetched_at_unix: data.fetched_at_unix,
        }
    }
}

#[cfg(test)]
mod tests;
