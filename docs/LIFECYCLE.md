# MITAOE Mate — Lifecycle & continuity design

How the app survives time: semester rollover, mid-semester changes,
backlogs and revaluation, ERP layout drift, app updates, cache migration,
account switch, graduation, and maintainer succession. Companion to
[ARCHITECTURE.md](ARCHITECTURE.md) (architecture of record),
[PLAN.md](PLAN.md) (scope, phases, gates D1/D2/D3),
[ERP-MECHANICS.md](ERP-MECHANICS.md) and
[ERP-DATA-LAYER.md](ERP-DATA-LAYER.md) (recon facts). Where this document
proposes a mechanism the others do not yet have, it says **proposed**;
nothing here silently overrides ARCHITECTURE.md, and gate D2
(sideload vs Play) is **not** decided here.

No credentials were used to write this document and none are recorded
in it. No ERP login was performed for it.

**Claim labels** (same convention as ERP-MECHANICS.md):

- **[V] verified** — seen in the 21 Dec 2026 read-only recon or present
  in repo code/docs as recon output.
- **[I] inferred / proposed** — design consequence or proposal drawn
  from [V] facts; not observed, not yet built.
- **[O] open** — unknown until a capture, a sourced rule, or a named
  decision; must not be coded as fact.

## 0. Principles and decision summary

Five rules govern everything below; each is inherited, not new:

1. **The ERP is the source of truth; the cache is disposable**
   (ARCHITECTURE §1.2). Any lifecycle event that cannot be resolved
   locally is resolved by re-fetching, never by inventing or merging
   data. The one exception is the on-device archive (§1.4): once the ERP
   stops showing an old semester, the local copy is the only copy, so it
   is treated as user data, not cache.
2. **Never silent wrong data.** Drift, rollover and migration all fail
   loud: stale-but-labelled cache plus a banner, never a computed 0%,
   never last semester rendered as current (ARCHITECTURE §1.3, PLAN F24).
3. **History is append-only.** Old semesters, superseded grades and
   write-intent audit entries are archived read-only, never deleted by
   sync, migration or rollover. Only explicit user action (sign-out
   wipe §7, export-then-delete §8) removes them.
4. **Identity comes from the ERP, verbatim — and a term never gates.**
   Session labels, semester labels, division, batch, pattern/cohort and
   mentor are stored exactly as printed and only normalised for use as
   keys. The app never derives a student's semester/year/pattern from
   admission year arithmetic. MITAOE has no VITAP semester system: a
   session/semester term is an optional printed label, so missing,
   partial, invalid or mismatched labels never block sign-in,
   navigation, fetch, render, cache or demo seeding — current data
   files and reads termless (`Query::NONE`, `~current`) instead, with
   no term invented (FIX E no-gate rule,
   [SEMESTER-SYSTEM-FIX-H-23DEC.md](SEMESTER-SYSTEM-FIX-H-23DEC.md) §0,
   which supersedes any line here that reads as requiring a term).
5. **No new server.** Update checks, drift signalling and alumni feeds
   must work with the v1 no-backend stance (ARCHITECTURE §1.4) or be
   explicitly gated like MCP hosting (D3). Anything needing a server is
   marked [O] with its cost.

| Topic | Proposed here [I] | Still open [O] |
|---|---|---|
| Term identity | Optional label only: `TermKey { session, semester }` from ERP labels when present, cache keyed by it; absent/partial/mismatched labels file termless (`~current`) and never gate (§1, §10; FIX E no-gate rule) | Labels browser-proven 23 Dec 2026 12:44 IST (FIX H, SEMESTER-SYSTEM-FIX-H-23DEC.md): no global picker, Sem III fixed text, session DECEMBER 2026 (MAY 2026 / DECEMBER 2025 also offered), attendance dropdown III (I, II also offered), results radios I/II, course/fees/marks/dashboard no picker. Still open: control postback shape and rollover behaviour |
| Rollover detection | Label change primary; course-set + attendance-reset corroborating; user confirms ambiguous cases (§1.2) | How the fixed Sem III text / DECEMBER 2026 session and per-page option lists change at rollover (there is no global selector to auto-advance — FIX H) |
| Archive | Per-term read-only archive, never auto-deleted; CGPA from archived + current results (§1.4) | Result/SGPA schema itself (empty at recon [V]); grade scale/formula unsourced |
| Cohorts/patterns | Rules config keyed by verbatim cohort label; unknown cohort ⇒ ERP-printed values only (§2.4) | Which patterns exist (2019/2022/2023 NEP or other), per-pattern credits/grade rules |
| Backlog/revaluation | Status read v1, submits v1.1 two-step; grade history append-only (§3) | Backlog/ATKT display + replacement-grade rules; revaluation columns |
| Parser drift | Per-spec `parser_version`, golden fixtures, drift state + banner, fix via release (§4) | Remote-config channel (needs hosting decision); drift telemetry (privacy) |
| App updates | GitHub Releases + opt-in in-app check, no forced update; versionCode discipline (§5) | **D2: sideload vs Play — not decided here**; signing-key custody |
| Migration | Cache schema versioned; migrate-or-refetch, refetch default; settings migrated (§6) | None blocking; archive format needs a migration path of its own |
| Accounts | Single account; switch = full wipe; no multi-account v1 (§7) | Whether multi-account is ever wanted (sibling/shared phone) |
| Graduation | Alumni mode: read-only archive + export + public jobs feed (§8) | How graduation is detected if ERP access is revoked at exit |
| Maintenance | Named roles, runbook, semester-start checklist, succession + pause criteria (§9) | Who succeeds Kunal/the friend; support channel (PLAN §11) |

