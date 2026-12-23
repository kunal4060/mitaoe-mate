# MITAOE Mate — Screens data-binding audit (attendance / timetable / marks / fees / notices / exams)

> **Current truth (23 Dec 2026):** real ERP login is enabled
> (`REAL_ERP_LOGIN_ENABLED = true`) with **manual captcha only**;
> auto-captcha is uncalibrated/off; real-ERP wiring is in progress on the
> `wiring-real-erp` branch (fetch / sweep / term discovery / owner stamp
> wired locally, push pending); demo stays separate and labelled;
> **payment never, fees read-only**. Demo-only / hard-disabled wording
> below is the dated audit state, not current truth.
> **Post-wiring (23 Dec 2026, not pushed):** the 11 implemented pages'
> converters/accessors/watch rows are done; demo seeding covers the
> bundle's 26 keys; demo-vs-real uses the predicate-guarded
> multi-identity rule (any real identity wins); the exam-fee guard
> refuses "Apply for Exam Fees" everywhere Online Payment is refused;
> security F1/F2 fixes are in. On this audit's own fees gaps: F1/F2
> below described the old Kotlin mock shape — the bridge record now
> carries the ERP-printed applied/paid/excess/outstanding paise,
> receipt date/no (text only) and cancelled flag, and instalments
> carry label/due/fine/payable with **no invented paid flag**, so
> those two shape gaps are closed at the record/converter layer
> (dated audit text below preserved). Local test snapshot (23 Dec 2026, pre-push tree; counts only, not a green claim): Kotlin 906/848/58 discovered @Test methods; mmate-core demo-filter 24, erp_recent 22; last recorded full mmate-core run 442 pass / 1 fail — failing test, run time and command not recorded, and no re-run is recorded after the 05:48 IST erp_recent.rs/demo.rs edits, so treat the 442/1 figure as stale until re-run. Manual captcha only; auto-captcha uncalibrated. No push, CI-green or APK claimed for this state.

Audit + first safe increment, 22 Dec 2026. Priority (Kunal, 22 Dec 07:45 IST):
parser/data-layer first — real ERP data reaching screens. **Payment is
permanently out** (fees read-only display only); decisions are flagged, not
taken; no ERP login or credentials were used. No push/build was run (no local
Android SDK; CI compiles) — Kotlin changes are minimal and follow existing
patterns, listed in §5.

Reference shapes: `rust/erp-proto/src/types.rs` (recon-verified ERP columns,
mock-fixture parsers) and the mock-shape alignment table in
`rust/mmate-mcp/README.md:72-101`, which mirrors those types field for field.
Line numbers are at audit time, after the §5 label fixes.

## Counts (exact)

- **13 surfaces audited** across 6 features (§2 table): attendance list,
  course detail Overview, Calculator, Skip-days sheet, Attendance guide,
  timetable (agenda + weekly = one screen), class sheet, timetable PDF
  export, marks, fees, notices list, notice detail, exams.
- **34 gaps** numbered below (B1–B4, A1–A5, T1–T4, M1–M4, F1–F3, N1–N3,
  E1–E4, L1–L7). **4 fixed in this increment** (L1–L4, demo-label only);
  **30 remain open**, all of them data-binding/shape work for the adapter
  phase, none of them a label missing from a data surface.
- **4 label fixes**, 4 Kotlin files, no other Kotlin change (§5).

Widgets, notifications, home/inbox, grades, calendar, course page, OD,
admit card, profile, docs and wrapped were **not** in this audit's scope;
their demo honesty is unverified here (flag for a follow-up pass).

## 1. How the six screens get data today

Two completely different bindings:

**Legacy ERP shape via Rust FFI (attendance, timetable, marks, exams).**
Each screen calls `rememberPage<T>(PageId.…)` — attendance
`features/attendance/src/mitaoemate/features/attendance/AttendanceScreen.kt:40`,
timetable `features/timetable/src/mitaoemate/features/timetable/TimetableScreen.kt:51`,
marks `features/marks/src/mitaoemate/features/marks/MarksScreen.kt:49`,
exams `features/exams/src/mitaoemate/features/exams/ExamsScreen.kt:41`.
`core/src/mitaoemate/data/Page.kt:232-244` (`PageContent.payload()`) unwraps
the Rust page watch; the types are `mitaoemate.core.*`, i.e. the
`erp-analytics` records re-exported over BoltFFI
(`rust/mmate-ffi/Cargo.toml:28`), **not** `erp-proto` types. In this
demo-only build the only account is the demo account
(`core/src/mitaoemate/data/DemoGate.kt:9`), whose pages come from the
embedded fictional bundle `rust/mmate-core/assets/demo.json`
(`rust/mmate-core/src/demo.rs:1-11,34-36`) in the legacy page shapes
(`attendance@…`, `timetable@…`, `marks@…`, `exam_schedule@…`,
`full_attendance@…`). So these four screens render fictional data through a
real binding path, but the shape is ERP's, not MasterSoft ERP's.

