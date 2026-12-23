# MITAOE Mate — shell & screens map

> **Superseded on copy scope (21 Dec 2026 clarification): inspiration, not patched
> copy.** Design/themes reuse is approved (MIT, credit in README; LICENSE holder pending verification); logic, data layer
> and screens are written clean for MITAOE. Any "copy / adapt / prune the copied
> tree" wording below is historical — [PLAN.md](PLAN.md) and
> [ARCHITECTURE.md](ARCHITECTURE.md) win where they conflict. **Current truth (23 Dec 2026):** `REAL_ERP_LOGIN_ENABLED = true` with **manual captcha only**; real ERP wiring is done (fetch / sweep / term discovery / owner stamp); demo stays separate and labelled; **payment never, fees read-only**; auto-captcha is enabled but uncalibrated (`AUTO_CAPTCHA_ENABLED=true`, `AUTO_CAPTCHA_CALIBRATED=false`), so it never auto-fills or auto-submits; branch `wiring-real-erp` push is pending. Earlier demo-only / hard-disabled status lines below are dated history, not current truth.
> **11 pages implemented (23 Dec 2026):** 8 new features created and registered
> (Dashboard first tile in Classes; Exam registration in Exams and results; Registered
> courses in Classes; Placement in Campus; Mentor, Grievance, Feedback and
> Student detail in Support) and Admit card / Assignments / OD bridge-wired.
> Real-account data comes via the bridge watch; demo data is a separate,
> labelled bundle shown only on the demo account. Read-only boundaries:
> Feedback, Grievance and OD have **no submit**, Placement has **no apply**,
> Student detail has **no share**. Converters, cached/fetch accessors
> and watch rows for all 11 pages are done (post-wiring, 23 Dec 2026);
> demo seeding covers the bundle's 26 keys and demo-vs-real is judged
> by the predicate-guarded multi-identity rule (any real identity
> wins). **No push / CI-green / APK is claimed for this state**, and
> **live ERP proof is pending a manual-captcha sitting** —
> "implemented/registered" below must not be read as compile- or live-proven.
> The app is phone-only with no server. Screen rows below that say
> demo-only/hard-disabled are the 21 Dec audit state unless updated.
>

Audit of the copied Vitap Mate shell + feature screens, mapped to the
**recon-verified MasterSoft ERP** (21 Dec 2026; no credentials/login/real
data in this doc). Real menu (labels verbatim — discovery matches these
strings, so abbreviations here would resolve to nothing) — Academic:
Online Payment + Online Payment Hostel (**payment pages — OUT OF SCOPE,
not parsed, not navigated to**; see scope below), Student Complete
Detail, Student Information, Course Registration, Student Feedback
Form, OD Apply · Examination: Revaluation Form, Backlog Registration,
Re-Medial Registration, EXAM REGISTRATION, Admit Card ·
Administration: Grievance Redressal. Dashboard
widgets: Institute Details, Attendance overall %, Assignments count,
Announcement, Notifications, Today's TT (Slot, CCode), Class TT Mon–Sat,
Attendance/subject, Exam TT (Date, Slot, CCode, Course, Sem, Reg/Backlog),
Placement Scheduled (Company, Date, Salary, Eligibility, Degree & Branch),
Holiday List, Notice/News + attachment. Complete Detail tabs (verbatim):
Student Info, Personal, Address, Qualification, Fees Details, Course
Registered, Attendance Details, Disciplinary, Result Details,
Revaluation Details, Marks Details, Internal Marks, Mentor-Mentee.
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
| `shell/src/mitaoemate/` | 19 Kotlin files, ~4.6k lines (round-4 recount; parallel work lands hourly) | Registries, nav, More hub, inbox, onboarding, updates |
| `features/` | 19 modules (17 copied at audit; outing/biometric dropped, fees/notices/od/admitcard added), ~254 Kotlin files incl. tests (189 in `src`) at round-4 recount | See decision table |
| Registered `Feature`s | 15 | `shell/.../Features.kt`: 13 in More groups (incl. `admit-card` as its own tile) + `wrapped` and `erp`/ERP (both full-screen, in no group; `erp` unavailable to the demo account, available to a real signed-in account) |
| Non-registry modules | 4 | `account`, `developer`, `login`, `settings` (reached via shell routes, not More tiles) |
| Theme packs | 8 registered in `Themes.kt` | Expressive + 6 copied packs (liquidglass, retropixel, holiday, notebook, nothing, cyberpunk) + BuiltInExtras |

