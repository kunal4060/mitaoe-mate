# Data-layer bridge — MITAOE Mate

How parsed ERP data reaches app screens, what was missing on 22 Dec 2026,
the clean bridge increments that landed that day, and the exact gaps
still open (gap list at the end — that list, not the audit snapshot
below it, is the current truth).

**Current truth (23 Dec 2026):** `REAL_ERP_LOGIN_ENABLED = true` with **manual captcha only**; real ERP wiring is done (fetch / sweep / term discovery / owner stamp); demo stays separate and labelled; **payment never, fees read-only**; auto-captcha is uncalibrated/off; branch `wiring-real-erp` push is pending. Earlier demo-only / hard-disabled status lines below are dated history, not current truth. The 22 Dec audit snapshot below ("no transport", "not wired",
mock-fed screens) is history where it conflicts with this.

**Post-wiring update (23 Dec 2026, local tree — not pushed):** the
11 implemented pages (Dashboard, Exam registration, Registered
courses, Placement, Mentor, Grievance, Feedback, Student detail,
Admit card, Assignments, OD) now have their bridge converters,
cached/fetch accessors and watch rows done, so real-account data and
the labelled demo bundle read through the same watch → envelope →
record path. Demo seeding covers the bundle's **26 keys** (demo
namespace + demo owner stamp only, never a real account's cache).
Demo-vs-real judgement is the **predicate-guarded multi-identity**
rule everywhere it is judged: any real identity in either slice wins,
blank/padded identities judge nothing, and the standing/demo signal
counts only when nobody is named — demo data must never render under
a real identity, or vice versa. The **exam-fee guard** is in:
"Apply for Exam Fees" (and its spelling/route variants) is refused
everywhere Online Payment is — menu, search, recents, navigation,
external open and form submit — while read-only Fees Details / Exam
Feedback stay listed; **payment never, fees read-only** (unchanged).
**Security F1/F2 fixes are in.** Theme packs carry their Material 3
**Fixed** colour roles (identical in light/dark/pure-black, per the
M3 definition) and per-pack **icon** overrides; whether themes /
Wrapped ship in v1 is still Kunal's pending decision, not settled
by this work. Local test snapshot (23 Dec 2026, pre-push tree; counts only, not a green claim): Kotlin 906/848/58 discovered @Test methods; mmate-core demo-filter 24, erp_recent 22; last recorded full mmate-core run 442 pass / 1 fail — failing test, run time and command not recorded, and no re-run is recorded after the 05:48 IST erp_recent.rs/demo.rs edits, so treat the 442/1 figure as stale until re-run. Manual captcha only; auto-captcha uncalibrated. No push, CI-green or APK claimed for this state. Those proofs come only after the branch is pushed and CI runs on that head, and
live ERP proof still needs the student-present manual-captcha
sitting. Pending decisions stay pending (flagged, not decided):
backup/data-extraction scope, D2 name/distribution, D3 MCP
hosting/credential custody, themes/Wrapped in v1 (full register in
docs/COORDINATION.md "Open decisions"). Companion to
`docs/ERP-DATA-LAYER.md` (ERP structure/pages) and
`docs/PHASE-F-AUTH-DESIGN.md` (login/session). **Payment is permanently
out** — fees are read-only display in app and MCP, no pay/gateway/
hand-off anywhere. No ERP login was attempted for this work; everything
below is fixture-tested.

## Audit: how data reaches screens today (22 Dec 2026)

Two parallel worlds exist, and only one of them reaches a screen:

