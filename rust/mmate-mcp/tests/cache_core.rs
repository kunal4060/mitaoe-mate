//! The real cache-backed core over seeded `erp_bridge` envelope
//! files: real shapes, freshness from stamps, honest
//! `cache_unavailable` when the cache is absent/corrupt, redaction
//! and payment/credential surfaces staying shut, demo-namespace
//! disclosure, and the server end to end over the cache core.
//!
//! Fixtures are invented values in the real envelope format (the
//! same shapes `erp_bridge::cache_io` writes), seeded under
//! `CARGO_TARGET_TMPDIR` — never a real student's cache, and the
//! core under test only ever reads them.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use mmate_mcp::core::{AttendanceHistoryArgs, NoticesArgs};
use mmate_mcp::{CacheCore, CacheNamespace, ConsentGate, CoreData, Scope, Server, TermKey};
use serde_json::{Value, json};

/// 2026-01-01T00:00:00Z — 05:30 IST, Thursday.
const NOW: u64 = 1_767_225_600;
const FETCHED: u64 = NOW - 3_600;

fn term() -> TermKey {
    TermKey::new("2026-27", "Sem 5").expect("term")
}

/// A fresh empty data dir per test (the folder that will contain
/// `erp-pages/`), unique across parallel tests and runs.
#[expect(
    clippy::disallowed_methods,
    reason = "tests seed cache fixtures on disk; the crate itself is read-only"
)]
fn data_dir(test_name: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("mmate-mcp-cache-core-{test_name}-{unique}"));
    drop(std::fs::remove_dir_all(&dir));
    std::fs::create_dir_all(&dir).expect("create fixture data dir");
    dir
}

#[expect(
    clippy::disallowed_methods,
    reason = "tests seed cache fixtures on disk; the crate itself is read-only"
)]
fn write_file(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create fixture parent");
    }
    std::fs::write(path, contents).expect("write fixture");
}

/// The fixture student's owner stamp (64 lowercase hex, the
/// bridge's SHA-256 hex shape) and another student's.
const OWNER: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const OTHER_OWNER: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

/// Writes the app's current-term record exactly as the bridge
/// cache I/O stores it — the owner manifest the MCP reader
/// verifies envelopes against. `owner: None` is the unstamped
/// pre-stamping record shape.
fn seed_manifest(data_dir: &Path, namespace: &str, owner: Option<&str>) {
    let mut record = json!({
        "version": 1,
        "session": "2026-27",
        "semester": "Sem 5",
    });
    if let Some(owner) = owner {
        record["owner"] = json!(owner);
    }
    write_file(
        &data_dir
            .join("erp-pages")
            .join(namespace)
            .join("current-term.json"),
        &record.to_string(),
    );
}

/// Writes one envelope exactly as the bridge cache I/O stores it.
/// `rel` is the path below the namespace root (term segments already
/// escaped, as the registry's cache path produces them). Schema
/// versions mirror the `erp-proto` registry at time of writing
/// (internal_marks/fees/hostel_fees are SCHEMA_VERSION + 1); a
/// registry bump must update these fixtures deliberately.
#[allow(
    clippy::too_many_arguments,
    reason = "test fixture seeder mirrors the envelope fields one to one"
)]
fn seed(
    data_dir: &Path,
    namespace: &str,
    rel: &str,
    page: &str,
    schema_version: u32,
    term_scoped: bool,
    fetched_at_unix: u64,
    payload: Value,
) {
    seed_owned(
        data_dir,
        namespace,
        rel,
        page,
        schema_version,
        term_scoped,
        fetched_at_unix,
        payload,
        Some(OWNER),
    );
}

/// [`seed`] with an explicit envelope owner stamp (`None` = the
/// unstamped pre-stamping shape, no `owner` key at all). The
/// manifest is always seeded for [`OWNER`], as the app would
/// leave it for the signed-in student; tests that tamper with
/// the manifest do so after seeding.
#[allow(
    clippy::too_many_arguments,
    reason = "test fixture seeder mirrors the envelope fields one to one"
)]
fn seed_owned(
    data_dir: &Path,
    namespace: &str,
    rel: &str,
    page: &str,
    schema_version: u32,
    term_scoped: bool,
    fetched_at_unix: u64,
    payload: Value,
    owner: Option<&str>,
) {
    seed_manifest(data_dir, namespace, Some(OWNER));
    let mut envelope = json!({
        "page": page,
        "stamp": {
            "term": if term_scoped {
                json!({"session": "2026-27", "semester": "Sem 5"})
            } else {
                Value::Null
            },
            "generation": 3,
            "fetched_at_unix": fetched_at_unix,
            "schema_version": schema_version,
        },
        "payload": payload,
    });
    if let Some(owner) = owner {
        envelope["owner"] = json!(owner);
    }
    write_file(
        &data_dir.join("erp-pages").join(namespace).join(rel),
        &envelope.to_string(),
    );
}

fn seed_real(
    data_dir: &Path,
    rel: &str,
    page: &str,
    schema_version: u32,
    term_scoped: bool,
    payload: Value,
) {
    seed(
        data_dir,
        "real",
        rel,
        page,
        schema_version,
        term_scoped,
        FETCHED,
        payload,
    );
}

const TERM_DIR: &str = "2026-27/Sem%205";

fn core(data_dir: &Path) -> CacheCore {
    CacheCore::new(data_dir.to_path_buf(), Some(term())).with_clock(|| NOW)
}

fn attendance_payload() -> Value {
    // Row 1 is shape A (component/faculty printed, no per-subject
    // OD column: classes_od null); row 2 is shape B (no
    // component/faculty keys at all — pre-shape-A cache JSON —
    // and a printed classes_od of 0).
    json!({
        "semester": "Sem 5",
        "session": "2026-27",
        "summary": {"total": 72, "present": 58, "absent": 14, "od": 0,
                    "percent": 80.6},
        "courses": [
            {"course_code": "2310218T", "course_name": "Data Structures",
             "course_type": "Theory", "component": "Theory Component",
             "faculty_name": "Example Faculty", "classes_total": 40,
             "classes_present": 34, "classes_absent": 6,
             "classes_od": null,
             "erp_percent": 85.0, "history": []},
            {"course_code": "2310218L", "course_name": "Data Structures Lab",
             "course_type": {"Other": "Practical"}, "classes_total": 32,
             "classes_present": 24, "classes_absent": 8, "classes_od": 0,
             "erp_percent": 75.0, "history": []}
        ],
        "fetched_at_unix": FETCHED,
    })
}

fn seed_attendance(data_dir: &Path) {
    seed_real(
        data_dir,
        &format!("{TERM_DIR}/attendance.json"),
        "attendance",
        1,
        true,
        attendance_payload(),
    );
}

