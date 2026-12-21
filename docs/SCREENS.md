# MITAOE Mate — shell & screens map

> **Superseded on copy scope (21 Dec 2026 clarification): inspiration, not patched
> copy.** Design/themes reuse is approved (MIT, credit retained); logic, data layer
> and screens are written clean for MITAOE. Any "copy / adapt / prune the copied
> tree" wording below is historical — [PLAN.md](PLAN.md) and
> [ARCHITECTURE.md](ARCHITECTURE.md) win where they conflict. ERP login is
> hard-disabled (demo-only) until the clean erp-client lands; fees are read-only
> with no payment surface; the app is phone-only with no server.
>

Audit of the copied Vitap Mate shell + feature screens, mapped to the
**recon-verified MasterSoft ERP** (21 Dec 2026; no credentials/login/real
data in this doc). Real menu — Academic: Online Payment + Online Payment
Hostel (**payment pages — OUT OF SCOPE, not parsed, not navigated to**;
see scope below), Student Complete Detail, Student Information, Course Registration,
Feedback, OD Apply · Examination: Revaluation, Backlog Reg, Re-Medial Reg,
EXAM REGISTRATION, Admit Card · Administration: Grievance. Dashboard
widgets: Institute Details, Attendance overall %, Assignments count,
Announcement, Notifications, Today's TT (Slot, CCode), Class TT Mon–Sat,
Attendance/subject, Exam TT (Date, Slot, CCode, Course, Sem, Reg/Backlog),
Placement Scheduled (Company, Date, Salary, Eligibility, Degree & Branch),
Holiday List, Notice/News + attachment. Complete Detail tabs: Student Info,
Personal, Address, Qualification, Fees, Course Registered, Attendance,
Disciplinary, Result, Revaluation, Marks, Internal Marks, Mentor-Mentee.
**No library/mess/transport in the ERP — dropped permanently as ERP
features.** Public-web surfaces are separate (second-pass public web
check, 21 Dec 2026; PLAN §3b/§4b): mess menu (currency-checked),
PMPML transport info, alumni jobs, clubs, contacts, PYQ/notes links —
post-v1 package Q; library OPAC is IP-only HTTP and is **not embedded**.
Scope
(Kunal): all ERP data into the app — except payment. Writes read-first,
write-later with two-step confirm. **No payment in app (21 Dec 2026,
like Vitap Mate): no Online Payment flows, no HDFC gateway, no pay
button, no payment WebView; fees are read-only display + due-date
reminders only** (PLAN §4d). Fields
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

