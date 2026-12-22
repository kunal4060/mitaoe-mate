//! Stdio JSON-RPC transport for MCP (newline-delimited, one message per
//! line — the MCP stdio framing). Local stdio on the student's own
//! machine is the only mode supported: no sockets, no HTTP, no
//! hosting. Any hosted remote is gate D3 (PLAN.md section 4e),
//! undecided and not built here — flag-only.
//!
//! Protocol surface: `initialize`, `notifications/initialized`, `ping`,
//! `tools/list`, `tools/call`. Tool execution failures (consent,
//! session-expired, parser drift, …) are MCP tool results with
//! `isError: true` and a structured error payload; only protocol-level
//! problems (parse errors, unknown methods/tools, calls before
//! `initialize`) are JSON-RPC errors.

use std::io::{BufRead, Read, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::consent::{ConsentGate, Scope, bounded_display_label, canonical_client_id};
use crate::core::{CoreData, DataSource, Freshness};
use crate::error::CoreError;
use crate::tools::{TOOL_NAMES, call_tool, tool_definitions};

/// MCP protocol revisions this server speaks, newest first.
pub const SUPPORTED_PROTOCOL_VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

/// One message cap, shared by the stdio loop and [`Server::handle_line`]:
/// a hostile/buggy client must not force an unbounded parse (the
/// `serde_json::Value` tree expands well past the raw byte count).
const MAX_MESSAGE_BYTES: usize = 1024 * 1024;

/// One audit record per tool call (section 4e): who, what, outcome —
/// never payloads, credentials, cookies or encrypted URLs. In-memory
/// stub; persistence/retention belong to the real core wiring.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditEntry {
    pub at_unix: Option<i64>,
    pub client_id: String,
    pub tool: String,
    /// `"ok"`, the [`CoreError::kind`] of the refusal, or a protocol
    /// refusal: `"unknown_tool"`, `"invalid_params"`,
    /// `"invalid_request"`, `"not_initialized"`.
    pub outcome: String,
}

pub struct Server<C: CoreData> {
    core: C,
    consent: ConsentGate,
    client_id: String,
    initialized: bool,
    audit: Vec<AuditEntry>,
    audit_dropped: u64,
}

impl<C: CoreData> Server<C> {
    pub fn new(core: C, consent: ConsentGate) -> Self {
        Self {
            core,
            consent,
            // Empty until initialize binds a name: initialize refuses
            // an empty canonical id, so "" in an audit entry can only
            // mean "no client bound yet". A placeholder label here
            // ("unknown-client") collided with a real client of that
            // name, misattributing pre-initialize attempts to it.
            client_id: String::new(),
            initialized: false,
            audit: Vec::new(),
            audit_dropped: 0,
        }
    }

    pub fn audit_log(&self) -> &[AuditEntry] {
        &self.audit
    }

    /// How many oldest audit entries the in-memory cap has evicted.
    /// Eviction must not be silent: a client flooding benign calls
    /// could otherwise push evidence of an earlier refused
    /// payment/write guess out of the log without a trace.
    pub fn audit_dropped(&self) -> u64 {
        self.audit_dropped
    }

    pub fn consent_mut(&mut self) -> &mut ConsentGate {
        &mut self.consent
    }

    /// Handle one raw line. Returns the response line to write, or
    /// `None` for notifications (which never get a response).
    pub fn handle_line(&mut self, line: &str) -> Option<String> {
        // Tolerate one leading UTF-8 BOM (some Windows hosts emit it
        // once at stream start): `trim` does not remove U+FEFF, so the
        // first line — usually `initialize` — died as a parse error.
        let line = line.trim();
        let line = line.strip_prefix('\u{feff}').map_or(line, str::trim_start);
        if line.is_empty() {
            return None;
        }
        // The cap lives here, not only in `serve_stdio`: this is a
        // public entry point, so an embedder feeding it lines from
        // another transport bypassed the stdio cap entirely and a
        // multi-megabyte line still forced the full Value-tree parse.
        if line.len() > MAX_MESSAGE_BYTES {
            return Some(error_response(
                Value::Null,
                -32700,
                "parse error: message exceeds 1 MiB cap",
            ));
        }
        let message: Value = match serde_json::from_str(line) {
            Ok(value) => value,
            Err(_) => return Some(error_response(Value::Null, -32700, "parse error")),
        };
        self.handle_message(&message)
            .map(|response| response.to_string())
    }

