# mmate-mcp — MITAOE Mate MCP server (skeleton)

Local-stdio MCP server per `docs/PLAN.md` §4e (E25): a second consumer of
the same Rust core as the phone app, not a second data layer.

**Status: skeleton.** The 14 read-only tools, consent gate, freshness
stamps and error taxonomy are built and tested against an invented-data
mock core. The real core wires in only after its parsers are verified
against the real ERP (§4e phase placement) — building tools over
unverified parsers would export wrong numbers with false confidence.

## Hard rules baked in

- **No payment tool, ever** (§4d). `fees_readonly` returns printed
  balances only — no pay action, payment link or gateway field.
- **No write tools yet.** `apply_od` / `submit_grievance` are a later
  phase (§9P), off by default, separate consent scope, two-step confirm.
- **No network, no credentials, no hosting.** Dependencies are
  `serde`/`serde_json` only; there is no HTTP client in this crate.
  Hosted remote is decision gate **D3** (undecided) and is not built.
- **Consent gate, deny-by-default** (§4e): per-client, revocable (one
  student per server process; the client name is a self-asserted label
  for the student's own local client, bound at first `initialize` —
  re-initialize is refused, and `initialize` without a usable
  `clientInfo.name`/`protocolVersion` is refused rather than bound to
  a shared anonymous id — not authentication). Grant/revoke/check
  canonicalise the name exactly as `initialize` binds it. The binary denies every tool call unless run with
  `--demo`, which grants demo consent to read the mock data.
- **Honesty envelope:** every result carries a freshness stamp
  (`erp`/`cache`/`mock`, fetch time, age, stale flag). Stale data is
  returned flagged; session-expired and parser-drift are structured
  errors (`kind`/`message`/`retryable`/`action`), never empty or
  zeroed data. `profile` is redacted; timetable is code-only (no
  invented faculty/room); attendance carries no skip verdict until the
  75% rule is sourced; results stay empty until the ERP posts them.
- **Audit stub:** every tool-call attempt is recorded in memory
  (client, tool, outcome — never payloads or credentials), including
  refused ones: unknown/guessed payment tool names, calls before
  `initialize`, malformed calls, and calls hiding behind a broken
  JSON-RPC envelope (null/invalid id, unknown envelope keys, or a
  batch array). (Unparseable lines and notifications execute
  nothing and are not audited.) The log is capped at 1,000 entries;
  evictions are counted (`audit_dropped`), never silent, and a
  pre-`initialize` attempt records an empty client id, which no real
  client can bind. A non-mock result with no fetch time is flagged
  `freshness_unknown`, and a self-contradicting stamp (future/negative
  fetch time, age disagreeing with fetch time) is flagged
  `freshness_inconsistent` — neither is presented as stamped.
  One bad line (bad JSON, invalid UTF-8, over the 1 MiB cap) is a
  `-32700` parse error for that line; the server keeps serving.

## Tools (14, all read-only)

`attendance`, `attendance_history` (`course_code?`, `limit?`,
newest first), `timetable`, `today_classes`, `internal_marks`,
`results`, `fees_readonly`, `notices` (`limit?`, newest first),
`exam_schedule`,
`admit_card_status`, `courses`, `profile`, `placements`, `holidays`.

`ping` is answered before `initialize` (the one request MCP allows
first); `tools/list` and `tools/call` stay gated until then. Unknown
tools (including guessed payment/write names) are JSON-RPC
invalid-params errors; unknown arguments, unknown top-level params
keys (e.g. a `pay` beside `arguments`) and unknown envelope keys
(a `pay` beside `method`) are rejected, not ignored
(`_meta` in params is the one always-allowed extra).

## Run

```sh
cargo run -- --demo   # mock data, demo consent
cargo run             # consent gate denies all tool calls
cargo test
```

Stdout is the newline-delimited JSON-RPC channel; logs go to stderr.

Workspace member (like `../erp-proto`); CI also checks it in isolation.
When the real core lands, implement `core::CoreData` over
`erp-proto`/`erp-client`/`erp-analytics`/`mmate-core` with the same
cache/TTL, drift and auth-safety rules as the app.
