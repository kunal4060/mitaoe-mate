# MITAOE Mate — shell & screens map

Audit of the copied Vitap Mate shell + feature screens, and the plan to turn
them into MITAOE screens. ERP recon is still pending (no credentials, no
login), so every MITAOE-specific field below is marked **verify in recon**
unless it comes from the agreed feature list (attendance + 75% calculator,
timetable, marks IA 30 + MSE 20 + ESE 50 / results, fees, notices, exam
schedule / admit card, profile, PYQs, academic calendar, widgets, offline,
change inbox).

## Audit snapshot (21 Dec 2026)

| Area | Size | Notes |
|---|---|---|
| `shell/src/mitaoemate/` | 21 Kotlin files, 3,610 lines | Registries, nav, More hub, inbox, onboarding, updates |
| `features/` | 17 modules, 261 Kotlin files, 33,667 lines | See decision table |
| Registered `Feature`s | 14 | `shell/.../Features.kt`: 13 in More groups + `wrapped` (route-only) |
| Non-registry modules | 4 | `account`, `developer`, `login`, `settings` (reached via shell routes, not More tiles) |
| Theme packs | 8 registered in `Themes.kt` | Expressive + 6 copied packs (liquidglass, retropixel, holiday, notebook, nothing, cyberpunk) + BuiltInExtras |

Decision counts over the 17 feature modules: **keep 2 · adapt 12 · drop 3**
(plus the `mess` sub-feature inside `docs` and the shell's synthetic
`mess_or_exams` tab, both drop). "Keep" means no MITAOE-specific redesign —
only the ERP data source changes. "Adapt" means the layout/flow survives but
fields, terms, or sub-flows change. "Drop" means remove from v1; revisit only
if recon proves an MITAOE equivalent exists.

## Design language to reuse (do not reinvent)

All new/adapted screens compose existing primitives; no new visual system.

- **Page chrome** — `ShellPage` (`shell/.../Page.kt`): tab roots get the
  date/activity lead (`TabBarLead`), semester pill, avatar → Settings;
  pushed screens get back arrow + title. Content bottom padding already
  clears the floating bar (`BarSpace = 96.dp`); lists must use
  `LocalContentPadding`.
- **Floating pill nav** — `FloatingNavBar` (62 dp + 5 dp pad), scrub-able,
  hides on pushed screens, rises on return (`Shell.kt`). Tabs are a pager;
  only the bar moves it.
- **Hero card + cookie badge** — accent-subtle card with `Modifier.heroCookie()`
  watermark (theme's `BadgeRole.Watermark` silhouette, 9-sided cookie in
  Expressive) and a `ThemeBadge(BadgeRole.Hero, …)` icon badge. Pattern:
  More's changes banner, Profile/Settings headers, Account hero.
- **Connected blocks** — `ListGroup` + `GroupItem`: segmented rows clipped to
  `extraLarge`, `SegmentedGap` between rows, section title in primary
  `titleSmall` with 16 dp inset, optional footer. More's tile grid is the
  same idea in 3 columns with per-section badge shapes (`sectionShapes`).
- **Connected choice** — `ConnectedChoice` sliding pill for in-screen
  segmented switches (semester/view/kind pickers in marks, exams, grades,
  profile, outing).
- **Chips & states** — `StatusChip` / `ToneBadge` for status, `EmptyView`
  (cookie-badged icon + title + optional action) for empty states,
  `SectionHeader` for list sections, skeleton lists while first-loading,
  cached content instantly thereafter (offline-first).
- **Detail routes** — `Feature.detail` + `LocalOpenDetail` for one-item
  screens (course, document, pass); item key must survive process death.
- **PDF affordance** — `Feature.pdf` + long-press avatar (`PdfMenu`) where a
  printable page makes sense (timetable, grades today).

## Navigation plan

### Tabs

Default already correct in `shell/.../Nav.kt` and stays:

```
defaultNavTabs = ["timetable", "attendance", "more"]
```

- Timetable first (today-first home), Attendance second (the 75% question),
  More as hub. User-customisable via Settings → Tabs (`TabsScreen`) as today.
- **Remove** the synthetic `mess_or_exams` tab choice (`MessOrExams.kt`,
  `Features.kt:tabChoices`): there is no mess menu to alternate with. Exams
  becomes a normal pinnable feature. This also removes the per-minute
  `nowTab` refresh loop in `Shell.kt`.
