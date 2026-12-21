# MITAOE Mate — shell & screens map

Audit of the copied Vitap Mate shell + feature screens, mapped to the
**recon-verified MasterSoft ERP** (21 Dec 2026; no credentials/login/real
data in this doc). Real menu — Academic: Online Payment, Online Payment
Hostel, Student Complete Detail, Student Information, Course Registration,
Feedback, OD Apply · Examination: Revaluation, Backlog Reg, Re-Medial Reg,
EXAM REGISTRATION, Admit Card · Administration: Grievance. Dashboard
widgets: Institute Details, Attendance overall %, Assignments count,
Announcement, Notifications, Today's TT (Slot, CCode), Class TT Mon–Sat,
Attendance/subject, Exam TT (Date, Slot, CCode, Course, Sem, Reg/Backlog),
Placement Scheduled (Company, Date, Salary, Eligibility, Degree & Branch),
Holiday List, Notice/News + attachment. Complete Detail tabs: Student Info,
Personal, Address, Qualification, Fees, Course Registered, Attendance,
Disciplinary, Result, Revaluation, Marks, Internal Marks, Mentor-Mentee.
**No library/mess/transport in the ERP — dropped permanently.** Scope
(Kunal): all ERP data into the app; writes read-first, write-later with
two-step confirm; payment via ERP WebView/HDFC only (PLAN §4d). Fields
still marked **UNVERIFIED** are genuinely unknown (SGPA/scale, IA/MSE/ESE
scheme, identifier name, assignment detail, feedback form).

## Audit snapshot (21 Dec 2026)

| Area | Size | Notes |
|---|---|---|
| `shell/src/mitaoemate/` | 21 Kotlin files, 3,610 lines | Registries, nav, More hub, inbox, onboarding, updates |
| `features/` | 17 modules, 261 Kotlin files, 33,667 lines | See decision table |
| Registered `Feature`s | 14 | `shell/.../Features.kt`: 13 in More groups + `wrapped` (route-only) |
| Non-registry modules | 4 | `account`, `developer`, `login`, `settings` (reached via shell routes, not More tiles) |
| Theme packs | 8 registered in `Themes.kt` | Expressive + 6 copied packs (liquidglass, retropixel, holiday, notebook, nothing, cyberpunk) + BuiltInExtras |

Decision counts, recounted after recon: over the 17 copied feature
modules **keep 1 · adapt 13 · drop 3** (timetable moved keep→adapt: code-only
ERP shape; developer is the sole keep). Plus **10 new screens** (Fees,
Notices, OD, Placement, Holidays, Assignments, Mentor, Grievance, Feedback,
Hostel Fees) and the Admit Card detail inside Exams. Planned feature
surfaces: 17 − 3 dropped + 10 new = **24** (+ admit-card detail). PYQs are
**not** a new screen anymore — no ERP source in recon (PLAN P3, cut).
"Adapt" = layout/flow survives, fields/terms/sub-flows change to the real
ERP. "Drop" = remove; library/mess/transport/outing/biometric are permanent
(no ERP module), wrapped is defer.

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
  timetable, attendance, subjects, assignments, exams, marks, results, od,
  calendar, holidays, notices, fees, hostel-fees, placement, mentor,
  grievance, feedback, docs, profile. ERP webview stays
  `fullScreen = true` (never a tab), as today.
- Suggested (not forced) exam-season pin set to surface in onboarding copy:
  Timetable / Exams / More. Do not auto-change a user's saved tabs.

### More hub groups (proposed `featureGroups`)

Today: Classes (timetable, attendance, coursepage) · Exams and results
(exams, marks, grades) · Campus (calendar, outing, biometric, mess) ·
Tools (docs, profile, vtop). Proposed (24 surfaces, recon-mapped):

