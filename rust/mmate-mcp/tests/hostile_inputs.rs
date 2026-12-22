//! Hostile-input tests (Phase N prep audit): oversized, NUL,
//! invalid UTF-8/JSON, unknown fields, guessed payment/write/
//! credential tools and methods. Every case must be a typed
//! JSON-RPC or tool error — never a panic, never an execution, and
//! the server must keep serving afterwards. Oversized-line and
//! invalid-UTF-8 recovery basics live in `group_e_regressions.rs`;
//! this file covers the shapes those tests do not.

use std::io::Cursor;

use mmate_mcp::{ConsentGate, MockCore, Server};
use serde_json::{Value, json};

fn rpc(server: &mut Server<MockCore>, message: Value) -> Value {
    let line = server
        .handle_line(&message.to_string())
        .expect("request must get a response");
    serde_json::from_str(&line).expect("response must be JSON")
}

fn raw(server: &mut Server<MockCore>, line: &str) -> Value {
    let response = server.handle_line(line).expect("response expected");
    serde_json::from_str(&response).expect("response must be JSON")
}

fn init(server: &mut Server<MockCore>) {
    let response = rpc(
        server,
        json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": "2025-06-18", "capabilities": {},
                       "clientInfo": {"name": "test-client", "version": "0"}}
        }),
    );
    assert!(response.get("result").is_some(), "{response}");
}

fn demo_server() -> Server<MockCore> {
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    init(&mut server);
    server
}

fn call(server: &mut Server<MockCore>, name: &str, arguments: Value) -> Value {
    rpc(
        server,
        json!({
            "jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": {"name": name, "arguments": arguments}
        }),
    )
}

#[test]
fn guessed_payment_write_credential_tools_are_unknown_and_audited() {
    // Exact-match dispatch is the deny-by-default core: anything
    // that is not one of the 14 read tools — payment, write,
    // credential, case/whitespace variants, near misses — is an
    // unknown-tool protocol error, audited, with no data returned.
    let mut server = demo_server();
    let guessed = [
        "pay",
        "pay_fees",
        "make_payment",
        "checkout",
        "upi_pay",
        "hdfc_payment",
        "payment_gateway",
        "login",
        "authenticate",
        "get_credentials",
        "get_session",
        "get_cookie",
        "apply_od",
        "submit_grievance",
        "register_exam",
        "download_admit_card",
        "update_profile",
        "delete_account",
        "admin",
        "fees",
        "Attendance",
        " attendance",
        "attendance ",
        "fees_readonly ",
        "",
    ];
    for name in guessed {
        let response = call(&mut server, name, json!({}));
        assert_eq!(response["error"]["code"], -32602, "{name:?}");
        assert!(response.get("result").is_none(), "{name:?}: {response}");
    }
    assert_eq!(server.audit_log().len(), guessed.len());
    assert!(
        server
            .audit_log()
            .iter()
            .all(|entry| entry.outcome == "unknown_tool")
    );
}