**Kotlin-local mock, no binding at all (fees, notices).**
`FeesScreen(data: FeesData = mockFees)`
(`features/fees/src/mitaoemate/features/fees/FeesScreen.kt:57`, model +
mock in `features/fees/src/mitaoemate/features/fees/MockFees.kt:8-145`) and
`NoticesScreen(notices: List<Notice> = mockNotices)` /
`NoticeDetailScreen(item, notices = mockNotices)`
(`features/notices/src/mitaoemate/features/notices/NoticesScreen.kt:63,221`,
model + mock in
`features/notices/src/mitaoemate/features/notices/MockNotices.kt:12-24,262-370`).
The feature registrations call them with no argument
(`features/fees/src/mitaoemate/features/fees/FeesFeature.kt:13`,
`features/notices/src/mitaoemate/features/notices/NoticesFeature.kt:11-12`),
so the mock default is the only data source that exists. The demo bundle
even carries ERP-shaped `fees`/`notices` pages, but nothing reads them
outside a bundle test (`rust/mmate-core/src/demo/tests.rs:176-186`).

## 2. Demo/mock honesty per surface (verified)

Every feature carries its own `DemoDataLabel` copy (features cannot depend
on each other). Two gating styles exist: account-gated
(`if (!AppStore.view.account.demo) return`, e.g.
`features/attendance/src/mitaoemate/features/attendance/DemoDataLabel.kt:32`)
for the FFI screens, and data-gated (`isDemo` on the model, caller decides)
for fees/notices
(`features/fees/src/mitaoemate/features/fees/DemoDataLabel.kt:23-31`).
Label text is explicit everywhere ("Demo data — not your ERP data. ERP sync
isn't wired yet, so these … are fictional.").

| # | Surface | Label today | Verdict |
|---|---|---|---|
| 1 | Attendance list | Fixed above pager, `AttendanceScreen.kt:100`; empty state `AttendanceScreen.kt:66` | OK (empty fixed here, L3) |
| 2 | Course detail Overview | First lazy item, `CourseDetail.kt:172` | Visible, scrolls away (L7) |
| 3 | Calculator tab | First lazy item, `Calculator.kt:145` | Visible, scrolls away (L7) |
| 4 | Skip-days sheet | `SkipDaySheet.kt:95` | Was missing; fixed here (L1) |
| 5 | Attendance guide | No label; worked example is titled "An example course", `AttendanceGuide.kt:123` | OK — example, not demo data |
| 6 | Timetable (agenda/weekly) | Fixed above views, `TimetableScreen.kt:195`; empty state `TimetableScreen.kt:61` | OK (empty fixed here, L4) |
| 7 | Class sheet | `ClassSheet.kt:88` | Was missing; fixed here (L2) |
| 8 | Timetable PDF export | Demo line in PDF header when demo account, `TimetablePdf.kt:23` | OK |
| 9 | Marks | Fixed above scaffold (visible in loading/empty too), `MarksScreen.kt:62` | OK |
| 10 | Fees (read-only) | First lazy item `FeesScreen.kt:87`, empty state `FeesScreen.kt:66`, plus demo footer `FeesScreen.kt:165-167` | Visible, scrolls away (L5) |
| 11 | Notices list | First lazy item when demo shown, `NoticesScreen.kt:97`; demo notices gated to demo account, `MockNotices.kt:31-32` | Visible, scrolls away (L6) |
| 12 | Notice detail | First lazy item when `isDemo`, `NoticesScreen.kt:249` | Visible, scrolls away (L6) |
| 13 | Exams | Fixed above scaffold, `ExamsScreen.kt:51` | OK |

Notes: marks/exams put the label outside `PageScaffold`, so it survives
loading/empty/failed; attendance/timetable put it inside the Ready content,
which is why their empty states needed their own copy (L3/L4 — the fees
empty-state pattern). Loading skeletons and failed/problem states show no
demo figures and carry no label on any of the six; that is honest as-is.
Fees is the one screen whose mock renders for **any** account (labelled,
`FeesScreen.kt:86-88`); notices mock is gated to the demo account only, so
a real account would see the "aren't synced yet" empty state
(`NoticesScreen.kt:162-183`) instead of fictional notices. In this
demo-only build no real account can sign in anyway (`DemoGate.kt:22-27`).

## 3. Cross-cutting binding gaps

- **B1 — No erp-proto → screen adapter exists.** `erp-proto` is a
  `mmate-core` dependency (`rust/mmate-core/Cargo.toml:28`) but its only
  non-test use in the app core is the excluded-menu-label check
  (`rust/mmate-core/src/erp_recent.rs:19`); the FFI surface is
  `erp-analytics` legacy records. Every gap below is adapter work (or a
  screen-model change — decision flagged, §6), not parser work.
- **B2 — Fees/notices have no page binding.** `PageId`/`PageContent` have no
  fees or notices variant (`rust/mmate-domain/src/policy/page_state.rs:18-44,138-154`),
  and `PageContent.payload()` errors on anything unlisted
  (`core/src/mitaoemate/data/Page.kt:242-243`). They cannot use
  `rememberPage` until the Rust page registry grows two pages; until then
  the Kotlin mock defaults (§1) are unreachable-by-real-data by
  construction. The bundle's ERP-shaped `fees`/`notices` pages are dead
  weight until then.
- **B3 — Semester/session identity mismatch.** Legacy models key everything
  by a required `semester_id: String` (e.g.
  `rust/erp-analytics/src/records.rs:102-106,295-303`,
  `rust/erp-analytics/src/marks.rs:37-42`, `rust/erp-analytics/src/exams.rs:13-24`)
  and the marks/exams screens offer a semester picker over ERP-style
  semester ids (`MarksScreen.kt:48-65`, `ExamsScreen.kt:40-54`). ERP types
  carry optional semester **and session** labels as printed
  (`rust/erp-proto/src/types.rs:559-567,665-671,727-732,1023-1027`) with a
  semester/session toggle, and there is no ERP semester-list shape in
  `erp-proto` to feed the picker. Adapter must synthesise stable ids from
  printed labels without inventing semesters.
  **FIX H correction (23 Dec 2026, 12:44 IST, browser-proven;
  [SEMESTER-SYSTEM-FIX-H-23DEC.md](SEMESTER-SYSTEM-FIX-H-23DEC.md)
  governs):** that picker model is **retired for MITAOE** — MasterSoft
  has **no global semester picker**, current **Sem III is fixed
  text**, session **DECEMBER 2026** (MAY 2026 / DECEMBER 2025 also
  offered), **attendance dropdown III** (I, II also offered),
  **results radios I, II**, and **course/fees/marks/dashboard have no
  picker**; **CGPA printed 8.17** in that check. So B3 is not "feed
  the picker": it is **direct entry** — screens open on the ERP's
  current data with no chosen/synthesised `semester_id` gate, identity
  is taken from printed labels after fetch, and only the ERP's own
  per-page controls (attendance dropdown, results radios, session
  options) are mirrored, locally. No semester list is synthesised.
  The payment page was not used in that check; fees stay read-only.
- **B4 — Freshness fields don't line up.** ERP pages stamp
  `fetched_at_unix: u64` per page (e.g. `types.rs:566,670,731,840,980,1026`);
  legacy models carry `updated_at: i64` plus the page-watch `updatedAt`
  that drives `UpdatedFooter`. The Kotlin fees/notices models have **no**
  fetched-at field at all (`MockFees.kt:71-80`, `MockNotices.kt:12-24`) and
  their screens show no updated footer, so when real data lands they cannot
  state its age — the MCP honesty envelope already requires a freshness
  stamp on every result (`rust/mmate-mcp/README.md:31-38`); screens should
  match.

## 4. Per-screen shape gaps (screen model vs erp-proto)

### Attendance (legacy `Attendance`/`AttendanceCourse`/`AttendanceDetail`)

- **A1 — Fields with no ERP source.** Legacy course requires `course_id`,
  `course_type`, `category`, `faculty`, debar state
  (`rust/erp-analytics/src/records.rs:114-154`); the ERP attendance table
  has no faculty column and no debar column
  (`rust/erp-proto/src/types.rs:209-235`). The card renders debar/advice
  prominently (`features/attendance/src/mitaoemate/features/attendance/CourseCard.kt:56-81,148`),
  so an adapter must blank these, never fabricate a debar verdict; whether
  MITAOE debars at all is unverified (flag, §6).
- **A2 — OD/absent/summary have nowhere to go.** ERP prints Total / Present /
  Absent / **OD** / % per course plus summary boxes
  (`types.rs:216-247,559-567`; MCP mirrors this,
  `rust/mmate-mcp/README.md:82-83`). Legacy course keeps only
  `attended`/`total` (`records.rs:126-127`); OD survives only inside the
  detail tally (`records.rs:181-183`). The summary boxes and per-course
  absent/OD counts would be silently dropped by a naive adapter.
- **A3 — Counted/unposted/session maths assumes ERP posting.** Legacy
  `counted`, `sessions_*` (labs halved) and the outlook `AttendancePlan`
  (`records.rs:131-136,206-231`) assume held-but-unposted classes and a
  timetable+calendar future. ERP history entries are date + slot/type +
  PRESENT/ABSENT/OD only (`types.rs:249-259`) — no start/end, no remark, no
  cancelled/other status, all of which legacy `AttendedClass`/`ClassStatus`
  carry (`records.rs:277-291,386-391`). Whether ERP counts a two-period lab
  as 1 or 2 is unverified (the guide itself says so,
  `AttendanceGuide.kt:97`); skip advice built on the wrong unit is wrong
  advice. The 75% line is an app assumption, not an ERP rule
  (`types.rs:32`, `records.rs:13-18`).
- **A4 — Percent semantics.** ERP percent is `Option<f32>` as printed, and
  whether OD counts toward it is unverified (`types.rs:225-229`). Legacy
  `percent: f64` is non-null with `reported_percent` beside it
  (`records.rs:138-140`), and standing/advice follow it. Adapter must not
  recompute a percent the ERP didn't print, nor treat a missing percent as
  0% (the screen already guards the placeholder-0 reading,
  `features/attendance/src/mitaoemate/features/attendance/Standing.kt:39-84`).
- **A5 — Identity/key.** Screens key courses by legacy `key` =
  `<code>.theory|lab` and fetch detail by that key
  (`AttendanceScreen.kt:66,137-142`, `CourseDetail.kt:55`); ERP identity is
  the course code (the clickable cell opening the popup) with
  `CourseType::Other(String)` preserved verbatim (`types.rs:182-207,218-220`),
  while legacy `ClassKind` is Theory/Lab only (`records.rs:34-38`). An
  `Other` type (project/practical/…) would collapse into a wrong kind and
  a colliding key.

### Timetable (legacy `Timetable`/`ClassSlot`/`TimetableDay`)

- **T1 — Name/faculty/room/block/credits/kind are invented-or-blank.**
  Legacy slot requires non-null `name`, `kind`, `room`, `block`, `faculty`
  and optional `credits` (`records.rs:306-321`). ERP timetable is slot +
  course code only; `faculty`/`room` are explicit `None`, `course_name`
  only via a Course Registered join (`types.rs:631-656`). Screens render
  room/faculty/credits tiles when non-blank
  (`features/timetable/src/mitaoemate/features/timetable/ClassSheet.kt:96-123`)
  and the PDF already drops blank ROOM/FACULTY columns
  (`features/timetable/src/mitaoemate/features/timetable/TimetablePdf.kt:16-18,30-35`)
  — the adapter must blank, and the join for names is new work.
- **T2 — Start/end required vs optional.** Legacy `start`/`end: i32`
  minutes (`records.rs:310-311`) drive agenda ordering, countdown and
  "now" highlighting; ERP `start_min`/`end_min` are `Option`, derived only
  when the verbatim `slot_label` parses as a time range
  (`types.rs:637-645`). An unparseable slot label has no honest place in
  the legacy slot except the `slot` string, and no screen state for
  "time not printed".
- **T3 — Day/kind/course-list shape.** Legacy `day: i32` (0 = Monday),
  merged back-to-back lab periods, and a `courses` list with credits
  (`records.rs:295-321`); ERP is a `Weekday` enum Mon–Sun grid with no
  kind, no credits and no course list (`types.rs:602-671`), plus a separate
  today-widget shape `TodayTimetableEntry` (`types.rs:659-663`) that no
  screen consumes. Lab merging and kind must come from a join (attendance
  type / course registered), not the timetable page.
- **T4 — Agenda enrichment has no ERP source yet.** `TimetableDay` carries
  calendar mark/title, lab-FAT flag, exam papers on the day, class-days
  left and upcoming exam (`records.rs:335-352`), loaded via core calls
  (`TimetableScreen.kt:86-101,250-286`). `erp-proto` has holidays and exam
  schedule pages but no academic-calendar page, so marks/titles/lab-FAT/
  last-class-day cannot be filled from ERP shapes today; the bare-days
  fallback (`TimetableScreen.kt:252-256`) is the honest degradation.

### Internal marks (legacy `Marks`/`MarksCourse`/`Assessment`)

- **M1 — Faculty/slot/type/project have no ERP source.** Legacy course
  carries `kind`, `is_project`, `course_type`, `faculty`, `slot`
  (`rust/erp-analytics/src/marks.rs:47-75`); ERP internal-marks course is
  code + optional name + components (`types.rs:694-699`). The card shows a
  kind/project chip and a faculty·slot row when present
  (`features/marks/src/mitaoemate/features/marks/MarksCard.kt:79,171`) —
  blank-or-join, never invent. Course `name` is required legacy, optional
  ERP.
- **M2 — Weightage machinery is dead weight the adapter must not feed.**
  Legacy `Assessment` carries `weightage`, `weighted`,
  `reported_weighted`, `percent`, `band`, `status`, `remark`,
  `reevaluation`, `posted_at`, and the course `weighted`/`max_weighted`/
  `latest` (`marks.rs:47-98`). ERP component is only assessment type +
  obtained? + max? (`types.rs:682-689`). The screen's display maths
  already ignores the ERP fields and sums obtained/max
  (`features/marks/src/mitaoemate/features/marks/Score.kt:24-30,162-217`),
  but three encodings still leak: absent is signalled via
  `band == ABSENT` (`Score.kt:162-164`), an omitted max is the `0.0`
  sentinel (`Score.kt:169-171`), and re-evaluation folding needs a flag ERP
  doesn't print (`Score.kt:195-210`, row badge
  `features/marks/src/mitaoemate/features/marks/AssessmentRow.kt:76`).
  `latest` ("newest posted", `MarksCard.kt:41,195`) has no ERP source —
  first-seen tracking is app-side state the adapter phase must own or drop.
