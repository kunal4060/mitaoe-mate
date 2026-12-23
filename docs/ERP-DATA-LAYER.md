# ERP data layer — MITAOE Mate

> **Current truth (23 Dec 2026) — read this banner first; the 21 Dec
> recon status below is dated history where it conflicts.** Real-structure
> analysis (22 Dec) superseded the recon-only picture: menu 20+5 (+3
> singles, 3 payment labels excluded-only), Student Complete Detail
> **11 tabs**, registry **22 active pages** (`marks_details` /
> `disciplinary` / `revaluation_details` disabled — no real page;
> `hostel_fees` disabled, no verified non-payment source). Parsers are
> written against that real structure, not mock-only guesses.
> `REAL_ERP_LOGIN_ENABLED = true` with **manual captcha only**; real ERP
> wiring is done (fetch / sweep / term discovery / owner stamp) and the
> 11 implemented pages have bridge converters/accessors/watch rows
> (post-wiring, local tree not pushed — no CI-green/APK claimed for it;
> latest evidenced CI: App Build #78 FAILED, Rust Check #42 GREEN).
> Demo stays separate and labelled; **payment never, fees read-only**;
> auto-captcha is uncalibrated/off. Live-session sitting verification
> (student-present, manual captcha) is still owed — wiring done is not
> a live-session proof. Upstream inspiration is **Vitap Mate** by
> itsAster0 (itsAster0/vitap-mate), not MITAOE Mate.

How MITAOE Mate gets a student's own data out of the MasterSoft ERP
(`mitaoe.mastersofterp.in`) and into the app: same technique as Vitap Mate
(authenticated session + page parsing, sans-I/O proto crate, `PageSpec`
registry, cache-first offline, background sync + change inbox), own
branding, MIT licence credit to Vitap Mate in README (LICENSE holder pending verification). Kunal's order: **all** ERP data
into the app — every menu item, dashboard widget and tab below has a page
or an explicit write-action note — **except payment** (below).

**No payment in app (decision: Kunal, 21 Dec 2026 — like Vitap Mate,
which does not do payments; PLAN §4d).** Do not copy/build the payment
part: no Online Payment / Online Payment Hostel flows, no HDFC gateway,
no Pay Now / pay button, no payment WebView, in app or MCP. Fees
**read-only display stays** (applied/paid/excess/outstanding/instalments/fine as
printed on read-only fee pages). The ERP payment pages exist (recon
fact) but are **OUT OF SCOPE — not parsed, not navigated to**: no page
spec resolves, fetches or captures them.

**Status (21 Dec 2026, dated history — see banner above): ERP recon DONE.** Read-only recon with the
student's own login (performed outside this repo) verified the ERP's
structure: menu, dashboard widgets, Student Complete Detail tabs and the
columns in `rust/erp-proto/src/types.rs`. No credentials and no real
student data exist in this repo; fixtures are invented MOCK values
encoding the verified columns. What recon did **not** capture: page HTML,
request mechanics (form fields, popup endpoints, toggle posts), session
lifetime, captcha-on-relogin and lockout behaviour. So parsers still parse
mock fixtures only, and every request builder returns
`ErpError::ReconPending` — now meaning "mechanics not captured", not
"structure unknown". Result Details and Marks Details were **empty** this
session, so the SGPA/result schema is unverified; the Assignments widget
is a verified **count** with unverified detail behind it.

## The real ERP (recon-verified)

### Menu — Academic / Examination / Administration, nothing else

There is **no library, mess or transport** in this ERP. Exact labels
(verbatim — they are the navigation vocabulary, see below):

| Section | Items | Read page(s) / write note |
|---|---|---|
| Academic | Online Payment | **OUT OF SCOPE — payment page, not parsed, not navigated to** (no-payment decision above). Academic fees read from the Fees Details tab instead (`fees`) |
| Academic | Online Payment Hostel | **OUT OF SCOPE — payment page, not parsed, not navigated to**. Hostel-fee display only if a non-payment read page prints hostel figures (source to verify; `hostel_fees` spec suspended as routed — see page table) |
| Academic | Student Complete Detail | the 13 tabs below |
| Academic | Student Information | `profile` |
| Academic | Course Registration | write action (registering); read side is the Course Registered tab |
| Academic | Student Feedback Form | `feedback` (table read side; submitting is a write) |
| Academic | OD Apply | `od_records` (form + record table with status; applying is a write) |
| Examination | Revaluation Form | write action; read side is Revaluation Details tab |
| Examination | Backlog Registration | write action; backlog state surfaces in Course Registered flags + Exam Time Table Regular/Backlog |
| Examination | Re-Medial Registration | write action (no read grid verified) |
| Examination | EXAM REGISTRATION | `exam_registration` (grid, `REGISTERED` status) |
| Examination | Admit Card | `admit_card` (table with Seat No; empty at recon) |
| Administration | Grievance Redressal | `grievance_history` (form + history; filing is a write) |

### Dashboard widgets

Institute Details · Attendance overall % · Assignments count ·
Announcement · Notifications · Today's Time Table (Slot, CCode) · Class
Time Table (Mon–Sat grid, slot + course code only) · Attendance per
subject (Subject, Lectures present/total, %) · Exam Time Table (Date,
Slot, CCode, Course, Semester, Regular/Backlog) · Placement Scheduled
(Company, Date, Salary, Eligibility, Degree&Branch) · Holiday List ·
Notice/News (+ View Attachment). All of it lands in the `dashboard` page
in one fetch; dedicated pages carry the deeper grain.

### Student Complete Detail tabs (13)

Student Info · Personal · Address · Qualification · Fees Details ·
Course Registered · Attendance Details · Disciplinary · Result Details ·
Revaluation Details · Marks Details · Internal Marks · Mentor-Mentee.

Verified columns: Attendance Details (Code clickable, Name, Type
Theory/Lab, Total, Present, Absent, OD, %; summary boxes
Total/Present/Absent/OD/%; semester/session toggle; course-code click =
date-wise popup Date, Slot+type, Status PRESENT/ABSENT/OD) · Internal
Marks (course table with obtained marks and NO printed maximum;
component popup: Assessment Type, Obtained, Max) ·
Fees Details (Applied, Paid, Excess, Outstanding Amount — real
check 22 Dec 2026, docs/ERP-REAL-CHECK-2026-12-22.md; no
Total/Paid/Balance summary) · Course Registered (Code, Name, Credits,
Audit/Honor/Backlog flags, Type, Session, Semester + Registration Slip).
Tabs whose columns recon did not verify (Student Info/Personal/Address/
Qualification, Disciplinary, Revaluation Details, Marks Details,
Mentor-Mentee) parse into generic label/value rows — all data carried, no
column invented. Result Details and Marks Details were empty.

Key facts: **timetable is slot + course code only — no faculty, no room**
anywhere in the ERP. **No attendance threshold in the ERP** — the app
applies 75% itself. Fee figures (applied/paid/excess/outstanding, and
instalments/fine where a read page prints them) are **read-only display
only**; the Online Payment pages that recon saw are OUT OF SCOPE — not
parsed, not navigated to (no-payment decision, PLAN §4d). Whether
instalment due dates/fine and hostel figures are printed on the Fees
Details tab itself, or only on the payment pages, is an open capture
question below — if only on the payment pages, the display degrades to
the tab's fields rather than fetching them.

## Navigation: menu label → session-encrypted path discovery

MasterSoft URLs carry **session-encrypted path segments**: there is no
fixed URL per page, and a path from one session is meaningless in the
next. Navigation is by visible label, like Vitap Mate's page specs, never
by guessed URL:

1. After login, the session layer reads the ERP menu and builds a
   label → href map **for that session only**, matching the exact labels
   in `pagespec::MENU_SECTIONS` / `STUDENT_COMPLETE_DETAIL_TABS`.
   **Exception:** the `Online Payment` / `Online Payment Hostel` labels
   are never resolved to an href for navigation — payment pages are
   OUT OF SCOPE (not parsed, not navigated to), whatever the menu
   prints.
2. Each page's `NavSpec` names its route: menu section+label, or Student
   Complete Detail tab, or dashboard widget, or row popup on a parent page
   (attendance/internal-marks course-code clicks, keyed by `course_code`).
   The session layer resolves the label to this session's encrypted href
   and passes it as `Query::discovered_href`.
3. Discovered hrefs are session-scoped: never cached to disk, never
   logged, never reused across sessions. On `SessionExpired` the map is
   rebuilt after re-login. A label that stops matching is a loud
   layout-drift error, not a silent miss.
4. Builders stay `ReconPending` until each page's request mechanics are
   captured against a real session — a discovered href alone does not
   unlock one. When mechanics land, builders construct the `Request` on
   `discovered_href`; signatures do not change.

## Shape of the layer

```
Kotlin shell / Compose UI
        │  renders cache JSON immediately (offline-first)
        ▼
core (Kotlin) ── pages/<semester>/<cache_file>.json ── change inbox (diffs)
        │  fetch(page name + args) when cache is stale / user refreshes
        ▼
Rust engine ── pagespec::each() registry ── session machine ── transport
        │   NavSpec label → encrypted href      (Kotlin HttpURLConnection
        ▼   discovery per session                or reqwest; no redirects
erp-proto (sans-I/O)                             followed, cookies surfaced)
  types.rs      typed page data, serde JSON = the cache format
  pagespec.rs   page specs: name + args + NavSpec + cache file + TTL + builder + parser + is_empty
                (26 listed; `hostel_fees` as routed via Online Payment Hostel is OUT OF SCOPE — see below)
  parsers/      pure body → typed data, typed errors, no logging
  http.rs       Request/Response shapes a transport carries
  error.rs      ErpError (session expired, captcha, layout drift, …)
```

`erp-proto` **is a workspace member** (`rust/Cargo.toml` members, with
`public-proto` and `mmate-mcp`); it also gets an isolated CI job so its
signal is not masked by legacy-crate failures (docs/CI.md).

### The page specs (26 listed, 1 out of scope as routed)

| Page | Route (NavSpec) | Args | Cache file | TTL | Typed output |
|---|---|---|---|---|---|
| `dashboard` | dashboard | — | `dashboard.json` | 6 h | `DashboardData` (every widget) |
| `attendance` | tab Attendance Details | — (semester) | `attendance.json` | 6 h | `AttendanceData` (summary boxes + Total/Present/Absent/OD/% courses) |
| `attendance_history` | popup of `attendance` | `course_code` | `attendance_history.json` | 6 h | `AttendanceHistoryData` (Date, Slot+type, PRESENT/ABSENT/OD) |
| `timetable` | widget Class Time Table | — (semester) | `timetable.json` | 24 h | `TimetableData` (Mon–Sat slot+code; faculty/room `None`) |
| `internal_marks` | tab Internal Marks | — (semester) | `internal_marks.json` | 6 h | `InternalMarksData` (course table) |
| `internal_marks_detail` | popup of `internal_marks` | `course_code` | `internal_marks_detail.json` | 6 h | `InternalMarksDetailData` (Assessment Type, Obtained, Max) |
| `marks_details` | tab Marks Details | — (semester) | `marks_details.json` | 24 h | `MarksDetailsData` (generic rows; empty at recon, schema unverified) |
| `results` | tab Result Details | — (semester) | `results.json` | 24 h | `ResultData` (provisional; empty at recon, SGPA unverified) |
| `fees` | tab Fees Details | — | `fees.json` | 24 h | `FeeStatus` academic, read-only (exact fee columns; instalments/fine only if this tab prints them — to verify). No gateway field: payment is out of scope |
| `hostel_fees` | ~~Academic → Online Payment Hostel~~ **OUT OF SCOPE — not parsed, not navigated to** | — | — | — | **Suspended as routed.** Re-route only to a verified non-payment read page that prints hostel applied/paid/excess/outstanding (then `FeeStatus` hostel, separate ledger, `hostel_fees.json` / 24 h); until then no fetch, no cache, honest empty state in UI |
| `notices` | widget Notice/News | — | `notices.json` | 6 h | `NoticesData` / `Notice` (+ View Attachment) |
| `exam_schedule` | widget Exam Time Table | — (semester) | `exam_schedule.json` | 24 h | `ExamScheduleData` / `ExamSlot` (Date, Slot, CCode, Course, Semester, Regular/Backlog) |
| `exam_registration` | Examination → EXAM REGISTRATION | — (semester) | `exam_registration.json` | 24 h | `ExamRegistrationData` (`REGISTERED` status rows) |
| `admit_card` | Examination → Admit Card | — | `admit_card.json` | 24 h | `AdmitCardData` (rows with Seat No; empty at recon) |
| `profile` | Academic → Student Information | — | `profile.json` | 7 d | `StudentProfile` (+ generic extra) |
| `student_detail` | tabs Student Info/Personal/Address/Qualification | — | `student_detail.json` | 7 d | `StudentDetailData` (generic sections) |
| `course_registered` | tab Course Registered | — (semester) | `course_registered.json` | 24 h | `CourseRegisteredData` (credits, Audit/Honor/Backlog, slip) |
| `od_records` | Academic → OD Apply | — | `od_records.json` | 6 h | `OdRecordsData` (record table with status) |
| `placement` | widget Placement Scheduled | — | `placement.json` | 24 h | `PlacementData` (Company, Date, Salary, Eligibility, Degree&Branch) |
| `holidays` | widget Holiday List | — | `holidays.json` | 7 d | `HolidaysData` |
| `assignments` | widget Assignments | — | `assignments.json` | 6 h | `AssignmentsData` (count only; detail unverified) |
| `mentor` | tab Mentor-Mentee | — | `mentor.json` | 7 d | `MentorData` (generic sections) |
| `feedback` | Academic → Student Feedback Form | — | `feedback.json` | 24 h | `FeedbackData` (generic rows) |
| `grievance_history` | Administration → Grievance Redressal | — | `grievance_history.json` | 24 h | `GrievanceData` (generic history rows) |
| `disciplinary` | tab Disciplinary | — | `disciplinary.json` | 7 d | `DisciplinaryData` (generic rows; empty is legitimate) |
| `revaluation_details` | tab Revaluation Details | — | `revaluation_details.json` | 24 h | `RevaluationData` (generic rows) |

Pre-recon guesses removed in this pass: `marks` (IA 30/MSE 20/ESE 50
scheme) → `internal_marks` + popup with printed Max only;
`academic_calendar` → `holidays` (Holiday List is what exists); fee
heads/receipts → exact Fees Details columns + instalments; admit-card
cover fields (centre/reporting time) → table rows with Seat No; exam
venue/seat → Exam Time Table columns; timetable faculty/room/batch/name →
slot+code with faculty/room explicit `None`; attendance faculty/component
→ Theory/Lab type + Absent/OD counts; notice link → View Attachment.

Conventions: money is integer **paise** (placement salary stays verbatim
text); slot labels are kept verbatim with start/end minutes derived only
when the label is a time range; dates are ISO strings when parseable, else
raw ERP text; `Option` = "ERP didn't show it (yet)", never zero (an
unposted component is `obtained: None`, not 0). ERP-printed values
(attendance %, fee outstanding) are kept next to computed ones and preferred
for display, so the app never disagrees with the portal on rounding — or
on whether OD counts toward the percentage, which is unverified.

## Verified vs still unverified

| Area | Verified (recon) | Still unverified |
|---|---|---|
| Menu / navigation | Sections + exact labels; session-encrypted URL paths; no library/mess/transport | Request mechanics per page (form fields, popup endpoints, toggle posts); label→href discovery implementation |
| Dashboard | All widgets listed above + their columns | Whether widgets refresh independently or only with the dashboard fetch |
| Attendance | Columns, summary boxes, Theory/Lab, OD count, semester/session toggle, date-wise popup PRESENT/ABSENT/OD, no ERP threshold | Whether ERP % counts OD as present; detention/condonation rules; toggle request shape |
| Timetable | Dashboard widgets only (no Time Table menu); headers-only/empty at the 22 Dec 2026 real check; slot+code only, no faculty/room | Slot label format range (time range vs named slot) across semesters |
| Internal Marks | Course table (obtained only, no maximum printed — 22 Dec 2026) + component popup (Assessment Type, Obtained, Max) | Assessment-type vocabulary/scheme per course type; popup endpoint |
| Marks/Result Details | Tabs exist; both empty this session | **SGPA/grade/credit schema entirely** — `ResultData` is provisional until a non-empty result is seen |
| Fees | Exact Fees Details columns; hostel ledger separate in ERP | Whether instalment due date/fine/payable and hostel figures print on the Fees Details tab or only on the OUT OF SCOPE payment pages; receipt shape on the read page; (Gateway/payment mechanics: out of scope, not captured) |
| Course Registered | Columns + Audit/Honor/Backlog flags + Registration Slip | Slip document format (host download) |
| Exam | Exam Time Table columns; EXAM REGISTRATION grid with `REGISTERED`; Admit Card table with Seat No (empty) | Admit-card remaining columns + download shape once issued |
| OD / Feedback / Grievance | OD form + record table with status; feedback form table; grievance form+history | Exact columns beyond status; all submit mechanics (writes) |
| Placement / Holidays / Notices | Widget columns; Notice/News View Attachment; Announcement + Notifications widgets | Attachment file types; notice categories/source/expiry |
| Assignments | Count widget exists | **Detail behind the count** (subjects, due dates, submission state) |
| Mentor / Disciplinary / identity tabs | Tabs exist | Their columns (generic rows until captured) |
| Session / auth | Login succeeded in recon; encrypted paths imply server-side session | **Session lifetime, captcha-on-relogin, lockout behaviour**, identifier type, hidden-token fields, expiry signal |

## Session / auth flow

1. **Login.** Recon logged in successfully, but the login form's mechanics
   (identifier type, hidden tokens, captcha presence) were not captured
   into this repo. The error vocabulary exists (`InvalidCredentials`,
   `CaptchaRequired`, `SessionExpired`, `AuthenticationFailed`); the login
   machine is written against a captured login sequence, not guessed.
2. **Authenticated session.** Login POST → session cookies into a cookie
   jar owned by the host/transport layer. Transports never follow
   redirects: each 3xx and `Set-Cookie` surfaces to the session machine,
   exactly like `page-proto::http`, so the login dance is explicit and
   testable. Menu label → encrypted-href discovery runs per session
   (above) and is rebuilt after every re-login.
3. **Cookie jar at rest.** Jar is sealed with an Android Keystore key (same
   mechanism as the password, below), stored in app-private storage, never
   logged, never in `Debug` output (`http::Request`'s `Debug` hides query
   and body; errors never carry cookies/tokens/hrefs).
4. **Session expiry.** Lifetime and expiry signal are unverified. Design:
   a page fetch that lands back on the login page (or the 401/403 pattern
   capture identifies) maps to `SessionExpired`; the engine re-logins once
   with the sealed password, rebuilds the label map, and retries the page
   once. A second failure surfaces to the user — no retry loops, and
   lockout behaviour being unknown is exactly why retries stay at one.
5. **Politeness.** Cache-first means the ERP sees a handful of requests per
   sync, not per screen. Sync is serial per session, respects TTLs, backs
   off on 5xx, and never parallel-hammers the portal. The app talks to the
   ERP the way the official portal does, gently.

### Captcha handling options (decide when login mechanics are captured)

Whether a captcha appears on first login or re-login is unverified.

| Option | When | Notes |
|---|---|---|
| No captcha exists | Capture shows plain username/password | Simplest; background sync fully automatic |
| Show captcha to student | Image/text captcha on login/re-login | App displays the challenge image, student types it; session then persists via cookie jar so this is rare. `ErpError::CaptchaRequired` already models it. Default assumption |
| WebView login fallback | Captcha is interactive (reCAPTCHA-style) or login has steps we can't model | Student logs in inside the ERP webview; app adopts the resulting session cookies for sync. Escape hatch, always available via the ERP screen |
| Automated solving | — | **Not planned.** No captcha-solving service/model; the student's own login, solved by the student |

OTP, if capture finds one, follows the same pattern: challenge surfaced to
the student, code entered by the student, never harvested from SMS/email
silently.

### Credential storage

- Password sealed with an **Android Keystore** AES-GCM key, ciphertext in
  app-private storage; plaintext exists only transiently in memory during a
  login POST. Never leaves the phone, never in logs/backups (backup rules
  exclude it), wiped on sign-out together with cache and cookie jar.
- Username/PRN stored alongside (not secret, but same sealed blob is fine).
- Biometric gate for revealing/editing saved credentials, reusing the copied
  shell's existing flow.

## Cache-first offline + background sync + change inbox

- **Render path:** screen opens → read `pages/<semester>/<cache_file>.json`
  → render immediately with a freshness stamp (`fetched_at_unix` is in every
  payload). No network on the render path, ever; the app is fully usable
  offline with last-synced data.
- **Refresh path:** if cache age > page TTL (or user pulls to refresh),
  engine ensures a session, resolves the page's label to this session's
  href, fetches, parses, and only then replaces the cache — atomically
  (write temp + rename). A parse failure or an `is_empty` result on a
  previously non-empty page **never overwrites** a good cache; it records a
  layout-drift warning instead. First-fetch empty is a valid state for
  `results`, `marks_details`, `admit_card` and `disciplinary` (empty at
  recon), not drift.
- **Background sync:** periodic worker (WorkManager) walks `pagespec::each()`,
  refetches stale pages serially, and diffs old vs new payloads. Popup
  pages (`attendance_history`, `internal_marks_detail`) sync per registered
  course code, bounded by the course list — still serial, still polite.
- **Change inbox:** diffs become inbox entries ("Attendance: OS 71% → 73%",
  "Internal Marks: component posted for DS", "Fees: ₹X due by <date>",
  "OD status: Pending → Approved", "New notice: …", "Placement: <company>
  on <date>"), with notifications for the high-value kinds.

## Write actions are not sync

OD Apply submit, Course/Backlog/Re-Medial Registration, Revaluation Form,
Feedback submit and Grievance filing change state on the ERP. None is a
read page, none runs in background sync, and each future action spec
needs explicit user confirmation on the exact payload before sending
(same rule as mail/PRs). The read sides above exist so the app can show
status before/after. **Payment is not a write action here at all**: no
payment in app or MCP (Kunal, 21 Dec 2026, like Vitap Mate; PLAN §4d) —
no gateway hand-off, no pay button, no payment WebView; the Online
Payment pages are not parsed, captured or navigated to, and fees are
read-only display.

## How parsers get verified against real pages

Structure recon is done; HTML/request capture is the remaining step, in a
student-present session with the student's own login (credentials entered
by the student, never pasted into chat/repo):

1. **Capture:** for each in-scope page (25 of the 26 listed; `hostel_fees`
   as routed via Online Payment Hostel is OUT OF SCOPE and is not
   captured — nor is the academic Online Payment page), save the real response body
   (HTML or JSON) plus request shape (method, label→href resolution, form
   fields, popup endpoints, toggle posts) and the login sequence. Note
   session lifetime, captcha-on-relogin and lockout behaviour. Encrypted
   hrefs themselves are never committed — only the label route.
2. **Redact:** replace name/PRN/marks/fees with invented values before the
   capture enters the repo as a fixture. Redacted-real fixtures replace the
   MOCK ones page by page; a fixture that still says MOCK means that page's
   extraction is unverified (its columns may already be verified).
3. **Rewrite extraction:** each parser's mock `data-*` scanning is replaced
   with real-layout extraction (table/JSON walking). Typed output, error
   contract and `PageSpec` entries do not change; generic-row pages get
   typed columns only where the capture verifies them; request builders
   stop returning `ReconPending` page by page as mechanics are verified.
4. **Verify:** parser tests run against redacted-real fixtures with asserted
   values; `is_empty` and layout-error paths get a deliberately broken
   fixture each; then a live end-to-end sync on the student's phone compares
   app numbers against the portal screen-by-screen (attendance %, internal
   marks totals, fee balance) before anything ships. Result/Marks Details
   and Admit Card get re-verified the first time they are non-empty.
5. **Drift defence thereafter:** `UnrecognisedLayout` + empty-parse guard
   (above) turn future ERP changes into a visible warning + stale-but-good
   cache, not wrong numbers.

## API vs HTML decision tree

MasterSoft-family ERPs sometimes expose JSON endpoints behind the web UI
(the portal's own XHR calls — popups especially) and sometimes only
server-rendered HTML. Capture decides per page:

```
Does the page's data arrive as JSON (XHR/API) in the portal?
├─ Yes, stable shape, same session cookies
│    → parse JSON (serde) in the same parser slot; fixture = redacted JSON.
│      Still no separate API key, no unofficial mobile-API reverse
│      engineering beyond what the student's own browser session calls.
├─ Yes, but shape is unstable / needs undocumented signing
│    → treat as HTML: parse the rendered page instead; note the endpoint
│      in capture notes for later.
└─ No, server-rendered HTML only
     → HTML table/DOM parsing (the page-proto way); fixture = redacted HTML.

Either way: same PageSpec, same typed output, same cache. The transport
never cares; only the parser body and fixture format differ.
```

Hard rules regardless of branch: only the student's own account and data;
no credential ever leaves the device; no scraping of other students; rate
stays at human-portal levels via cache-first TTLs.

## Screen-field coverage (for shell+screens)

What `erp-proto` types cover vs what screens want (`docs/SCREENS.md`).
"ERP does not supply" is now recon fact, not a guess; screens degrade as
noted, never fabricate.

| Screen need | Covered by types | ERP does not supply → degradation |
|---|---|---|
| **Home/dashboard**: overall %, assignments, today, notices, placement, holidays | `DashboardData` all widgets in one payload | Assignments detail → count chip only, no list until detail is captured |
| **Fees**: due headline, year/semester, Due/Overdue/Paid, instalments, due-date reminders | `FeeStatus.rows` exact columns, `installments` (due/fine/payable) + `next_due_date()` **if the Fees Details tab prints them** | Instalment/fine source to verify (tab vs OUT OF SCOPE payment page); receipts not verified on the read page → no receipt rows. **No pay button, no pay/portal link** (PLAN §4d; generic-link question open there) |
| Hostel fees | `FeeKind::Hostel` **only if** a non-payment read page prints hostel figures | Read source unverified and the Online Payment Hostel route is OUT OF SCOPE → honest empty state until sourced; no pay button/link either way |
| **Notices**: title, date, attachment, announcements/notifications | `Notice` + `NoticeAttachment` (View Attachment), dashboard announcement/notification lists | Categories/source/expiry unverified → All/Unread + attachment chip; body may be attachment-only |
| **Admit card**: seat, download state | `AdmitCardData.rows[].seat_no`, `download_available` | Empty until issued → "not issued yet" state; paper list = join with `exam_schedule` |
| **Exam**: timetable, registration status | `ExamSlot` verified columns, `ExamRegistrationRow.status`/`is_registered()` | No venue/seat on Exam Time Table → don't render venue; seat comes from Admit Card |
| **Marks**: component rows with obtained/max | `InternalMarkComponent` popup shape, `obtained_total()` | No scheme assumed → weight bar uses printed Max values only; unposted = `None` segment |
| Results: SGPA/grades | `ResultData` provisional | **Schema unverified (empty at recon)** → screen ships empty-state; no SGPA planner maths until a real result verifies it |
| **Attendance**: per-subject Total/Present/Absent/OD/%, 75% calculator, date-wise calendar | `AttendanceCourse` + summary boxes + `attendance_history` popup rows | Threshold is app-applied 75% (ERP has none); whether ERP % counts OD unverified → display ERP % verbatim, planner is present-only conservative |
| Timetable: day/slot/course | `TimetableSlot` slot+code, Today widget entries | **No faculty/room/name in ERP** → course name via Course Registered join; faculty/room rows omitted, never invented |
| Courses: credits, flags, slip | `RegisteredCourse` + `registration_slip_available` | Slip is a host download into Docs |
| OD: records + status | `OdRecord` status/dates/reason + generic extra | Applying is a confirmed write action, not sync |
| Placement: company/date/salary/eligibility | `PlacementDrive` verified columns, salary verbatim | No apply flow verified → display + eligibility only |
| Profile/mentor/detail tabs | `StudentProfile`, `StudentDetailData`, `MentorData` generic sections | Columns unverified → render label/value generically; privacy-sensitive, on-device only |
| Feedback/grievance/disciplinary/revaluation | Generic `RecordRow` lists with status | Columns unverified → generic rows; submit/file actions are confirmed writes |
| **PYQs** | **Not in the ERP** (no such menu/widget/tab at recon) | Screen needs a legitimate non-ERP source or ships mock-gated; do not scrape third-party sites |
| Library/mess/transport | **Do not exist in this ERP** | No screens backed by ERP data for these; drop or source elsewhere explicitly |
| Subjects hub, Docs, widgets, inbox | Joins over timetable/attendance/marks/course_registered + local files | Course-material endpoints unverified; hub works without them |

## Open capture questions (data-layer subset)

Login mechanics (identifier, hidden tokens, captcha first-login and
on-relogin, session lifetime, lockout, expiry signal) · per-page request
mechanics + popup endpoints + semester/session toggle posts · SGPA/result
schema at first non-empty result · assignments detail · admit-card columns
at first issue · generic-tab columns (mentor/disciplinary/feedback/
grievance/revaluation/identity) · whether ERP attendance % counts OD ·
whether instalments/fine, hostel figures and fee receipts print on the
Fees Details tab or only on the OUT OF SCOPE Online Payment pages
(if the latter, they are not fetched — display degrades to tab fields).
Payment/gateway mechanics are not a capture question: out of scope.

## Verification status

Recon structure was verified live outside this repo (21 Dec 2026); the
crate itself was written in a VM with **no cargo**: it has **not been
compiled or tested** here. Code is written to compile plausibly (no
`unwrap`/`panic`/indexing outside tests, mirroring `page-proto` lints),
and CI is the compiler — first CI run of `cargo test` in
`rust/erp-proto/` is the real check. Fixture tests pin the typed contract
against invented values; they prove nothing about real ERP HTML.