#[test]
fn absent_cache_is_unavailable_for_every_tool_never_mock_or_empty() {
    let dir = data_dir("absent");
    let core = core(&dir);
    assert!(!core.is_mock());
    let results: Vec<(&str, Result<mmate_mcp::Snapshot, mmate_mcp::CoreError>)> = vec![
        ("attendance", core.attendance()),
        (
            "attendance_history",
            core.attendance_history(&AttendanceHistoryArgs::default()),
        ),
        (
            "attendance_history_filtered",
            core.attendance_history(&AttendanceHistoryArgs {
                course_code: Some("2310218T".to_string()),
                limit: None,
            }),
        ),
        ("timetable", core.timetable()),
        ("today_classes", core.today_classes()),
        ("internal_marks", core.internal_marks()),
        ("results", core.results()),
        ("fees_readonly", core.fees_readonly()),
        ("notices", core.notices(&NoticesArgs::default())),
        ("exam_schedule", core.exam_schedule()),
        ("admit_card_status", core.admit_card_status()),
        ("courses", core.courses()),
        ("profile", core.profile()),
        ("placements", core.placements()),
        ("holidays", core.holidays()),
    ];
    for (name, result) in results {
        let error = result.expect_err("absent cache must not answer");
        assert_eq!(error.kind(), "cache_unavailable", "{name}: {error}");
        assert!(!error.retryable(), "{name}");
    }
}

#[test]
fn attendance_reads_the_real_envelope_with_stamp_freshness() {
    let dir = data_dir("attendance");
    seed_attendance(&dir);
    let snapshot = core(&dir).attendance().expect("attendance");
    assert_eq!(
        snapshot.freshness.source,
        mmate_mcp::core::DataSource::Cache
    );
    assert_eq!(snapshot.freshness.fetched_at_unix, Some(FETCHED as i64));
    assert_eq!(snapshot.freshness.age_seconds, Some(3_600));
    assert!(!snapshot.freshness.stale);
    let data = &snapshot.data;
    assert!(data.get("demo").is_none(), "real data carries no demo flag");
    assert_eq!(data["summary"]["percent"], 80.6);
    assert_eq!(data["courses"][0]["course_code"], "2310218T");
    // Shape A: component/faculty verbatim, classes_od null (the
    // table prints no per-subject OD — never 0-invented).
    assert_eq!(data["courses"][0]["component"], "Theory Component");
    assert_eq!(data["courses"][0]["faculty_name"], "Example Faculty");
    assert_eq!(data["courses"][0]["classes_od"], Value::Null);
    // erp-proto's Other(String) course type normalises to its label.
    assert_eq!(data["courses"][1]["course_type"], "Practical");
    // Shape B: absent component/faculty keys read as null, and a
    // printed classes_od of 0 stays 0 (distinct from absent).
    assert_eq!(data["courses"][1]["component"], Value::Null);
    assert_eq!(data["courses"][1]["faculty_name"], Value::Null);
    assert_eq!(data["courses"][1]["classes_od"], 0);
    assert!(
        data.get("fetched_at_unix").is_none(),
        "freshness envelope owns fetch time"
    );
    assert!(
        data["threshold_note"]
            .as_str()
            .is_some_and(|note| note.contains("no skip verdict")),
        "no skip verdict until the rule is sourced"
    );
}

#[test]
fn stale_cache_is_returned_flagged_with_its_age() {
    let dir = data_dir("stale");
    // Attendance TTL is 6h in the registry; fetch 7h before NOW.
    seed(
        &dir,
        "real",
        &format!("{TERM_DIR}/attendance.json"),
        "attendance",
        1,
        true,
        NOW - 7 * 3_600,
        attendance_payload(),
    );
    let snapshot = core(&dir).attendance().expect("stale still answers");
    assert!(snapshot.freshness.stale);
    assert_eq!(snapshot.freshness.age_seconds, Some(7 * 3_600));
    assert_eq!(snapshot.data["summary"]["total"], 72);
}

#[test]
fn corrupt_wrong_page_schema_and_term_envelopes_are_unavailable() {
    let dir = data_dir("corrupt");
    let path = dir
        .join("erp-pages/real")
        .join(TERM_DIR)
        .join("attendance.json");

    write_file(&path, "{not json");
    assert_eq!(
        core(&dir).attendance().expect_err("corrupt").kind(),
        "cache_unavailable"
    );

    // Another page's envelope parked at attendance's path.
    seed_real(
        &dir,
        &format!("{TERM_DIR}/attendance.json"),
        "fees",
        1,
        true,
        attendance_payload(),
    );
    assert_eq!(
        core(&dir).attendance().expect_err("wrong page").kind(),
        "cache_unavailable"
    );

    // Schema from a newer parser than this server expects.
    seed_real(
        &dir,
        &format!("{TERM_DIR}/attendance.json"),
        "attendance",
        99,
        true,
        attendance_payload(),
    );
    let error = core(&dir).attendance().expect_err("wrong schema");
    assert_eq!(error.kind(), "cache_unavailable");
    assert!(error.message().contains("schema 99"), "{error}");

    // Another term's envelope at this term's path: stamp term is
    // checked, not just the directory.
    let envelope = json!({
        "page": "attendance",
        "stamp": {
            "term": {"session": "2025-26", "semester": "Sem 5"},
            "generation": 3,
            "fetched_at_unix": FETCHED,
            "schema_version": 1,
        },
        "owner": OWNER,
        "payload": attendance_payload(),
    });
    write_file(&path, &envelope.to_string());
    assert_eq!(
        core(&dir).attendance().expect_err("wrong term").kind(),
        "cache_unavailable"
    );
}

#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "tests seed/remove cache fixtures on disk; the crate itself is read-only"
)]
fn term_scoped_pages_read_termless_without_a_term() {
    // The term is a label, never a gate: with no term known, a
    // term-scoped page reads its termless `~current` envelope
    // (and only that — a labelled envelope alone is not guessed
    // into the current term), and global pages read as before.
    let dir = data_dir("no-term");
    seed_attendance(&dir);
    seed_real(
        &dir,
        "holidays.json",
        "holidays",
        1,
        false,
        json!({
            "holidays": [{"title": "Republic Day", "date": "2026-01-26",
                          "day": "Monday"}],
            "fetched_at_unix": FETCHED,
        }),
    );
    let core = CacheCore::new(dir.clone(), None).with_clock(|| NOW);
    // Labelled envelope only: not served termless by guessing.
    let error = core.attendance().expect_err("labelled only, no term");
    assert_eq!(error.kind(), "cache_unavailable");
    let holidays = core.holidays().expect("global page reads without term");
    assert_eq!(holidays.data["holidays"][0]["title"], "Republic Day");

    // The termless envelope serves with no term and no manifest:
    // bound to its own well-formed owner stamp.
    seed_real(
        &dir,
        "~current/attendance.json",
        "attendance",
        1,
        false,
        attendance_payload(),
    );
    std::fs::remove_file(dir.join("erp-pages/real/current-term.json")).expect("remove manifest");
    let attendance = core
        .attendance()
        .expect("termless attendance reads without a term");
    assert_eq!(attendance.data["courses"][0]["course_code"], "2310218T");
}

#[test]
fn profile_is_redacted_even_when_the_cache_carries_everything() {
    let dir = data_dir("profile");
    seed_real(
        &dir,
        "profile.json",
        "profile",
        1,
        false,
        json!({
            "name": "Test Student",
            "prn": "PRN-MUST-NOT-LEAVE",
            "programme": "B.Tech",
            "branch": "Computer Engineering",
            "semester": "Sem 5",
            "division": "A",
            "batch": "2023",
            "email": "must-not-leave@example.invalid",
            "phone": "0000000000",
            "extra": [{"label": "Father Name", "value": "MUST-NOT-LEAVE"}],
            "fetched_at_unix": FETCHED,
        }),
    );
    let snapshot = core(&dir).profile().expect("profile");
    assert_eq!(snapshot.data["name"], "Test Student");
    assert_eq!(snapshot.data["branch"], "Computer Engineering");
    assert_eq!(snapshot.data["redacted"], true);
    let text = snapshot.data.to_string();
    for withheld in [
        "PRN-MUST-NOT-LEAVE",
        "must-not-leave",
        "Father Name",
        "prn",
        "email",
        "phone",
    ] {
        assert!(!text.contains(withheld), "profile leaks {withheld}: {text}");
    }
}

