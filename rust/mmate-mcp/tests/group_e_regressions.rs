//! Group E audit regressions: consent revocation, bounded client
//! identity/echoes, initialize params, UTF-8 line recovery.

use std::io::{Cursor, Write};

use mmate_mcp::{ConsentGate, CoreError, MockCore, Scope, Server};
use serde_json::{Value, json};

fn rpc(server: &mut Server<MockCore>, message: Value) -> Value {
    let line = server
        .handle_line(&message.to_string())
        .expect("request must get a response");
    serde_json::from_str(&line).expect("response must be JSON")
}

fn init(server: &mut Server<MockCore>, name: &str) -> Value {
    rpc(
        server,
        json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": name, "version": "0"}
            }
        }),
    )
}

#[test]
fn revoking_one_scope_ends_demo_allow_all() {
    let mut gate = ConsentGate::demo_allow_all();
    assert!(gate.check("anyone", Scope::Read).is_ok());
    gate.revoke("anyone", Scope::Read);
    assert!(
        gate.check("anyone", Scope::Read).is_err(),
        "revocation must not be a no-op in demo mode"
    );
}

#[test]
fn consent_ids_normalise_and_empty_never_matches() {
    let mut gate = ConsentGate::deny_all();
    gate.grant("  test-client  ", Scope::Read);
    assert!(gate.check("test-client", Scope::Read).is_ok());
    gate.grant("", Scope::Read);
    assert!(gate.check("", Scope::Read).is_err());
    gate.revoke(" test-client ", Scope::Read);
    assert!(gate.check("test-client", Scope::Read).is_err());
}

#[test]
fn initialize_requires_object_params() {
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    let response = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": "nope"}),
    );
    assert_eq!(response["error"]["code"], -32602);
    // The failed initialize must not consume the one initialize slot.
    let ok = init(&mut server, "test-client");
    assert_eq!(ok["result"]["protocolVersion"], "2025-06-18");
}

#[test]
fn client_id_is_bounded_in_audit_log() {
    // An over-long name is refused, never truncated: truncation
    // bound a 128-char prefix id that consent granted to a
    // different long name sharing the prefix would also cover.
    // The refusal does not consume the initialize slot.
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    let response = init(&mut server, &"x".repeat(100_000));
    assert_eq!(response["error"]["code"], -32602);
    let ok = init(&mut server, "test-client");
    assert_eq!(ok["result"]["protocolVersion"], "2025-06-18");
    let response = rpc(
        &mut server,
        json!({
            "jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": {"name": "attendance", "arguments": {}}
        }),
    );
    assert_eq!(response["result"]["isError"], false);
    let audit = server.audit_log();
    assert_eq!(audit.len(), 1);
    assert!(audit[0].client_id.chars().count() <= 128);
}

#[test]
fn unknown_tool_and_argument_echoes_are_bounded() {
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    init(&mut server, "test-client");
    let long = "y".repeat(10_000);
    let response = rpc(
        &mut server,
        json!({
            "jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": {"name": long, "arguments": {}}
        }),
    );
    let message = response["error"]["message"].as_str().expect("message");
    assert!(message.chars().count() < 128, "{message}");
    let response = rpc(
        &mut server,
        json!({
            "jsonrpc": "2.0", "id": 3, "method": "tools/call",
            "params": {"name": "attendance", "arguments": {long: true}}
        }),
    );
    let text = response.to_string();
    assert!(!text.contains(&"y".repeat(200)), "echo must be bounded");
}

#[test]
fn course_code_argument_is_validated() {
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    init(&mut server, "test-client");
    for bad in ["   ", &"z".repeat(129)] {
        let response = rpc(
            &mut server,
            json!({
                "jsonrpc": "2.0", "id": 2, "method": "tools/call",
                "params": {
                    "name": "attendance_history",
                    "arguments": {"course_code": bad}
                }
            }),
        );
        assert_eq!(response["result"]["isError"], true, "{bad:?}");
    }
}