#[test]
fn guessed_methods_execute_nothing_and_lookalikes_are_audited() {
    let mut server = demo_server();
    for method in [
        "resources/list",
        "resources/read",
        "prompts/list",
        "prompts/get",
        "sampling/createMessage",
        "roots/list",
        "elicitation/create",
        "completion/complete",
        "logging/setLevel",
        "pay",
        "fees/pay",
    ] {
        let response = rpc(
            &mut server,
            json!({"jsonrpc": "2.0", "id": 2, "method": method,
                   "params": {"name": "pay_fees", "arguments": {}}}),
        );
        assert_eq!(response["error"]["code"], -32601, "{method}");
    }
    assert!(server.audit_log().is_empty(), "no tool attempt yet");

    // Case/whitespace variants of tools/call dispatch nothing
    // (method names are exact) but are tool-call attempts: audited,
    // including behind a broken envelope or inside a batch.
    for method in ["TOOLS/CALL", "Tools/Call", "tools/call ", " tools/call"] {
        let response = rpc(
            &mut server,
            json!({"jsonrpc": "2.0", "id": 3, "method": method,
                   "params": {"name": "pay_fees", "arguments": {}}}),
        );
        assert_eq!(response["error"]["code"], -32601, "{method:?}");
    }
    let broken = rpc(
        &mut server,
        json!({"jsonrpc": "1.0", "id": 4, "method": "TOOLS/CALL",
               "params": {"name": "pay_fees", "arguments": {}}}),
    );
    assert_eq!(broken["error"]["code"], -32600);
    let batch = rpc(
        &mut server,
        json!([{"jsonrpc": "2.0", "id": 5, "method": "Tools/Call",
                "params": {"name": "pay_fees", "arguments": {}}}]),
    );
    assert_eq!(batch["error"]["code"], -32600);

    assert_eq!(server.audit_log().len(), 6);
    assert!(
        server
            .audit_log()
            .iter()
            .all(|entry| { entry.tool == "pay_fees" && entry.outcome == "invalid_request" })
    );

    // A lookalike notification still executes and audits nothing.
    assert!(
        server
            .handle_line(r#"{"jsonrpc":"2.0","method":"TOOLS/CALL","params":{"name":"pay_fees"}}"#)
            .is_none()
    );
    assert_eq!(server.audit_log().len(), 6);
}

#[test]
fn credential_and_payment_arguments_are_rejected_without_echoing_values() {
    let mut server = demo_server();
    for (tool, args) in [
        ("attendance", json!({"password": "hunter2-secret"})),
        ("attendance", json!({"cookie": "hunter2-secret"})),
        ("profile", json!({"token": "hunter2-secret"})),
        ("profile", json!({"session": "hunter2-secret"})),
        ("fees_readonly", json!({"amount": 100})),
        ("fees_readonly", json!({"upi_id": "hunter2-secret"})),
        ("fees_readonly", json!({"pay": true})),
        ("fees_readonly", json!({"gateway": "hunter2-secret"})),
    ] {
        let response = call(&mut server, tool, args);
        let result = &response["result"];
        assert_eq!(result["isError"], true, "{tool}");
        assert_eq!(
            result["structuredContent"]["error"]["kind"], "invalid_argument",
            "{tool}"
        );
        assert!(
            !response.to_string().contains("hunter2-secret"),
            "argument values are never echoed: {response}"
        );
    }

    // `_meta` is request metadata, never forwarded to the core:
    // smuggling pay/credential fields there executes only the read.
    let response = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
               "params": {"_meta": {"pay": true, "password": "hunter2-secret"},
                          "name": "attendance", "arguments": {}}}),
    );
    assert_eq!(response["result"]["isError"], false);
    assert!(!response.to_string().contains("hunter2-secret"));
    let last = server.audit_log().last().expect("audit entry");
    assert_eq!(last.tool, "attendance");
    assert_eq!(last.outcome, "ok");
}

#[test]
fn nul_bytes_never_execute_or_forge() {
    // Raw NUL/control bytes and a raw NUL inside a JSON string are
    // per-line parse errors over stdio; the session continues.
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    let mut input = Vec::new();
    input.extend_from_slice(b"\x00\x01\x02\n");
    input.extend_from_slice(
        b"{\"jsonrpc\":\"2.0\",\"id\":9,\"method\":\"ping\",\"params\":{\"_meta\":{\"x\":\"a\x00b\"}}}\n",
    );
    input.extend_from_slice(
        br#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test-client"}}}"#,
    );
    input.push(b'\n');
    let mut output = Vec::new();
    server
        .serve_stdio(Cursor::new(input), &mut output)
        .expect("server survives NUL lines");
    let text = String::from_utf8(output).expect("utf8 output");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 3, "{text}");
    assert!(lines[0].contains("-32700"), "{}", lines[0]);
    assert!(lines[1].contains("-32700"), "{}", lines[1]);
    assert!(lines[2].contains("mmate-mcp"), "{}", lines[2]);

    // Escaped NUL: unknown tool (audited display-safe), invalid
    // argument, and an identity that canonicalises to empty.
    let mut server = demo_server();
    let response = call(&mut server, "pay\u{0}fees", json!({}));
    assert_eq!(response["error"]["code"], -32602);
    assert_eq!(server.audit_log()[0].tool, "pay\u{fffd}fees");
    let response = call(
        &mut server,
        "attendance_history",
        json!({"course_code": "DEMO\u{0}101"}),
    );
    assert_eq!(response["result"]["isError"], true);

    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    let refused = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
               "params": {"protocolVersion": "2025-06-18", "capabilities": {},
                          "clientInfo": {"name": "\u{0}\u{0}"}}}),
    );
    assert_eq!(refused["error"]["code"], -32602);
    assert!(
        refused["error"]["message"]
            .as_str()
            .is_some_and(|message| message.contains("clientInfo.name")),
        "refusal must be for the NUL-only identity, not another \
         missing field: {refused}"
    );
    // The refused initialize did not consume the slot; a NUL inside
    // a real name canonicalises away, exactly as grant/check do.
    let ok = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 2, "method": "initialize",
               "params": {"protocolVersion": "2025-06-18", "capabilities": {},
                          "clientInfo": {"name": "test\u{0}client"}}}),
    );
    assert!(ok.get("result").is_some(), "{ok}");
    let response = call(&mut server, "attendance", json!({}));
    assert_eq!(response["result"]["isError"], false);
    assert_eq!(server.audit_log()[0].client_id, "testclient");
}