```
LEGACY PATH (live in the app, ERP-shaped)
  page-client spec ──fetch──▶ page-proto payload ──JSON cache──▶
  pages/<semester-id>/<page>.json ──read_page──▶ erp-analytics records
  (Attendance, Timetable, Marks, …) ──BoltFFI PageContent──▶
  Kotlin rememberPage<T>(PageId) ──▶ Compose screens

ERP PATH (audit snapshot, morning 22 Dec — increments below closed
most of this; see gap list for what is actually left)
  erp-proto PageSpec registry (then 25 visited pages; now 22 active —
  marks_details/disciplinary/revaluation_details disabled, no real page)
  parsers ──▶ typed payloads (AttendanceData, FeeStatus, NoticesData, …)
  cache_guard / term / pagespec::cache_path designed
  ✗ then: no transport/session fetch (builders = ReconPending)
  ✗ then: no cache writer/reader, no domain records, no FFI, no screens
  ✓ since: cache I/O, domain records (11 pages), fees/notices FFI,
    sync sweep, MCP cache-backed reader — details below
```

Evidence, concretely:

- `erp-proto` is depended on by exactly one app crate, `mmate-core`,
  and used there in two places only: `erp_recent` (excluded payment
  menu labels) and `demo/tests` (the demo bundle's `fees`/`notices`
  pages deserialize as `erp_proto::types::{FeeStatus, NoticesData}`).
  No production code path parses, caches or converts an ERP payload.
- FFI surface (`rust/mmate-ffi/src/pages.rs`) exports only legacy
  records from `erp-analytics`; `PageId`/`PageContent`
  (`rust/mmate-domain/src/policy/page_state.rs`) have no fees, notices,
  timetable-ERP, or any ERP variant. Kotlin bindings are generated
  (`boltffi generate kotlin --deny-skipped`, mise setup), so any new
  FFI type needs a bindings regen + app build to land.
- Cache layer (`mmate-core` `read_page`/`fetch`, `store/fs.rs`
  `write_atomic`) serves the legacy `pages/<semester-id>/<page>.json`
  layout. The ERP layout (`pages/<session>/<semester>/<cache_file>`,
  popups per course code) exists only as `PageSpec::cache_path` in
  `erp-proto`; nothing writes or reads it.
- Demo/mock path: the embedded demo bundle
  (`rust/mmate-core/assets/demo.json`, schema 1) carries legacy-shaped
  pages plus ERP-shaped `fees`/`notices`. The Fees and Notices screens
  do not read even those: `FeesScreen(data: FeesData = mockFees)` and
  `mockNotices` are hardcoded Kotlin mocks, labelled demo data. The
  Attendance/Timetable screens read the legacy `PageId` watch.
- Sync/watch (`mmate-core/src/sync/`) is wired to the legacy page set
  only. The ERP sync sweep itself landed in `erp_bridge::sweep`
  (below); it is not yet driven by watch/scheduling or a real
  transport.

## Implemented: first bridge increment (22 Dec 2026)

`rust/mmate-core/src/erp_bridge.rs` (+ `erp_bridge/tests.rs`), public
module `mmate_core::erp_bridge`. It fits the existing architecture
(proto payload cached as JSON → ready-to-draw records on read, the
legacy pattern) with clean MITAOE shapes — no legacy ERP type reused.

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
  - `ErpAttendance` — ERP-printed percent (`erp_percent`) kept apart
    from the app-derived `computed_percent` (labelled extras only,
    never the badge figure; Kunal 22 Dec 2026), summary fields are
    the ERP summary boxes verbatim (never the row sum),
    counts/summary consistency flags, planner verdicts withheld
    (`None`) while the OD rule is unmeasured.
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
- `cargo test -p erp-proto -p mmate-core`: erp-proto **156 passed**
  (86 unit + 14 + 23 + 15 + 9 + 9 integration), mmate-core **379
  passed, 1 ignored**, 0 failed.