#[test]
fn fees_are_readonly_hostel_never_served_while_disabled_and_pay_fields_never_ride() {
    let dir = data_dir("fees");
    // A tampered payload carrying payment fields: typed decode
    // ignores them and whitelist output cannot re-emit them.
    seed_real(
        &dir,
        "fees.json",
        "fees",
        2,
        false,
        json!({
            "kind": "Academic",
            "rows": [{"year": "2026-27", "semester": "Sem 5",
                      "category": "Tuition", "applied_paise": 10000000,
                      "paid_paise": 6000000, "excess_paise": 0,
                      "outstanding_paise": 4000000,
                      "receipt_date": "2026-01-05",
                      "receipt_no": "RCPT-EXAMPLE-1", "cancelled": "NO",
                      "pay_url": "https://pay.example.invalid/now"},
                     {"year": "2026-27", "semester": "Sem 5",
                      "category": "Tuition", "applied_paise": 10000000,
                      "paid_paise": 10000000, "excess_paise": 0,
                      "outstanding_paise": 0,
                      "receipt_date": "2026-01-04",
                      "receipt_no": "RCPT-EXAMPLE-0", "cancelled": "YES"}],
            "installments": [{"label": "Instalment 1",
                              "due_date": "2026-02-01", "fine_paise": null,
                              "payable_paise": 4000000}],
            "gateway": "must-not-leave",
            "fetched_at_unix": FETCHED,
        }),
    );
    let snapshot = core(&dir).fees_readonly().expect("fees");
    assert_eq!(snapshot.data["academic"]["kind"], "Academic");
    assert_eq!(
        snapshot.data["academic"]["rows"][0]["outstanding_paise"],
        4000000
    );
    // Receipt columns verbatim (receipt_no is text, never the
    // session href); a cancelled row is emitted as printed and
    // flagged void in the note, never silently dropped or counted.
    assert_eq!(
        snapshot.data["academic"]["rows"][0]["receipt_date"],
        "2026-01-05"
    );
    assert_eq!(
        snapshot.data["academic"]["rows"][0]["receipt_no"],
        "RCPT-EXAMPLE-1"
    );
    assert_eq!(snapshot.data["academic"]["rows"][0]["cancelled"], "NO");
    assert_eq!(snapshot.data["academic"]["rows"][1]["cancelled"], "YES");
    assert!(
        snapshot.data["note"]
            .as_str()
            .is_some_and(|note| note.contains("cancelled YES is void")),
        "cancelled-row rule is stated: {}",
        snapshot.data["note"]
    );
    assert_eq!(snapshot.data["hostel"], Value::Null);
    assert!(
        snapshot.data["hostel_note"]
            .as_str()
            .is_some_and(|note| note.contains("non-payment")),
        "hostel absence is explained, not zeroed"
    );
    let text = snapshot.data.to_string().to_lowercase();
    for banned in ["pay_url", "gateway", "must-not-leave", "https://"] {
        assert!(!text.contains(banned), "fees leak {banned}: {text}");
    }

    // A present hostel envelope is NOT served while the registry
    // disables the page: no non-payment read source is verified,
    // so even a well-formed, owner-stamped envelope (seed stamps
    // the manifest owner) proves nothing about provenance — it
    // could only have come from the excluded payment page or a
    // planted file. Hostel stays null plus the honest note, the
    // planted figures never appear, and its (old) stamp does not
    // drag the academic answer's freshness.
    seed(
        &dir,
        "real",
        "hostel_fees.json",
        "hostel_fees",
        2,
        false,
        NOW - 30 * 86_400,
        json!({
            "kind": "Hostel",
            "rows": [{"year": "2026-27", "semester": null,
                      "category": "PLANTED-HOSTEL-MUST-NOT-LEAVE",
                      "applied_paise": 7654321,
                      "paid_paise": 7654321, "excess_paise": 0,
                      "outstanding_paise": 0}],
            "installments": [],
            "fetched_at_unix": FETCHED,
        }),
    );
    let snapshot = core(&dir)
        .fees_readonly()
        .expect("fees despite planted hostel");
    assert_eq!(snapshot.data["academic"]["kind"], "Academic");
    assert_eq!(snapshot.data["hostel"], Value::Null);
    assert!(
        snapshot.data["hostel_note"]
            .as_str()
            .is_some_and(|note| note.contains("non-payment")),
        "hostel stays explained, not served: {}",
        snapshot.data["hostel_note"]
    );
    let text = snapshot.data.to_string();
    for planted in ["PLANTED-HOSTEL-MUST-NOT-LEAVE", "7654321"] {
        assert!(!text.contains(planted), "hostel leaks {planted}: {text}");
    }
    assert_eq!(
        snapshot.freshness.fetched_at_unix,
        Some(FETCHED as i64),
        "planted hostel stamp must not merge into freshness"
    );

    // The envelope is not even opened: a corrupt hostel file
    // cannot fail the academic answer either.
    write_file(
        &dir.join("erp-pages").join("real").join("hostel_fees.json"),
        "not json at all",
    );
    let snapshot = core(&dir)
        .fees_readonly()
        .expect("fees despite corrupt hostel");
    assert_eq!(snapshot.data["hostel"], Value::Null);

    // Shape B rows print no receipt columns: nulls, never invented
    // (and pre-receipt cache JSON without the keys still decodes).
    seed_real(
        &dir,
        "fees.json",
        "fees",
        2,
        false,
        json!({
            "kind": "Academic",
            "rows": [{"year": "2026-27", "semester": null,
                      "category": "Tuition", "applied_paise": 5000000,
                      "paid_paise": 5000000, "excess_paise": 0,
                      "outstanding_paise": 0}],
            "installments": [],
            "fetched_at_unix": FETCHED,
        }),
    );
    let snapshot = core(&dir).fees_readonly().expect("shape B fees");
    for field in ["receipt_date", "receipt_no", "cancelled"] {
        assert_eq!(
            snapshot.data["academic"]["rows"][0][field],
            Value::Null,
            "{field}"
        );
    }

    // A wrong-kind ledger at the academic path is refused, not
    // presented under the wrong heading.
    seed_real(
        &dir,
        "fees.json",
        "fees",
        2,
        false,
        json!({"kind": "Hostel", "rows": [], "installments": [],
               "fetched_at_unix": FETCHED}),
    );
    assert_eq!(
        core(&dir).fees_readonly().expect_err("wrong kind").kind(),
        "cache_unavailable"
    );
}