#[test]
fn deeply_nested_concatenated_and_scalar_json_are_typed_errors() {
    let mut server = demo_server();
    // serde_json's recursion limit must turn deep nesting into a
    // parse error, not a stack overflow, in arrays and in objects
    // hiding inside _meta alike.
    let deep_array = format!("{}{}", "[".repeat(5_000), "]".repeat(5_000));
    assert_eq!(raw(&mut server, &deep_array)["error"]["code"], -32700);
    let deep_object = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\",\"params\":{{\"_meta\":{nested}1{close}}}}}",
        nested = "{\"a\":".repeat(500),
        close = "}".repeat(500)
    );
    assert_eq!(raw(&mut server, &deep_object)["error"]["code"], -32700);

    // Two messages on one line, and trailing garbage: parse errors,
    // nothing executed.
    let audit_before = server.audit_log().len();
    for line in [
        r#"{"jsonrpc":"2.0","id":2,"method":"ping"}{"jsonrpc":"2.0","id":3,"method":"ping"}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"attendance"}} trailing"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"ping",}"#,
    ] {
        assert_eq!(raw(&mut server, line)["error"]["code"], -32700, "{line}");
    }
    // JSON scalars are invalid requests, not notifications or calls.
    for line in ["42", "\"tools/call\"", "null", "true", "3.14"] {
        let response = raw(&mut server, line);
        assert_eq!(response["error"]["code"], -32600, "{line}");
        assert_eq!(response["id"], Value::Null, "{line}");
    }
    assert_eq!(server.audit_log().len(), audit_before);

    // Still serving after all of it.
    let pong = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 9, "method": "ping"}),
    );
    assert_eq!(pong["result"], json!({}));
}

#[test]
fn request_id_types_are_strict_and_echoed_exactly() {
    let mut server = demo_server();
    for id in [
        json!(0),
        json!(-1),
        json!(u64::MAX),
        json!("abc"),
        json!(""),
        json!("pay\u{0}fees"),
    ] {
        let response = rpc(
            &mut server,
            json!({"jsonrpc": "2.0", "id": id, "method": "ping"}),
        );
        assert_eq!(response["id"], id, "id echoed exactly");
        assert_eq!(response["result"], json!({}));
    }
    for id in [json!(1.5), json!(1.0), json!(true), json!([]), json!({})] {
        let response = rpc(
            &mut server,
            json!({"jsonrpc": "2.0", "id": id, "method": "ping"}),
        );
        assert_eq!(response["error"]["code"], -32600, "{id}");
        assert_eq!(response["id"], Value::Null, "invalid id not echoed");
    }
}