#[test]
fn invalid_utf8_line_is_a_parse_error_not_server_death() {
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    let mut input = Vec::new();
    input.extend_from_slice(b"\xff\xfe not utf8\n");
    input.extend_from_slice(
        br#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test-client"}}}"#,
    );
    input.push(b'\n');
    let mut output = Vec::new();
    server
        .serve_stdio(Cursor::new(input), &mut output)
        .expect("server survives a bad line");
    let text = String::from_utf8(output).expect("utf8 output");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2, "{text}");
    assert!(lines[0].contains("-32700"), "{}", lines[0]);
    assert!(lines[1].contains("mmate-mcp"), "{}", lines[1]);
}

// --- Shard 57 regressions -------------------------------------------------

#[test]
fn consent_canonicalisation_matches_initialize_binding() {
    // Grant and check must canonicalise exactly as initialize binds
    // (strip controls/bidi, refuse over-long), or consent under such a name
    // silently never matches.
    let mut gate = ConsentGate::deny_all();
    // Over-long names grant and bind nothing (no truncation
    // collision with the 128-char prefix name).
    gate.grant("x".repeat(200), Scope::Read);
    assert!(gate.check(&"x".repeat(128), Scope::Read).is_err());
    assert!(gate.check(&"x".repeat(200), Scope::Read).is_err());
    gate.grant("x".repeat(128), Scope::Read);
    assert!(gate.check(&"x".repeat(128), Scope::Read).is_ok());
    gate.grant("test\u{202e}client", Scope::Read);
    assert!(gate.check("testclient", Scope::Read).is_ok());
    // An empty id matches nothing, not even demo allow-all.
    assert!(
        ConsentGate::demo_allow_all()
            .check("", Scope::Read)
            .is_err()
    );
    assert!(
        ConsentGate::demo_allow_all()
            .check("  ", Scope::Read)
            .is_err()
    );
}

#[test]
fn initialize_requires_identity_and_version() {
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    // No clientInfo: must not bind a shared anonymous identity.
    let response = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
               "params": {"protocolVersion": "2025-06-18", "capabilities": {}}}),
    );
    assert_eq!(response["error"]["code"], -32602);
    // Control-only name canonicalises to empty: also refused.
    let response = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 2, "method": "initialize",
               "params": {"protocolVersion": "2025-06-18",
                          "clientInfo": {"name": "\u{1}\u{202e}"}}}),
    );
    assert_eq!(response["error"]["code"], -32602);
    // Missing protocolVersion: refused. None of these consumed the
    // one initialize slot.
    let response = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 3, "method": "initialize",
               "params": {"clientInfo": {"name": "test-client"}}}),
    );
    assert_eq!(response["error"]["code"], -32602);
    let ok = init(&mut server, "test-client");
    assert_eq!(ok["result"]["protocolVersion"], "2025-06-18");
}

#[test]
fn refused_tool_calls_are_audited_including_payment_guesses() {
    // Pre-initialize attempt.
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    let response = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
               "params": {"name": "attendance", "arguments": {}}}),
    );
    assert_eq!(response["error"]["code"], -32002);
    assert_eq!(server.audit_log().len(), 1);
    assert_eq!(server.audit_log()[0].outcome, "not_initialized");

    // Guessed payment tool after initialize: protocol error AND audit.
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    init(&mut server, "test-client");
    let response = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
               "params": {"name": "pay_fees", "arguments": {}}}),
    );
    assert_eq!(response["error"]["code"], -32602);
    assert_eq!(server.audit_log().len(), 1);
    assert_eq!(server.audit_log()[0].tool, "pay_fees");
    assert_eq!(server.audit_log()[0].outcome, "unknown_tool");
}

#[test]
fn ping_and_tools_list_params_are_validated() {
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    init(&mut server, "test-client");
    let response = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 2, "method": "ping", "params": "nope"}),
    );
    assert_eq!(response["error"]["code"], -32602);
    let response = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list",
               "params": {"cursor": "page-2"}}),
    );
    assert_eq!(response["error"]["code"], -32602);
    let listed = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 4, "method": "tools/list", "params": {}}),
    );
    let tools = listed["result"]["tools"].as_array().expect("tools");
    let history = tools
        .iter()
        .find(|tool| tool["name"] == "attendance_history")
        .expect("attendance_history listed");
    assert_eq!(
        history["inputSchema"]["properties"]["course_code"]["maxLength"],
        128
    );
}