    fn handle_message(&mut self, message: &Value) -> Option<Value> {
        let Some(object) = message.as_object() else {
            // A JSON-RPC batch array is not served (batching left MCP
            // in 2025-06-18), but a tools/call element inside one is
            // still a tool-call attempt: audit it, or wrapping a
            // guessed payment name in `[...]` evades the log.
            // Notification elements (no id) execute nothing and stay
            // unaudited, as everywhere else.
            if let Some(batch) = message.as_array() {
                for element in batch {
                    if element.get("id").is_some()
                        && element
                            .get("method")
                            .and_then(Value::as_str)
                            .is_some_and(is_tools_call_attempt)
                    {
                        let name = element
                            .get("params")
                            .and_then(|params| params.get("name"))
                            .and_then(Value::as_str)
                            .unwrap_or("<missing>");
                        self.record_audit(name, "invalid_request");
                    }
                }
            }
            return Some(error_value(Value::Null, -32600, "invalid request"));
        };
        let id = object.get("id").cloned();
        let is_notification = id.is_none();
        // JSON-RPC 2.0 envelope: version must be exactly "2.0" and an id,
        // when present, a string or integer. A present-but-null id is a
        // request, not a notification, but MCP forbids null request ids
        // (null is reserved for errors whose id is unknown), so it is
        // invalid here — it used to execute and answer with id null,
        // indistinguishable from a parse error to the client.
        let valid_id = match &id {
            None | Some(Value::String(_)) => true,
            Some(Value::Number(number)) => number.is_i64() || number.is_u64(),
            Some(_) => false,
        };
        if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0") || !valid_id {
            // A tools/call hiding behind a broken envelope is still a
            // tool-call attempt: audit it, or a guessed payment/write
            // name evades the log by mangling `jsonrpc` or `id`.
            if !is_notification
                && object
                    .get("method")
                    .and_then(Value::as_str)
                    .is_some_and(is_tools_call_attempt)
            {
                let name = object
                    .get("params")
                    .and_then(|params| params.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or("<missing>");
                self.record_audit(name, "invalid_request");
            }
            return if is_notification {
                None
            } else {
                // An id of an invalid type is not echoed back (it can
                // be an arbitrary nested value); JSON-RPC puts null
                // there. A valid id is echoed even when `jsonrpc`
                // was the broken part, for correlation.
                Some(error_value(
                    if valid_id {
                        id.unwrap_or(Value::Null)
                    } else {
                        Value::Null
                    },
                    -32600,
                    "invalid request",
                ))
            };
        }
        // Unknown envelope keys are rejected, not ignored — the same
        // rule as inside `params`/`arguments`, one level further up:
        // `{"method": "tools/call", ..., "pay": true}` (or a stray
        // `result` beside `method`) used to execute and audit as ok.
        if object
            .keys()
            .any(|key| !matches!(key.as_str(), "jsonrpc" | "id" | "method" | "params"))
        {
            if !is_notification
                && object
                    .get("method")
                    .and_then(Value::as_str)
                    .is_some_and(is_tools_call_attempt)
            {
                let name = object
                    .get("params")
                    .and_then(|params| params.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or("<missing>");
                self.record_audit(name, "invalid_request");
            }
            return if is_notification {
                None
            } else {
                Some(error_value(
                    id.unwrap_or(Value::Null),
                    -32600,
                    "invalid request",
                ))
            };
        }
        let Some(method) = object.get("method").and_then(Value::as_str) else {
            return if is_notification {
                None
            } else {
                Some(error_value(
                    id.unwrap_or(Value::Null),
                    -32600,
                    "invalid request",
                ))
            };
        };
        // Notifications never execute request methods: a notification
        // naming tools/call or initialize must not run a tool, write an
        // audit entry, or mutate session state. Only notifications/*
        // are accepted, silently.
        if is_notification {
            return None;
        }
        let params = object.get("params").cloned().unwrap_or(Value::Null);

        let result = match method {
            "initialize" if self.initialized => {
                // Client identity is bound at first initialize: allowing a
                // re-initialize under a consented client's name would
                // bypass per-client consent mid-session.
                Err((-32600, "already initialized".to_string()))
            }
            "initialize" => self.initialize(&params),
            // `ping` is the one request MCP allows before the
            // initialize response (lifecycle: the client should not
            // send requests *other than pings* first) — a health-check
            // ping used to get -32002 and could mark the server dead.
            // It returns no data and binds no identity, so allowing it
            // pre-initialize opens nothing; `tools/list` stays gated.
            "tools/list" if !self.initialized => {
                Err((-32002, "server not initialized".to_string()))
            }
            // Params, when sent, must be an object with only the keys
            // the method defines (plus `_meta`); garbage or unknown
            // params used to be silently ignored. A tools/list cursor
            // is rejected rather than ignored: this server never
            // issues one (the whole list fits one page), so echoing
            // page one for a cursor could loop a paginating client
            // forever.
            "ping" => validate_params(&params, "ping", &[])
                .map(|()| json!({}))
                .map_err(|message| (-32602, message)),
            "tools/list" if params.get("cursor").is_some() => Err((
                -32602,
                "tools/list takes no cursor; the full list is one page".to_string(),
            )),
            "tools/list" => validate_params(&params, "tools/list", &[])
                .map(|()| json!({"tools": tool_definitions()}))
                .map_err(|message| (-32602, message)),
            "tools/call" => self.tools_call(&params),
            _ if method.starts_with("notifications/") => {
                return Some(error_value(
                    id.unwrap_or(Value::Null),
                    -32600,
                    "notification sent as request",
                ));
            }
            _ => {
                // A case/whitespace variant of `tools/call` executes
                // nothing (method names are exact), but it is still
                // a tool-call attempt: audit it, or a guessed
                // payment/write name evades the log by mangling the
                // method's case instead of the envelope.
                if is_tools_call_attempt(method) {
                    let name = params
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("<missing>");
                    self.record_audit(name, "invalid_request");
                }
                // Bounded, display-safe echo: method names are
                // client-controlled.
                Err((
                    -32601,
                    format!("method not found: {}", bounded_display_label(method)),
                ))
            }
        };

        let id = id.unwrap_or(Value::Null);
        Some(match result {
            Ok(value) => json!({"jsonrpc": "2.0", "id": id, "result": value}),
            Err((code, message)) => error_value(id, code, &message),
        })
    }

    fn initialize(&mut self, params: &Value) -> Result<Value, (i64, String)> {
        // MCP requires protocolVersion, capabilities and clientInfo.
        // Missing/invalid identity used to fall back to a shared
        // "unknown-client" id — consent granted to that label would
        // then cover every anonymous client. A failed initialize must
        // not consume the one initialize slot, so validate everything
        // before mutating session state. An unsupported version
        // *string* still negotiates to our newest, per spec.
        if !params.is_object() {
            return Err((-32602, "initialize requires object params".to_string()));
        }
        validate_params(
            params,
            "initialize",
            &["protocolVersion", "capabilities", "clientInfo"],
        )
        .map_err(|message| (-32602, message))?;
        let Some(requested) = params.get("protocolVersion").and_then(Value::as_str) else {
            return Err((
                -32602,
                "initialize requires a protocolVersion string".to_string(),
            ));
        };
        // Required, not optional-when-present: a missing
        // capabilities object used to bind identity anyway, so the
        // one initialize slot was consumed by a request the spec
        // says is malformed.
        if !params
            .get("capabilities")
            .is_some_and(|capabilities| capabilities.is_object())
        {
            return Err((
                -32602,
                "initialize requires a capabilities object".to_string(),
            ));
        }
        let client_id = params
            .get("clientInfo")
            .and_then(|info| info.get("name"))
            .and_then(Value::as_str)
            .map(canonical_client_id)
            .filter(|name| !name.is_empty());
        let Some(client_id) = client_id else {
            return Err((
                -32602,
                "initialize requires clientInfo.name (non-empty, display-safe)".to_string(),
            ));
        };
        // Ask the core before mutating session state, panic-guarded
        // like a tool call: a core that panics in `is_mock` used to
        // unwind through initialize (killing the session) after the
        // identity was already bound.
        let is_mock = catch_unwind(AssertUnwindSafe(|| self.core.is_mock()))
            .map_err(|_| (-32603, "core failed during initialize".to_string()))?;
        // Bounded and display-safe via canonical_client_id: the id is
        // cloned into every audit entry (cap 1,000), so a 1 MiB client
        // name would otherwise pin ~1 GiB of audit memory. An
        // over-long name canonicalises to empty and was refused
        // above, never truncated into another client's prefix.
        self.client_id = client_id;
        self.initialized = true;
        let version = if SUPPORTED_PROTOCOL_VERSIONS.contains(&requested) {
            requested
        } else {
            SUPPORTED_PROTOCOL_VERSIONS[0]
        };
        // A mock core is disclosed here, before the first tool
        // call: per-response demo flags alone let a client that
        // only reads instructions (or a transcript of them) treat
        // this as a real ERP server until data arrives.
        let instructions = if is_mock {
            "DEMO MODE: this server's core serves invented mock data, not \
             ERP data; every result is demo-labelled and must never be \
             presented as a real student's data. Read-only tools only: \
             there is no payment tool and no write tool."
        } else {
            "Read-only MITAOE ERP data for the consenting student, \
             served from the local cache the app synced (never a fresh \
             ERP fetch). Every result carries a freshness stamp; stale \
             data is flagged, never presented as current, and a page \
             that has not synced is a cache_unavailable error, not \
             empty data. There is no payment tool and no write tool. \
             On session_expired, ask the student to log in again \
             themselves; never retry silently."
        };
        Ok(json!({
            "protocolVersion": version,
            "capabilities": {"tools": {"listChanged": false}},
            "serverInfo": {"name": "mmate-mcp", "version": env!("CARGO_PKG_VERSION")},
            "instructions": instructions
        }))
    }

    /// Record one tool-call attempt. Bounded in-memory audit: a
    /// long-running server must not grow without limit, so oldest
    /// entries drop first. The tool label is bounded/display-safe
    /// because unknown-tool names are client-controlled.
    fn record_audit(&mut self, tool: &str, outcome: &str) {
        const AUDIT_CAP: usize = 1_000;
        if self.audit.len() >= AUDIT_CAP {
            let evicted = self.audit.len() + 1 - AUDIT_CAP;
            self.audit.drain(..evicted);
            self.audit_dropped = self.audit_dropped.saturating_add(evicted as u64);
        }
        self.audit.push(AuditEntry {
            at_unix: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .ok()
                .and_then(|d| i64::try_from(d.as_secs()).ok()),
            client_id: self.client_id.clone(),
            tool: bounded_display_label(tool),
            outcome: outcome.to_string(),
        });
    }

    fn tools_call(&mut self, params: &Value) -> Result<Value, (i64, String)> {
        // Every tools/call attempt is audited, including the refused
        // ones below: a guessed payment/write tool name is exactly
        // the attempt the audit log exists to show, and it used to
        // return before the audit push.
        let raw_name = params.get("name").and_then(Value::as_str);
        if !self.initialized {
            self.record_audit(raw_name.unwrap_or("<missing>"), "not_initialized");
            return Err((-32002, "server not initialized".to_string()));
        }
        let Some(name) = raw_name else {
            self.record_audit("<missing>", "invalid_params");
            return Err((-32602, "tools/call requires a tool name".to_string()));
        };
        if !TOOL_NAMES.contains(&name) {
            // Unknown tool — including any payment/write name a client
            // might guess — is a protocol error, not a tool result.
            self.record_audit(name, "unknown_tool");
            return Err((
                -32602,
                format!("unknown tool: {}", bounded_display_label(name)),
            ));
        }
        if let Err(message) = validate_params(params, "tools/call", &["name", "arguments"]) {
            self.record_audit(name, "invalid_params");
            return Err((-32602, message));
        }
        // A panicking core (a parser bug on drifted ERP data, a foreign
        // throw across the real core's seam) must fail this one call as
        // a tool error, not unwind through `serve_stdio` and kill the
        // session — and the audit push below must still happen, or the
        // attempt that crashed the core is the one attempt the log
        // never shows. The panic payload is dropped unread: it can
        // carry core-internal text that must not reach the client.
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            self.consent
                .check(&self.client_id, Scope::Read)
                .and_then(|()| call_tool(&self.core, name, params.get("arguments")))
        }))
        .unwrap_or_else(|_| {
            Err(CoreError::Internal {
                detail: "core panicked while serving this tool call".to_string(),
            })
        });
        let audit_outcome = match &outcome {
            Ok(_) => "ok",
            Err(error) => error.kind(),
        };
        self.record_audit(name, audit_outcome);
        Ok(match outcome {
            Ok(snapshot) => success_result(name, &snapshot),
            Err(error) => error_result(name, &error),
        })
    }

    /// Serve newline-delimited JSON-RPC until EOF on `input`.
    pub fn serve_stdio<R: BufRead, W: Write>(
        &mut self,
        mut input: R,
        mut output: W,
    ) -> std::io::Result<()> {
        // One message per line, capped: a hostile/buggy local client must
        // not force an unbounded allocation with a newline-free stream.
        const MAX_LINE_BYTES: u64 = MAX_MESSAGE_BYTES as u64;
        loop {
            let mut bytes = Vec::new();
            let read = input
                .by_ref()
                .take(MAX_LINE_BYTES + 1)
                .read_until(b'\n', &mut bytes)?;
            if read == 0 {
                return Ok(());
            }
            // An oversized line is a parse error for that line, not a
            // reason to kill the server (same contract as bad JSON and
            // invalid UTF-8 below): drain the rest of the line in
            // bounded chunks, answer -32700, and keep serving. This
            // used to return Err, so one >1 MiB message ended the
            // whole session.
            let mut at_eof = false;
            let response = if read as u64 > MAX_LINE_BYTES && !bytes.ends_with(b"\n") {
                loop {
                    let (consume, done, eof) = {
                        let buf = input.fill_buf()?;
                        if buf.is_empty() {
                            (0, true, true)
                        } else if let Some(pos) = buf.iter().position(|b| *b == b'\n') {
                            (pos + 1, true, false)
                        } else {
                            (buf.len(), false, false)
                        }
                    };
                    input.consume(consume);
                    if done {
                        at_eof = eof;
                        break;
                    }
                }
                Some(error_response(
                    Value::Null,
                    -32700,
                    "parse error: message exceeds 1 MiB cap",
                ))
            } else {
                // Invalid UTF-8 likewise: one buggy/hostile line must
                // not end the session.
                match std::str::from_utf8(&bytes) {
                    Ok(line) => self.handle_line(line),
                    Err(_) => Some(error_response(Value::Null, -32700, "parse error")),
                }
            };
            if let Some(response) = response {
                // A closed stdout pipe means the MCP host went away:
                // normal termination for a stdio server, not a crash
                // to report as failure.
                match writeln!(output, "{response}").and_then(|()| output.flush()) {
                    Ok(()) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => {
                        return Ok(());
                    }
                    Err(error) => return Err(error),
                }
            }
            if at_eof {
                return Ok(());
            }
        }
    }
}