- Pinnable (`tabChoices` = non-full-screen features + More/Settings):
  timetable, attendance, subjects (coursepage), exams, marks, results
  (grades), calendar, notices, fees, pyqs, docs, profile. ERP webview stays
  `fullScreen = true` (never a tab), as today.
- Suggested (not forced) exam-season pin set to surface in onboarding copy:
  Timetable / Exams / More. Do not auto-change a user's saved tabs.

### More hub groups (proposed `featureGroups`)

Today: Classes (timetable, attendance, coursepage) · Exams and results
(exams, marks, grades) · Campus (calendar, outing, biometric, mess) ·
Tools (docs, profile, vtop). Proposed:

| Group | Tiles (3-col grid) | Change |
|---|---|---|
| Classes | Timetable · Attendance · Subjects | coursepage relabelled |
| Exams and results | Exams · Marks · Results · PYQs | grades relabelled, PYQs new |
| Campus | Calendar · Notices · Fees | outing/biometric/mess out, notices+fees in |
| Tools | Docs · Profile · ERP | vtop already labelled "ERP" |

More keeps, in order: (1) changes banner when unseen > 0 (hero card, count
badge, → Inbox), (2) the four tile groups with pin badges on tabbed tiles,
(3) "App" `ListGroup`: Changes row, Refresh all (`FetchAll`), Settings,
About/updates. Changes from today: drop the Wrapped card at top (see
wrapped = drop/defer), drop "Connected apps" row unless a server story is
revived, keep Refresh all wording ("Update all your ERP pages now" already
generic).

### Shell routes (`Shell.kt` Entry)

Keep: `more`, `settings` (+ settings pages, Tabs, Theme Studio), `inbox`,
`updates`, `account`, `developer`/`inspector`/`activity`/`sync_history`
(hidden dev), feature screens + details, `ComingSoon` fallback.
Drop: `vitian_backup`, `connected_apps`, `connection` (proxy route story —
see account). Rename later (ids are routes/settings keys/log src, so rename
in one deliberate pass with the Rust core, not piecemeal): `vtop` → `erp`.

## Feature decisions

| # | Module | Registered id / label | Decision | Reason in one line |
|---|---|---|---|---|
| 1 | timetable | `timetable` / Timetable | **Keep** | Today/week/grid/countdown is college-agnostic |
| 2 | attendance | `attendance` / Attendance | **Adapt** | 75% engine is the core ask; OD/debar semantics differ |
| 3 | coursepage | `coursepage` / Course page | **Adapt** | Becomes Subjects hub; file/lecture model needs recon |
| 4 | exams | `exams` / Exams | **Adapt** | MSE/ESE schedule + admit card, not CAT/FAT |
| 5 | marks | `marks` / Marks | **Adapt** | Fixed IA 30 + MSE 20 + ESE 50 breakdown |
| 6 | grades | `grades` / Grades | **Adapt** | Results: SGPA/CGPA, grade scale to verify |
| 7 | calendar | `calendar` / Calendar | **Adapt** | Academic calendar; event kinds relabelled |
| 8 | outing | `outing` / Outing | **Drop** | VIT hostel outing-pass flow; no MITAOE equivalent known |
| 9 | biometric | `biometric` / Biometric | **Drop** | VIT gate-punch feed; no MITAOE equivalent known |
| 10 | docs | `docs` / Docs (+ `mess` / Mess) | **Adapt** (mess: drop) | Document vault stays; mess menu import goes |
| 11 | profile | `profile` / Profile | **Adapt** | PRN/branch/division fields; mentor tab to verify |
| 12 | vtop | `vtop` / ERP | **Adapt** | Full-screen ERP webview fallback, MasterSoft session |
| 13 | wrapped | `wrapped` / Wrapped | **Drop** (defer) | Semester story depends on dropped VIT data; revisit post-v1 |
| 14 | account | — (route `account`) | **Adapt** | Credential management stays; VITian/connected-apps go |
| 15 | login | — (signed-out flow) | **Adapt** | MasterSoft sign-in; OTP/Gmail/invite flows unproven |
| 16 | settings | — (route `settings`) | **Adapt** | Appearance/tabs/sync stay; VIT-only rows go |
| 17 | developer | — (hidden routes) | **Keep** | Inspector/flows/sync history are internal tooling |

