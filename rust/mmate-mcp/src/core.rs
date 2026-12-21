//! The core-data seam: MCP is a second consumer of the same Rust core as
//! the phone app, not a second data layer (PLAN.md section 1.7 / 4e).
//!
//! [`CoreData`] is the trait the real core (`erp-proto` + `erp-client` +
//! `erp-analytics` + `mmate-core`, cache-first with freshness/drift rules)
//! will implement once its parsers are verified against the real ERP.
//! Until then [`MockCore`] serves clearly-labelled invented data so the
//! protocol, consent gate and error taxonomy can be built and tested.
//!
//! Payloads are `serde_json::Value` at this seam on purpose: the ERP
//! shapes lock only when their scrubbed fixtures land (section 3a), and
//! inventing 14 typed structs now would manufacture rework. The trait
//! methods, freshness envelope and errors are the stable contract; each
//! payload tightens to a typed struct as its parser is verified.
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
    /// The on-device/on-machine cache (the normal MCP path: a tool call
    /// is not a fresh ERP fetch by default, section 4e rate limits).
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
#[derive(Debug, Clone, Serialize)]
pub struct Snapshot {
    pub data: Value,
    pub freshness: Freshness,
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
    /// Overall + subject-wise attendance %, ERP-printed values preferred
    /// (E3). No skip/buffer verdict until the 75% rule is sourced.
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
    /// Result/Marks tabs (E6). Honest empty state until the ERP posts;
    /// no SGPA maths until the grade scale is sourced.
    fn results(&self) -> Result<Snapshot, CoreError>;
    /// Academic fees as printed: total/paid/balance/due, instalments and
    /// fine if the read-only tab prints them (E7; hostel E8 only once a
    /// non-payment read source is verified). Read-only display only.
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
    /// Course Registered: codes, names, credits, flags (E13).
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
    fn attendance(&self) -> Result<Snapshot, CoreError> {
        mock_snapshot(json!({
            "demo": true,
            "overall_percent_printed": 79.2,
            "threshold_note": "75% line is app-side config, not an ERP-printed rule; \
                               no skip verdict until the rule is sourced",
            "subjects": [
                {"course_code": "DEMO101", "course_name": "Demo Subject One",
                 "present": 33, "absent": 6, "od": 1, "percent_printed": 82.5},
                {"course_code": "DEMO102", "course_name": "Demo Subject Two",
                 "present": 24, "absent": 8, "od": 0, "percent_printed": 75.0}
            ]
        }))
    }

    fn attendance_history(&self, args: &AttendanceHistoryArgs) -> Result<Snapshot, CoreError> {
        let mut rows = vec![
            json!({"date": "2026-01-05", "course_code": "DEMO101", "status": "PRESENT"}),
            json!({"date": "2026-01-06", "course_code": "DEMO101", "status": "OD"}),
            json!({"date": "2026-01-06", "course_code": "DEMO102", "status": "ABSENT"}),
        ];
        if let Some(code) = &args.course_code {
            rows.retain(|row| row["course_code"].as_str() == Some(code.as_str()));
        }
        // Tool contract is newest first; limit then keeps the newest.
        rows.sort_by(|a, b| b["date"].as_str().cmp(&a["date"].as_str()));
        if let Some(limit) = args.limit {
            rows.truncate(limit as usize);
        }
        mock_snapshot(json!({"demo": true, "rows": rows}))
    }

    fn timetable(&self) -> Result<Snapshot, CoreError> {
        mock_snapshot(json!({
            "demo": true,
            "note": "code-only timetable: ERP prints no faculty or room",
            "days": [
                {"day": "Monday", "slots": [
                    {"slot": "09:00-10:00", "course_code": "DEMO101",
                     "course_name": "Demo Subject One"},
                    {"slot": "10:00-11:00", "course_code": "DEMO102",
                     "course_name": "Demo Subject Two"}
                ]}
            ]
        }))
    }