/// Whether a freshness stamp contradicts itself or the wall clock.
/// Tolerances: 300 s of clock skew on the fetch time, and 300 s
/// between the core computing `age_seconds` and this response —
/// beyond that, one of the two stamps is wrong. No fetch time is
/// *unknown* freshness (handled by the caller), not inconsistent,
/// and a large-but-agreeing age is disclosed as-is: the per-tool
/// freshness window that would make it `stale` is the core's call.
/// `now_unix` is injected (the caller reads the wall clock once) so
/// the tolerance boundaries are testable deterministically: reading
/// the clock inside made the agreeing-stamp test depend on how long
/// the test process was paused between capturing `now` and calling.
fn freshness_inconsistent(freshness: &Freshness, now_unix: Option<i64>) -> bool {
    const TOLERANCE_SECONDS: i64 = 300;
    let Some(fetched_at) = freshness.fetched_at_unix else {
        return false;
    };
    if fetched_at < 0 {
        return true;
    }
    let Some(now) = now_unix else {
        // The local clock cannot even be read as unix time, so the
        // stamp cannot be verified against anything.
        return true;
    };
    if fetched_at > now.saturating_add(TOLERANCE_SECONDS) {
        return true;
    }
    match freshness.age_seconds {
        Some(age) => {
            let elapsed = now.saturating_sub(fetched_at).max(0) as u64;
            age.abs_diff(elapsed) > TOLERANCE_SECONDS as u64
        }
        None => false,
    }
}

