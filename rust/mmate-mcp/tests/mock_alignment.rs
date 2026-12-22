//! Mock-data honesty + `erp-proto` shape alignment (Phase N prep).
//!
//! The cache core decodes the typed `erp-proto` payloads directly
//! (see `src/cache_core.rs`); the mock mirrors those parser types by
//! field name, and alignment is pinned here: exact key sets per
//! tool. If an `erp-proto` type gains/renames a field, update the
//! mock, the cache core's whitelist emission and this file together
//! — a client built against the mock must never be trained on
//! shapes the real core will not emit. Deliberate divergences are
//! listed in `src/core.rs` module docs.

use mmate_mcp::tools::TOOL_NAMES;
use mmate_mcp::{ConsentGate, MockCore, Server};
use serde_json::{Value, json};

fn rpc(server: &mut Server<MockCore>, message: Value) -> Value {
    let line = server
        .handle_line(&message.to_string())
        .expect("request must get a response");
    serde_json::from_str(&line).expect("response must be JSON")
}

fn demo_server() -> (Server<MockCore>, Value) {
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    let init = rpc(
        &mut server,
        json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": "2025-06-18", "capabilities": {},
                       "clientInfo": {"name": "test-client", "version": "0"}}
        }),
    );
    (server, init)
}

fn data(server: &mut Server<MockCore>, name: &str) -> Value {
    let response = rpc(
        server,
        json!({
            "jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": {"name": name, "arguments": {}}
        }),
    );
    assert_eq!(response["result"]["isError"], false, "{name}: {response}");
    response["result"]["structuredContent"]["data"].clone()
}

fn keys(value: &Value) -> Vec<&str> {
    let mut keys: Vec<&str> = value
        .as_object()
        .expect("object")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    keys
}

fn all_keys(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, nested) in map {
                out.push(key.clone());
                all_keys(nested, out);
            }
        }
        Value::Array(items) => {
            for item in items {
                all_keys(item, out);
            }
        }
        _ => {}
    }
}

#[test]
fn initialize_discloses_demo_mode_before_any_tool_call() {
    let (_server, init) = demo_server();
    let instructions = init["result"]["instructions"]
        .as_str()
        .expect("instructions");
    assert!(
        instructions.contains("DEMO MODE"),
        "mock core disclosed at initialize: {instructions}"
    );
    assert!(
        instructions.contains("invented mock data, not ERP data"),
        "{instructions}"
    );
    assert!(instructions.contains("no payment tool"), "{instructions}");
}

#[test]
fn mock_marking_is_triple_and_consistent() {
    // In-band demo flag, freshness source, and warning — plus the
    // text content (what a transcript shows) carrying the same
    // marking, and no faked fetch time for invented data.
    let (mut server, _init) = demo_server();
    for name in TOOL_NAMES {
        let response = rpc(
            &mut server,
            json!({
                "jsonrpc": "2.0", "id": 2, "method": "tools/call",
                "params": {"name": name, "arguments": {}}
            }),
        );
        let result = &response["result"];
        let structured = &result["structuredContent"];
        assert_eq!(structured["data"]["demo"], true, "{name}");
        assert_eq!(structured["freshness"]["source"], "mock", "{name}");
        assert_eq!(
            structured["freshness"]["fetched_at_unix"],
            Value::Null,
            "{name}: mock data has no fetch time to fake"
        );
        assert_eq!(
            structured["freshness"]["age_seconds"],
            Value::Null,
            "{name}"
        );
        assert_eq!(structured["freshness"]["stale"], false, "{name}");
        let kinds: Vec<&str> = structured["warnings"]
            .as_array()
            .expect("warnings")
            .iter()
            .map(|warning| warning["kind"].as_str().expect("kind"))
            .collect();
        assert!(kinds.contains(&"demo_data"), "{name}: {kinds:?}");
        let text = result["content"][0]["text"].as_str().expect("text");
        assert!(text.contains("\"demo\":true"), "{name}: {text}");
        assert!(text.contains("demo_data"), "{name}: {text}");
    }
}