- **M3 — Components may not be fetched yet.** ERP course rows arrive with
  `components` empty until the per-course popup page is fetched
  (`types.rs:694-699,736-741`); legacy assessments are inline. The card
  reads empty as "No components yet" (`MarksCard.kt:185-192`), which would
  misstate "not fetched" as "none posted" unless the adapter fetches every
  popup or the model gains an unknown state.
- **M4 — Marks Details / results are not this screen.** ERP `MarksDetailsData`
  is generic rows with unverified schema and `ResultData` SGPA/CGPA are
  provisional (`types.rs:744-780`); the marks screen must not be pointed at
  either as if it were internal marks. (MCP keeps `results` empty until
  published, `rust/mmate-mcp/README.md:86`.)

### Fees, read-only (Kotlin `FeesData` vs `FeeStatus`/`FeeRow`)

- **F1 — Row shape: printed balance/concession/refund/total-due dropped.**
  Kotlin head is name + total + paid in whole rupees, balance derived as
  total − paid (`MockFees.kt:8-13,71-93`). ERP row is year + semester? +
  category + total/paid/**balance**/**concession**/**refund**/**total_due**
  in paise (`types.rs:803-816`), balance as printed preferred over
  total − paid. Concession/refund/total-due have no field to land in, the
  derived balance can disagree with the printed one, and paise → whole
  rupees loses paise amounts. Per-row year/semester also collapses into one
  `academicYear`/`semester` pair (`MockFees.kt:72-73`).