fn success_result(tool: &str, snapshot: &crate::core::Snapshot) -> Value {
    let mut warnings: Vec<Value> = Vec::new();
    if snapshot.freshness.stale {
        warnings.push(json!({
            "kind": "stale_data",
            "message": "cached data past its freshness window; verify in the ERP portal"
        }));
    }
    if snapshot.freshness.source == DataSource::Mock {
        warnings.push(json!({
            "kind": "demo_data",
            "message": "invented demo data; not ERP data"
        }));
    } else if snapshot.freshness.fetched_at_unix.is_none() {
        // A real-core snapshot with no fetch time has unknown
        // freshness; presenting it warning-free would claim a stamp
        // the envelope does not carry.
        warnings.push(json!({
            "kind": "freshness_unknown",
            "message": "no fetch time recorded for this data; verify in the ERP portal"
        }));
    }
    let now_unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok());
    if freshness_inconsistent(&snapshot.freshness, now_unix) {
        // A stamp pair that cannot both be true (fetch time in the
        // future or before the epoch, or an age that disagrees with
        // the fetch time) is a core clock/stamp bug. Presented
        // warning-free, a future fetch time reads as fresh until
        // that future arrives — flag it, never silently trust it.
        warnings.push(json!({
            "kind": "freshness_inconsistent",
            "message": "fetch time and age disagree; verify in the ERP portal"
        }));
    }
    let structured = json!({
        "tool": tool,
        "data": snapshot.data,
        "freshness": snapshot.freshness,
        "warnings": warnings,
    });
    json!({
        "content": [{"type": "text", "text": structured.to_string()}],
        "structuredContent": structured,
        "isError": false
    })
}

