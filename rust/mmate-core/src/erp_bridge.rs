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
//! `ErpCourseRegistered`, `ErpProfile`, and since the converter
//! increment also `ErpDashboard`, `ErpExamRegistration`,
//! `ErpAdmitCard`, `ErpStudentDetail`, `ErpOdRecords`,
//! `ErpAssignments`, `ErpMentor`, `ErpFeedback`,
//! `ErpGrievanceHistory`) — derived display values
//! (computed percent kept apart from the ERP-printed one, fee outstanding sum, cleared/next-due
//! verdicts, weekday slot order, marks totals, credit sums, date order)
//! are computed at read time, never cached, so a derivation fix never
//! needs a cache migration. An absent optional stays `None`, never 0 or
//! an invented value; `ErpProfile` is a redacted subset (no email, phone
//! or generic extra fields, and no credential field exists anywhere).
//!
//! This is the clean analogue of the legacy path (`page-proto` payloads
//! cached as JSON, `erp-analytics` records handed to FFI): no legacy
//! ERP shape is reused, and nothing here logs in, fetches, or touches
//! the network — [`ingest`] takes an already-fetched body, so the whole
//! bridge is testable from fixtures with no ERP session. Fees stay
//! read-only display: no pay/gateway/hand-off field exists in the
//! domain records or the cached payload.
//!
//! Cache file I/O (atomic write, read envelope, generation guard,
//! demo/real namespaces, sign-out teardown) lives in
//! [`cache_io`], over the existing `store` filesystem port.
//!
//! FFI increment (22 Dec 2026): `ErpFees`/`ErpNotices` (and their row
//! types) moved to `mmate_domain::erp_pages` with `boltffi::data`, and
//! `PageId::Fees`/`Notices` + `PageContent::Fees`/`Notices` carry them
//! to Kotlin — re-exported below so this module stays the one bridge
//! path. Every bridge record now lives there the same way (the
//! bridge-local `ErpPlacements`/`ErpCourseRegistered` duplicates were
//! deleted in the converter increment; same name and serde shape, so
//! no stored record changed), and conversion is a free
//! `<page>_record` function per page — a `From` impl would be an
//! orphan for every one of them.
//!
//! Watch increment (22 Dec 2026): the fees/notices watch rows read
//! [`cache_io`] envelopes (`Core::cached_fees`/`cached_notices`,
//! identity-gated demo/real namespaces; demo sign-in seeds the demo
//! envelopes from the bundle), and the Kotlin screens consume them
//! via `rememberPage` (demo data only on the explicit demo account).
//! Fetch is wired (23 Dec 2026): a real account fetches through
//! the signed-in session's ERP client and ingests owner-stamped;
//! the sync sweep ([`sweep`]: TTL planner + executor, change-inbox
//! diffs) runs stale-only from the open-app scheduler and
//! `ForceAll` on manual refresh. See docs/DATA-LAYER-BRIDGE.md.
//!
//! Change-inbox increment (22 Dec 2026): the legacy
//! `pages/changes.rs` inbox (legacy page diffs into `changes.json`)
//! is deleted; the clean inbox ([`inbox`]) persists the sweep's
//! structured `InboxChange`s as `ErpInboxChange` records inside
//! the cache namespace, and Kotlin renders them from the fields.

pub(crate) mod cache_io;
pub(crate) mod inbox;
pub(crate) mod sweep;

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
    AdmitCardData, AssignmentsData, AttendanceData, CourseRegisteredData, DashboardData,
    DetailSection, ExamRegistrationData, ExamRegistrationKind, ExamScheduleData, ExamSlot, FeeKind,
    FeeStatus, FeedbackData, GrievanceData, Holiday, HolidaysData, InternalMarkComponent,
    InternalMarksData, InternalMarksDetailData, LabelValue, MentorData, Notice, NoticesData,
    OdRecordsData, PhotoPattern, PhotoSrcShape, PlacementData, PlacementDrive, RecordRow,
    ResultData, StudentDetailData, StudentProfile, TimetableData, TimetableSlot, Weekday,
};