- `cargo clippy -p mmate-core -p erp-proto --all-targets -- -D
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
records). `mmate-core` 379 → **389 passed, 1 ignored**; `erp-proto`
156 at increment start and growing under parallel parser-test work
(512 passed, 0 failed at last count, 22 Dec ~08:11 IST) — recheck
before quoting. `cargo clippy -p mmate-core --all-targets -- -D
warnings` clean, `cargo fmt --check` clean on both crates;
`erp-proto --all-targets` clippy was red only on parallel in-progress
parser tests (`let _ =` on must-use), not on bridge code. No push, no
app build, no ERP login.

## Implemented: bridge increment 3 — cache file I/O (22 Dec 2026)

`rust/mmate-core/src/erp_bridge/cache_io.rs` (+ `cache_io/tests.rs`),
the caller-owned half of the `ingest()` seam, over the existing
`store` filesystem port (`RealFs` in production — temp + rename,
synced, owner-only — and the in-memory mock with crash/`ENOSPC`
fault injection in tests; no device, session or network). Layout:

```
<data_dir>/erp-pages/real/<session>/<semester>/<cache_file>   term-scoped
<data_dir>/erp-pages/real/<cache_file>                        global
<data_dir>/erp-pages/real/…/<stem>/<arg>.json                 popups
<data_dir>/erp-pages/demo/…                                   demo mirror
```

The spec's `cache_path` supplies everything below the namespace; its
`pages/` prefix is deliberately not the on-disk root, because that
tree is the legacy ERP cache — sharing it would make ERP teardown
indistinguishable from legacy teardown, risk folder collisions, and
route ERP files through the legacy demo-preview RAM overlay.

- `ErpCache::read` — envelope or `None`: corrupt/truncated/non-UTF-8/
  oversize/wrong-page/wrong-schema/wrong-term all read as absent
  (refetch); a genuine I/O failure is an error, never absence, so a
  suspect-empty write cannot overwrite an unreadable good cache.
- `ErpCache::store` / `ingest_and_store` — atomic write only when
  the cache guard says store; paths derived from spec + query here,
  never from caller strings (term-scoped page without a term refused
  before any file is touched). Generation monotonicity: a write
  older than the stored envelope's `SyncGeneration` is refused
  (`StaleGeneration`, bytes untouched); equal/newer store, corrupt
  never blocks. `stamp_age_secs`/`is_fresh` expose TTL judgement for
  the sync sweep.
- Demo/real separation is structural (distinct directories) and
  identity-gated at the `Core` wrappers (`erp_cache_read` /
  `erp_cache_ingest`): real only signed in as a real student, demo
  only as the persistent demo account, neither during the RAM-only
  demo preview (zero-disk-writes promise; seeding ERP demo envelopes
  into that RAM store is the FFI increment's job). Serialised by a
  new `store::Locks::erp_cache` file lock.
- Sign-out teardown wired into `Core::forget_held` (sign-out,
  student switch, dev clear-all) beside the legacy `pages/` removal:
  `teardown_all` deletes the whole `erp-pages/` root (both
  namespaces, temp orphans included) and verifies the postcondition
  (root gone) before reporting success; failure is logged loud,
  never swallowed. No-op during demo preview. Crash `.tmp` orphans
  under the root are already covered by `Core::sweep_temporary`.

Tests: 13 new cache-I/O tests over the mock filesystem (term/global/
popup paths, corrupt = absent in 6 shapes, generation refusal,
guard-only writes, crash + `ENOSPC` leaving the previous envelope
whole, demo never overwriting real, namespace + full teardown with
legacy/sibling files intact, freshness saturation, signed-out
identity refusal, `Core::forget` teardown wiring). Baseline
**389 passed, 1 ignored** verified before the increment; +13 new.
No push, no app build, no ERP login, no transport.

## Implemented: FFI increment — fees/notices (22 Dec 2026)

Rust side of gap 1, fees/notices first (screens exist, mock-fed).
Design: the records could not stay in `mmate-core` — `PageId`/
`PageContent` live in `mmate-domain` and the dependency runs
core → domain, so (like the legacy `erp-analytics` records below the
domain) the FFI records live below the watch:

- `ErpFeeRow` / `ErpFeeInstallment` / `ErpFees` / `ErpNotice` /
  `ErpNotices` moved verbatim to `rust/mmate-domain/src/erp_pages.rs`
  with `#[cfg_attr(feature = "ffi", boltffi::data)]` (the existing
  pattern; `mmate-ffi` enables `mmate-domain/ffi`). Serde shape
  unchanged and test-pinned, including no pay/gateway/hand-off field.