#[test]
fn notices_sort_newest_first_limit_and_withhold_attachment_urls() {
    let dir = data_dir("notices");
    seed_real(
        &dir,
        "notices.json",
        "notices",
        1,
        false,
        json!({
            "notices": [
                {"id": null, "title": "Older", "date": "2026-01-02",
                 "category": null, "body": null, "attachment": null,
                 "source": null, "expires_on": null},
                {"id": null, "title": "Newest", "date": "2026-01-05",
                 "category": null, "body": null,
                 "attachment": {"label": "View Attachment",
                                "url": "https://erp.example.invalid/session/pay"},
                 "source": null, "expires_on": null},
                {"id": null, "title": "Undated", "date": null,
                 "category": null, "body": null, "attachment": null,
                 "source": null, "expires_on": null}
            ],
            "fetched_at_unix": FETCHED,
        }),
    );
    let snapshot = core(&dir)
        .notices(&NoticesArgs { limit: Some(2) })
        .expect("notices");
    let items = snapshot.data["notices"].as_array().expect("items");
    assert_eq!(items.len(), 2, "limit keeps the newest");
    assert_eq!(items[0]["title"], "Newest");
    assert_eq!(items[1]["title"], "Older");
    assert_eq!(items[0]["attachment"]["label"], "View Attachment");
    assert_eq!(
        items[0]["attachment"]["url"],
        Value::Null,
        "attachment URLs never leave through MCP"
    );
}

fn seed_history_popup(dir: &Path, code: &str, entries: Value) {
    seed_real(
        dir,
        &format!("{TERM_DIR}/attendance_history/{code}.json"),
        "attendance_history",
        1,
        true,
        json!({
            "course_code": code,
            "course_name": null,
            "entries": entries,
            "fetched_at_unix": FETCHED,
        }),
    );
}

#[test]
fn attendance_history_aggregates_popups_newest_first_and_filters() {
    let dir = data_dir("history");
    seed_history_popup(
        &dir,
        "2310218T",
        json!([
            {"date": "2026-01-05", "slot": "09:00-10:00",
             "session_type": "Theory", "status": "Present",
             "label": "PRESENT"},
            {"date": "2026-01-06", "slot": "09:00-10:00",
             "session_type": "Theory", "status": "Od", "label": "OD"}
        ]),
    );
    seed_history_popup(
        &dir,
        "2310218L",
        json!([
            {"date": "2026-01-06", "slot": "10:00-11:00",
             "session_type": "Lab", "status": "Absent", "label": "ABSENT"}
        ]),
    );
    let snapshot = core(&dir)
        .attendance_history(&AttendanceHistoryArgs {
            course_code: None,
            limit: Some(2),
        })
        .expect("history");
    let entries = snapshot.data["entries"].as_array().expect("entries");
    assert_eq!(entries.len(), 2, "limit keeps the newest across courses");
    assert_eq!(entries[0]["date"], "2026-01-06");
    assert_eq!(entries[0]["slot"], "10:00-11:00", "later slot first");
    assert_eq!(entries[0]["course_code"], "2310218L");
    assert_eq!(entries[1]["status"], "Od");

    let filtered = core(&dir)
        .attendance_history(&AttendanceHistoryArgs {
            course_code: Some("2310218T".to_string()),
            limit: None,
        })
        .expect("filtered history");
    assert_eq!(
        filtered.data["entries"].as_array().expect("entries").len(),
        2
    );

    // A course with no popup is unknown, not an empty history; a
    // traversal-shaped code is escaped to a plain segment and finds
    // nothing, never a file outside the namespace.
    for code in ["9999999T", "../../fees", ".."] {
        let error = core(&dir)
            .attendance_history(&AttendanceHistoryArgs {
                course_code: Some(code.to_string()),
                limit: None,
            })
            .expect_err("absent popup");
        assert_eq!(error.kind(), "cache_unavailable", "{code}");
    }
}

#[test]
fn a_corrupt_popup_fails_history_instead_of_silently_omitting_a_course() {
    let dir = data_dir("history-corrupt");
    seed_history_popup(&dir, "2310218T", json!([]));
    write_file(
        &dir.join("erp-pages/real")
            .join(TERM_DIR)
            .join("attendance_history/2310218L.json"),
        "{corrupt",
    );
    assert_eq!(
        core(&dir)
            .attendance_history(&AttendanceHistoryArgs::default())
            .expect_err("corrupt popup")
            .kind(),
        "cache_unavailable"
    );
}

fn seed_timetable_and_courses(dir: &Path) {
    seed_real(
        dir,
        &format!("{TERM_DIR}/timetable.json"),
        "timetable",
        1,
        true,
        json!({
            "semester": "Sem 5",
            "session": "2026-27",
            "slots": [
                {"weekday": "Mon", "slot_label": "09:00-10:00",
                 "start_min": 540, "end_min": 600,
                 "course_code": "2310218T", "course_name": null,
                 "faculty": "Invented Faculty", "room": "Invented Room"},
                {"weekday": "Thu", "slot_label": "11:00-12:00",
                 "start_min": 660, "end_min": 720,
                 "course_code": "2310218L", "course_name": null,
                 "faculty": null, "room": null},
                {"weekday": "Thu", "slot_label": "09:00-10:00",
                 "start_min": 540, "end_min": 600,
                 "course_code": "2310218T", "course_name": null,
                 "faculty": null, "room": null}
            ],
            "fetched_at_unix": FETCHED,
        }),
    );
    seed_real(
        dir,
        &format!("{TERM_DIR}/course_registered.json"),
        "course_registered",
        1,
        true,
        json!({
            "session": "2026-27",
            "semester": "Sem 5",
            "courses": [
                {"course_code": "2310218T",
                 "course_name": "Data Structures", "credits": 4.0,
                 "is_audit": false, "is_honor": false,
                 "is_backlog": false, "course_type": "Theory",
                 "session": "2026-27", "semester": "Sem 5",
                 "section": "A", "course_status": "Registered",
                 "exam_type": "Regular Exam",
                 "registration_type": "Regular"},
                // No real-tab columns: pre-22-Dec cache JSON shape.
                {"course_code": "2310218L",
                 "course_name": "Data Structures Lab", "credits": 1.0,
                 "is_audit": false, "is_honor": false,
                 "is_backlog": false, "course_type": "Lab",
                 "session": "2026-27", "semester": "Sem 5"}
            ],
            "registration_slip_available": true,
            "fetched_at_unix": FETCHED,
        }),
    );
}

#[test]
fn timetable_joins_course_names_and_never_invents_faculty_or_room() {
    let dir = data_dir("timetable");
    seed_timetable_and_courses(&dir);
    let snapshot = core(&dir).timetable().expect("timetable");
    let slots = snapshot.data["slots"].as_array().expect("slots");
    assert_eq!(slots[0]["weekday"], "Mon", "weekday order");
    assert_eq!(slots[0]["course_name"], "Data Structures", "name joined");
    assert_eq!(slots[0]["faculty"], Value::Null, "never invented");
    assert_eq!(slots[0]["room"], Value::Null, "never invented");

    let courses = core(&dir).courses().expect("courses");
    assert_eq!(courses.data["courses"][0]["credits"], 4.0);
    assert_eq!(courses.data["registration_slip_available"], true);
    // Real-tab columns verbatim when printed…
    assert_eq!(courses.data["courses"][0]["section"], "A");
    assert_eq!(courses.data["courses"][0]["course_status"], "Registered");
    assert_eq!(courses.data["courses"][0]["exam_type"], "Regular Exam");
    assert_eq!(courses.data["courses"][0]["registration_type"], "Regular");
    // …and null (never invented) when the cache predates them.
    for field in ["section", "course_status", "exam_type", "registration_type"] {
        assert_eq!(courses.data["courses"][1][field], Value::Null, "{field}");
    }
}

