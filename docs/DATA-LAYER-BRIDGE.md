# Data-layer bridge — MITAOE Mate

How parsed ERP data reaches app screens, what was missing on 22 Dec 2026,
and the first clean bridge increment. Companion to
`docs/ERP-DATA-LAYER.md` (ERP structure/pages) and
`docs/PHASE-F-AUTH-DESIGN.md` (login/session). **Payment is permanently
out** — fees are read-only display in app and MCP, no pay/gateway/
hand-off anywhere. No ERP login was attempted for this work; everything
below is fixture-tested.

## Audit: how data reaches screens today (22 Dec 2026)

Two parallel worlds exist, and only one of them reaches a screen:

```
LEGACY PATH (live in the app, VTOP-shaped)
  vtop-client spec ──fetch──▶ vtop-proto payload ──JSON cache──▶
  pages/<semester-id>/<page>.json ──read_page──▶ vtop-analytics records
  (Attendance, Timetable, Marks, …) ──BoltFFI PageContent──▶
  Kotlin rememberPage<T>(PageId) ──▶ Compose screens

ERP PATH (parsed, but stops before the app)
  erp-proto PageSpec registry (25 visited pages + hostel_fees suspended)
  parsers ──▶ typed payloads (AttendanceData, FeeStatus, NoticesData, …)
  cache_guard / term / pagespec::cache_path designed
  ✗ no transport/session fetch (request builders = ReconPending)
  ✗ no cache writer/reader in vmate-core
  ✗ no domain records, no PageId/PageContent variants
  ✗ no BoltFFI exports, no generated Kotlin types
  ✗ no screen consumption
```

Evidence, concretely:

- `erp-proto` is depended on by exactly one app crate, `vmate-core`,
  and used there in two places only: `vtop_recent` (excluded payment
  menu labels) and `demo/tests` (the demo bundle's `fees`/`notices`
  pages deserialize as `erp_proto::types::{FeeStatus, NoticesData}`).
  No production code path parses, caches or converts an ERP payload.
- FFI surface (`rust/vmate-ffi/src/pages.rs`) exports only legacy
  records from `vtop-analytics`; `PageId`/`PageContent`
  (`rust/vmate-domain/src/policy/page_state.rs`) have no fees, notices,
  timetable-ERP, or any ERP variant. Kotlin bindings are generated
  (`boltffi generate kotlin --deny-skipped`, mise setup), so any new
  FFI type needs a bindings regen + app build to land.
- Cache layer (`vmate-core` `read_page`/`fetch`, `store/fs.rs`
  `write_atomic`) serves the legacy `pages/<semester-id>/<page>.json`
  layout. The ERP layout (`pages/<session>/<semester>/<cache_file>`,
  popups per course code) exists only as `PageSpec::cache_path` in
  `erp-proto`; nothing writes or reads it.
- Demo/mock path: the embedded demo bundle
  (`rust/vmate-core/assets/demo.json`, schema 1) carries legacy-shaped
  pages plus ERP-shaped `fees`/`notices`. The Fees and Notices screens
  do not read even those: `FeesScreen(data: FeesData = mockFees)` and
  `mockNotices` are hardcoded Kotlin mocks, labelled demo data. The
  Attendance/Timetable screens read the legacy `PageId` watch.
- Sync/watch (`vmate-core/src/sync/`) is wired to the legacy page set
  only; there is no ERP sync sweep, change-inbox diff, or TTL walk over
  `erp_proto::pagespec::each()`.

## Implemented: first bridge increment (22 Dec 2026)

`rust/vmate-core/src/erp_bridge.rs` (+ `erp_bridge/tests.rs`), public
module `vmate_core::erp_bridge`. It fits the existing architecture
(proto payload cached as JSON → ready-to-draw records on read, the
legacy pattern) with clean MITAOE shapes — no legacy VTOP type reused.