#[test]
fn mock_shapes_mirror_erp_proto_field_names() {
    let (mut server, _init) = demo_server();

    // AttendanceData / AttendanceSummary / AttendanceCourse.
    let attendance = data(&mut server, "attendance");
    assert_eq!(
        keys(&attendance),
        [
            "courses",
            "demo",
            "semester",
            "session",
            "summary",
            "threshold_note"
        ]
    );
    assert_eq!(
        keys(&attendance["summary"]),
        ["absent", "od", "percent", "present", "total"]
    );
    let courses = attendance["courses"].as_array().expect("courses");
    assert_eq!(courses.len(), 2);
    for course in courses {
        assert_eq!(
            keys(course),
            [
                "classes_absent",
                "classes_od",
                "classes_present",
                "classes_total",
                "component",
                "course_code",
                "course_name",
                "course_type",
                "erp_percent",
                "faculty_name",
                "history"
            ]
        );
        assert!(
            course["course_code"]
                .as_str()
                .is_some_and(|code| code.starts_with("DEMO")),
            "invented course codes only: {course}"
        );
        // Counts add up, as the real parser's consistency check
        // expects: `classes_od` is an Option (shape B prints it,
        // shape A does not), so a null contributes no printed OD
        // count — it is not a printed 0.
        let total = course["classes_total"].as_u64().expect("total");
        let parts = course["classes_present"].as_u64().expect("present")
            + course["classes_absent"].as_u64().expect("absent")
            + course["classes_od"].as_u64().unwrap_or(0);
        assert_eq!(total, parts, "{course}");
    }
    assert_eq!(courses[0]["course_type"], "Theory");
    assert_eq!(courses[1]["course_type"], "Lab");
    // Shape A row: component/faculty printed, per-subject OD absent.
    assert_eq!(courses[0]["component"], "Demo Component");
    assert_eq!(courses[0]["faculty_name"], "Demo Faculty");
    assert_eq!(courses[0]["classes_od"], Value::Null);
    // Shape B row: no component/faculty columns, printed OD 0 stays 0.
    assert_eq!(courses[1]["component"], Value::Null);
    assert_eq!(courses[1]["faculty_name"], Value::Null);
    assert_eq!(courses[1]["classes_od"], 0);

    // AttendanceEntry (+ aggregate course_code; see core.rs docs).
    let history = data(&mut server, "attendance_history");
    assert_eq!(keys(&history), ["demo", "entries"]);
    let entries = history["entries"].as_array().expect("entries");
    assert_eq!(entries.len(), 3);
    let mut dates: Vec<&str> = Vec::new();
    for entry in entries {
        assert_eq!(
            keys(entry),
            [
                "course_code",
                "date",
                "label",
                "session_type",
                "slot",
                "status"
            ]
        );
        // Enum serialised form beside the ERP's printed label.
        assert!(
            matches!(
                (entry["status"].as_str(), entry["label"].as_str()),
                (Some("Present"), Some("PRESENT"))
                    | (Some("Absent"), Some("ABSENT"))
                    | (Some("Od"), Some("OD"))
            ),
            "{entry}"
        );
        dates.push(entry["date"].as_str().expect("date"));
    }
    let mut newest_first = dates.clone();
    newest_first.sort_unstable_by(|a, b| b.cmp(a));
    assert_eq!(dates, newest_first, "newest first");

    // TimetableData / TimetableSlot; faculty/room explicit nulls.
    let timetable = data(&mut server, "timetable");
    assert_eq!(
        keys(&timetable),
        ["demo", "note", "semester", "session", "slots"]
    );
    for slot in timetable["slots"].as_array().expect("slots") {
        assert_eq!(
            keys(slot),
            [
                "course_code",
                "course_name",
                "end_min",
                "faculty",
                "room",
                "slot_label",
                "start_min",
                "weekday"
            ]
        );
        assert_eq!(slot["weekday"], "Mon");
        assert_eq!(slot["faculty"], Value::Null);
        assert_eq!(slot["room"], Value::Null);
        assert!(
            slot["start_min"].as_u64().expect("start") < slot["end_min"].as_u64().expect("end")
        );
    }

    // TodayTimetableEntry (+ documented course_name join).
    let today = data(&mut server, "today_classes");
    assert_eq!(keys(&today), ["classes", "demo", "note"]);
    assert_eq!(
        keys(&today["classes"][0]),
        ["course_code", "course_name", "slot_label"]
    );

    // InternalMarksData / InternalMarksCourse / InternalMarkComponent.
    let marks = data(&mut server, "internal_marks");
    assert_eq!(
        keys(&marks),
        ["courses", "demo", "note", "semester", "session"]
    );
    assert_eq!(
        keys(&marks["courses"][0]),
        ["components", "course_code", "course_name", "obtained"]
    );
    assert_eq!(
        keys(&marks["courses"][0]["components"][0]),
        ["assessment_type", "max", "obtained"]
    );

    // ResultData / ResultSummary: the real tab prints per-semester
    // summaries, no per-course rows; top-level sgpa/cgpa mirror the
    // last summary. The demo row is invented and demo-labelled.
    let results = data(&mut server, "results");
    assert_eq!(
        keys(&results),
        [
            "cgpa",
            "courses",
            "demo",
            "note",
            "published",
            "semester",
            "session",
            "sgpa",
            "summaries"
        ]
    );
    assert_eq!(results["courses"], json!([]));
    let summaries = results["summaries"].as_array().expect("summaries");
    assert_eq!(summaries.len(), 1);
    assert_eq!(
        keys(&summaries[0]),
        [
            "cgpa",
            "earned_credits",
            "failed_courses",
            "registered_courses",
            "registered_credits",
            "result_date",
            "section",
            "session",
            "sgpa"
        ]
    );
    assert_eq!(results["sgpa"], summaries[0]["sgpa"]);
    assert_eq!(results["cgpa"], summaries[0]["cgpa"]);
    assert_eq!(results["published"], true);

    // FeeStatus / FeeRow per ledger; hostel null until verified.
    let fees = data(&mut server, "fees_readonly");
    assert_eq!(
        keys(&fees),
        ["academic", "demo", "hostel", "hostel_note", "note"]
    );
    assert_eq!(keys(&fees["academic"]), ["installments", "kind", "rows"]);
    assert_eq!(fees["academic"]["kind"], "Academic");
    assert_eq!(fees["academic"]["installments"], json!([]));
    let row = &fees["academic"]["rows"][0];
    assert_eq!(
        keys(row),
        [
            "applied_paise",
            "cancelled",
            "category",
            "excess_paise",
            "outstanding_paise",
            "paid_paise",
            "receipt_date",
            "receipt_no",
            "semester",
            "year"
        ]
    );
    assert_eq!(
        row["applied_paise"].as_i64().expect("applied"),
        row["paid_paise"].as_i64().expect("paid")
            + row["outstanding_paise"].as_i64().expect("outstanding")
    );
    // Receipt columns ride along verbatim (shape A); receipt_no is
    // printed text, never a link, and the row is not cancelled.
    assert_eq!(row["receipt_date"], "2026-01-05");
    assert_eq!(row["receipt_no"], "DEMO-RCPT-1");
    // Every mock row, not just the first: a cancelled row is void
    // and must never ride in the demo payload as a countable row.
    for row in fees["academic"]["rows"].as_array().expect("rows") {
        assert_eq!(row["cancelled"], "NO", "{row}");
    }
    assert_eq!(fees["hostel"], Value::Null);

    // Notice / NoticeAttachment; session href dropped to url: null.
    let notices = data(&mut server, "notices");
    assert_eq!(keys(&notices), ["demo", "note", "notices"]);
    let items = notices["notices"].as_array().expect("notices");
    for notice in items {
        assert_eq!(
            keys(notice),
            [
                "attachment",
                "body",
                "category",
                "date",
                "expires_on",
                "id",
                "source",
                "title"
            ]
        );
    }
    assert_eq!(keys(&items[0]["attachment"]), ["label", "url"]);
    assert_eq!(items[0]["attachment"]["url"], Value::Null);
    assert!(
        items[0]["date"].as_str().expect("date") > items[1]["date"].as_str().expect("date"),
        "newest first"
    );

    // ExamScheduleData / ExamSlot + ExamRegistrationRow merge.
    let exams = data(&mut server, "exam_schedule");
    assert_eq!(
        keys(&exams),
        ["demo", "exams", "registration_rows", "semester"]
    );
    assert_eq!(
        keys(&exams["exams"][0]),
        [
            "course_code",
            "course_name",
            "date",
            "end_min",
            "registration_kind",
            "semester",
            "slot_label",
            "start_min"
        ]
    );
    assert_eq!(exams["exams"][0]["registration_kind"], "Regular");
    assert_eq!(
        keys(&exams["registration_rows"][0]),
        ["course_code", "course_name", "extra", "semester", "status"]
    );

    // AdmitCardData: seat numbers ride on rows[].seat_no only.
    let admit = data(&mut server, "admit_card_status");
    assert_eq!(keys(&admit), ["demo", "download_available", "note", "rows"]);
    assert_eq!(admit["download_available"], false);
    assert_eq!(admit["rows"], json!([]));

    // CourseRegisteredData / RegisteredCourse.
    let courses = data(&mut server, "courses");
    assert_eq!(
        keys(&courses),
        [
            "courses",
            "demo",
            "registration_slip_available",
            "semester",
            "session"
        ]
    );
    for course in courses["courses"].as_array().expect("courses") {
        assert_eq!(
            keys(course),
            [
                "course_code",
                "course_name",
                "course_status",
                "course_type",
                "credits",
                "exam_type",
                "is_audit",
                "is_backlog",
                "is_honor",
                "registration_type",
                "section",
                "semester",
                "session"
            ]
        );
    }
    // Real-tab columns verbatim when printed, null when not.
    let registered = courses["courses"].as_array().expect("courses");
    assert_eq!(registered[0]["section"], "Demo Section");
    assert_eq!(registered[0]["course_status"], "Registered");
    assert_eq!(registered[0]["exam_type"], "Demo Exam Type");
    assert_eq!(registered[0]["registration_type"], "Regular");
    for field in ["section", "course_status", "exam_type", "registration_type"] {
        assert_eq!(registered[1][field], Value::Null, "{field}");
    }

    // Profile: redacted subset of StudentProfile, by design.
    let profile = data(&mut server, "profile");
    assert_eq!(
        keys(&profile),
        ["branch", "demo", "name", "note", "redacted", "semester"]
    );
    for withheld in [
        "prn",
        "email",
        "phone",
        "division",
        "batch",
        "extra",
        "address",
        "programme",
    ] {
        assert!(
            profile.get(withheld).is_none(),
            "profile exposes {withheld}"
        );
    }

    // PlacementData / PlacementDrive; HolidaysData / Holiday.
    let placements = data(&mut server, "placements");
    assert_eq!(keys(&placements), ["demo", "drives", "note"]);
    assert_eq!(
        keys(&placements["drives"][0]),
        ["company", "date", "degree_branch", "eligibility", "salary"]
    );
    let holidays = data(&mut server, "holidays");
    assert_eq!(keys(&holidays), ["demo", "holidays"]);
    assert_eq!(keys(&holidays["holidays"][0]), ["date", "day", "title"]);

    // The freshness envelope owns fetched_at_unix; no payload
    // duplicates (or fakes) it inside data.
    let (mut server, _init) = demo_server();
    for name in TOOL_NAMES {
        let payload = data(&mut server, name);
        let mut found = Vec::new();
        all_keys(&payload, &mut found);
        assert!(
            !found.iter().any(|key| key == "fetched_at_unix"),
            "{name} duplicates fetched_at_unix inside data"
        );
    }
}