#[test]
fn today_classes_derive_from_the_weekly_grid_for_today_ist() {
    // NOW is Thursday 05:30 IST; no dashboard seeded.
    let dir = data_dir("today-derived");
    seed_timetable_and_courses(&dir);
    let snapshot = core(&dir).today_classes().expect("today");
    let classes = snapshot.data["classes"].as_array().expect("classes");
    assert_eq!(classes.len(), 2, "Thursday slots only");
    assert_eq!(classes[0]["slot_label"], "09:00-10:00", "slot order");
    assert_eq!(classes[0]["course_name"], "Data Structures");
    assert!(
        snapshot.data["note"]
            .as_str()
            .is_some_and(|note| note.contains("derived")),
        "derivation is disclosed"
    );
}

fn seed_dashboard(dir: &Path, fetched_at_unix: u64, today_timetable: Value) {
    seed(
        dir,
        "real",
        &format!("{TERM_DIR}/dashboard.json"),
        "dashboard",
        1,
        true,
        fetched_at_unix,
        json!({
            "institute": [],
            "attendance_overall_percent": null,
            "assignments_count": null,
            "announcements": [],
            "notifications": [],
            "today_timetable": today_timetable,
            "class_timetable": [],
            "attendance_by_subject": [],
            "exam_timetable": [],
            "placement": [],
            "holidays": [],
            "notices": [],
            "fetched_at_unix": fetched_at_unix,
        }),
    );
}

#[test]
fn today_classes_prefer_todays_dashboard_including_its_honest_empty() {
    let dir = data_dir("today-dashboard");
    seed_timetable_and_courses(&dir);
    // Fetched earlier today (IST): the dashboard's empty list is a
    // holiday answer and must not fall back to the weekly grid.
    seed_dashboard(&dir, NOW - 3_600, json!([]));
    let snapshot = core(&dir).today_classes().expect("today");
    assert_eq!(snapshot.data["classes"], json!([]));
    assert!(
        snapshot.data["note"]
            .as_str()
            .is_some_and(|note| note.contains("dashboard")),
        "source is disclosed"
    );

    // A dashboard fetched yesterday (IST) is not today: derive.
    seed_dashboard(
        &dir,
        NOW - 86_400,
        json!([{"slot_label": "08:00-09:00", "course_code": "2310218T"}]),
    );
    let snapshot = core(&dir).today_classes().expect("today derived");
    let classes = snapshot.data["classes"].as_array().expect("classes");
    assert_eq!(classes.len(), 2, "yesterday's dashboard must not answer");
    assert_eq!(classes[0]["slot_label"], "09:00-10:00");
}

#[test]
fn internal_marks_merge_detail_popup_components() {
    let dir = data_dir("marks");
    seed_real(
        &dir,
        &format!("{TERM_DIR}/internal_marks.json"),
        "internal_marks",
        2,
        true,
        json!({
            "semester": "Sem 5",
            "session": "2026-27",
            "courses": [
                {"course_code": "2310218T",
                 "course_name": "Data Structures", "obtained": 22.0,
                 "components": []},
                {"course_code": "2310218L",
                 "course_name": "Data Structures Lab", "obtained": null,
                 "components": []}
            ],
            "fetched_at_unix": FETCHED,
        }),
    );
    seed_real(
        &dir,
        &format!("{TERM_DIR}/internal_marks_detail/2310218T.json"),
        "internal_marks_detail",
        1,
        true,
        json!({
            "course_code": "2310218T",
            "course_name": "Data Structures",
            "components": [
                {"assessment_type": "Component A", "obtained": 18.0,
                 "max": 20.0},
                {"assessment_type": "Component B", "obtained": null,
                 "max": 30.0}
            ],
            "fetched_at_unix": FETCHED,
        }),
    );
    let snapshot = core(&dir).internal_marks().expect("marks");
    let courses = snapshot.data["courses"].as_array().expect("courses");
    assert_eq!(
        courses[0]["components"]
            .as_array()
            .expect("components")
            .len(),
        2
    );
    assert_eq!(
        courses[0]["components"][1]["obtained"],
        Value::Null,
        "not posted is not zero"
    );
    assert_eq!(
        courses[1]["components"],
        json!([]),
        "no popup, honestly empty"
    );
    assert_eq!(courses[1]["obtained"], Value::Null);
}

#[test]
fn exam_schedule_merges_registration_and_both_pages_are_required() {
    let dir = data_dir("exams");
    seed_real(
        &dir,
        &format!("{TERM_DIR}/exam_schedule.json"),
        "exam_schedule",
        1,
        true,
        json!({
            "semester": "Sem 5",
            "exams": [{"date": "2026-02-02", "slot_label": "10:00-12:00",
                       "start_min": 600, "end_min": 720,
                       "course_code": "2310218T",
                       "course_name": "Data Structures",
                       "semester": "Sem 5",
                       "registration_kind": {"Other": "Re-Medial"}}],
            "fetched_at_unix": FETCHED,
        }),
    );
    // Registration page not synced yet: unavailable, not "no rows".
    assert_eq!(
        core(&dir)
            .exam_schedule()
            .expect_err("registration absent")
            .kind(),
        "cache_unavailable"
    );
    seed_real(
        &dir,
        &format!("{TERM_DIR}/exam_registration.json"),
        "exam_registration",
        1,
        true,
        json!({
            "semester": "Sem 5",
            "session": "2026-27",
            "rows": [{"course_code": "2310218T",
                      "course_name": "Data Structures",
                      "semester": "Sem 5", "status": "REGISTERED",
                      "extra": [
                          {"label": "Hall", "value": "Block A"},
                          {"label": "Payment Token", "value": "must-not-leave"}
                      ]}],
            "fetched_at_unix": FETCHED,
        }),
    );
    let snapshot = core(&dir).exam_schedule().expect("exams");
    assert_eq!(snapshot.data["exams"][0]["registration_kind"], "Re-Medial");
    assert_eq!(
        snapshot.data["registration_rows"][0]["status"],
        "REGISTERED"
    );
    assert_eq!(
        snapshot.data["registration_rows"][0]["extra"],
        json!([{"label": "Hall", "value": "Block A"}]),
        "credential/payment-shaped extra labels are dropped"
    );
}

