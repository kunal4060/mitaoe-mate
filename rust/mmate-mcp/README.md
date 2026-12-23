# mmate-mcp — MITAOE Mate MCP server

Local-stdio MCP server per `docs/PLAN.md` §4e (E25): a second consumer of
the same Rust core as the phone app, not a second data layer.

**Status: real cache-backed core + labelled mock.** The 14 read-only
tools, consent gate, freshness stamps and error taxonomy run over two
`CoreData` implementations: `CacheCore`, which reads the `erp_bridge`
envelope files the app already synced (`<data-dir>/erp-pages/real/…`,
decoded against the `erp-proto` page registry — names, cache paths,
schema versions and TTLs are never re-literalised here), and
`MockCore`, invented demo data served only behind `--demo`. A page
with no usable envelope (not synced, corrupt, wrong page/schema/term,
unreadable, term-scoped with no term configured, or not owner-verified
— see below) is a structured
`cache_unavailable` error — never mock data, an empty list or zeroed
numbers. How fresh/complete the underlying ERP sync is remains the
app's Phase F/G work; this server only ever reports what the cache
stamps prove, flagged stale past each page's registry TTL.

**Current status (23 Dec 2026): app wiring is done locally, push is
pending, and a live sitting is still unproven.** Until that live
sitting passes, real-data behaviour must not be claimed as proven.
Fees stay read-only in MCP (`fees_readonly` only): no payment tool,
pay action, payment link or gateway field.

## Hard rules baked in

- **No payment tool, ever** (§4d). `fees_readonly` returns printed
  balances only — no pay action, payment link or gateway field.
- **Owner-verified cache, never account-blind.** Every envelope
  carries the fetching student's owner stamp (SHA-256 hash of the
  username); `CacheCore` binds it to the stamp in the app's
  current-term record (`erp-pages/<namespace>/current-term.json`,
  the owner manifest) on every read. Another student's envelope,
  an unstamped pre-stamping orphan, or a missing/corrupt/unstamped
  manifest is `cache_unavailable` — a previous student's cache is
  never served because verification went missing. The stamp is
  never emitted in an answer or error.
- **No write tools yet.** `apply_od` / `submit_grievance` are a later
  phase (§9P), off by default, separate consent scope, two-step confirm.
  Filesystem access is read-only by construction (clippy bans the
  write spellings; cache reads are capped `File` reads).
- **No network, no credentials, no hosting.** Dependencies are
  `serde`/`serde_json` plus sans-I/O `erp-proto` (registry, payload
  types, stamp, term key only); there is no HTTP client, login,
  captcha or credential store reachable from any tool. Hosted
  remote is decision gate **D3** (undecided, flag-only) and is not
  built.
- **Consent gate, deny-by-default** (§4e): per-client, revocable (one
  student per server process; the client name is a self-asserted label
  for the student's own local client, bound at first `initialize` —
  re-initialize is refused, and `initialize` without a usable
  `clientInfo.name`/`protocolVersion` is refused rather than bound to
  a shared anonymous id — not authentication). Grant/revoke/check
  canonicalise the name exactly as `initialize` binds it. The binary denies every tool call unless run with
  `--demo`, which grants demo consent to read the mock data.
- **Honesty envelope:** a mock/demo core is disclosed in the
  `initialize` instructions (`DEMO MODE: … invented mock data, not
  ERP data`) before the first tool call, and every result carries a
  freshness stamp (`cache`/`mock`, fetch time, age, stale flag; a
  merged answer stamps its oldest input and is stale if any part
  is). Stale data is returned flagged; session-expired, parser-drift
  and cache-unavailable are structured errors
  (`kind`/`message`/`retryable`/`action`), never empty or zeroed
  data. Output is whitelist-built from the typed payloads:
  `profile` is redacted, notice attachment URLs are always withheld,
  timetable is code-only (no invented faculty/room, even from a
  tampered cache), attendance carries no skip verdict until the 75%
  rule is sourced, results stay empty until the ERP posts them, and
  `today_classes` prefers today's (IST) dashboard widget — including
  its honest holiday empty — else derives from the weekly grid and
  says so.
- **Audit stub:** every tool-call attempt is recorded in memory
  (client, tool, outcome — never payloads or credentials), including
  refused ones: unknown/guessed payment tool names, calls before
  `initialize`, malformed calls, calls hiding behind a broken
  JSON-RPC envelope (null/invalid id, unknown envelope keys, or a
  batch array), and case/whitespace lookalikes of the `tools/call`
  method itself (they dispatch nothing, but the attempt is logged). (Unparseable lines and notifications execute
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

## Shape alignment (`erp-proto`)

The cache core decodes the typed `erp-proto` payloads and re-emits
them whitelist-built in the shapes below; the mock mirrors the same
field names, pinned by exact key-set tests in
`tests/mock_alignment.rs`, and the cache path is covered end to end
over seeded envelopes in `tests/cache_core.rs`. Enum spellings match
`erp-proto`'s serde forms (`"Theory"`, `"Mon"`, `"Present"`,
`"Academic"`, `"Regular"`); `Other(String)` course/registration
kinds normalise to their printed label string, and `f32` figures
round to 4 decimal places (the ERP prints 79.2, not
79.19999694824219).