| Group | Tiles (3-col grid) | ERP source |
|---|---|---|
| Classes | Timetable · Attendance · Subjects · Assignments | Class/Today's TT, Attendance tab, Course Registered, dashboard count |
| Exams and results | Exams · Marks · Results · OD | Exam TT/Reg/Admit, Internal Marks, Result/Marks tabs, OD Apply |
| Campus | Notices · Fees · Hostel Fees · Placement · Holidays · Calendar | Notice/News, Online Payment, Online Payment Hostel, Placement Scheduled, Holiday List |
| Support | Mentor · Grievance · Feedback · Profile | Mentor-Mentee tab, Administration, Academic, Complete Detail |
| Tools | Docs · ERP | Attachments/slips/admit card, WebView escape hatch |

More keeps, in order: (1) dashboard strip — Institute Details line,
attendance overall %, assignments count, latest Announcement/Notification
(E2; hero card pattern), (2) changes banner when unseen > 0 (post-v1 inbox),
(3) the five tile groups with pin badges, (4) "App" `ListGroup`: Refresh
all, Settings, About/updates. Drop Wrapped card + Connected apps row.
Pinnable tabs add: od, placement, fees, hostel-fees, notices, assignments.
No library/mess/transport tiles, ever.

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
| 1 | timetable | `timetable` / Timetable | **Adapt** | Today's TT (Slot, CCode) + Class TT Mon–Sat, **code-only, no faculty/room** |
| 2 | attendance | `attendance` / Attendance | **Adapt** | Subject table + date popup PRESENT/ABSENT/OD; app-side 75% (no ERP threshold) |
| 3 | coursepage | `coursepage` / Subjects | **Adapt** | Course Registered hub: credits/flags/slip + joins; no LMS files |
| 4 | exams | `exams` / Exams | **Adapt** | Exam TT fields, EXAM REGISTRATION status, Admit Card seat no., reval/backlog/re-medial |
| 5 | marks | `marks` / Marks | **Adapt** | Internal Marks component popup (Type, Obtained, Max), generic rendering |
| 6 | grades | `grades` / Results | **Adapt** | Result/Marks tabs **empty in recon**; SGPA UNVERIFIED, planner hidden |
| 7 | calendar | `calendar` / Calendar | **Adapt** | Holiday List + Exam TT dates from ERP |
| 8 | outing | `outing` / Outing | **Drop (permanent)** | Real flow is OD Apply — new screen #20, fresh code |
| 9 | biometric | `biometric` / Biometric | **Drop (permanent)** | No punch feed in ERP |
| 10 | docs | `docs` / Docs (+ `mess`) | **Adapt** (mess: drop permanent) | Notice attachments, admit card, registration slip; no mess menu exists |
| 11 | profile | `profile` / Profile | **Adapt** | Complete Detail tabs incl. Disciplinary; identifier UNVERIFIED |
| 12 | vtop | `vtop` / ERP | **Adapt** | WebView escape hatch + **payment (HDFC) lives here only** |
| 13 | wrapped | `wrapped` / Wrapped | **Drop** (defer) | Revisit after a real semester of data |
| 14 | account | — (route `account`) | **Adapt** | Credential management stays; server/connected-apps go |
| 15 | login | — (signed-out flow) | **Adapt** | Session-encrypted paths/page-spec nav; captcha/session UNVERIFIED |
| 16 | settings | — (route `settings`) | **Adapt** | Appearance/tabs/sync stay; VIT-only rows go |
| 17 | developer | — (hidden routes) | **Keep** | Internal tooling; payment pages excluded from inspector/logs |
| 18 | — new | `fees` / Fees | **New** | Online Payment + Fees tab; pay via WebView/HDFC |
| 19 | — new | `notices` / Notices | **New** | Notice/News + attachment, Announcement, Notifications |
| 20 | — new | `od` / OD | **New** | OD records read v1; apply write-later two-step |
| 21 | — new | `placement` / Placement | **New** | Placement Scheduled widget fields as printed |
| 22 | — new | `holidays` / Holidays | **New** | Holiday List widget (+ Calendar feed) |
| 23 | — new | `assignments` / Assignments | **New (count)** | Dashboard count verified; detail UNVERIFIED |
| 24 | — new | `mentor` / Mentor | **New** | Mentor-Mentee tab, read as printed |
| 25 | — new | `grievance` / Grievance | **New** | History read v1; submit write-later two-step |
| 26 | — new | `feedback` / Feedback | **New** | Menu verified, form UNVERIFIED; submit write-later |
| 27 | — new | `hostel-fees` / Hostel Fees | **New** | Online Payment Hostel, separate from academic fees |