#[test]
fn oversized_line_is_a_parse_error_not_server_death() {
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    let mut input = vec![b'x'; 1_100_000];
    input.push(b'\n');
    // Final line without a trailing newline is still answered.
    input.extend_from_slice(
        br#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test-client"}}}"#,
    );
    let mut output = Vec::new();
    server
        .serve_stdio(Cursor::new(input), &mut output)
        .expect("server survives an oversized line");
    let text = String::from_utf8(output).expect("utf8 output");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2, "{text}");
    assert!(lines[0].contains("-32700"), "{}", lines[0]);
    assert!(lines[1].contains("mmate-mcp"), "{}", lines[1]);
}

struct BrokenPipeWriter;

impl Write for BrokenPipeWriter {
    fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::new(
            std::io::ErrorKind::BrokenPipe,
            "host went away",
        ))
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn broken_pipe_is_clean_termination() {
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    let input = Cursor::new(
        br#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test-client"}}}"#
            .to_vec(),
    );
    server
        .serve_stdio(input, BrokenPipeWriter)
        .expect("broken pipe ends the session cleanly");
}

#[test]
fn core_error_messages_are_bounded_and_display_safe() {
    let error = CoreError::Internal {
        detail: format!("{}\nforged\u{202e}line", "x".repeat(10_000)),
    };
    let message = error.message();
    assert!(message.chars().count() <= 513, "{}", message.len());
    assert!(!message.contains('\n'));
    assert!(!message.contains('\u{202e}'));
}

// --- Shard 57 round-2 regressions ------------------------------------------

#[test]
fn broken_envelope_tool_call_is_audited_and_invalid_id_not_echoed() {
    // Mangling `jsonrpc`/`id` must not let a guessed payment tool
    // evade the audit log, and a pre-initialize attempt must not be
    // attributed to a placeholder name a real client could bind.
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    let response = rpc(
        &mut server,
        json!({"jsonrpc": "1.0", "id": 1, "method": "tools/call",
               "params": {"name": "pay_fees", "arguments": {}}}),
    );
    assert_eq!(response["error"]["code"], -32600);
    assert_eq!(response["id"], 1);
    assert_eq!(server.audit_log().len(), 1);
    assert_eq!(server.audit_log()[0].tool, "pay_fees");
    assert_eq!(server.audit_log()[0].outcome, "invalid_request");
    assert_eq!(server.audit_log()[0].client_id, "");

    let response = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": {"x": 1}, "method": "tools/call",
               "params": {"name": "pay_fees", "arguments": {}}}),
    );
    assert_eq!(response["error"]["code"], -32600);
    assert_eq!(response["id"], Value::Null, "invalid id is not echoed");
    assert_eq!(server.audit_log().len(), 2);
    assert_eq!(server.audit_log()[1].outcome, "invalid_request");
}

#[test]
fn audit_eviction_is_counted_not_silent() {
    // Flooding benign/refused calls must not silently push earlier
    // evidence out of the capped in-memory log.
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    init(&mut server, "test-client");
    for _ in 0..1_005 {
        rpc(
            &mut server,
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
                   "params": {"name": "pay_fees", "arguments": {}}}),
        );
    }
    assert_eq!(server.audit_log().len(), 1_000);
    assert_eq!(server.audit_dropped(), 5);
}

#[test]
fn unknown_top_level_params_keys_are_rejected() {
    // `pay` beside `arguments` (not inside it) used to be silently
    // ignored and the read executed/audited as ok.
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    init(&mut server, "test-client");
    let response = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
               "params": {"name": "attendance", "arguments": {}, "pay": true}}),
    );
    assert_eq!(response["error"]["code"], -32602);
    assert_eq!(server.audit_log().len(), 1);
    assert_eq!(server.audit_log()[0].outcome, "invalid_params");

    // `_meta` stays allowed; other unknown keys do not.
    let ping = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 3, "method": "ping",
               "params": {"_meta": {"progressToken": 1}}}),
    );
    assert_eq!(ping["result"], json!({}));
    for (method, params) in [
        ("ping", json!({"bogus": 1})),
        ("ping", json!({"_meta": "nope"})),
        ("tools/list", json!({"bogus": 1})),
    ] {
        let response = rpc(
            &mut server,
            json!({"jsonrpc": "2.0", "id": 4, "method": method, "params": params}),
        );
        assert_eq!(response["error"]["code"], -32602, "{method} {params}");
    }

    // Unknown initialize keys are refused without consuming the slot.
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    let response = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
               "params": {"protocolVersion": "2025-06-18", "capabilities": {},
                          "clientInfo": {"name": "test-client"}, "pay": true}}),
    );
    assert_eq!(response["error"]["code"], -32602);
    let ok = init(&mut server, "test-client");
    assert_eq!(ok["result"]["protocolVersion"], "2025-06-18");
}