- `mmate_core::erp_bridge` re-exports the five types (one bridge path
  for callers) and conversion is now `fees_record(&FeeStatus)` /
  `notices_record(&NoticesData)` — a `From` impl would be an orphan
  (neither type local to core). Derived sums/verdicts unchanged.
- `PageId::Fees` / `PageId::Notices` (`name`/`sync_name` `fees`/
  `notices`, display `Fees`/`Notices`) and `PageContent::Fees { data:
  ErpFees }` / `Notices { data: ErpNotices }` in
  `mmate-domain/src/policy/page_state.rs`; `page_label` in sync.
- Watch row: deliberately none yet. `row()` returns `None` for
  fees/notices (like `CoursePageCourse`), so a watch reads no cache
  and the fetch refuses with `page not wired yet: fees` — honest
  failure, never mock or legacy-shaped data. The row lands when it
  can read bridge cache envelopes (gap 2) and a fetch exists (gap 4);
  that is one `row!` entry + `cached_fees`/`fetch_fees` on `Core`.
- Kotlin, minimal and compile-safe in the same commit: CI runs
  `mise run rust-android` (boltffi pack = bindings regen) before
  `./kotlin build`, and `PageContent.payload()` already had an `else`
  branch, so adding the two `is PageContent.Fees/Notices -> data`
  lines in `core/.../data/Page.kt` is the only Kotlin change. No
  screen consumes them yet; mocks untouched.
- The other 9 bridge records move the same way, page by page, as
  their screens adopt them — no big-bang move.