- **F2 — Instalment semantics differ.** Kotlin instalment requires label,
  amount, due-date string and a `paid: Boolean` (`MockFees.kt:55-69`); ERP
  instalment is label? + due_date? + fine? + payable?, with **no paid
  flag** and unknown payable ≠ 0 (`types.rs:821-830`, cleared/next-due
  rules `types.rs:923-962`). Deriving `paid` from payable would invent a
  settled state the ERP didn't print; `allPaid`/`nextDue`
  (`MockFees.kt:103-122`) must be re-derived on ERP rules. MCP alignment
  already treats this as printed balances only, no pay action
  (`rust/mmate-mcp/README.md:15-16,89`).
- **F3 — One ledger + settled previous years vs two ledgers.** Kotlin model
  is a single ledger with `previousYears` settled totals only
  (`MockFees.kt:76-77`); ERP has academic and hostel ledgers (`FeeKind`,
  `types.rs:795-801,836-841`), hostel disabled until a non-payment read
  source is verified, and outstanding previous years sit in the same rows.
  The screen hero/summary assume one year
  (`features/fees/src/mitaoemate/features/fees/FeesScreen.kt:89-162`); a second ledger or an outstanding old year has no honest
  rendering today. No payment field exists on either side — keep it that
  way.

### Notices (Kotlin `Notice` vs `Notice`/`NoticesData`)