/// The bridge records live in `mmate-domain` (below this crate) so
/// `PageContent` can hold them over BoltFFI; re-exported so bridge
/// callers keep one path. Conversion from the parsed payloads is the
/// `<page>_record` functions below ([`fees_record`],
/// [`notices_record`], [`attendance_record`], [`timetable_record`],
/// [`exam_schedule_record`], [`internal_marks_record`],
/// [`results_record`], [`profile_record`], [`dashboard_record`],
/// [`exam_registration_record`], [`admit_card_record`],
/// [`student_detail_record`], [`course_registered_record`],
/// [`od_records_record`], [`placements_record`],
/// [`assignments_record`], [`mentor_record`], [`feedback_record`],
/// [`grievance_history_record`]) — a `From` impl would be an orphan
/// (neither type is local to this crate).
pub use mmate_domain::erp_pages::{
    ErpAcademicCalendar, ErpAdmitCard, ErpAdmitCardRow, ErpAssignments, ErpAttendance,
    ErpAttendanceCourse, ErpCalendarEvent, ErpCalendarEventKind, ErpCourseRegistered, ErpDashboard,
    ErpDashboardAttendanceRow, ErpDetailSection, ErpExam, ErpExamRegistration,
    ErpExamRegistrationRow, ErpExamSchedule, ErpFeeInstallment, ErpFeeRow, ErpFeedback, ErpFees,
    ErpGrievanceHistory, ErpHoliday, ErpHolidays, ErpInboxChange, ErpInboxChangeDetail,
    ErpInboxKind, ErpInboxNotificationBatch, ErpInternalMarkComponent, ErpInternalMarks,
    ErpInternalMarksCourse, ErpLabelValue, ErpMentor, ErpNotice, ErpNotices, ErpOdRecord,
    ErpOdRecords, ErpPhotoPattern, ErpPhotoSrcShape, ErpPlacementDrive, ErpPlacements, ErpProfile,
    ErpRecordRow, ErpRegisteredCourse, ErpResultCourse, ErpResultSummary, ErpResults,
    ErpStudentDetail, ErpTimetable, ErpTimetableSlot, ErpTodayTimetableEntry,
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
    /// Envelope was stamped for another student (or not stamped at
    /// all): an orphaned cache a failed teardown left behind must
    /// never be inherited by the next account. The stamp itself is
    /// never carried in the error.
    WrongOwner { page: &'static str },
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
            BridgeError::WrongOwner { page } => {
                write!(f, "cached {page} payload belongs to another student")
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
    /// Hash of the username this envelope was fetched for
    /// (`cache_io::owner_stamp`), never the username itself and
    /// never a credential. `None` only in envelopes written before
    /// owner stamping (or by owner-less test stores); a reader that
    /// knows its student refuses those as another student's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    pub payload: T,
}

/// Wraps `payload` in its stamped envelope JSON for `spec`, with no
/// owner stamp (fixtures and owner-less stores). Production writes
/// go through [`encode_cache_owned`].
pub fn encode_cache<T: Serialize>(
    spec: &PageSpec<T>,
    term: Option<&TermKey>,
    generation: SyncGeneration,
    fetched_at_unix: u64,
    payload: &T,
) -> Result<String, BridgeError> {
    encode_cache_owned(spec, term, generation, fetched_at_unix, None, payload)
}

/// [`encode_cache`] stamped with the fetching student's owner hash,
/// so a later account can never inherit this envelope even if
/// sign-out teardown failed or was skipped.
pub fn encode_cache_owned<T: Serialize>(
    spec: &PageSpec<T>,
    term: Option<&TermKey>,
    generation: SyncGeneration,
    fetched_at_unix: u64,
    owner: Option<&str>,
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
        owner: owner.map(str::to_string),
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
    decode_cache_owned(spec, expected_term, None, json)
}

/// [`decode_cache`] for a reader that knows its student: when
/// `expected_owner` is given, an envelope stamped for anyone else —
/// or not stamped at all — is [`BridgeError::WrongOwner`], which
/// every cache reader treats as absent. `None` skips the check
/// (fixtures and owner-less stores only).
pub fn decode_cache_owned<T: DeserializeOwned>(
    spec: &PageSpec<T>,
    expected_term: Option<&TermKey>,
    expected_owner: Option<&str>,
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
    if let Some(expected) = expected_owner
        && envelope.owner.as_deref() != Some(expected)
    {
        return Err(BridgeError::WrongOwner { page: spec.name });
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
    ingest_outcome(
        spec,
        query,
        generation,
        fetched_at_unix,
        None,
        existing,
        (spec.parse)(body, fetched_at_unix),
    )
}

/// [`ingest`] for a payload the session client already parsed
/// (`erp_client::ErpClient::fetch_page` returns the typed payload
/// and discards the HTML, so there is no body to re-parse): the
/// same cache guard decides, against the same existing envelope,
/// and the stored envelope carries `owner`'s stamp. An existing
/// envelope stamped for another student counts as absent, so a
/// fresh fetch overwrites an orphan instead of being kept behind
/// it. `outcome` is a `Result` so a fetch/parse failure the client
/// already classified goes through the guard exactly as a body
/// parse failure does.
pub fn ingest_parsed<T>(
    spec: &PageSpec<T>,
    query: &Query<'_>,
    generation: SyncGeneration,
    fetched_at_unix: u64,
    owner: Option<&str>,
    existing: Option<&str>,
    outcome: Result<T, ErpError>,
) -> Result<IngestOutcome<T>, BridgeError>
where
    T: Serialize + DeserializeOwned,
{
    ingest_outcome(
        spec,
        query,
        generation,
        fetched_at_unix,
        owner,
        existing,
        outcome,
    )
}

fn ingest_outcome<T>(
    spec: &PageSpec<T>,
    query: &Query<'_>,
    generation: SyncGeneration,
    fetched_at_unix: u64,
    owner: Option<&str>,
    existing: Option<&str>,
    outcome: Result<T, ErpError>,
) -> Result<IngestOutcome<T>, BridgeError>
where
    T: Serialize + DeserializeOwned,
{
    let cache_path = spec.cache_path(query).map_err(BridgeError::Query)?;
    let existing_state = match existing {
        None => ExistingCache::Absent,
        Some(json) => match decode_cache_owned(spec, query.term, owner, json) {
            Ok(envelope) if spec.is_empty(&envelope.payload) => ExistingCache::Empty,
            Ok(_) => ExistingCache::NonEmpty,
            Err(_) => ExistingCache::Absent,
        },
    };
    Ok(match decide_for_spec(spec, existing_state, outcome) {
        CacheDecision::Store(payload) => IngestOutcome::Store {
            json: encode_cache_owned(
                spec,
                query.term,
                generation,
                fetched_at_unix,
                owner,
                &payload,
            )?,
            cache_path,
            suspect_empty: false,
            payload,
        },
        CacheDecision::StoreSuspectEmpty(payload) => IngestOutcome::Store {
            json: encode_cache_owned(
                spec,
                query.term,
                generation,
                fetched_at_unix,
                owner,
                &payload,
            )?,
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

/// The attendance record for a parsed attendance payload: ERP
/// summary boxes and printed percents verbatim, computed percent
/// apart, and planner verdicts from the clean domain planner under
/// [`AttendanceRule::UNKNOWN`] — MITAOE's threshold and OD-counting
/// rule are unmeasured, so unknown means no verdict and no
/// threshold is hard-coded here.
pub fn attendance_record(data: &AttendanceData) -> ErpAttendance {
    ErpAttendance {
        semester: data.semester.clone(),
        session: data.session.clone(),
        summary_total: data.summary.total,
        summary_present: data.summary.present,
        summary_absent: data.summary.absent,
        summary_od: data.summary.od,
        summary_percent: data
            .summary
            .percent
            .filter(|p| p.is_finite() && (0.0..=100.0).contains(p)),
        summary_matches_courses: data.summary_matches_courses(),
        courses: data
            .courses
            .iter()
            .map(|course| {
                let verdict = mmate_domain::attendance_planner::planner_verdict(
                    course.classes_present,
                    course.classes_total,
                    course.classes_od,
                    mmate_domain::attendance_planner::AttendanceRule::UNKNOWN,
                );
                ErpAttendanceCourse {
                    course_code: course.course_code.clone(),
                    course_name: course.course_name.clone(),
                    course_type: course.course_type.label().to_string(),
                    component: course.component.clone(),
                    faculty_name: course.faculty_name.clone(),
                    classes_total: course.classes_total,
                    classes_present: course.classes_present,
                    classes_absent: course.classes_absent,
                    classes_od: course.classes_od,
                    erp_percent: course
                        .erp_percent
                        .filter(|p| p.is_finite() && (0.0..=100.0).contains(p)),
                    computed_percent: course.computed_percent(),
                    counts_add_up: course.counts_add_up(),
                    skippable: verdict.map(|v| v.skippable),
                    classes_needed: verdict.and_then(|v| v.classes_needed),
                }
            })
            .collect(),
        fetched_at_unix: data.fetched_at_unix,
    }
}

/// Slot minutes a screen may format: a corrupt cache value past the
/// day (or an end before its start) is no time, never "25:00". An end
/// of exactly 1440 (midnight) stands; a start there does not.
fn sane_slot_minutes(start_min: Option<u16>, end_min: Option<u16>) -> (Option<u16>, Option<u16>) {
    let start = start_min.filter(|start| *start < 1440);
    let end = end_min
        .filter(|end| *end <= 1440)
        .filter(|end| start.is_none_or(|start| *end >= start));
    (start, end)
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

fn timetable_slot_record(slot: &TimetableSlot) -> ErpTimetableSlot {
    let (start_min, end_min) = sane_slot_minutes(slot.start_min, slot.end_min);
    ErpTimetableSlot {
        weekday: weekday_label(slot.weekday).to_string(),
        slot_label: slot.slot_label.clone(),
        start_min,
        end_min,
        course_code: slot.course_code.clone(),
        course_name: present_name(slot.course_name.as_deref()).map(str::to_string),
    }
}

/// Slots ordered Mon→Sun then start time (stable: equal keys keep
/// ERP order), shared by the timetable page and the dashboard's
/// Class Time Table widget so a slot means the same on both.
fn timetable_slot_records(slots: &[TimetableSlot]) -> Vec<ErpTimetableSlot> {
    let mut ordered: Vec<&TimetableSlot> = slots.iter().collect();
    ordered.sort_by_key(|slot| {
        (
            weekday_rank(slot.weekday),
            sane_slot_minutes(slot.start_min, slot.end_min)
                .0
                .unwrap_or(u16::MAX),
        )
    });
    ordered.into_iter().map(timetable_slot_record).collect()
}

/// The timetable record for a parsed timetable payload: slots
/// ordered Mon→Sun then start time, corrupt slot minutes dropped to
/// `None` (see `sane_slot_minutes`). Course names the ERP did not
/// print stay `None` until [`fill_timetable_course_names`] joins them.
pub fn timetable_record(data: &TimetableData) -> ErpTimetable {
    ErpTimetable {
        semester: data.semester.clone(),
        session: data.session.clone(),
        slots: timetable_slot_records(&data.slots),
        fetched_at_unix: data.fetched_at_unix,
    }
}

/// The fees record for a parsed Fees Details payload: derived
/// outstanding sum and cleared/next-due verdicts resolved here, at
/// read time. Read-only — no pay/gateway/hand-off value is produced.
pub fn fees_record(data: &FeeStatus) -> ErpFees {
    ErpFees {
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
                applied_paise: row.applied_paise,
                paid_paise: row.paid_paise,
                excess_paise: row.excess_paise,
                outstanding_paise: row.outstanding_paise,
                receipt_date: row.receipt_date.clone(),
                receipt_no: row.receipt_no.clone(),
                cancelled: row.cancelled.clone(),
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
        outstanding_paise: data.outstanding_paise(),
        is_cleared: data.is_cleared(),
        next_due_date: data.next_due_date().map(str::to_string),
        fetched_at_unix: data.fetched_at_unix,
    }
}

/// The notices record for a parsed notices payload, ERP order kept,
/// attachment affordance lifted. `attachment_url` is always `None`:
/// the parser never stores an attachment URL (session hrefs are
/// re-discovered live by the host), so only the label survives.
fn notice_record(notice: &Notice) -> ErpNotice {
    ErpNotice {
        id: notice.id.clone(),
        title: notice.title.clone(),
        date: notice.date.clone(),
        category: notice.category.clone(),
        body: notice.body.clone(),
        source: notice.source.clone(),
        expires_on: notice.expires_on.clone(),
        // An attachment object with neither label nor URL
        // (corrupt cache) is no affordance to offer.
        has_attachment: notice.attachment.as_ref().is_some_and(|attachment| {
            attachment
                .label
                .as_deref()
                .is_some_and(|label| !label.trim().is_empty())
                || attachment.url.is_some()
        }),
        attachment_label: notice
            .attachment
            .as_ref()
            .and_then(|attachment| present_name(attachment.label.as_deref()))
            .map(str::to_string),
        // Never surfaced, even if a tampered cache payload
        // carries one: URLs are re-discovered live.
        attachment_url: None,
    }
}

fn notice_records(notices: &[Notice]) -> Vec<ErpNotice> {
    notices.iter().map(notice_record).collect()
}

pub fn notices_record(data: &NoticesData) -> ErpNotices {
    ErpNotices {
        notices: notice_records(&data.notices),
        fetched_at_unix: data.fetched_at_unix,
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

/// Sort key for a printed date: ISO `YYYY-MM-DD` dates in chronological
/// (lexicographic) order first, raw ERP text after them — a raw date
/// ("02/01/2027") has no honest position among ISO ones, and sorting it
/// lexicographically interleaved it as if it did.
fn date_order_key(date: &str) -> (bool, &str) {
    (!is_iso_date(date), date)
}

fn is_iso_date(date: &str) -> bool {
    // A real calendar date, not merely ISO-shaped: `2027-02-31` and
    // `0000-01-01` sorted as honest chronological dates among real ones.
    mmate_domain::foundations::dates::iso_day_number(date).is_some()
}

fn internal_mark_component(component: &InternalMarkComponent) -> ErpInternalMarkComponent {
    let obtained = sane_nonnegative(component.obtained);
    ErpInternalMarkComponent {
        assessment_type: component.assessment_type.clone(),
        obtained,
        max: sane_nonnegative(component.max),
        // A corrupt declared figure (NaN/negative) relays as no figure
        // above; calling it declared would show "declared, blank".
        is_declared: obtained.is_some(),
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
        if !mark.is_finite() || mark < 0.0 {
            // Poison for the total, but not a declared mark a screen
            // can show (as `is_declared` on the component itself).
            poisoned = true;
            continue;
        }
        declared_count += 1;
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

/// The Internal Marks page record from its parsed payload, derived
/// totals/percents resolved at read (see the record's field docs).
pub fn internal_marks_record(data: &InternalMarksData) -> ErpInternalMarks {
    ErpInternalMarks {
        semester: data.semester.clone(),
        session: data.session.clone(),
        courses: data
            .courses
            .iter()
            .map(|course| {
                let summary = marks_summary(&course.components);
                ErpInternalMarksCourse {
                    course_code: course.course_code.clone(),
                    course_name: present_name(course.course_name.as_deref()).map(str::to_string),
                    obtained: sane_nonnegative(course.obtained),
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
            course_name: present_name(data.course_name.as_deref()).map(str::to_string),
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

/// The Result Details record from its parsed payload: printed
/// figures verbatim (sanitised only against non-finite/negative
/// corruption), summaries in printed order. Display-only — no GPA
/// planner derives from it while MITAOE's grade-point scale and
/// CGPA rules are unverified.
pub fn results_record(data: &ResultData) -> ErpResults {
    let sgpa = sane_nonnegative(data.sgpa);
    let cgpa = sane_nonnegative(data.cgpa);
    ErpResults {
        semester: data.semester.clone(),
        session: data.session.clone(),
        courses: data
            .courses
            .iter()
            .map(|course| ErpResultCourse {
                course_code: course.course_code.clone(),
                course_name: present_name(course.course_name.as_deref()).map(str::to_string),
                credits: sane_nonnegative(course.credits),
                grade: course.grade.clone(),
                grade_points: sane_nonnegative(course.grade_points),
                total_marks: sane_nonnegative(course.total_marks),
            })
            .collect(),
        summaries: data
            .summaries
            .iter()
            .map(|summary| ErpResultSummary {
                session: summary.session.clone(),
                section: summary.section.clone(),
                registered_courses: summary.registered_courses,
                failed_courses: summary.failed_courses,
                registered_credits: sane_nonnegative(summary.registered_credits),
                earned_credits: sane_nonnegative(summary.earned_credits),
                sgpa: sane_nonnegative(summary.sgpa),
                cgpa: sane_nonnegative(summary.cgpa),
                result_date: summary.result_date.clone(),
            })
            .collect(),
        sgpa,
        cgpa,
        is_published: !data.summaries.is_empty()
            || !data.courses.is_empty()
            || sgpa.is_some()
            || cgpa.is_some(),
        total_credits: if data.summaries.is_empty() {
            credit_total(data.courses.iter().map(|course| course.credits))
        } else {
            credit_total(data.summaries.iter().map(|summary| summary.earned_credits))
        },
        schema_verified: true,
        fetched_at_unix: data.fetched_at_unix,
    }
}

fn exam_record(exam: &ExamSlot) -> ErpExam {
    let (start_min, end_min) = sane_slot_minutes(exam.start_min, exam.end_min);
    ErpExam {
        date: exam.date.clone(),
        slot_label: exam.slot_label.clone(),
        start_min,
        end_min,
        course_code: exam.course_code.clone(),
        course_name: present_name(exam.course_name.as_deref()).map(str::to_string),
        semester: exam.semester.clone(),
        registration_kind: match &exam.registration_kind {
            ExamRegistrationKind::Regular => "Regular".to_string(),
            ExamRegistrationKind::Backlog => "Backlog".to_string(),
            ExamRegistrationKind::Other(label) => label.clone(),
        },
        is_backlog: exam.registration_kind == ExamRegistrationKind::Backlog,
    }
}

/// Sittings ordered date→start (stable: equal keys keep ERP order,
/// raw-text dates last), shared by the Exam Time Table page and
/// the dashboard's Exam Time Table widget.
fn exam_records(exams: &[ExamSlot]) -> Vec<ErpExam> {
    let mut exams: Vec<ErpExam> = exams.iter().map(exam_record).collect();
    exams.sort_by(|a, b| {
        date_order_key(&a.date)
            .cmp(&date_order_key(&b.date))
            .then_with(|| {
                a.start_min
                    .unwrap_or(u16::MAX)
                    .cmp(&b.start_min.unwrap_or(u16::MAX))
            })
    });
    exams
}

/// The exam-schedule record from its parsed payload: sittings
/// ordered date→start, regular/backlog counts derived at read.
pub fn exam_schedule_record(data: &ExamScheduleData) -> ErpExamSchedule {
    let exams = exam_records(&data.exams);
    let backlog_count =
        u32::try_from(exams.iter().filter(|exam| exam.is_backlog).count()).unwrap_or(u32::MAX);
    // Regular only: an `Other` kind ("Improvement") is neither regular
    // nor backlog, so total-minus-backlog counted it as regular.
    let regular_count = u32::try_from(
        data.exams
            .iter()
            .filter(|exam| exam.registration_kind == ExamRegistrationKind::Regular)
            .count(),
    )
    .unwrap_or(u32::MAX);
    ErpExamSchedule {
        semester: data.semester.clone(),
        exams,
        regular_count,
        backlog_count,
        fetched_at_unix: data.fetched_at_unix,
    }
}

/// The holidays record from its parsed payload: ordered by date
/// (stable for equal dates, raw-text dates last). The record itself
/// lives in `mmate-domain` with the calendar it feeds; a `From` impl
/// would be an orphan, as with the exam schedule above.
fn holiday_record(holiday: &Holiday) -> ErpHoliday {
    ErpHoliday {
        title: holiday.title.clone(),
        date: holiday.date.clone(),
        day: holiday.day.clone(),
    }
}

/// Holidays ordered by date (stable for equal dates, raw-text
/// dates last), shared by the Holiday List page and the
/// dashboard's Holiday List widget.
fn holiday_records(holidays: &[Holiday]) -> Vec<ErpHoliday> {
    let mut holidays: Vec<ErpHoliday> = holidays.iter().map(holiday_record).collect();
    holidays.sort_by(|a, b| date_order_key(&a.date).cmp(&date_order_key(&b.date)));
    holidays
}

pub fn holidays_record(data: &HolidaysData) -> ErpHolidays {
    ErpHolidays {
        holidays: holiday_records(&data.holidays),
        fetched_at_unix: data.fetched_at_unix,
    }
}

fn placement_drive_record(drive: &PlacementDrive) -> ErpPlacementDrive {
    ErpPlacementDrive {
        company: drive.company.clone(),
        date: drive.date.clone(),
        salary: drive.salary.clone(),
        eligibility: drive.eligibility.clone(),
        degree_branch: drive.degree_branch.clone(),
    }
}

/// Drives ordered by date with undated drives last (stable within
/// equal dates), shared by the Placement page and the dashboard's
/// Placement Scheduled widget. Salary stays verbatim text (a range
/// or LPA figure as printed), never coerced to a number.
fn placement_drive_records(drives: &[PlacementDrive]) -> Vec<ErpPlacementDrive> {
    let mut drives: Vec<ErpPlacementDrive> = drives.iter().map(placement_drive_record).collect();
    // ISO-dated first in date order, then raw-text dates (no honest
    // position among ISO ones), undated last; stable within each.
    drives.sort_by(|a, b| {
        let rank = |date: &Option<String>| match date {
            Some(date) if is_iso_date(date) => 0,
            Some(_) => 1,
            None => 2,
        };
        rank(&a.date)
            .cmp(&rank(&b.date))
            .then_with(|| a.date.cmp(&b.date))
    });
    drives
}

/// The placements record from its parsed payload, drives ordered
/// by date with undated drives last. The record lives in
/// `mmate-domain` now (see the re-export at the top), so this is a
/// free function, not the `From` impl the bridge-local duplicate
/// carried; the shape is unchanged.
pub fn placements_record(data: &PlacementData) -> ErpPlacements {
    ErpPlacements {
        drives: placement_drive_records(&data.drives),
        fetched_at_unix: data.fetched_at_unix,
    }
}

/// The Course Registered record from its parsed payload, ERP order
/// kept, derived credit total and audit/honor/backlog counts
/// resolved at read. Also the join source that fills timetable
/// course names (see [`fill_timetable_course_names`]). The
/// Registration Slip is an affordance flag only: no slip URL or
/// download target is produced. Free function for the same orphan
/// reason as [`placements_record`]; the shape is unchanged.
pub fn course_registered_record(data: &CourseRegisteredData) -> ErpCourseRegistered {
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
            section: course.section.clone(),
            course_status: course.course_status.clone(),
            exam_type: course.exam_type.clone(),
            registration_type: course.registration_type.clone(),
        })
        .collect();
    ErpCourseRegistered {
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

// ---------------------------------------------------------------------------
// Converter increment: the remaining eleven-page set's records.
// Same pattern as above — field by field from the parsed payload,
// derived values at read, an absent optional stays `None`, and no
// payment, download-target or submit field is ever produced (fees
// stay read-only, payment is permanently out of the app/MCP).
// ---------------------------------------------------------------------------

/// One generic label/value pair, verbatim: the columns recon did
/// not verify are carried as printed, never renamed or dropped.
fn label_value_record(field: &LabelValue) -> ErpLabelValue {
    ErpLabelValue {
        label: field.label.clone(),
        value: field.value.clone(),
    }
}

fn label_value_records(fields: &[LabelValue]) -> Vec<ErpLabelValue> {
    fields.iter().map(label_value_record).collect()
}

/// One titled block of label/value fields, verbatim.
fn detail_section_record(section: &DetailSection) -> ErpDetailSection {
    ErpDetailSection {
        title: section.title.clone(),
        fields: label_value_records(&section.fields),
    }
}

fn detail_section_records(sections: &[DetailSection]) -> Vec<ErpDetailSection> {
    sections.iter().map(detail_section_record).collect()
}

/// One generic record row. The lifted status is recomputed from
/// the fields by [`ErpRecordRow::new`], never copied from the
/// payload's own `status`: a corrupt cache claiming `Approved`
/// over a `Pending` row must not display as approved.
fn record_row_record(row: &RecordRow) -> ErpRecordRow {
    ErpRecordRow::new(label_value_records(&row.fields))
}

fn record_row_records(rows: &[RecordRow]) -> Vec<ErpRecordRow> {
    rows.iter().map(record_row_record).collect()
}

/// An ERP-printed percent a screen may show: finite and within
/// 0..=100, exactly as the attendance record treats its printed
/// percents. Anything else (corrupt cache) is `None`, with no
/// recomputed fallback.
fn sane_percent(percent: Option<f32>) -> Option<f32> {
    percent.filter(|p| p.is_finite() && (0.0..=100.0).contains(p))
}

/// The dashboard record from its parsed payload: every widget
/// field by field. Notice widgets go through the notices
/// conversion (attachment label only, URL always `None`), and the
/// timetable/exam/placement/holiday widgets through their
/// dedicated pages' conversions and ordering, so a figure means
/// the same thing on both surfaces. The assignments count is the
/// widget's count only (`None` is "not shown", never 0), and
/// `is_empty` is the payload's layout-drift verdict, carried for
/// the screen.
pub fn dashboard_record(data: &DashboardData) -> ErpDashboard {
    ErpDashboard {
        institute: label_value_records(&data.institute),
        attendance_overall_percent: sane_percent(data.attendance_overall_percent),
        assignments_count: data.assignments_count,
        announcements: notice_records(&data.announcements),
        notifications: notice_records(&data.notifications),
        today_timetable: data
            .today_timetable
            .iter()
            .map(|entry| ErpTodayTimetableEntry {
                slot_label: entry.slot_label.clone(),
                course_code: entry.course_code.clone(),
            })
            .collect(),
        class_timetable: timetable_slot_records(&data.class_timetable),
        attendance_by_subject: data
            .attendance_by_subject
            .iter()
            .map(|row| ErpDashboardAttendanceRow {
                subject: row.subject.clone(),
                lectures_present: row.lectures_present,
                lectures_total: row.lectures_total,
                percent: sane_percent(row.percent),
            })
            .collect(),
        exam_timetable: exam_records(&data.exam_timetable),
        placement: placement_drive_records(&data.placement),
        holidays: holiday_records(&data.holidays),
        notices: notice_records(&data.notices),
        is_empty: data.is_empty(),
        fetched_at_unix: data.fetched_at_unix,
    }
}

/// The Exam Registration record from its parsed payload, ERP
/// order kept, status verbatim and `extra` columns verbatim;
/// `registered_count` is derived at read from the exact
/// `REGISTERED` statuses.
pub fn exam_registration_record(data: &ExamRegistrationData) -> ErpExamRegistration {
    let rows: Vec<ErpExamRegistrationRow> = data
        .rows
        .iter()
        .map(|row| ErpExamRegistrationRow {
            course_code: row.course_code.clone(),
            course_name: row.course_name.clone(),
            semester: row.semester.clone(),
            status: row.status.clone(),
            extra: label_value_records(&row.extra),
        })
        .collect();
    let registered_count =
        u32::try_from(rows.iter().filter(|row| row.is_registered()).count()).unwrap_or(u32::MAX);
    ErpExamRegistration {
        semester: data.semester.clone(),
        session: data.session.clone(),
        rows,
        registered_count,
        fetched_at_unix: data.fetched_at_unix,
    }
}

/// The Admit Card record from its parsed payload, ERP order kept.
/// `download_available` is an affordance flag only: no card URL
/// or download target is produced (the document stays a host
/// download re-discovered through the live session), and an
/// unprinted seat number stays `None`, never invented.
pub fn admit_card_record(data: &AdmitCardData) -> ErpAdmitCard {
    ErpAdmitCard {
        rows: data
            .rows
            .iter()
            .map(|row| ErpAdmitCardRow {
                course_code: row.course_code.clone(),
                course_name: row.course_name.clone(),
                exam_name: row.exam_name.clone(),
                seat_no: row.seat_no.clone(),
                extra: label_value_records(&row.extra),
            })
            .collect(),
        download_available: data.download_available,
        fetched_at_unix: data.fetched_at_unix,
    }
}

/// The Student Complete Detail record from its parsed payload:
/// the identity tabs as generic sections, verbatim — all data,
/// no invented columns.
pub fn student_detail_record(data: &StudentDetailData) -> ErpStudentDetail {
    ErpStudentDetail {
        sections: detail_section_records(&data.sections),
        fetched_at_unix: data.fetched_at_unix,
    }
}

/// The OD records record from its parsed payload, ERP order
/// kept. Status is verbatim and unclassified — the ERP's status
/// vocabulary is unverified, so no approved/pending verdict is
/// derived — and this is the read side only: no apply/submit
/// field is produced.
pub fn od_records_record(data: &OdRecordsData) -> ErpOdRecords {
    ErpOdRecords {
        records: data
            .records
            .iter()
            .map(|record| ErpOdRecord {
                id: record.id.clone(),
                from_date: record.from_date.clone(),
                to_date: record.to_date.clone(),
                reason: record.reason.clone(),
                status: record.status.clone(),
                extra: label_value_records(&record.extra),
            })
            .collect(),
        fetched_at_unix: data.fetched_at_unix,
    }
}

/// The assignments record from its parsed payload: the widget
/// count only, exactly as shown. `None` is "the ERP showed no
/// count", never 0, and a shown 0 stays 0; no subject, due-date
/// or submission field exists to invent.
pub fn assignments_record(data: &AssignmentsData) -> ErpAssignments {
    ErpAssignments {
        count: data.count,
        fetched_at_unix: data.fetched_at_unix,
    }
}

/// The Mentor-Mentee record from its parsed payload: generic
/// sections verbatim. `mentor_name` is the payload's lifted name
/// only (blank is no name), never re-lifted from the sections
/// here — a name the parser did not plainly label stays `None`.
pub fn mentor_record(data: &MentorData) -> ErpMentor {
    ErpMentor {
        mentor_name: present_name(data.mentor_name.as_deref()).map(str::to_string),
        sections: detail_section_records(&data.sections),
        fetched_at_unix: data.fetched_at_unix,
    }
}

/// The Student Feedback record from its parsed payload: generic
/// rows with status lifted from their fields (see
/// `record_row_record`). Read side only — submitting feedback is
/// a write action with no field here.
pub fn feedback_record(data: &FeedbackData) -> ErpFeedback {
    ErpFeedback {
        rows: record_row_records(&data.rows),
        fetched_at_unix: data.fetched_at_unix,
    }
}

/// The Grievance Redressal history record from its parsed
/// payload: generic rows with status lifted from their fields
/// (see `record_row_record`). Read side only — filing a
/// grievance is a write action with no field here. Empty is
/// legitimate (nothing filed).
pub fn grievance_history_record(data: &GrievanceData) -> ErpGrievanceHistory {
    ErpGrievanceHistory {
        history: record_row_records(&data.history),
        fetched_at_unix: data.fetched_at_unix,
    }
}

/// A printed name that is actually there: trimmed, non-empty.
fn present_name(name: Option<&str>) -> Option<&str> {
    name.map(str::trim).filter(|name| !name.is_empty())
}

/// Fills absent slot course names from the Course Registered join,
/// by exact course code. A name the ERP already printed is never
/// overwritten, and an unmatched code stays `None` — never a
/// guessed name. Read-time only; the cached timetable is untouched.
/// A free function, not a method: `ErpTimetable` lives in
/// `mmate-domain` now (see the re-export at the top).
pub fn fill_timetable_course_names(timetable: &mut ErpTimetable, registered: &ErpCourseRegistered) {
    for slot in &mut timetable.slots {
        // A blank printed name is no name: it neither blocks the
        // join nor fills another slot as an empty string.
        if present_name(slot.course_name.as_deref()).is_none() {
            // One code printed with two different names (a theory
            // and a lab sharing a code) is ambiguous: the slot
            // carries no type to choose by, so no name is guessed.
            let mut names = registered
                .courses
                .iter()
                .filter(|course| course.course_code == slot.course_code)
                .filter_map(|course| present_name(Some(&course.course_name)));
            let first = names.next();
            slot.course_name = match first {
                Some(name) if names.all(|other| other == name) => Some(name.to_string()),
                _ => None,
            };
        }
    }
}

/// The student's profile as the redacted domain record: identity
/// and enrolment only — email, phone and the payload's generic
/// `extra` fields are dropped here, and the photo pattern crosses
/// as metadata only, never a URL. A free function, not a `From`
/// impl: `ErpProfile` lives in `mmate-domain` now (see the
/// re-export at the top).
pub fn profile_record(data: &StudentProfile) -> ErpProfile {
    let subtitle_parts: Vec<&str> = [data.programme.as_deref(), data.branch.as_deref()]
        .into_iter()
        .flatten()
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    ErpProfile {
        name: data.name.clone(),
        prn: data.prn.clone(),
        programme: data.programme.clone(),
        branch: data.branch.clone(),
        semester: data.semester.clone(),
        division: data.division.clone(),
        batch: data.batch.clone(),
        display_subtitle: (!subtitle_parts.is_empty()).then(|| subtitle_parts.join(" \u{b7} ")),
        photo_pattern: data.photo_pattern.as_ref().map(photo_pattern_record),
        fetched_at_unix: data.fetched_at_unix,
    }
}

/// `erp-proto` photo-pattern metadata as the domain record, field
/// for field; the src itself never existed in either shape.
fn photo_pattern_record(pattern: &PhotoPattern) -> ErpPhotoPattern {
    ErpPhotoPattern {
        src_shape: match pattern.src_shape {
            PhotoSrcShape::Missing => ErpPhotoSrcShape::Missing,
            PhotoSrcShape::DataUri => ErpPhotoSrcShape::DataUri,
            PhotoSrcShape::SameOriginPath => ErpPhotoSrcShape::SameOriginPath,
            PhotoSrcShape::AbsoluteUrl => ErpPhotoSrcShape::AbsoluteUrl,
            PhotoSrcShape::ProtocolRelative => ErpPhotoSrcShape::ProtocolRelative,
            PhotoSrcShape::Other => ErpPhotoSrcShape::Other,
        },
        src_has_query: pattern.src_has_query,
        alt_present: pattern.alt_present,
        title_present: pattern.title_present,
        width: pattern.width,
        height: pattern.height,
    }
}

#[cfg(test)]
mod bridge_unit_tests {
    use super::{
        ErpCourseRegistered, ErpRegisteredCourse, ErpTimetable, ErpTimetableSlot,
        admit_card_record, assignments_record, course_registered_record, dashboard_record,
        exam_registration_record, feedback_record, fill_timetable_course_names,
        grievance_history_record, internal_mark_component, is_iso_date, marks_summary,
        mentor_record, od_records_record, placements_record, present_name, sane_slot_minutes,
        student_detail_record,
    };
    use erp_proto::types::{
        AdmitCardData, AdmitCardRow, AssignmentsData, CourseRegisteredData, DashboardAttendanceRow,
        DashboardData, DetailSection, ExamRegistrationData, ExamRegistrationKind,
        ExamRegistrationRow, ExamSlot, FeedbackData, GrievanceData, Holiday, InternalMarkComponent,
        LabelValue, MentorData, Notice, NoticeAttachment, OdRecord, OdRecordsData, PlacementData,
        PlacementDrive, RecordRow, RegisteredCourse, StudentDetailData, TimetableSlot,
        TodayTimetableEntry, Weekday,
    };

    fn lv(label: &str, value: &str) -> LabelValue {
        LabelValue {
            label: label.into(),
            value: value.into(),
        }
    }

    /// No payment/download/submit surface may appear in a
    /// serialised record, whatever the payload carried.
    fn assert_no_payment_surface<T: serde::Serialize>(record: &T) {
        let json = serde_json::to_string(record).unwrap();
        for banned in [
            "pay_url",
            "payment",
            "gateway",
            "download_url",
            "card_url",
            "slip_url",
            "href",
            "attachment_url",
            "submit",
        ] {
            assert!(!json.contains(banned), "record carries {banned}: {json}");
        }
    }

    #[test]
    fn iso_date_means_a_real_calendar_date() {
        assert!(is_iso_date("2028-02-29"));
        assert!(!is_iso_date("2027-02-29"));
        assert!(!is_iso_date("2027-02-31"));
        assert!(!is_iso_date("2027-04-31"));
        assert!(!is_iso_date("0000-01-01"));
        assert!(!is_iso_date("2027-00-10"));
        assert!(!is_iso_date("02/01/2027"));
    }

    #[test]
    fn slot_minutes_past_the_day_are_no_time() {
        assert_eq!(
            sane_slot_minutes(Some(540), Some(600)),
            (Some(540), Some(600))
        );
        assert_eq!(sane_slot_minutes(Some(1500), Some(1560)), (None, None));
        assert_eq!(sane_slot_minutes(Some(600), Some(540)), (Some(600), None));
        assert_eq!(
            sane_slot_minutes(Some(1380), Some(1440)),
            (Some(1380), Some(1440))
        );
        assert_eq!(
            sane_slot_minutes(Some(1440), Some(1440)),
            (None, Some(1440))
        );
    }

    #[test]
    fn a_corrupt_declared_mark_is_not_declared() {
        let component = InternalMarkComponent {
            assessment_type: "Quiz".into(),
            obtained: Some(f32::NAN),
            max: Some(10.0),
        };
        let record = internal_mark_component(&component);
        assert_eq!(record.obtained, None);
        assert!(!record.is_declared);
        let summary = marks_summary(&[component]);
        assert_eq!(summary.declared_count, 0);
        assert_eq!(summary.obtained_total, None);
    }

    #[test]
    fn an_ambiguous_course_code_fills_no_name() {
        let slot = |code: &str| ErpTimetableSlot {
            weekday: "Mon".into(),
            slot_label: "09:00".into(),
            start_min: Some(540),
            end_min: Some(600),
            course_code: code.into(),
            course_name: None,
        };
        let course = |code: &str, name: &str| ErpRegisteredCourse {
            course_code: code.into(),
            course_name: name.into(),
            credits: None,
            is_audit: false,
            is_honor: false,
            is_backlog: false,
            course_type: None,
            session: None,
            semester: None,
            section: None,
            course_status: None,
            exam_type: None,
            registration_type: None,
        };
        let mut timetable = ErpTimetable {
            semester: None,
            session: None,
            slots: vec![slot("CS101"), slot("CS102")],
            fetched_at_unix: 0,
        };
        let registered = ErpCourseRegistered {
            session: None,
            semester: None,
            courses: vec![
                course("CS101", "Data Structures"),
                course("CS101", "Data Structures Lab"),
                course("CS102", "Algorithms"),
                course("CS102", "Algorithms"),
            ],
            registration_slip_available: false,
            total_credits: None,
            audit_count: 0,
            honor_count: 0,
            backlog_count: 0,
            fetched_at_unix: 0,
        };
        fill_timetable_course_names(&mut timetable, &registered);
        assert_eq!(timetable.slots[0].course_name, None);
        assert_eq!(
            timetable.slots[1].course_name.as_deref(),
            Some("Algorithms")
        );
    }

    #[test]
    fn dashboard_record_maps_widgets_without_inventing_or_storing_urls() {
        let notice = Notice {
            id: None,
            title: "Mock announcement".into(),
            date: None,
            category: None,
            body: None,
            attachment: Some(NoticeAttachment {
                label: Some("View Attachment".into()),
                url: Some("https://erp.example/session-token".into()),
            }),
            source: None,
            expires_on: None,
        };
        let slot = |weekday: Weekday, code: &str| TimetableSlot {
            weekday,
            slot_label: "09:00-10:00".into(),
            start_min: Some(540),
            end_min: Some(600),
            course_code: code.into(),
            course_name: None,
            faculty: None,
            room: None,
        };
        let data = DashboardData {
            institute: vec![lv("Institute", "Mock Institute")],
            // Corrupt printed percent: absent, never shown, never recomputed.
            attendance_overall_percent: Some(150.0),
            assignments_count: None,
            announcements: vec![notice.clone()],
            notifications: Vec::new(),
            today_timetable: vec![TodayTimetableEntry {
                slot_label: "09:00-10:00".into(),
                course_code: "MOCK301".into(),
            }],
            // Tue before Mon in the payload; the widget orders like
            // the timetable page.
            class_timetable: vec![slot(Weekday::Tue, "MOCK302"), slot(Weekday::Mon, "MOCK301")],
            attendance_by_subject: vec![DashboardAttendanceRow {
                subject: "Mock DS".into(),
                lectures_present: 34,
                lectures_total: 40,
                percent: Some(f32::NAN),
            }],
            exam_timetable: vec![ExamSlot {
                date: "2027-01-10".into(),
                slot_label: "10:00-12:00".into(),
                start_min: Some(600),
                end_min: Some(720),
                course_code: "MOCK301".into(),
                course_name: None,
                semester: None,
                registration_kind: ExamRegistrationKind::Regular,
            }],
            placement: vec![PlacementDrive {
                company: "MockSoft".into(),
                date: None,
                salary: Some("Mock 6 LPA".into()),
                eligibility: None,
                degree_branch: None,
            }],
            holidays: vec![Holiday {
                title: "Mock Holiday".into(),
                date: "2027-01-26".into(),
                day: None,
            }],
            notices: vec![notice],
            fetched_at_unix: 42,
        };
        let record = dashboard_record(&data);
        assert_eq!(record.institute[0].label, "Institute");
        assert_eq!(record.institute[0].value, "Mock Institute");
        assert_eq!(record.attendance_overall_percent, None);
        // Not shown is not 0.
        assert_eq!(record.assignments_count, None);
        assert_eq!(record.announcements[0].attachment_url, None);
        assert!(record.announcements[0].has_attachment);
        assert_eq!(
            record.announcements[0].attachment_label.as_deref(),
            Some("View Attachment")
        );
        assert_eq!(record.notices[0].attachment_url, None);
        assert_eq!(record.today_timetable[0].course_code, "MOCK301");
        assert_eq!(record.class_timetable[0].weekday, "Mon");
        assert_eq!(record.class_timetable[0].course_name, None);
        assert_eq!(record.attendance_by_subject[0].percent, None);
        assert_eq!(record.exam_timetable[0].course_name, None);
        assert!(!record.exam_timetable[0].is_backlog);
        assert_eq!(record.placement[0].date, None);
        assert_eq!(record.holidays[0].day, None);
        assert!(!record.is_empty);
        assert_eq!(record.fetched_at_unix, 42);
        let json = serde_json::to_string(&record).unwrap();
        assert!(json.contains("\"assignments_count\":null"), "{json}");
        assert!(!json.contains("session-token"), "{json}");
        assert_no_payment_surface(&record);

        // Nothing in any widget: the drift verdict rides along.
        let empty = DashboardData {
            institute: Vec::new(),
            attendance_overall_percent: None,
            assignments_count: None,
            announcements: Vec::new(),
            notifications: Vec::new(),
            today_timetable: Vec::new(),
            class_timetable: Vec::new(),
            attendance_by_subject: Vec::new(),
            exam_timetable: Vec::new(),
            placement: Vec::new(),
            holidays: Vec::new(),
            notices: Vec::new(),
            fetched_at_unix: 0,
        };
        let record = dashboard_record(&empty);
        assert!(record.is_empty);
        assert_eq!(record.assignments_count, None);
    }

    #[test]
    fn exam_registration_record_keeps_status_and_extra_verbatim() {
        let data = ExamRegistrationData {
            semester: None,
            session: Some("2026-27".into()),
            rows: vec![
                ExamRegistrationRow {
                    course_code: Some("MOCK301".into()),
                    course_name: None,
                    semester: None,
                    status: Some("REGISTERED".into()),
                    extra: vec![lv("Note", "Mock note")],
                },
                ExamRegistrationRow {
                    course_code: None,
                    course_name: None,
                    semester: None,
                    status: Some("Pending".into()),
                    extra: Vec::new(),
                },
                ExamRegistrationRow {
                    course_code: None,
                    course_name: None,
                    semester: None,
                    status: None,
                    extra: Vec::new(),
                },
            ],
            fetched_at_unix: 7,
        };
        let record = exam_registration_record(&data);
        assert_eq!(record.semester, None);
        assert_eq!(record.rows[0].course_name, None);
        assert_eq!(record.rows[0].extra[0].value, "Mock note");
        assert_eq!(record.rows[1].status.as_deref(), Some("Pending"));
        assert_eq!(record.rows[2].status, None);
        assert_eq!(record.registered_count, 1);
        assert_eq!(record.fetched_at_unix, 7);
        assert_no_payment_surface(&record);
    }

    #[test]
    fn admit_card_record_is_a_flag_only_never_a_download_target() {
        let data = AdmitCardData {
            rows: vec![AdmitCardRow {
                course_code: Some("MOCK301".into()),
                course_name: None,
                exam_name: None,
                seat_no: None,
                extra: vec![lv("Block", "Mock Block")],
            }],
            download_available: true,
            fetched_at_unix: 7,
        };
        let record = admit_card_record(&data);
        assert!(record.download_available);
        // Unprinted seat stays absent, never invented.
        assert_eq!(record.rows[0].seat_no, None);
        assert_eq!(record.rows[0].extra[0].label, "Block");
        assert_no_payment_surface(&record);
        // No card issued yet is legitimate, not an error.
        let empty = admit_card_record(&AdmitCardData {
            rows: Vec::new(),
            download_available: false,
            fetched_at_unix: 0,
        });
        assert!(empty.rows.is_empty() && !empty.download_available);
    }

    #[test]
    fn student_detail_record_carries_sections_verbatim() {
        let data = StudentDetailData {
            sections: vec![DetailSection {
                title: "Personal".into(),
                fields: vec![lv("City", "Mock City"), lv("City", "Mock City")],
            }],
            fetched_at_unix: 7,
        };
        let record = student_detail_record(&data);
        assert_eq!(record.sections[0].title, "Personal");
        assert_eq!(record.sections[0].fields.len(), 2);
        assert_eq!(record.sections[0].get("city"), Some("Mock City"));
        assert_eq!(record.fetched_at_unix, 7);
        // Identity values never reach a log through Debug.
        assert!(!format!("{record:?}").contains("Mock City"));
        assert!(
            student_detail_record(&StudentDetailData {
                sections: Vec::new(),
                fetched_at_unix: 0,
            })
            .sections
            .is_empty()
        );
    }

    #[test]
    fn course_registered_record_derives_counts_and_slip_flag_only() {
        let course = |code: &str, credits: Option<f32>, audit: bool| RegisteredCourse {
            course_code: code.into(),
            course_name: "Mock Course".into(),
            credits,
            is_audit: audit,
            is_honor: false,
            is_backlog: false,
            course_type: None,
            session: None,
            semester: None,
            section: None,
            course_status: None,
            exam_type: None,
            registration_type: None,
        };
        let data = CourseRegisteredData {
            session: None,
            semester: None,
            // A printed 0 (audit) stays 0; an unprinted credit
            // poisons the total to None, never a partial sum.
            courses: vec![
                course("MOCK301", Some(0.0), true),
                course("MOCK302", None, false),
            ],
            registration_slip_available: true,
            fetched_at_unix: 7,
        };
        let record = course_registered_record(&data);
        assert_eq!(record.courses[0].credits, Some(0.0));
        assert_eq!(record.courses[1].credits, None);
        assert_eq!(record.total_credits, None);
        assert_eq!(record.audit_count, 1);
        assert!(record.registration_slip_available);
        assert_no_payment_surface(&record);
    }

    #[test]
    fn od_records_record_keeps_status_verbatim_and_unclassified() {
        let data = OdRecordsData {
            records: vec![OdRecord {
                id: Some("MOCK-OD-1".into()),
                from_date: Some("2026-12-01".into()),
                to_date: None,
                reason: Some("Mock reason".into()),
                status: Some("Under Review - Dept.".into()),
                extra: vec![lv("Applied On", "2026-11-30")],
            }],
            fetched_at_unix: 7,
        };
        let record = od_records_record(&data);
        assert_eq!(
            record.records[0].status.as_deref(),
            Some("Under Review - Dept.")
        );
        assert_eq!(record.records[0].to_date, None);
        assert_eq!(record.records[0].extra[0].value, "2026-11-30");
        assert_no_payment_surface(&record);
        assert!(
            od_records_record(&OdRecordsData {
                records: Vec::new(),
                fetched_at_unix: 0,
            })
            .records
            .is_empty()
        );
    }

    #[test]
    fn placements_record_keeps_salary_verbatim_and_undated_last() {
        let drive = |company: &str, date: Option<&str>| PlacementDrive {
            company: company.into(),
            date: date.map(str::to_string),
            salary: Some("Mock 6-8 LPA".into()),
            eligibility: None,
            degree_branch: None,
        };
        let record = placements_record(&PlacementData {
            drives: vec![
                drive("Undated Mock", None),
                drive("Dated Mock", Some("2027-01-10")),
            ],
            fetched_at_unix: 7,
        });
        assert_eq!(record.drives[0].company, "Dated Mock");
        assert_eq!(record.drives[1].date, None);
        assert_eq!(record.drives[0].salary.as_deref(), Some("Mock 6-8 LPA"));
        assert_eq!(record.drives[0].eligibility, None);
        assert_no_payment_surface(&record);
    }

    #[test]
    fn assignments_record_count_none_is_never_zero() {
        let absent = assignments_record(&AssignmentsData {
            count: None,
            fetched_at_unix: 7,
        });
        let zero = assignments_record(&AssignmentsData {
            count: Some(0),
            fetched_at_unix: 7,
        });
        assert_eq!(absent.count, None);
        assert_eq!(zero.count, Some(0));
        assert_ne!(absent, zero);
        let json = serde_json::to_string(&absent).unwrap();
        assert!(json.contains("\"count\":null"), "{json}");
        for banned in ["due", "subject", "submitted"] {
            assert!(
                !json.contains(banned),
                "assignments carries {banned}: {json}"
            );
        }
        assert_no_payment_surface(&absent);
    }

    #[test]
    fn mentor_record_never_re_lifts_a_name_from_sections() {
        let sections = vec![DetailSection {
            title: "Mentor-Mentee".into(),
            fields: vec![lv("Mentor Name", "Mock Mentor")],
        }];
        // The parser lifted no name: the section alone must not
        // become one here.
        let record = mentor_record(&MentorData {
            mentor_name: None,
            sections: sections.clone(),
            fetched_at_unix: 7,
        });
        assert_eq!(record.mentor_name, None);
        assert_eq!(record.sections[0].fields[0].value, "Mock Mentor");
        // A blank lifted name is no name; a printed one is trimmed.
        assert_eq!(
            mentor_record(&MentorData {
                mentor_name: Some("  ".into()),
                sections: sections.clone(),
                fetched_at_unix: 0,
            })
            .mentor_name,
            None
        );
        assert_eq!(
            mentor_record(&MentorData {
                mentor_name: Some(" Mock Mentor ".into()),
                sections,
                fetched_at_unix: 0,
            })
            .mentor_name
            .as_deref(),
            Some("Mock Mentor")
        );
        assert_no_payment_surface(&record);
    }

    #[test]
    fn feedback_and_grievance_rows_recompute_status_from_fields() {
        // A payload status that disagrees with its own fields
        // (corrupt cache) must not survive conversion.
        let lying_row = RecordRow {
            fields: vec![lv("Course", "MOCK301"), lv("Status", "Pending")],
            status: Some("Approved".into()),
        };
        let feedback = feedback_record(&FeedbackData {
            rows: vec![lying_row.clone()],
            fetched_at_unix: 7,
        });
        assert_eq!(feedback.rows[0].status.as_deref(), Some("Pending"));
        assert_eq!(feedback.rows[0].get("course"), Some("MOCK301"));
        assert_no_payment_surface(&feedback);

        let grievance = grievance_history_record(&GrievanceData {
            history: vec![
                lying_row,
                // Conflicting duplicate statuses withhold, never lift first.
                RecordRow::new(vec![lv("Status", "Pending"), lv("status", "Approved")]),
            ],
            fetched_at_unix: 7,
        });
        assert_eq!(grievance.history[0].status.as_deref(), Some("Pending"));
        assert_eq!(grievance.history[1].status, None);
        assert_no_payment_surface(&grievance);
        assert!(
            grievance_history_record(&GrievanceData {
                history: Vec::new(),
                fetched_at_unix: 0,
            })
            .history
            .is_empty()
        );
    }

    #[test]
    fn blank_names_are_absent_names() {
        assert_eq!(present_name(None), None);
        assert_eq!(present_name(Some("  ")), None);
        assert_eq!(present_name(Some(" Mock DS ")), Some("Mock DS"));
    }
}

#[cfg(test)]
mod tests;
