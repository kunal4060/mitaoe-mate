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
        // `full_attendance` page either.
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
                    name => panic!("{key}: no page {name}"),
                }
            };
        }
        pages!(SEMESTERS, MENTOR);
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
    // A restored saved account is not normalised to upper case; the Kotlin
    // boot/shell gates pass `demo2026`, so Rust must treat it as demo too,
    // not as a real account on the fetch/re-login path.
    assert!(is_username(USERNAME));
    assert!(is_username("demo2026"));
    assert!(is_username("Demo2026"));
    assert!(!is_username("DEMO2027"));
    assert!(!is_username(" DEMO2026"));
    assert!(!is_username(""));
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
