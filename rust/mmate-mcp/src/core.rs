//! The core-data seam: MCP is a second consumer of the same Rust core as
//! the phone app, not a second data layer (PLAN.md section 1.7 / 4e).
//!
//! [`CoreData`] is implemented by the real cache-backed core
//! ([`crate::cache_core::CacheCore`], read-only over the `erp_bridge`
//! envelope files the app synced, freshness-stamped from each
//! envelope) and by [`MockCore`], which serves clearly-labelled
//! invented data for protocol development and tests. The binary
//! serves the cache core when pointed at a cache directory and the
//! mock only behind the explicit `--demo` flag; an absent cache is a
//! structured `cache_unavailable` error, never a mock fallback.
//!
//! Payloads are `serde_json::Value` at this seam on purpose: the
//! trait methods, freshness envelope and errors are the stable
//! contract, and each tool's shape is the documented aggregate below.
//! The cache core decodes the typed `erp-proto` payloads (the crate
//! depends on `erp-proto` for its page registry, payload types,
//! provenance stamp and term key only — it is sans-I/O, and no
//! login/captcha/request/payment code path is reachable from any
//! tool) and re-emits them whitelist-built in these shapes. The mock
//! mirrors the same field names, pinned by the exact key-set tests
//! in `tests/mock_alignment.rs`, so a client built against the mock
//! is not trained on shapes the real core will never emit.
//!
//! Mock payload shapes mirror the `erp-proto` parser types field for
//! field (`AttendanceData`, `AttendanceEntry`, `TimetableSlot`,
//! `TodayTimetableEntry`, `InternalMarksData`,
//! `ResultData`/`ResultSummary`, `FeeStatus`/`FeeRow`, `Notice`,
//! `ExamSlot`/`ExamRegistrationRow`, `AdmitCardData`,
//! `CourseRegisteredData`/`RegisteredCourse`, `PlacementDrive`,
//! `Holiday`), including enum spellings as `erp-proto` serialises them
//! (`"Theory"`, `"Mon"`, `"Present"`, `"Academic"`, `"Regular"`), so a
//! client built against the mock is not trained on shapes the real
//! core will never emit. Deliberate divergences, and only these:
//!
//! - `demo: true` plus `note`-style honesty extras (`threshold_note`,
//!   `hostel_note`, `published`, `redacted`) are MCP-envelope fields;
//!   the real cache core emits the notes but never `demo` (except
//!   when serving the demo namespace, where it must), and clients
//!   must tolerate the extras' absence.
//! - No `fetched_at_unix` inside `data`: the freshness envelope owns
//!   fetch time for every tool, so it is never duplicated (or faked
//!   for mock data) inside the payload.
//! - Aggregate wrappers where one tool merges ERP pages:
//!   `attendance_history` entries carry `course_code` (the ERP popup
//!   is per-course), `today_classes` joins `course_name` from Course
//!   Registered, `fees_readonly` nests one `FeeStatus` per ledger
//!   under `academic`/`hostel`, and `exam_schedule` carries
//!   `registration_rows` beside the exam slots.
//! - `profile` is a redacted subset of `StudentProfile`
//!   (name/branch/semester only); PRN, email, phone, division, batch
//!   and `extra` are withheld by design, not by omission.
//!
//! There is no payment method on this trait and there never will be
//! (section 4d): `fees_readonly` returns printed balances only — no pay
//! action, no payment link, no gateway fields. Likewise no method takes
//! or returns credentials, cookies or session tokens.

use serde::Serialize;
use serde_json::{Value, json};

use crate::error::CoreError;

/// Where a snapshot's numbers came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DataSource {
    /// Fresh from the ERP in this session.
    Erp,
    /// The on-device/on-machine cache (the MCP path: a tool call
    /// reads what the app synced, never a fresh ERP fetch, section
    /// 4e rate limits).
    Cache,
    /// Invented demo data from [`MockCore`]. Never real student data.
    Mock,
}