#[test]
fn results_admit_placements_read_real_envelopes() {
    let dir = data_dir("misc-pages");
    seed_real(
        &dir,
        &format!("{TERM_DIR}/results.json"),
        "results",
        1,
        true,
        json!({
            "semester": "Sem 5", "session": "2026-27", "courses": [],
            "sgpa": null, "cgpa": null, "fetched_at_unix": FETCHED,
        }),
    );
    let results = core(&dir).results().expect("results");
    assert_eq!(
        results.data["published"], false,
        "present-but-empty is honest"
    );
    assert_eq!(results.data["courses"], json!([]));
    assert_eq!(results.data["summaries"], json!([]));
    assert_eq!(results.data["sgpa"], Value::Null);
    assert_eq!(results.data["cgpa"], Value::Null);

    // Published: per-semester summary rows as printed (the real
    // tab has no per-course rows), top-level sgpa/cgpa mirroring
    // the last row, absent figures staying null.
    seed_real(
        &dir,
        &format!("{TERM_DIR}/results.json"),
        "results",
        1,
        true,
        json!({
            "semester": "Sem 5", "session": "2026-27", "courses": [],
            "summaries": [
                {"session": "2025-26", "section": "A",
                 "registered_courses": 6, "failed_courses": 1,
                 "registered_credits": 22.0, "earned_credits": 19.0,
                 "sgpa": 7.5, "cgpa": 7.5, "result_date": "2026-01-10"},
                {"session": "2026-27", "section": null,
                 "registered_courses": null, "failed_courses": null,
                 "registered_credits": null, "earned_credits": null,
                 "sgpa": 8.25, "cgpa": 7.9, "result_date": null}
            ],
            "sgpa": 8.25, "cgpa": 7.9, "fetched_at_unix": FETCHED,
        }),
    );
    let results = core(&dir).results().expect("published results");
    assert_eq!(results.data["published"], true);
    assert_eq!(results.data["courses"], json!([]));
    let summaries = results.data["summaries"].as_array().expect("summaries");
    assert_eq!(summaries.len(), 2);
    assert_eq!(summaries[0]["registered_courses"], 6);
    assert_eq!(summaries[0]["failed_courses"], 1);
    assert_eq!(summaries[0]["registered_credits"], 22.0);
    assert_eq!(summaries[0]["earned_credits"], 19.0);
    assert_eq!(summaries[0]["result_date"], "2026-01-10");
    assert_eq!(summaries[1]["section"], Value::Null);
    assert_eq!(summaries[1]["earned_credits"], Value::Null);
    assert_eq!(results.data["sgpa"], 8.25);
    assert_eq!(results.data["cgpa"], 7.9);

    seed_real(
        &dir,
        &format!("{TERM_DIR}/admit_card.json"),
        "admit_card",
        1,
        true,
        json!({
            "rows": [{"course_code": "2310218T",
                      "course_name": "Data Structures",
                      "exam_name": "End Semester", "seat_no": "A-42",
                      "extra": [{"label": "Secret", "value": "must-not-leave"}]}],
            "download_available": true,
            "fetched_at_unix": FETCHED,
        }),
    );
    let admit = core(&dir).admit_card_status().expect("admit card");
    assert_eq!(admit.data["download_available"], true);
    assert_eq!(admit.data["rows"][0]["seat_no"], "A-42");
    assert!(
        !admit.data.to_string().contains("must-not-leave"),
        "admit-card extra columns are withheld"
    );

    seed_real(
        &dir,
        "placement.json",
        "placement",
        1,
        false,
        json!({
            "drives": [{"company": "Example Corp", "date": "2026-02-10",
                        "salary": "Demo", "eligibility": "Sem 5",
                        "degree_branch": "B.Tech CSE"}],
            "fetched_at_unix": FETCHED,
        }),
    );
    let placements = core(&dir).placements().expect("placements");
    assert_eq!(placements.data["drives"][0]["company"], "Example Corp");
}

#[test]
fn demo_namespace_is_disclosed_as_demo_everywhere() {
    let dir = data_dir("demo-namespace");
    seed(
        &dir,
        "demo",
        &format!("{TERM_DIR}/attendance.json"),
        "attendance",
        1,
        true,
        FETCHED,
        attendance_payload(),
    );
    let demo_core = core(&dir).with_namespace(CacheNamespace::Demo);
    assert!(demo_core.is_mock());
    let snapshot = demo_core.attendance().expect("demo attendance");
    assert_eq!(snapshot.data["demo"], true);
    assert_eq!(snapshot.freshness.source, mmate_mcp::core::DataSource::Mock);

    // The real namespace does not see demo envelopes, and vice versa.
    assert_eq!(
        core(&dir).attendance().expect_err("real ns empty").kind(),
        "cache_unavailable"
    );

    // initialize discloses demo mode before any tool call.
    let mut server = Server::new(demo_core, ConsentGate::demo_allow_all());
    let init = rpc(&mut server, initialize_message());
    let instructions = init["result"]["instructions"]
        .as_str()
        .expect("instructions");
    assert!(instructions.contains("DEMO MODE"), "{instructions}");
}

fn initialize_message() -> Value {
    json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {"protocolVersion": "2025-06-18", "capabilities": {},
                   "clientInfo": {"name": "test-client", "version": "0"}}
    })
}

fn rpc<C: CoreData>(server: &mut Server<C>, message: Value) -> Value {
    let line = server
        .handle_line(&message.to_string())
        .expect("request must get a response");
    serde_json::from_str(&line).expect("response must be JSON")
}

#[test]
fn server_over_cache_core_end_to_end_with_consent() {
    let dir = data_dir("server-e2e");
    seed_attendance(&dir);
    let mut consent = ConsentGate::deny_all();
    consent.grant("test-client", Scope::Read);
    let mut server = Server::new(core(&dir), consent);

    let init = rpc(&mut server, initialize_message());
    let instructions = init["result"]["instructions"]
        .as_str()
        .expect("instructions");
    assert!(!instructions.contains("DEMO MODE"), "{instructions}");
    assert!(instructions.contains("cache_unavailable"), "{instructions}");
    assert!(instructions.contains("no payment tool"), "{instructions}");

    let response = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
               "params": {"name": "attendance", "arguments": {}}}),
    );
    let structured = &response["result"]["structuredContent"];
    assert_eq!(response["result"]["isError"], false, "{response}");
    assert_eq!(structured["freshness"]["source"], "cache");
    assert_eq!(structured["data"]["summary"]["total"], 72);
    assert!(structured["data"].get("demo").is_none());

    // An unsynced page over the wire is a structured tool error,
    // never empty data.
    let response = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
               "params": {"name": "results", "arguments": {}}}),
    );
    assert_eq!(response["result"]["isError"], true, "{response}");
    assert_eq!(
        response["result"]["structuredContent"]["error"]["kind"],
        "cache_unavailable"
    );
}

#[test]
fn server_without_consent_denies_cache_reads() {
    let dir = data_dir("server-denied");
    seed_attendance(&dir);
    let mut server = Server::new(core(&dir), ConsentGate::deny_all());
    rpc(&mut server, initialize_message());
    let response = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
               "params": {"name": "attendance", "arguments": {}}}),
    );
    assert_eq!(response["result"]["isError"], true, "{response}");
    assert_eq!(
        response["result"]["structuredContent"]["error"]["kind"],
        "consent_required"
    );
    assert!(
        !response.to_string().contains("Data Structures"),
        "denied call leaks no payload"
    );
}

// --- Shard 58 regressions -------------------------------------------------

#[test]
fn duplicate_or_unnamed_history_popups_are_refused_not_double_counted() {
    // Two files claiming the same course used to aggregate both,
    // double-counting that course's history.
    let dir = data_dir("history-duplicate");
    seed_history_popup(
        &dir,
        "2310218T",
        json!([{"date": "2026-01-05", "slot": "09:00-10:00",
                "session_type": "Theory", "status": "Present",
                "label": "PRESENT"}]),
    );
    seed_real(
        &dir,
        &format!("{TERM_DIR}/attendance_history/COPY.json"),
        "attendance_history",
        1,
        true,
        json!({
            "course_code": "2310218T",
            "course_name": null,
            "entries": [{"date": "2026-01-05", "slot": "09:00-10:00",
                         "session_type": "Theory", "status": "Present",
                         "label": "PRESENT"}],
            "fetched_at_unix": FETCHED,
        }),
    );
    assert_eq!(
        core(&dir)
            .attendance_history(&AttendanceHistoryArgs::default())
            .expect_err("duplicate popup")
            .kind(),
        "cache_unavailable"
    );
}