### Per-feature notes

**timetable — keep.** Agenda day view, week strip, weekly grid, focus/next
class card, countdown, attendance pill per class, PDF export. Adapt only
field labels if recon shows division/batch instead of slot/section
(**verify**: MITAOE timetable grain — division, batch, room, faculty).
Mock must include a lab block and a free gap so grid/agenda both exercise.

**attendance — adapt.** Keep the whole engine: subject cards with % ring/
counts, course detail (Overview + Calculator tabs), class history calendar,
75% calculator ("can skip N", "attend next M", max reachable %), skip-day
planner, outlook till exam/semester end, guide screen. Changes:
threshold stays 75% but must come from config, not a hard-coded VIT rule;
"On duty" (OD) status and the debarred line need MITAOE equivalents or
removal (**verify**: condonation/medical leave, detention rule, theory vs
practical attendance split, whether ERP posts per-lecture history or only
totals — calculator degrades gracefully to totals-only).

**coursepage — adapt to Subjects.** Today: course list → course screen with
sections, lecture plan, syllabus/material downloads. MITAOE ERP may not have
an LMS-style course page (**verify**). Plan: relabel "Subjects"; each subject
is a hub joining timetable slots, attendance %, marks breakdown, and PYQ
links for that subject — useful even if ERP has no files. Keep file
downloads only if recon finds material endpoints; otherwise the Files
section is omitted, not shown empty.

**exams — adapt.** Keep timeline grouped by day, next-exam hero, venue/seat/
reporting facts, undated section. Changes: exam kinds are MSE and ESE
(plus practical/oral if recon shows them — **verify**); add **admit card**
as a detail screen (see New screens); seat/block fields per MasterSoft
hall-ticket layout (**verify**). "Till CAT/FAT" horizons in attendance
planner become "Till MSE/ESE".

**marks — adapt.** Keep per-course cards, assessment rows, weight bar,
semester picker. Restructure around the fixed scheme: **IA 30 + MSE 20 +
ESE 50 = 100** per subject. Hero per subject: total so far / 100 with
segmented weight bar (IA/MSE/ESE segments, unposted segments hatched/neutral
with "not posted"). IA sub-split (tests/assignments/attendance component?)
is **verify in recon** — render sub-rows generically from parser output,
never hard-code. ESE row appears only after results; before that show
"ESE · to come". Remove weighted/weightage VIT semantics unless recon shows
scaled marks.

**grades — adapt to Results.** Keep CGPA hero card, GPA-by-semester trend,
semester view, history, grade planner (target CGPA), PDF. Relabel tile
"Results". **Verify**: grade scale and grade points, SGPA/CGPA formula,
credit system, backlog/ATKT display, whether ERP gives grade cards per
semester. Planner stays client-side maths over verified grade points.

**calendar — adapt.** Keep month grid, day detail, event list, "days left /
next holiday" outlook hero. Event kinds relabel: Exam, Lab exam (was
"Lab FAT"), Holiday, Event, No classes, Classes; add MSE/ESE/IA windows,
fee due dates, and notice deadlines if recon exposes them (**verify**
whether MasterSoft has an academic-calendar page or this is curated data —
if curated, it ships as bundled JSON updated per semester, clearly dated).

**outing — drop.** General/weekend/vacation outing applications, warden
rules, pass document: VIT hostel-specific (1,606 lines). Remove tile, route,
inbox kind. If recon finds an MITAOE leave-application module, build a
small **Leave** screen fresh from its actual form; do not resurrect the
pass flow speculatively.

**biometric — drop.** Gate entry/exit punch timeline (309 lines). No known
MITAOE student-facing punch feed. Remove tile/route. (Unrelated to phone
biometric unlock, which is not part of this feature.) Revisit only if recon
shows attendance punches in ERP.

**docs — adapt; mess sub-feature drop.** Keep document vault: import,
search, PDF viewer, share/save. This is also where downloaded admit cards,
fee receipts, and PYQ papers land. Drop `messFeature`, `MessScreen`,
`MessImport`, mess timings — no hostel mess menu story for MITAOE v1
(revisit only if students ask and a menu source exists).