fn error_result(tool: &str, error: &CoreError) -> Value {
    let structured = json!({"tool": tool, "error": error.to_payload()});
    json!({
        "content": [{
            "type": "text",
            "text": format!("{}: {}. {}", error.kind(), error.message(), error.action())
        }],
        "structuredContent": structured,
        "isError": true
    })
}

/// Whether a method name is `tools/call` or a case/whitespace
/// lookalike of it. Only the exact spelling dispatches; lookalikes
/// are refused like any unknown method but still audited as
/// tool-call attempts (see the call sites).
fn is_tools_call_attempt(method: &str) -> bool {
    method.trim().eq_ignore_ascii_case("tools/call")
}

/// Reject unknown top-level params keys instead of silently ignoring
/// them — the same rule `tools.rs` applies inside `arguments`, one
/// level up: a client sending `{"name": "attendance", "pay": true}`
/// (pay beside, not inside, `arguments`) must get a loud refusal, not
/// a quietly different call that audits as `ok`. `_meta` is the one
/// always-allowed extra (MCP request metadata, e.g. progressToken)
/// and must be an object when sent.
fn validate_params(params: &Value, what: &str, allowed: &[&str]) -> Result<(), String> {
    let object = match params {
        Value::Null => return Ok(()),
        Value::Object(object) => object,
        _ => return Err(format!("{what} params must be an object")),
    };
    for (key, value) in object {
        if key == "_meta" {
            if !value.is_object() {
                return Err(format!("{what} params _meta must be an object"));
            }
        } else if !allowed.contains(&key.as_str()) {
            return Err(format!(
                "unknown {what} parameter '{}'",
                bounded_display_label(key)
            ));
        }
    }
    Ok(())
}