Recount: copied modules **keep 1 · adapt 13 · drop 3**; **new 10**;
planned surfaces **24** + admit-card detail. No PYQ/library/mess/transport
screen.

### Per-feature notes

**timetable — adapt (recon shape).** Agenda day view, week strip, weekly
grid, focus/next class card, countdown, attendance pill per class. Data is
**code-only**: Today's TT = (Slot, CCode), Class TT Mon–Sat — **no faculty,
no room, ever**; course name joined from Course Registered by CCode, code
shown when the join misses. Remove room/faculty rows from cards/grid/PDF.
Mock: lab block, free gap, one CCode with no registered-course match.

**attendance — adapt (recon shape).** Subject cards (62dp cookie badge %,
present/absent counts from the subject table), overall % hero (dashboard +
Attendance tab), course detail (Overview + Calculator), 75% calculator
("can skip N", "attend next M", max reachable %). **OD column is real**:
date-wise popup lists each date as PRESENT / ABSENT / **OD** — detail screen
shows that date list with OD chip, and OD dates count per the ERP's printed
% (prefer printed %; if recomputing, label the maths and state OD handling).
**No threshold in ERP**: 75% is app config, labelled "app's 75% line", until
the rulebook sources it. Condonation/detention wording UNVERIFIED — no
"debarred" copy until sourced.

**coursepage — adapt to Subjects / Course Registered.** Source: Course
Registered tab (credits/flags/slip) + Course Registration menu. Subject hub
joins: CCode + course name, credits, flags as printed, timetable slots,
attendance %, internal-marks components. Registration slip → Docs viewer.
Course Registration submit is write-later (§4d); v1 shows registered state.
No LMS files section — none in ERP.

**exams — adapt (recon shape).** Timeline from Exam TT (Date, Slot, CCode,
Course, Sem, **Reg/Backlog** flag as chip), next-exam hero, EXAM
REGISTRATION status row (REGISTERED chip; submit write-later), **admit
card** detail with seat no. (New screens), plus Revaluation / Backlog Reg /
Re-Medial Reg status rows (submits write-later). No venue/room unless ERP
prints it. Attendance horizons read "till exams", not CAT/FAT/MSE/ESE,
until exam-kind naming is sourced.

**marks — adapt to Internal Marks (recon shape).** Per-subject cards;
tap → **component popup** rendered as detail sheet: rows of
(Type, Obtained, Max) exactly as ERP prints, total = sum of printed
components over sum of printed maxima, labelled as such. **No assumed
IA 30 + MSE 20 + ESE 50 scheme** (UNVERIFIED) — weight bar segments come
from actual component maxima; a component type the app has never seen
renders generically, never dropped. Absent/not-posted shown as ERP prints
it, never as 0.

**grades — adapt to Results (verified-empty).** Result + Marks tabs exist
but were **empty in recon**; SGPA/grade scale UNVERIFIED. v1 ships the
screen with honest empty state ("No results posted in ERP yet" + Open ERP)
and, once ERP posts, renders printed rows generically. CGPA hero, trend
and planner stay hidden until scale/formula are sourced — no invented GPA
maths. Re-recon at first results posting.

**calendar — adapt.** Month grid + day detail fed by real ERP dates:
Holiday List (E16), Exam TT dates (E10), placement dates (E15). "Next
holiday" hero from Holiday List. No curated/bundled calendar, no invented
IA/MSE/ESE windows.