#[test]
fn history_orders_by_slot_time_and_raw_dates_keep_erp_order_last() {
    // Lexicographic slot order put 9:00 ahead of 10:00 as "newest",
    // and a raw/impossible date sorted as a fake year.
    let dir = data_dir("history-order");
    seed_history_popup(
        &dir,
        "2310218T",
        json!([
            {"date": "06/01/2026", "slot": "12:00-13:00",
             "session_type": "Theory", "status": "Present", "label": "PRESENT"},
            {"date": "2026-01-06", "slot": "9:00-10:00",
             "session_type": "Theory", "status": "Present", "label": "PRESENT"},
            {"date": "2026-99-99", "slot": "12:00-13:00",
             "session_type": "Theory", "status": "Absent", "label": "ABSENT"},
            {"date": "2026-01-06", "slot": "10:00-11:00",
             "session_type": "Theory", "status": "Od", "label": "OD"}
        ]),
    );
    let snapshot = core(&dir)
        .attendance_history(&AttendanceHistoryArgs::default())
        .expect("history");
    let entries = snapshot.data["entries"].as_array().expect("entries");
    let order: Vec<(&str, &str)> = entries
        .iter()
        .map(|entry| {
            (
                entry["date"].as_str().expect("date"),
                entry["slot"].as_str().expect("slot"),
            )
        })
        .collect();
    assert_eq!(
        order,
        [
            ("2026-01-06", "10:00-11:00"),
            ("2026-01-06", "9:00-10:00"),
            ("06/01/2026", "12:00-13:00"),
            ("2026-99-99", "12:00-13:00"),
        ]
    );
}

#[test]
fn joined_course_name_stamp_folds_into_timetable_freshness() {
    // The timetable envelope is fresh, but the joined course names
    // come from a Course Registered envelope two days old (past its
    // one-day TTL): the merged answer must stamp the oldest input
    // and flag stale, not ride under the timetable's fresh stamp.
    let dir = data_dir("timetable-join-stale");
    seed_timetable_and_courses(&dir);
    seed(
        &dir,
        "real",
        &format!("{TERM_DIR}/course_registered.json"),
        "course_registered",
        1,
        true,
        NOW - 2 * 86_400,
        json!({
            "session": "2026-27",
            "semester": "Sem 5",
            "courses": [
                {"course_code": "2310218T",
                 "course_name": "Data Structures", "credits": 4.0,
                 "is_audit": false, "is_honor": false,
                 "is_backlog": false, "course_type": "Theory",
                 "session": "2026-27", "semester": "Sem 5"}
            ],
            "registration_slip_available": true,
            "fetched_at_unix": NOW - 2 * 86_400,
        }),
    );
    let snapshot = core(&dir).timetable().expect("timetable");
    assert_eq!(snapshot.data["slots"][0]["course_name"], "Data Structures");
    assert!(snapshot.freshness.stale, "joined name is past its TTL");
    assert_eq!(
        snapshot.freshness.fetched_at_unix,
        Some((NOW - 2 * 86_400) as i64),
        "oldest merged input stamps the answer"
    );
    assert_eq!(snapshot.freshness.age_seconds, Some(2 * 86_400));
}

#[test]
fn timetable_orders_by_label_time_when_start_min_is_absent() {
    // With start_min null, lexicographic label order put the 9:00
    // slot after 10:00 on the same weekday.
    let dir = data_dir("timetable-null-start");
    seed_real(
        &dir,
        &format!("{TERM_DIR}/timetable.json"),
        "timetable",
        1,
        true,
        json!({
            "semester": "Sem 5",
            "session": "2026-27",
            "slots": [
                {"weekday": "Thu", "slot_label": "10:00-11:00",
                 "start_min": null, "end_min": null,
                 "course_code": "2310218L", "course_name": null,
                 "faculty": null, "room": null},
                {"weekday": "Thu", "slot_label": "9:00-10:00",
                 "start_min": null, "end_min": null,
                 "course_code": "2310218T", "course_name": null,
                 "faculty": null, "room": null}
            ],
            "fetched_at_unix": FETCHED,
        }),
    );
    let snapshot = core(&dir).timetable().expect("timetable");
    let slots = snapshot.data["slots"].as_array().expect("slots");
    assert_eq!(slots[0]["slot_label"], "9:00-10:00");
    assert_eq!(slots[1]["slot_label"], "10:00-11:00");
    // The derived today view (Thursday at NOW) orders the same way.
    let today = core(&dir).today_classes().expect("today");
    let classes = today.data["classes"].as_array().expect("classes");
    assert_eq!(classes[0]["slot_label"], "9:00-10:00");
}

// --- Shard 58 round-3 regressions ------------------------------------------

#[cfg(unix)]
#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "tests seed cache fixtures on disk; the crate itself is read-only"
)]
fn symlinked_envelope_is_refused_not_served_as_real() {
    // `erp-pages/real/.../attendance.json` linked at the demo
    // tree's envelope served demo data as real (and a FIFO at
    // that path would hang the read forever): only a regular
    // file under real directories is read.
    let dir = data_dir("symlink-envelope");
    seed(
        &dir,
        "demo",
        &format!("{TERM_DIR}/attendance.json"),
        "attendance",
        1,
        true,
        FETCHED,
        attendance_payload(),
    );
    let real_file = dir
        .join("erp-pages/real")
        .join(TERM_DIR)
        .join("attendance.json");
    if let Some(parent) = real_file.parent() {
        std::fs::create_dir_all(parent).expect("create real term dir");
    }
    let demo_file = dir
        .join("erp-pages/demo")
        .join(TERM_DIR)
        .join("attendance.json");
    std::os::unix::fs::symlink(&demo_file, &real_file).expect("symlink envelope");
    assert_eq!(
        core(&dir)
            .attendance()
            .expect_err("symlinked envelope")
            .kind(),
        "cache_unavailable"
    );

    // A symlinked intermediate directory is refused the same way.
    let dir = data_dir("symlink-dir");
    seed(
        &dir,
        "demo",
        &format!("{TERM_DIR}/attendance.json"),
        "attendance",
        1,
        true,
        FETCHED,
        attendance_payload(),
    );
    std::fs::create_dir_all(dir.join("erp-pages")).expect("create cache root");
    std::os::unix::fs::symlink(dir.join("erp-pages/demo"), dir.join("erp-pages/real"))
        .expect("symlink namespace dir");
    assert_eq!(
        core(&dir)
            .attendance()
            .expect_err("symlinked namespace")
            .kind(),
        "cache_unavailable"
    );
}

#[test]
fn cache_core_debug_never_carries_the_data_dir() {
    let dir = data_dir("debug-redacted");
    let debug = format!("{:?}", core(&dir));
    assert!(
        !debug.contains(&dir.to_string_lossy().into_owned()),
        "{debug}"
    );
    assert!(debug.contains("<redacted>"), "{debug}");
}

// --- Owner-manifest verification (isolation audit) -------------------------
//
// The MCP reader knows no username: it binds every envelope to
// the owner stamp in the app's current-term record
// (`erp-pages/<namespace>/current-term.json`). Another student's
// envelope, an unstamped orphan, and a missing/unstamped/corrupt
// manifest are all `cache_unavailable` — never served, never
// replaced by mock data, and the stamp never rides an error.