- **N1 — Required vs optional fields, body/attachment shape.** Kotlin
  requires id, title, source, date, group, category and body as
  `List<String>`, attachment as a bare name string (`MockNotices.kt:12-24`).
  ERP has id?, title, date?, category?, body? (single string),
  attachment `{label?, url?}`, source?, expires_on? (`types.rs:953-981`).
  `group` (day heading) and paragraph splitting are app inventions the
  adapter must derive; `expires_on` and attachment `url` have nowhere to
  land (detail attachment row is disabled,
  `NoticesScreen.kt:314-340`; session hrefs must stay `url: null`,
  `rust/mmate-mcp/README.md:90`).
- **N2 — Unread/read state is app-side, mock-grade.** Kotlin `unread` is on
  the model with in-memory account-scoped read state
  (`MockNotices.kt:21,212-259`); ERP prints no read state. Real binding
  needs persisted read state keyed by a stable id — ERP id is optional, so
  the synthetic-id fallback (`MockNotices.kt:31-54,113-147`) becomes load-
  bearing, not just a mock guard.
- **N3 — Category chips.** Filter chips come from the model's required
  `category` string (`NoticesScreen.kt:76,132-143`,
  `MockNotices.kt:179-188`); mock categories (Exams/Fees/General) are
  invented buckets, while the model's own contract says category is only
  what ERP prints (`MockNotices.kt:7-11`) and ERP category is optional
  (`types.rs:968`). Adapter must map `None` to no chip (the blank-category
  guard exists) and never keyword-bucket real notices.