**outing — drop permanently.** Recon found the real flow: **OD Apply**
(Academic menu) → new OD screen (#20), built fresh. Outing code/tile/route/
inbox kind removed, not repurposed.

**biometric — drop permanently.** No punch feed in the ERP menu.
(Unrelated to phone biometric unlock.)

**docs — adapt; mess drop permanent.** Document vault: import, search, PDF
viewer, share/save — home for notice attachments, admit card, course-
registration slip. No mess module exists in ERP; `messFeature`/`MessScreen`/
`MessImport`/`MessOrExams` all removed.

**profile — adapt (Complete Detail).** Hero (avatar cookie, name, id pill)
+ connected blocks mirroring the tabs: Student Info, Personal, Address,
Qualification, Disciplinary — copy/reveal rows, fields exactly as printed,
missing fields omitted. Fees/Course Registered/Attendance/Result/Marks/
Internal Marks/Mentor-Mentee tabs live on their own screens, cross-linked.
Student Information menu item is the same source family. Identifier label
(PRN vs roll) UNVERIFIED — show ERP's printed label. Mentor is its own
screen (#24), not a profile tab; no mentor messaging assumed.

**vtop — adapt to ERP.** Full-screen webview, session-shared, page-spec
navigation (session-encrypted paths resolved in-session, never stored).
Escape hatch for anything unparsed **and the only payment surface**:
academic/hostel pay buttons deep-link here → HDFC gateway; app never
collects/stores/logs card/UPI input, payment pages excluded from
inspector/logs. Rename id `vtop` → `erp` in the coordinated pass; hidden
in demo (`notInDemo`).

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
CALENDAR; drop OUTING and FILES; add NOTICES, FEES, HOSTEL_FEES, OD,
PLACEMENT, GRIEVANCE (fee/OD/placement changes are high-value alerts). Each kind
needs cookie-shape + Lucide icon + target page in the three `when` maps —
exhaustive `when`s make omissions compile errors, which is the safety net.


## Terminology mapping (VIT → MITAOE)

Rule: user-visible strings use MITAOE terms; internal ids (`vtop`, `regno`,
`vitian_*` routes/log tags) rename in one coordinated pass with core/Rust so
settings keys and saved routes migrate deliberately, not by find-replace.

| VIT term | Where it lives today | MITAOE term / action |
|---|---|---|
| CAT-1 / CAT-2 | marks, exams, wrapped, attendance horizons | Exam-kind naming as ERP prints it; MSE/ESE + IA scheme **UNVERIFIED** — no assumed split |
| FAT | exams, calendar "Lab FAT", timetable | Drop; Exam TT Reg/Backlog flag is the printed distinction |
| OD | attendance status, calculator | **Real ERP status + OD Apply flow** — PRESENT/ABSENT/OD popup, OD screen #20 |
| Debarred | attendance standing | No ERP threshold printed; app-side 75% line labelled as app's; detention wording UNVERIFIED |
| Regno / registration number | login invite gate, account `RegnoSheet`, profile, settings header | **PRN** and/or roll number — whichever ERP shows (**verify**; show both if both exist) |
| Outing + pass | outing feature, inbox kind | Drop permanent; OD Apply is the real flow |
| Mess / library / transport | docs mess, `MessOrExams` | **Drop permanent — no ERP module** |
| Biometric (gate punches) | biometric feature | Drop |
| Wrapped | wrapped feature, More card | Drop v1; "Semester wrapped" if revived |
| VTOP | vtop feature (label already "ERP"), login/account copy, `vtop.vitap.ac.in` link | **ERP** / MasterSoft ERP; host `mitaoe.mastersofterp.in` |
| VITian backup session | account, settings, onboarding, shell prompt | Drop (local-only build) |
| Mentor + cabin + messages | profile mentor tab | Mentor-Mentee tab → Mentor screen #24, read as printed; no cabin/messages assumed |
| Slot / section / venue | timetable, exams | Slot + CCode (timetable code-only, no faculty/room); Exam TT Slot/CCode/Course/Sem/Reg-Backlog |
| Credits, GPA/CGPA | grades, planner | Credits from Course Registered; SGPA/scale UNVERIFIED (Result empty) |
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

All new screens follow the same skeleton: `Page(title, id)` chrome → hero card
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
  (heads/fields exactly as ERP prints them — recon-verified field set)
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
- **Recon-verified**: exact fee fields + instalments + fine + HDFC payment
  exist (Online Payment / Fees tab) — render fields as printed, labels from
  ERP. Hostel fees are the separate screen above.

### Notices (`notices`, Campus group, icon: Lucide `Megaphone`/`BellRing`)

Purpose: college/department notices without opening ERP. Distinct from the
Changes inbox (diffs of *your* data) — notices are published announcements;
a new notice also raises a NOTICES inbox change + optional notification.

- **Hero strip** (only when unread > 0): accent hero card, cookie badge,
  "N new notices", tap scrolls to first unread. No hero when caught up —
  list starts immediately (like Inbox summary line).
- **Filter**: `ConnectedChoice` — All / Unread / Exams / Fees / General
  (All/Unread, plus ERP-printed categories only if present — no invented
  keyword buckets).
- **List**: day-grouped connected rows (`SectionHeader` "Today",
  "Yesterday", date): unread dot, title (2 lines), source/department +
  date subline, attachment chip (PDF) when present. Read state is local,
  persisted, survives sync.
- **Detail route**: notice body (rendered text/HTML sanitised to plain
  paragraphs + links), attachment opens in Docs viewer, share action.
  Mark-read on open; "Mark all read" in overflow (mirrors Inbox clear).
- **States**: empty → `EmptyView` "No notices yet"; offline → cached list
  with stale banner pattern used by other screens.
- **Recon-verified source**: dashboard Notice/News + attachment,
  Announcement, Notifications. Categories/filter buckets only if ERP
  prints them; else All/Unread.

### OD (`od`, Exams and results group, icon: Lucide `CalendarCheck`/`ClipboardCheck`)

Purpose: on-duty records + (v1.1) apply. Source: Academic → OD Apply;
OD also appears in the attendance date popup (E3).

- **Hero card**: cookie badge + "N OD days this semester" (from records),
  `StatusChip` for latest record state as ERP prints it.
- **Records list**: connected rows per record — dates/period, reason/type,
  status chip (as printed), tap → detail mirroring printed fields.
- **Apply (v1.1, write-later)**: form mirrors the recon-verified ERP form;
  two-step confirm review sheet; one POST; read-back into records list
  (PLAN §4d). v1 shows records + "Apply on ERP" WebView button.
- **States**: no records → `EmptyView` "No OD records in ERP".

### Placement (`placement`, Campus group, icon: Lucide `Briefcase`)

Purpose: Placement Scheduled drives without opening ERP.

- **List**: connected rows per drive — Company (title), Date, Salary,
  Eligibility, Degree & Branch exactly as printed; upcoming first,
  past drives below a section header. Eligibility is shown, never judged
  ("you are/aren't eligible" needs a sourced rule).
- **Detail route**: full printed fields + Open ERP. Calendar feed (E15).
- **States**: none scheduled → `EmptyView` "No placement drives scheduled".

### Holidays (`holidays`, Campus group, icon: Lucide `Palmtree`/`CalendarHeart`)

Purpose: Holiday List at a glance. Hero: next holiday + days-left chip;
list grouped by month, date + name as printed; feeds Calendar. Empty →
`EmptyView`. (Also pinnable; Calendar remains the month view.)

### Assignments (`assignments`, Classes group, icon: Lucide `NotebookPen`)

Purpose: dashboard Assignments **count** (verified); detail UNVERIFIED.

- **Hero card**: cookie badge + count headline as printed on dashboard,
  freshness stamp. **No invented assignment list**: until a detail page is
  recon-verified, body = count + "View on ERP" button + honest note.
- If detail page found: per-subject rows (CCode join), due dates as
  printed — spec'd then, not now.

### Mentor (`mentor`, Support group, icon: Lucide `UserRoundCheck`)

Purpose: Mentor-Mentee tab, read as printed. Hero card (mentor name/role
as printed) + connected blocks for every printed field; cross-link from
Profile. No messaging/cabin hours unless ERP prints them. Empty →
`EmptyView`.

### Grievance (`grievance`, Support group, icon: Lucide `MessageSquareWarning`)

Purpose: grievance history + (v1.1) submit. Source: Administration →
Grievance.

- **History list**: rows with subject/category, date, status chip as
  printed; detail mirrors printed fields/thread.
- **Submit (v1.1)**: recon-verified form, two-step confirm, one POST,
  read-back into history (PLAN §4d). v1: history + "Raise on ERP" button.
- **States**: none → `EmptyView` "No grievances raised".

### Feedback (`feedback`, Support group, icon: Lucide `Star`/`MessagesSquare`)

Purpose: Academic → Feedback. Menu verified, **form fields UNVERIFIED**.

- v1: status/pending state if ERP prints one + "Open on ERP" button;
  honest empty state otherwise. **No guessed questionnaire UI.**
- Submit (v1.1) only after form recon: exact questions/scales, two-step
  confirm, read-back (PLAN §4d).

### Hostel Fees (`hostel-fees`, Campus group, icon: Lucide `BedDouble`/`Wallet`)

Purpose: Online Payment Hostel — **separate balance/flow from academic
Fees**, never merged into one total.

- Same skeleton as Fees: hero (due/paid as printed), printed fee fields,
  instalments/fine if printed, payment history/receipts if printed.
- **Pay button → ERP WebView → HDFC only**; app never handles card data;
  re-read balance on return (PLAN §4d).
- No mess/transport rows — those modules don't exist.

### Admit card (detail inside Exams, not a new tile)

- Entry: hero-adjacent connected row on Exams — "Admit card" with cookie
  badge, chip "Downloaded"/"On ERP"; EXAM REGISTRATION status
  (REGISTERED) shown alongside.
- Detail: hero card (student name, identifier as printed, semester),
  connected facts block (**seat no.** + any other printed fields), Exam TT
  mini-timeline, buttons: "Open PDF" (Docs viewer), "Save to Docs",
  "Open on ERP" fallback.
- Never fabricate a hall ticket: native summary mirrors printed fields only.

## Mock-data needs (until ERP parsers land)

One shared demo dataset behind the existing demo account (`AppStore`
demo flag; ERP webview already hidden via `notInDemo`). Mock data must be
obviously fictional (invented name/PRN), internally consistent across
screens (same subjects everywhere), and cover edge states — screens are
reviewed against it, so it is a spec, not filler.

| Screen | Mock needs |
|---|---|
| Timetable | 5–6 subjects Mon–Sat, Slot+CCode only (no faculty/room), 1 lab block, 1 free gap, 1 unmatched CCode |
| Attendance | Safe/edge/below/0-0 subjects; date-wise PRESENT/ABSENT/OD rows incl. OD days; one "attend next 4" subject |
| Subjects | Course Registered set with credits/flags, slip document; joins match timetable/marks |
| Marks | Internal-marks components (Type/Obtained/Max) varied per subject, one absent component, one unseen component type |
| Results | Empty state (recon truth) + one posted-semester variant with generic printed rows; no SGPA maths |
| Exams | Exam TT rows incl. one Backlog flag, REGISTERED status, admit card with seat no., reval/backlog status rows |
| Calendar/Holidays | Holiday List across 2 months, next-holiday hero, exam + placement dates |
| Fees + Hostel Fees | Paid/partial/due/overdue states, instalments + fine row, receipts; hostel balance separate |
| Notices | 8–10 notices across categories, 3 unread, 2 with PDF attachments, one long body, dates spanning today → last month |
| OD/Placement/Assignments/Mentor/Grievance/Feedback | OD records (approved+pending), 3 placement drives, assignments count, mentor fields, grievance history, feedback pending state |
| Profile | Complete Detail tab field sets incl. Disciplinary (empty + one entry variant) |
| Inbox | One change per kept kind incl. urgent attendance drop and fee due; unread + seen mix |
| Docs | Notice attachment, admit card, registration slip, imported file |
| Login/onboarding | Demo entry path only; no fake OTP flow |
| Widgets | Today's classes + attendance % from same mock (widget workstream) |

Rules: mock lives behind the demo flag only, never mixed into a real
account's cache; every screen must also render its true empty state (mock
off, no cache) — `EmptyView` copy reviewed per screen; numbers in mock
must satisfy the app-side 75% maths and component-sum maths exactly, since
calculator and weight-bar bugs hide in inconsistent fixtures.

## Sequencing

1. **Registry surgery** (one change): remove outing/biometric/mess/wrapped
   tiles + `MessOrExams`, relabel coursepage→Subjects, grades→Results, add
   the 10 new features (fees, notices, od, placement, holidays,
   assignments, mentor, grievance, feedback, hostel-fees) pointing at
   `ComingSoon`/mock screens, More groups as above. No PYQ/library/mess/
   transport tile. App still builds and demos end-to-end.
2. **Mock dataset** wired to demo account (table above); screens reviewed
   in Expressive (theme packs post-v1).
3. **Read-all screens** in dependency order: dashboard strip,
   timetable/attendance, subjects/marks/results-empty, exams/admit,
   fees/hostel-fees/notices, od-records/placement/holidays/assignments/
   mentor/grievance-history/feedback-status, profile/login/account/settings
   sweep. Each lands fixture-first (scrubbed, PLAN §5), parser-second.
4. **v1.1 writes** per feature after form recon: OD apply → grievance →
   feedback → registrations, each two-step confirm + read-back (PLAN §4d).
   Payment stays WebView/HDFC forever.
5. **Coordinated rename pass** with core/Rust: `vtop`→`erp`, identifier
   label once sourced, drop `vitian_*`/`outing`/`mess` ids, inbox kinds
   finalised (add OD, PLACEMENT, GRIEVANCE; drop OUTING/FILES).
6. Results re-recon when ERP first posts Result/Marks; wrapped revival
   decision after first real semester of data.

## Open questions (post-recon remainder)

- *Login mechanics: captcha? session lifetime? concurrent-session? lockout?
- *Identifier label: PRN, roll number, or both (as printed in Student Info)?
- *75% threshold + condonation/detention wording from rulebook.
- *IA/MSE/ESE scheme; grade scale/SGPA formula (Result/Marks empty).
- Assignments detail page beyond dashboard count?
- Feedback form fields/scales; OD/grievance/registration form fields +
  deadlines + edit/cancel semantics (v1.1 form recon).
- Notice categories/pagination as printed; placement detail beyond widget.

## Changed in this audit

- `docs/SCREENS.md` (this file).
- `shell/src/mitaoemate/App.kt`: notice/paused sheet "open ERP" link pointed
  at `https://vtop.vitap.ac.in`; now `https://mitaoe.mastersofterp.in`
  (host from README). Variable names (`openVtop`, `onOpenVtop`) untouched —
  they rename in the coordinated pass.

- Loop 2 (ERP recon, 21 Dec 2026): this file mapped to the real MasterSoft
  menu/dashboard/Complete-Detail tabs. Recount: copied modules keep 1 ·
  adapt 13 · drop 3, new screens 10, planned surfaces 24 + admit-card
  detail. Added OD, Placement, Holidays, Assignments, Mentor, Grievance,
  Feedback, Hostel Fees; PYQ screen cut (no ERP source); library/mess/
  transport dropped permanently; timetable code-only (no faculty/room);
  attendance OD column + date popup, app-side 75%; internal-marks component
  popup; writes read-first/write-later two-step, payment WebView/HDFC only.