#[test]
fn another_students_and_unstamped_envelopes_are_unavailable() {
    // Term-scoped page stamped for another student, under this
    // student's manifest (the failed-teardown orphan shape).
    let dir = data_dir("owner-mismatch");
    seed_owned(
        &dir,
        "real",
        &format!("{TERM_DIR}/attendance.json"),
        "attendance",
        1,
        true,
        FETCHED,
        attendance_payload(),
        Some(OTHER_OWNER),
    );
    let error = core(&dir).attendance().expect_err("other student's cache");
    assert_eq!(error.kind(), "cache_unavailable");
    assert!(
        !error.message().contains(OWNER) && !error.message().contains(OTHER_OWNER),
        "stamp never echoed: {error}"
    );

    // Unstamped envelope (written before owner stamping): refused
    // the same way, not grandfathered in.
    let dir = data_dir("owner-unstamped-envelope");
    seed_owned(
        &dir,
        "real",
        &format!("{TERM_DIR}/attendance.json"),
        "attendance",
        1,
        true,
        FETCHED,
        attendance_payload(),
        None,
    );
    assert_eq!(
        core(&dir)
            .attendance()
            .expect_err("unstamped envelope")
            .kind(),
        "cache_unavailable"
    );

    // Global pages bind too: fees stay read-only *and*
    // owner-verified — another student's ledger is unavailable,
    // not displayed.
    let dir = data_dir("owner-mismatch-fees");
    seed_owned(
        &dir,
        "real",
        "fees.json",
        "fees",
        2,
        false,
        FETCHED,
        json!({"kind": "Academic", "rows": [], "installments": [],
               "fetched_at_unix": FETCHED}),
        Some(OTHER_OWNER),
    );
    assert_eq!(
        core(&dir)
            .fees_readonly()
            .expect_err("other student's fees")
            .kind(),
        "cache_unavailable"
    );
}

#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "tests seed cache fixtures on disk; the crate itself is read-only"
)]
fn absent_manifest_binds_to_envelope_stamp_unstamped_or_corrupt_refuses() {
    let dir = data_dir("owner-manifest");
    seed_attendance(&dir);
    // The seeded manifest + matching envelope reads normally.
    core(&dir).attendance().expect("verified cache reads");

    let manifest = dir.join("erp-pages/real/current-term.json");

    // Manifest deleted (discovery has not labelled the term
    // yet, or teardown removed the record): the envelope binds
    // to its own well-formed owner stamp and stays readable —
    // the term/manifest is a label, never a gate. A manifest
    // that exists but vouches for nobody still refuses below.
    std::fs::remove_file(&manifest).expect("remove manifest");
    core(&dir)
        .attendance()
        .expect("absent manifest binds to the envelope stamp");

    // Unstamped manifest (pre-stamping record): vouches for
    // nobody, even though the envelope is stamped.
    seed_manifest(&dir, "real", None);
    assert_eq!(
        core(&dir)
            .attendance()
            .expect_err("unstamped manifest")
            .kind(),
        "cache_unavailable"
    );

    // Corrupt, wrong-version, malformed-stamp and oversize
    // manifests refuse identically.
    for raw in [
        "{not json".to_string(),
        json!({"version": 2, "session": "2026-27", "semester": "Sem 5",
               "owner": OWNER})
        .to_string(),
        json!({"version": 1, "session": "2026-27", "semester": "Sem 5",
               "owner": "STUDENT1"})
        .to_string(),
        "x".repeat(4096),
    ] {
        write_file(&manifest, &raw);
        assert_eq!(
            core(&dir).attendance().expect_err("bad manifest").kind(),
            "cache_unavailable",
            "{raw}"
        );
    }

    // Restoring the app's stamped record restores the read: the
    // refusal was the verification, not the envelope.
    seed_manifest(&dir, "real", Some(OWNER));
    core(&dir).attendance().expect("re-verified cache reads");
}

#[test]
fn student_switch_manifest_isolates_the_previous_students_cache() {
    // Student A synced; the manifest and envelopes carry A's
    // stamp and read normally.
    let dir = data_dir("owner-switch");
    seed_attendance(&dir);
    core(&dir).attendance().expect("student A reads");

    // Student B signs in and the app stores B's current term,
    // but A's envelopes survive (failed teardown): B's manifest
    // must not vouch for A's attendance.
    seed_manifest(&dir, "real", Some(OTHER_OWNER));
    assert_eq!(
        core(&dir)
            .attendance()
            .expect_err("A's envelope under B's manifest")
            .kind(),
        "cache_unavailable"
    );

    // B syncs: B's envelope under B's manifest reads again.
    seed_owned(
        &dir,
        "real",
        &format!("{TERM_DIR}/attendance.json"),
        "attendance",
        1,
        true,
        FETCHED,
        attendance_payload(),
        Some(OTHER_OWNER),
    );
    // seed_owned re-seeds the fixture manifest for OWNER; the
    // app's record for B is the one that must stand.
    seed_manifest(&dir, "real", Some(OTHER_OWNER));
    core(&dir).attendance().expect("student B reads own cache");
}

#[test]
fn owner_mismatch_in_a_popup_fails_the_whole_history() {
    // One course popup is this student's, the other is an orphan
    // from the previous student: aggregating only the verified
    // half would present partial history as complete.
    let dir = data_dir("owner-popup");
    seed_history_popup(&dir, "2310218T", json!([]));
    seed_owned(
        &dir,
        "real",
        &format!("{TERM_DIR}/attendance_history/2310218L.json"),
        "attendance_history",
        1,
        true,
        FETCHED,
        json!({
            "course_code": "2310218L",
            "course_name": null,
            "entries": [],
            "fetched_at_unix": FETCHED,
        }),
        Some(OTHER_OWNER),
    );
    assert_eq!(
        core(&dir)
            .attendance_history(&AttendanceHistoryArgs::default())
            .expect_err("other student's popup")
            .kind(),
        "cache_unavailable"
    );
    // The filtered read of the orphan popup refuses too, while
    // this student's own popup still answers.
    assert_eq!(
        core(&dir)
            .attendance_history(&AttendanceHistoryArgs {
                course_code: Some("2310218L".to_string()),
                limit: None,
            })
            .expect_err("filtered orphan popup")
            .kind(),
        "cache_unavailable"
    );
    core(&dir)
        .attendance_history(&AttendanceHistoryArgs {
            course_code: Some("2310218T".to_string()),
            limit: None,
        })
        .expect("own popup reads");
}

#[cfg(unix)]
#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "tests seed cache fixtures on disk; the crate itself is read-only"
)]
fn symlinked_manifest_is_refused_not_followed() {
    // A manifest linked in from the demo tree would vouch for
    // the demo owner over real envelopes: refused, not followed.
    let dir = data_dir("owner-manifest-symlink");
    seed_attendance(&dir);
    seed_manifest(&dir, "demo", Some(OWNER));
    let manifest = dir.join("erp-pages/real/current-term.json");
    std::fs::remove_file(&manifest).expect("remove real manifest");
    std::os::unix::fs::symlink(dir.join("erp-pages/demo/current-term.json"), &manifest)
        .expect("symlink manifest");
    assert_eq!(
        core(&dir)
            .attendance()
            .expect_err("symlinked manifest")
            .kind(),
        "cache_unavailable"
    );
}
