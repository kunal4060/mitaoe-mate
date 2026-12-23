# Widgets: real-data audit and FFI checklist

Scope: the `widgets/` module only (3 Glance widgets). Payment is never a
widget surface; fees and marks never appear in a widget, on any host.
No ERP login, credential, or personal data is touched by this increment.
Decisions are flagged, not taken. Push/build is the coordinator's.

**Current truth (23 Dec 2026):** `REAL_ERP_LOGIN_ENABLED = true` with **manual captcha only**; real ERP wiring is done (fetch / sweep / term discovery / owner stamp); demo stays separate and labelled; **payment never, fees read-only**; auto-captcha is uncalibrated/off; branch `wiring-real-erp` push is pending. Earlier demo-only / hard-disabled status lines below are dated history, not current truth. The 22 Dec widget audit's
demo-only / ERP-not-reachable framing is likewise dated history:
widget reachability was re-verified 23 Dec 2026 and the counts and
"what a widget shows" sections below now describe the clean-bridge
reads as built.
**Post-wiring (23 Dec 2026, not pushed):** the 11 implemented pages'
converters/accessors/watch rows are done and demo seeding covers the
bundle's 26 keys into the demo namespace only, with demo-vs-real
judged by the predicate-guarded multi-identity rule — so checklist
items 4–5 below are superseded at the data-layer level. The widget
`load()` swap is done too: attendance reads the clean bridge
`ErpAttendance` record directly, and timetable/exams read Rust's
`now()` derivation over the clean bridge timetable/exam envelopes
(fetch stamps from `cachedTimetable`/`cachedExams`). The field
mapping, FFI checklist, and decisions sections below are retained
as dated history where superseded — do not quote them as current
without rechecking. No push/CI-green/APK claimed; payment never,
manual captcha only, auto-captcha uncalibrated/off.

## Counts (exact, 23 Dec 2026)

- Widgets: **3** (`TimetableWidget`, `AttendanceWidget`, `ExamsWidget`),
  3 manifest receivers, 3 `app/res/xml/*_widget.xml` providers
  (`home_screen|keyguard`, 30-minute `updatePeriodMillis`).
- Source: 4 Kotlin files in `widgets/src/mitaoemate/`; tests: **8**
  files, **64** `@Test`s.
- Fees/marks references in widget source: **0** (the only substring
  hit is "feeding" in a timetable comment). There is no fees widget
  and no marks widget, and none may be added under the standing rule.
- Invented preview rows: **9** (3 per widget in `providePreview`).
- Widget data reads: **5** Core calls, all clean-bridge (`now` ×2,
  derived in Rust over the clean bridge envelopes;
  `cachedAttendance` → `ErpAttendance`; `cachedTimetable` →
  `ErpTimetable` and `cachedExams` → `ErpExamSchedule`, age-only).
  No legacy-cache reads remain in the widgets.

## What a widget shows today

Every widget renders from the **clean bridge cache** (the seeded/
cached ERP envelopes under the stored current term), through one
seam: `Widgets.cached(context, name) { core, flow, owner -> … }`
(`Widgets.kt`), which boots `AppCore`, bounds the read (10 s),
owner-brackets it (a sign-out or account switch across the load
drops the snapshot), and degrades any failure — including a failed
Rust `.so` load — to the empty-state message. Each widget's `load()`
maps the clean bridge record (or Rust's `now()` derivation over it)
into its own internal shape (`Agenda`/`ClassSlot`, `Line`,
`WidgetPaper`); render code never touches Core types beyond that.

| Widget | Clean bridge source today | Shape rendered |
|---|---|---|
| Timetable | `core.now()` → `ClassUp` (derived over the clean timetable envelope) + `cachedTimetable().fetchedAtUnix` (age) | next class, today's rows, room chip when present |
| Attendance | `core.cachedAttendance()` → `ErpAttendance` courses | lowest-ERP-percent-first courses, ERP percent, present/total counts |
| Exams | `core.now()` → `papersAhead` (derived over the clean exam envelope) + `cachedExams().fetchedAtUnix` (age) | next paper countdown, venue/seat chips when present |

A real account's widgets show that account's cached ERP records;
the demo bundle (`DEMO2026`) seeds the demo namespace only and its
snapshots are labelled `Demo · …` (below). The clean bridge records
(`ErpAttendance`, `ErpTimetable`, `ErpExamSchedule` in
`mmate-domain::erp_pages`) cross FFI and are what the `cached_*`
Core methods return. Attendance shows counts only: the
attend/skip verdict fields stay withheld while the threshold/OD
rule is unmeasured, so no widget text may promise classes to
attend or skip.

## Done in this increment (Kotlin only, no FFI change)

Demo honesty, matching the screens' `DemoDataLabel` (PLAN §3c: demo
mode is labelled on every screen — widgets were the exception):