#[test]
fn invisible_and_line_separator_chars_never_reach_audit_or_args() {
    // U+2028/U+2029 are not char::is_control but break log lines;
    // word joiner / tag chars let distinct names render identically.
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    init(&mut server, "test\u{2028}client\u{2060}\u{e0041}");
    let response = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
               "params": {"name": "attendance", "arguments": {}}}),
    );
    assert_eq!(response["result"]["isError"], false);
    // U+2028 folds to the plain space it renders as.
    assert_eq!(server.audit_log()[0].client_id, "test client");

    let response = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
               "params": {"name": "attendance_history",
                          "arguments": {"course_code": "DEMO\u{2028}101"}}}),
    );
    assert_eq!(response["result"]["isError"], true);
}

#[test]
fn error_ellipsis_only_when_displayable_content_is_cut() {
    // >512 stripped controls around a short message must not claim
    // truncation that never happened.
    let error = CoreError::Internal {
        detail: format!("{}hi", "\u{1}".repeat(600)),
    };
    assert_eq!(error.message(), "hi");
    let error = CoreError::Internal {
        detail: "x".repeat(600),
    };
    let message = error.message();
    assert_eq!(message.chars().count(), 513);
    assert!(message.ends_with('…'));
}

// --- Shard 57 round-3 regressions ------------------------------------------

#[test]
fn ping_is_allowed_before_initialize_but_tools_list_is_not() {
    // MCP lifecycle: the client should not send requests *other than
    // pings* before the initialize response. A health-check ping got
    // -32002; it returns no data and must not bind identity or
    // consume the initialize slot.
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    let ping = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}),
    );
    assert_eq!(ping["result"], json!({}));
    let listed = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
    );
    assert_eq!(listed["error"]["code"], -32002);
    let ok = init(&mut server, "test-client");
    assert_eq!(ok["result"]["protocolVersion"], "2025-06-18");
}

#[test]
fn remaining_default_ignorable_chars_never_reach_audit_or_args() {
    // Mongolian free-variation selectors, deprecated format chars
    // (U+206A..) and the tag plane outside the old sub-ranges
    // (U+E0000, U+E0080..) rendered invisibly, so a client name
    // carrying them bound a distinct id that looked identical in
    // the audit log.
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    init(
        &mut server,
        "test\u{180b}client\u{180f}\u{206a}\u{e0000}\u{e0080}",
    );
    let response = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
               "params": {"name": "attendance", "arguments": {}}}),
    );
    assert_eq!(response["result"]["isError"], false);
    assert_eq!(server.audit_log()[0].client_id, "testclient");

    let response = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
               "params": {"name": "attendance_history",
                          "arguments": {"course_code": "DEMO\u{206f}101"}}}),
    );
    assert_eq!(response["result"]["isError"], true);
}

#[test]
fn handle_line_enforces_the_same_message_cap_as_stdio() {
    // The 1 MiB cap lived only in serve_stdio; the public handle_line
    // entry point parsed an unbounded line (Value-tree expansion).
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    let oversized = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\",\"params\":{{\"_meta\":{{\"pad\":\"{}\"}}}}}}",
        "x".repeat(1_100_000)
    );
    let response = server
        .handle_line(&oversized)
        .expect("oversized line gets a parse-error response");
    let response: Value = serde_json::from_str(&response).expect("JSON");
    assert_eq!(response["error"]["code"], -32700);
    assert_eq!(response["id"], Value::Null);
    // The server is unharmed and still serves the next line.
    let ok = init(&mut server, "test-client");
    assert_eq!(ok["result"]["protocolVersion"], "2025-06-18");
}

#[test]
fn notices_limit_keeps_the_newest() {
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    init(&mut server, "test-client");
    let response = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
               "params": {"name": "notices", "arguments": {"limit": 1}}}),
    );
    let notices = response["result"]["structuredContent"]["data"]["notices"]
        .as_array()
        .expect("notices");
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0]["date"], "2026-01-05");
}

