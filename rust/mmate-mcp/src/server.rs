//! Stdio JSON-RPC transport for MCP (newline-delimited, one message per
//! line — the MCP stdio framing). Local stdio on the student's own
//! machine is the only mode this skeleton supports: no sockets, no HTTP,
//! no hosting. Any hosted remote is gate D3 (PLAN.md section 4e) and is
//! not built here.
//!
//! Protocol surface: `initialize`, `notifications/initialized`, `ping`,
//! `tools/list`, `tools/call`. Tool execution failures (consent,
//! session-expired, parser drift, …) are MCP tool results with
//! `isError: true` and a structured error payload; only protocol-level
//! problems (parse errors, unknown methods/tools, calls before
//! `initialize`) are JSON-RPC errors.

use std::io::{BufRead, Write};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::consent::{ConsentGate, Scope};
use crate::core::{CoreData, DataSource};
use crate::error::CoreError;
use crate::tools::{TOOL_NAMES, call_tool, tool_definitions};

/// MCP protocol revisions this skeleton speaks, newest first.
pub const SUPPORTED_PROTOCOL_VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

/// One audit record per tool call (section 4e): who, what, outcome —
/// never payloads, credentials, cookies or encrypted URLs. In-memory
/// stub; persistence/retention belong to the real core wiring.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditEntry {
    pub at_unix: Option<i64>,
    pub client_id: String,
    pub tool: String,
    /// `"ok"` or the [`CoreError::kind`] of the refusal.
    pub outcome: String,
}

pub struct Server<C: CoreData> {
    core: C,
    consent: ConsentGate,
    client_id: String,
    initialized: bool,
    audit: Vec<AuditEntry>,
}

impl<C: CoreData> Server<C> {
    pub fn new(core: C, consent: ConsentGate) -> Self {
        Self {
            core,
            consent,
            client_id: "unknown-client".to_string(),
            initialized: false,
            audit: Vec::new(),
        }
    }

    pub fn audit_log(&self) -> &[AuditEntry] {
        &self.audit
    }

    pub fn consent_mut(&mut self) -> &mut ConsentGate {
        &mut self.consent
    }

    /// Handle one raw line. Returns the response line to write, or
    /// `None` for notifications (which never get a response).
    pub fn handle_line(&mut self, line: &str) -> Option<String> {
        let line = line.trim();
        if line.is_empty() {
            return None;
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
            return Some(error_value(Value::Null, -32600, "invalid request"));
        };
        let id = object.get("id").cloned();
        let is_notification = id.is_none();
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
        let params = object.get("params").cloned().unwrap_or(Value::Null);

        let result = match method {
            "initialize" => Ok(self.initialize(&params)),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({"tools": tool_definitions()})),
            "tools/call" => self.tools_call(&params),
            _ if method.starts_with("notifications/") => return None,
            _ => Err((-32601, format!("method not found: {method}"))),
        };

        if is_notification {
            return None;
        }
        let id = id.unwrap_or(Value::Null);
        Some(match result {
            Ok(value) => json!({"jsonrpc": "2.0", "id": id, "result": value}),
            Err((code, message)) => error_value(id, code, &message),
        })
    }

    fn initialize(&mut self, params: &Value) -> Value {
        if let Some(name) = params
            .get("clientInfo")
            .and_then(|info| info.get("name"))
            .and_then(Value::as_str)
            .filter(|name| !name.trim().is_empty())
        {
            self.client_id = name.to_string();
        }
        self.initialized = true;
        let requested = params.get("protocolVersion").and_then(Value::as_str);
        let version = match requested {
            Some(v) if SUPPORTED_PROTOCOL_VERSIONS.contains(&v) => v,
            _ => SUPPORTED_PROTOCOL_VERSIONS[0],
        };
        json!({
            "protocolVersion": version,
            "capabilities": {"tools": {"listChanged": false}},
            "serverInfo": {"name": "mmate-mcp", "version": env!("CARGO_PKG_VERSION")},
            "instructions": "Read-only MITAOE ERP data for the consenting student. \
                Every result carries a freshness stamp; stale or demo data is \
                flagged, never presented as current. There is no payment tool \
                and no write tool. On session_expired, ask the student to log \
                in again themselves; never retry silently."
        })
    }

    fn tools_call(&mut self, params: &Value) -> Result<Value, (i64, String)> {
        if !self.initialized {
            return Err((-32002, "server not initialized".to_string()));
        }
        let Some(name) = params.get("name").and_then(Value::as_str) else {
            return Err((-32602, "tools/call requires a tool name".to_string()));
        };
        if !TOOL_NAMES.contains(&name) {
            // Unknown tool — including any payment/write name a client
            // might guess — is a protocol error, not a tool result.
            return Err((-32602, format!("unknown tool: {name}")));
        }
        let outcome = self
            .consent
            .check(&self.client_id, Scope::Read)
            .and_then(|()| call_tool(&self.core, name, params.get("arguments")));
        self.audit.push(AuditEntry {
            at_unix: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .ok()
                .and_then(|d| i64::try_from(d.as_secs()).ok()),
            client_id: self.client_id.clone(),
            tool: name.to_string(),
            outcome: match &outcome {
                Ok(_) => "ok".to_string(),
                Err(error) => error.kind().to_string(),
            },
        });
        Ok(match outcome {
            Ok(snapshot) => success_result(name, &snapshot),
            Err(error) => error_result(name, &error),
        })
    }

    /// Serve newline-delimited JSON-RPC until EOF on `input`.
    pub fn serve_stdio<R: BufRead, W: Write>(
        &mut self,
        input: R,
        mut output: W,
    ) -> std::io::Result<()> {
        for line in input.lines() {
            let line = line?;
            if let Some(response) = self.handle_line(&line) {
                writeln!(output, "{response}")?;
                output.flush()?;
            }
        }
        Ok(())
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
            "message": "invented demo data from the mock core; not ERP data"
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
