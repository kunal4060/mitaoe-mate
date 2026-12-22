//! The MITAOE ERP data-layer bridge: parsed `erp-proto` page payloads to
//! the app's cache and to screen-ready domain records.
//!
//! Path (docs/DATA-LAYER-BRIDGE.md): a transport body is parsed by the
//! page's [`PageSpec`] into its typed `erp-proto` payload, the
//! [`cache_guard`] decides whether that outcome may replace the cache,
//! and a stored payload is wrapped in a stamped JSON envelope at the
//! spec's `cache_path`. Screens never read the envelope: on read, the
//! payload is converted into the clean MITAOE domain records below
//! (`ErpAttendance`, `ErpTimetable`, `ErpFees`, `ErpNotices`, and since
//! bridge increment 2 also `ErpInternalMarks` (+ detail popup),
//! `ErpResults`, `ErpExamSchedule`, `ErpHolidays`, `ErpPlacements`,
//! `ErpCourseRegistered`, `ErpProfile`) — derived display values
//! (ERP-printed percent preferred, fee balance/due sums, cleared/next-due
//! verdicts, weekday slot order, marks totals, credit sums, date order)
//! are computed at read time, never cached, so a derivation fix never
//! needs a cache migration. An absent optional stays `None`, never 0 or
//! an invented value; `ErpProfile` is a redacted subset (no email, phone
//! or generic extra fields, and no credential field exists anywhere).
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
    AttendanceData, CourseRegisteredData, ExamRegistrationKind, ExamScheduleData, FeeKind,
    FeeStatus, HolidaysData, InternalMarkComponent, InternalMarksData, InternalMarksDetailData,
    NoticesData, OdRule, PlacementData, ResultData, StudentProfile, TimetableData, Weekday,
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

// ---------------------------------------------------------------------------
// Bridge increment 2: the next high-value pages on the same pattern.
// `ingest`/`encode_cache`/`decode_cache` above are generic over the
// payload, so these pages needed no seam change — only records. Derived
// values are resolved at read; absent optionals stay `None`.
// ---------------------------------------------------------------------------

/// A printed figure that is safe to display: finite and non-negative.
/// A NaN/inf/negative value (corrupt cache) becomes `None`, never a
/// number a screen would render as real. A printed 0 stays 0 — that is
/// the ERP's figure, not an absence.
fn sane_nonnegative(value: Option<f32>) -> Option<f32> {
    value.filter(|figure| figure.is_finite() && *figure >= 0.0)
}

/// Sum of printed credits, only when every row printed one: a partial
/// sum presented as a total would understate the load, and an empty
/// list has no total at all (`None`, never 0).
fn credit_total(credits: impl Iterator<Item = Option<f32>>) -> Option<f32> {
    let mut total = 0.0;
    let mut any = false;
    for credit in credits {
        total += sane_nonnegative(credit)?;
        any = true;
    }
    (any && total.is_finite()).then_some(total)
}

/// One Internal Marks component, ready to render. `obtained: None` is
/// "not yet declared", never 0.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErpInternalMarkComponent {
    /// Assessment Type verbatim as the ERP labels it.
    pub assessment_type: String,
    pub obtained: Option<f32>,
    /// Max as printed in the popup; `None` only if the ERP omits it.
    pub max: Option<f32>,
    /// Derived: the ERP has posted a mark for this component.
    pub is_declared: bool,
}

fn internal_mark_component(component: &InternalMarkComponent) -> ErpInternalMarkComponent {
    ErpInternalMarkComponent {
        assessment_type: component.assessment_type.clone(),
        obtained: sane_nonnegative(component.obtained),
        max: sane_nonnegative(component.max),
        is_declared: component.obtained.is_some(),
    }
}

/// Derived marks summary over one course's components. `obtained_total`
/// sums declared components only and is `None` when nothing is declared
/// (never a fake 0); a corrupt declared figure poisons it to `None`,
/// matching `InternalMarksCourse::obtained_total` in `erp-proto`.
struct MarksSummary {
    obtained_total: Option<f32>,
    declared_count: u32,
    percent_of_declared_max: Option<f32>,
}