## 1. Semester / session rollover

### 1.1 What the ERP exposes

- [V] The Attendance Details tab has a **semester/session toggle**
  (ERP-DATA-LAYER.md, ERP-MECHANICS §2). `AttendanceData`,
  `TimetableData`, `InternalMarksData`, `MarksDetailsData`,
  `ResultData`, `ExamRegistrationData` and `CourseRegisteredData` in
  `rust/erp-proto/src/types.rs` already carry `semester: Option<String>`
  and `session: Option<String>`; `RegisteredCourse` carries both per
  course; `FeeRow` carries `year` + `semester`.
- [V] **Browser-proven 23 Dec 2026, 12:44 IST (FIX H;
  [SEMESTER-SYSTEM-FIX-H-23DEC.md](SEMESTER-SYSTEM-FIX-H-23DEC.md)
  governs):** there is **no global semester picker** and no toggle on
  every term-scoped page. Current **Sem III is fixed printed text**;
  session is **DECEMBER 2026** with **MAY 2026** and **DECEMBER 2025**
  also offered; **attendance** has a dropdown showing **III** with
  **I** and **II** also offered; **results** have radios **I** and
  **II** (no III); **course/fees/marks/dashboard have no picker** and
  open directly. **CGPA printed 8.17** in that check (that account —
  verbatim display only, never hard-coded). The payment page was not
  used. [O] Still open: the postback/request shape for changing the
  per-page controls, and rollover behaviour. The earlier
  "labels/format uncaptured" framing is superseded.
- [I] Therefore term identity is **opaque and optional**: a `TermKey`
  is the pair (session label, semester label) exactly as printed,
  normalised only for keying (trim, collapse whitespace, case-fold),
  and it exists only when both labels are present and valid. The app
  displays the ERP's own labels and never parses a date or an ordinal
  out of them for logic. Sorting terms chronologically uses first-seen
  order (§1.4), not label parsing — labels like `DECEMBER 2026` vs
  `MAY 2027` sort wrong as strings and their format is [O] anyway.
  No label pair means no `TermKey` and no gate: the page still opens,
  fetches, renders and caches termless (`~current`) — a term is
  metadata, never a prerequisite (FIX E).

### 1.2 New-semester detection

[I] Detection runs on every sync that fetches a term-scoped page
(dashboard, attendance, course_registered, profile). Signals, in
descending authority:

1. **Session/semester label change (primary).** The default-selected
   option on the toggle, or the `session`/`semester` fields parsed from
   `course_registered`/`attendance`/`profile`, differ from the stored
   current `TermKey`. This alone is sufficient to *propose* rollover.
2. **Course-set change (corroborating).** The registered course codes
   are disjoint (or near-disjoint: ≥ ~70% replaced) from the current
   term's set, with no label change — e.g. the ERP advanced the data
   but the toggle default lagged, or labels were never captured.
3. **Attendance reset (corroborating, never sufficient alone).**
   Summary totals collapse toward zero (e.g. previous total > 20,
   new total < 5) while course codes changed. Alone it is
   indistinguishable from a parser/drift failure, so alone it triggers
   the drift guard (ARCHITECTURE §1.3), not rollover.
4. **Profile semester change (corroborating).**
   `StudentProfile.semester` advances (or `division`/`batch` change
   with it, §2.2).

[I] State machine (in `mmate-core`, §10): `Current(term)` →
on signal 1, or signals 2+3 together → `RolloverSuspected(old, new)` →
the app **does not silently switch**. It shows a one-time sheet:
"ERP now shows ⟨new label⟩. Start ⟨new label⟩ as your current semester?
⟨old label⟩ stays saved in History." Confirm → archive old term
(§1.4), make new term current, fetch fresh. Dismiss ("not yet") → keep
old term current, keep fetching it if the ERP still serves it, re-ask
at most once per day; if the ERP no longer serves the old term, its
pages render from archive with a "saved copy" stamp. Rationale: a
wrong auto-switch during results/fees week (when the ERP may flip
selectors early) is exactly the F24 wrong-numbers failure; one tap per
semester is cheap insurance. [O] If Phase 2 capture proves the ERP
flips the default selector atomically at term start and never early,
auto-switch with an undo banner is acceptable — decide with that
evidence, not before.

[I] **Direct entry, no term picker, no gate (FIX H + FIX E — Vitap
Mate picker model retired for MITAOE).** Screens open directly on the
ERP's current data (Sem III fixed text, session DECEMBER 2026); there
is no manual term picker on attendance/marks/results and no app-wide
current-semester switch. Past-semester viewing exists only where the
ERP itself offers it, mirrored locally on that screen: the attendance
dropdown (III shown; I, II also offered) and the results radios
(I, II). Marks, course, fees and dashboard have no picker in the ERP
and get none in the app. Viewing a past value through one of those
per-page controls never changes which term is "current" for
badges/widgets/inbox. Rollover detection above is likewise never a
gate: a missing/partial/mismatched label proposes nothing and blocks
nothing — current data renders and caches termless (`~current`)
until labels say otherwise, and no confirmation sheet may stand
between the student and their current pages. See
SEMESTER-SYSTEM-FIX-H-23DEC.md §0.

### 1.3 Cache keying across rollover