**profile — adapt.** Keep hero (avatar cookie, name, id pill), Profile tab
(contact/addresses/parents/more-details connected blocks, copy/reveal
rows). Fields become PRN/roll no., branch, division, batch/year, mentor or
class-teacher (**verify** which exist in ERP). Mentor-messages tab only if
ERP has mentor messaging; otherwise single-tab profile with no
`ConnectedChoice`.

**vtop — adapt to ERP.** Keep full-screen webview with toolbar, search,
recent pages, session sharing with the sync engine — as the escape hatch for
anything not yet parsed (fees payment, forms). Point at
`mitaoe.mastersofterp.in`, rename id `vtop` → `erp` in the coordinated
rename pass, keep hidden in demo (`notInDemo`). Payment flows stay in the
webview; the app never handles card/UPI input itself.

**wrapped — drop for v1, defer.** Full-screen semester story (3,735 lines)
built on CAT/FAT/OD/mess/biometric slides. Remove More card + route from
v1. Revisit as "Semester wrapped" after one real semester of MITAOE data
exists (attendance arc, marks, results, calendar) — the slide engine can be
revived then; do not ship it on mock data.

**account — adapt.** Keep: saved-login editing, sign-out (clears offline
data), password-manager handover. Drop: VITian backup session screens,
connected apps / QR pairing, connection route (direct/proxy) — all tied to
the Vitap server story; MITAOE build is local-only unless that changes.
`RegnoSheet` becomes PRN/roll-no. display (**verify** identifier name).

**login — adapt.** Keep the cookie-badge hero, username/password form,
demo entry, choose-semester step if ERP needs it. **Verify in recon**
before keeping any of: OTP challenge + autofill + Gmail forwarding/cleanup,
invite gate, forwarding setup — these exist for VTOP's OTP login and are
presumed dead weight for MasterSoft until proven otherwise. Error copy must
name ERP/MasterSoft, never VTOP.

**settings — adapt.** Keep appearance/themes/Theme Studio, tabs editor,
background sync, live updates, insights toggle, download folder, profile
header. Drop rows: VITian backup, OTP autofill (unless login recon revives
it), mess-related tab options. Semester setting stays if ERP is
semester-scoped (**verify**).

**developer — keep.** Inspector, flow log, sync history, activity sheet,
share logs; hidden behind 7-tap version (`MoreScreen.rememberDeveloperTaps`)
+ Settings diagnostics. Only term sweep (VTOP → ERP in labels).

### Shell surfaces

| Surface | Decision | Notes |
|---|---|---|
| `Shell.kt` pager + overlay nav | Keep | Remove `MessOrExams` refresh loop |
| `NavBar.kt` / floating pill | Keep | Scrub, hide-on-push unchanged |
| `Page.kt` / `TabBar.kt` header | Keep | Avatar dot logic loses VITian-expired state |
| `MoreScreen.kt` | Adapt | Groups above; drop Wrapped card + Connected apps row |
| `Inbox.kt` (Changes) | Adapt | Change kinds below |
| `Onboarding.kt` | Adapt | Drop OTP-autofill + backup-session groups unless revived |
| `FetchAll.kt` | Keep | "Refresh all" over ERP pages; OTP status line only if OTP exists |
| `UpdatesScreen.kt` (About) | Adapt | Credits keep Vitap Mate attribution (MIT); links to MITAOE repo |
| `UpdatePill/UpdateRequired` | Keep | Generic |
| `VitianExpiredPrompt.kt` | Drop | With VITian backup |
| `WrappedCard.kt` | Drop | With wrapped |
| `MessOrExams.kt` | Drop | With mess |
| `ComingSoon.kt` | Keep | Fallback for unbuilt routes during rollout |

**Change inbox kinds** (`Inbox.kt` label/icon/shape/page maps, Rust
`ChangeKind`): keep ATTENDANCE, MARKS, TIMETABLE, EXAMS, GRADES→"Results",
CALENDAR; drop OUTING; FILES → retarget to Subjects/PYQs or drop; add
NOTICES and FEES (fee due/paid changes are high-value alerts). Each kind
needs cookie-shape + Lucide icon + target page in the three `when` maps —
exhaustive `when`s make omissions compile errors, which is the safety net.


## Terminology mapping (VIT → MITAOE)

Rule: user-visible strings use MITAOE terms; internal ids (`vtop`, `regno`,
`vitian_*` routes/log tags) rename in one coordinated pass with core/Rust so
settings keys and saved routes migrate deliberately, not by find-replace.