fn marks_summary(components: &[InternalMarkComponent]) -> MarksSummary {
    let mut obtained = 0.0;
    let mut declared_max = 0.0;
    let mut declared_count = 0u32;
    let mut poisoned = false;
    let mut max_complete = true;
    for component in components {
        let Some(mark) = component.obtained else {
            continue;
        };
        declared_count += 1;
        if !mark.is_finite() || mark < 0.0 {
            poisoned = true;
            continue;
        }
        obtained += mark;
        match sane_nonnegative(component.max) {
            Some(max) if max > 0.0 => declared_max += max,
            _ => max_complete = false,
        }
    }
    let obtained_total =
        (!poisoned && declared_count > 0 && obtained.is_finite()).then_some(obtained);
    // Percent only over declared components whose maxima are all
    // printed: an undeclared component must not dilute it, and a
    // missing maximum must not shrink the denominator.
    let percent_of_declared_max = match obtained_total {
        Some(total) if max_complete && declared_max > 0.0 => {
            let percent = total / declared_max * 100.0;
            percent.is_finite().then_some(percent)
        }
        _ => None,
    };
    MarksSummary {
        obtained_total,
        declared_count,
        percent_of_declared_max,
    }
}

/// One course line of Internal Marks, ready to render. Components are
/// present only once the detail popup has been fetched and joined;
/// until then the totals honestly stay `None`/0-declared.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErpInternalMarksCourse {
    pub course_code: String,
    pub course_name: Option<String>,
    pub components: Vec<ErpInternalMarkComponent>,
    /// Derived at read: sum of declared components, `None` if none.
    pub obtained_total: Option<f32>,
    pub declared_count: u32,
    pub component_count: u32,
    /// Derived at read: obtained over the declared components' printed
    /// maxima; `None` while any declared maximum is unprinted.
    pub percent_of_declared_max: Option<f32>,
}

/// The Internal Marks page, ERP course order kept.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErpInternalMarks {
    pub semester: Option<String>,
    pub session: Option<String>,
    pub courses: Vec<ErpInternalMarksCourse>,
    pub fetched_at_unix: u64,
}

impl From<&InternalMarksData> for ErpInternalMarks {
    fn from(data: &InternalMarksData) -> Self {
        Self {
            semester: data.semester.clone(),
            session: data.session.clone(),
            courses: data
                .courses
                .iter()
                .map(|course| {
                    let summary = marks_summary(&course.components);
                    ErpInternalMarksCourse {
                        course_code: course.course_code.clone(),
                        course_name: course.course_name.clone(),
                        components: course
                            .components
                            .iter()
                            .map(internal_mark_component)
                            .collect(),
                        // The proto type's own total, same poison rule.
                        obtained_total: course.obtained_total(),
                        declared_count: summary.declared_count,
                        component_count: u32::try_from(course.components.len()).unwrap_or(u32::MAX),
                        percent_of_declared_max: summary.percent_of_declared_max,
                    }
                })
                .collect(),
            fetched_at_unix: data.fetched_at_unix,
        }
    }
}

/// The Internal Marks detail popup for one course, ready to render.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErpInternalMarksDetail {
    pub course_code: String,
    pub course_name: Option<String>,
    pub components: Vec<ErpInternalMarkComponent>,
    pub obtained_total: Option<f32>,
    pub declared_count: u32,
    pub component_count: u32,
    pub percent_of_declared_max: Option<f32>,
    pub fetched_at_unix: u64,
}

impl From<&InternalMarksDetailData> for ErpInternalMarksDetail {
    fn from(data: &InternalMarksDetailData) -> Self {
        let summary = marks_summary(&data.components);
        Self {
            course_code: data.course_code.clone(),
            course_name: data.course_name.clone(),
            components: data
                .components
                .iter()
                .map(internal_mark_component)
                .collect(),
            obtained_total: summary.obtained_total,
            declared_count: summary.declared_count,
            component_count: u32::try_from(data.components.len()).unwrap_or(u32::MAX),
            percent_of_declared_max: summary.percent_of_declared_max,
            fetched_at_unix: data.fetched_at_unix,
        }
    }
}

