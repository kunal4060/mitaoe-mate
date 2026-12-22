//! Protocol + tool tests against the mock core and stub cores.
//! No network, no credentials, no real student data anywhere here.

use mmate_mcp::core::{AttendanceHistoryArgs, DataSource, Freshness, NoticesArgs};
use mmate_mcp::tools::TOOL_NAMES;
use mmate_mcp::{ConsentGate, CoreData, CoreError, MockCore, Scope, Server, Snapshot};
use serde_json::{Value, json};

fn rpc(server: &mut Server<MockCore>, message: Value) -> Value {
    let line = server
        .handle_line(&message.to_string())
        .expect("request must get a response");
    serde_json::from_str(&line).expect("response must be JSON")
}

fn demo_server() -> Server<MockCore> {
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    let init = rpc(
        &mut server,
        json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "test-client", "version": "0"}
            }
        }),
    );
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(init["result"]["serverInfo"]["name"], "mmate-mcp");
    assert!(
        server
            .handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
            .is_none(),
        "notifications get no response"
    );
    server
}

fn call(server: &mut Server<MockCore>, name: &str, arguments: Value) -> Value {
    rpc(
        server,
        json!({
            "jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": {"name": name, "arguments": arguments}
        }),
    )["result"]
        .clone()
}

#[test]
fn tool_listing_is_exactly_the_14_read_tools() {
    let mut server = demo_server();
    let listed = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list"}),
    );
    let tools = listed["result"]["tools"].as_array().expect("tools array");
    assert_eq!(tools.len(), 14);
    let names: Vec<&str> = tools
        .iter()
        .map(|tool| tool["name"].as_str().expect("tool name"))
        .collect();
    assert_eq!(names, TOOL_NAMES);
    for tool in tools {
        assert_eq!(
            tool["annotations"]["readOnlyHint"], true,
            "{}",
            tool["name"]
        );
        assert_eq!(tool["annotations"]["destructiveHint"], false);
        assert_eq!(tool["inputSchema"]["additionalProperties"], false);
        assert!(tool["description"].as_str().is_some_and(|d| !d.is_empty()));
    }
}

#[test]
fn no_payment_or_write_tool_exists() {
    // PLAN.md section 4d: no payment in app or via MCP, ever. Write
    // tools are a later phase and must not sneak into this skeleton.
    for name in TOOL_NAMES {
        for banned in ["pay", "payment", "apply", "submit", "register", "write"] {
            assert!(!name.contains(banned), "tool {name} looks like {banned}");
        }
    }
    let mut server = demo_server();
    for guessed in ["pay_fees", "make_payment", "apply_od", "submit_grievance"] {
        let response = rpc(
            &mut server,
            json!({
                "jsonrpc": "2.0", "id": 4, "method": "tools/call",
                "params": {"name": guessed, "arguments": {}}
            }),
        );
        assert_eq!(response["error"]["code"], -32602, "{guessed}");
    }
}

#[test]
fn every_tool_answers_from_the_mock_core_with_freshness() {
    let mut server = demo_server();
    for name in TOOL_NAMES {
        let result = call(&mut server, name, json!({}));
        assert_eq!(result["isError"], false, "{name}: {result}");
        let structured = &result["structuredContent"];
        assert_eq!(structured["tool"], name);
        assert_eq!(
            structured["data"]["demo"], true,
            "{name} must label demo data"
        );
        assert_eq!(structured["freshness"]["source"], "mock");
        assert_eq!(structured["warnings"][0]["kind"], "demo_data");
    }
    assert_eq!(server.audit_log().len(), 14);
    assert!(server.audit_log().iter().all(|entry| entry.outcome == "ok"));
}

#[test]
fn mock_payloads_keep_the_section_4e_limits() {
    let mut server = demo_server();

    let fees = call(&mut server, "fees_readonly", json!({}));
    let fees_text = fees.to_string().to_lowercase();
    for banned in ["pay_url", "payment_link", "gateway", "upi", "card"] {
        assert!(
            !fees_text.contains(banned),
            "fees payload mentions {banned}"
        );
    }

    let profile = call(&mut server, "profile", json!({}));
    assert_eq!(profile["structuredContent"]["data"]["redacted"], true);
    let profile_text = profile.to_string().to_lowercase();
    for banned in ["address", "disciplinary\""] {
        // The note may name what is withheld; no such field may exist.
        assert!(
            profile["structuredContent"]["data"]
                .get(banned.trim_matches('"'))
                .is_none(),
            "profile exposes {banned}: {profile_text}"
        );
    }

    let results = call(&mut server, "results", json!({}));
    // Demo summary row (labelled demo above), no per-course rows:
    // the real Result Details tab prints summaries only.
    assert_eq!(results["structuredContent"]["data"]["published"], true);
    assert_eq!(results["structuredContent"]["data"]["courses"], json!([]));
    assert_eq!(
        results["structuredContent"]["data"]["summaries"]
            .as_array()
            .expect("summaries")
            .len(),
        1
    );
}