- [V] Docs already specify `pages/<semester>/<cache_file>.json`
  (ARCHITECTURE §6, ERP-DATA-LAYER.md) and `Query.semester` exists in
  `pagespec.rs`; but `Query` has **no session field**, and no spec
  declares whether it is term-scoped. Popup pages
  (`attendance_history`, `internal_marks_detail`) share one
  `cache_file` across all course codes.
- [I] Proposed key: `pages/<term_key>/<cache_file>` for term-scoped
  specs, `pages/_global/<cache_file>` for term-independent ones
  (profile, notices, holidays, placement, mentor, disciplinary,
  grievance/feedback history, fees — fees rows already carry
  year/semester per row [V]), and
  `pages/<term_key>/<cache_file>/<course_code>.json` for popup specs.
  `<term_key>` is a filesystem-safe slug of the normalised labels plus
  a short hash, so label-format surprises cannot break paths.
  §10 names the exact fields to add. Until then, the current
  `pages/<semester>/` layout must not ship as-is: two sessions with the
  same semester label (repeat year, backlog semester) would collide.
- [I] **Termless current bucket (FIX E):** a term-scoped page whose
  labels are missing/partial/invalid — or whose filing term is simply
  unknown — caches under `pages/~current/<cache_file>` (`Query::NONE`)
  and reads back from there. It is never skipped for want of a term,
  never filed under an invented/guessed term, and a payload label
  mismatch does not drop it; the printed labels ride verbatim inside
  the envelope. Demo seeding follows the same rule in its own
  labelled namespace.

### 1.4 Archiving: old terms are read-only, never deleted

- [I] On rollover confirm, the old term's directory becomes an
  **archive**: sync never writes to it again (except the one-time
  backfill below), screens render it read-only with a "Saved ⟨date⟩ —
  ERP may differ" stamp, and no TTL/drift logic applies. Archives are
  excluded from backup rules the same way live cache is
  (ARCHITECTURE §10) — they contain marks/fees — but they are user
  data: app updates and cache migrations must preserve or migrate
  them (§6), and only sign-out wipe (§7) or explicit delete removes
  them.