#[test]
fn argument_types_and_boundaries_are_strict() {
    let mut server = demo_server();

    // arguments must be an object; null/missing mean "no arguments"
    // (pinned leniency for optional-argument clients).
    for args in [json!([]), json!("x"), json!(42), json!(true)] {
        let response = call(&mut server, "attendance", args);
        assert_eq!(response["result"]["isError"], true);
        assert_eq!(
            response["result"]["structuredContent"]["error"]["kind"],
            "invalid_argument"
        );
    }
    assert_eq!(
        call(&mut server, "attendance", Value::Null)["result"]["isError"],
        false
    );
    let missing = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
               "params": {"name": "attendance"}}),
    );
    assert_eq!(missing["result"]["isError"], false);

    // params must be an object carrying a name.
    for params in [json!([]), json!("x"), json!(42), Value::Null] {
        let response = rpc(
            &mut server,
            json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call",
                   "params": params}),
        );
        assert_eq!(response["error"]["code"], -32602, "{params}");
    }
    let no_params = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 5, "method": "tools/call"}),
    );
    assert_eq!(no_params["error"]["code"], -32602);

    // limit: exact boundaries per tool, integers only.
    for (tool, limit, ok) in [
        ("notices", json!(1), true),
        ("notices", json!(200), true),
        ("notices", json!(201), false),
        ("notices", json!(0), false),
        ("notices", json!(-1), false),
        ("notices", json!(1.5), false),
        ("notices", json!(1.0), false),
        ("notices", json!("1"), false),
        ("notices", json!(true), false),
        ("notices", json!(u64::MAX), false),
        ("notices", Value::Null, true),
        ("attendance_history", json!(500), true),
        ("attendance_history", json!(501), false),
    ] {
        let response = call(&mut server, tool, json!({"limit": limit}));
        assert_eq!(
            response["result"]["isError"],
            json!(!ok),
            "{tool} limit={limit}"
        );
    }

    // course_code: 128 chars (counted in chars, not bytes), trimmed.
    for (code, ok) in [
        ("x".repeat(128), true),
        ("x".repeat(129), false),
        ("é".repeat(128), true),
        ("é".repeat(129), false),
    ] {
        let response = call(
            &mut server,
            "attendance_history",
            json!({"course_code": code}),
        );
        assert_eq!(response["result"]["isError"], json!(!ok));
    }
    let trimmed = call(
        &mut server,
        "attendance_history",
        json!({"course_code": "  DEMO101  "}),
    );
    assert_eq!(trimmed["result"]["isError"], false);
    assert_eq!(
        trimmed["result"]["structuredContent"]["data"]["entries"]
            .as_array()
            .expect("entries")
            .len(),
        2
    );
}

#[test]
fn many_keys_and_huge_values_stay_bounded() {
    let mut server = demo_server();
    // 5,000 unknown argument keys: one bounded refusal, not a
    // 5,000-key echo.
    let mut args = serde_json::Map::new();
    for i in 0..5_000 {
        args.insert(format!("bogus_{i}"), json!(true));
    }
    let response = call(&mut server, "attendance", Value::Object(args));
    assert_eq!(response["result"]["isError"], true);
    assert!(
        response.to_string().len() < 1_000,
        "refusal stays bounded: {} bytes",
        response.to_string().len()
    );

    // A huge course_code is refused without echoing it back.
    let huge = "z".repeat(100_000);
    let response = call(
        &mut server,
        "attendance_history",
        json!({"course_code": huge}),
    );
    assert_eq!(response["result"]["isError"], true);
    assert!(!response.to_string().contains(&"z".repeat(200)));
}