// --- Shard 57 round-4 regressions ------------------------------------------

#[test]
fn null_request_id_is_invalid_and_audited_not_executed() {
    // MCP forbids null request ids (null is for errors whose id is
    // unknown); a null-id tools/call used to execute and answer with
    // id null, indistinguishable from a parse error.
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    init(&mut server, "test-client");
    let response = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": null, "method": "tools/call",
               "params": {"name": "pay_fees", "arguments": {}}}),
    );
    assert_eq!(response["error"]["code"], -32600);
    assert_eq!(response["id"], Value::Null);
    assert_eq!(server.audit_log().len(), 1);
    assert_eq!(server.audit_log()[0].tool, "pay_fees");
    assert_eq!(server.audit_log()[0].outcome, "invalid_request");
}

#[test]
fn unknown_envelope_keys_are_rejected_and_audited() {
    // `pay` beside `method` (one level above `params`) used to be
    // silently ignored: the read executed and audited as ok.
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    init(&mut server, "test-client");
    let response = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "pay": true,
               "params": {"name": "attendance", "arguments": {}}}),
    );
    assert_eq!(response["error"]["code"], -32600);
    assert_eq!(server.audit_log().len(), 1);
    assert_eq!(server.audit_log()[0].tool, "attendance");
    assert_eq!(server.audit_log()[0].outcome, "invalid_request");

    // A stray `result` beside a request method is likewise refused.
    let response = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 3, "method": "ping", "result": {}}),
    );
    assert_eq!(response["error"]["code"], -32600);
}

#[test]
fn batch_wrapped_tool_call_is_audited_not_executed() {
    // Batching is not served, but wrapping a guessed payment name in
    // a JSON-RPC batch array must not evade the audit log. A
    // notification element (no id) stays unaudited.
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    init(&mut server, "test-client");
    let response = rpc(
        &mut server,
        json!([
            {"jsonrpc": "2.0", "id": 2, "method": "tools/call",
             "params": {"name": "pay_fees", "arguments": {}}},
            {"jsonrpc": "2.0", "method": "tools/call",
             "params": {"name": "attendance", "arguments": {}}}
        ]),
    );
    assert_eq!(response["error"]["code"], -32600);
    assert_eq!(server.audit_log().len(), 1);
    assert_eq!(server.audit_log()[0].tool, "pay_fees");
    assert_eq!(server.audit_log()[0].outcome, "invalid_request");
}

#[test]
fn audit_labels_mark_unsafe_chars_and_truncation() {
    // Stripping unsafe chars made `pay\u{202e}fees` audit as the
    // distinct name `payfees`, and a >64-char name audit as an exact
    // 64-char one. Replacement + ellipsis keep both visible.
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    init(&mut server, "test-client");
    let response = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
               "params": {"name": "pay\u{202e}fees", "arguments": {}}}),
    );
    assert_eq!(response["error"]["code"], -32602);
    assert_eq!(server.audit_log()[0].tool, "pay\u{fffd}fees");

    let long = "y".repeat(65);
    let response = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
               "params": {"name": long, "arguments": {}}}),
    );
    assert_eq!(response["error"]["code"], -32602);
    assert_eq!(
        server.audit_log()[1].tool,
        format!("{}\u{2026}", "y".repeat(64))
    );
}

#[test]
fn leading_bom_does_not_kill_the_first_line() {
    // Some Windows hosts emit one UTF-8 BOM at stream start; `trim`
    // does not remove U+FEFF, so `initialize` died as a parse error.
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    let line = server
        .handle_line("\u{feff}{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}")
        .expect("ping response");
    let response: Value = serde_json::from_str(&line).expect("JSON");
    assert_eq!(response["result"], json!({}));
}

// --- Shard 58 regressions -------------------------------------------------

#[test]
fn mock_history_limit_keeps_the_later_same_day_slot() {
    // Date-only sorting left the mock's 09:00 entry ahead of its
    // 10:00 entry on the same day, so limit: 1 answered with the
    // earlier class as the "newest".
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    init(&mut server, "test-client");
    let response = rpc(
        &mut server,
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call",
                "params": { "name": "attendance_history",
                            "arguments": { "limit": 1 } } }),
    );
    let entries = response["result"]["structuredContent"]["data"]["entries"]
        .as_array()
        .expect("entries");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["date"], "2026-01-06");
    assert_eq!(entries[0]["slot"], "10:00-11:00");
    assert_eq!(entries[0]["course_code"], "DEMO102");
}