fn error_value(id: Value, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {"code": code, "message": message}
    })
}

fn error_response(id: Value, code: i64, message: &str) -> String {
    error_value(id, code, message).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::DataSource;

    fn stamp(fetched_at_unix: Option<i64>, age_seconds: Option<u64>) -> Freshness {
        Freshness {
            source: DataSource::Cache,
            fetched_at_unix,
            age_seconds,
            stale: false,
        }
    }

    #[test]
    fn freshness_tolerance_boundaries_are_exact() {
        const NOW: i64 = 1_767_225_600;
        // Future fetch time: exactly the 300 s skew tolerance is
        // consistent, one second past it is not.
        assert!(!freshness_inconsistent(
            &stamp(Some(NOW + 300), None),
            Some(NOW)
        ));
        assert!(freshness_inconsistent(
            &stamp(Some(NOW + 301), None),
            Some(NOW)
        ));
        // Age disagreement: exactly 300 s either way is consistent,
        // 301 s is not. (Fetched 1_000 s ago, so elapsed = 1_000.)
        for age in [700, 1_300] {
            assert!(
                !freshness_inconsistent(&stamp(Some(NOW - 1_000), Some(age)), Some(NOW)),
                "age {age} is within tolerance"
            );
        }
        for age in [699, 1_301] {
            assert!(
                freshness_inconsistent(&stamp(Some(NOW - 1_000), Some(age)), Some(NOW)),
                "age {age} is past tolerance"
            );
        }
        // No fetch time is unknown, not inconsistent; no age cannot
        // disagree; a pre-epoch fetch time and an unreadable clock
        // are both inconsistent.
        assert!(!freshness_inconsistent(&stamp(None, Some(0)), Some(NOW)));
        assert!(!freshness_inconsistent(
            &stamp(Some(NOW - 86_400), None),
            Some(NOW)
        ));
        assert!(freshness_inconsistent(&stamp(Some(-1), None), Some(NOW)));
        assert!(freshness_inconsistent(&stamp(Some(NOW), Some(0)), None));
    }
}