| Tool | `erp-proto` type mirrored |
|---|---|
| `attendance` | `AttendanceData` / `AttendanceSummary` / `AttendanceCourse` (`component`/`faculty_name`/`classes_od` are null when the printed shape has no such column — null is not zero) |
| `attendance_history` | `AttendanceEntry` (+ `course_code` per entry: the tool aggregates the per-course popup) |
| `timetable` | `TimetableData` / `TimetableSlot` (`faculty`/`room` explicit nulls) |
| `today_classes` | `TodayTimetableEntry` (+ joined `course_name`) |
| `internal_marks` | `InternalMarksData` / `InternalMarkComponent` |
| `results` | `ResultData` / `ResultSummary` (per-semester `summaries` as printed, top-level `sgpa`/`cgpa` mirroring the last row; empty `summaries`/`courses` and `published: false` until the ERP posts) |
| `fees_readonly` | `FeeStatus` / `FeeRow` per ledger under `academic`/`hostel`, incl. `receipt_date`/`receipt_no`/`cancelled` when printed (null when not; a `cancelled: "YES"` row is void and must not be counted in totals; `receipt_no` is text only, never a link; hostel null until a non-payment read source is verified) |
| `notices` | `Notice` / `NoticeAttachment` (`url: null` for session hrefs, as the parser emits) |
| `exam_schedule` | `ExamScheduleData` / `ExamSlot` + `registration_rows` (`ExamRegistrationRow`) |
| `admit_card_status` | `AdmitCardData` (seat numbers on `rows[].seat_no`) |
| `courses` | `CourseRegisteredData` / `RegisteredCourse` (incl. `section`/`course_status`/`exam_type`/`registration_type` verbatim, null when not printed) |
| `profile` | Redacted subset of `StudentProfile` (name/branch/semester only, by design) |
| `placements` | `PlacementData` / `PlacementDrive` |
| `holidays` | `HolidaysData` / `Holiday` |

Deliberate divergences, and only these: `demo: true` and `note`-style
honesty extras are MCP-envelope fields (the real namespace never
emits `demo`; the demo namespace must); `fetched_at_unix` lives only
in the freshness envelope, never duplicated or faked inside `data`;
aggregate wrappers above where one tool merges ERP pages; `profile`
redaction; notice attachment `url` always null and admit-card
`extra` dropped (unverified columns never leave through MCP);
exam-registration `extra` kept except credential/payment-shaped
labels.

## Hostile-input contract

One bad line never kills the session and never executes anything:
over the 1 MiB cap, invalid UTF-8, raw NUL/control bytes, malformed
or deeply nested JSON (serde recursion limit), concatenated
messages and JSON scalars are per-line typed errors (`-32700` /
`-32600`); unknown tools/methods are `-32602` / `-32601`; unknown
keys are rejected at envelope, `params` and `arguments` level
(`_meta` is the one allowed extra and is never forwarded to the
core); argument values are type/range/length-checked
(`limit` 1–500 / 1–200, `course_code` ≤128 chars, control-free) and
never echoed back. Duplicate JSON keys keep the last value
(`serde_json::Value` semantics) — safe here because whatever
survives parsing is then validated, consent-checked and audited
exactly, so a duplicate can choose which single read runs but
cannot smuggle a second execution or an unlisted tool; pinned by
test so a parser change is a deliberate event. A panicking core
fails one call as a structured `internal` tool error, audited,
session intact. Coverage: `tests/hostile_inputs.rs`,
`tests/group_e_regressions.rs`, `tests/mcp.rs`.

## Run

```sh
# Real data: read the app's synced cache, grant one named client.
cargo run -- --cache-dir <app-data-dir> \
             --session 2026-27 --semester "Sem 5" \
             --allow-client claude-code
cargo run -- --demo   # mock data, demo consent
cargo run             # no cache configured; consent gate denies all
cargo test
```

`--cache-dir` is the app data folder containing `erp-pages/`;
`--session`/`--semester` name the current term (labels only, never
credentials) and may be omitted, in which case term-scoped pages
report `cache_unavailable` while global pages still read (owner
verification against the app's current-term record applies either
way; a cache the app has not term-stamped yet reports
`cache_unavailable` until it syncs).
`--demo-namespace` beside `--cache-dir` serves the fictional demo
mirror through the real read path, disclosed as demo mode. Argument
parsing is exact-shape: `--demo` combined with anything, repeated
singleton flags, missing or flag-shaped values are usage errors.

Stdout is the newline-delimited JSON-RPC channel; logs go to stderr.

Workspace member (like `../erp-proto`); CI also checks it in isolation.
The cache reader mirrors `mmate-core`'s `erp_bridge::cache_io` layout
and envelope rules as a reader only — if that format changes, this
crate must change with it (a drifted reader reports
`cache_unavailable`, never wrong numbers).