Decision counts, recounted after recon + web second pass: over the 17
copied feature modules **keep 1 · adapt 13 · drop 3** (timetable moved
keep→adapt: code-only ERP shape; developer is the sole keep). Plus **10 new
ERP screens** (Fees, Notices, OD, Placement, Holidays, Assignments, Mentor,
Grievance, Feedback, Hostel Fees), the Admit Card detail inside Exams, and
**6 new public-feed screens, post-v1** (Contacts, Alumni Jobs, Mess Menu,
Clubs, Study Links, Transport — PLAN §4b/package Q). Planned feature
surfaces: 17 − 3 dropped + 10 ERP-new + 6 public-new = **30**
(+ admit-card detail); v1 ships the 24 ERP surfaces. PYQs return as
deep-links inside Study Links (GitHub org `mitaoe` pyqs, 5,795 papers,
**verified** second pass) — permission/credit, no bundling (PLAN P3).
"Adapt" = layout/flow survives, fields/terms/sub-flows change to the real
ERP. "Drop" = remove; library/mess/transport/outing/biometric are permanent
**as ERP features** (no ERP module; public mess/transport are new screens
#30/#33, library OPAC link-out-at-most), wrapped is defer.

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
  `Features.kt:tabChoices`): upstream's mess feature is dropped and the
  public mess menu (#30, currency-checked PDF) is its own post-v1 tile,
  not a tab alternate. Exams becomes a normal pinnable feature. This also
  removes the per-minute `nowTab` refresh loop in `Shell.kt`.
- Pinnable (`tabChoices` = non-full-screen features + More/Settings):
  timetable, attendance, subjects, assignments, exams, marks, results, od,
  calendar, holidays, notices, fees, hostel-fees, placement, mentor,
  grievance, feedback, docs, profile; post-v1 also contacts, alumni-jobs,
  mess-menu, clubs, study-links, transport. ERP webview stays
  `fullScreen = true` (never a tab), as today.
- Suggested (not forced) exam-season pin set to surface in onboarding copy:
  Timetable / Exams / More. Do not auto-change a user's saved tabs.

### More hub groups (proposed `featureGroups`)

Today: Classes (timetable, attendance, coursepage) · Exams and results
(exams, marks, grades) · Campus (calendar, outing, biometric, mess) ·
Tools (docs, profile, vtop). Proposed (24 ERP surfaces v1 + 6 public
post-v1 = 30, recon- + second-pass-mapped):

| Group | Tiles (3-col grid) | ERP source |
|---|---|---|
| Classes | Timetable · Attendance · Subjects · Assignments | Class/Today's TT, Attendance tab, Course Registered, dashboard count |
| Exams and results | Exams · Marks · Results · OD | Exam TT/Reg/Admit, Internal Marks, Result/Marks tabs, OD Apply |
| Campus | Notices · Fees · Hostel Fees · Placement · Holidays · Calendar | Notice/News, Fees Details tab (read-only; Online Payment pages OUT OF SCOPE), hostel read source to verify (PLAN E8), Placement Scheduled, Holiday List |
| Support | Mentor · Grievance · Feedback · Profile | Mentor-Mentee tab, Administration, Academic, Complete Detail |
| Campus life (public, post-v1) | Clubs · Mess Menu · Transport · Alumni Jobs · Contacts · Study Links | Public web feeds (PLAN §4b P2/P3/P7–P10); source + date on each screen |
| Tools | Docs · ERP | Attachments/slips/admit card, WebView escape hatch |

More keeps, in order: (1) dashboard strip — Institute Details line,
attendance overall %, assignments count, latest Announcement/Notification
(E2; hero card pattern), (2) changes banner when unseen > 0 (post-v1 inbox),
(3) the tile groups with pin badges (five in v1; Campus life joins
post-v1), (4) "App" `ListGroup`: Refresh all, Settings, About/updates.
Drop Wrapped card + Connected apps row. Pinnable tabs add: od, placement,
fees, hostel-fees, notices, assignments (+ public six post-v1). No library
tile (OPAC not embedded, PLAN P11); mess/transport tiles are the public
#30/#33 only, never ERP tiles.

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
| 7 | calendar | `calendar` / Calendar | **Adapt** | Holiday List + Exam TT (ERP); public calendar events + MSE timetable parser post-v1, source+date, never hard-coded dates |
| 8 | outing | `outing` / Outing | **Drop (permanent)** | Real flow is OD Apply — new screen #20, fresh code |
| 9 | biometric | `biometric` / Biometric | **Drop (permanent)** | No punch feed in ERP |
| 10 | docs | `docs` / Docs (+ `mess`) | **Adapt** (upstream mess: drop permanent) | Notice attachments, admit card, registration slip; public mess menu is new #30, not this module |
| 11 | profile | `profile` / Profile | **Adapt** | Complete Detail tabs incl. Disciplinary; identifier UNVERIFIED |
| 12 | vtop | `vtop` / ERP | **Adapt** | WebView escape hatch, **non-payment only** — never navigates to Online Payment pages (PLAN §4d) |
| 13 | wrapped | `wrapped` / Wrapped | **Drop** (defer) | Revisit after a real semester of data |
| 14 | account | — (route `account`) | **Adapt** | Credential management stays; server/connected-apps go |
| 15 | login | — (signed-out flow) | **Adapt** | Session-encrypted paths/page-spec nav; captcha/session UNVERIFIED |
| 16 | settings | — (route `settings`) | **Adapt** | Appearance/tabs/sync stay; VIT-only rows go |
| 17 | developer | — (hidden routes) | **Keep** | Internal tooling; no payment surface exists to inspect/log (PLAN §4d) |
| 18 | — new | `fees` / Fees | **New** | Fees Details tab, read-only display + due-date reminders; **no pay button** (Online Payment page OUT OF SCOPE) |
| 19 | — new | `notices` / Notices | **New** | Notice/News + attachment, Announcement, Notifications |
| 20 | — new | `od` / OD | **New** | OD records read v1; apply write-later two-step |
| 21 | — new | `placement` / Placement | **New** | Placement Scheduled widget fields as printed |
| 22 | — new | `holidays` / Holidays | **New** | Holiday List widget (+ Calendar feed) |
| 23 | — new | `assignments` / Assignments | **New (count)** | Dashboard count verified; detail UNVERIFIED |
| 24 | — new | `mentor` / Mentor | **New** | Mentor-Mentee tab, read as printed |
| 25 | — new | `grievance` / Grievance | **New** | History read v1; submit write-later two-step |
| 26 | — new | `feedback` / Feedback | **New** | Menu verified, form UNVERIFIED; submit write-later |
| 27 | — new | `hostel-fees` / Hostel Fees | **New (source to verify)** | Separate balance from academic fees, read-only display only, **no pay button**; Online Payment Hostel page OUT OF SCOPE — ships only if a non-payment read page prints hostel figures (PLAN E8); hostel reference 4 blocks/386 seats (verified) |
| 28 | — new, public post-v1 | `contacts` / Contacts | **New** | Published contacts only (no faculty directory); Moodle link; no guessed YourDost URL; OPAC link-out-at-most with warning |
| 29 | — new, public post-v1 | `alumni-jobs` / Alumni Jobs | **New** | `alumni` subdomain public jobs feed, salary bands as printed |
| 30 | — new, public post-v1 | `mess-menu` / Mess Menu | **New** | Public menu PDF, currency-checked + stale-menu guard (found PDF dated 2024-25) |
| 31 | — new, public post-v1 | `clubs` / Clubs | **New** | 22 club cards; Equilibrium tech fest; no Ranangan build; TEDx dormant since 2023 |
| 32 | — new, public post-v1 | `study-links` / Study Links | **New** | GitHub org `mitaoe` pyqs (5,795) / notes / cp-reminders deep-links, permission+credit |
| 33 | — new, public post-v1 | `transport` / Transport | **New** | PMPML only, routes 119/200/327/344/360/361/B2; static info, no live timings |

Recount: copied modules **keep 1 · adapt 13 · drop 3**; **new 10 ERP +
6 public post-v1**; planned surfaces **30** (24 v1) + admit-card detail.
No library screen (OPAC not embedded); PYQ/mess/transport exist only as
public screens #32/#30/#33 with their guards.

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
until exam-kind naming is sourced. Public MSE dates (post-v1) come only
from the published-timetable parser with source + publication date —
**never hard-coded**: calendar said MSE 21–28 Sep, actual timetable
5–9 Oct (**verified** conflict, second pass 21 Dec 2026). No public
exam-form/results portal exists (**verified**) — forms/results stay ERP.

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
holiday" hero from Holiday List. Post-v1 it also renders public academic-
calendar events (PLAN P4, labelled provisional windows) and parsed MSE
timetables (P5, source + date; timetable supersedes calendar on conflict
— 21–28 Sep vs 5–9 Oct, **verified**). No bundled/hard-coded exam dates,
no invented IA/MSE/ESE windows.

**outing — drop permanently.** Recon found the real flow: **OD Apply**
(Academic menu) → new OD screen (#20), built fresh. Outing code/tile/route/
inbox kind removed, not repurposed.

**biometric — drop permanently.** No punch feed in the ERP menu.
(Unrelated to phone biometric unlock.)

**docs — adapt; upstream mess drop permanent.** Document vault: import,
search, PDF viewer, share/save — home for notice attachments, admit card,
course-registration slip. No mess module exists in ERP; `messFeature`/
`MessScreen`/`MessImport`/`MessOrExams` all removed. The public mess menu
is the separate post-v1 screen #30 (currency-checked PDF), not a revival
of this module.

**profile — adapt (Complete Detail).** Hero (avatar cookie, name, id pill)
+ connected blocks mirroring the tabs: Student Info, Personal, Address,
Qualification, Disciplinary — copy/reveal rows, fields exactly as printed,
missing fields omitted. Fees/Course Registered/Attendance/Result/Marks/
Internal Marks/Mentor-Mentee tabs live on their own screens, cross-linked.
Student Information menu item is the same source family. Identifier label
(PRN vs roll) UNVERIFIED — show ERP's printed label. Branch lists/pickers
include Electronics & Computer (2026 intake 120, **verified** second
pass). No public faculty directory or class timetable exists
(**verified**) — profile/timetable data is ERP-only. Mentor is its own
screen (#24), not a profile tab; no mentor messaging assumed.

**vtop — adapt to ERP.** Full-screen webview, session-shared, page-spec
navigation (session-encrypted paths resolved in-session, never stored).
Escape hatch for anything unparsed **except payment**: it is not a
payment surface, no screen deep-links it to the Online Payment /
Online Payment Hostel pages, and there is no pay button anywhere to
route here (Kunal, 21 Dec 2026, like Vitap Mate; PLAN §4d). Whether it
must actively block manual navigation to the payment pages is an open
question (below); the app itself never navigates there. Rename id
`vtop` → `erp` in the coordinated pass; hidden in demo (`notInDemo`).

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
| Mess / library / transport | docs mess, `MessOrExams` | **Drop permanent as ERP features — no ERP module.** Public: Mess Menu #30 (currency-checked), Transport #33 (PMPML); library OPAC not embedded (IP-only HTTP) |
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

Purpose: what is due, what is paid — **read-only display + due-date
reminders only**. No pay button, no "pay on ERP" link, no payment
WebView (Kunal, 21 Dec 2026, like Vitap Mate; PLAN §4d). Source is the
Fees Details tab; the Online Payment page is OUT OF SCOPE — not
parsed, not navigated to.

- **Hero card**: cookie badge + "₹X due" headline (or "All paid" success
  tone), subline "Academic year · Semester N", `StatusChip` for state
  (Due / Overdue / Paid / Partially paid), due-date line when unpaid.
- **Connected blocks**: "This year" group — one row per fee head
  (heads/fields exactly as ERP prints them — recon-verified field set)
  with amount, paid/due chip; instalments group (only if the tab
  prints them) — due date, fine and payable/balance as printed; "Paid history" group only if the
  read-only Fees Details page itself prints receipt rows (date, amount,
  mode, receipt no.) — never fetched from the payment page;
  "Previous years" collapsed group if ERP exposes history.
- **Actions**: due-date reminder opt-in (local notification before an
  instalment due date, from printed dates only) and Refresh. **No pay
  button and no pay/portal link** — a generic-portal-link variant is an
  open question for Kunal (below), not built by default. Long-press
  avatar PDF summary if printable.
- **States**: nothing due → success hero + paid history (if printed); overdue → danger
  tone hero + inbox FEES change; empty (no fee data yet) → `EmptyView`
  "No fee details yet" with Refresh action.
- **Detail route**: receipt (`detail/fees/<receiptId>`) only if the
  read page prints receipts, reusing Docs PDF viewer; save-to-Docs action.
- **Recon-verified**: exact fee fields exist on the Fees Details tab —
  render total/paid/balance/due as printed, labels from ERP;
  instalments/fine render only if that tab prints them (source to
  confirm, PLAN §5 item 9 — they were seen in the Online Payment area,
  which is out of scope). The Online Payment page also exists in the
  ERP but is OUT OF SCOPE (not parsed, not navigated to). Hostel fees
  are the separate screen below.
- **Fee calculator (post-v1, PLAN P6)**: reference FY 2026-27 fee
  **₹2,12,737** (**verified**, second pass 21 Dec 2026) with year + source
  shown; output labelled estimate, ERP balance always wins. MahaDBT 2.0
  scholarships (**verified**) as link-out row. No public fee portal exists
  (**verified**), and no payment surface is built anywhere (PLAN §4d) —
  the calculator is an estimate display, never a checkout.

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
- **Public statistics (post-v1, PLAN P12)**: any college placement figure
  shown beside drives carries **year + source** — public numbers conflict
  by year (**verified**, second pass); no merged headline %. No public
  placement portal exists (**verified**) — drives are ERP-only.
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

Purpose: hostel fees — **separate balance from academic Fees**, never
merged into one total. **Read-only display + due-date reminders only;
no pay button, no payment flow** (PLAN §4d). The Online Payment Hostel
page exists in the ERP but is OUT OF SCOPE — not parsed, not navigated
to.

- **Source to verify first (PLAN E8):** this screen ships with real
  figures only if a non-payment read page (e.g. the Fees Details tab)
  prints hostel total/paid/balance/due. Until verified it is an honest
  empty state ("Hostel fee details aren't available in the app yet") —
  never fed by navigating to the payment page, never mock figures
  presented as real.
- Same skeleton as Fees once sourced: hero (due/paid as printed),
  printed fee fields, instalments/fine if printed, paid
  history/receipts only if printed on that read page, due-date
  reminder opt-in. No pay/portal link (open question, below).
- Reference row (post-v1): hostel 4 blocks / 386 seats (**verified**,
  second pass) with source + date; allotment/fees stay ERP.
- No mess/transport rows — those ERP modules don't exist (public screens
  #30/#33 instead).

### Public-feed screens (post-v1, PLAN §4b/package Q)

All six: source + fetch/publication date on screen, cache-first with
stale labelling, link-outs open the real site (no credential collection).
Findings: second-pass public web check, 21 Dec 2026.

**Contacts (`contacts`, Campus life).** Published contacts only — no
public faculty directory exists (**verified**), so no invented directory
or cabin data. Rows: college/department published contacts, Moodle
link-out (`moodle` is one of only 2 subdomains, **verified**), MahaDBT 2.0
scholarships link. **YourDost: no MITAOE URL found (verified) — omit; never
link a guessed URL.** Library OPAC (IP-only HTTP, **verified**): omit, or
link-out at most behind an insecure-connection warning — never embed
until proper HTTPS (PLAN P11).

**Alumni Jobs (`alumni-jobs`, Campus life).** Public jobs feed from the
`alumni` subdomain (**verified**): role/company/salary band exactly as
printed, source + date per listing, tap opens the alumni site. Empty →
`EmptyView`. No applying in-app.

**Mess Menu (`mess-menu`, Campus life).** Public menu PDF with
**stale-menu guard**: the found PDF is dated **2024-25** (**verified**) —
check currency before shipping; screen shows the menu's academic year
prominently, and a non-current menu is labelled stale or hidden, never
presented as today's menu (**inferred** policy). Current menu → day rows
as printed + PDF in Docs viewer.

**Clubs (`clubs`, Campus life).** **22 club cards** (**verified**) as
connected rows/cards with published links; Equilibrium (**verified** tech
fest) as fest card. Ranangan has no official page (**verified**) — no
Ranangan card/build (**inferred**). TEDx dormant since 2023
(**verified**) — labelled dormant or omitted, never listed as active.

**Study Links (`study-links`, Campus life).** Deep-links only, with
permission + credit shown: GitHub org `mitaoe` pyqs (**5,795 papers**,
**verified**), notes site, cp-reminders (active, **verified**). No
bundling/mirroring/scraping of papers or notes; tap opens the source.

**Transport (`transport`, Campus life).** Static PMPML info only:
routes **119/200/327/344/360/361/B2** (**verified**), source + date,
"verify before travel" note. PMPML only; no college transport portal
(**verified**) — no live timings, no booking.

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
| Fees + Hostel Fees | Paid/partial/due/overdue states, instalments + fine row, due-date reminder state; hostel balance separate + hostel source-unverified empty state; **no pay button in any mock** |
| Notices | 8–10 notices across categories, 3 unread, 2 with PDF attachments, one long body, dates spanning today → last month |
| OD/Placement/Assignments/Mentor/Grievance/Feedback | OD records (approved+pending), 3 placement drives, assignments count, mentor fields, grievance history, feedback pending state |
| Profile | Complete Detail tab field sets incl. Disciplinary (empty + one entry variant) |
| Inbox | One change per kept kind incl. urgent attendance drop and fee due; unread + seen mix |
| Docs | Notice attachment, admit card, registration slip, imported file |
| Login/onboarding | Demo entry path only; no fake OTP flow |
| Widgets | Today's classes + attendance % from same mock (widget workstream) |
| Public feeds (post-v1) | Calendar window vs MSE timetable conflict pair; fee calculator at ₹2,12,737 FY 2026-27; 22 club cards + Equilibrium + dormant TEDx; alumni jobs with salary bands; mess menu current-year + stale 2024-25 variants; PMPML route list; contacts without faculty directory/YourDost |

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
   transport tile in v1 (public tiles arrive step 7). App still builds
   and demos end-to-end.
2. **Mock dataset** wired to demo account (table above); screens reviewed
   in Expressive (theme packs post-v1).
3. **Read-all screens** in dependency order: dashboard strip,
   timetable/attendance, subjects/marks/results-empty, exams/admit,
   fees/hostel-fees/notices, od-records/placement/holidays/assignments/
   mentor/grievance-history/feedback-status, profile/login/account/settings
   sweep. Each lands fixture-first (scrubbed, PLAN §5), parser-second.
4. **v1.1 writes** per feature after form recon: OD apply → grievance →
   feedback → registrations, each two-step confirm + read-back (PLAN §4d).
   Payment is not a phase: no payment in app, ever, unless Kunal
   explicitly reverses the 21 Dec 2026 decision.
5. **Coordinated rename pass** with core/Rust: `vtop`→`erp`, identifier
   label once sourced, drop `vitian_*`/`outing`/`mess` ids, inbox kinds
   finalised (add OD, PLACEMENT, GRIEVANCE; drop OUTING/FILES).
6. Results re-recon when ERP first posts Result/Marks; wrapped revival
   decision after first real semester of data.
7. **Public feeds (package Q, post-v1)**: registry adds the Campus life
   group (#28–33) + calendar P4/P5 and fees P6 expansions, each feed
   currency/permission-checked at build time (mess-menu year, PYQ/notes
   permission+credit, fee figure year). OPAC embedding, Ranangan and
   YourDost stay out unless a proper source appears.

## Open questions (post-recon remainder)

- *Login mechanics: captcha? session lifetime? concurrent-session? lockout?
- *Identifier label: PRN, roll number, or both (as printed in Student Info)?
- *75% threshold + condonation/detention wording from rulebook.
- *IA/MSE/ESE scheme; grade scale/SGPA formula (Result/Marks empty).
- Assignments detail page beyond dashboard count?
- Feedback form fields/scales; OD/grievance/registration form fields +
  deadlines + edit/cancel semantics (v1.1 form recon).
- Notice categories/pagination as printed; placement detail beyond widget.
- Public feeds (second pass): current-year mess-menu PDF? PYQ/notes
  permission confirmed? OPAC HTTPS available? Published YourDost URL?
  Each answered from the live source at package-Q build time, not assumed.
- **No-payment follow-ups (Kunal, 21 Dec 2026; PLAN §4d):** (1) does any
  non-payment read page print hostel fee figures (E8 source)? (2) may
  the fees screen carry even a generic "open ERP portal" link — not a
  pay link — or nothing at all? Default built: nothing. (3) must the
  generic Open ERP WebView actively block manual navigation to the
  Online Payment pages, or is "app never navigates there" enough?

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
  popup; writes read-first/write-later two-step (the payment handoff
  recorded here was superseded the same day — see no-payment entry below).
- Loop 4 (web second pass, 21 Dec 2026): public-feed screens #28–33
  (Contacts, Alumni Jobs, Mess Menu, Clubs, Study Links, Transport)
  added post-v1 (PLAN §4b/package Q); surfaces 24 v1 / 30 planned.
  Corrections: mess/transport tiles exist only as public screens with
  guards (mess currency-checked — found PDF 2024-25; transport PMPML
  119/200/327/344/360/361/B2), library OPAC not embedded (IP-only HTTP,
  link-out-at-most with warning); PYQs return as Study Links deep-links
  (GitHub org `mitaoe`, 5,795 papers, permission/credit) superseding
  "cut"; clubs = 22 cards + Equilibrium, no Ranangan build (no official
  page), TEDx dormant since 2023; fee calculator reference FY 2026-27
  ₹2,12,737 + MahaDBT 2.0; calendar/MSE never hard-coded (21–28 Sep vs
  5–9 Oct conflict, source+date, timetable wins); placement stats cite
  year+source; contacts = published only (no faculty directory), Moodle
  link, no guessed YourDost URL; hostel reference 4 blocks/386 seats;
  Electronics & Computer branch (2026 intake 120) in branch lists.
- No-payment decision (Kunal, 21 Dec 2026): **no payment in app (like
  Vitap Mate); fees read-only only.** Fees/Hostel Fees screens are
  display + due-date reminders with no pay button and no pay/portal
  link; the ERP WebView is a non-payment escape hatch; Online Payment /
  Online Payment Hostel pages are OUT OF SCOPE (not parsed, not
  navigated to). Hostel Fees (#27) is source-to-verify (PLAN E8) until
  a non-payment read page is shown to print hostel figures. Generic
  portal link + WebView manual-navigation blocking flagged as open
  questions above, not built.