/// Freshness stamp carried by every tool response (section 4e: same
/// honesty as the app). `stale` data is still returned, but flagged —
/// never silently presented as current, and never replaced by zeros.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Freshness {
    pub source: DataSource,
    /// Unix seconds of the last successful ERP fetch, if known.
    pub fetched_at_unix: Option<i64>,
    /// Age of the cached snapshot in seconds **as of this call**, if
    /// known — not as of cache-write time. The server cross-checks it
    /// against `fetched_at_unix` and flags a stamp pair that cannot
    /// both be true instead of presenting it warning-free.
    pub age_seconds: Option<u64>,
    pub stale: bool,
}

impl Freshness {
    pub fn mock() -> Self {
        Self {
            source: DataSource::Mock,
            fetched_at_unix: None,
            age_seconds: None,
            stale: false,
        }
    }
}

/// One tool's data plus its freshness stamp.
#[derive(Clone, Serialize)]
pub struct Snapshot {
    pub data: Value,
    pub freshness: Freshness,
}

/// Redacted: `data` is the student's ERP payload; a stray `{:?}`
/// in a log must not dump it. Freshness is safe to show.
impl std::fmt::Debug for Snapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Snapshot")
            .field("data", &"<redacted>")
            .field("freshness", &self.freshness)
            .finish()
    }
}