### Exams (legacy `Exams`/`ExamGroup`/`ScheduledPaper`)

- **E1 — Grouping by exam name has no ERP field.** Legacy screen is a pager
  of named groups (CAT-I/FAT…) with an `opens` index
  (`rust/erp-analytics/src/exams.rs:13-35`, `ExamsScreen.kt:63-84`). ERP
  exam schedule is a flat `ExamSlot` list with **no exam-name field**
  (`types.rs:1008-1027`). Grouping real ERP rows would require inventing
  the exam name — decision flagged (§6): single flat list, group by
  semester/registration kind, or wait for a verified name source.
- **E2 — Venue/seat/reporting/session/type vs registration kind.** Legacy
  paper carries `kind`, `course_type`, `slot`, `reporting`, `session`
  (FN/AN), `venue`, `seat`, `seat_no`
  (`rust/erp-analytics/src/exams.rs:37-58`), rendered in the expanded card
  (`features/exams/src/mitaoemate/features/exams/ExamCard.kt:125-138`).
  ERP slot has date, slot label, start/end?, code, name?, semester?,
  **registration_kind Regular/Backlog** (`types.rs:990-1020`) — no venue or
  reporting, seat numbers live on the admit-card page
  (`types.rs:1065-1080`), and registration kind is dropped by the legacy
  model entirely (duplicate regular+backlog rows are handled by occurrence
  keys, `ExamsScreen.kt:158-163`, but never labelled). A student cannot
  tell their backlog paper from their regular one today.