/// One course line on a semester result. Every figure is `Option`: the
/// result schema is provisional/unverified in `erp-proto`, so an absent
/// grade/credit/point stays absent, never 0.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErpResultCourse {
    pub course_code: String,
    pub course_name: Option<String>,
    pub credits: Option<f32>,
    pub grade: Option<String>,
    pub grade_points: Option<f32>,
    pub total_marks: Option<f32>,
}

/// The Result Details page, ready to render. Empty (nothing published)
/// is a legitimate state: `is_published` false, totals `None`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErpResults {
    pub semester: Option<String>,
    pub session: Option<String>,
    pub courses: Vec<ErpResultCourse>,
    pub sgpa: Option<f32>,
    pub cgpa: Option<f32>,
    /// Derived at read: any course row or printed SGPA/CGPA exists.
    pub is_published: bool,
    /// Derived at read: sum of credits when every course printed one.
    pub total_credits: Option<f32>,
    /// The ERP result schema was empty in recon and is unverified;
    /// screens must not present these figures as confirmed until a
    /// real published result verifies the columns.
    pub schema_verified: bool,
    pub fetched_at_unix: u64,
}

impl From<&ResultData> for ErpResults {
    fn from(data: &ResultData) -> Self {
        let sgpa = sane_nonnegative(data.sgpa);
        let cgpa = sane_nonnegative(data.cgpa);
        Self {
            semester: data.semester.clone(),
            session: data.session.clone(),
            courses: data
                .courses
                .iter()
                .map(|course| ErpResultCourse {
                    course_code: course.course_code.clone(),
                    course_name: course.course_name.clone(),
                    credits: sane_nonnegative(course.credits),
                    grade: course.grade.clone(),
                    grade_points: sane_nonnegative(course.grade_points),
                    total_marks: sane_nonnegative(course.total_marks),
                })
                .collect(),
            sgpa,
            cgpa,
            is_published: !data.courses.is_empty() || sgpa.is_some() || cgpa.is_some(),
            total_credits: credit_total(data.courses.iter().map(|course| course.credits)),
            schema_verified: false,
            fetched_at_unix: data.fetched_at_unix,
        }
    }
}

/// One exam sitting, ready to render. No venue/seat fields exist here:
/// seat numbers live on the Admit Card page, never invented.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErpExam {
    /// ISO date `YYYY-MM-DD` when parseable, else raw ERP text.
    pub date: String,
    pub slot_label: String,
    pub start_min: Option<u16>,
    pub end_min: Option<u16>,
    pub course_code: String,
    pub course_name: Option<String>,
    pub semester: Option<String>,
    /// `Regular` / `Backlog` / the ERP's verbatim label.
    pub registration_kind: String,
    /// Derived at read from the registration kind.
    pub is_backlog: bool,
}

/// The Exam Time Table, sittings ordered by date then start time
/// (stable: equal keys keep ERP order; unparseable slot labels last
/// within their day).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErpExamSchedule {
    pub semester: Option<String>,
    pub exams: Vec<ErpExam>,
    /// Derived at read.
    pub regular_count: u32,
    pub backlog_count: u32,
    pub fetched_at_unix: u64,
}

impl From<&ExamScheduleData> for ErpExamSchedule {
    fn from(data: &ExamScheduleData) -> Self {
        let mut exams: Vec<ErpExam> = data
            .exams
            .iter()
            .map(|exam| ErpExam {
                date: exam.date.clone(),
                slot_label: exam.slot_label.clone(),
                start_min: exam.start_min,
                end_min: exam.end_min,
                course_code: exam.course_code.clone(),
                course_name: exam.course_name.clone(),
                semester: exam.semester.clone(),
                registration_kind: match &exam.registration_kind {
                    ExamRegistrationKind::Regular => "Regular".to_string(),
                    ExamRegistrationKind::Backlog => "Backlog".to_string(),
                    ExamRegistrationKind::Other(label) => label.clone(),
                },
                is_backlog: exam.registration_kind == ExamRegistrationKind::Backlog,
            })
            .collect();
        exams.sort_by(|a, b| {
            a.date.cmp(&b.date).then_with(|| {
                a.start_min
                    .unwrap_or(u16::MAX)
                    .cmp(&b.start_min.unwrap_or(u16::MAX))
            })
        });
        let backlog_count =
            u32::try_from(exams.iter().filter(|exam| exam.is_backlog).count()).unwrap_or(u32::MAX);
        let regular_count = u32::try_from(exams.len()).unwrap_or(u32::MAX) - backlog_count;
        Self {
            semester: data.semester.clone(),
            exams,
            regular_count,
            backlog_count,
            fetched_at_unix: data.fetched_at_unix,
        }
    }
}