impl Snapshot {
    pub fn new(data: Value, freshness: Freshness) -> Self {
        Self { data, freshness }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct AttendanceHistoryArgs {
    pub course_code: Option<String>,
    pub limit: Option<u32>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct NoticesArgs {
    pub limit: Option<u32>,
}

/// The 14 read surfaces. Read-only by construction: no method mutates
/// anything, in the ERP or locally. Write tools (`apply_od`,
/// `submit_grievance`) are a later phase (section 4e / 9P), off by
/// default, and will be a separate trait behind a separate consent
/// scope — not methods added here.
pub trait CoreData {
    /// Whether this core serves invented demo data. The server
    /// discloses it in the `initialize` instructions, so a client
    /// learns the data is mock before its first tool call, not only
    /// from the per-response `demo` flag. A core that can return
    /// invented data must override this to `true`; the per-response
    /// freshness source (`mock`) and `demo_data` warning stay
    /// mandatory either way.
    fn is_mock(&self) -> bool {
        false
    }

    /// Overall + subject-wise attendance %, ERP-printed values preferred
    /// (E3). Per-course `component`/`faculty_name`/`classes_od` are
    /// `Option`s exactly as the bridge record carries them: null
    /// means the printed shape has no such column, never zero.
    /// No skip/buffer verdict until the 75% rule is sourced.
    fn attendance(&self) -> Result<Snapshot, CoreError>;
    /// Date-wise PRESENT/ABSENT/OD rows (E3 popup), optionally one
    /// course, **newest first** — the tool description promises that
    /// order, so `limit` must keep the newest rows (filter, sort,
    /// then truncate), never the oldest.
    fn attendance_history(&self, args: &AttendanceHistoryArgs) -> Result<Snapshot, CoreError>;
    /// Week class timetable, slot + course code; course name joined from
    /// Course Registered (E4/E13). Code-only: no faculty/room invented.
    fn timetable(&self) -> Result<Snapshot, CoreError>;
    /// Today's classes only (E4 Today's TT).
    fn today_classes(&self) -> Result<Snapshot, CoreError>;
    /// Internal marks per subject with generic component breakdown (E5).
    /// No assumed IA/MSE/ESE scheme.
    fn internal_marks(&self) -> Result<Snapshot, CoreError>;
    /// Result Details (E6): per-semester `summaries` as printed
    /// (registered/failed courses, registered/earned credits,
    /// SGPA/CGPA, result date), top-level sgpa/cgpa mirroring the
    /// last summary. Honest empty state until the ERP posts;
    /// SGPA/CGPA are ERP-printed, never recomputed.
    fn results(&self) -> Result<Snapshot, CoreError>;
    /// Academic fees as printed: applied/paid/excess/outstanding,
    /// receipt date/no and cancelled flag when the tab prints them
    /// (a `cancelled: "YES"` row is void), instalments and fine if
    /// printed (E7; hostel E8 only once a non-payment read source
    /// is verified). Read-only display only.
    fn fees_readonly(&self) -> Result<Snapshot, CoreError>;
    /// Notice/News + announcements/notifications, attachment metadata
    /// only — downloads stay in-app (E9/E2). **Newest first**, and
    /// `limit` keeps the newest: truncating an oldest-first list
    /// would answer "latest notice" with the stalest one.
    fn notices(&self, args: &NoticesArgs) -> Result<Snapshot, CoreError>;
    /// Exam timetable + exam-registration status (E10).
    fn exam_schedule(&self) -> Result<Snapshot, CoreError>;
    /// Admit-card availability + seat number as printed (E10).
    fn admit_card_status(&self) -> Result<Snapshot, CoreError>;
    /// Course Registered: codes, names, credits, flags, and the
    /// real-tab columns (section/course_status/exam_type/
    /// registration_type, null when not printed) (E13).
    fn courses(&self) -> Result<Snapshot, CoreError>;
    /// Redacted profile summary: name/branch/semester level only (E12).
    /// Address, qualification and disciplinary tabs are never exposed
    /// via MCP without a later explicit scope decision.
    fn profile(&self) -> Result<Snapshot, CoreError>;
    /// Placement Scheduled as printed (E15). No inferred eligibility
    /// verdict; public statistics, if ever added, cite year + source.
    fn placements(&self) -> Result<Snapshot, CoreError>;
    /// Holiday list as printed (E16).
    fn holidays(&self) -> Result<Snapshot, CoreError>;
}

/// Forwarding impl so the binary can select the mock or cache core
/// at startup (`Server<Box<dyn CoreData>>`) without a second dispatch
/// enum duplicating the 14 methods.
impl<T: CoreData + ?Sized> CoreData for Box<T> {
    fn is_mock(&self) -> bool {
        (**self).is_mock()
    }
    fn attendance(&self) -> Result<Snapshot, CoreError> {
        (**self).attendance()
    }
    fn attendance_history(&self, args: &AttendanceHistoryArgs) -> Result<Snapshot, CoreError> {
        (**self).attendance_history(args)
    }
    fn timetable(&self) -> Result<Snapshot, CoreError> {
        (**self).timetable()
    }
    fn today_classes(&self) -> Result<Snapshot, CoreError> {
        (**self).today_classes()
    }
    fn internal_marks(&self) -> Result<Snapshot, CoreError> {
        (**self).internal_marks()
    }
    fn results(&self) -> Result<Snapshot, CoreError> {
        (**self).results()
    }
    fn fees_readonly(&self) -> Result<Snapshot, CoreError> {
        (**self).fees_readonly()
    }
    fn notices(&self, args: &NoticesArgs) -> Result<Snapshot, CoreError> {
        (**self).notices(args)
    }
    fn exam_schedule(&self) -> Result<Snapshot, CoreError> {
        (**self).exam_schedule()
    }
    fn admit_card_status(&self) -> Result<Snapshot, CoreError> {
        (**self).admit_card_status()
    }
    fn courses(&self) -> Result<Snapshot, CoreError> {
        (**self).courses()
    }
    fn profile(&self) -> Result<Snapshot, CoreError> {
        (**self).profile()
    }
    fn placements(&self) -> Result<Snapshot, CoreError> {
        (**self).placements()
    }
    fn holidays(&self) -> Result<Snapshot, CoreError> {
        (**self).holidays()
    }
}

/// Invented demo data for protocol development and tests. Every payload
/// is labelled demo in-band as well as via `freshness.source = "mock"`,
/// so a screenshot or transcript can never pass it off as real ERP data
/// (section 3c demo labelling). Course codes are `DEMO*`, the student is
/// "Demo Student", and no real identifier, amount or date is used.
#[derive(Debug, Default, Clone, Copy)]
pub struct MockCore;

fn mock_snapshot(data: Value) -> Result<Snapshot, CoreError> {
    Ok(Snapshot::new(data, Freshness::mock()))
}

impl CoreData for MockCore {
    fn is_mock(&self) -> bool {
        true
    }

    fn attendance(&self) -> Result<Snapshot, CoreError> {
        // `erp-proto` AttendanceData / AttendanceSummary /
        // AttendanceCourse field names. The two demo rows show the
        // two printed shapes side by side (a real page is one or
        // the other): shape A prints `component`/`faculty_name` and
        // no per-subject OD (`classes_od: null`, never 0-invented);
        // shape B prints `classes_od` (a printed 0 stays 0) and no
        // component/faculty columns (nulls, never invented).
        mock_snapshot(json!({
            "demo": true,
            "semester": null,
            "session": null,
            "summary": {"total": 72, "present": 58, "absent": 14, "od": 0,
                        "percent": 80.6},
            "courses": [
                {"course_code": "DEMO101", "course_name": "Demo Subject One",
                 "course_type": "Theory", "component": "Demo Component",
                 "faculty_name": "Demo Faculty", "classes_total": 40,
                 "classes_present": 34, "classes_absent": 6,
                 "classes_od": null,
                 "erp_percent": 85.0, "history": []},
                {"course_code": "DEMO102", "course_name": "Demo Subject Two",
                 "course_type": "Lab", "component": null,
                 "faculty_name": null, "classes_total": 32,
                 "classes_present": 24, "classes_absent": 8, "classes_od": 0,
                 "erp_percent": 75.0, "history": []}
            ],
            "threshold_note": "75% line is app-side config, not an ERP-printed rule; \
                               no skip verdict until the rule is sourced"
        }))
    }

    fn attendance_history(&self, args: &AttendanceHistoryArgs) -> Result<Snapshot, CoreError> {
        // `erp-proto` AttendanceEntry fields (status is the enum's
        // serialised form, label the ERP's printed word). The ERP
        // popup is per-course; this tool aggregates, so each entry
        // also carries its course_code.
        let mut entries = vec![
            json!({"date": "2026-01-05", "course_code": "DEMO101",
                   "slot": "09:00-10:00", "session_type": "Theory",
                   "status": "Present", "label": "PRESENT"}),
            json!({"date": "2026-01-06", "course_code": "DEMO101",
                   "slot": "09:00-10:00", "session_type": "Theory",
                   "status": "Od", "label": "OD"}),
            json!({"date": "2026-01-06", "course_code": "DEMO102",
                   "slot": "10:00-11:00", "session_type": "Lab",
                   "status": "Absent", "label": "ABSENT"}),
        ];
        if let Some(code) = &args.course_code {
            entries.retain(|entry| entry["course_code"].as_str() == Some(code.as_str()));
        }
        // Tool contract is newest first; limit then keeps the newest.
        // Slot breaks same-day ties (later first), as the cache core
        // orders them: date-only sorting left the 09:00 entry ahead
        // of the 10:00 one on the same day.
        entries.sort_by(|a, b| {
            (b["date"].as_str(), b["slot"].as_str())
                .cmp(&(a["date"].as_str(), a["slot"].as_str()))
        });
        if let Some(limit) = args.limit {
            entries.truncate(limit as usize);
        }
        mock_snapshot(json!({"demo": true, "entries": entries}))
    }

    fn timetable(&self) -> Result<Snapshot, CoreError> {
        // `erp-proto` TimetableData / TimetableSlot field names;
        // faculty/room are explicit nulls, as the parser emits them.
        mock_snapshot(json!({
            "demo": true,
            "semester": null,
            "session": null,
            "note": "code-only timetable: ERP prints no faculty or room",
            "slots": [
                {"weekday": "Mon", "slot_label": "09:00-10:00",
                 "start_min": 540, "end_min": 600, "course_code": "DEMO101",
                 "course_name": "Demo Subject One", "faculty": null, "room": null},
                {"weekday": "Mon", "slot_label": "10:00-11:00",
                 "start_min": 600, "end_min": 660, "course_code": "DEMO102",
                 "course_name": "Demo Subject Two", "faculty": null, "room": null}
            ]
        }))
    }

    fn today_classes(&self) -> Result<Snapshot, CoreError> {
        // `erp-proto` TodayTimetableEntry fields, plus the documented
        // course_name join from Course Registered.
        mock_snapshot(json!({
            "demo": true,
            "note": "code-only timetable: ERP prints no faculty or room",
            "classes": [
                {"slot_label": "09:00-10:00", "course_code": "DEMO101",
                 "course_name": "Demo Subject One"}
            ]
        }))
    }

    fn internal_marks(&self) -> Result<Snapshot, CoreError> {
        // `erp-proto` InternalMarksData / InternalMarksCourse /
        // InternalMarkComponent field names.
        mock_snapshot(json!({
            "demo": true,
            "semester": null,
            "session": null,
            "note": "obtained as printed, no maximum on the tab; components rendered generically",
            "courses": [
                {"course_code": "DEMO101", "course_name": "Demo Subject One",
                 "obtained": 22,
                 "components": [
                    {"assessment_type": "Demo Component A", "obtained": 18, "max": 20},
                    {"assessment_type": "Demo Component B", "obtained": 24, "max": 30}
                ]}
            ]
        }))
    }

    fn results(&self) -> Result<Snapshot, CoreError> {
        // `erp-proto` ResultData / ResultSummary field names: the
        // real Result Details tab prints per-semester summary rows
        // and no per-course rows, so `courses` stays empty and the
        // top-level sgpa/cgpa mirror the (last) summary row, as the
        // bridge record does. The demo summary is invented and
        // labelled demo like every mock payload; an unpublished
        // real page is `published: false` with empty summaries.
        mock_snapshot(json!({
            "demo": true,
            "semester": null,
            "session": null,
            "published": true,
            "note": "per-semester summaries as printed; SGPA/CGPA are \
                     ERP-printed figures, never recomputed",
            "courses": [],
            "summaries": [
                {"session": "Demo Session", "section": "Demo Section",
                 "registered_courses": 6, "failed_courses": 0,
                 "registered_credits": 22, "earned_credits": 22,
                 "sgpa": 8.5, "cgpa": 8.5, "result_date": "2026-01-10"}
            ],
            "sgpa": 8.5,
            "cgpa": 8.5
        }))
    }

    fn fees_readonly(&self) -> Result<Snapshot, CoreError> {
        // One `erp-proto` FeeStatus per ledger (FeeRow columns as
        // real-check verified: Applied/Paid/Excess/Outstanding),
        // nested under academic/hostel. No currency
        // field: amounts are paise and the ERP prints no currency
        // code for the parser to carry. No pay action, link or
        // gateway field exists in this shape, ever (section 4d).
        mock_snapshot(json!({
            "demo": true,
            "note": "read-only display as printed; no payment in app or via MCP; \
                     a row with cancelled YES is void and must not be counted \
                     in any total; receipt_no is printed text only, never a link",
            "academic": {
                "kind": "Academic",
                "rows": [
                    {"year": "Demo Year", "semester": null,
                     "category": "Demo Category", "applied_paise": 10000000,
                     "paid_paise": 6000000, "excess_paise": 0,
                     "outstanding_paise": 4000000,
                     "receipt_date": "2026-01-05",
                     "receipt_no": "DEMO-RCPT-1", "cancelled": "NO"}
                ],
                "installments": []
            },
            "hostel": null,
            "hostel_note": "hostel figures only once a non-payment read source is verified"
        }))
    }

    fn notices(&self, args: &NoticesArgs) -> Result<Snapshot, CoreError> {
        // `erp-proto` Notice / NoticeAttachment field names. The
        // attachment url is null exactly as the parser emits it for
        // a session-discovered href (dropped, re-discovered live,
        // never persisted); downloads stay in the app.
        let mut items = vec![
            json!({"id": null, "title": "Demo notice", "date": "2026-01-05",
                   "category": null, "body": null,
                   "attachment": {"label": "View Attachment", "url": null},
                   "source": null, "expires_on": null}),
            json!({"id": null, "title": "Demo announcement", "date": "2026-01-04",
                   "category": null, "body": null, "attachment": null,
                   "source": null, "expires_on": null}),
        ];
        // Same contract as attendance_history: newest first, then
        // limit keeps the newest. This truncated in declaration
        // order, so reordering/adding a mock item would silently
        // make `limit: 1` return a stale notice.
        items.sort_by(|a, b| b["date"].as_str().cmp(&a["date"].as_str()));
        if let Some(limit) = args.limit {
            items.truncate(limit as usize);
        }
        mock_snapshot(json!({
            "demo": true,
            "note": "attachment metadata only; downloads stay in the app",
            "notices": items
        }))
    }

    fn exam_schedule(&self) -> Result<Snapshot, CoreError> {
        // `erp-proto` ExamScheduleData / ExamSlot fields, with the
        // ExamRegistrationData rows merged in as registration_rows
        // (one MCP tool over the two Examination pages).
        mock_snapshot(json!({
            "demo": true,
            "semester": null,
            "exams": [
                {"date": "2026-02-02", "slot_label": "10:00-12:00",
                 "start_min": 600, "end_min": 720, "course_code": "DEMO101",
                 "course_name": "Demo Subject One", "semester": "Demo",
                 "registration_kind": "Regular"}
            ],
            "registration_rows": [
                {"course_code": "DEMO101", "course_name": "Demo Subject One",
                 "semester": "Demo", "status": "REGISTERED", "extra": []}
            ]
        }))
    }

    fn admit_card_status(&self) -> Result<Snapshot, CoreError> {
        // `erp-proto` AdmitCardData field names; seat numbers ride
        // on rows[].seat_no, as printed, once a card is issued.
        mock_snapshot(json!({
            "demo": true,
            "download_available": false,
            "rows": [],
            "note": "seat_no shown only as printed on the ERP admit card"
        }))
    }

    fn courses(&self) -> Result<Snapshot, CoreError> {
        // `erp-proto` CourseRegisteredData / RegisteredCourse fields.
        // The real-tab columns (section/course_status/exam_type/
        // registration_type) are verbatim when printed and null
        // when not — one demo row of each, never invented.
        mock_snapshot(json!({
            "demo": true,
            "session": null,
            "semester": null,
            "courses": [
                {"course_code": "DEMO101", "course_name": "Demo Subject One",
                 "credits": 4, "is_audit": false, "is_honor": false,
                 "is_backlog": false, "course_type": "Theory",
                 "session": null, "semester": null,
                 "section": "Demo Section", "course_status": "Registered",
                 "exam_type": "Demo Exam Type",
                 "registration_type": "Regular"},
                {"course_code": "DEMO102", "course_name": "Demo Subject Two",
                 "credits": 3, "is_audit": false, "is_honor": false,
                 "is_backlog": false, "course_type": "Lab",
                 "session": null, "semester": null,
                 "section": null, "course_status": null,
                 "exam_type": null, "registration_type": null}
            ],
            "registration_slip_available": false
        }))
    }

    fn profile(&self) -> Result<Snapshot, CoreError> {
        // Deliberate redacted subset of `erp-proto` StudentProfile:
        // name/branch/semester only (see module docs).
        mock_snapshot(json!({
            "demo": true,
            "redacted": true,
            "name": "Demo Student",
            "branch": "Demo Branch",
            "semester": "Demo",
            "note": "address/qualification/disciplinary tabs are not exposed via MCP"
        }))
    }

    fn placements(&self) -> Result<Snapshot, CoreError> {
        // `erp-proto` PlacementData / PlacementDrive field names.
        mock_snapshot(json!({
            "demo": true,
            "note": "as printed; no inferred eligibility verdict",
            "drives": [
                {"company": "Demo Company", "date": "2026-02-10",
                 "salary": "Demo", "eligibility": "Demo",
                 "degree_branch": "Demo"}
            ]
        }))
    }

    fn holidays(&self) -> Result<Snapshot, CoreError> {
        // `erp-proto` HolidaysData / Holiday field names.
        mock_snapshot(json!({
            "demo": true,
            "holidays": [
                {"title": "Demo Holiday", "date": "2026-01-26", "day": "Monday"}
            ]
        }))
    }
}