| VIT term | Where it lives today | MITAOE term / action |
|---|---|---|
| CAT-1 / CAT-2 | marks, exams, wrapped, attendance horizons | **MSE** (mid-semester exam, 20) — IA tests are part of IA 30 |
| FAT | exams, calendar "Lab FAT", timetable | **ESE** (end-semester exam, 50); "Lab ESE"/practical exam (**verify**) |
| OD (on duty) | attendance status, calculator, wrapped | Drop unless recon shows an equivalent leave/condonation status; then label it as ERP does (**verify**) |
| Debarred | attendance standing | Detention / not eligible (**verify** exact MITAOE rule + wording; threshold 75%) |
| Regno / registration number | login invite gate, account `RegnoSheet`, profile, settings header | **PRN** and/or roll number — whichever ERP shows (**verify**; show both if both exist) |
| Outing (general/weekend/vacation) + pass | outing feature, inbox kind | Drop; fresh Leave screen only if ERP has leave application |
| Mess menu / timings | docs mess sub-feature, `MessOrExams` tab | Drop |
| Biometric (gate punches) | biometric feature | Drop |
| Wrapped | wrapped feature, More card | Drop v1; "Semester wrapped" if revived |
| VTOP | vtop feature (label already "ERP"), login/account copy, `vtop.vitap.ac.in` link | **ERP** / MasterSoft ERP; host `mitaoe.mastersofterp.in` |
| VITian backup session | account, settings, onboarding, shell prompt | Drop (local-only build) |
| Mentor + cabin + messages | profile mentor tab | Mentor / class teacher (**verify** existence + fields) |
| Slot / section / venue | timetable, coursepage, exams | Division / batch / room / block (**verify** ERP labels) |
| Credits, GPA/CGPA | grades, planner | SGPA/CGPA (**verify** scale + formula) |
| Semester (season names) | semester picker, onboarding, wrapped | Semester N / academic year as ERP names it (**verify**) |
| Course page | coursepage feature | **Subjects** |
| Grades | grades feature | **Results** |
| OTP login / Gmail forwarding | login, onboarding, settings | Presumed drop; keep only if MasterSoft login actually uses OTP (**verify**) |
| Invite gate / demo | login | Demo stays (mock data); invite gate only if rollout needs it |

Term sweep scale (word-boundary hits, `shell/` + `features/*/src`):
outing 97, vitian 81, mess 63, vtop 58, wrapped 65, regno 27, mentor 24,
OD 20, biometric 19, FAT 15, CAT 14. Most die with their dropped features;
the rest is copy edits inside adapted screens.

## New screens

All three follow the same skeleton: `Page(title, id)` chrome → hero card
(cookie badge + headline number/state + `StatusChip`) → `ConnectedChoice`
filter if needed → connected-block lists (`ListGroup`/`GroupItem` or card
rows with `SegmentedGap`) → `EmptyView` when empty → bottom padding from
`LocalContentPadding` so the floating pill never covers the last row.
Each is a registered `Feature` (tile in More, pinnable as tab, detail route
where listed) with skeleton-then-cache loading like existing screens.

### Fees (`fees`, Campus group, icon: Lucide `Wallet`/`ReceiptIndianRupee` — pick at build)

Purpose: what is due, what is paid, receipts — read-only. Payment itself
happens in the ERP webview (button deep-links there); the app never collects
payment credentials.

- **Hero card**: cookie badge + "₹X due" headline (or "All paid" success
  tone), subline "Academic year · Semester N", `StatusChip` for state
  (Due / Overdue / Paid / Partially paid), due-date line when unpaid.
- **Connected blocks**: "This year" group — one row per fee head
  (tuition, development, exam, other heads as ERP lists them — **verify**)
  with amount, paid/due chip; "Payments" group — receipt rows (date,
  amount, mode, receipt no.) tapping to receipt detail/PDF in Docs viewer;
  "Previous years" collapsed group if ERP exposes history.
- **Actions**: "Pay on ERP" filled button (opens ERP webview at fees page),
  long-press avatar PDF summary if printable.
- **States**: nothing due → success hero + payments list; overdue → danger
  tone hero + inbox FEES change; empty (no fee data yet) → `EmptyView`
  "No fee details yet" with Refresh action.