#[test]
fn fees_tool_description_states_cancelled_void_and_no_payment() {
    // The description is the instruction an AI client totals fees
    // by: if the cancelled-void / no-payment wording regresses,
    // a cancelled row gets counted and a payment gets implied.
    let (mut server, _init) = demo_server();
    let listed = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list"}),
    );
    let fees = listed["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .find(|tool| tool["name"] == "fees_readonly")
        .expect("fees_readonly tool");
    let description = fees["description"].as_str().expect("description");
    assert!(
        description.contains("cancelled YES is void"),
        "{description}"
    );
    assert!(description.contains("no payment"), "{description}");
}

#[test]
fn no_payload_carries_a_payment_or_credential_surface() {
    // Recursive key scan over every tool: no payment action/link/
    // gateway field and no credential field can ride inside a
    // nested row, now or after a future mock edit. (`session` is
    // the academic session label, not a session token; the exact
    // credential spellings are what must never appear.)
    let (mut server, _init) = demo_server();
    for name in TOOL_NAMES {
        let payload = data(&mut server, name);
        let mut found = Vec::new();
        all_keys(&payload, &mut found);
        for key in &found {
            let lower = key.to_lowercase();
            for banned in [
                "pay_url",
                "payment",
                "gateway",
                "upi",
                "checkout",
                "card_number",
                "password",
                "cookie",
                "token",
                "secret",
                "credential",
                "authorization",
            ] {
                assert!(
                    !lower.contains(banned),
                    "{name} payload key {key} looks like {banned}"
                );
            }
        }
        let text = payload.to_string().to_lowercase();
        for banned in ["http://", "https://", "upi", "gateway"] {
            assert!(!text.contains(banned), "{name} payload mentions {banned}");
        }
    }
}