- **E3 — Date representation.** Legacy `day` is epoch-day `Option` (undated
  papers supported, `ExamTimeline.kt:82-83`); ERP `date` is a required
  string, ISO when parseable else raw text, with `slot_label` verbatim and
  optional start/end (`types.rs:1008-1019`). An unparseable raw date mapped
  to `day = null` loses the printed date text — there is no field to keep
  it in.
- **E4 — Exam registration status has no consumer.** ERP registration rows
  carry status (e.g. REGISTERED) (`types.rs:1033-1057`); MCP merges them
  into `exam_schedule` as `registration_rows`
  (`rust/mmate-mcp/README.md:91`), but the exams screen model has no
  registration field, so "registered or not" cannot be shown.

### Label-persistence gaps

- **L1 — FIXED here.** Skip-days sheet showed per-course projections over
  the labelled list with no label of its own. Added `DemoDataLabel` in the
  sheet (`SkipDaySheet.kt:95`).
- **L2 — FIXED here.** Class sheet showed class + attendance % over the
  labelled timetable with no label of its own. Added `DemoDataLabel` at
  the top of the sheet (`ClassSheet.kt:88`); padding rides on the label,
  so a real account gets no extra gap.
- **L3 — FIXED here.** Attendance empty state replaced the labelled
  content, so "No attendance yet" read as an ERP fact on the demo account.
  Empty state now carries the label (`AttendanceScreen.kt:66`), following
  the fees empty-state pattern.
- **L4 — FIXED here.** Same for timetable: "ERP has no classes for this
  semester yet" unlabelled on the demo account. Empty state now carries
  the label (`TimetableScreen.kt:61`).
- **L5 — Open.** Fees label is the first lazy item (`FeesScreen.kt:87`);
  scrolling to instalments/previous years leaves fictional figures on
  screen with no label visible (footer at `FeesScreen.kt:165-167` only
  covers the summary group). Fix shape: hoist label above the list like
  marks/exams (`MarksScreen.kt:62`) — a small restructure, left for the
  next increment to keep this one minimal.
- **L6 — Open.** Same scroll-away on notices list (`NoticesScreen.kt:97`)
  and notice detail (`NoticesScreen.kt:249`).
- **L7 — Open.** Same scroll-away on attendance Overview
  (`CourseDetail.kt:172`) and Calculator (`Calculator.kt:145`) lazy lists.

## 5. Changes in this increment (label-only, 4 files)

1. `features/attendance/src/mitaoemate/features/attendance/SkipDaySheet.kt`
   — `DemoDataLabel` under the sheet intro (L1). Same package, existing
   imports (`Space`, layout) only.
2. `features/timetable/src/mitaoemate/features/timetable/ClassSheet.kt`
   — `DemoDataLabel(Modifier.padding(bottom = 12.dp))` at sheet top (L2).
   Same package; `dp` already imported.
3. `features/attendance/src/mitaoemate/features/attendance/AttendanceScreen.kt`
   — empty state wrapped in a `Column` with `DemoDataLabel` above the
   existing `EmptyView` (L3).
4. `features/timetable/src/mitaoemate/features/timetable/TimetableScreen.kt`
   — same empty-state label (L4), existing `Box` test tag preserved.

No redesign, no new strings (existing per-feature label text reused), no
data-model or binding change. Brace balance checked mechanically; compile
is CI's job (no local Android SDK, per task). Not pushed.

## 6. Decisions flagged (not taken)

- Adapter direction per screen: adapt ERP shapes into legacy records
  (screens untouched, dead ERP fields blanked) vs reshape screen models
  to ERP shapes (fees/notices already ERP-leaning; marks display maths
  already ERP-shaped). B1/A1/T1/M1/E2 are where this bites.
- Exams grouping without an exam-name field (E1) and whether to surface
  Regular/Backlog (E2) + registration status (E4).
- Attendance: 75% threshold confirmation, lab session unit, OD-in-percent,
  debar existence (A1/A3/A4) — all need MITAOE rulebook/recon, not code.
- Fees: hostel ledger display once a non-payment read source is verified
  (F3); paise-exact display vs whole rupees (F1). Payment stays out
  regardless.
- Label persistence hoist for L5–L7 (next increment candidate).
- Demo-honesty pass for out-of-scope surfaces (widgets, notifications,
  grades, calendar, course page, OD, admit card, profile, docs, wrapped).