```
transport body (future session layer; fixture today)
  │  PageSpec::parse
  ▼
erp-proto typed payload ──cache_guard::decide_for_spec──▶ keep / reject
  │  ingest(): Store { cache_path, json, suspect_empty, payload }
  ▼
stamped envelope JSON { page, stamp{term, generation, fetched_at,
  schema_version}, payload }  at PageSpec::cache_path
  │  decode_cache(): refuses corrupt / wrong-page / stale-schema /
  │                 wrong-term envelopes
  ▼
domain records (derived at read, never cached):
  ErpAttendance · ErpTimetable · ErpFees · ErpNotices
  │  (next increment)
  ▼
BoltFFI exports + PageId/PageContent + generated Kotlin + screens
```

What it does:

- `ingest(spec, query, generation, fetched_at, existing_json, body)` —
  the sync seam: derives the cache path (term-scoped page without a
  term is refused before parsing), reads the existing envelope to
  classify absent/empty/non-empty (corrupt counts as absent — nothing
  renderable to protect), parses, and applies the cache guard: drift
  or empty-over-non-empty keeps the good cache, first-fetch empty on
  an expected-non-empty page stores as suspect. The caller owns the
  fetch and the atomic file write; this seam owns parse + guard +
  envelope, so it is fully testable with no ERP session.
- `encode_cache` / `decode_cache` — the stamped envelope round-trip.
  The stamp is `erp_proto::cache_guard::PageStamp` as already
  designed; no session href, cookie or credential can enter it.
- Domain records for the four highest-value pages, derived display
  values resolved once in Rust so Kotlin renders, never recomputes:
  - `ErpAttendance` — ERP-printed percent preferred, computed
    fallback, counts/summary consistency flags, planner verdicts
    withheld (`None`) while the OD rule is unmeasured.
  - `ErpTimetable` — slots ordered Mon→Sun then start time; no
    faculty/room fields exist to invent; course name stays `None`
    until a Course Registered join fills it.
  - `ErpFees` — read-only rows + instalments (paise), balance/due
    sums, cleared + next-due verdicts. No pay/gateway/hand-off field
    in the record or the cached payload (test-pinned).
  - `ErpNotices` — attachment affordance lifted; URL only ever a plain
    public https URL (session hrefs already dropped by the parser).
- Domain records derive serde and their shape is round-trip-pinned by
  tests, so the FFI increment is a binding change, not a data change.

Deliberately not done here: BoltFFI exports / Kotlin bindings regen /
`PageId` variants / screen wiring (needs an app build to verify, and
the coordinator owns push/build), any transport or login code, and
domain records for the remaining 21 pages (same pattern, page by page
as screens adopt them).

### Tests (exact counts, 22 Dec 2026, local cargo)

- New: 8 bridge tests (fixture → parse → envelope round-trip → domain
  for attendance/timetable/fees/notices; domain serde round-trip;
  corrupt/wrong-page/schema/term refusal; drift keeps good cache;
  term-less ingest refused).
- `cargo test -p erp-proto -p vmate-core`: erp-proto **156 passed**
  (86 unit + 14 + 23 + 15 + 9 + 9 integration), vmate-core **379
  passed, 1 ignored**, 0 failed.
- `cargo clippy -p vmate-core -p erp-proto --all-targets -- -D
  warnings`: clean. `cargo fmt --check` on both crates: clean.

## Implemented: bridge increment 2 (22 Dec 2026)

Same pattern, next high-value pages. `ingest`/`encode_cache`/
`decode_cache` were already generic over the payload, so the seam
needed no extension and the increment-1 pages are untouched. New
domain records in `erp_bridge.rs`, derived at read, absent optionals
stay `None` (never 0/invented), corrupt figures (NaN/inf/negative)
become `None`:

- `ErpInternalMarks` + `ErpInternalMarksDetail` (popup, per course
  code) — obtained total over declared components only, declared
  count, percent over declared components' printed maxima (withheld
  while any declared maximum is unprinted).