- `Widgets.demoData(owner)` resolves demo state from the owner the
  load was bracketed under (the signed-in username read inside
  `Widgets.cached`, before and after the cache reads). The bracketed
  owner is the authoritative signal in a cold widget process, where
  `AppStore.view` is still the SignedOut placeholder until Rust's
  first shell push; only with no named owner does the shell account
  decide, and an owner change across the bracket drops the snapshot.
- Each widget carries `demo: Boolean` on its internal shape and
  prefixes its label/heading/pill with `Demo · …` (empty heading →
  `Demo data`) via `widgetDemoLabel`, so the warning leads the
  ellipsising line. Empty-state messages are prefixed too when demo
  data produced them; the no-cache "Open MITAOE Mate to load…"
  message is not (nothing fictional is shown).
- `providePreview` data (the 9 invented rows) is now labelled the
  same way: the picker no longer presents invented courses/percents
  as the student's own. `PREVIEW_SET` bumped to
  `preview_set_widgets_redacted_v3` so published previews redraw.
- Each `load()` was the real-data seam, and the swap has since
  landed as described above: only the load bodies changed; internal
  shapes, render, redaction, boundary alarms, and freshness labels
  stayed.
- Tests: `WidgetDemoLabelTest` pins prefix order, the empty-
  heading case, real data never labelled, and the username match
  (part of the 8 files / 64 `@Test`s counted above).

Not covered, flagged in the checklist: demo-preview over a real
account (`enter_demo_preview` exists in FFI, no getter exposes the
state, no UI enters it today). If preview UI ships before a getter,
widgets would show bundle data under a real username, unlabelled.

## Redaction (lock screen) — audited, already fail-closed

- `Widgets.redacted()` reads the instance's own host category;
  only a positively identified home-screen instance carries personal
  data. Keyguard, searchbox, unlabelled (0), unknown, and a failed
  host lookup all redact — checked **before** any cache load, so a
  redacted snapshot never even reads the data. The redacted face is
  `Unlock to view your <what>` and nothing else.
- Previews follow the same rule (`previewRedacted`): only a
  home-screen picker preview shows the (now demo-labelled) sample.
- Sensitive numbers exist only on the home-screen face: attendance
  percent/counts, exam seat/venue. Fees/marks: no widget, ever.
  The freshness age label carries no personal data.
- Widget logs carry counts only (`courses`, `coming`,
  `next_in_days`, class-up variant name) — no course names, percents,
  seats, or usernames. Keep it that way in the ERP load bodies.
- Text/row caps (`widgetText`, `WIDGET_MAX_ROWS = 50`) bound the
  RemoteViews parcel; ERP strings must pass through the same caps.

## Field mapping: legacy widget input → erp_bridge record (dated, 22 Dec 2026)

Retained as the mapping the clean-bridge swap was built against;
the swap has landed (above), so present-tense "needs"/"until then"
lines below are history, not open work. Recheck against the widget
`load()` bodies before quoting any of it as current.

### Attendance (`Line` ← `ErpAttendanceCourse`)

- Percent: `erp_percent: Option<f32>` is the figure (ERP's own,
  primary). `None` → `–`, never `computed_percent` in its place;
  `computed_percent` stays out of the widget unless a labelled
  calculator surface is decided. Note the precision change
  (`f64` → `f32`) and that the ERP prints its own precision — the
  widget's round-to-integer label must not invent precision the ERP
  did not print (decision flagged below).
- Name/code: `course_name` / `course_code`; kind chip from
  `course_type` label (`Theory`/`Lab`/verbatim), not `ClassKind`.
- Advice: `skippable`/`classes_needed` are `Option`, withheld while
  the OD rule is unmeasured — while `None`, the label is counts
  (`classes_present/classes_total`), never a guessed skip verdict.
  The legacy `advice` string, `safe`, `can_skip`, `must_attend`,
  `debarred` have no ERP counterparts: standing colour must come
  from a Rust-derived field added at FFI time, not Kotlin
  recomputing against a duplicated 75% constant (bridge rule:
  Kotlin renders, never recomputes). No "debarred" claim ships
  until MITAOE detention wording is verified.
- Age: `fetched_at_unix` (u64 seconds) replaces `updatedAt` (i64);
  `widgetUpdatedAtMs` saturation still applies after a checked cast.
- Ordering: at-risk-first needs the derived standing above; until
  then ERP order or lowest `erp_percent` first (unreported last).

### Timetable (`Agenda` ← `ErpTimetable`)

- `ErpTimetableSlot` is weekday-keyed (`Mon`…`Sun`) with
  `start_min`/`end_min: Option<u16>`, `slot_label`, `course_code`,
  `course_name: Option` (filled by the Course Registered join).
  There is **no room, faculty, or kind** — the room chip and pin
  simply disappear; nothing is invented to fill them.
- Next-class resolution today is Rust-side (`now()`/`ClassUp`, with
  academic-calendar suppression). The ERP path needs the same
  derivation in Rust over `ErpTimetable` (today's slots, next slot,
  epoch day, holiday suppression if a calendar source exists);
  Kotlin must not re-derive weekday→date or Now/Next itself.
