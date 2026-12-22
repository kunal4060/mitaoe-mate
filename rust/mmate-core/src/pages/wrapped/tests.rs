use std::fs;
use std::path::PathBuf;

use serde_json::{Value, json};

use erp_analytics::records;

use super::*;
use crate::{ATTENDANCE_DETAIL, PAGES};

/// Monday 2025-07-07, the default calendar's first class day.
fn d0() -> i32 {
    records::epoch_day("2025-07-07").unwrap()
}

fn iso(day: i32) -> String {
    page_client::dates::iso_date(i64::from(day))
}

fn calendar(instructional: impl IntoIterator<Item = i32>, others: &[(i32, &str)]) -> Value {
    let mut entries: Vec<(i32, Value)> = instructional
        .into_iter()
        .map(|day| {
            (
                day,
                json!({"date": iso(day), "kind": "Instructional Day", "group": "General (Semester)", "note": ""}),
            )
        })
        .collect();
    entries.extend(others.iter().map(|&(day, kind)| {
        (
            day,
            json!({"date": iso(day), "kind": kind, "group": "General (Semester)", "note": ""}),
        )
    }));
    entries.sort_by_key(|(day, _)| *day);
    let entries: Vec<Value> = entries.into_iter().map(|(_, entry)| entry).collect();
    json!({"entries": entries, "semester_id": "AP2", "update_time": 1})
}