/// One holiday, ready to render.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErpHoliday {
    pub title: String,
    /// ISO date `YYYY-MM-DD` when parseable, else raw ERP text.
    pub date: String,
    /// Weekday label as printed, when present — never recomputed from
    /// the date, so a raw-text date cannot gain an invented weekday.
    pub day: Option<String>,
}

/// The Holiday List, ordered by date (stable for equal dates).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErpHolidays {
    pub holidays: Vec<ErpHoliday>,
    pub fetched_at_unix: u64,
}

impl From<&HolidaysData> for ErpHolidays {
    fn from(data: &HolidaysData) -> Self {
        let mut holidays: Vec<ErpHoliday> = data
            .holidays
            .iter()
            .map(|holiday| ErpHoliday {
                title: holiday.title.clone(),
                date: holiday.date.clone(),
                day: holiday.day.clone(),
            })
            .collect();
        holidays.sort_by(|a, b| a.date.cmp(&b.date));
        Self {
            holidays,
            fetched_at_unix: data.fetched_at_unix,
        }
    }
}

/// One placement drive, ready to render. Salary stays verbatim text
/// (a range or LPA figure as printed), never coerced to a number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErpPlacementDrive {
    pub company: String,
    /// ISO date `YYYY-MM-DD` when parseable, else raw ERP text;
    /// `None` when the ERP printed no date.
    pub date: Option<String>,
    pub salary: Option<String>,
    pub eligibility: Option<String>,
    /// Degree&Branch column, verbatim.
    pub degree_branch: Option<String>,
}

/// Placement Scheduled drives, ordered by date with undated drives
/// last (stable within equal dates).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErpPlacements {
    pub drives: Vec<ErpPlacementDrive>,
    pub fetched_at_unix: u64,
}

impl From<&PlacementData> for ErpPlacements {
    fn from(data: &PlacementData) -> Self {
        let mut drives: Vec<ErpPlacementDrive> = data
            .drives
            .iter()
            .map(|drive| ErpPlacementDrive {
                company: drive.company.clone(),
                date: drive.date.clone(),
                salary: drive.salary.clone(),
                eligibility: drive.eligibility.clone(),
                degree_branch: drive.degree_branch.clone(),
            })
            .collect();
        drives.sort_by_key(|drive| (drive.date.is_none(), drive.date.clone().unwrap_or_default()));
        Self {
            drives,
            fetched_at_unix: data.fetched_at_unix,
        }
    }
}

/// One registered course, ready to render.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErpRegisteredCourse {
    pub course_code: String,
    pub course_name: String,
    /// Credits as printed; a printed 0 (audit) stays 0, an unprinted
    /// credit stays `None`.
    pub credits: Option<f32>,
    pub is_audit: bool,
    pub is_honor: bool,
    pub is_backlog: bool,
    /// `Theory` / `Lab` / the ERP's verbatim label, when printed.
    pub course_type: Option<String>,
    pub session: Option<String>,
    pub semester: Option<String>,
}

/// The Course Registered page, ERP order kept. Also the join source
/// that fills timetable course names (see
/// [`ErpTimetable::fill_course_names`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErpCourseRegistered {
    pub session: Option<String>,
    pub semester: Option<String>,
    pub courses: Vec<ErpRegisteredCourse>,
    pub registration_slip_available: bool,
    /// Derived at read: sum of credits when every course printed one.
    pub total_credits: Option<f32>,
    /// Derived at read.
    pub audit_count: u32,
    pub honor_count: u32,
    pub backlog_count: u32,
    pub fetched_at_unix: u64,
}