Decision counts below are the audit-time counts (outing/biometric have since been dropped and fees/notices/od/admitcard built, so the tree now has 19 feature modules): over the 17
copied feature modules **keep 1 · adapt 13 · drop 3** (timetable moved
keep→adapt: code-only ERP shape; developer is the sole keep). Plus **10 new
ERP screens** (Fees, Notices, OD, Placement, Holidays, Assignments, Mentor,
Grievance, Feedback, Hostel Fees), the Admit Card detail inside Exams, and
**6 new public-feed screens, post-v1** (Contacts, Alumni Jobs, Mess Menu,
Clubs, Study Links, Transport — PLAN §4b/package Q). Planned feature
surfaces at audit time: 17 − 3 dropped + 10 ERP-new + 6 public-new =
**30** (+ admit-card detail); v1 ships 24 ERP surfaces. **Target
correction (PLAN §2b / ARCHITECTURE §8.2 win): `account` is Drop, not
Adapt** — backup/connected-apps/handover are server features, saved-login
editing and sign-out live in Settings — so the target counts are
keep 1 · adapt 12 · drop 4, planned surfaces 17 − 4 + 10 + 6 = **29**,
v1 **23** ERP surfaces. The audit-time figures above are historical. PYQs return as
deep-links inside Study Links (GitHub org `mitaoe` pyqs, 5,795 papers,
**verified** second pass) — permission/credit, no bundling (PLAN P3).
"Adapt" = layout/flow survives, fields/terms/sub-flows change to the real
ERP. "Drop" = remove; library/mess/transport/outing/biometric are permanent
**as ERP features** (no ERP module; public mess/transport are new screens
#30/#33, library OPAC link-out-at-most), wrapped is defer.

## Implemented 23 Dec 2026 — 11 pages (current truth)

8 new features were created and registered in `shell/.../Features.kt`, and
the 3 existing Admit card / Assignments / OD features were bridge-wired.
For every page below: a real signed-in account reads its record via the
**bridge watch**; the demo account alone sees the separate demo bundle,
labelled on screen as demo data (never mixed into a real account's cache).
Converters (`*_record` in `rust/mmate-core/src/erp_bridge.rs`),
cached/fetch accessors and watch rows (`rust/mmate-core/src/sync/watch.rs`)
for all 11 pages are done post-wiring (23 Dec 2026), and demo seeding
covers the bundle's 26 keys into the demo namespace only.
Implemented/registered is not yet compile- or live-proven: **no push,
CI-green or APK is claimed for this state**, and **live ERP proof is
pending a manual-captcha sitting** with a real account. Local test snapshot (23 Dec 2026, pre-push tree; counts only, not a green claim): Kotlin 906/848/58 discovered @Test methods; mmate-core demo-filter 24, erp_recent 22; last recorded full mmate-core run 442 pass / 1 fail — failing test, run time and command not recorded, and no re-run is recorded after the 05:48 IST erp_recent.rs/demo.rs edits, so treat the 442/1 figure as stale until re-run. Manual captcha only; auto-captcha uncalibrated. No push, CI-green or APK claimed for this state.

| Page | Registered id / label | Group / route | Icon (Lucide) | State | Read-only boundary |
|---|---|---|---|---|---|
| Dashboard | `dashboard` / Dashboard | Classes (first tile, pinnable; demo + real) | `House` | New, created + registered | Widgets as printed; no payment surface |
| Exam registration | `exam-registration` / Exam registration | Exams and results | `SquareCheckBig` | New, created + registered | Registration status as printed; **no register/submit** |
| Registered courses | `course-registered` / Registered courses | Classes | `BookOpen` | New, created + registered | Registered courses as printed; **no register/submit** |
| Placement | `placement` / Placement | Campus | `Award` | New, created + registered | Drives as printed; **no apply** |
| Mentor | `mentor` / Mentor | Support | `User` | New, created + registered | Mentor-Mentee fields as printed |
| Grievance | `grievance` / Grievance | Support | `Flag` | New, created + registered | History as printed; **no submit** |
| Feedback | `feedback` / Feedback | Support | `MessageCircle` | New, created + registered | Feedback state as printed; **no submit** |
| Student detail | `student-detail` / Student detail | Support | `FileText` | New, created + registered | Complete Detail as printed; **no share** (no export/PDF action) |
| Admit card | `admit-card` / Admit card | Exams and results (own tile) | `IdCard` | Existing, **bridge wired** | Printed fields only; never a fabricated hall ticket |
| Assignments | `assignments` / Assignments | Classes | `ClipboardList` | Existing, **bridge wired** | This screen **never submits** |
| OD | `od` / OD | Exams and results | `CalendarCheck` | Existing, **bridge wired** | Records as printed; **no submit** (apply stays disabled) |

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
  segmented switches (view/kind switches in marks, exams, grades,
  profile, outing). **Not a semester picker:** MasterSoft has no
  global semester picker and marks/course/fees/dashboard have no
  picker at all (browser-proven 23 Dec 2026 12:44 IST, FIX H —
  [SEMESTER-SYSTEM-FIX-H-23DEC.md](SEMESTER-SYSTEM-FIX-H-23DEC.md));
  the Vitap Mate semester-picker model is retired for MITAOE.
  Screens use direct entry (current Sem III fixed text, session
  DECEMBER 2026); only attendance (dropdown III; I, II also offered)
  and results (radios I, II) mirror a per-page ERP control. A term is
  an optional printed label and **never a gate** (FIX E no-gate rule,
  SEMESTER-SYSTEM-FIX-H-23DEC.md §0): missing/partial/mismatched
  session/semester labels never block a screen, fetch or cache —
  current data files termless (`~current`) and renders as-is; no
  ChooseSemester step exists in MITAOE Mate.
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
- Pinnable today (`tabChoices` is derived from the More groups:
  non-full-screen grouped features + More/Settings): dashboard, timetable,
  attendance, assignments, course-registered, exams, admit-card,
  exam-registration, marks, grades, od, calendar, notices, fees, placement,
  docs, profile, write, mentor, grievance, feedback, student-detail, more,
  settings (23 Dec 2026 — dashboard, assignments, course-registered,
  exam-registration, placement, mentor, grievance, feedback and
  student-detail are registered in a group and therefore pinnable;
  Dashboard leads Classes, its More entry point, available to demo and
  real accounts alike). Holidays and
  hostel-fees and the post-v1 public six (contacts, alumni-jobs, mess-menu,
  clubs, study-links, transport) are still not registered. The ERP browser
  sits in Tools for a real signed-in account only (unavailable to demo,
  full-screen, never a tab); Wrapped likewise stays route-only.
- Suggested (not forced) exam-season pin set to surface in onboarding copy:
  Timetable / Exams / More. Do not auto-change a user's saved tabs.

### More hub groups (implemented `featureGroups`; proposal below is dated history)

Implemented today (`shell/.../Features.kt`, 23 Dec 2026):

| Group | Tiles (in registry order) |
|---|---|
| Classes | Dashboard (`dashboard`, `House`) · Timetable · Attendance · Assignments · Registered courses (`course-registered`, `BookOpen`) |
| Exams and results | Exams · Admit card · Exam registration (`exam-registration`, `SquareCheckBig`) · Marks · Grades · OD |
| Campus | Calendar · Notices · Fees · Placement (`placement`, `Award`) |
| Tools | Docs · Profile · Write · ERP (real signed-in account only; demo never sees the tile) |
| Support | Mentor (`User`) · Grievance (`Flag`) · Feedback (`MessageCircle`) · Student detail (`student-detail`, `FileText`) |

**23 grouped tiles** in all (Classes 5 + Exams and results 6 + Campus 4 +
Tools 4 + Support 4); the demo account sees 22 of them, the ERP tile being
real-account-only. Dashboard leads Classes and is pinnable like the other
grouped tiles; Wrapped alone is registered for its route only (More's
card) and sits in **no group**.
Theme packs now carry M3 Fixed colour roles and per-pack icon
overrides (post-wiring); themes/Wrapped in v1 remains Kunal's pending
decision. Differences from the 21 Dec proposal below, which is retained as dated
history and no longer describes the registry: Admit card remains its own
tile (the proposed fold into Exams was not built); Profile sits in Tools,
not Support, and Support's fourth tile is Student detail; Holidays and
Hostel Fees are not registered; there is no separate Subjects tile —
Registered courses is the Classes tile. Compile proof for this registry
state has no push/CI-green/APK claimed, and live ERP proof is pending
a manual-captcha sitting (see the implemented-pages table above).

Dated proposal (21 Dec 2026, superseded by the implemented groups above).
Actual at audit time (`Features.kt`): Classes (timetable, attendance, coursepage) ·
Exams and results (exams, admit-card, marks, grades, od) · Campus
(calendar, notices, fees) · Tools (docs, profile); Wrapped card + changes
banner above the groups, no App/Refresh/Settings/About list-group in More
(Settings is a tab choice/avatar route). Proposed (**20 More tiles in v1**
— Classes 4 + Exams and results 4 + Campus 6 + Support 4 + Tools 2 —
plus the 3 non-tile surfaces login/settings/developer = the 23
v1 ERP surfaces (account dropped, above); Campus life adds 6 public
tiles post-v1, 26 tiles / 29 surfaces in all; recon- + second-pass-mapped). Note the proposal
folds today's own `admit-card` tile into Exams (see Admit card below) —
that fold is a proposal to confirm, not yet built:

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
Drop Wrapped card + Connected apps row. Pinnable tabs add only the
not-yet-registered ones: placement, hostel-fees, assignments, holidays,
mentor, grievance, feedback (+ public six post-v1) — od, fees and
notices are already pinnable today (above). The ERP tile joins Tools
for a real signed-in account; for the demo account `erp` stays in
no group and unavailable, as `Features.kt` deliberately has it. No library
tile (OPAC not embedded, PLAN P11); mess/transport tiles are the public
#30/#33 only, never ERP tiles.

### Shell routes (`Shell.kt` Entry)

Actual today: `more`, `settings` (+ settings pages incl. insights, Tabs,
Theme Studio), `inbox`, `updates`, `account`,
`developer`/`inspector`/`activity`/`activity_history`/`sync_history`
(debuggable-gated dev), feature screens + details, `ComingSoon` fallback.
Already gone: `backup_backup`, `connected_apps`, `connection`. Rename later (ids are routes/settings keys/log src, so rename
in one deliberate pass with the Rust core, not piecemeal): `erp` → `erp`.

## Feature decisions

| # | Module | Registered id / label | Decision | Reason in one line |
|---|---|---|---|---|
| 1 | timetable | `timetable` / Timetable | **Adapt** | Today's TT (Slot, CCode) + Class TT Mon–Sat, **code-only, no faculty/room** |
| 2 | attendance | `attendance` / Attendance | **Adapt** | Subject table + date popup PRESENT/ABSENT/OD; app-side 75% (no ERP threshold) |
| 3 | coursepage | `coursepage` / Course page today (Subjects = planned relabel) | **Adapt** | Course Registered hub: credits/flags/slip + joins; no LMS files |
| 4 | exams | `exams` / Exams | **Adapt** | Exam TT fields, EXAM REGISTRATION status, Admit Card seat no., reval/backlog/re-medial |
| 5 | marks | `marks` / Marks | **Adapt** | Internal Marks component popup (Type, Obtained, Max), generic rendering |
| 6 | grades | `grades` / Grades today (Results = planned relabel) | **Adapt** | Result/Marks tabs **empty in recon**; SGPA UNVERIFIED, planner hidden |
| 7 | calendar | `calendar` / Calendar | **Adapt** | Holiday List + Exam TT (ERP); public calendar events + MSE timetable parser post-v1, source+date, never hard-coded dates |
| 8 | outing | `outing` / Outing | **Drop (permanent)** | Real flow is OD Apply — new screen #20, fresh code |
| 9 | biometric | `biometric` / Biometric | **Drop (permanent)** | No punch feed in ERP |
| 10 | docs | `docs` / Docs (+ `mess`) | **Adapt** (upstream mess: drop permanent) | Notice attachments, admit card, registration slip; public mess menu is new #30, not this module |
| 11 | profile | `profile` / Profile | **Adapt** | Complete Detail tabs incl. Disciplinary; identifier UNVERIFIED |
| 12 | erp | `erp` / ERP | **Adapt** | WebView escape hatch, **non-payment only** — never navigates to Online Payment pages (PLAN §4d) |
| 13 | wrapped | `wrapped` / Wrapped | **Drop** (defer) | Revisit after a real semester of data |
| 14 | account | — (route `account`) | **Drop (target)** | Today (23 Dec): real-ERP or labelled-demo identity explainer + sign-out, no credential fields (real login enabled on login screen, manual captcha); module removed in Phase 1, sign-out/saved-login editing in Settings (PLAN §2b, ARCHITECTURE §8.2) |
| 15 | login | — (signed-out flow) | **Done (real + demo)** | Today (23 Dec): real ERP login enabled, manual captcha only, demo entry separate/labelled + Open-ERP link; auto-captcha enabled but uncalibrated (`AUTO_CAPTCHA_CALIBRATED=false`), never auto-fills/submits |
| 16 | settings | — (route `settings`) | **Adapt** | Appearance/tabs/sync stay; VIT-only rows go |
| 17 | developer | — (hidden routes) | **Keep, debuggable-gated** | Compiled in, `DeveloperGate` blocks release; external opens refused |
| 18 | — new | `fees` / Fees | **New** | Fees Details tab, read-only display + due-date reminders; **no pay button** (Online Payment page OUT OF SCOPE) |
| 19 | — new | `notices` / Notices | **New** | Notice/News + attachment, Announcement, Notifications |
| 20 | od | `od` / OD | **Implemented, bridge wired (23 Dec)** | Exams and results, `CalendarCheck`; records read-only, **no submit** (apply disabled) |
| 21 | placement | `placement` / Placement | **Implemented (23 Dec)** | Campus, `Award`; Placement Scheduled fields as printed, **no apply** |
| 22 | — new | `holidays` / Holidays | **New** | Holiday List widget (+ Calendar feed) |
| 23 | assignments | `assignments` / Assignments | **Implemented, bridge wired (23 Dec)** | Classes, `ClipboardList`; dashboard count verified, detail UNVERIFIED; this screen never submits |
| 24 | mentor | `mentor` / Mentor | **Implemented (23 Dec)** | Support, `User`; Mentor-Mentee tab, read as printed |
| 25 | grievance | `grievance` / Grievance | **Implemented (23 Dec)** | Support, `Flag`; history read-only, **no submit** |
| 26 | feedback | `feedback` / Feedback | **Implemented (23 Dec)** | Support, `MessageCircle`; state as printed, form UNVERIFIED, **no submit** |
| 27 | — new | `hostel-fees` / Hostel Fees | **New (source to verify)** | Separate balance from academic fees, read-only display only, **no pay button**; Online Payment Hostel page OUT OF SCOPE — ships only if a non-payment read page prints hostel figures (PLAN E8); hostel reference 4 blocks/386 seats (verified) |
| 28 | — new, public post-v1 | `contacts` / Contacts | **New** | Published contacts only (no faculty directory); Moodle link; no guessed YourDost URL; OPAC link-out-at-most with warning |
| 29 | — new, public post-v1 | `alumni-jobs` / Alumni Jobs | **New** | `alumni` subdomain public jobs feed, salary bands as printed |
| 30 | — new, public post-v1 | `mess-menu` / Mess Menu | **New** | Public menu PDF, currency-checked + stale-menu guard (found PDF dated 2024-25) |
| 31 | — new, public post-v1 | `clubs` / Clubs | **New** | 22 club cards; Equilibrium tech fest; no Ranangan build; TEDx dormant since 2023 |
| 32 | — new, public post-v1 | `study-links` / Study Links | **New** | GitHub org `mitaoe` pyqs (5,795) / notes / cp-reminders deep-links, permission+credit |
| 33 | — new, public post-v1 | `transport` / Transport | **New** | PMPML only, routes 119/200/327/344/360/361/B2; static info, no live timings |
| 34 | dashboard | `dashboard` / Dashboard | **Implemented (23 Dec)** | Classes first tile (pinnable, demo + real), `House`; dashboard widgets as printed |
| 35 | examregistration | `exam-registration` / Exam registration | **Implemented (23 Dec)** | Exams and results, `SquareCheckBig`; status as printed, no register/submit |
| 36 | courseregistered | `course-registered` / Registered courses | **Implemented (23 Dec)** | Classes, `BookOpen`; registered courses as printed, no register/submit |
| 37 | studentdetail | `student-detail` / Student detail | **Implemented (23 Dec)** | Support, `FileText`; Complete Detail as printed, **no share** |
| 38 | admitcard | `admit-card` / Admit card | **Implemented, bridge wired (23 Dec)** | Exams and results own tile, `IdCard`; printed fields only |

Rows 34–38 continue the numbering for the 23 Dec 2026 implemented pages;
rows 1–33 keep their audit-time numbers so older references still resolve.
All 11 pages in the implemented table above read real data via the bridge
watch and show the labelled demo bundle only on the demo account; compile
proof has no push/CI-green/APK claimed and live ERP proof is pending a
manual-captcha sitting.

Recount (target, account=Drop): copied modules **keep 1 · adapt 12 ·
drop 4**; **new 10 ERP + 6 public post-v1**; planned surfaces **29**
(23 v1) + admit-card detail. Audit-time adapt-13/drop-3/30/24 figures
in the snapshot and loop log are historical.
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
Skip/attend verdicts follow ARCHITECTURE §2.2's guard: shown only when a
stated OD rule (OD as present, or OD excluded from the denominator)
reproduces the ERP-printed % within rounding for that subject — until
then the calculator shows printed % and counts, no skip verdict on a
guessed OD rule.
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
(Type, Obtained, Max) exactly as ERP prints, total = sum of obtained
over sum of maxima **for posted components only**, labelled as such;
an absent/not-posted component is excluded from both sums and the
total is labelled partial (never obtained=0 against its full maximum). **No assumed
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

**erp — adapt to ERP.** Full-screen webview, session-shared, page-spec
navigation (session-encrypted paths resolved in-session, never stored).
Escape hatch for anything unparsed **except payment**: it is not a
payment surface, no screen deep-links it to the Online Payment /
Online Payment Hostel pages, and there is no pay button anywhere to
route here (Kunal, 21 Dec 2026, like Vitap Mate; PLAN §4d). It also
**actively blocks** manual navigation to payment pages/actions
(`ErpPaymentGuard.kt` — answered in code, see Open questions); the
app itself never navigates there. Rename id
`erp` → `erp` in the coordinated pass; hidden in demo (`notInDemo`).

**wrapped — drop for v1, defer.** Full-screen semester story (~3.8k lines)
built on CAT/FAT/OD/mess/biometric slides. Remove More card + route from
v1. Revisit as "Semester wrapped" after one real semester of MITAOE data
exists (attendance arc, marks, results, calendar) — the slide engine can be
revived then; do not ship it on mock data.

**account — drop (target); real + demo identity today (23 Dec).** Today it
is a real-ERP/labelled-demo identity explainer + sign-out (clears offline
data; real login happens only on the login screen, manual captcha);
there is no saved-login editing, password-manager handover or `RegnoSheet`. Backup backup /
connected apps / connection routes are gone. The module is removed in
Phase 1 (PLAN §2b); sign-out and any saved-login editing live in
Settings, identifier label still **verify**.

**login — real + demo (23 Dec).** Today: cookie-badge hero, real
username/password form with manual captcha (`REAL_ERP_LOGIN_ENABLED =
true`), demo entry separate/labelled, Open-ERP link. Auto-captcha is
enabled but uncalibrated (`AUTO_CAPTCHA_ENABLED=true`,
`AUTO_CAPTCHA_CALIBRATED=false`), so it never auto-fills or auto-submits.
OTP/Gmail/invite machinery is not in this screen.
Error copy names ERP/MasterSoft, never ERP.

**settings — adapt.** Keep appearance, tabs editor, insights toggle,
download folder, profile header. Theme Studio/theme packs are post-v1
(PLAN §2a) and background sync + live/promoted updates stay gated on
measured session lifetime (PLAN E23) — their rows must not promise
background behaviour before that gate passes. Drop rows: Backup backup, OTP autofill (unless login recon revives
it), mess-related tab options. Semester setting stays if ERP is
semester-scoped (**verify**).

**developer — keep, debuggable-gated.** Inspector, flow log, sync history,
activity sheet, share logs; 7-tap version unlock
(`MoreScreen.rememberDeveloperTaps`) + Settings diagnostics are
debuggable-only, `DeveloperGate` blocks release rendering, and developer
ids are refused at the external-open boundary.

### Shell surfaces

| Surface | Decision | Notes |
|---|---|---|
| `Shell.kt` pager + overlay nav | Keep | Remove `MessOrExams` refresh loop |
| `NavBar.kt` / floating pill | Keep | Scrub, hide-on-push unchanged |
| `Page.kt` / `TabBar.kt` header | Keep | Avatar dot logic loses Backup-expired state |
| `MoreScreen.kt` | Adapt | Actual groups above; Wrapped card still present today, Connected-apps row gone |
| `Inbox.kt` (Changes) | Adapt | Change kinds below |
| `Onboarding.kt` | Adapt | Drop OTP-autofill + backup-session groups unless revived |
| `FetchAll.kt` | Keep, guarded | "Refresh all" is user-initiated, serialised, cache-TTL-aware and bound by the auth-safety hard rules (PLAN §5: no retry on invalid-credentials/captcha failure, backoff + circuit breaker) — never a background or pull-to-refresh login storm; OTP status line only if OTP exists |
| `UpdatesScreen.kt` (About) | Adapt | Credits keep Vitap Mate attribution (MIT); links to the Vitap Mate repo (itsAster0/vitap-mate) |
| `UpdatePill/UpdateRequired` | Keep | Generic |
| `BackupExpiredPrompt.kt` | Drop — already gone | With Backup backup |
| `WrappedCard.kt` | Drop for v1 — still present today | With wrapped |
| `MessOrExams.kt` | Drop — already gone | With mess |
| `ComingSoon.kt` | Keep | Fallback for unbuilt routes during rollout |

**Change inbox kinds** (`Inbox.kt` label/icon/shape/page maps, Rust
`ErpInboxKind`): **ATTENDANCE and NOTICES only** (22 Dec clean swap) —
the kinds the sync sweep actually diffs. The legacy
MARKS/TIMETABLE/EXAMS/GRADES/CALENDAR kinds and their urgent spotlight
are gone with `pages/changes.rs`; a new kind needs a sweep producer
first, then an explicit branch in every `Inbox.kt` map (the `when`s
are exhaustive now, no `else` fallthrough).

## Terminology mapping (VIT → MITAOE)

Rule: user-visible strings use MITAOE terms; internal ids (`erp`, `regno`,
`backup_*` routes/log tags) rename in one coordinated pass with core/Rust so
settings keys and saved routes migrate deliberately, not by find-replace.

| VIT term | Where it lives today | MITAOE term / action |
|---|---|---|
| CAT-1 / CAT-2 | marks, exams, wrapped, attendance horizons | Exam-kind naming as ERP prints it; MSE/ESE + IA scheme **UNVERIFIED** — no assumed split |
| FAT | exams, calendar "Lab FAT", timetable | Drop; Exam TT Reg/Backlog flag is the printed distinction |
| OD | attendance status, calculator | **Real ERP status + OD Apply flow** — PRESENT/ABSENT/OD popup, OD screen #20 |
| Debarred | attendance standing | No ERP threshold printed; app-side 75% line labelled as app's; detention wording UNVERIFIED |
| Regno / registration number | profile, settings header (invite gate/`RegnoSheet` gone) | ERP's own printed label — PRN vs roll vs email is **UNVERIFIED**; no rename to PRN until sourced (PLAN F4) |
| Outing + pass | outing feature, inbox kind | Drop permanent; OD Apply is the real flow |
| Mess / library / transport | docs mess, `MessOrExams` | **Drop permanent as ERP features — no ERP module.** Public: Mess Menu #30 (currency-checked), Transport #33 (PMPML); library OPAC not embedded (IP-only HTTP) |
| Biometric (gate punches) | biometric feature | Drop |
| Wrapped | wrapped feature, More card | Drop v1; "Semester wrapped" if revived |
| ERP | erp feature (label already "ERP"), login/account copy, `erp.mitaoe.ac.in` link | **ERP** / MasterSoft ERP; host `mitaoe.mastersofterp.in` |
| Backup backup session | account, settings, onboarding, shell prompt | Drop (local-only build) |
| Mentor + cabin + messages | profile mentor tab | Mentor-Mentee tab → Mentor screen #24, read as printed; no cabin/messages assumed |
| Slot / section / venue | timetable, exams | Slot + CCode (timetable code-only, no faculty/room); Exam TT Slot/CCode/Course/Sem/Reg-Backlog |
| Credits, GPA/CGPA | grades, planner | Credits from Course Registered; **CGPA printed 8.17** in the 23 Dec 2026 12:44 IST browser check (FIX H) — display ERP-printed CGPA verbatim, never hard-code/recompute; grade scale/formula still unsourced |
| Semester (season names) | onboarding, wrapped (~~semester picker~~ retired, FIX H) | No global picker and no gate (FIX E): term is an optional printed label, missing/mismatched labels never block a screen (termless `~current` filing); current **Sem III fixed text**, session **DECEMBER 2026** (MAY 2026 / DECEMBER 2025 also offered); attendance dropdown III (I, II also offered), results radios I/II, course/fees/marks/dashboard no picker — direct entry (SEMESTER-SYSTEM-FIX-H-23DEC.md §0) |
| Course page | coursepage feature | **Subjects** |
| Grades | grades feature | **Results** |
| OTP login / Gmail forwarding | login, onboarding, settings | Presumed drop; keep only if MasterSoft login actually uses OTP (**verify**) |
| Invite gate / demo | login | Demo stays (mock data, labelled, separate namespace); invite gate never carried over (PLAN §7/F23). Demo seeding is termless-tolerant (FIX E): missing timetable labels seed term-scoped pages under `~current`, and payload label mismatch never blocks demo attendance/timetable |

Term sweep scale (word-boundary hits, `shell/src` + `features/*/src`,
round-4 recount): erp 59, wrapped 80, mentor 31, OD/od 97, FAT 24,
mess 8, outing 9, biometric 3, backup 2, regno 3, CAT 15. (Audit-time
figures were outing 97, backup 81, mess 63, regno 27.) `Debarred`
standing/copy also still exists in attendance despite the no-debarred-copy
rule above — remove or source it. Most residue dies with dropped
features; the rest is copy edits inside adapted screens.

## New screens

**Implemented state (23 Dec 2026):** Dashboard, Exam registration,
Registered courses, Placement, Mentor, Grievance, Feedback and Student
detail are created and registered (groups/icons in the implemented table
above), and Admit card / Assignments / OD are bridge-wired. Real data
arrives via the bridge watch; demo data is the separate labelled bundle on
the demo account only. Boundaries as built: Feedback/Grievance/OD no
submit, Placement no apply, Student detail no share. Compile proof is
no push/CI-green/APK claimed; live ERP proof is pending a
manual-captcha sitting. The per-screen specs below keep their dated
design detail; where a spec still says proposed/v1.1, the implemented
state in this note and the table above wins.

All new screens follow the same skeleton: `Page(title, id)` chrome → hero card
(cookie badge + headline number/state + `StatusChip`) → `ConnectedChoice`
filter if needed → connected-block lists (`ListGroup`/`GroupItem` or card
rows with `SegmentedGap`) → `EmptyView` when empty → bottom padding from
`LocalContentPadding` so the floating pill never covers the last row.
Each is a registered `Feature` (tile in More, pinnable as tab, detail route
where listed) with skeleton-then-cache loading like existing screens.

### Fees (`fees`, Campus group, icon: Lucide `Wallet` — as built in `FeesFeature.kt`)

Purpose: what is due, what is paid — **read-only display + due-date
reminders only**. No pay button, no "pay on ERP" link, no payment
WebView (Kunal, 21 Dec 2026, like Vitap Mate; PLAN §4d). Source is the
Fees Details tab; the Online Payment page is OUT OF SCOPE — not
parsed, not navigated to.

- **Hero card**: cookie badge + "₹X due" headline (or "All paid" success
  tone), subline "Academic year · Semester N", `StatusChip` for state
  (Due / Overdue / Paid / Partially paid), due-date line when unpaid.
  State is derived only from printed fields, in this precedence:
  Overdue when any printed head/instalment due > 0 **and** its printed
  due date is before today (IST); else Due when any printed due > 0;
  else Paid only when the printed net balance is <= 0 **and** no
  head/instalment due > 0 hides behind a credit on another head (a
  net-zero/negative balance alone must not read "All paid" — negative
  net with nothing due is settled-with-credit, shown as credit, not a
  negative amount due); Partially paid (0 < paid < total) is a subline,
  never a chip that masks Overdue/Due. If balance/due-date is not
  printed, show the printed figures with no derived state — never
  infer "all paid" from a missing balance or a zero
  due-this-instalment.
- **Connected blocks**: "This year" group — one row per fee head
  (heads/fields exactly as ERP prints them — recon-verified field set)
  with amount, paid/due chip; instalments group (only if the tab
  prints them) — due date, fine and payable/balance as printed; "Paid history" group only if the
  read-only Fees Details page itself prints receipt rows (date, amount,
  mode, receipt no.) — never fetched from the payment page;
  "Previous years" collapsed group if ERP exposes history.
- **Actions**: due-date reminder row exists today but is **disabled**
  ("Not available yet — no reminder is scheduled") until ERP sync +
  local notifications are wired; opt-in scheduling is the target. **No pay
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

### Notices (`notices`, Campus group, icon: Lucide `Megaphone` — as built in `NoticesFeature.kt`)

Purpose: college/department notices without opening ERP. Distinct from the
Changes inbox (diffs of *your* data) — notices are published announcements;
a new notice also raises a NOTICES inbox change + optional notification.

- **Hero strip** (only when unread > 0): accent hero card, cookie badge,
  "N new notices", tap scrolls to first unread. No hero when caught up —
  list starts immediately (like Inbox summary line).
- **Filter**: `ConnectedChoice` — All / Unread, plus one chip per
  category the ERP itself prints if it prints categories. No invented
  Exams/Fees/General keyword buckets.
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

### OD (`od`, Exams and results group, icon: Lucide `CalendarCheck` — implemented, bridge wired 23 Dec 2026)

Purpose: on-duty records + (v1.1) apply. Source: Academic → OD Apply;
OD also appears in the attendance date popup (E3).

- **Hero card**: cookie badge + "N OD records this semester" (a day
  count only if every record's dates parse, are inclusive-counted
  without overlap or half-days, and the ERP's own OD-days figure, if
  printed, agrees — otherwise records, not invented days),
  `StatusChip` for latest record state as ERP prints it.
- **Records list**: connected rows per record — dates/period, reason/type,
  status chip (as printed), tap → detail mirroring printed fields.
- **No submit (implemented boundary, 23 Dec 2026)**: records are read-only
  via the bridge watch (labelled demo bundle on the demo account only) and
  applying stays disabled — no submit button, form or WebView deep link.
  Any future apply is write-later: recon-verified form, two-step confirm
  review sheet, one POST, read-back into the records list (PLAN §4d).
- **States**: no records → `EmptyView` "No OD records in ERP".

### Placement (`placement`, Campus group, icon: Lucide `Award` — implemented 23 Dec 2026)

Purpose: Placement Scheduled drives without opening ERP. Implemented and
registered in Campus; real drives arrive via the bridge watch, the demo
account sees the labelled demo bundle only. **No apply**: no apply button,
form or deep link — drives are read-only display.

- **List**: connected rows per drive — Company (title), Date, Salary,
  Eligibility, Degree & Branch exactly as printed; upcoming first,
  past drives below a section header. Eligibility is shown, never judged
  ("you are/aren't eligible" needs a sourced rule).
- **Detail**: full printed fields as printed, read-only (no apply). Calendar feed (E15).
- **Public statistics (post-v1, PLAN P12)**: any college placement figure
  shown beside drives carries **year + source** — public numbers conflict
  by year (**verified**, second pass); no merged headline %. No public
  placement portal exists (**verified**) — drives are ERP-only.
- **States**: none scheduled → `EmptyView` "No placement drives scheduled".

### Holidays (`holidays`, Campus group, icon: Lucide `Palmtree`/`CalendarHeart`)

Purpose: Holiday List at a glance. Hero: next holiday + days-left chip;
list grouped by month, date + name as printed; feeds Calendar. Empty →
`EmptyView`. (Also pinnable; Calendar remains the month view.)

### Assignments (`assignments`, Classes group, icon: Lucide `ClipboardList` — implemented, bridge wired 23 Dec 2026)

Purpose: dashboard Assignments **count** (verified); detail UNVERIFIED.
Bridge-wired 23 Dec 2026: real data via the bridge watch, labelled demo
bundle on the demo account only; this screen never submits.

- **Hero card**: cookie badge + count headline as printed on dashboard,
  freshness stamp. **No invented assignment list**: until a detail page is
  recon-verified, body = count + "View on ERP" button + honest note.
- If detail page found: per-subject rows (CCode join), due dates as
  printed — spec'd then, not now.

### Mentor (`mentor`, Support group, icon: Lucide `User` — implemented 23 Dec 2026)

Purpose: Mentor-Mentee tab, read as printed. Implemented and registered
in Support; real fields arrive via the bridge watch, the demo account
sees the labelled demo bundle only. Hero card (mentor name/role
as printed) + connected blocks for every printed field; cross-link from
Profile. No messaging/cabin hours unless ERP prints them. Empty →
`EmptyView`.

### Grievance (`grievance`, Support group, icon: Lucide `Flag` — implemented 23 Dec 2026)

Purpose: grievance history, read-only. Source: Administration →
Grievance. Implemented and registered in Support; real history arrives
via the bridge watch, the demo account sees the labelled demo bundle
only. **No submit** in the implemented screen.

- **History list**: rows with subject/category, date, status chip as
  printed; detail mirrors printed fields/thread.
- **Submit (future write-later only)**: recon-verified form, two-step
  confirm, one POST, read-back into history (PLAN §4d). Implemented
  state: history only, **no submit** — no "Raise on ERP" submit entry,
  which would bypass the two-step/read-back rules via the WebView; the
  generic Open-ERP escape hatch (E24) is for viewing, not a deep link to
  the grievance form.
- **States**: none → `EmptyView` "No grievances raised".

### Feedback (`feedback`, Support group, icon: Lucide `MessageCircle` — implemented 23 Dec 2026)

Purpose: Academic → Feedback. Menu verified, **form fields UNVERIFIED**.
Implemented and registered in Support; real state arrives via the bridge
watch, the demo account sees the labelled demo bundle only. **No submit**
in the implemented screen — no button, no form.

- v1: status/pending state if ERP prints one; honest empty state
  otherwise. **No guessed questionnaire UI**, and no "Open on ERP"
  button deep-linking the feedback form — that would be a v1 submit
  surface bypassing PLAN §4d; the generic escape hatch is for viewing.
- Submit (future write-later only) after form recon: exact
  questions/scales, two-step confirm, read-back (PLAN §4d).

### Dashboard (`dashboard`, Classes group, icon: Lucide `House` — implemented 23 Dec 2026)

Purpose: the ERP dashboard widgets in one page — Institute Details,
attendance overall %, assignments count, Announcement, Notifications,
Today's TT, Class TT, Attendance/subject, Exam TT, Placement Scheduled,
Holiday List, Notice/News — as printed. Entry point: first tile of the
Classes group in More (pinnable like the other grouped tiles, available
to demo and real accounts alike). Real widgets arrive
via the bridge watch; the demo account sees the labelled demo bundle
only. No payment widget or payment surface is carried over.

### Exam registration (`exam-registration`, Exams and results group, icon: Lucide `SquareCheckBig` — implemented 23 Dec 2026)

Purpose: EXAM REGISTRATION status as printed, without opening ERP.
Created and registered in Exams and results; real status arrives via the
bridge watch, the demo account sees the labelled demo bundle only.
Read-only: **no register/submit** button, form or payment path.

### Registered courses (`course-registered`, Classes group, icon: Lucide `BookOpen` — implemented 23 Dec 2026)

Purpose: the Course Registered page as printed (courses, credits/flags
as printed). Created and registered in Classes; real courses arrive via
the bridge watch, the demo account sees the labelled demo bundle only.
Read-only: **no register/submit** button or form.

### Student detail (`student-detail`, Support group, icon: Lucide `FileText` — implemented 23 Dec 2026)

Purpose: Student Complete Detail as printed. Created and registered in
Support; real detail arrives via the bridge watch, the demo account sees
the labelled demo bundle only. **No share**: no share, export or PDF
action, so the printed personal detail does not leave the device from
this screen.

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
link-out (`moodle` is one of 2 subdomains found in search, **verified**), MahaDBT 2.0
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

### Admit card (own tile: `admit-card` in Exams and results, icon: Lucide `IdCard` — bridge wired 23 Dec 2026)

Built as a registered feature (`features/admitcard`) and bridge-wired
23 Dec 2026: real data via the bridge watch, the labelled demo bundle on
the demo account only. It remains its own tile — the 21 Dec proposal to
fold it into Exams was not built; the detail-route design below is the
target shape to reconcile with that tile.

- Entry: hero-adjacent connected row on Exams — "Admit card" with cookie
  badge, chip "Downloaded"/"On ERP"; EXAM REGISTRATION status
  (REGISTERED) shown alongside.
- Detail: hero card (student name, identifier as printed, semester),
  connected facts block (**seat no.** + any other printed fields), Exam TT
  mini-timeline, buttons: "Open PDF" (Docs viewer), "Save to Docs",
  "Open on ERP" fallback.
- Never fabricate a hall ticket: native summary mirrors printed fields only.

## Mock-data needs (demo bundles; real data via the bridge watch)

Current truth (23 Dec 2026): the 11 implemented pages read real-account
data via the bridge watch and show a separate demo bundle, labelled on
screen, only on the demo account. The table below is the dated mock spec
those demo bundles were built against.

One shared demo dataset behind the existing demo account (`AppStore`
demo flag; ERP webview already hidden via `notInDemo`). Mock data must be
obviously fictional (invented name/identifier, labelled with the ERP's
printed identifier term once sourced — not assumed PRN), internally consistent across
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

1. **Registry surgery** (partly done 23 Dec 2026: the 8 new features —
   Dashboard route-only, Exam registration, Registered courses, Placement,
   Mentor, Grievance, Feedback, Student detail — are created and
   registered, and Admit card / Assignments / OD are bridge-wired; compile
   proof: no push/CI-green/APK claimed, live ERP proof pending a
   manual-captcha sitting. The rest of this step is the dated plan;
   outing/biometric/mess tiles and
   `MessOrExams` are already gone, and fees/notices/od/admit-card already
   exist on demo data): remove the Wrapped card/route from v1, relabel
   coursepage→Subjects and grades→Results, add the 7 not-yet-built new
   features (placement, holidays, assignments, mentor, grievance,
   feedback, hostel-fees) pointing at `ComingSoon`/mock screens, More
   groups as above (admit-card fold into Exams is a proposal to confirm).
   No PYQ/library/mess/transport tile in v1 (public tiles arrive step 7).
   App still builds and demos end-to-end.
2. **Mock dataset** wired to demo account (table above); screens reviewed
   in Expressive (theme packs post-v1).
3. **Read-all screens** in dependency order: dashboard strip,
   timetable/attendance, subjects/marks/results-empty, exams/admit,
   fees/hostel-fees/notices, od-records/placement/holidays/assignments/
   mentor/grievance-history/feedback-status, profile/login/settings
   sweep (account module removed, sign-out in Settings). Each lands fixture-first (scrubbed, PLAN §5), parser-second.
4. **v1.1 writes** per feature after form recon: OD apply → grievance →
   feedback → registrations, each two-step confirm + read-back (PLAN §4d).
   Payment is not a phase: no payment in app, ever, unless Kunal
   explicitly reverses the 21 Dec 2026 decision.
5. **Coordinated rename pass** with core/Rust: `erp`→`erp`, identifier
   label once sourced, drop `backup_*`/`outing`/`mess` ids, inbox kinds
   finalised (add NOTICES, FEES, OD, PLACEMENT, GRIEVANCE — HOSTEL_FEES
   only once its read source is verified; drop OUTING/FILES, relabel
   GRADES→Results).
6. Results re-recon when ERP first posts Result/Marks; wrapped revival
   decision after first real semester of data.
7. **Public feeds (package Q, post-v1)**: registry adds the Campus life
   group (#28–33) + calendar P4/P5 and fees P6 expansions, each feed
   currency/permission-checked at build time (mess-menu year, PYQ/notes
   permission+credit, fee figure year). OPAC embedding, Ranangan and
   YourDost stay out unless a proper source appears.

## Open questions (post-recon remainder)

- *Login mechanics: text captcha is verified present (ARCHITECTURE §0);
  session lifetime? concurrent-session? lockout?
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
  pay link — or nothing at all? Built today: nothing. (3) **Answered in
  code:** the Open ERP WebView actively blocks manual navigation to
  payment pages/actions (`ErpPaymentGuard.kt`), beyond merely never
  navigating there itself.

## Changed in this audit

- 23 Dec 2026 (Dashboard entry point): Dashboard moved from route-only
  (registered but unreachable) to the first tile of Classes in More —
  23 grouped tiles in all, 22 visible to the demo account (ERP tile is
  real-only) — pinnable like the other grouped tiles; Wrapped stays
  route-only. The route-only wording in the sequencing/changelog entries
  below is the earlier same-day state this supersedes.
- 23 Dec 2026 (11 pages): this file updated from planned/proposed to
  implemented state — 8 new features created + registered (Dashboard
  route-only `House`; Exam registration in Exams and results
  `SquareCheckBig`; Registered courses in Classes `BookOpen`; Placement in
  Campus `Award`; Support: Mentor `User`, Grievance `Flag`, Feedback
  `MessageCircle`, Student detail `FileText`) and Admit card /
  Assignments / OD bridge-wired. Real data via the bridge watch, demo
  labelled and demo-account-only; boundaries recorded (Feedback/Grievance/
  OD no submit, Placement no apply, Student detail no share). Compile
  proof: no push/CI-green/APK claimed; live ERP proof pending a
  manual-captcha sitting. Dated 21 Dec proposal/audit text retained as
  history under the current-truth notes.
- `docs/SCREENS.md` (this file).
- `shell/src/mitaoemate/App.kt`: notice/paused sheet "open ERP" link pointed
  at `https://erp.mitaoe.ac.in`; now `https://mitaoe.mastersofterp.in`
  (host from README). Variable names (`openErp`, `onOpenErp`) untouched —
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
  MITAOE Mate); fees read-only only.** Fees/Hostel Fees screens are
  display + due-date reminders with no pay button and no pay/portal
  link; the ERP WebView is a non-payment escape hatch; Online Payment /
  Online Payment Hostel pages are OUT OF SCOPE (not parsed, not
  navigated to). Hostel Fees (#27) is source-to-verify (PLAN E8) until
  a non-payment read page is shown to print hostel figures. Generic
  portal link + WebView manual-navigation blocking flagged as open
  questions above, not built.