- [I] **Backfill before archiving:** at rollover, attempt one final
  fetch of the old term's results/marks/attendance via the toggle if
  the ERP still offers it (results often post after the new term
  starts). If the toggle no longer offers the old term, archive what
  is cached and label gaps honestly ("Result not captured — check
  ERP"). A periodic "results may have posted for ⟨old term⟩" prompt
  is allowed once, not a nag loop.
- [I] **Per-semester history + CGPA:** History screen lists terms in
  first-seen order, each with archived attendance summary, internal
  marks, result courses/SGPA as printed. CGPA is shown **only** as:
  (a) the ERP-printed CGPA from the newest result that carries one
  (`ResultData.cgpa` [V, provisional]), else (b) nothing. Computing
  CGPA from archived SGPAs needs the credit weights + formula, which
  are [O] (result pages empty at recon [V], PLAN F2); an app-computed
  CGPA appears only after the scheme is sourced, labelled as the app's
  maths with its inputs visible, per ARCHITECTURE §1.3. The same rule
  applies to any cross-semester attendance aggregate: show per-term
  printed %; do not average percentages.
- [O] Storage growth is trivial (JSON per term, ~8–10 terms), but
  notice attachments/admit-card PDFs in Docs are not: archive keeps
  documents the student explicitly saved, auto-downloads are pruned
  at rollover with notice. Exact retention is a settings decision.

## 2. Mid-semester and structural changes

### 2.1 Course registration change mid-semester

- [V] Course Registered carries credits and Audit/Honor/Backlog flags
  plus session/semester per course; Course Registration is a write
  (read-first v1, submit v1.1, PLAN §4d).
- [I] Add/drop, elective swap or audit conversion mid-term is a normal
  sync diff, not a rollover: `course_registered` is the spine; when
  its course set changes within the same `TermKey`, attendance/marks/
  timetable joins re-key by `course_code`, the change inbox records
  "Course added/dropped: ⟨code⟩", and cached popup data for a dropped
  course is kept (labelled dropped) until term end — its attendance
  may still matter for a dispute. A newly added course with zero
  attendance rows renders "no classes recorded yet", never 0%.
  Detection must not misfire §1.2: same labels ⇒ no rollover however
  large the course-set change; signal 2 only corroborates.
- [I] If the same `course_code` reappears with a different name/credits
  (curriculum revision), ERP-printed current values win on screen; the
  diff is logged, history keeps the old printed values.

### 2.2 Division / batch / mentor change

- [V] `StudentProfile` has `division` and `batch` fields [I-shaped,
  columns unverified]; Mentor-Mentee is a Complete Detail tab with
  generic sections (columns [O]).
- [I] Division/batch changes (reshuffle at year start, branch change)
  are profile diffs: update current values, keep a small local
  "profile history" (field, old, new, first-seen date) so a timetable
  change is explainable, and invalidate `timetable` cache immediately
  (division change ⇒ new class TT) rather than waiting out its 24 h
  TTL. Mentor change likewise updates `mentor` cache and inbox
  ("Mentor changed"), with the old mentor retained in history —
  students need the old name for pending OD/leave approvals.
- [I] None of these trigger rollover or archive; they are attributes
  of the student, not of the term.

### 2.3 Year promotion (FY → SY → TY → Final)

- [I] Promotion is not a separate mechanism: it is rollover (§1)
  plus profile attribute change (§2.2). The app displays year/semester
  exactly as the ERP prints them (`StudentProfile.semester`,
  programme/branch verbatim) and never computes "SY" from admission
  year — lateral-entry, year-back (detention) and branch-change
  students would all be mislabelled. [O] Whether the ERP prints a
  year label at all is uncaptured; if it does not, the app shows
  semester label only and invents nothing.
- [I] Year-back / detention (same semester label, new session) is
  precisely why `TermKey` includes session (§1.3): the repeated term
  archives separately, both attempts stay in History, and CGPA rules
  for repeated terms follow the sourced scheme [O], not an assumption.

### 2.4 Branch / pattern cohorts coexisting

- [O] Which curriculum patterns run concurrently at MITAOE (e.g.
  2019 / 2022 / 2023 NEP patterns), which branch-year uses which, and
  each pattern's credits, grade scale, assessment scheme and backlog
  rules are **not in repo sources** and were not recon-verified. The
  new Electronics & Computer branch (2026 intake) is [V] from PLAN
  §3b; its pattern is [O]. Curriculum documents are the sourcing route
  (ARCHITECTURE §7.3, PLAN P1).
- [I] Design consequence: **all academic rules are config keyed by a
  verbatim cohort label** (pattern + branch as printed on profile/
  course registration, once captured), never global constants. The
  75% attendance line is already config (ARCHITECTURE §2.2); grade
  points, SGPA formula, IA/MSE/ESE maxima and credit totals join it
  per cohort. Unknown/unmapped cohort ⇒ the app shows ERP-printed
  values only and hides every computed verdict (calculator, planner,
  needed-in-ESE) — the ARCHITECTURE §2.2 "hide if wrong" rule applied
  per student. A cohort mapping is added only with a sourced document
  cited in the config, and a wrong mapping is a release-blocking bug
  class (§4.3).
- [I] Course codes are not assumed unique across patterns: joins key
  on (term, course_code) within one student's data, which is safe;
  any future cross-student feature (PYQ index P3, notes) must key on
  (pattern, branch, course_code) or it will mix syllabi.

## 3. Backlog / re-exam / revaluation lifecycle

- [V] Examination menu has **Backlog Registration**,
  **Re-Medial Registration** and **Revaluation Form**; Revaluation
  Details is a Complete Detail tab; Exam Time Table rows carry
  Regular/Backlog (`ExamRegistrationKind`); Course Registered carries
  an `is_backlog` flag. Columns beyond that, and all submit mechanics,
  are [O]. Backlog/ATKT display rules are explicitly UNVERIFIED
  (ARCHITECTURE §0).
- [I] Lifecycle the app must represent, read-first (v1) then writes
  (v1.1, PLAN §4d two-step confirm + read-back):
  1. **Backlog appears** — a course flagged backlog in
     `course_registered`, or a Backlog row in `exam_schedule`, or a
     failed/absent grade in an archived result. The app surfaces it
     in Subjects/Exams as printed; it never declares a backlog from
     its own marks maths.
  2. **Registration window** — backlog/re-medial registration status
     read in v1; submit in v1.1 under §7.1 of ARCHITECTURE (form
     extracted fresh, review, confirm, one POST, read-back). Fee
     linkage (backlog exam fee in `fees` rows) shown as printed;
     no in-app payment (read-only display; payment is out of scope).
  3. **Re-exam** — admit card seat + exam TT row join the regular
     exam surfaces, labelled Backlog/Re-Medial as printed.
  4. **Result update** — the new grade arrives via Result Details
     (possibly under a later session label). It **supersedes for
     display, never overwrites history**: the archived term keeps the
     original grade; a grade-history entry records (course, old grade
     + term, new grade + term, first-seen date). CGPA display follows
     §1.4 — ERP-printed CGPA wins; app-computed CGPA, once the scheme
     is sourced, must implement the sourced replacement rule (best
     attempt / latest attempt / average) per cohort (§2.4), [O] until
     then.
  5. **Revaluation** — application status from Revaluation Details
     (generic rows today); a changed mark/grade after revaluation
     follows the same append-only grade-history path, labelled
     "after revaluation" only if the ERP prints that provenance —
     otherwise "updated ⟨date⟩". Revaluation fee, if any, as printed
     in fees; no in-app payment.
- [I] **Re-medial vs backlog** are kept as distinct ERP labels end to
  end (types, inbox wording, history); the app does not merge them
  into one "backlog" concept, because eligibility/fees may differ
  [O]. If capture shows they are the same flow, merging is a
  deliberate, documented change.
- [I] Detention/condonation interaction (attendance shortage barring
  exam registration) is [O] policy; until sourced, the app shows the
  ERP's registration status verbatim and never predicts detention.

## 4. ERP page-structure changes breaking parsers (drift)

MasterSoft will change pages — semester rollover, fee-head changes and
vendor updates are named drift sources in PLAN §11. This section is
the continuity design for that certainty.

### 4.1 Parser versioning per page spec

- [V] Today `PageSpec<T>` (`pagespec.rs`) has name/args/nav/cache_file/
  TTL/builder/parser/`is_empty` and **no version field**; parsers are
  mock-fixture `data-*` scanners awaiting real capture
  (ERP-MECHANICS §8).
- [I] Proposed: each spec gains `parser_version: u32`, bumped on any
  extraction change for that page, and every cache payload is wrapped
  in an envelope recording `spec_name`, `parser_version`,
  `schema_version` (§6), `term_key`, `fetched_at_unix` (§10). Drift
  reports, goldens and release notes then name exact versions
  ("attendance parser v3 broke on the new toggle markup"), and a
  downgrade/rollback can refuse caches written by a newer parser
  instead of misreading them.
- [I] Menu/tab label changes are versioned the same way:
  `MENU_SECTIONS` / `STUDENT_COMPLETE_DETAIL_TABS` are the discovery
  vocabulary [V]; a renamed label is a spec change with alternates
  listed explicitly (ARCHITECTURE §4.5), never fuzzy matching.

### 4.2 Fixture / golden tests

- [V] Protocol exists: structural-rebuild fixtures, invented values,
  second-person grep, 26 specs each needing fixtures + goldens, drift
  mutations (PLAN §5, §9 testing loops; ARCHITECTURE §10).
- [I] Lifecycle additions: (a) **keep old fixtures** — when a page
  changes, the new fixture is added and the old one retained, so a
  parser must handle both layouts during transition (ERP may serve
  old/new by cohort or roll back); deleting a fixture requires noting
  why the layout is dead. (b) **Layout-check assertions** beyond
  `is_empty`: expected column headers/labels present, row-shape
  sanity (counts parse as numbers, % within 0–100, dates parse) —
  a page that parses non-empty but wrong (columns swapped) is the
  dangerous case, and `is_empty` alone cannot catch it. (c) A
  deliberately broken/mutated fixture per spec proving the drift
  path fires (already in PLAN testing loop 2).

### 4.3 Drift detection and graceful degradation

- [V] Base behaviour is designed: empty/drifted parse keeps last good
  cache, marks stale, surfaces "layout may have changed — verify in
  portal", never overwrites, never zeroes (ARCHITECTURE §1.3/§6,
  ERP-MECHANICS §4). `NavTargetMissing`/`UnrecognisedLayout` are the
  error vocabulary.