#[test]
fn arguments_filter_and_validate() {
    let mut server = demo_server();

    let history = call(
        &mut server,
        "attendance_history",
        json!({"course_code": "DEMO101"}),
    );
    let entries = history["structuredContent"]["data"]["entries"]
        .as_array()
        .expect("entries");
    assert_eq!(entries.len(), 2);
    assert!(
        entries
            .iter()
            .all(|entry| entry["course_code"] == "DEMO101")
    );

    let notices = call(&mut server, "notices", json!({"limit": 1}));
    assert_eq!(
        notices["structuredContent"]["data"]["notices"]
            .as_array()
            .expect("notices")
            .len(),
        1
    );

    for (name, args) in [
        ("attendance", json!({"pay": true})),
        ("attendance_history", json!({"limit": 0})),
        ("attendance_history", json!({"course_code": 42})),
        ("notices", json!({"limit": 10_000})),
        ("fees_readonly", json!({"amount": 100})),
    ] {
        let result = call(&mut server, name, args);
        assert_eq!(result["isError"], true, "{name}");
        assert_eq!(
            result["structuredContent"]["error"]["kind"], "invalid_argument",
            "{name}"
        );
    }
}

#[test]
fn consent_gate_denies_by_default_and_honours_grant_revoke() {
    let mut server = Server::new(MockCore, ConsentGate::deny_all());
    rpc(
        &mut server,
        json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": "2025-06-18",
                       "capabilities": {},
                       "clientInfo": {"name": "test-client"}}
        }),
    );
    let denied = call(&mut server, "attendance", json!({}));
    assert_eq!(denied["isError"], true);
    assert_eq!(
        denied["structuredContent"]["error"]["kind"],
        "consent_required"
    );
    assert_eq!(denied["structuredContent"]["error"]["retryable"], false);

    server.consent_mut().grant("someone-else", Scope::Read);
    let still_denied = call(&mut server, "attendance", json!({}));
    assert_eq!(still_denied["isError"], true, "consent is per-client");

    server.consent_mut().grant("test-client", Scope::Read);
    assert_eq!(call(&mut server, "attendance", json!({}))["isError"], false);

    server.consent_mut().revoke_all("test-client");
    assert_eq!(call(&mut server, "attendance", json!({}))["isError"], true);

    let outcomes: Vec<&str> = server
        .audit_log()
        .iter()
        .map(|entry| entry.outcome.as_str())
        .collect();
    assert_eq!(
        outcomes,
        [
            "consent_required",
            "consent_required",
            "ok",
            "consent_required"
        ]
    );
}

/// A core that always returns the same outcome, for error-taxonomy tests.
struct StubCore(Result<Snapshot, CoreError>);

macro_rules! stub_methods {
    ($($name:ident),+ $(,)?) => {
        $(
            fn $name(&self) -> Result<Snapshot, CoreError> {
                self.0.clone()
            }
        )+
    };
}

impl CoreData for StubCore {
    stub_methods!(
        attendance,
        timetable,
        today_classes,
        internal_marks,
        results,
        fees_readonly,
        exam_schedule,
        admit_card_status,
        courses,
        profile,
        placements,
        holidays
    );

    fn attendance_history(&self, _args: &AttendanceHistoryArgs) -> Result<Snapshot, CoreError> {
        self.0.clone()
    }

    fn notices(&self, _args: &NoticesArgs) -> Result<Snapshot, CoreError> {
        self.0.clone()
    }
}

fn stub_call(outcome: Result<Snapshot, CoreError>) -> Value {
    let mut server = Server::new(StubCore(outcome), ConsentGate::demo_allow_all());
    let init = server
        .handle_line(
            &json!({
                "jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": {"protocolVersion": "2025-06-18",
                           "capabilities": {},
                           "clientInfo": {"name": "test-client"}}
            })
            .to_string(),
        )
        .expect("initialize response");
    assert!(init.contains("mmate-mcp"));
    let line = server
        .handle_line(
            &json!({
                "jsonrpc": "2.0", "id": 2, "method": "tools/call",
                "params": {"name": "attendance", "arguments": {}}
            })
            .to_string(),
        )
        .expect("call response");
    serde_json::from_str::<Value>(&line).expect("JSON")["result"].clone()
}