- `ErpResults` — provisional/unverified schema flagged in-record
  (`schema_verified: false`), `is_published`, credit total only when
  every course printed credits; empty state stores confirmed-empty.
- `ErpExamSchedule` — sittings ordered date→start, regular/backlog
  counts, backlog flag; no venue/seat fields to invent.
- `ErpHolidays` (date order, weekday only as printed),
  `ErpPlacements` (date order, undated last, salary verbatim text).
- `ErpCourseRegistered` — credit total, audit/honor/backlog counts,
  slip affordance; plus `ErpTimetable::fill_course_names`, the
  read-time join that fills absent slot names by course code.
- `ErpProfile` — redacted subset (name/PRN/programme/branch/semester/
  division/batch + derived subtitle); email, phone and generic
  `extra` dropped, no credential field exists, manual redacted
  `Debug` mirroring `erp-proto`.

Tests: 10 new bridge tests (fixture → ingest → envelope round-trip →
domain per page incl. detail popup; profile redaction pinned;
absent-optionals/corrupt-figure honesty; serde round-trip for all new
records). `vmate-core` 379 → **389 passed, 1 ignored**; `erp-proto`
156 at increment start and growing under parallel parser-test work
(512 passed, 0 failed at last count, 22 Dec ~08:11 IST) — recheck
before quoting. `cargo clippy -p vmate-core --all-targets -- -D
warnings` clean, `cargo fmt --check` clean on both crates;
`erp-proto --all-targets` clippy was red only on parallel in-progress
parser tests (`let _ =` on must-use), not on bridge code. No push, no
app build, no ERP login.

## Gap list (in dependency order)

1. **FFI + screens increment** — `#[boltffi::data]` on the domain
   records (or mirrors in `vmate-domain`), `PageId`/`PageContent`
   variants for fees/notices first (screens exist, mock-fed), bindings
   regen, `rememberPage` wiring, mock data deleted per screen as its
   page lands. Blocked only on a build slot, not on any decision.
2. **Cache file I/O + sync sweep** — `Core` methods writing/reading
   envelopes via the existing `store` fs port at `cache_path`, TTL
   walk over `pagespec::each()`, change-inbox diffs. Demo bundle can
   seed envelopes so demo mode exercises the real read path.
3. **Domain records for the remaining pages** — dashboard, exam
   registration, admit card, student detail, OD records, assignments,
   mentor, feedback, grievance, disciplinary, revaluation,
   marks-details. (Internal marks + detail, exam schedule, profile,
   course registered + timetable name join, placement, holidays and
   results landed in bridge increment 2 above.)
4. **Transport/session** — Phase F auth design implementation: login
   mechanics capture, label→href discovery, request builders stop
   returning `ReconPending` page by page. Needs a student-present
   capture session; credentials never in repo/chat.
5. **Real-layout parser extraction** — mock `data-*` scanning replaced
   per page as redacted captures land; typed outputs unchanged.
6. **MCP alignment** — `mmate-mcp` mirrors erp-proto types; point it at
   the same domain records once FFI shapes settle, fees read-only.

## Pending decisions (flag-only, not decided here)

- **D1 legacy delete-vs-freeze** (8 server crates + legacy VTOP client
  graph): the bridge does not depend on the outcome — it lives in
  `vmate-core` beside the legacy path and survives either way; if D1
  deletes, `erp_bridge` + `erp-proto` are the keepers and the legacy
  `pages/` modules are what goes. Full bridge completion (screens on
  ERP data, legacy screens removed) is what D1 gates, not this
  increment.
- **D3** (remote MCP hosting/credential custody), **targetSdk**,
  **cloud backup**, **themes/Wrapped in v1**, **font**, **icon
  variant**: untouched by this increment, still Kunal's call.
- OD-counts-as-present rule, instalment/hostel-fee read source, SGPA
  schema: capture questions (`docs/ERP-DATA-LAYER.md`), not decisions;
  the bridge withholds planner verdicts until measured.