- [I] Proposed escalation ladder, per spec, so one broken page does
  not poison the app:
  1. **First failure** — keep cache, freshness stamp ages, small
     "couldn't refresh ⟨page⟩" note on that screen only.
  2. **Repeated failure** (≥2 syncs or >48 h) — loud banner on the
     affected screen + More hub: "⟨Page⟩ layout may have changed in
     the ERP. Showing saved data from ⟨date⟩. Open ERP to verify."
     with the Open-ERP escape hatch (E24) one tap away. Computed
     verdicts from that page (skip planner, fee due state) are
     hidden or stamped as based on stale data.
  3. **Known-broken version** — once maintainers confirm drift, the
     release notes / update prompt (§5) name the broken page and the
     fixed version; the banner can say "fixed in vX.Y — update"
     only via the update check, not a server push (§4.4).
- [I] **Never silent wrong data** is the invariant: if layout checks
  (§4.2b) fail, the payload is discarded even if non-empty. The
  support answer stays "portal wins; here's the stamp" (PLAN §10.5).
- [O] Drift telemetry (opt-in, anonymous "spec X parser vN failed"
  counts) would shorten detection from "friend notices" to hours, but
  v1 has no backend and no analytics on ERP data (ARCHITECTURE §10);
  adding any endpoint is a privacy + hosting decision for Kunal,
  default **off/not built**. Manual reporting (in-app "report wrong
  data" composing a GitHub issue with spec/version/freshness, **no
  page HTML, no personal data**) is the no-server substitute [I].

### 4.4 Remote config / update channel options

[I] Options, in increasing infrastructure; pick none by default:

| Option | What it enables | Cost / risk |
|---|---|---|
| **A. Release-only (default)** | Fixes ship as app releases (§5); drift banner is local logic | Slowest fix propagation; zero infra; consistent with no-backend v1 |
| **B. Static config file on GitHub** (raw JSON in repo/releases, fetched opt-in) | Kill-switches: mark spec/parser version known-broken, hide a calculator, adjust TTLs/threshold config, announce "ERP changed, fix in progress" | A network fetch to GitHub (disclose; no identifiers sent); config must be signed or at least schema-validated + fail-closed to bundled defaults; Play policy check if D2 = Play |
| **C. Hosted config/telemetry service** | B + drift telemetry + staged rollout | A server to run/secure/pay for; contradicts v1 stance; only via a D3-style gate |

[I] Recommendation: ship A; design config-owned values (threshold,
cohort rules §2.4, TTLs) so B can override them later without a schema
change; adopt B only when the first real drift incident proves A too
slow. Remote config must never carry credentials, selectors that
redirect fetches off `mitaoe.mastersofterp.in`, or code.

### 4.5 How fast a fix ships

- [V] Fix loop is friend reports → capture under §5 protocol → parser
  fix + golden → CI → release; expected turnaround **days**, no SLA,
  stated in listing/About (PLAN §11, ARCHITECTURE §11).
- [I] Budget the path honestly: report (hours–days, depends on the
  friend noticing) + capture session (calendar-bound on the friend)
  + fix/golden/CI (hours) + distribution (sideload: immediate;
  Play: review latency [O], D2). The app-side degradation (§4.3) is
  what makes days acceptable. A parser-only fix must be releasable
  as a patch release without unrelated changes — keep release
  branches/tag discipline (§5) so a drift fix is never blocked behind
  a feature.

## 5. App updates

- [O] **Gate D2 pending: sideload vs Play is not decided in this
  document** (PLAN §7/§9K, ARCHITECTURE §10). Everything below works
  for either; channel-specific items are marked.
- [I] **GitHub Releases as the canonical artefact** either way: every
  release is a signed APK (+ checksum) attached to a tagged GitHub
  release with notes naming parser-version changes and known drift
  (§4.3). If D2 = Play, Play is an additional channel for the same
  versionCode, not a different build.
