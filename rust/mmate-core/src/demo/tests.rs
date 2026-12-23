use std::fs;

use page_client::spec;

use super::*;

#[test]
fn keys_name_semester_and_args() {
    assert_eq!(key("profile", None, &[]), "profile");
    assert_eq!(key("grades", Some("AP1"), &[]), "grades@AP1");
    assert_eq!(
        key(
            "full_attendance",
            Some("AP1"),
            &[("course_id", "C1"), ("type", "TH")]
        ),
        "full_attendance@AP1?course_id=C1&type=TH"
    );
}

#[tokio::test]
async fn demo_reads_sample_pages_and_never_calls_erp() {
    let dir = std::env::temp_dir().join(format!("mmate-core-demo-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let bundle = r#"{"schema":1,"pages":{
        "semesters":{"semesters":[{"id":"AP1","name":"Fall 2026"}],"update_time":1},
        "day_page?course_id=C1&date=01-Jul-2026":{"course":"C1"},
        "day_page?date=01-Jul-2026":[],
        "full_attendance@AP1?course_id=C1&course_type=Theory":{"records":[]}
    }}"#;
    fs::write(dir.join(FILE), bundle).unwrap();
    // Signed in without the sign-in, so the bundle written above stays (see embedded_demo_signs_in_fresh_and_every_page_reads for Core::open).
    let account = Account {
        username: USERNAME.into(),
        password: PASSWORD.into(),
        registration_number: None,
    };
    let core = Core::for_test(&dir);
    let session = crate::Session::new(account.clone(), &core.shared).unwrap();
    core.install(session);
    core.write_account(&account, false);

    assert_eq!(
        core.account_status(),
        mmate_domain::account::AccountStatus::SignedIn {
            username: USERNAME.into(),
            standing: mmate_domain::account::Standing::Demo
        }
    );
    let semesters = core.fetch_semesters("demo-semesters".into()).await.unwrap();
    assert_eq!(semesters.items.len(), 1);
    // A page recorded for another day stands in for this one.
    assert!(
        core.demo_page::<Vec<Value>>("day_page", None, &[("date", "02-Jul-2026")])
            .await
            .is_some_and(|page| page.is_ok())
    );
    // Nor may a page recorded with an identity argument stand in for a
    // date-only ask (the bundle's day_page above sorts before the
    // date-only one and would have been served first).
    assert!(
        core.demo_page::<Value>("day_page", None, &[("date", "03-Jul-2026")])
            .await
            .is_some_and(|page| page.is_ok_and(|page| page.is_array()))
    );
    // Identity arguments never fall back: C1's recorded history must not be
    // served as C2's (or as C1's lab), only a date may differ.
    assert!(
        core.demo_page::<Value>(
            "full_attendance",
            Some("AP1"),
            &[("course_id", "C1"), ("course_type", "Theory")],
        )
        .await
        .is_some_and(|page| page.is_ok())
    );
    for args in [
        [("course_id", "C2"), ("course_type", "Theory")],
        [("course_id", "C1"), ("course_type", "Lab")],
    ] {
        assert!(
            core.demo_page::<Value>("full_attendance", Some("AP1"), &args)
                .await
                .is_some_and(|page| page.is_err()),
            "identity fallback served another course's page for {args:?}"
        );
    }
    // Not recorded at all, and anything that needs a real session: never ERP.
    assert_eq!(
        core.fetch_profile("demo-profile".into()).await.err(),
        Some(unavailable())
    );
    core.ensure_fresh_session("demo-fresh".into(), 0)
        .await
        .unwrap();
}

/// The embedded bundle (`assets/demo.json`), as demo sign-in opens it fresh.
const EMBEDDED_DEMO: &str = BUNDLE;

/// `key`'s parts: the page's name, its semester and its arguments.
fn parts(key: &str) -> (&str, Option<&str>, Vec<(&str, &str)>) {
    let (page, query) = key.split_once('?').unwrap_or((key, ""));
    let (name, semester) = page
        .split_once('@')
        .map_or((page, None), |(name, semester)| (name, Some(semester)));
    let args = query
        .split('&')
        .filter(|arg| !arg.is_empty())
        .map(|arg| arg.split_once('=').unwrap_or((arg, "")))
        .collect();
    (name, semester, args)
}

/// Page `key` of the signed-in demo, as `spec`'s type: from the bundle as recorded, and as the
/// app reads it ([`Core::demo_page`]).
async fn read<T: DeserializeOwned>(core: &Core, spec: &spec::PageSpec<T>, key: &str, page: &Value) {
    if let Err(error) = serde_json::from_value::<T>(page.clone()) {
        panic!("{key} is not a {}: {error}", spec.name);
    }
    let (name, semester, args) = parts(key);
    assert_eq!(
        key,
        super::key(name, semester, &args),
        "{key} is not a demo key"
    );
    let read = core.demo_page::<T>(name, semester, &args).await;
    assert!(read.is_some_and(|page| page.is_ok()), "{key} not read");
}

#[tokio::test]
async fn embedded_demo_signs_in_fresh_and_every_page_reads() {
    let dir = std::env::temp_dir().join(format!("mmate-core-edge-demo-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let data = dir.to_string_lossy().to_string();
    let cache = crate::tests::shared_cache();
    let core = Core::open("demo-new".into(), data, cache, crate::Shared::default()).unwrap();
    let account = Account {
        username: USERNAME.into(),
        password: PASSWORD.into(),
        registration_number: None,
    };
    // The exact fresh-install chain LoginScreen drives: sign_in with the demo
    // constants, no server, no saved bundle on disk beforehand.
    let signed = core
        .sign_in(
            "demo-sign-in".into(),
            account.username.clone(),
            PASSWORD.into(),
        )
        .await;
    assert_eq!(signed, Ok(SignIn::Done));
    assert_eq!(
        core.account_status(),
        mmate_domain::account::AccountStatus::SignedIn {
            username: USERNAME.into(),
            standing: mmate_domain::account::Standing::Demo
        }
    );

    let bundle: Bundle = serde_json::from_str(EMBEDDED_DEMO).unwrap();
    assert!(
        bundle.schema <= SCHEMA,
        "the embedded demo needs a newer app"
    );
    assert!(!bundle.pages.is_empty());
    for name in spec::names() {
        // The legacy course page and the legacy outing pages are dropped
        // (MITAOE has no LMS and no general/weekend outing): their specs
        // stay in page-proto until that module drops them, but the demo
        // bundle no longer carries pages nothing reads. The legacy
        // marks page likewise: the bundle carries the clean
        // `internal_marks` payload instead. The legacy grades,
        // grade-details and grade-history pages likewise: the
        // bundle carries the clean `results` payload (per-semester
        // summaries are the history; no planner, no breakdown). The legacy academic
        // calendar likewise: the bundle carries the clean `holidays`
        // payload, and the calendar merges it with the exam schedule
        // — no instructional-day entries, no invented semester dates.
        // Class history has no
        // bridge record yet, so the bundle carries no
        // `full_attendance` page either. The legacy mentor page
        // likewise swapped: the bundle's `mentor` key carries the
        // clean ERP `MentorData` payload (seeded as a demo envelope
        // below), not the legacy details/messages shape — the key
        // still satisfies the legacy name in this loop.
        if name.starts_with("course_page_")
            || name.ends_with("_outing")
            || name == "marks"
            || name == "grades"
            || name == "grade_details"
            || name == "grade_history"
            || name == "academic_calendar"
            || name == "full_attendance"
        {
            continue;
        }
        assert!(
            bundle.pages.keys().any(|key| parts(key).0 == name),
            "assets/demo.json has no {name} page, so the demo account can't show it"
        );
    }
    for (key, page) in &bundle.pages {
        // One arm per page in `spec::each`; a name the app doesn't know fails.
        macro_rules! pages {
            ($($spec:ident),* $(,)?) => {
                match parts(key).0 {
                    $(name if name == spec::$spec.name => read(&core, &spec::$spec, key, page).await,)*
                    // ERP-shaped pages (erp-proto), not legacy read specs yet.
                    "fees" => {
                        let fees: erp_proto::types::FeeStatus =
                            serde_json::from_value(page.clone()).unwrap();
                        assert!(!fees.rows.is_empty() && fees.outstanding_paise() > 0);
                        assert!(core.demo_page::<Value>("fees", None, &[]).await.is_some_and(|p| p.is_ok()));
                        // Sign-in seeded the demo ERP envelope: the watch
                        // row reads the same fictional ledger back, and
                        // the demo fetch answers from it (no ERP call).
                        let cached = core.cached_fees("demo-fees".into()).expect("seeded demo fees");
                        assert_eq!(cached.rows.len(), fees.rows.len());
                        assert_eq!(cached.fetched_at_unix, fees.fetched_at_unix);
                        assert_eq!(
                            core.fetch_fees("demo-fees-fetch".into()).await.unwrap().rows.len(),
                            fees.rows.len()
                        );
                    }
                    "notices" => {
                        let notices: erp_proto::types::NoticesData =
                            serde_json::from_value(page.clone()).unwrap();
                        assert!(!notices.notices.is_empty());
                        assert!(core.demo_page::<Value>("notices", None, &[]).await.is_some_and(|p| p.is_ok()));
                        let cached = core
                            .cached_notices("demo-notices".into())
                            .expect("seeded demo notices");
                        assert_eq!(cached.notices.len(), notices.notices.len());
                        assert_eq!(cached.fetched_at_unix, notices.fetched_at_unix);
                    }
                    "timetable" => {
                        let timetable: erp_proto::types::TimetableData =
                            serde_json::from_value(page.clone()).unwrap();
                        assert!(!timetable.slots.is_empty());
                        assert!(core.demo_page::<Value>("timetable", None, &[]).await.is_some_and(|p| p.is_ok()));
                        // Sign-in seeded the demo envelope under the
                        // payload's term and stored that term: the
                        // watch row reads the same fictional slots.
                        let cached = core
                            .cached_timetable("demo-timetable".into())
                            .expect("seeded demo timetable");
                        assert_eq!(cached.slots.len(), timetable.slots.len());
                        assert_eq!(cached.fetched_at_unix, timetable.fetched_at_unix);
                        assert_eq!(cached.semester, timetable.semester);
                        assert_eq!(
                            core.fetch_timetable("demo-timetable-fetch".into())
                                .await
                                .unwrap()
                                .slots
                                .len(),
                            timetable.slots.len()
                        );
                    }
                    "exam_schedule" => {
                        let exams: erp_proto::types::ExamScheduleData =
                            serde_json::from_value(page.clone()).unwrap();
                        assert!(!exams.exams.is_empty());
                        assert!(core.demo_page::<Value>("exam_schedule", None, &[]).await.is_some_and(|p| p.is_ok()));
                        // Sign-in seeded the demo envelope under the
                        // stored current term: the watch row reads
                        // the same fictional sittings back.
                        let cached = core
                            .cached_exams("demo-exams".into())
                            .expect("seeded demo exams");
                        assert_eq!(cached.exams.len(), exams.exams.len());
                        assert_eq!(cached.fetched_at_unix, exams.fetched_at_unix);
                        assert_eq!(cached.semester, exams.semester);
                        assert_eq!(cached.regular_count as usize, exams.exams.len());
                        assert_eq!(
                            core.fetch_exams("demo-exams-fetch".into())
                                .await
                                .unwrap()
                                .exams
                                .len(),
                            exams.exams.len()
                        );
                    }
                    "attendance" => {
                        let attendance: erp_proto::types::AttendanceData =
                            serde_json::from_value(page.clone()).unwrap();
                        assert!(!attendance.courses.is_empty());
                        assert!(core.demo_page::<Value>("attendance", None, &[]).await.is_some_and(|p| p.is_ok()));
                        // Sign-in seeded the demo envelope under the
                        // stored current term: the watch row reads
                        // the same fictional rows back, verdicts
                        // withheld (threshold rule unknown).
                        let cached = core
                            .cached_attendance("demo-attendance".into())
                            .expect("seeded demo attendance");
                        assert_eq!(cached.courses.len(), attendance.courses.len());
                        assert_eq!(cached.fetched_at_unix, attendance.fetched_at_unix);
                        assert_eq!(cached.semester, attendance.semester);
                        assert!(
                            cached
                                .courses
                                .iter()
                                .all(|c| c.skippable.is_none() && c.classes_needed.is_none())
                        );
                        assert_eq!(
                            core.fetch_attendance("demo-attendance-fetch".into())
                                .await
                                .unwrap()
                                .courses
                                .len(),
                            attendance.courses.len()
                        );
                    }
                    "internal_marks" => {
                        let marks: erp_proto::types::InternalMarksData =
                            serde_json::from_value(page.clone()).unwrap();
                        assert!(!marks.courses.is_empty());
                        assert!(core.demo_page::<Value>("internal_marks", None, &[]).await.is_some_and(|p| p.is_ok()));
                        // Sign-in seeded the demo envelope under the
                        // stored current term: the watch row reads
                        // the same fictional marks back.
                        let cached = core
                            .cached_marks("demo-marks".into())
                            .expect("seeded demo marks");
                        assert_eq!(cached.courses.len(), marks.courses.len());
                        assert_eq!(cached.fetched_at_unix, marks.fetched_at_unix);
                        assert_eq!(cached.semester, marks.semester);
                        assert_eq!(
                            core.fetch_marks("demo-marks-fetch".into())
                                .await
                                .unwrap()
                                .courses
                                .len(),
                            marks.courses.len()
                        );
                    }
                    "results" => {
                        let results: erp_proto::types::ResultData =
                            serde_json::from_value(page.clone()).unwrap();
                        assert!(!results.summaries.is_empty());
                        assert!(core.demo_page::<Value>("results", None, &[]).await.is_some_and(|p| p.is_ok()));
                        // Sign-in seeded the demo envelope under the
                        // stored current term: the watch row reads
                        // the same fictional summaries back, printed
                        // SGPA/CGPA verbatim, display-only.
                        let cached = core
                            .cached_results("demo-results".into())
                            .expect("seeded demo results");
                        assert_eq!(cached.summaries.len(), results.summaries.len());
                        assert_eq!(cached.fetched_at_unix, results.fetched_at_unix);
                        assert_eq!(cached.cgpa, results.cgpa);
                        assert!(cached.is_published);
                        assert_eq!(
                            core.fetch_results("demo-results-fetch".into())
                                .await
                                .unwrap()
                                .summaries
                                .len(),
                            results.summaries.len()
                        );
                    }
                    "holidays" => {
                        let holidays: erp_proto::types::HolidaysData =
                            serde_json::from_value(page.clone()).unwrap();
                        assert!(!holidays.holidays.is_empty());
                        assert!(core.demo_page::<Value>("holidays", None, &[]).await.is_some_and(|p| p.is_ok()));
                        // Sign-in seeded the demo envelope: the
                        // calendar watch row merges the fictional
                        // holidays with the seeded exam sittings, and
                        // the demo fetch answers from them (no ERP
                        // call, no semester dates invented around them).
                        let cached = core
                            .cached_calendar("demo-calendar".into())
                            .expect("seeded demo calendar");
                        assert_eq!(cached.holiday_count as usize, holidays.holidays.len());
                        assert!(cached.exam_count > 0);
                        assert_eq!(
                            cached.events.len(),
                            holidays.holidays.len() + cached.exam_count as usize
                        );
                        assert_eq!(
                            core.fetch_calendar("demo-calendar-fetch".into())
                                .await
                                .unwrap()
                                .events
                                .len(),
                            cached.events.len()
                        );
                    }
                    "profile" => {
                        let profile: erp_proto::types::StudentProfile =
                            serde_json::from_value(page.clone()).unwrap();
                        assert!(!profile.name.is_empty());
                        assert!(core.demo_page::<Value>("profile", None, &[]).await.is_some_and(|p| p.is_ok()));
                        // Sign-in seeded the demo envelope: the watch
                        // row reads the same fictional identity back,
                        // redacted subset only.
                        let cached = core
                            .cached_profile("demo-profile".into())
                            .expect("seeded demo profile");
                        assert_eq!(cached.name, profile.name);
                        assert_eq!(cached.prn, profile.prn);
                        assert_eq!(cached.fetched_at_unix, profile.fetched_at_unix);
                        assert_eq!(
                            core.fetch_profile("demo-profile-fetch".into())
                                .await
                                .unwrap()
                                .name,
                            profile.name
                        );
                    }
                    "mentor" => {
                        let mentor: erp_proto::types::MentorData =
                            serde_json::from_value(page.clone()).unwrap();
                        // Fictional and labelled as such, never a real
                        // mentor recorded from an account.
                        assert!(
                            mentor
                                .mentor_name
                                .as_deref()
                                .is_some_and(|name| name.contains("fictional"))
                        );
                        assert!(!mentor.sections.is_empty());
                        assert!(core.demo_page::<Value>("mentor", None, &[]).await.is_some_and(|p| p.is_ok()));
                        // Sign-in seeded the demo envelope. The mentor
                        // watch row is still `not_wired` (no cache
                        // accessor yet), so read the envelope directly:
                        // when that wiring lands it reads exactly this.
                        let envelope = core
                            .erp_cache_read(
                                CacheNamespace::Demo,
                                &erp_proto::pagespec::MENTOR,
                                &Query::NONE,
                            )
                            .expect("demo mentor envelope readable")
                            .expect("seeded demo mentor");
                        assert_eq!(envelope.payload.mentor_name, mentor.mentor_name);
                        assert_eq!(envelope.payload.sections.len(), mentor.sections.len());
                        assert_eq!(envelope.payload.fetched_at_unix, mentor.fetched_at_unix);
                    }
                    "dashboard" => {
                        let dashboard: erp_proto::types::DashboardData =
                            serde_json::from_value(page.clone()).unwrap();
                        assert_eq!(dashboard.attendance_overall_percent, Some(83.7));
                        assert_eq!(dashboard.assignments_count, Some(3));
                        assert!(
                            dashboard
                                .institute
                                .iter()
                                .any(|f| f.label == "Institute" && f.value == "MITAOE (demo)")
                        );
                        assert!(!dashboard.class_timetable.is_empty());
                        assert!(core.demo_page::<Value>("dashboard", None, &[]).await.is_some_and(|p| p.is_ok()));
                        // Sign-in seeded the demo envelope under the
                        // stored current term: the watch row reads
                        // the same fictional widgets back.
                        let cached = core
                            .cached_dashboard("demo-dashboard".into())
                            .expect("seeded demo dashboard");
                        assert_eq!(cached.attendance_overall_percent, Some(83.7));
                        assert_eq!(cached.assignments_count, Some(3));
                        assert_eq!(cached.class_timetable.len(), dashboard.class_timetable.len());
                        assert_eq!(cached.exam_timetable.len(), dashboard.exam_timetable.len());
                        assert_eq!(cached.holidays.len(), dashboard.holidays.len());
                        assert_eq!(cached.notices.len(), dashboard.notices.len());
                        assert_eq!(cached.placement.len(), dashboard.placement.len());
                        assert_eq!(
                            cached.attendance_by_subject.len(),
                            dashboard.attendance_by_subject.len()
                        );
                        assert!(!cached.is_empty);
                        assert_eq!(cached.fetched_at_unix, dashboard.fetched_at_unix);
                        assert_eq!(
                            core.fetch_dashboard("demo-dashboard-fetch".into())
                                .await
                                .unwrap()
                                .class_timetable
                                .len(),
                            dashboard.class_timetable.len()
                        );
                    }
                    "exam_registration" => {
                        let registration: erp_proto::types::ExamRegistrationData =
                            serde_json::from_value(page.clone()).unwrap();
                        assert_eq!(registration.rows.len(), 4);
                        assert!(registration.rows.iter().all(|r| r.is_registered()));
                        // No payment field rides in `extra`: fees are
                        // read-only display data, never a pay step.
                        assert!(registration.rows.iter().all(|r| {
                            r.extra.iter().all(|f| {
                                !f.label.to_ascii_lowercase().contains("pay")
                                    && !f.value.to_ascii_lowercase().contains("pay")
                            })
                        }));
                        assert!(core.demo_page::<Value>("exam_registration", None, &[]).await.is_some_and(|p| p.is_ok()));
                        let cached = core
                            .cached_exam_registration("demo-exam-registration".into())
                            .expect("seeded demo exam registration");
                        assert_eq!(cached.rows.len(), registration.rows.len());
                        assert_eq!(cached.registered_count as usize, registration.rows.len());
                        assert_eq!(cached.session, registration.session);
                        assert_eq!(cached.semester, registration.semester);
                        assert_eq!(cached.fetched_at_unix, registration.fetched_at_unix);
                        assert_eq!(
                            core.fetch_exam_registration("demo-exam-registration-fetch".into())
                                .await
                                .unwrap()
                                .registered_count as usize,
                            registration.rows.len()
                        );
                    }
                    "admit_card" => {
                        let card: erp_proto::types::AdmitCardData =
                            serde_json::from_value(page.clone()).unwrap();
                        assert!(card.download_available);
                        assert!(!card.rows.is_empty());
                        // No seat number and no course code: the
                        // demo invents neither.
                        assert!(
                            card.rows
                                .iter()
                                .all(|r| r.seat_no.is_none() && r.course_code.is_none())
                        );
                        assert!(core.demo_page::<Value>("admit_card", None, &[]).await.is_some_and(|p| p.is_ok()));
                        let cached = core
                            .cached_admit_card("demo-admit-card".into())
                            .expect("seeded demo admit card");
                        assert_eq!(cached.rows.len(), card.rows.len());
                        assert!(cached.download_available);
                        assert!(cached.rows.iter().all(|r| r.seat_no.is_none()));
                        assert_eq!(cached.fetched_at_unix, card.fetched_at_unix);
                        assert_eq!(
                            core.fetch_admit_card("demo-admit-card-fetch".into())
                                .await
                                .unwrap()
                                .rows
                                .len(),
                            card.rows.len()
                        );
                    }
                    "student_detail" => {
                        let detail: erp_proto::types::StudentDetailData =
                            serde_json::from_value(page.clone()).unwrap();
                        assert!(!detail.sections.is_empty());
                        // Every identity value is stated fictional
                        // in the value itself.
                        assert!(detail.sections.iter().any(|section| {
                            section.get("Name") == Some("Demo Student (fictional)")
                        }));
                        assert!(core.demo_page::<Value>("student_detail", None, &[]).await.is_some_and(|p| p.is_ok()));
                        // Global page: seeded term-free, like profile.
                        let cached = core
                            .cached_student_detail("demo-student-detail".into())
                            .expect("seeded demo student detail");
                        assert_eq!(cached.sections.len(), detail.sections.len());
                        assert_eq!(cached.fetched_at_unix, detail.fetched_at_unix);
                        assert_eq!(
                            core.fetch_student_detail("demo-student-detail-fetch".into())
                                .await
                                .unwrap()
                                .sections
                                .len(),
                            detail.sections.len()
                        );
                    }
                    "course_registered" => {
                        let registered: erp_proto::types::CourseRegisteredData =
                            serde_json::from_value(page.clone()).unwrap();
                        assert_eq!(registered.courses.len(), 5);
                        assert!(!registered.registration_slip_available);
                        assert!(core.demo_page::<Value>("course_registered", None, &[]).await.is_some_and(|p| p.is_ok()));
                        let cached = core
                            .cached_course_registered("demo-course-registered".into())
                            .expect("seeded demo course registered");
                        assert_eq!(cached.courses.len(), registered.courses.len());
                        assert!(!cached.registration_slip_available);
                        assert_eq!(cached.session, registered.session);
                        assert_eq!(cached.semester, registered.semester);
                        assert_eq!(cached.fetched_at_unix, registered.fetched_at_unix);
                        assert_eq!(
                            core.fetch_course_registered("demo-course-registered-fetch".into())
                                .await
                                .unwrap()
                                .courses
                                .len(),
                            registered.courses.len()
                        );
                    }
                    "od_records" => {
                        let od: erp_proto::types::OdRecordsData =
                            serde_json::from_value(page.clone()).unwrap();
                        let ids: Vec<Option<&str>> =
                            od.records.iter().map(|r| r.id.as_deref()).collect();
                        assert_eq!(ids, [Some("od1"), Some("od2"), Some("od3"), Some("od4")]);
                        assert!(core.demo_page::<Value>("od_records", None, &[]).await.is_some_and(|p| p.is_ok()));
                        let cached = core
                            .cached_od_records("demo-od-records".into())
                            .expect("seeded demo od records");
                        assert_eq!(cached.records.len(), od.records.len());
                        assert_eq!(cached.fetched_at_unix, od.fetched_at_unix);
                        assert_eq!(
                            core.fetch_od_records("demo-od-records-fetch".into())
                                .await
                                .unwrap()
                                .records
                                .len(),
                            od.records.len()
                        );
                    }
                    "placement" => {
                        let placement: erp_proto::types::PlacementData =
                            serde_json::from_value(page.clone()).unwrap();
                        assert!(!placement.drives.is_empty());
                        assert!(
                            placement
                                .drives
                                .iter()
                                .all(|d| d.company.contains("fictional"))
                        );
                        assert!(core.demo_page::<Value>("placement", None, &[]).await.is_some_and(|p| p.is_ok()));
                        // Global page: seeded term-free, like notices.
                        let cached = core
                            .cached_placements("demo-placement".into())
                            .expect("seeded demo placement");
                        assert_eq!(cached.drives.len(), placement.drives.len());
                        assert_eq!(cached.fetched_at_unix, placement.fetched_at_unix);
                        assert_eq!(
                            core.fetch_placements("demo-placement-fetch".into())
                                .await
                                .unwrap()
                                .drives
                                .len(),
                            placement.drives.len()
                        );
                    }
                    "assignments" => {
                        let assignments: erp_proto::types::AssignmentsData =
                            serde_json::from_value(page.clone()).unwrap();
                        assert_eq!(assignments.count, Some(3));
                        assert!(core.demo_page::<Value>("assignments", None, &[]).await.is_some_and(|p| p.is_ok()));
                        let cached = core
                            .cached_assignments("demo-assignments".into())
                            .expect("seeded demo assignments");
                        assert_eq!(cached.count, Some(3));
                        assert_eq!(cached.fetched_at_unix, assignments.fetched_at_unix);
                        assert_eq!(
                            core.fetch_assignments("demo-assignments-fetch".into())
                                .await
                                .unwrap()
                                .count,
                            Some(3)
                        );
                    }
                    "feedback" => {
                        let feedback: erp_proto::types::FeedbackData =
                            serde_json::from_value(page.clone()).unwrap();
                        assert!((2..=3).contains(&feedback.rows.len()));
                        // The lifted status agrees with the printed
                        // Status field, row by row.
                        for row in &feedback.rows {
                            assert_eq!(row.status.as_deref(), row.get("Status"));
                        }
                        assert!(core.demo_page::<Value>("feedback", None, &[]).await.is_some_and(|p| p.is_ok()));
                        let cached = core
                            .cached_feedback("demo-feedback".into())
                            .expect("seeded demo feedback");
                        assert_eq!(cached.rows.len(), feedback.rows.len());
                        assert_eq!(cached.fetched_at_unix, feedback.fetched_at_unix);
                        assert_eq!(
                            core.fetch_feedback("demo-feedback-fetch".into())
                                .await
                                .unwrap()
                                .rows
                                .len(),
                            feedback.rows.len()
                        );
                    }
                    "grievance_history" => {
                        let grievance: erp_proto::types::GrievanceData =
                            serde_json::from_value(page.clone()).unwrap();
                        assert_eq!(grievance.history.len(), 1);
                        assert_eq!(grievance.history[0].status.as_deref(), Some("Resolved"));
                        assert_eq!(
                            grievance.history[0].status.as_deref(),
                            grievance.history[0].get("Status")
                        );
                        assert!(core.demo_page::<Value>("grievance_history", None, &[]).await.is_some_and(|p| p.is_ok()));
                        let cached = core
                            .cached_grievance_history("demo-grievance".into())
                            .expect("seeded demo grievance history");
                        assert_eq!(cached.history.len(), grievance.history.len());
                        assert_eq!(cached.fetched_at_unix, grievance.fetched_at_unix);
                        assert_eq!(
                            core.fetch_grievance_history("demo-grievance-fetch".into())
                                .await
                                .unwrap()
                                .history
                                .len(),
                            grievance.history.len()
                        );
                    }
                    "attendance_history" => {
                        let history: erp_proto::types::AttendanceHistoryData =
                            serde_json::from_value(page.clone()).unwrap();
                        // Keyed by its course_code argument, and the
                        // payload names that same course.
                        let (_, _, args) = parts(key);
                        assert_eq!(args, [("course_code", history.course_code.as_str())]);
                        assert!(!history.entries.is_empty());
                        assert!(
                            core.demo_page::<Value>(
                                "attendance_history",
                                None,
                                &[("course_code", history.course_code.as_str())],
                            )
                            .await
                            .is_some_and(|p| p.is_ok())
                        );
                        // Seeded under the stored term + course
                        // argument: the class-history read answers
                        // with the same entries and derived counts.
                        let cached = core
                            .cached_attendance_detail(
                                "demo-attendance-history".into(),
                                history.course_code.clone(),
                            )
                            .expect("seeded demo attendance history");
                        assert_eq!(cached.course_code, history.course_code);
                        assert_eq!(cached.entries.len(), history.entries.len());
                        assert_eq!(
                            cached.present_count + cached.absent_count,
                            u32::try_from(history.entries.len()).unwrap()
                        );
                        assert_eq!(cached.od_count, 0);
                        assert_eq!(cached.other_count, 0);
                        assert_eq!(cached.fetched_at_unix, history.fetched_at_unix);
                        assert_eq!(
                            core.fetch_attendance_detail(
                                "demo-attendance-history-fetch".into(),
                                history.course_code.clone(),
                            )
                            .await
                            .unwrap()
                            .entries
                            .len(),
                            history.entries.len()
                        );
                    }
                    name => panic!("{key}: no page {name}"),
                }
            };
        }
        pages!(SEMESTERS);
    }
    // Cross-page consistency of the seeded ERP payloads: one term
    // (the timetable's 2026-27 / Semester 3), one stamp, and every
    // copied widget/row agreeing with the page it copies — a demo
    // whose dashboard contradicts its attendance page teaches the
    // wrong thing on every screen.
    {
        use erp_proto::types::{
            AdmitCardData, AssignmentsData, AttendanceData, AttendanceHistoryData,
            AttendanceStatus, CourseRegisteredData, CourseType, DashboardData,
            ExamRegistrationData, ExamScheduleData, FeedbackData, GrievanceData, HolidaysData,
            NoticesData, OdRecordsData, PlacementData, StudentDetailData, TimetableData,
        };
        fn page<T: DeserializeOwned>(bundle: &Bundle, name: &str) -> T {
            serde_json::from_value(bundle.pages[name].clone())
                .unwrap_or_else(|error| panic!("{name} payload: {error}"))
        }
        // The disabled pages and the marks popup carry no demo
        // payload at all.
        for absent in [
            "internal_marks_detail",
            "marks_details",
            "hostel_fees",
            "disciplinary",
            "revaluation_details",
        ] {
            assert!(
                !bundle.pages.keys().any(|key| parts(key).0 == absent),
                "demo bundle must not seed {absent}"
            );
        }
        let timetable: TimetableData = page(&bundle, "timetable");
        assert_eq!(timetable.session.as_deref(), Some("2026-27"));
        assert_eq!(timetable.semester.as_deref(), Some("Semester 3"));
        let attendance: AttendanceData = page(&bundle, "attendance");
        assert_eq!(attendance.session, timetable.session);
        assert_eq!(attendance.semester, timetable.semester);
        assert_eq!(attendance.summary.percent, Some(83.7));
        assert!(attendance.summary_matches_courses());
        let dashboard: DashboardData = page(&bundle, "dashboard");
        let exams: ExamScheduleData = page(&bundle, "exam_schedule");
        let holidays: HolidaysData = page(&bundle, "holidays");
        let notices: NoticesData = page(&bundle, "notices");
        let placement: PlacementData = page(&bundle, "placement");
        let assignments: AssignmentsData = page(&bundle, "assignments");
        // Every seeded payload carries the one demo stamp.
        for stamp in [
            dashboard.fetched_at_unix,
            exams.fetched_at_unix,
            holidays.fetched_at_unix,
            notices.fetched_at_unix,
            placement.fetched_at_unix,
            assignments.fetched_at_unix,
            timetable.fetched_at_unix,
            attendance.fetched_at_unix,
        ] {
            assert_eq!(stamp, 1_797_811_200);
        }
        // Dashboard widgets are copies, not second inventions.
        assert_eq!(dashboard.class_timetable, timetable.slots);
        assert_eq!(dashboard.exam_timetable, exams.exams);
        assert_eq!(dashboard.holidays, holidays.holidays);
        assert_eq!(dashboard.notices, notices.notices);
        assert_eq!(dashboard.placement, placement.drives);
        assert_eq!(
            dashboard.attendance_overall_percent,
            attendance.summary.percent
        );
        assert_eq!(dashboard.assignments_count, assignments.count);
        assert_eq!(assignments.count, Some(3));
        assert_eq!(
            dashboard.attendance_by_subject.len(),
            attendance.courses.len()
        );
        for (row, course) in dashboard
            .attendance_by_subject
            .iter()
            .zip(&attendance.courses)
        {
            assert_eq!(row.subject, course.course_name);
            assert_eq!(row.lectures_present, course.classes_present);
            assert_eq!(row.lectures_total, course.classes_total);
            assert_eq!(row.percent, course.erp_percent);
        }
        // Exam registration: the four theory courses, all
        // REGISTERED, under the timetable's term.
        let registration: ExamRegistrationData = page(&bundle, "exam_registration");
        assert_eq!(registration.session, timetable.session);
        assert_eq!(registration.semester, timetable.semester);
        assert_eq!(registration.fetched_at_unix, 1_797_811_200);
        let theory: Vec<&str> = attendance
            .courses
            .iter()
            .filter(|c| c.course_type == CourseType::Theory)
            .map(|c| c.course_code.as_str())
            .collect();
        let registered: Vec<Option<&str>> = registration
            .rows
            .iter()
            .map(|r| r.course_code.as_deref())
            .collect();
        assert_eq!(registered.len(), theory.len());
        for code in &theory {
            assert!(registered.contains(&Some(code)), "{code} not registered");
        }
        // Course registered: the same five courses as attendance,
        // same term, no slip on offer.
        let course_registered: CourseRegisteredData = page(&bundle, "course_registered");
        assert_eq!(course_registered.session, timetable.session);
        assert_eq!(course_registered.semester, timetable.semester);
        assert!(!course_registered.registration_slip_available);
        assert_eq!(course_registered.fetched_at_unix, 1_797_811_200);
        for (registered, course) in course_registered.courses.iter().zip(&attendance.courses) {
            assert_eq!(registered.course_code, course.course_code);
            assert_eq!(registered.course_name, course.course_name);
            assert_eq!(registered.course_type.as_ref(), Some(&course.course_type));
            assert_eq!(registered.session, timetable.session);
            assert_eq!(registered.semester, timetable.semester);
        }
        // Admit card extras agree with the term; student detail is
        // the fictional identity; OD ids are the Kotlin demo's.
        let card: AdmitCardData = page(&bundle, "admit_card");
        assert_eq!(card.fetched_at_unix, 1_797_811_200);
        for row in &card.rows {
            for field in &row.extra {
                if field.label.eq_ignore_ascii_case("session") {
                    assert_eq!(Some(field.value.as_str()), timetable.session.as_deref());
                }
                if field.label.eq_ignore_ascii_case("semester") {
                    assert_eq!(Some(field.value.as_str()), timetable.semester.as_deref());
                }
            }
        }
        let detail: StudentDetailData = page(&bundle, "student_detail");
        assert_eq!(detail.fetched_at_unix, 1_797_811_200);
        assert!(
            detail
                .sections
                .iter()
                .any(|section| section.get("PRN") == Some(USERNAME))
        );
        let od: OdRecordsData = page(&bundle, "od_records");
        assert_eq!(od.fetched_at_unix, 1_797_811_200);
        assert_eq!(placement.fetched_at_unix, 1_797_811_200);
        let feedback: FeedbackData = page(&bundle, "feedback");
        assert_eq!(feedback.fetched_at_unix, 1_797_811_200);
        let grievance: GrievanceData = page(&bundle, "grievance_history");
        assert_eq!(grievance.fetched_at_unix, 1_797_811_200);
        // One full history per attendance course, counts matching
        // the attendance totals exactly (40/34/6, 38/30/8, 40/36/4,
        // 36/28/8, 12/11/1), entries in date order, labels agreeing
        // with statuses.
        let history_keys: Vec<&str> = bundle
            .pages
            .keys()
            .filter(|key| parts(key).0 == "attendance_history")
            .map(String::as_str)
            .collect();
        assert_eq!(history_keys.len(), attendance.courses.len());
        for course in &attendance.courses {
            let key = format!("attendance_history?course_code={}", course.course_code);
            let history: AttendanceHistoryData = page(&bundle, &key);
            assert_eq!(history.course_code, course.course_code);
            assert_eq!(
                history.course_name.as_deref(),
                Some(course.course_name.as_str())
            );
            assert_eq!(history.fetched_at_unix, 1_797_811_200);
            assert_eq!(
                history.entries.len(),
                usize::try_from(course.classes_total).unwrap(),
                "{} history length",
                course.course_code
            );
            let present = history
                .entries
                .iter()
                .filter(|e| e.status == AttendanceStatus::Present)
                .count();
            let absent = history
                .entries
                .iter()
                .filter(|e| e.status == AttendanceStatus::Absent)
                .count();
            assert_eq!(present, usize::try_from(course.classes_present).unwrap());
            assert_eq!(absent, usize::try_from(course.classes_absent).unwrap());
            assert!(
                history
                    .entries
                    .windows(2)
                    .all(|pair| pair[0].date <= pair[1].date),
                "{} history out of date order",
                course.course_code
            );
            for entry in &history.entries {
                assert_eq!(
                    entry.label.as_deref(),
                    Some(match entry.status {
                        AttendanceStatus::Present => "PRESENT",
                        AttendanceStatus::Absent => "ABSENT",
                        _ => panic!("demo history status must be Present/Absent"),
                    })
                );
                assert_eq!(
                    entry.session_type.as_deref(),
                    Some(course.course_type.label())
                );
            }
        }
    }
    // The app's own readers, end to end: fresh demo lands with a semester
    // picked, and the first screens read non-empty data offline.
    let semesters = core.fetch_semesters("demo-semesters".into()).await.unwrap();
    assert!(!semesters.items.is_empty());
    assert_eq!(
        semesters.selected.as_deref(),
        Some(semesters.items[0].id.as_str())
    );
    let attendance = core
        .fetch_attendance("demo-attendance".into())
        .await
        .unwrap();
    assert!(!attendance.courses.is_empty());
    let timetable = core.fetch_timetable("demo-timetable".into()).await.unwrap();
    assert!(!timetable.slots.is_empty());
    let marks = core.fetch_marks("demo-marks".into()).await.unwrap();
    assert!(!marks.courses.is_empty());
    let results = core.fetch_results("demo-results".into()).await.unwrap();
    assert!(!results.summaries.is_empty() && results.is_published);
    let profile = core.fetch_profile("demo-profile".into()).await.unwrap();
    assert!(!profile.name.is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn demo_preview_stays_in_ram_and_preserves_saved_account() {
    let fs = Arc::new(crate::store::fs::InMemoryFs::new());
    let clock = Arc::new(crate::runtime::ManualClock::at(1_750_000_000_000));
    let runtime = Arc::new(crate::runtime::Runtime::simulated(clock));
    let fs_dyn: Arc<dyn crate::store::fs::FileSystem> = fs;
    let shared = crate::Shared::for_sim(fs_dyn.clone(), runtime.clone());
    let data = std::path::PathBuf::from("/sim/data");
    let cache = std::path::PathBuf::from("/sim/cache");
    let core = Core::open_with_fs_and_runtime(
        data.clone(),
        cache.clone(),
        fs_dyn.clone(),
        runtime.clone(),
        shared,
    )
    .unwrap();

    // Save a real student account on disk.
    let real = Account {
        username: "22BCE0001".into(),
        password: mmate_domain::foundations::secret::SecretString::from("secret-pw".to_owned()),
        registration_number: Some("22BCE0001".into()),
    };
    let session = crate::Session::new(real, &core.shared).unwrap();
    let slot = core.install(session);
    futures_lite::future::block_on(async {
        let guard = slot.read().await;
        core.save(&slot, &guard);
    });
    let account_path = data.join(crate::ACCOUNT);
    let account_before = fs_dyn.read_bytes(&account_path).unwrap();

    // Enter temporary demo preview with `follow_account` active: zero writes to disk,
    // serves demo pages from RAM, and lands straight in Ready (never races onto PickingSemester).
    core.clone().follow_account("follow".into());
    runtime.step_all();
    futures_lite::future::block_on(core.open_demo_preview("f", EMBEDDED_DEMO.as_bytes().to_vec()))
        .unwrap();
    runtime.step_all();
    assert!(core.is_demo_preview());
    assert_eq!(
        core.current_phase(),
        AppPhase::Ready {
            user: USERNAME.into(),
        }
    );
    assert_eq!(core.signed_in_user("f".into()).as_deref(), Some(USERNAME));
    assert_eq!(
        core.saved_account("f".into())
            .as_ref()
            .map(|a| a.username.as_str()),
        Some(USERNAME)
    );
    assert_eq!(core.saved_password("f".into()), None);
    assert_eq!(
        core.account_status(),
        mmate_domain::account::AccountStatus::SignedIn {
            username: USERNAME.into(),
            standing: mmate_domain::account::Standing::Demo,
        }
    );
    // Semesters were pre-loaded & selected purely in RAM.
    assert!(core.cached_semesters("f".into()).is_some());
    assert!(!fs_dyn.exists(&data.join(FILE)));
    assert!(!fs_dyn.exists(&data.join(crate::SEMESTERS)));
    assert!(!fs_dyn.exists(&data.join(crate::SELECTED)));
    assert_eq!(fs_dyn.read_bytes(&account_path).unwrap(), account_before);

    // Signing out of preview restores the real saved account without touching disk credentials.
    futures_lite::future::block_on(core.sign_out("f".into(), false));
    runtime.step_all();
    assert!(!core.is_demo_preview());
    assert_eq!(
        core.signed_in_user("f".into()).as_deref(),
        Some("22BCE0001")
    );
    assert_eq!(fs_dyn.read_bytes(&account_path).unwrap(), account_before);

    // Reopening a fresh Core after preview also restores the real student cleanly.
    drop(core);
    let clock2 = Arc::new(crate::runtime::ManualClock::at(1_750_000_000_000));
    let runtime2 = Arc::new(crate::runtime::Runtime::simulated(clock2));
    let shared2 = crate::Shared::for_sim(fs_dyn.clone(), runtime2.clone());
    let reopened = Core::open_with_fs_and_runtime(data, cache, fs_dyn, runtime2, shared2).unwrap();
    assert_eq!(
        reopened.signed_in_user("f".into()).as_deref(),
        Some("22BCE0001")
    );
}

#[test]
fn open_demo_preview_rejects_future_schema_and_populates_ram_from_raw_bundle() {
    let fs = Arc::new(crate::store::fs::InMemoryFs::new());
    let clock = Arc::new(crate::runtime::ManualClock::at(1_750_000_000_000));
    let runtime = Arc::new(crate::runtime::Runtime::simulated(clock));
    let fs_dyn: Arc<dyn crate::store::fs::FileSystem> = fs;
    let shared = crate::Shared::for_sim(fs_dyn.clone(), runtime.clone());
    let data = std::path::PathBuf::from("/sim/data");
    let cache = std::path::PathBuf::from("/sim/cache");
    let core = Core::open_with_fs_and_runtime(data.clone(), cache, fs_dyn.clone(), runtime, shared)
        .unwrap();

    let future_schema = format!(
        r#"{{"schema":{},"pages":{{"semesters":{{"semesters":[{{"id":"AP1","name":"Fall 2026"}}],"update_time":1}}}}}}"#,
        SCHEMA + 1
    );
    let err =
        futures_lite::future::block_on(core.open_demo_preview("f", future_schema.into_bytes()))
            .unwrap_err();
    assert_eq!(
        err,
        CoreError::Other {
            reason: "Update MITAOE Mate to use the demo account.".into(),
        }
    );
    assert!(!core.is_demo_preview());
    assert!(!fs_dyn.exists(&data.join(FILE)));
    assert!(!fs_dyn.exists(&data.join(crate::SEMESTERS)));
    assert!(!fs_dyn.exists(&data.join(crate::SELECTED)));

    let valid = format!(
        r#"{{"schema":{SCHEMA},"pages":{{
            "semesters":{{"semesters":[{{"id":"AP1","name":"Fall 2026"}},{{"id":"AP2","name":"Winter 2027"}}],"update_time":42}}
        }}}}"#
    );
    futures_lite::future::block_on(core.open_demo_preview("f", valid.into_bytes())).unwrap();
    assert!(core.is_demo_preview());

    let semesters_bytes = core
        .demo_preview_read(crate::SEMESTERS)
        .flatten()
        .expect("SEMESTERS pre-populated in RAM");
    let semesters: page_client::types::SemesterData =
        serde_json::from_slice(&semesters_bytes).unwrap();
    assert_eq!(semesters.semesters.len(), 2);
    assert_eq!(semesters.semesters[0].id, "AP1");

    let selected_bytes = core
        .demo_preview_read(crate::SELECTED)
        .flatten()
        .expect("SELECTED pre-populated in RAM");
    let selected: String = serde_json::from_slice(&selected_bytes).unwrap();
    assert_eq!(selected, "AP1");

    let cached = core.cached_semesters("f".into()).unwrap();
    assert_eq!(cached.items.len(), 2);
    assert!(!fs_dyn.exists(&data.join(FILE)));
    assert!(!fs_dyn.exists(&data.join(crate::SEMESTERS)));
    assert!(!fs_dyn.exists(&data.join(crate::SELECTED)));
}

#[test]
fn demo_rejects_malformed_or_missing_required_bundle_fields() {
    let fs = Arc::new(crate::store::fs::InMemoryFs::new());
    let clock = Arc::new(crate::runtime::ManualClock::at(1_750_000_000_000));
    let runtime = Arc::new(crate::runtime::Runtime::simulated(clock));
    let fs_dyn: Arc<dyn crate::store::fs::FileSystem> = fs;
    let shared = crate::Shared::for_sim(fs_dyn.clone(), runtime.clone());
    let core =
        Core::open_with_fs_and_runtime("/sim/data", "/sim/cache", fs_dyn, runtime, shared).unwrap();
    let account = Account {
        username: USERNAME.into(),
        password: mmate_domain::foundations::secret::SecretString::from(PASSWORD.to_owned()),
        registration_number: Some(USERNAME.into()),
    };

    for bad in [
        "{}",
        r#"{"schema":1}"#,
        r#"{"pages":{}}"#,
        // The old empty bundle: parses, but signs in onto an empty picker.
        r#"{"schema":1,"pages":{}}"#,
        r#"{"schema":1,"pages":{"semesters":{"semesters":[],"update_time":1}}}"#,
        // Schema 0 is not a readable bundle (demo_page's disk filter is 1..=SCHEMA),
        // even with a valid semesters page.
        r#"{"schema":0,"pages":{"semesters":{"semesters":[{"id":"AP1","name":"Fall 2026"}],"update_time":1}}}"#,
        // Semester ids that pick no resolvable page folder, or twice.
        r#"{"schema":1,"pages":{"semesters":{"semesters":[{"id":"","name":"Fall"}],"update_time":1}}}"#,
        r#"{"schema":1,"pages":{"semesters":{"semesters":[{"id":"../outside","name":"Fall"}],"update_time":1}}}"#,
        r#"{"schema":1,"pages":{"semesters":{"semesters":[{"id":"AP1","name":"Fall"},{"id":"AP1","name":"Again"}],"update_time":1}}}"#,
        r#"{"error":"bad"}"#,
        "not json",
    ] {
        assert!(
            futures_lite::future::block_on(core.open_demo_preview("f", bad.as_bytes().to_vec()))
                .is_err(),
            "open_demo_preview should reject {bad}"
        );
        assert!(
            futures_lite::future::block_on(
                core.open_demo(account.clone(), bad.as_bytes().to_vec())
            )
            .is_err(),
            "open_demo should reject {bad}"
        );
    }
}

#[test]
fn keys_encode_delimiters_so_arguments_cannot_collide() {
    assert_ne!(
        key(
            "full_attendance",
            Some("AP1"),
            &[("course_id", "C1&type=TH")]
        ),
        key(
            "full_attendance",
            Some("AP1"),
            &[("course_id", "C1"), ("type", "TH")]
        )
    );
    assert_ne!(
        key("grades", Some("AP1?x=1"), &[]),
        key("grades", Some("AP1"), &[("x", "1")])
    );
    // Ordinary bundle keys are unchanged.
    assert_eq!(
        key("day_page", None, &[("date", "01-Jul-2026")]),
        "day_page?date=01-Jul-2026"
    );
}

#[tokio::test]
async fn demo_page_falls_back_to_embedded_bundle_when_disk_bundle_is_unusable() {
    for (name, disk) in [
        ("missing", None),
        ("corrupt", Some("not json")),
        ("future", Some(r#"{"schema":99,"pages":{}}"#)),
    ] {
        let dir =
            std::env::temp_dir().join(format!("mmate-core-demo-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        if let Some(disk) = disk {
            fs::write(dir.join(FILE), disk).unwrap();
        }
        let account = Account {
            username: USERNAME.into(),
            password: mmate_domain::foundations::secret::SecretString::from(PASSWORD.to_owned()),
            registration_number: None,
        };
        let core = Core::for_test(&dir);
        let session = crate::Session::new(account, &core.shared).unwrap();
        core.install(session);
        let page = core.demo_page::<Value>("profile", None, &[]).await;
        assert!(
            page.is_some_and(|page| page.is_ok()),
            "{name}: embedded bundle should serve the profile page"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}

#[test]
fn record_demo_never_overwrites_a_corrupt_recording() {
    let dir = std::env::temp_dir().join(format!("mmate-core-demo-record-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(RECORD), "not json").unwrap();
    let core = Core::for_test_on(&dir, crate::Shared::default().debuggable_for_test());
    core.record_demo("profile", None, &[], &serde_json::json!({"name": "x"}));
    assert_eq!(fs::read_to_string(dir.join(RECORD)).unwrap(), "not json");
    // A newer app's recording is not stamped back to this schema and rewritten.
    let future = format!(r#"{{"schema":{},"pages":{{}}}}"#, SCHEMA + 1);
    fs::write(dir.join(RECORD), &future).unwrap();
    core.record_demo("profile", None, &[], &serde_json::json!({"name": "x"}));
    assert_eq!(fs::read_to_string(dir.join(RECORD)).unwrap(), future);
    // An empty file is how a recording starts.
    fs::write(dir.join(RECORD), "").unwrap();
    core.record_demo("profile", None, &[], &serde_json::json!({"name": "x"}));
    assert!(
        fs::read_to_string(dir.join(RECORD))
            .unwrap()
            .contains("profile")
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn demo_identity_is_case_insensitive_like_the_kotlin_gates() {
    // A restored saved account is not normalised to upper case or trimmed;
    // the Kotlin boot/shell gates pass `demo2026` and padded spellings, so
    // Rust must treat them as demo too, not as a real account on the
    // fetch/re-login path.
    assert!(is_username(USERNAME));
    assert!(is_username("demo2026"));
    assert!(is_username("Demo2026"));
    assert!(is_username(" DEMO2026"));
    assert!(is_username("DEMO2026 "));
    assert!(is_username(" demo2026 "));
    assert!(!is_username("DEMO2027"));
    assert!(!is_username(" DEMO2027 "));
    assert!(!is_username(""));
    assert!(!is_username("   "));
}

#[test]
fn exiting_preview_drives_the_phase_off_the_demo_at_once() {
    // No follow task running: exit must not leave the shell in
    // `Ready { DEMO }` after the saved account (here: none) is restored.
    let fs = Arc::new(crate::store::fs::InMemoryFs::new());
    let clock = Arc::new(crate::runtime::ManualClock::at(1_750_000_000_000));
    let runtime = Arc::new(crate::runtime::Runtime::simulated(clock));
    let fs_dyn: Arc<dyn crate::store::fs::FileSystem> = fs;
    let shared = crate::Shared::for_sim(fs_dyn.clone(), runtime.clone());
    let core =
        Core::open_with_fs_and_runtime("/sim/data", "/sim/cache", fs_dyn, runtime, shared).unwrap();
    futures_lite::future::block_on(core.open_demo_preview("f", BUNDLE.as_bytes().to_vec()))
        .unwrap();
    assert_eq!(
        core.current_phase(),
        AppPhase::Ready {
            user: USERNAME.into()
        }
    );
    futures_lite::future::block_on(core.sign_out("f".into(), false));
    assert!(!core.is_demo_preview());
    assert_eq!(core.current_phase(), AppPhase::SignedOut);
}

#[test]
fn persistent_demo_sign_in_reads_back_the_pick_it_saved() {
    // The follow task admitted the demo before `open_demo`'s writes landed
    // and left the phase on the picker; the saved pick must move it on
    // instead of sitting under a picker nobody re-reads.
    let dir = std::env::temp_dir().join(format!("mmate-core-demo-pick-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let core = Core::for_test(&dir);
    core.step_phase(SessionEvent::Account {
        user: Some(USERNAME.into()),
    });
    core.step_phase(SessionEvent::AccountRead {
        picked: false,
        pickable: true,
        setup: Setup::Done,
    });
    assert!(matches!(
        core.current_phase(),
        AppPhase::PickingSemester { .. }
    ));
    let account = Account {
        username: USERNAME.into(),
        password: mmate_domain::foundations::secret::SecretString::from(PASSWORD.to_owned()),
        registration_number: Some(USERNAME.into()),
    };
    futures_lite::future::block_on(core.open_demo(account, BUNDLE.as_bytes().to_vec())).unwrap();
    assert_eq!(
        core.current_phase(),
        AppPhase::Ready {
            user: USERNAME.into()
        }
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn persistent_demo_inbox_is_seeded_clean_and_preview_reads_empty() {
    // The demo inbox is the clean sweep-fed type, seeded from the
    // bundle (its notices as new, its printed summary percent)
    // into the demo namespace only. The RAM preview has no
    // namespace, so it reads empty and the real count never leaks.
    let dir = std::env::temp_dir().join(format!("mmate-core-demo-inbox-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let core = Core::for_test(&dir);
    let account = Account {
        username: USERNAME.into(),
        password: PASSWORD.into(),
        registration_number: Some(USERNAME.into()),
    };
    futures_lite::future::block_on(core.open_demo(account, BUNDLE.as_bytes().to_vec())).unwrap();
    let changes = core.changes("f".into());
    assert_eq!(changes.len(), 4, "{changes:?}");
    assert_eq!(core.unseen_changes("f".into()), 4);
    assert!(
        changes
            .iter()
            .any(|c| c.kind() == mmate_domain::erp_pages::ErpInboxKind::Attendance)
    );
    assert!(
        changes
            .iter()
            .any(|c| c.kind() == mmate_domain::erp_pages::ErpInboxKind::Notices)
    );
    // Sample data never posts notifications.
    assert!(core.changes_to_notify("f".into()).changes.is_empty());
    let _ = fs::remove_dir_all(&dir);

    let dir = std::env::temp_dir().join(format!(
        "mmate-core-demo-inbox-preview-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let core = Core::for_test(&dir);
    futures_lite::future::block_on(core.open_demo_preview("f", BUNDLE.as_bytes().to_vec()))
        .unwrap();
    assert!(core.changes("f".into()).is_empty());
    assert_eq!(core.unseen_changes("f".into()), 0);
    let _ = fs::remove_dir_all(&dir);
}

#[tokio::test]
#[allow(
    clippy::await_holding_lock,
    reason = "the held write guard is what parks demo_page"
)]
async fn demo_page_refuses_a_slot_replaced_while_it_was_reading() {
    // The demo session ends (preview exit / sign-out) while `demo_page`
    // waits on the slot read: the old slot still says demo, and serving
    // the page would let the caller cache fictional data under the
    // restored student's pages.
    let dir = std::env::temp_dir().join(format!("mmate-core-demo-stale-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let core = Arc::new(Core::for_test(&dir));
    let account = Account {
        username: USERNAME.into(),
        password: PASSWORD.into(),
        registration_number: None,
    };
    let session = crate::Session::new(account, &core.shared).unwrap();
    core.install(session);
    let slot = core.current().unwrap();
    let guard = slot.write().await;
    let task = {
        let core = core.clone();
        tokio::spawn(async move { core.demo_page::<Value>("profile", None, &[]).await })
    };
    // Let the task reach the slot read and park on the write guard.
    for _ in 0..3 {
        tokio::task::yield_now().await;
    }
    core.uninstall();
    drop(guard);
    assert_eq!(task.await.unwrap(), Some(Err(CoreError::NotSignedIn)));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn persistent_demo_sign_in_refuses_inside_a_preview() {
    // Installing the persistent demo over a live preview would leave the
    // RAM overlay serving under a saved account; exit must come first.
    let dir = std::env::temp_dir().join(format!(
        "mmate-core-demo-preview-signin-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let core = Core::for_test(&dir);
    futures_lite::future::block_on(core.open_demo_preview("f", BUNDLE.as_bytes().to_vec()))
        .unwrap();
    let account = Account {
        username: USERNAME.into(),
        password: PASSWORD.into(),
        registration_number: Some(USERNAME.into()),
    };
    assert!(
        futures_lite::future::block_on(core.open_demo(account, BUNDLE.as_bytes().to_vec()))
            .is_err()
    );
    assert!(core.is_demo_preview());
    assert!(
        !dir.join(FILE).exists(),
        "persistent bundle written in preview"
    );
    let _ = fs::remove_dir_all(&dir);
}

/// Signs the persistent demo in on the embedded bundle with `mutate`
/// applied to its pages, in a fresh folder named by `tag`.
fn open_mutated_demo(tag: &str, mutate: impl FnOnce(&mut Bundle)) -> (Core, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("mmate-core-demo-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let mut bundle: Bundle = serde_json::from_str(BUNDLE).unwrap();
    mutate(&mut bundle);
    let bytes = serde_json::to_vec(&bundle).unwrap();
    let core = Core::for_test(&dir);
    let account = Account {
        username: USERNAME.into(),
        password: PASSWORD.into(),
        registration_number: Some(USERNAME.into()),
    };
    futures_lite::future::block_on(core.open_demo(account, bytes)).unwrap();
    (core, dir)
}

#[test]
fn demo_seeding_is_termless_when_timetable_labels_are_missing() {
    // No-gate rule: MITAOE has no VITAP semester system, so a
    // timetable payload without session/semester labels must not
    // skip every term-scoped envelope. They file termless
    // (`Query::NONE`, the `~current` cache path) in the demo
    // namespace, no current term is invented, and the attendance
    // payload's own (now unmatched) labels ride verbatim.
    let (core, dir) = open_mutated_demo("termless", |bundle| {
        let timetable = bundle.pages.get_mut(TIMETABLE.name).unwrap();
        timetable["session"] = Value::Null;
        timetable["semester"] = Value::Null;
    });
    assert_eq!(core.erp_current_term(), None, "no term invented/stored");
    let timetable = core
        .erp_cache_read(CacheNamespace::Demo, &TIMETABLE, &Query::NONE)
        .unwrap()
        .expect("termless demo timetable seeded");
    assert!(!timetable.payload.slots.is_empty());
    assert_eq!(timetable.payload.session, None);
    assert_eq!(timetable.payload.semester, None);
    let attendance = core
        .erp_cache_read(CacheNamespace::Demo, &ATTENDANCE, &Query::NONE)
        .unwrap()
        .expect("termless demo attendance seeded despite unmatched labels");
    assert_eq!(attendance.payload.session.as_deref(), Some("2026-27"));
    assert_eq!(attendance.payload.semester.as_deref(), Some("Semester 3"));
    // Per-course histories file termless too, under their course arg.
    let history_query = Query {
        term: None,
        args: &[("course_code", "23CS301")],
        discovered_href: None,
    };
    assert!(
        core.erp_cache_read(CacheNamespace::Demo, &ATTENDANCE_HISTORY, &history_query)
            .unwrap()
            .is_some(),
        "termless demo attendance history seeded"
    );
    // Still the labelled demo namespace only: the real namespace
    // is refused while the demo account is signed in.
    assert!(
        core.erp_cache_read(CacheNamespace::Real, &ATTENDANCE, &Query::NONE)
            .is_err(),
        "demo seeding must never land in the real namespace"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn demo_seeding_label_mismatch_does_not_block_attendance_or_timetable() {
    // A payload whose labels disagree with the timetable's filing
    // term still seeds (under that term, labels verbatim inside
    // the envelope) instead of being skipped.
    let (core, dir) = open_mutated_demo("mismatch", |bundle| {
        let attendance = bundle.pages.get_mut(ATTENDANCE.name).unwrap();
        attendance["session"] = Value::String("OTHER SESSION".into());
        attendance["semester"] = Value::String("Semester 9".into());
    });
    let term = TermKey::new("2026-27", "Semester 3").unwrap();
    assert_eq!(core.erp_current_term(), Some(term.clone()));
    let query = Query::for_term(&term);
    let timetable = core
        .erp_cache_read(CacheNamespace::Demo, &TIMETABLE, &query)
        .unwrap()
        .expect("demo timetable seeded");
    assert!(!timetable.payload.slots.is_empty());
    let attendance = core
        .erp_cache_read(CacheNamespace::Demo, &ATTENDANCE, &query)
        .unwrap()
        .expect("mismatched demo attendance seeded, not skipped");
    assert_eq!(attendance.payload.session.as_deref(), Some("OTHER SESSION"));
    assert_eq!(attendance.payload.semester.as_deref(), Some("Semester 9"));
    let _ = fs::remove_dir_all(&dir);
}