struct Fixture {
    core: Core,
    dir: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("mmate-core-wrapped-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for sub in [
            format!("{PAGES}/AP2/{ATTENDANCE_DETAIL}"),
            format!("{PAGES}/AP1"),
        ] {
            fs::create_dir_all(dir.join(sub)).unwrap();
        }
        let core = Core::for_test(&dir);
        core.write(
            SEMESTERS,
            &json!({"semesters": [
                {"id": "AP2", "name": "Fall Semester 2025-26"},
                {"id": "AP1", "name": "Winter Semester 2024-25"}
            ], "update_time": 1}),
        );
        core.write(crate::SELECTED, &"AP2");
        let fixture = Self { core, dir };
        fixture.page(
            CALENDAR,
            &calendar(d0()..d0() + 60, &[(d0() + 70, "Final Assessment Test")]),
        );
        fixture
    }

    fn page(&self, file: &str, value: &Value) {
        self.core.write(&format!("{PAGES}/AP2/{file}"), value);
    }

    fn shared(&self, file: &str, value: &Value) {
        self.core.write(&format!("{PAGES}/{file}"), value);
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn cached_wrapped_requires_finished_calendar_with_class_days() {
    let fixture = Fixture::new("calendar-gate");
    let today = fixture.core.ist_now().0;

    // Classes still running or ended yesterday: none.
    fixture.page(CALENDAR, &calendar(today - 5..=today + 1, &[]));
    assert_eq!(fixture.core.cached_wrapped("f".into()), None);
    fixture.page(CALENDAR, &calendar(today - 5..today, &[]));
    assert_eq!(fixture.core.cached_wrapped("f".into()), None);

    // No instructional days or missing calendar file: none.
    fixture.page(CALENDAR, &calendar([], &[(d0(), "Holiday")]));
    assert_eq!(fixture.core.cached_wrapped("f".into()), None);
    let _ = fs::remove_file(fixture.dir.join(format!("{PAGES}/AP2/{CALENDAR}")));
    assert_eq!(fixture.core.cached_wrapped("f".into()), None);

    // Classes finished at least two days ago: returns report.
    fixture.page(
        CALENDAR,
        &calendar(today - 5..today - 1, &[(today + 3, "CAT - I")]),
    );
    let report = fixture.core.cached_wrapped("f".into()).expect("report");
    assert_eq!(
        (report.first_day, report.last_day, report.window_end),
        (today - 5, today - 2, today + 3)
    );
}

#[test]
fn cached_wrapped_assembles_all_on_disk_pages() {
    let fixture = Fixture::new("assemble");

    fixture.page(
        TIMETABLE,
        &json!({"slots": [{"serial": "1", "day": "MON", "slot": "A1", "course_code": "CSE1001", "course_type": "",
            "room_no": "101", "block": "AB1", "start_time": "08:00", "end_time": "08:50", "name": "CSE1001",
            "kind": "Theory", "faculty": "FAC ONE - SCOPE", "credits": "3"}], "courses": [], "semester_id": "AP2", "update_time": 1}),
    );
    // Exams, attendance and marks ride the bridge envelope under
    // the stored current term (fees/notices pattern), not the
    // legacy page cache: sign the fixture in as a real student and
    // seed all three.
    {
        use crate::erp_bridge::cache_io::CacheNamespace;
        use erp_proto::pagespec::{
            ATTENDANCE as ATTENDANCE_SPEC, EXAM_SCHEDULE, INTERNAL_MARKS, Query,
        };
        use erp_proto::term::TermKey;
        use erp_proto::types::{
            AttendanceCourse, AttendanceData, AttendanceSummary, CourseType, ExamRegistrationKind,
            ExamScheduleData, ExamSlot, InternalMarkComponent, InternalMarksCourse,
            InternalMarksData,
        };

        let account = crate::Account {
            username: "22BCE0001".into(),
            password: "pw".into(),
            registration_number: None,
        };
        fixture
            .core
            .install(crate::Session::new(account, &fixture.core.shared).unwrap());
        let term = TermKey::new("2025-26", "Semester 2").unwrap();
        let generation = fixture
            .core
            .erp_cache_reserve_generation(CacheNamespace::Real)
            .unwrap();
        let payload = ExamScheduleData {
            semester: Some("Semester 2".into()),
            exams: vec![ExamSlot {
                date: "2025-08-01".into(),
                slot_label: "09:30 AM - 11:00 AM".into(),
                start_min: Some(570),
                end_min: Some(660),
                course_code: "CSE1001".into(),
                course_name: Some("CSE1001".into()),
                semester: Some("Semester 2".into()),
                registration_kind: ExamRegistrationKind::Regular,
            }],
            fetched_at_unix: 1,
        };
        fixture
            .core
            .erp_cache_store(
                CacheNamespace::Real,
                &EXAM_SCHEDULE,
                &Query::for_term(&term),
                generation,
                payload.fetched_at_unix,
                &payload,
            )
            .unwrap();
        let attendance = AttendanceData {
            semester: Some("Semester 2".into()),
            session: Some("2025-26".into()),
            summary: AttendanceSummary {
                total: 50,
                present: 45,
                absent: 5,
                od: 0,
                percent: Some(90.0),
            },
            courses: vec![AttendanceCourse {
                course_code: "CSE1001".into(),
                course_name: "CSE1001 name".into(),
                course_type: CourseType::Theory,
                component: None,
                faculty_name: None,
                classes_total: 50,
                classes_present: 45,
                classes_absent: 5,
                classes_od: None,
                erp_percent: Some(90.0),
                history: Vec::new(),
            }],
            fetched_at_unix: 1,
        };
        fixture
            .core
            .erp_cache_store(
                CacheNamespace::Real,
                &ATTENDANCE_SPEC,
                &Query::for_term(&term),
                generation,
                attendance.fetched_at_unix,
                &attendance,
            )
            .unwrap();
        let marks = InternalMarksData {
            semester: Some("Semester 2".into()),
            session: Some("2025-26".into()),
            courses: vec![InternalMarksCourse {
                course_code: "CSE1001".into(),
                course_name: Some("CSE1001 name".into()),
                obtained: Some(50.0),
                components: vec![InternalMarkComponent {
                    assessment_type: "QUIZ1".into(),
                    obtained: Some(50.0),
                    max: Some(50.0),
                }],
            }],
            fetched_at_unix: 1,
        };
        fixture
            .core
            .erp_cache_store(
                CacheNamespace::Real,
                &INTERNAL_MARKS,
                &Query::for_term(&term),
                generation,
                marks.fetched_at_unix,
                &marks,
            )
            .unwrap();
        fixture
            .core
            .erp_store_current_term(CacheNamespace::Real, &term)
            .unwrap();
    }
    // Legacy grades/history caches are never read: Wrapped's
    // grades/CGPA slides recompute on a grade-point scale
    // unverified for MITAOE, so they stay out (results are
    // display-only printed figures).
    let report = fixture.core.cached_wrapped("f".into()).expect("report");
    assert_eq!(
        (report.semester_id.as_str(), report.semester_name.as_str()),
        ("AP2", "Fall Semester 2025-26")
    );
    assert!(report.attendance.is_some());
    // No class-history bridge record yet: streak slides stay out
    // rather than reading the legacy history cache.
    assert!(report.streak.is_none());
    // Places derive from taken classes (history): out with streak.
    assert!(report.places.is_none());
    assert!(report.full_marks.is_some());
    assert!(report.exams.is_some());
    assert!(report.grades.is_none());
    assert!(report.cgpa.is_none());
    // No clean previous-semester attendance source and no
    // verified GPA scale: the comparison slide stays out.
    assert!(report.previous.is_none());
}

#[test]
fn wrapped_stale_reflects_cached_results() {
    let fixture = Fixture::new("stale");
    // Nothing cached yet: grades (and their history, the same
    // results envelope) need fetching.
    let stale = fixture.core.wrapped_stale("f".into(), "AP2".into());
    assert!(stale.grades && stale.grade_history);

    // Once the results envelope is cached under the stored
    // current term, neither flag is stale. The legacy
    // grades/history files do not count.
    let now = fixture.core.shared.runtime.clock().now_ms() / 1000;
    fixture.page(
        "grades.json",
        &json!({"courses": [], "semesters": [], "semester_id": "AP2", "update_time": now}),
    );
    assert!(fixture.core.wrapped_stale("f".into(), "AP2".into()).grades);
    {
        use crate::erp_bridge::cache_io::CacheNamespace;
        use erp_proto::pagespec::{Query, RESULTS};
        use erp_proto::term::TermKey;
        let account = crate::Account {
            username: "22BCE0001".into(),
            password: "x".into(),
            registration_number: None,
        };
        fixture
            .core
            .install(crate::Session::new(account, &fixture.core.shared).unwrap());
        let term = TermKey::new("2025-26", "Semester 2").unwrap();
        let generation = fixture
            .core
            .erp_cache_reserve_generation(CacheNamespace::Real)
            .unwrap();
        let results = erp_proto::types::ResultData {
            semester: Some("Semester 2".into()),
            session: Some("2025-26".into()),
            courses: Vec::new(),
            sgpa: Some(8.5),
            cgpa: Some(8.5),
            summaries: Vec::new(),
            fetched_at_unix: u64::try_from(now).unwrap(),
        };
        fixture
            .core
            .erp_cache_store(
                CacheNamespace::Real,
                &RESULTS,
                &Query::for_term(&term),
                generation,
                results.fetched_at_unix,
                &results,
            )
            .unwrap();
        fixture
            .core
            .erp_store_current_term(CacheNamespace::Real, &term)
            .unwrap();
    }
    let fresh = fixture.core.wrapped_stale("f".into(), "AP2".into());
    assert!(!fresh.grades && !fresh.grade_history);
}