- [I] **In-app update check: opt-in, no forced update.** A settings
  toggle (default off until D2 decides the channel; if sideload-only,
  default on is defensible because there is no store to update
  through — Kunal's call at D2) checks the GitHub releases feed at
  most daily, sends no identifiers, and shows a dismissible prompt
  with release notes. **Never forced**: no blocking update wall, no
  remote disable of old versions — a student mid-exams with a working
  cached app must not be locked out by an update they cannot download.
  The one exception is honesty, not force: if a parser version is
  known-broken (§4.3), its banner says so and points at the fix.
  Play in-app-update remains stripped (PLAN F23) unless D2 = Play and
  it is re-added deliberately.
- [I] **versionCode discipline** (PLAN §9L/F31): monotonic integer,
  bumped every release including parser-only patches; versionName
  `MAJOR.MINOR.PATCH` where PATCH = parser/drift fixes, MINOR =
  features, MAJOR = breaking cache/archive migration (§6). Never
  reuse a versionCode; sideload and Play builds of one release share
  it. Downgrade installs are unsupported — §6 envelope checks make an
  older build refuse newer caches rather than corrupt them.
- [O] Signing-key custody + offline backup (losing the key ends Play
  updates for `com.mitaoe.mate` and breaks sideload update continuity)
  — owner Kunal, decided with D2 (PLAN §9 release checklist).
  Keystore never in repo, never in chat.

## 6. Data migration between app versions

- [I] **Cache schema versioning:** every cached payload sits in the
  §4.1 envelope with `schema_version` (shape of the typed data) and
  `parser_version` (extraction that produced it). `erp-proto` types
  evolve additively where possible (`#[serde(default)]` on new
  fields, as `history`/`components`/`extra` already do [V]);
  renames/removals bump `schema_version`.
- [I] **Migration-or-refetch policy: refetch is the default.** Live
  cache is disposable (principle 1): on schema mismatch, unknown
  version, or parse failure of the cache file itself, delete that
  page's cache and refetch on next sync; screens show the honest
  empty/stale state meanwhile. Writing cache migrators is justified
  only when refetch is impossible or expensive — which is exactly
  the **archive** (§1.4) and **settings**, below. Corruption tests
  for the store already exist in the upstream core being pruned
  (ARCHITECTURE §2.4); keep them pointed at the envelope.
- [I] **Archive migration is mandatory:** archived terms cannot be
  refetched once the ERP drops them, so archive payloads get real
  migrators (old schema → new, fixture-tested with a saved archive
  from each released schema version), and a failed archive migration
  keeps the original file untouched and surfaces an error — never
  deletes. Export (§8) doubles as the escape hatch.
- [I] **Settings migration:** settings (theme, tabs, toggles, consent
  state, current `TermKey`, profile history, grade history, write
  audit) are versioned as one store with stepwise migrators and
  defaults for new keys; consent state is never silently widened by
  migration (a new consent scope defaults off). Sealed credentials
  are not migrated — if the sealing format changes, wipe and ask the
  student to log in again (§7); never transform plaintext.
- [I] **First-run-after-update check:** on version change, run a
  one-time integrity pass (envelopes readable, archives present,
  term key sane) and log counts only. Failure degrades per-page
  (refetch) or per-archive (keep + warn), never a crash loop; a
  "reset cache (keeps history/settings)" action in settings is the
  manual version of the same policy.

## 7. Account switch / logout

- [V] Base rules exist: password opt-in + Keystore-sealed, cookie jar
  sealed, both wiped on sign-out with cache; consent explicit;
  no silent auto-relogin (ARCHITECTURE §5).
- [I] **Single-account stance for v1:** one student per install.
  "Switch account" = sign out (full wipe, below) then log in as the
  other student. Multi-account (per-account namespaces, quick switch)
  is **not built**: it multiplies credential-sealing, cache-keying,
  archive and consent surface for an unproven need, and a shared-phone
  scenario is better served by wipe-on-switch than by two students'
  marks sitting side by side. Revisit only on real demand; the
  `TermKey`/envelope design does not block it later.
- [I] **Sign-out wipe, complete and verifiable:** sealed password +
  Keystore key material for it, cookie jar, live cache, archives,
  Docs downloads, write-intent audit, inbox, profile/grade history,
  settings tied to identity (keep only device-level appearance if
  the student chooses "keep appearance"). The confirmation sheet
  lists what will be deleted and offers **Export first** (§8)
  before wiping — sign-out is the one place history deletion is
  allowed (principle 3), so it must be informed. Wipe is local-only;
  it does not touch the ERP account, and the copy says so.
- [I] **Account-change detection without sign-out:** if a login
  succeeds but profile identity (name/identifier as printed [O which
  field]) differs from the cached profile, treat as account switch:
  stop sync, prompt "This looks like a different student. Erase the
  previous student's data on this phone?" — never merge two
  students' caches/archives, never render the previous student's
  data under the new login. This also covers a friend logging in on
  the student's phone to "just check".
- [I] Session expiry is not logout: expiry keeps cache/archives and
  nudges re-login (ARCHITECTURE §5/§6); only explicit sign-out wipes.

## 8. Graduation / alumni mode

- [V] An `alumni` subdomain exists with a **public jobs feed with
  salary bands** (PLAN §3b/§4b P8, verified second pass); placement
  drives are an ERP dashboard widget while enrolled (E15).
- [O] What happens to ERP access at graduation (account disabled,
  read-only, unchanged) is unknown; detection therefore cannot rely
  on an ERP "graduated" flag until captured.
- [I] **Alumni mode is user-declared, not detected:** a settings
  action "I've graduated — switch to alumni mode" (also offered when
  login starts failing permanently or the final term archives, as a
  suggestion, never auto-applied). Alumni mode:
  - **Read-only archive:** all terms, results, fees history and saved
    documents remain browsable offline; sync, writes and login
    prompts stop; sealed credential + cookie jar are wiped on entry
    (no reason to keep them), with the wipe listed in the confirm
    sheet.
  - **Export:** one-tap export of the full archive as (a) **JSON**
    (the envelope payloads + term index — machine-readable, the
    student's own data in an open format) and (b) **PDF summary**
    (per-term attendance/marks/results/fees as printed, labelled
    "unofficial copy from MITAOE Mate, generated ⟨date⟩ — not a
    college document"). Export goes through the system share sheet /
    file picker only; nothing is uploaded. Export is also available
    pre-graduation and before sign-out (§7) — it is a data-ownership
    feature, not an alumni-only one.
  - **Alumni jobs feed:** the public P8 feed (source + date on
    screen, salary bands as printed) plus public notices/calendar if
    package Q shipped them; no ERP login, no personalisation from
    archived data beyond local filtering the student sets.
  - **Exit paths:** "delete everything" (full §7 wipe) and, if the
    student re-enrols (PG at MITAOE), sign in again — archives from
    the first enrolment are kept separate by identity check (§7)
    unless the student confirms same-person merge of history.
- [I] Alumni mode is post-v1 (package Q adjacency); v1 obligations
  are only: archives never auto-delete (§1.4) and export format
  stability (§6), so graduation in year 4 is not blocked by v1
  decisions.

## 9. Long-term maintenance ownership

- [V] Current model (PLAN §11, ARCHITECTURE §11): Kunal (VIT-AP
  student — not MITAOE) maintains, owns D2/D3 (D1 settled leave-as-is,
  23 Dec 2026), releases and support; the MITAOE
  friend is recon participant, fixture capturer and device tester —
  the only live-login dependency. Pause/kill criteria exist. This
  section adds continuity mechanics; it does not reassign roles.
- [I] **Bus factor, stated plainly:** today it is 1 maintainer + 1
  tester, at two different colleges, both graduating on a known
  horizon. The failure mode is not a dramatic shutdown; it is a
  parser breaking in results week after both have moved on, with
  students trusting stale fees. Mitigations, in order:
  1. **Runbook in repo** (`docs/RUNBOOK.md`, to create at first
     release): how to capture a fixture (§5 protocol), fix a parser,
     bump `parser_version`, cut a patch release, rotate/verify
     signing key, check public-feed currency, pause distribution.
     Written so a competent MITAOE student who has never seen the
     codebase can do a drift fix from it alone.
  2. **Succession:** before the friend's final year, recruit a
     successor tester/capturer at MITAOE (ideally two, different
     years/branches — also covers cohort variance §2.4); before
     Kunal's final year, a successor maintainer with repo + signing
     + release access transferred deliberately (key custody §5 is
     the hard part; plan it, don't improvise it). Alumni-mode
     students (§8) are the natural recruiting pool.
  3. **Honest end-of-life:** if no successor exists, execute PLAN
     §11 pause criteria — stop distribution, mark repo + listing
     unmaintained with date, ship a final release whose banner says
     data may be stale and points to Open ERP + export (§8). An
     archived, exportable app is a fine ending; a silently rotting
     one is not.
- [I] **Semester-start checklist for the maintainer** (run each term,
  ~1 hour + friend capture session):
  1. Confirm new session/semester labels with the friend; verify
     rollover detection (§1.2) fired correctly on a real device;
     archive backfill (§1.4) captured last term's results.
  2. Re-capture one fixture per term-scoped spec; diff against
     goldens; bump `parser_version` where layout moved (§4).
  3. Check menu/tab labels (`MENU_SECTIONS`, tabs) unchanged;
     check for new menu items (new ERP modules = new specs or an
     explicit not-building note).
  4. Re-verify public feeds: calendar/timetable (P4/P5), fee figure
     (P6), mess-menu currency (P9), alumni jobs (P8) — label stale
     or hide what cannot be re-verified (PLAN §11).
  5. Confirm cohort config (§2.4) for the incoming FY branch/pattern;
     add mapping only with sourced document.
  6. Check fees heads/instalment shape for the new year; hostel
     ledger separately.
  7. Release a patch if anything changed; update release notes +
     known-drift list; confirm update check (§5) sees it.
  8. Confirm tester + maintainer availability for the term;
     if either is gone, start succession/pause (§9) now, not at
     results week.
- [I] **Support continuity:** support channel + owner named before
  release (PLAN §11); "wrong data" reports follow §4.3 (portal wins,
  stamp shown, capture → fix). No support promise beyond the
  maintainer's stated hours; the listing says so.

## 10. Implementation hooks in the current scaffold (propose, do not code)

Exact places the above lands. Names are proposals; no code is changed
by this document.

### 10.1 `rust/erp-proto/src/types.rs`

- Add `TermKey { session: Option<String>, semester: Option<String> }`
  (normalised labels + `slug()` for cache paths, first-seen ordering
  kept by core) and use it in place of the loose
  `semester`/`session` pairs on `AttendanceData`, `TimetableData`,
  `InternalMarksData`, `MarksDetailsData`, `ResultData`,
  `ExamRegistrationData`, `CourseRegisteredData` — or, if the loose
  fields stay for parser simplicity, add `fn term_key(&self)` to
  each. `ExamScheduleData` and `AdmitCardData` currently lack
  `session` (and admit card lacks both) — add for keying.
  `DashboardData`, `NoticesData`, `PlacementData`, `HolidaysData`,
  `AssignmentsData`, `OdRecordsData`, `MentorData`, `FeedbackData`,
  `GrievanceData`, `DisciplinaryData`, `RevaluationData`,
  `StudentDetailData` have no term fields: correct if they are
  global (§1.3), but the envelope (§10.3) must still record the term
  context they were fetched under.
- `StudentProfile`: add verbatim `pattern`/`cohort` and `year_label`
  as `Option<String>` **only when capture verifies the ERP prints
  them** (§2.3/§2.4); `division`/`batch`/`branch`/`programme` already
  exist. Profile/grade history types (`ProfileChange`,
  `GradeHistoryEntry`) belong in `mmate-domain`, not `erp-proto`
  (they are app-derived, not parsed).
- `ResultCourse`/`ResultData` stay provisional until a populated
  result capture [V]; grade-history (§3) needs a stable course
  identity across terms: (course_code, term) — no new field, but
  `credits`/`grade_points` must be verified before any CGPA maths.

### 10.2 `rust/erp-proto/src/pagespec.rs`

- `PageSpec<T>` gains: `parser_version: u32` (§4.1),
  `scope: PageScope` where `PageScope = Term | Global | TermPopup`
  (§1.3), and `schema_version: u32` (§6). All 26 specs in `each()`
  get explicit values; `Visit` consumers (sync, cache warmer,
  diagnostics) read them from the spec, never hard-code per page.
- `Query<'a>` gains `session: Option<&'a str>` beside `semester`
  (or a single `term: Option<&TermKey>`), so builders can construct
  toggle posts once mechanics are captured; `Query::for_semester`
  becomes `for_term`. `discovered_href` handling is unchanged [V].
- `MENU_SECTIONS` / `STUDENT_COMPLETE_DETAIL_TABS` gain alternate-label
  support only when drift proves it needed (§4.1); label sets are
  versioned with the spec that consumes them.
- `rust/erp-proto/src/error.rs`: drift/rollover need no new parse
  errors (`UnrecognisedLayout`, `NavTargetMissing` exist [V]);
  layout-check failures (§4.2b) map to `UnrecognisedLayout` with the
  spec name, never page content.

### 10.3 Cache envelope + core (`mmate-core` / `mmate-domain`, future crates)

- `CacheEnvelope<T> { spec_name, parser_version, schema_version,
  term_key, fetched_at_unix, payload: T }` wraps every
  `pages/<term|_global>/<cache_file>` write; render path unwraps and
  checks versions (§6). Popup specs add the `course_code` path
  segment (§1.3) — today `attendance_history.json` /
  `internal_marks_detail.json` would collide across courses.
- Rollover state machine (§1.2), archive manager (§1.4), drift
  escalation (§4.3), account-identity check (§7) and alumni mode
  (§8) are `mmate-core` orchestration over `mmate-domain` state
  types; `erp-analytics` gains cross-term history/CGPA only after
  the scheme is sourced (§1.4). Kotlin side: direct-entry screens +
  per-page ERP-mirrored controls only (attendance dropdown, results
  radios — no term picker, FIX H) + history
  screens join `features/attendance|marks|grades`; export/alumni/
  update-check toggles join `features/settings`; rollover sheet and
  drift banner are `shell` surfaces. MCP tools (§12 ARCHITECTURE)
  inherit term/archive semantics from core — `get_attendance` etc.
  gain an optional term argument later, defaulting to current;
  archived data is read-only for MCP exactly as for the app.

### 10.4 Phase mapping (PLAN §9)

- Phase 2 / packages E–G: capture toggle labels + option lists,
  `TermKey`, `Query.session`, `PageScope`, envelope, parser/schema
  versions — before real parsers lock cache formats.
- Packages G–I: rollover detection + archive + history (read-all
  scope), drift ladder + layout checks.
- Package K/L: update check + versionCode discipline (with D2).
- v1.1 (M): backlog/re-medial/revaluation submits (§3).
- Package Q / post-v1: alumni mode + jobs feed (§8), remote config
  option B only if drift history justifies it (§4.4).

## 11. Open decisions register

| # | Decision / unknown | Owner | Needed by |
|---|---|---|---|
| L1 | Session/semester selector labels, formats, toggle mechanics, past-term availability | Friend capture (Phase 2) | Before `TermKey` locks |
| L2 | Auto-switch vs confirm-on-rollover (§1.2) | Kunal, with L1 evidence | Package G |
| L3 | Result/SGPA/grade schema + CGPA replacement rule per cohort (§1.4/§3) | Sourced rulebook + populated capture | Before any CGPA display |
| L4 | Pattern cohorts present + per-cohort rules config (§2.4) | Curriculum docs (P1) | Before computed verdicts |
| L5 | Backlog vs re-medial semantics, fees, ATKT/detention rules (§3) | Capture + rulebook | v1.1 writes (M) |
| L6 | Remote config option B adoption (§4.4); drift telemetry (default no) | Kunal | After first drift incident |
| L7 | **D2 sideload vs Play** (not decided here); update-check default; signing-key custody (§5) | Kunal | Package K |
| L8 | Multi-account ever? (default no, §7) | Kunal | Only on real demand |
| L9 | ERP access after graduation; alumni detection (§8) | Friend/alumni observation | Package Q |
| L10 | Successor tester + maintainer; runbook creation (§9) | Kunal + friend | First release; succession before final years |