- **Detail route**: receipt (`detail/fees/<receiptId>`) reusing Docs PDF
  viewer; save-to-Docs action.
- **Verify in recon**: fee heads, instalments, due dates, receipt format,
  scholarship/concession rows, whether amounts are per year or semester.

### Notices (`notices`, Campus group, icon: Lucide `Megaphone`/`BellRing`)

Purpose: college/department notices without opening ERP. Distinct from the
Changes inbox (diffs of *your* data) — notices are published announcements;
a new notice also raises a NOTICES inbox change + optional notification.

- **Hero strip** (only when unread > 0): accent hero card, cookie badge,
  "N new notices", tap scrolls to first unread. No hero when caught up —
  list starts immediately (like Inbox summary line).
- **Filter**: `ConnectedChoice` — All / Unread / Exams / Fees / General
  (categories from ERP if present, else client-side keyword buckets —
  **verify** notice metadata: department, category, attachment, expiry).
- **List**: day-grouped connected rows (`SectionHeader` "Today",
  "Yesterday", date): unread dot, title (2 lines), source/department +
  date subline, attachment chip (PDF) when present. Read state is local,
  persisted, survives sync.
- **Detail route**: notice body (rendered text/HTML sanitised to plain
  paragraphs + links), attachment opens in Docs viewer, share action.
  Mark-read on open; "Mark all read" in overflow (mirrors Inbox clear).
- **States**: empty → `EmptyView` "No notices yet"; offline → cached list
  with stale banner pattern used by other screens.
- **Verify in recon**: notice source (ERP module vs website vs PDF
  circulars), pagination, attachments, whether notices are
  student-specific or broadcast.

### PYQs (`pyqs`, Exams and results group, icon: Lucide `FileQuestion`/`LibraryBig`)

Purpose: previous-year question papers by subject and exam, one tap to PDF.

- **Entry**: tile in More + "PYQs" section inside each Subjects detail
  (deep-link filtered to that subject) + pinnable tab.
- **Hero card**: cookie badge + "Papers for Semester N", subline with
  subject count / paper count, `StatusChip` for next exam (MSE/ESE + date)
  when known — PYQs are an exam-season screen.
- **Filter**: `ConnectedChoice` — All subjects / MSE / ESE (exam kind);
  subject picker as connected rows, not a dropdown.
- **List**: `ListGroup` per subject (code + name, paper count at title
  end): rows per paper — "ESE · Dec 2025", pages/size, downloaded check
  when cached in Docs. Tap → Docs PDF viewer; long-press → save/share.
- **States**: subject with no papers → row disabled with "No papers yet"
  chip (never a dead tap); whole screen empty → `EmptyView` explaining
  papers appear as they are collected.
- **Source — verify before building**: ERP may not host PYQs. Options in
  order: ERP downloads, college website, curated bundle/repo. Copyright:
  only redistribute papers the college itself publishes. Until source is
  settled, ship the screen behind mock data + `ComingSoon`-style gate
  rather than scraping third-party sites.
- **Verify**: paper naming (year, exam kind, subject code), solution/
  answer-key availability, file sizes for offline caching.

### Admit card (detail inside Exams, not a new tile)

- Entry: hero-adjacent connected row on Exams when a hall ticket exists —
  "Admit card · ESE" with cookie badge, chip "Downloaded"/"On ERP".
- Detail: hero card (student name, PRN/roll no., exam kind + semester),
  connected facts block (seat no., block/room, reporting time — fields as
  ERP prints them, **verify**), paper list mini-timeline, buttons:
  "Open PDF" (Docs viewer), "Save to Docs", "Open on ERP" fallback.
- Never fabricate a hall ticket: if ERP only gives a PDF, show the PDF;
  the native summary mirrors parsed fields only.

### Conditional: Leave (only if recon finds it)

If MasterSoft has a leave/absence application, spec it from the real form
at that point (apply sheet + status list in outing's visual pattern, new
code). Until then: nothing in nav, no placeholder tile.

## Mock-data needs (until ERP parsers land)

One shared demo dataset behind the existing demo account (`AppStore`
demo flag; ERP webview already hidden via `notInDemo`). Mock data must be
obviously fictional (invented name/PRN), internally consistent across
screens (same subjects everywhere), and cover edge states — screens are
reviewed against it, so it is a spec, not filler.

