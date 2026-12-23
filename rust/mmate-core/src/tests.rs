use std::collections::HashMap;

use page_client::types::AttendanceData;
use serde_json::Value;

use super::*;

use crate::remote::{consent, edge, forwarding, route};

/// The cache folder of every test that opens a real [`Core::new`]. The log pipeline is
/// process-wide ([`obs::obs_init`]): the first core's cache folder gets the one log file, so
/// these tests share it, and never remove it. Asking for it also primes the pipeline at
/// that folder, so a test that opens a real core on its own cache folder (and deletes it
/// afterwards) cannot steal the one log file first: it calls [`prime_shared_log`] instead.
pub(crate) fn shared_cache() -> String {
    let dir = std::env::temp_dir().join(format!("mmate-core-cache-{}", std::process::id()));
    let dir: String = dir.to_string_lossy().into();
    obs::obs_init(dir.clone());
    dir
}

/// Points the process-wide log at [`shared_cache`] before a test opens a real core on a
/// cache folder of its own; see [`shared_cache`].
pub(crate) fn prime_shared_log() {
    drop(shared_cache());
}

#[tokio::test]
async fn calls_log_ms_and_outcome_without_secrets() {
    let dir = std::env::temp_dir().join(format!("mmate-core-obs-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let account = r#"{"username":"STUDENT","password":"pw-secret-1"}"#;
    fs::write(dir.join(ACCOUNT), account).unwrap();
    let session = r#"{"username":"STUDENT","saved_at_epoch_ms":0,"cookies":"JSESSIONID=cookie-secret","registration_number":"22BCE0001"}"#;
    fs::write(dir.join(SESSION), session).unwrap();
    fs::create_dir_all(dir.join(PAGES).join("AP1")).unwrap();
    fs::write(dir.join(SELECTED), r#""AP1""#).unwrap();
    let dir_s = dir.to_string_lossy().into();
    // Capture this thread's log lines instead of reading the shared `app.jsonl` back:
    // parallel tests append to that file (over 1 MiB a run, so it rolls to `.1` mid-run
    // and can carry this test's lines away), reuse flow IDs, and use the
    // same fixture secrets, so reading it races all three. The cache stays the shared
    // one, so the process-wide pipeline still primes there for the other tests.
    let ((), log) = obs::with_captured_log_lines(async {
        let core = Core::open("f-new".into(), dir_s, shared_cache(), Shared::default()).unwrap();

        // Both fail before any network call.
        let signed_in = core
            .sign_in("f-sign".into(), " ".into(), "hunter2-secret".into())
            .await;
        assert_eq!(signed_in, Err(CoreError::InvalidCredentials));
        core.sign_out_here("f-out");
        assert_eq!(core.signed_in_user("f-user".into()), None);
        // Signing out forgets the semester pick and every cached page.
        assert!(!dir.join(PAGES).exists() && !dir.join(SELECTED).exists());
        log_event(
            "info".into(),
            "ui.test".into(),
            Some("f-ui".into()),
            "shown".into(),
            HashMap::from([("count".into(), "3".into())]),
        );
    })
    .await;

    let log = log.join("\n");
    for secret in ["hunter2-secret", "493817", "pw-secret-1", "cookie-secret"] {
        assert!(!log.contains(secret), "{secret} logged");
    }
    let lines: Vec<Value> = log
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let line = |flow: &str| lines.iter().rfind(|line| line["flow"] == flow).unwrap();
    assert_eq!(line("f-new")["outcome"], "ok");
    // page-client's `log` lines carry the flow and the registration number (not the username).
    let restore = lines
        .iter()
        .find(|line| line["src"] == "rust.auth" && line["flow"] == "f-new")
        .unwrap();
    assert_eq!(
        (&restore["flow"], &restore["regno"]),
        (&"f-new".into(), &"22BCE0001".into())
    );
    assert_eq!(line("f-sign")["src"], "core.sign_in");
    assert_eq!(line("f-sign")["outcome"], "InvalidCredentials");
    // The close line's error is the slug, never the display text.
    assert_eq!(line("f-sign")["error"], "invalid_credentials");
    assert_eq!(line("f-ui")["count"], "3");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn logged_error_is_the_slug_never_the_reason() {
    // A reason carrying a credential/URL/OTP logs as its class only.
    let error = CoreError::Other {
        reason: "ERP pages disagree on the current semester; cookie=secret otp=482913".into(),
    };
    assert_eq!(logged_error(&error), "term_conflict");
    let error = CoreError::ErpUnavailable {
        reason: "https://erp.example/?token=secret".into(),
    };
    assert_eq!(logged_error(&error), "erp_unavailable");
}

#[test]
fn pages_follow_the_selected_semester() {
    let dir = std::env::temp_dir().join(format!("mmate-core-sem-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let list = r#"{"semesters":[{"id":"AP2026","name":"Fall 2026"},{"id":"AP2025","name":"Winter 2025"}],"update_time":7}"#;
    fs::write(dir.join(SEMESTERS), list).unwrap();
    for (id, code) in [("AP2026", "NEW1001"), ("AP2025", "OLD1001")] {
        fs::create_dir_all(dir.join(PAGES).join(id)).unwrap();
        let page = format!(
            r#"{{"records":[{{"serial":"1","category":"","course_name":"{code} - Course - Embedded Theory","course_code":"{code}","course_type":"ETH","faculty_detail":"","classes_attended":"3","total_classes":"4","attendance_percentage":"75","attendence_fat_cat":"","debar_status":"","course_id":"x"}}],"semester_id":"{id}","update_time":1}}"#
        );
        fs::write(dir.join(PAGES).join(id).join(ATTENDANCE), page).unwrap();
    }
    // Not Core::new: logging is process-wide and the other test reads its own log file.
    let core = Core::for_test(&dir);

    // Nothing picked: no page, no guess; the picker comes first.
    let semesters = core.cached_semesters("f".into()).unwrap();
    assert_eq!(semesters.selected, None);
    assert_eq!(semesters.items.len(), 2);
    assert!(core.cached_attendance("f".into()).is_none());

    // Attendance rides the bridge envelope under the stored
    // current term: legacy per-semester files are never served,
    // whatever the pick.
    core.select_semester("f".into(), "AP2026".into()).unwrap();
    assert!(core.cached_attendance("f".into()).is_none());
    core.select_semester("f".into(), "AP2025".into()).unwrap();
    assert_eq!(
        core.cached_semesters("f".into())
            .unwrap()
            .selected
            .as_deref(),
        Some("AP2025")
    );
    assert!(core.cached_attendance("f".into()).is_none());

    // Unknown ids are refused and keep the pick.
    assert!(core.select_semester("f".into(), "NOPE".into()).is_err());
    assert_eq!(
        core.cached_semesters("f".into())
            .unwrap()
            .selected
            .as_deref(),
        Some("AP2025")
    );

    let _ = fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn pages_wait_for_a_picked_semester() {
    let dir = std::env::temp_dir().join(format!("mmate-core-need-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let list = r#"{"semesters":[{"id":"AP2026","name":"Fall Semester 2026-27"}],"update_time":7}"#;
    fs::write(dir.join(SEMESTERS), list).unwrap();
    let account = Account {
        username: "STUDENT".into(),
        password: "pw".into(),
        registration_number: None,
    };
    let core = Core::for_test(&dir);
    let session = Session::new(account, &core.shared).unwrap();
    core.install(session);
    // Attendance fetch refuses for the dead ERP session (no live
    // client in this core): no ERP request, no legacy page,
    // picked semester or not.
    for selected in [None, Some(r#""AP2019""#), Some(r#""AP2026""#)] {
        if let Some(selected) = selected {
            fs::write(dir.join(SELECTED), selected).unwrap();
        }
        let err = core.fetch_attendance("f".into()).await.unwrap_err();
        assert!(
            matches!(&err, CoreError::Other { reason } if reason.contains("sign-in expired")),
            "{err:?}"
        );
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn attendance_detail_reads_the_course_history() {
    // No bridge history record yet: the legacy history cache is
    // never served, whatever files sit on disk.
    let dir = std::env::temp_dir().join(format!("mmate-core-detail-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let pages = dir.join(PAGES).join("AP2025262");
    fs::create_dir_all(pages.join(ATTENDANCE_DETAIL)).unwrap();
    fs::write(
        dir.join(SEMESTERS),
        r#"{"semesters":[{"id":"AP2025262","name":"Fall Semester 2025-26"}],"update_time":7}"#,
    )
    .unwrap();
    fs::write(dir.join(SELECTED), r#""AP2025262""#).unwrap();
    fs::write(
        pages.join(ATTENDANCE_DETAIL).join("SWE1002.lab.json"),
        r#"{"records":[{"serial":"1","date":"19-11-2025","slot":"L10+L11","day_time":"WED / 11:00-12:40","status":"Present","remark":""}],"semester_id":"AP2025262","update_time":9,"course_id":"AM_SWE1002_00200","course_type":"ELA"}"#,
    )
    .unwrap();
    let core = Core::for_test(&dir);
    for key in ["SWE1002.lab", "SWE1002.theory", "../attendance"] {
        assert_eq!(core.cached_attendance_detail("f".into(), key.into()), None);
    }
    assert!(core.mismatched_attendance_details("f".into()).is_empty());
    assert!(core.stale_attendance_details("f".into(), 0, 0).is_empty());
    assert!(core.attendance_outlook("f".into()).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_cached_calendar_never_serves_the_legacy_page_cache() {
    // The calendar swapped to the light clean model (holidays + exam
    // sittings from their bridge envelopes): a legacy academic-
    // calendar file on disk — instructional days and all — is never
    // served in its place, whatever semester it names.
    let dir = std::env::temp_dir().join(format!("mmate-core-cal-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join(PAGES).join("AP1")).unwrap();
    fs::write(
        dir.join(SEMESTERS),
        r#"{"semesters":[{"id":"AP1","name":"Fall Semester 2026-27"}],"update_time":1}"#,
    )
    .unwrap();
    fs::write(dir.join(SELECTED), r#""AP1""#).unwrap();
    let calendar = r#"{"entries":[{"date":"2026-11-06","kind":"Instructional Day","group":"General (Semester)","note":"WorkingDay"},{"date":"2026-11-07","kind":"Holiday","group":"General (Semester)","note":"Deepavali"}],"semester_id":"AP1","update_time":5}"#;
    fs::write(dir.join(PAGES).join("AP1").join(CALENDAR), calendar).unwrap();
    let core = Core::for_test(&dir);
    assert!(core.cached_calendar("f".into()).is_none());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sign_out_leaves_only_the_phone_files() {
    let dir = std::env::temp_dir().join(format!("mmate-core-sign-out-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join(PAGES).join("AP1")).unwrap();
    fs::write(dir.join(PAGES).join("AP1").join(ATTENDANCE), "{}").unwrap();
    // The phone's, not the student's: they stay. So does the regno
    // sharing file, emptied: deleting it would make the next student
    // look like an install from before the question, whose identity
    // counts as Shared without ever asking (remote::regno::forget).
    let kept = [
        "device.json",
        "demo_record.json",
        edge::SERVER_FILE,
        remote::regno::FILE,
    ];
    // Listed here, not taken from STUDENT_FILES, so a file left out of it fails.
    let student = [
        ACCOUNT,
        SESSION,
        route::FILE,
        SEMESTERS,
        SELECTED,
        forwarding::FILE,
        forwarding::PROGRESS_FILE,
        store::LEGACY_CHANGES_FILE,
        consent::FILE,
        demo::FILE,
        erp_recent::FILE,
        "backup_session.sealed",
        "live_outings.json",
    ];
    for file in student.iter().chain(&kept) {
        fs::write(dir.join(file), "{}").unwrap();
    }
    // A real answer to empty, not just a file to keep.
    fs::write(
        dir.join(remote::regno::FILE),
        r#"{"answers":{"22BCE0001":"shared"}}"#,
    )
    .unwrap();
    // Not Core::new: its log setup is global (see calls_log_ms_and_outcome_without_secrets).
    let core = Core::for_test(&dir);
    core.sign_out_here("sign-out");
    let mut left: Vec<String> = fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort_unstable();
    let mut kept = kept.map(str::to_string).to_vec();
    kept.sort_unstable();
    assert_eq!(left, kept);
    assert_eq!(
        fs::read_to_string(dir.join(remote::regno::FILE)).unwrap(),
        r#"{"answers":{}}"#,
        "the sharing answer is emptied, the file kept"
    );
    let _ = fs::remove_dir_all(&dir);
}

/// A core on `name`'s folder with semesters AP1 (picked) and AP0, each with `courses`
/// attendance courses coded `<semester>-<n>`.
fn kept_fixture(name: &str, courses: usize) -> (Core, PathBuf) {
    let dir = std::env::temp_dir().join(format!("mmate-core-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join(SEMESTERS),
        r#"{"semesters":[{"id":"AP1","name":"Fall"},{"id":"AP0","name":"Winter"}],"update_time":7}"#,
    )
    .unwrap();
    fs::write(dir.join(SELECTED), r#""AP1""#).unwrap();
    for semester in ["AP1", "AP0"] {
        fs::create_dir_all(dir.join(PAGES).join(semester)).unwrap();
        fs::write(
            dir.join(PAGES).join(semester).join(ATTENDANCE),
            attendance_json(semester, courses, "30"),
        )
        .unwrap();
    }
    let core = Core::for_test_on(&dir, Shared::default().debuggable_for_test());
    (core, dir)
}

fn attendance_json(semester: &str, courses: usize, attended: &str) -> String {
    let records: Vec<String> = (0..courses)
        .map(|n| {
            format!(
                r#"{{"serial":"{n}","category":"","course_name":"{semester}-{n} - Course {n} - Embedded Theory","course_code":"{semester}-{n}","course_type":"ETH","faculty_detail":"70001 - A FACULTY - SCOPE","classes_attended":"{attended}","total_classes":"34","attendance_percentage":"89","attendence_fat_cat":"","debar_status":"","course_id":"AP2026{n}"}}"#
            )
        })
        .collect();
    format!(
        r#"{{"records":[{}],"semester_id":"{semester}","update_time":1}}"#,
        records.join(",")
    )
}

/// Kept-cache mechanics read the legacy page file directly: the
/// attendance page itself rides the bridge envelope now, so
/// `cached_attendance` no longer serves this file.
fn first_course(core: &Core) -> Option<(String, u32)> {
    let semester = core.cached_semesters("f".into())?.selected?;
    let data = core.read_kept::<AttendanceData>(&format!("{PAGES}/{semester}/{ATTENDANCE}"))?;
    let course = data.records.into_iter().next()?;
    Some((
        course.course_code,
        course.classes_attended.parse().unwrap_or_default(),
    ))
}

#[test]
fn kept_pages_follow_writes() {
    let (core, dir) = kept_fixture("kept-write", 1);
    let page = dir.join(PAGES).join("AP1").join(ATTENDANCE);
    assert_eq!(first_course(&core), Some(("AP1-0".into(), 30)));
    assert_eq!(
        core.shared.decoded.kept(&page),
        1,
        "kept after the first read"
    );
    assert_eq!(first_course(&core), Some(("AP1-0".into(), 30)));

    let mut data: AttendanceData = serde_json::from_str(&attendance_json("AP1", 1, "31")).unwrap();
    core.write(&format!("{PAGES}/AP1/{ATTENDANCE}"), &data);
    assert_eq!(core.shared.decoded.kept(&page), 0, "a write drops it");
    assert_eq!(first_course(&core), Some(("AP1-0".into(), 31)));

    // Replaced on disk without `write` (same length): the stamp catches it.
    fs::write(&page, attendance_json("AP1", 1, "32")).unwrap();
    assert_eq!(first_course(&core), Some(("AP1-0".into(), 32)));
    // Gone from disk: gone here too.
    fs::remove_file(&page).unwrap();
    assert_eq!(first_course(&core), None);
    assert_eq!(core.shared.decoded.kept(&page), 0);

    // Written with another type at the same path: each type is kept apart.
    data.records.clear();
    core.write(&format!("{PAGES}/AP1/{ATTENDANCE}"), &data);
    assert_eq!(first_course(&core), None);
    let raw = core.read_kept::<Value>(&format!("{PAGES}/AP1/{ATTENDANCE}"));
    assert_eq!(raw.unwrap()["records"], serde_json::json!([]));
    assert_eq!(core.shared.decoded.kept(&page), 2);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn kept_pages_follow_the_semester() {
    let (core, dir) = kept_fixture("kept-sem", 1);
    assert_eq!(first_course(&core).unwrap().0, "AP1-0");
    assert_eq!(
        core.cached_semesters("f".into())
            .unwrap()
            .selected
            .as_deref(),
        Some("AP1")
    );
    core.select_semester("f".into(), "AP0".into()).unwrap();
    assert_eq!(first_course(&core).unwrap().0, "AP0-0");
    assert_eq!(
        core.cached_semesters("f".into())
            .unwrap()
            .selected
            .as_deref(),
        Some("AP0")
    );

    // A new list without the pick: no page.
    let list: SemesterData =
        serde_json::from_str(r#"{"semesters":[{"id":"AP1","name":"Fall"}],"update_time":8}"#)
            .unwrap();
    core.write(SEMESTERS, &list);
    assert_eq!(first_course(&core), None);
    assert_eq!(core.cached_semesters("f".into()).unwrap().selected, None);

    // Developer's reset forgets the pick.
    core.select_semester("f".into(), "AP1".into()).unwrap();
    assert_eq!(first_course(&core).unwrap().0, "AP1-0");
    core.dev_reset_semester("f".into()).unwrap();
    assert_eq!(first_course(&core), None);
    assert_eq!(core.shared.decoded.kept(&dir.join(SELECTED)), 0);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn kept_pages_go_with_clears_and_sign_out() {
    let (core, dir) = kept_fixture("kept-clear", 1);
    let page = dir.join(PAGES).join("AP1").join(ATTENDANCE);
    assert!(first_course(&core).is_some());
    core.dev_clear_cache("f".into(), mmate_domain::dev::CacheScope::Semester)
        .unwrap();
    assert_eq!(
        (first_course(&core), core.shared.decoded.kept(&page)),
        (None, 0)
    );

    fs::create_dir_all(page.parent().unwrap()).unwrap();
    fs::write(&page, attendance_json("AP1", 1, "30")).unwrap();
    assert!(first_course(&core).is_some());
    core.dev_clear_cache("f".into(), mmate_domain::dev::CacheScope::All)
        .unwrap();
    assert_eq!(
        (first_course(&core), core.shared.decoded.kept(&page)),
        (None, 0)
    );

    fs::create_dir_all(page.parent().unwrap()).unwrap();
    fs::write(&page, attendance_json("AP1", 1, "30")).unwrap();
    assert!(first_course(&core).is_some());
    assert!(core.cached_semesters("f".into()).is_some());
    core.sign_out_here("f");
    assert_eq!(first_course(&core), None);
    assert!(core.cached_semesters("f".into()).is_none());
    assert_eq!(
        core.shared.decoded.kept(&page) + core.shared.decoded.kept(&dir.join(SEMESTERS)),
        0
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn kept_pages_are_bounded() {
    let (core, dir) = kept_fixture("kept-bound", 1);
    // Six pages just under a quarter of the budget each: the first read goes first.
    let big = (store::decoded::LARGEST as usize) - 200;
    let files: Vec<String> = (0..6).map(|n| format!("{PAGES}/AP1/big{n}.json")).collect();
    for file in &files {
        fs::write(core.at(file), serde_json::to_vec(&"x".repeat(big)).unwrap()).unwrap();
        assert!(core.read_kept::<String>(file).is_some());
    }
    assert_eq!(
        core.shared.decoded.kept(&core.at(&files[0])),
        0,
        "least recently used goes"
    );
    assert_eq!(core.shared.decoded.kept(&core.at(&files[5])), 1);
    // Over a quarter of the budget: never kept.
    let huge = format!("{PAGES}/AP1/huge.json");
    fs::write(
        core.at(&huge),
        serde_json::to_vec(&"x".repeat((store::decoded::LARGEST as usize) * 2)).unwrap(),
    )
    .unwrap();
    assert!(core.read_kept::<String>(&huge).is_some());
    assert_eq!(core.shared.decoded.kept(&core.at(&huge)), 0);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn each_core_keeps_its_own_copies() {
    let (core, dir) = kept_fixture("kept-own-a", 1);
    let (other, other_dir) = kept_fixture("kept-own-b", 1);
    // Four pages just under a quarter of the budget each fill this core's budget.
    let big = (store::decoded::LARGEST as usize) - 200;
    let files: Vec<String> = (0..4).map(|n| format!("{PAGES}/AP1/big{n}.json")).collect();
    for file in &files {
        fs::write(core.at(file), serde_json::to_vec(&"x".repeat(big)).unwrap()).unwrap();
        assert!(core.read_kept::<String>(file).is_some());
    }
    // Another core's reads don't spend this one's budget, and its clears don't reach here.
    assert!(first_course(&other).is_some());
    other.forget(&[]);
    for file in &files {
        assert_eq!(core.shared.decoded.kept(&core.at(file)), 1, "{file}");
    }
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&other_dir);
}

#[tokio::test]
async fn sign_in_connect_error_is_erp_unavailable_when_online_and_offline_when_disconnected() {
    use mmate_domain::host::PlatformCleanup;
    use mmate_domain::server::ProofConnectivity;

    use crate::host::NetPort;
    use crate::remote::account_proof::{ProofFrame, ProofOpened};
    use crate::transport::{Header, HttpRequest, HttpResponse, TransportError};

    /// The phone stack refusing every hop at connect: nothing is sent, so
    /// no credential attempt is consumed either.
    struct Refused;
    #[async_trait::async_trait]
    impl NetPort for Refused {
        async fn http_send(&self, _request: HttpRequest) -> Result<HttpResponse, TransportError> {
            Err(TransportError::Connect {
                reason: "connection refused".into(),
            })
        }
        fn ws_open(&self, _id: u64, _url: String) {}
        fn ws_send(&self, _id: u64, _text: String) -> bool {
            false
        }
        fn ws_disconnect(&self, _id: u64) {}
        async fn proof_ws_open(
            &self,
            _url: String,
            _headers: Vec<Header>,
            _timeout_ms: u32,
        ) -> Result<ProofOpened, TransportError> {
            Err(TransportError::Other {
                reason: "unused".into(),
            })
        }
        async fn proof_ws_send(&self, _id: u64, _frame: ProofFrame) -> Result<(), TransportError> {
            Err(TransportError::Other {
                reason: "unused".into(),
            })
        }
        async fn proof_ws_receive(&self, _id: u64) -> Result<Option<ProofFrame>, TransportError> {
            Ok(None)
        }
        fn proof_ws_shutdown(&self, _id: u64) {}
    }

    struct StubSystem(bool);
    impl SystemPort for StubSystem {
        fn connectivity(&self) -> ProofConnectivity {
            ProofConnectivity {
                unmetered: true,
                validated: self.0,
                cellular: false,
            }
        }
        fn trust_roots(&self) -> Vec<Vec<u8>> {
            Vec::new()
        }
        fn on_platform_cleanup(&self, _kind: PlatformCleanup) {}
    }

    let dir = std::env::temp_dir().join(format!("mmate-core-outage-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let online_core = Core::for_test_on(
        &dir,
        Shared {
            net: Some(Arc::new(Refused)),
            system: Some(Arc::new(StubSystem(true))),
            ..Shared::default()
        },
    );
    let online_err = online_core
        .sign_in("f1".into(), "22BCE0001".into(), "secret".into())
        .await
        .unwrap_err();
    assert!(
        matches!(online_err, CoreError::ErpUnavailable { .. }),
        "expected ErpUnavailable when online, got {online_err:?}"
    );

    let offline_core = Core::for_test_on(
        &dir,
        Shared {
            net: Some(Arc::new(Refused)),
            system: Some(Arc::new(StubSystem(false))),
            ..Shared::default()
        },
    );
    let offline_err = offline_core
        .sign_in("f2".into(), "22BCE0001".into(), "secret".into())
        .await
        .unwrap_err();
    assert_eq!(offline_err, CoreError::Offline);

    let _ = fs::remove_dir_all(&dir);
}

/// `cargo test --release -p mmate-core cached_page_bench -- --ignored --nocapture`
#[test]
#[ignore = "timing, run by hand"]
fn cached_page_bench() {
    let (core, dir) = kept_fixture("bench", 12);
    assert_eq!(
        core.cached_attendance("f".into()).unwrap().courses.len(),
        12
    );
    let start = std::time::Instant::now();
    for _ in 0..1000 {
        std::hint::black_box(core.cached_attendance("f".into()));
    }
    let attendance = start.elapsed();
    let start = std::time::Instant::now();
    for _ in 0..1000 {
        std::hint::black_box(core.read_page::<AttendanceData>(ATTENDANCE));
    }
    let read_page = start.elapsed();
    println!("1000 cached_attendance: {attendance:?}; 1000 read_page: {read_page:?}");
    let _ = fs::remove_dir_all(&dir);
}