Tests: 4 new (domain record serde round-trip + payment-field absence;
page names/content variants; bridge record rides `PageContent`
unchanged; watch has no fees/notices row and refuses by name).
Counts at increment end (local cargo, parallel cache-I/O and
erp-proto work landing concurrently — recheck before quoting):
`mmate-core` 389 baseline → **405 passed, 1 ignored** (2 of the +16
are this increment's; the rest parallel cache-I/O), `mmate-domain`
222 → **224 passed** (+2 here). `cargo check -p mmate-ffi` clean
(boltffi types compile); clippy/fmt results in the increment report.

### Kotlin wiring checklist (exact, for the screen increment)

Prerequisite: watch row above (cache read at minimum, so demo/real
envelopes can feed the screens before transport exists).

1. Bindings: nothing to hand-write — regen in CI emits `ErpFees`,
   `ErpFeeRow`, `ErpFeeInstallment`, `ErpNotices`, `ErpNotice`,
   `PageId.Fees/Notices`, `PageContent.Fees/Notices` in
   `mitaoemate.core`. Verify `--deny-skipped` stayed green (a skipped
   type would mean a field boltffi cannot carry).
2. Fees screen (`features/fees/.../FeesFeature.kt` currently
   `FeesScreen()` defaulting to `mockFees`): take
   `val page = rememberPage<ErpFees>(PageId.Fees)` and render
   `PageState` (Loading/Failed/Ready) like AttendanceScreen; delete
   `mockFees` + `FeesData.isDemo` path only when Ready data can
   actually arrive (demo bundle seeding envelopes is gap 2), else the
   demo account loses its labelled demo screen for nothing.
   - **Unit decision, do not silently convert:** `ErpFees` amounts
     are paise (`Long`); Kotlin `FeesData`/`FeeHead` amounts are
     whole rupees. Either move `FeesData` to paise end-to-end
     (preferred; update `FeesMathsTest`) or convert with explicit
     remainder handling — never `paise / 100` truncation.
   - Field mapping: `rows[]` → heads (`category`→name,
     `appliedPaise`/`paidPaise`; `excessPaise`/`outstandingPaise`
     have no `FeeHead` slot today — screen either shows them or the
     record keeps them unshown, a design call), `installments[]` → `FeeInstalment` (`label`/
     `dueDate`/`payablePaise`/`finePaise` are nullable in Rust,
     non-null in Kotlin — absent stays absent, never invented;
     `paid` has no Rust field: derive only from a printed rule, do
     not guess), `isCleared`/`nextDueDate`/`outstandingPaise` replace the
     Kotlin-side `allPaid`/`nextDue` recomputation (Rust already
     resolved them; Kotlin renders, never recomputes).
   - Read-only stays absolute: no pay button/link/hand-off added in
     wiring, whatever the ERP page offers.
3. Notices screen (`NoticesFeature.kt` → `NoticesScreen()` mock):
   `rememberPage<ErpNotices>(PageId.Notices)`, same PageState
   rendering; delete `mockNotices` under the same demo-seeding
   condition as fees, keeping the `visibleNotices` demo gate until
   then.
   - Field mapping: `ErpNotice.id/date/category/body/source/
     expiresOn` are nullable, Kotlin `Notice` fields are non-null
     (`body: List<String>`, `group` derived from date) — mapping
     must keep absent absent (empty body list, no invented date/
     category; blank-id synthetic-id rule in `visibleNotices`
     already covers `id = null`). `hasAttachment`/
     `attachmentLabel`/`attachmentUrl` → `attachment` label only;
     the URL is plain public https or absent, never a session href.
     `unread` stays local read-state, not an ERP field.
4. Per screen, in the same change: mock file deleted, its tests
   re-pointed at the record mapping, demo label only where demo data
   can still appear, and an app build watched green before the next
   screen (bindings regen is CI-only; there is no local Android SDK
   check).

## Implemented: timetable page swap (22 Dec 2026)

The fees/notices pattern applied to a term-scoped page, legacy row
replaced (not beside it):

- `ErpTimetable` / `ErpTimetableSlot` moved to
  `mmate-domain/src/erp_pages.rs` with `boltffi::data`, re-exported
  from `erp_bridge`; conversion is `timetable_record(&TimetableData)`
  and the Course Registered join is
  `fill_timetable_course_names(&mut …)` (orphan rule, as fees).
  `PageContent::Timetable` now carries `ErpTimetable`.
- Watch row: `PageId::Timetable` reads the bridge envelope under
  the identity's **stored current term**
  (`erp-pages/<ns>/current-term.json`, reserved name, teardown
  deletes it with the namespace). No stored term reads absent and
  the real fetch refuses (`erp transport not wired yet: timetable`,
  remote-config pause still honoured first) — a term is never
  derived by parsing a legacy semester id. Demo seeding writes the
  term from the bundle payload's own session/semester labels;
  Phase F session discovery owns the real one. Timetable left the
  `ErpBridgePage` dispatch, the background sync schedule and the
  stale sweep until the transport can fetch it (fees/notices were
  never scheduled either).
- `mmate-core/src/pages/timetable.rs` (legacy cached/fetch/
  next-classes/agenda) deleted. `cached_timetable`/`fetch_timetable`
  are the clean accessors in `erp_bridge/cache_io.rs`;
  `timetable_days` rebuilds bare held days from the clean weekly
  slots (no calendar-mark/attendance/exam joins — those pages have
  not swapped), and `now` reads scheduled days from it.
- Demo bundle: `timetable` page is the clean `TimetableData` shape
  (slot + code + name, faculty/room `null`), seeded as a
  demo-namespace envelope + stored term at demo sign-in.
- Kotlin: `TimetablePage` is `rememberPage<ErpTimetable>` for demo
  and real alike (demo labelled), 1:1 adapter to the mirror record,
  screen is a weekday-grouped slot list — no room/faculty/agenda
  surface carried over blank. PDF export and the widget stamp read
  the clean record. Bindings regenerated (`boltffi generate kotlin
  --deny-skipped` + `gen-kmp-ffi.py`); Kotlin compile proof is CI.

## Implemented: attendance page swap (22 Dec 2026)

The fees/notices pattern applied to attendance, legacy row
replaced (not beside it):

- `ErpAttendance` / `ErpAttendanceCourse` moved to
  `mmate-domain/src/erp_pages.rs` with `boltffi::data`, re-exported
  from `erp_bridge`; conversion is `attendance_record(&AttendanceData)`.
  `PageContent::Attendance` now carries `ErpAttendance`.
- Planner/next-class salvage lives in clean domain
  (`mmate-domain/src/attendance_planner.rs`): `planner_verdict`
  takes an explicit `AttendanceRule` and `next_classes` /
  `next_class` read the clean weekly timetable slots. MITAOE's
  threshold and OD-counting rule are unmeasured, so the bridge
  converts under `AttendanceRule::UNKNOWN` — **unknown rule means
  no verdict**, `skippable` / `classes_needed` stay `None`, and no
  threshold (75 or any other) is hard-coded on the attendance
  path; the old `attendanceThreshold` FFI export is gone.
- Watch row: `PageId::Attendance` reads the bridge envelope under
  the identity's stored current term; no stored term reads absent
  and the real fetch refuses (remote-config pause honoured first).
  Attendance left the `ErpBridgePage` dispatch, the background
  sync schedule and the stale sweep until the transport can fetch
  it. Class-by-class history has no bridge record yet (gap 3):
  the detail page reads absent and its fetch refuses honestly,
  mismatched/stale/outlook answer empty, and the legacy history
  cache is never served.
- `mmate-core/src/pages/attendance.rs` deleted.
  `cached_attendance` / `fetch_attendance` are the clean accessors
  in `erp_bridge/cache_io.rs`; assistant, `now` advice, Wrapped,
  change-inbox course names, the widget and timetable prefetch
  read the clean record (Wrapped through a field-faithful legacy
  adapter, histories empty).
- Demo bundle: `attendance` page is the clean `AttendanceData`
  shape (summary boxes + course rows, unprinted OD `null`),
  seeded as a demo-namespace envelope at demo sign-in when its
  session/semester labels match the stored demo term; the legacy
  `attendance@…` / `full_attendance@…` bundle pages are gone.
- Kotlin: `AttendancePage` is `rememberPage<ErpAttendance>` for
  demo and real alike (demo labelled), 1:1 adapter to the mirror
  record; the screen is summary card + course rows with the
  ERP-printed percent badge, Absent/OD verbatim and one
  planner-unknown note instead of skip/attend advice. The legacy
  calculator/detail/outlook/standing UI and its tests are deleted;
  the guide states the unknown-rule position. Bindings
  regenerated; Kotlin compile proof is CI.

## Implemented: MCP cache-backed reader + proto shape completions (22 Dec 2026)

- **MCP cache-backed done**: `rust/mmate-mcp/src/cache_core.rs`
  (`CacheCore`, wired in `main.rs` as the real data path) reads the
  same `erp_bridge` envelope files read-only — never writes/creates/
  deletes a cache file, absent/corrupt/wrong-schema cache is a
  structured `cache_unavailable` error (never mock, never invented
  zeros), freshness/stale from the envelope stamp (merged tools stamp
  the oldest input), whitelist output (profile redacted, notice
  attachment URL withheld, credential/payment-shaped extras dropped),
  demo namespace labelled `source: mock` + `demo: true`. No network,
  no login, no credentials; hosted/remote stays D3-gated. Fees
  read-only, no payment/write surface.
- **Attendance percent split done**: `ErpAttendanceCourse` carries
  `erp_percent` (ERP-printed, the badge figure) apart from
  `computed_percent` (app-derived, labelled extras only) — bridge
  increment 1 above; summary boxes verbatim, planner verdicts still
  withheld while the OD rule is unmeasured.
- **Results summaries — done, page swapped**: `erp-proto`
  `ResultData.summaries: Vec<ResultSummary>` parses the real Result
  Details per-semester summary rows (registered/failed courses,
  registered/earned credits, SGPA/CGPA per semester), with top-level
  `sgpa`/`cgpa` mirroring the last row. The bridge record
  `ErpResults` carries `summaries` (`schema_verified: true`), lives
  in `mmate-domain::erp_pages` with `boltffi::data`, and rides
  `PageId::Grades`/`PageContent::Grades` over the watch row
  (bridge envelope under the stored current term; demo bundle
  carries the clean `results` payload). The summaries are the
  history — the legacy grades/grade-details/grade-history pages
  and the GPA planner are gone: MITAOE's grade-point scale and
  CGPA rules are unverified, so results are display-only printed
  figures, never recomputed or planned from.
- **Fees receipt/cancelled — done (post-wiring)**: `erp-proto` fee
  rows carry `receipt_date` / `receipt_no` / `cancelled`
  (`is_cancelled()`; ledger sums and cleared-verdict exclude cancelled
  rows), and the FFI record `ErpFeeRow` now carries the same fields
  (receipt number as link *text* only — the session href is never
  stored or shown as a URL), so the earlier bridge gap here is closed.
  Fees stay read-only; the exam-fee application route is guarded out
  everywhere Online Payment is (see current truth above).

## Gap list (in dependency order) — 22 Dec 2026, post-wiring closures marked 23 Dec

1. **FFI + screens increment** — Rust side for fees/notices done
   (FFI increment above: domain records + `boltffi::data`,
   `PageId`/`PageContent` variants, `payload()` lines). Watch
   cache/fetch rows and `rememberPage` screen wiring landed 22 Dec
   (evening): rows read bridge envelopes identity-gated
   (`Core::cached_fees`/`cached_notices`), fetch refuses honestly
   for a real account until gap 4's transport, demo sign-in seeds
   the demo envelopes from the bundle, and Fees/Notices screens
   show demo data only on the explicit demo account. Remaining:
   the other 9 records page by page (FFI move + watch row + screen
   each) — **closed post-wiring (23 Dec 2026)**: all 11 implemented
   pages have converters, cached/fetch accessors and watch rows, and
   demo seeding covers the bundle's 26 keys. Kotlin compile proof is
   still CI-only (bindings regen there); no push/green/APK claimed.
   Calendar swapped 22 Dec 2026 (evening): `ErpHolidays` moved to
   `mmate-domain`, and the light `ErpAcademicCalendar` merges it
   with `ErpExamSchedule` at read — holidays + sittings only, no
   months/working-days/days-left/semester dates invented; legacy
   `pages/calendar.rs` and the month-grid screen deleted, demo
   bundle carries clean `holidays` instead of `academic_calendar`.
2. **Sync sweep driving** — the sweep itself is done: it landed in
   `rust/mmate-core/src/erp_bridge/sweep.rs`: pure TTL/term/popup
   planner over `pagespec::each()` (22 active pages, `hostel_fees` and
   the three no-real-page specs
   never planned/fetched), executor over an `ErpTransport` seam
   (mock transport in tests today; Phase F supplies the session
   transport) driving `cache_io::ingest_and_store` per page, one
   generation per sweep (derived `max(existing)+1` unless supplied),
   per-page failure isolation (auth-class failures abort instead of
   replaying into a dead session), drift keeping the good cache via
   the ingest seam, and change-inbox diffs (attendance percent moves,
   new notices; first fetch primes). `Core::erp_sweep` is the wired
   entry point (identity gate + per-operation `erp_cache` lock,
   gate re-checked per operation so sign-out mid-sweep cannot
   resurrect the cache; `erp_namespace_allowed` widened to
   `pub(crate)` for it). Cache file I/O under it is likewise done
   (increment 3 above). Remaining wiring only: scheduling/watch
   driving the sweep and a real `ErpTransport` (gap 4; mock in tests
   today). Persisting `InboxChange`s landed with the clean inbox
   swap (22 Dec): `Core::erp_sweep` records them as
   `ErpInboxChange`s in `erp-pages/<namespace>/change-inbox.json`
   (`erp_bridge::inbox`), legacy `pages/changes.rs`/`changes.json`
   deleted, Kotlin inbox + notifications on the new type, demo
   seeded from its bundle.
   Demo-bundle seeding of demo-namespace envelopes landed with the
   watch rows (gap 1), so demo mode exercises the real read path.
3. **Domain records for the remaining active pages — closed
   post-wiring (23 Dec 2026).** Records/converters/accessors/watch
   rows now exist for the 11 implemented pages on top of the earlier
   11 (attendance, timetable, fees, notices, internal marks + detail,
   results, exam schedule, holidays, placements, course registered,
   profile): dashboard, exam registration, admit card, student
   detail, OD records, assignments, mentor, feedback and grievance
   history included, with attendance history seeded per course from
   the demo bundle. `ErpResults.summaries` and `ErpFeeRow`
   receipt/cancelled are carried through the bridge (above).
   `marks_details`/`disciplinary`/`revaluation_details` need no
   record: disabled, no real page (delete-vs-keep is Kunal's call).
4. **Transport/session** — `erp-client` + real ERP wiring done
   (23 Dec): `REAL_ERP_LOGIN_ENABLED = true`, manual captcha only,
   fetch/sweep/term discovery/owner stamp wired; auto-captcha
   calibration pending/off (`AUTO_CAPTCHA_CALIBRATED = false`).
   Remaining: live-session sitting verification (student-present,
   manual captcha; credentials never in repo/chat), and any
   uncaptured request builders still returning `ReconPending` page
   by page. Branch `wiring-real-erp` push pending.
5. **Real-layout parser extraction** — mock `data-*` scanning replaced
   per page as redacted captures land; typed outputs unchanged.
   Assumption audit (`docs/REAL-STRUCTURE-ASSUMPTIONS.md`): 19/158
   confirmed, 45 contradicted (parser-fix pending), 94 unverified —
   no parser is fully real-verified yet, so this gap is the bulk of
   the remaining data-layer risk, not a tail item.
6. **MCP alignment (mostly done)** — cache-backed reader landed
   (increment 4 above) over the same envelopes/registry, fees
   read-only. Remaining: only shape-following as bridge records
   complete (fees receipt/cancelled) if MCP
   should expose them — a whitelist decision per field, not a
   re-architecture; hosted/remote MCP stays D3-gated, write tools
   stay off-by-default future work (PLAN §9P).

## Pending decisions (flag-only, not decided here)

- **D1 legacy delete-vs-freeze — settled, leave as-is** (Kunal,
  23 Dec 2026 01:25 IST): not pending; do not spend work removing the
  legacy crates or re-raise it. The bridge lives in `mmate-core`
  beside the legacy path either way.
- **D3** (remote MCP hosting/credential custody), **backup /
  data-extraction scope**, **D2 name/distribution**, **themes/Wrapped
  in v1**, **font**, **icon variant**: untouched by this increment,
  still Kunal's pending call. (targetSdk is settled, pinned 37.)
- OD-counts-as-present rule, instalment/hostel-fee read source, SGPA
  schema: capture questions (`docs/ERP-DATA-LAYER.md`), not decisions;
  the bridge withholds planner verdicts until measured.
- **Disabled-spec delete-vs-keep** (`marks_details` / `disciplinary` /
  `revaluation_details` parsers+specs for pages that do not exist in
  the real ERP): flagged, Kunal's call; disabled and unvisited either
  way until he decides.