impl From<&CourseRegisteredData> for ErpCourseRegistered {
    fn from(data: &CourseRegisteredData) -> Self {
        let count = |pick: fn(&ErpRegisteredCourse) -> bool, courses: &[ErpRegisteredCourse]| {
            u32::try_from(courses.iter().filter(|course| pick(course)).count()).unwrap_or(u32::MAX)
        };
        let courses: Vec<ErpRegisteredCourse> = data
            .courses
            .iter()
            .map(|course| ErpRegisteredCourse {
                course_code: course.course_code.clone(),
                course_name: course.course_name.clone(),
                credits: sane_nonnegative(course.credits),
                is_audit: course.is_audit,
                is_honor: course.is_honor,
                is_backlog: course.is_backlog,
                course_type: course
                    .course_type
                    .as_ref()
                    .map(|course_type| course_type.label().to_string()),
                session: course.session.clone(),
                semester: course.semester.clone(),
            })
            .collect();
        Self {
            session: data.session.clone(),
            semester: data.semester.clone(),
            audit_count: count(|course| course.is_audit, &courses),
            honor_count: count(|course| course.is_honor, &courses),
            backlog_count: count(|course| course.is_backlog, &courses),
            courses,
            registration_slip_available: data.registration_slip_available,
            total_credits: credit_total(data.courses.iter().map(|course| course.credits)),
            fetched_at_unix: data.fetched_at_unix,
        }
    }
}

impl ErpTimetable {
    /// Fills absent slot course names from the Course Registered join,
    /// by exact course code. A name the ERP already printed is never
    /// overwritten, and an unmatched code stays `None` — never a
    /// guessed name. Read-time only; the cached timetable is untouched.
    pub fn fill_course_names(&mut self, registered: &ErpCourseRegistered) {
        for slot in &mut self.slots {
            if slot.course_name.is_none() {
                slot.course_name = registered
                    .courses
                    .iter()
                    .find(|course| course.course_code == slot.course_code)
                    .map(|course| course.course_name.clone());
            }
        }
    }
}

/// The student's profile, redacted subset ready to render: identity and
/// enrolment fields only. Email, phone and the payload's generic
/// `extra` fields are deliberately dropped here, and no credential,
/// password or session field exists in this record. Manual `Debug`
/// (presence only), mirroring `erp-proto`'s `StudentProfile`, so
/// formatting one can never leak name/PRN into a log.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErpProfile {
    pub name: String,
    /// PRN / enrolment number as printed.
    pub prn: Option<String>,
    pub programme: Option<String>,
    pub branch: Option<String>,
    pub semester: Option<String>,
    pub division: Option<String>,
    pub batch: Option<String>,
    /// Derived at read: `programme · branch` with whichever parts the
    /// ERP printed; `None` when it printed neither.
    pub display_subtitle: Option<String>,
    pub fetched_at_unix: u64,
}

impl fmt::Debug for ErpProfile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ErpProfile")
            .field("name", &"<redacted>")
            .field("prn", &self.prn.is_some())
            .field("programme", &self.programme.is_some())
            .field("branch", &self.branch.is_some())
            .field("semester", &self.semester.is_some())
            .field("fetched_at_unix", &self.fetched_at_unix)
            .finish()
    }
}

impl From<&StudentProfile> for ErpProfile {
    fn from(data: &StudentProfile) -> Self {
        let subtitle_parts: Vec<&str> = [data.programme.as_deref(), data.branch.as_deref()]
            .into_iter()
            .flatten()
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .collect();
        Self {
            name: data.name.clone(),
            prn: data.prn.clone(),
            programme: data.programme.clone(),
            branch: data.branch.clone(),
            semester: data.semester.clone(),
            division: data.division.clone(),
            batch: data.batch.clone(),
            display_subtitle: (!subtitle_parts.is_empty()).then(|| subtitle_parts.join(" · ")),
            fetched_at_unix: data.fetched_at_unix,
        }
    }
}

#[cfg(test)]
mod tests;