#[test]
fn duplicate_keys_last_wins_and_the_executed_tool_is_audited() {
    // serde_json::Value keeps the last duplicate key. That is safe
    // here only because whatever survives parsing is then validated,
    // consent-checked and audited exactly: a duplicate can choose
    // which single read runs, never smuggle a second execution or
    // an unlisted tool. Pin the behaviour so a parser change that
    // alters it is a deliberate, reviewed event.
    let mut server = demo_server();
    let response = raw(
        &mut server,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"pay_fees","name":"attendance","arguments":{}}}"#,
    );
    assert_eq!(response["result"]["isError"], false);
    assert_eq!(server.audit_log()[0].tool, "attendance");
    assert_eq!(server.audit_log()[0].outcome, "ok");

    let response = raw(
        &mut server,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"attendance","name":"pay_fees","arguments":{}}}"#,
    );
    assert_eq!(response["error"]["code"], -32602);
    assert_eq!(server.audit_log()[1].tool, "pay_fees");
    assert_eq!(server.audit_log()[1].outcome, "unknown_tool");

    let response = raw(
        &mut server,
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"attendance","arguments":{"pay":true},"arguments":{}}}"#,
    );
    assert_eq!(response["result"]["isError"], false);
    let response = raw(
        &mut server,
        r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"attendance","arguments":{},"arguments":{"pay":true}}}"#,
    );
    assert_eq!(response["result"]["isError"], true);

    // Duplicate method: only the surviving method dispatches.
    let audit_before = server.audit_log().len();
    let response = raw(
        &mut server,
        r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","method":"ping","params":{"_meta":{"name":"pay_fees"}}}"#,
    );
    assert_eq!(response["result"], json!({}));
    assert_eq!(server.audit_log().len(), audit_before);
    let response = raw(
        &mut server,
        r#"{"jsonrpc":"2.0","id":7,"method":"ping","method":"tools/call","params":{"name":"pay_fees","arguments":{}}}"#,
    );
    assert_eq!(response["error"]["code"], -32602);
    assert_eq!(server.audit_log().len(), audit_before + 1);
}

#[test]
fn stdio_framing_edges() {
    // Blank/whitespace/BOM-only lines and notifications produce no
    // response; CRLF framing works; a final line without a newline
    // is still answered.
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    let mut input = Vec::new();
    input.extend_from_slice(b"\n   \n\xef\xbb\xbf\n");
    input.extend_from_slice(
        br#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test-client"}}}"#,
    );
    input.extend_from_slice(b"\r\n");
    input.extend_from_slice(br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    input.push(b'\n');
    input.extend_from_slice(br#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#);
    input.extend_from_slice(b"\r\n");
    input.extend_from_slice(br#"{"jsonrpc":"2.0","id":3,"method":"ping"}"#);
    let mut output = Vec::new();
    server
        .serve_stdio(Cursor::new(input), &mut output)
        .expect("stdio framing");
    let text = String::from_utf8(output).expect("utf8 output");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 3, "{text}");
    assert!(lines[0].contains("mmate-mcp"), "{}", lines[0]);
    assert!(lines[1].contains("\"id\":2"), "{}", lines[1]);
    assert!(lines[2].contains("\"id\":3"), "{}", lines[2]);
}

#[test]
fn deny_by_default_ordering_leaks_no_data() {
    // Before initialize, even an unknown tool is only
    // not-initialized (audited as such).
    let mut server = Server::new(MockCore, ConsentGate::deny_all());
    let early = call(&mut server, "pay_fees", json!({}));
    assert_eq!(early["error"]["code"], -32002);
    assert_eq!(server.audit_log()[0].outcome, "not_initialized");

    init(&mut server);
    // tools/list is discovery (names/descriptions only, no student
    // data); every data read still needs consent.
    let listed = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
    );
    assert_eq!(
        listed["result"]["tools"].as_array().expect("tools").len(),
        14
    );
    let denied = call(&mut server, "attendance", json!({}));
    assert_eq!(denied["result"]["isError"], true);
    assert_eq!(
        denied["result"]["structuredContent"]["error"]["kind"],
        "consent_required"
    );
    assert!(
        denied["result"]["structuredContent"].get("data").is_none(),
        "no data without consent"
    );
    // Argument validation runs after consent, so an unconsented
    // client cannot probe argument schemas through error kinds.
    let denied_bad_args = call(&mut server, "attendance", json!({"pay": true}));
    assert_eq!(
        denied_bad_args["result"]["structuredContent"]["error"]["kind"],
        "consent_required"
    );
    // Unknown tools are refused before consent (the tool list is
    // public discovery) and audited either way.
    let unknown = call(&mut server, "pay_fees", json!({}));
    assert_eq!(unknown["error"]["code"], -32602);
    let outcomes: Vec<&str> = server
        .audit_log()
        .iter()
        .map(|entry| entry.outcome.as_str())
        .collect();
    assert_eq!(
        outcomes,
        [
            "not_initialized",
            "consent_required",
            "consent_required",
            "unknown_tool"
        ]
    );
}