- Untimed slots (`start_min = None`) can list by `slot_label` but
  cannot be "Now"/"Next" or arm a boundary alarm; the boundary
  logic (`timetableBoundaryInMs`) already keys off start/end
  minutes and stays valid for timed slots.
- Empty `slots` is legitimate ERP state (real check 22 Dec 2026:
  dashboard headers only) → "No classes coming up", with age label,
  not an error and not demo data.

### Exams (`WidgetPaper` ← `ErpExamSchedule`)

- `ErpExam`: `date` (ISO `YYYY-MM-DD` or raw ERP text),
  `slot_label`, `start_min`/`end_min: Option<u16>`, `course_code`,
  `course_name: Option`, `registration_kind`/`is_backlog`. There is
  **no venue, seat, or exam name** — venue/seat chips disappear
  (seat lives on the Admit Card page; never invented), and the pill
  label needs a decided word (e.g. `Exam`, or the backlog kind).
- `WidgetPaper.day` is an IST epoch day; deriving it from the ISO
  date belongs in Rust (a derived `day_epoch: Option<i32>` at read
  time), with unparseable dates excluded from countdown but never
  silently dropped from the schedule count. Kotlin date-parsing the
  raw string would fork the rule.
- Countdown, `papersAheadAt`, and `examsBoundaryInMs` are unchanged:
  they consume day + minutes, which the record already carries.

### Notices (no widget today)

`ErpNotices` already crosses FFI as `PageContent::Notices`, but
there is no widget and no cached-read path. A notices widget is a
new product surface — **decision for Kunal, flagged only**. If
built: title + date only, body and `attachment_url` never in a
widget, same fail-closed redaction, demo label rule applies.

## Exact FFI checklist (dated, 22 Dec 2026 — superseded where noted above)

1. Move `ErpAttendance`/`ErpAttendanceCourse`, `ErpTimetable`/
   `ErpTimetableSlot`, `ErpExamSchedule`/`ErpExam` to
   `mmate-domain::erp_pages` with `#[cfg_attr(feature = "ffi",
   boltffi::data)]`, re-exported from `erp_bridge` (the fees/notices
   pattern). Serde shapes unchanged; `f32` percent and `u16`/`u32`/
   `u64` fields must survive boltffi — verify `--deny-skipped`
   stays green in CI bindings regen.
2. Add the Rust-derived fields the widgets need so Kotlin never
   recomputes: attendance standing (safe/at-risk/none-held) from
   `erp_percent` + threshold; exam `day_epoch: Option<i32>`;
   timetable today/next derivation (an ERP `now`-equivalent or
   derived fields on the record). Withheld planner verdicts stay
   `None` until the OD rule is measured.
3. Core cached reads over `erp_cache_read` + bridge conversion:
   `cached_erp_attendance(flow)`, `cached_erp_timetable(flow)`,
   `cached_erp_exams(flow)`, `cached_erp_notices(flow)` (notices
   record already FFI-ready), exported in `mmate-ffi` beside the
   legacy `cached_*` in `pages.rs`. Namespace (demo vs real) and
   signed-out refusal come from `cache_io` as built; a signed-out
   or absent cache returns `None` → existing empty-state message.
4. Watch rows for the ERP pages (DATA-LAYER-BRIDGE gap 1/2) so a
   sync actually populates the envelopes and `Widgets.refresh`
   redraws on change; until then widgets can only show what a
   previous sync cached, with the age/stale label saying so.
5. Demo bundle seeding of demo-namespace envelopes (gap 2), so the
   demo account exercises the ERP read path and the demo label
   covers it; delete the legacy-shape demo seeding for these pages
   only when the ERP path demonstrably feeds all three widgets.
6. Swap the three `load()` bodies to the `cached_erp_*` reads per
   the mapping above; delete room/venue/seat chips and legacy
   advice handling; keep caps, redaction-before-load, boundary
   alarms, age labels, counts-only logging. Re-point
   `AttendanceWidgetOrderTest` at the new ordering rule.
7. `is_demo_preview` getter in FFI (or fold preview into
   `Standing`) before any demo-preview UI ships, and OR it into
   `Widgets.demoData`.
8. App build watched green after each widget swap (bindings regen
   is CI-only; no local Android SDK check exists), then the legacy
   `cachedAttendance`/`now` widget reads are deleted — not before,
   so a failed swap never leaves a widget with no data path.

## Decisions flagged for Kunal (dated, 22 Dec 2026 — some since settled in code; recheck before re-raising)

- Notices widget: build or not (new surface; title/date only).
- Attendance percent display precision: ERP-printed precision vs
  today's rounded integer.
- Exams pill wording without an ERP exam name (`Exam` vs
  registration kind, backlog chip or not).
- Whether `computed_percent` may appear in the widget at all
  (labelled extra) or stays screen-only.
- Exact-alarm declaration for boundary flips (already noted in
  `Widgets.scheduleBoundary`: inexact on Android 12+ today).