/// A core whose every read panics, as a parser bug on drifted ERP
/// data (or a foreign throw across the real core's seam) would.
struct PanicCore;

macro_rules! panic_methods {
    ($($name:ident),+ $(,)?) => {
        $(
            fn $name(&self) -> Result<Snapshot, CoreError> {
                panic!("core exploded")
            }
        )+
    };
}

impl CoreData for PanicCore {
    panic_methods!(
        attendance,
        timetable,
        today_classes,
        internal_marks,
        results,
        fees_readonly,
        exam_schedule,
        admit_card_status,
        courses,
        profile,
        placements,
        holidays
    );

    fn attendance_history(&self, _args: &AttendanceHistoryArgs) -> Result<Snapshot, CoreError> {
        panic!("core exploded")
    }

    fn notices(&self, _args: &NoticesArgs) -> Result<Snapshot, CoreError> {
        panic!("core exploded")
    }
}

#[test]
fn panicking_core_fails_one_call_and_is_audited_not_fatal() {
    let mut server = Server::new(PanicCore, ConsentGate::demo_allow_all());
    let init = server
        .handle_line(
            &json!({
                "jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": {"protocolVersion": "2025-06-18",
                           "capabilities": {},
                           "clientInfo": {"name": "test-client"}}
            })
            .to_string(),
        )
        .expect("initialize response");
    assert!(init.contains("mmate-mcp"));
    let line = server
        .handle_line(
            &json!({
                "jsonrpc": "2.0", "id": 2, "method": "tools/call",
                "params": {"name": "attendance", "arguments": {}}
            })
            .to_string(),
        )
        .expect("panicking call still gets a response");
    let result = serde_json::from_str::<Value>(&line).expect("JSON")["result"].clone();
    assert_eq!(result["isError"], true);
    assert_eq!(
        result["structuredContent"]["error"]["kind"], "internal",
        "panic maps to a tool error, never zeroed data: {result}"
    );
    assert!(result["structuredContent"].get("data").is_none());
    // The attempt is in the audit log with its outcome.
    assert_eq!(server.audit_log().len(), 1);
    assert_eq!(server.audit_log()[0].tool, "attendance");
    assert_eq!(server.audit_log()[0].outcome, "internal");
    // And the session survives: a later request is still served.
    let pong = server
        .handle_line(r#"{"jsonrpc":"2.0","id":3,"method":"ping"}"#)
        .expect("ping response after panic");
    assert!(pong.contains("\"result\""), "server still serving: {pong}");
}

#[test]
fn session_expired_and_drift_are_errors_never_zeroed_data() {
    let expired = stub_call(Err(CoreError::SessionExpired));
    assert_eq!(expired["isError"], true);
    assert_eq!(
        expired["structuredContent"]["error"]["kind"],
        "session_expired"
    );
    assert_eq!(expired["structuredContent"]["error"]["retryable"], false);
    assert!(expired["structuredContent"].get("data").is_none());

    let drift = stub_call(Err(CoreError::ParserDrift {
        page: "attendance".to_string(),
        detail: "subject table missing".to_string(),
    }));
    assert_eq!(drift["structuredContent"]["error"]["kind"], "parser_drift");
    assert!(drift["structuredContent"].get("data").is_none());

    let missing = stub_call(Err(CoreError::NotAvailable {
        what: "hostel fees".to_string(),
    }));
    assert_eq!(
        missing["structuredContent"]["error"]["kind"],
        "not_available"
    );
}

#[test]
fn stale_cache_is_returned_flagged_not_hidden() {
    let snapshot = Snapshot::new(
        json!({"overall_percent_printed": 82.5}),
        Freshness {
            source: DataSource::Cache,
            fetched_at_unix: Some(1_700_000_000),
            age_seconds: Some(86_400),
            stale: true,
        },
    );
    let result = stub_call(Ok(snapshot));
    assert_eq!(result["isError"], false);
    assert_eq!(result["structuredContent"]["freshness"]["stale"], true);
    assert_eq!(
        result["structuredContent"]["warnings"][0]["kind"],
        "stale_data"
    );
}

#[test]
fn missing_fetch_time_is_flagged_freshness_unknown() {
    // A non-mock snapshot with no fetch time must not be presented
    // warning-free as if it carried a freshness stamp.
    let snapshot = Snapshot::new(
        json!({"overall_percent_printed": 82.5}),
        Freshness {
            source: DataSource::Cache,
            fetched_at_unix: None,
            age_seconds: None,
            stale: false,
        },
    );
    let result = stub_call(Ok(snapshot));
    assert_eq!(result["isError"], false);
    assert_eq!(
        result["structuredContent"]["warnings"][0]["kind"],
        "freshness_unknown"
    );
}

#[test]
fn inconsistent_freshness_stamp_is_flagged_not_trusted() {
    // A fetch time in the future would read as fresh until that
    // future arrives; an age disagreeing with the fetch time means
    // one stamp is wrong. Neither may be presented warning-free.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock after epoch")
        .as_secs() as i64;
    for freshness in [
        Freshness {
            source: DataSource::Cache,
            fetched_at_unix: Some(now + 86_400),
            age_seconds: Some(0),
            stale: false,
        },
        Freshness {
            source: DataSource::Cache,
            fetched_at_unix: Some(1_700_000_000),
            age_seconds: Some(0),
            stale: false,
        },
        Freshness {
            source: DataSource::Cache,
            fetched_at_unix: Some(-1),
            age_seconds: None,
            stale: false,
        },
    ] {
        let result = stub_call(Ok(Snapshot::new(
            json!({"overall_percent_printed": 82.5}),
            freshness,
        )));
        assert_eq!(result["isError"], false);
        let kinds: Vec<&str> = result["structuredContent"]["warnings"]
            .as_array()
            .expect("warnings")
            .iter()
            .map(|warning| warning["kind"].as_str().expect("kind"))
            .collect();
        assert!(kinds.contains(&"freshness_inconsistent"), "{kinds:?}");
    }

    // An agreeing stamp stays warning-free. Capture `now` again
    // immediately before the call: reusing the capture from the top
    // of the test made this depend on the process not being paused
    // (loaded CI, suspend) for the 300 s tolerance in between. The
    // exact tolerance boundaries are pinned deterministically by the
    // unit tests in `server.rs`, which inject the clock.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock after epoch")
        .as_secs() as i64;
    let result = stub_call(Ok(Snapshot::new(
        json!({"overall_percent_printed": 82.5}),
        Freshness {
            source: DataSource::Cache,
            fetched_at_unix: Some(now - 60),
            age_seconds: Some(60),
            stale: false,
        },
    )));
    assert_eq!(
        result["structuredContent"]["warnings"],
        json!([]),
        "{result}"
    );
}

#[test]
fn protocol_edges() {
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());

    // tools/call before initialize.
    let early = rpc(
        &mut server,
        json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": "attendance", "arguments": {}}
        }),
    );
    assert_eq!(early["error"]["code"], -32002);

    // Unknown protocol version negotiates down to our newest.
    let init = rpc(
        &mut server,
        json!({
            "jsonrpc": "2.0", "id": 2, "method": "initialize",
            "params": {"protocolVersion": "1999-01-01",
                       "capabilities": {},
                       "clientInfo": {"name": "test-client"}}
        }),
    );
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");

    let ping = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 3, "method": "ping"}),
    );
    assert_eq!(ping["result"], json!({}));

    let unknown = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 4, "method": "resources/list"}),
    );
    assert_eq!(unknown["error"]["code"], -32601);

    let parse = server
        .handle_line("not json")
        .expect("parse error response");
    let parse: Value = serde_json::from_str(&parse).expect("JSON");
    assert_eq!(parse["error"]["code"], -32700);
    assert_eq!(parse["id"], Value::Null);

    // A notification naming a request method executes nothing: no tool
    // run, no audit entry, no response.
    let audit_before = server.audit_log().len();
    assert!(
        server
            .handle_line(
                r#"{"jsonrpc":"2.0","method":"tools/call","params":{"name":"attendance","arguments":{}}}"#
            )
            .is_none()
    );
    assert_eq!(server.audit_log().len(), audit_before);

    // Re-initialize under another (consented) name is refused: client
    // identity is bound at first initialize.
    let reinit = rpc(
        &mut server,
        json!({
            "jsonrpc": "2.0", "id": 5, "method": "initialize",
            "params": {"protocolVersion": "2025-06-18",
                       "capabilities": {},
                       "clientInfo": {"name": "someone-else"}}
        }),
    );
    assert_eq!(reinit["error"]["code"], -32600);

    assert!(server.handle_line("").is_none());
    assert!(
        server
            .handle_line(r#"{"jsonrpc":"2.0","method":"notifications/cancelled"}"#)
            .is_none()
    );
}