    fn today_classes(&self) -> Result<Snapshot, CoreError> {
        mock_snapshot(json!({
            "demo": true,
            "note": "code-only timetable: ERP prints no faculty or room",
            "classes": [
                {"slot": "09:00-10:00", "course_code": "DEMO101",
                 "course_name": "Demo Subject One"}
            ]
        }))
    }

    fn internal_marks(&self) -> Result<Snapshot, CoreError> {
        mock_snapshot(json!({
            "demo": true,
            "note": "components rendered generically; IA/MSE/ESE scheme unverified",
            "subjects": [
                {"course_code": "DEMO101", "components": [
                    {"type": "Demo Component A", "obtained": 18, "max": 20},
                    {"type": "Demo Component B", "obtained": 24, "max": 30}
                ]}
            ]
        }))
    }

    fn results(&self) -> Result<Snapshot, CoreError> {
        // Mirrors the recon state: Result/Marks pages exist but were
        // empty, so the honest answer is an empty list, not invented
        // grades or SGPA maths on an unsourced scale.
        mock_snapshot(json!({
            "demo": true,
            "published": false,
            "note": "ERP has not published results; grade scale unverified",
            "semesters": []
        }))
    }

    fn fees_readonly(&self) -> Result<Snapshot, CoreError> {
        mock_snapshot(json!({
            "demo": true,
            "note": "read-only display as printed; no payment in app or via MCP",
            "academic": {"currency": "INR", "total_paise": 10000000, "paid_paise": 6000000, "balance_paise": 4000000,
                         "due_date": null, "instalments": [], "fine": null},
            "hostel": null,
            "hostel_note": "hostel figures only once a non-payment read source is verified"
        }))
    }

    fn notices(&self, args: &NoticesArgs) -> Result<Snapshot, CoreError> {
        let mut items = vec![
            json!({"title": "Demo notice", "date": "2026-01-05",
                   "attachment": {"name": "demo-notice.pdf", "download": "in-app only"}}),
            json!({"title": "Demo announcement", "date": "2026-01-04", "attachment": null}),
        ];
        // Same contract as attendance_history: newest first, then
        // limit keeps the newest. This truncated in declaration
        // order, so reordering/adding a mock item would silently
        // make `limit: 1` return a stale notice.
        items.sort_by(|a, b| b["date"].as_str().cmp(&a["date"].as_str()));
        if let Some(limit) = args.limit {
            items.truncate(limit as usize);
        }
        mock_snapshot(json!({"demo": true, "notices": items}))
    }

    fn exam_schedule(&self) -> Result<Snapshot, CoreError> {
        mock_snapshot(json!({
            "demo": true,
            "registration_status": "REGISTERED",
            "exams": [
                {"date": "2026-02-02", "slot": "10:00-12:00", "course_code": "DEMO101",
                 "course_name": "Demo Subject One", "semester": "Demo", "kind": "Regular"}
            ]
        }))
    }

    fn admit_card_status(&self) -> Result<Snapshot, CoreError> {
        mock_snapshot(json!({
            "demo": true,
            "available": false,
            "seat_number": null,
            "note": "seat number shown only as printed on the ERP admit card"
        }))
    }

    fn courses(&self) -> Result<Snapshot, CoreError> {
        mock_snapshot(json!({
            "demo": true,
            "courses": [
                {"course_code": "DEMO101", "course_name": "Demo Subject One", "credits": 4},
                {"course_code": "DEMO102", "course_name": "Demo Subject Two", "credits": 3}
            ]
        }))
    }

    fn profile(&self) -> Result<Snapshot, CoreError> {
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
        mock_snapshot(json!({
            "demo": true,
            "note": "as printed; no inferred eligibility verdict",
            "drives": [
                {"company": "Demo Company", "date": "2026-02-10",
                 "salary_as_printed": "Demo", "eligibility_as_printed": "Demo",
                 "degree_branch_as_printed": "Demo"}
            ]
        }))
    }

    fn holidays(&self) -> Result<Snapshot, CoreError> {
        mock_snapshot(json!({
            "demo": true,
            "holidays": [{"date": "2026-01-26", "name": "Demo Holiday"}]
        }))
    }
}