// --- Shard 58 round-2 regressions ------------------------------------------

#[test]
fn unicode_spaces_do_not_bind_an_audit_identical_client() {
    // A non-ASCII space rendered like an ordinary space yet bound a
    // distinct canonical id, so two clients were audit-identical.
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    init(&mut server, "test\u{00a0}client\u{3000}x");
    let response = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
               "params": {"name": "attendance", "arguments": {}}}),
    );
    assert_eq!(response["result"]["isError"], false);
    // Non-ASCII spaces fold to the plain space they render as,
    // so this is the same id as `test client x`, not a distinct
    // audit-identical one.
    assert_eq!(server.audit_log()[0].client_id, "test client x");
}

#[test]
fn grant_count_counts_distinct_usable_grants_only() {
    // The launch log counted --allow-client names: duplicates and
    // control-only names overstated who was consented, and a
    // control-only name granted nobody with no warning.
    let mut gate = ConsentGate::deny_all();
    gate.grant("claude", Scope::Read);
    gate.grant(" claude ", Scope::Read);
    gate.grant("\u{1}\u{202e}", Scope::Read);
    assert_eq!(gate.grant_count(), 1);
    gate.grant("other", Scope::Read);
    assert_eq!(gate.grant_count(), 2);
    gate.revoke("claude", Scope::Read);
    assert_eq!(gate.grant_count(), 1);
}

// --- Shard 58 round-3 regressions ------------------------------------------

#[test]
fn homoglyph_and_decomposed_client_ids_fold_to_one_id() {
    // Cyrillic/fullwidth/mathematical spellings and decomposed
    // accents rendered identically to the ASCII id in the audit
    // log yet bound distinct ids the student's grant did not
    // cover (and a grant typed with a homoglyph covered nobody).
    let mut gate = ConsentGate::deny_all();
    gate.grant("claude", Scope::Read);
    for variant in [
        "cl\u{430}ude",        // Cyrillic а
        "\u{ff43}laude",       // fullwidth ｃ
        "\u{1d41c}laude",      // mathematical bold small c
        "claude",
    ] {
        assert!(gate.check(variant, Scope::Read).is_ok(), "{variant:?}");
    }
    gate.grant("café", Scope::Read);
    assert!(gate.check("cafe\u{301}", Scope::Read).is_ok());
    assert!(gate.check("cafe", Scope::Read).is_ok());
    // Folding is not case folding: a differently-cased name is a
    // visibly different id and stays ungranted.
    assert!(gate.check("Claude", Scope::Read).is_err());
}

#[test]
fn homoglyph_tool_name_does_not_audit_as_the_real_tool() {
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    init(&mut server, "test-client");
    let response = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
               "params": {"name": "\u{430}ttendance", "arguments": {}}}),
    );
    assert_eq!(response["error"]["code"], -32602);
    assert_eq!(server.audit_log()[0].tool, "\\u{430}ttendance");
}

#[test]
fn initialize_requires_a_capabilities_object() {
    // Missing capabilities used to bind identity anyway.
    let mut server = Server::new(MockCore, ConsentGate::demo_allow_all());
    let response = rpc(
        &mut server,
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
               "params": {"protocolVersion": "2025-06-18",
                          "clientInfo": {"name": "test-client"}}}),
    );
    assert_eq!(response["error"]["code"], -32602);
    let ok = init(&mut server, "test-client");
    assert_eq!(ok["result"]["protocolVersion"], "2025-06-18");
}

#[test]
fn debug_output_never_carries_client_names_or_raw_error_detail() {
    let mut gate = ConsentGate::deny_all();
    gate.grant("secret-client-name", Scope::Read);
    let debug = format!("{gate:?}");
    assert!(!debug.contains("secret-client-name"), "{debug}");
    let error = CoreError::Internal {
        detail: format!("{}\nforged", "x".repeat(10_000)),
    };
    let debug = format!("{error:?}");
    assert!(debug.chars().count() < 700, "{}", debug.len());
    assert!(!debug.contains("forged"), "{debug}");
}