| Screen | Mock needs |
|---|---|
| Timetable | 5–6 subjects, Mon–Sat week, 1 lab block (2–3 h), 1 free gap, rooms + faculty, one day fully free |
| Attendance | Per subject: held/attended covering safe (>85%), edge (75–78%), below (<75%), and not-started (0/0); per-lecture history for ≥2 subjects; one subject where skip-planner says "attend next 4" |
| Subjects | Same subject set; one subject with files, one without; PYQ counts matching PYQ mock |
| Marks | IA partial (some sub-rows posted, one absent), MSE posted for half the subjects, ESE unposted everywhere; one subject total near a grade boundary |
| Results | 3 completed semesters (SGPA trend up/down), current semester in progress, one backlog/failed subject if scale supports it, credits earned/registered |
| Exams | MSE schedule (3 papers dated, 1 undated), ESE far-future, venues + seat numbers, admit card present for MSE |
| Calendar | Current month with holiday, IA window, MSE window, fee due date, one no-classes day |
| Fees | One head fully paid, one partially paid, one due soon, one overdue; 3 receipts with numbers/modes; previous-year summary |
| Notices | 8–10 notices across categories, 3 unread, 2 with PDF attachments, one long body, dates spanning today → last month |
| PYQs | 4 subjects × 2–4 papers (MSE+ESE, two years), 1 subject with none, sizes/pages, 1 already downloaded |
| Profile | Full field set incl. parents/address rows, mentor/class-teacher block |
| Inbox | One change per kept kind incl. urgent attendance drop and fee due; unread + seen mix |
| Docs | 3–4 PDFs (admit card, receipt, PYQ, imported file) |
| Login/onboarding | Demo entry path only; no fake OTP flow |
| Widgets | Today's classes + attendance % from same mock (widget workstream) |

Rules: mock lives behind the demo flag only, never mixed into a real
account's cache; every screen must also render its true empty state (mock
off, no cache) — `EmptyView` copy reviewed per screen; numbers in mock
must satisfy the 75% and IA+MSE+ESE maths exactly, since calculator and
weight-bar bugs hide in inconsistent fixtures.

## Sequencing

1. **Registry surgery** (one change): remove outing/biometric/mess/wrapped
   tiles + `MessOrExams` tab choice, relabel coursepage→Subjects,
   grades→Results, add fees/notices/pyqs features pointing at
   `ComingSoon`/mock screens, More groups as above. App still builds and
   demos end-to-end.
2. **Mock dataset** wired to demo account; screens reviewed in all 6 themes.
3. **Adapted screens** in dependency order: timetable/attendance (core),
   marks/exams/results, calendar/profile/subjects, login/account/settings
   term + flow sweep.
4. **New screens** fees → notices → PYQs (source permitting) → admit card,
   each landing mock-first, parser-second.
5. **Coordinated rename pass** with core/Rust: `vtop`→`erp`, regno→prn,
   drop `vitian_*`/`outing`/`mess` ids, inbox kinds finalised.
6. Wrapped revival decision after first real semester of data.

## Open questions for recon (blockers marked *)

- *MasterSoft login: OTP or plain password? Session lifetime? (login,
  onboarding, settings, FetchAll copy)
- *Identifier: PRN, roll number, or both? (profile, account, admit card)
- *Attendance grain: per-lecture history or totals only? Theory/practical
  split? Detention/condonation rules?
- *Marks: IA 30 sub-split, MSE/ESE posting order, scaled vs raw marks.
- *Results: grade scale/points, SGPA/CGPA formula, backlog display.
- Fees: heads, instalments, receipts, scholarship rows.
- Notices: source, categories, attachments, targeting.
- PYQs: legitimate source and redistribution terms.
- Calendar: ERP page or curated bundle? Who updates it per semester?
- Subjects: any LMS/material endpoints, or hub-only?
- Mentor/class-teacher data and messaging in ERP?
- Leave application module present? (decides Leave screen)
- Exam practical/oral components and hall-ticket fields.

## Changed in this audit

- `docs/SCREENS.md` (this file).
- `shell/src/mitaoemate/App.kt`: notice/paused sheet "open ERP" link pointed
  at `https://vtop.vitap.ac.in`; now `https://mitaoe.mastersofterp.in`
  (host from README). Variable names (`openVtop`, `onOpenVtop`) untouched —
  they rename in the coordinated pass.
