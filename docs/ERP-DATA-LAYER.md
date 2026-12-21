# ERP data layer — MITAOE Mate

How MITAOE Mate gets a student's own data out of the MasterSoft ERP
(`mitaoe.mastersofterp.in`) and into the app: same technique as Vitap Mate
(authenticated session + page parsing, sans-I/O proto crate, `PageSpec`
registry, cache-first offline, background sync + change inbox), own
branding, MIT licence credit retained.

**Status (21 Dec 2026): recon pending.** Nobody has logged in to the ERP for
this project; no credentials exist in this repo and none were used. The
interface is built against invented MOCK fixtures only
(`rust/erp-proto/fixtures/`, every file labelled MOCK, no real student data).
Every request builder is a stub that returns `ErpError::ReconPending`
instead of a guessed URL, so nothing here can hit an unverified ERP path.
This doc is the design that recon will verify or correct, field by field.

## Shape of the layer

```
Kotlin shell / Compose UI
        │  renders cache JSON immediately (offline-first)
        ▼
core (Kotlin) ── pages/<semester>/<cache_file>.json ── change inbox (diffs)
        │  fetch(page name + args) when cache is stale / user refreshes
        ▼
Rust engine ── pagespec::each() registry ── session machine ── transport
        │                                            (Kotlin HttpURLConnection
        ▼                                             or reqwest; no redirects
erp-proto (sans-I/O)                                  followed, cookies surfaced)
  types.rs      typed page data, serde JSON = the cache format
  pagespec.rs   10 pages: name + args + cache file + TTL + builder + parser + is_empty
  parsers/      pure body → typed data, typed errors, no logging
  http.rs       Request/Response shapes a transport carries
  error.rs      ErpError (session expired, captcha, layout drift, …)
```

`erp-proto` is deliberately **not yet a workspace member**
(`rust/Cargo.toml` untouched); it carries its own empty `[workspace]` table
so it builds/tests standalone. Joining the workspace is a separate step once
recon lands (instructions in `rust/erp-proto/Cargo.toml` + `README.md`).

### The 10 pages

| Page | Args | Cache file | TTL | Typed output |
|---|---|---|---|---|
| `attendance` | — (semester) | `attendance.json` | 6 h | `AttendanceData` / `AttendanceCourse` (+ per-lecture `history` when posted) |
| `timetable` | — (semester) | `timetable.json` | 24 h | `TimetableData` / `TimetableSlot` |
| `marks` | — (semester) | `marks.json` | 6 h | `MarksData` / `MarksAssessment` (IA 30 / MSE 20 / ESE 50, IA `sub_components`) |
| `results` | — (semester) | `results.json` | 24 h | `ResultData` (SGPA/CGPA, per-course grade/points) |
| `fees` | `academic_year` | `fees.json` | 24 h | `FeeStatus` (heads, receipts, paise amounts, due date) |
| `notices` | — | `notices.json` | 6 h | `NoticesData` / `Notice` |
| `exam_schedule` | — (semester) | `exam_schedule.json` | 24 h | `ExamScheduleData` / `ExamSlot` |
| `admit_card` | `exam` | `admit_card.json` | 24 h | `AdmitCardData` (cover data; PDF is a host download) |
| `profile` | — | `profile.json` | 7 d | `StudentProfile` |
| `academic_calendar` | `academic_year` | `academic_calendar.json` | 7 d | `AcademicCalendarData` |

Conventions: money is integer **paise**; times are minutes since midnight
IST; dates are ISO strings as parsed; `Option` = "ERP didn't show it (yet)",
never zero (an unposted ESE is `obtained: None`, not 0). ERP-printed values
(attendance %, fee balance) are kept next to computed ones and preferred for
display, so the app never disagrees with the portal on rounding.

## Session / auth flow (design, to verify in recon)

1. **Login form discovery.** Recon records the real login page: field names,
   hidden tokens (CSRF/view-state style fields MasterSoft-family portals
   commonly carry), whether the identifier is PRN, roll number or email, and
   whether there is a captcha, OTP, or neither. Until then the login machine
   is not written — only the error vocabulary exists
   (`InvalidCredentials`, `CaptchaRequired`, `SessionExpired`,
   `AuthenticationFailed`).
2. **Authenticated session.** Login POST → session cookies into a cookie jar
   owned by the host/transport layer. Transports never follow redirects:
   each 3xx and `Set-Cookie` surfaces to the session machine, exactly like
   `vtop-proto::http`, so the login dance is explicit and testable.
3. **Cookie jar at rest.** Jar is sealed with an Android Keystore key (same
   mechanism as the password, below), stored in app-private storage, never
   logged, never in `Debug` output (`http::Request`'s `Debug` hides query
   and body; errors never carry cookies/tokens).
4. **Session expiry.** A page fetch that lands back on the login page (or a
   401/403 pattern recon identifies) maps to `SessionExpired`; the engine
   re-logins once with the sealed password and retries the page once. A
   second failure surfaces to the user — no retry loops against the ERP.
5. **Politeness.** Cache-first means the ERP sees a handful of requests per
   sync, not per screen. Sync is serial per session, respects TTLs, backs
   off on 5xx, and never parallel-hammers the portal. The app talks to the
   ERP the way the official portal does, gently.

### Captcha handling options (decide after recon sees the login page)

| Option | When | Notes |
|---|---|---|
| No captcha exists | Recon shows plain username/password | Simplest; background sync fully automatic |
| Show captcha to student | Image/text captcha on login | App displays the challenge image, student types it; session then persists via cookie jar so this is rare. `ErpError::CaptchaRequired` already models it. This is the default assumption |
| WebView login fallback | Captcha is interactive (reCAPTCHA-style) or login has steps we can't model | Student logs in inside the ERP webview; app adopts the resulting session cookies for sync. Escape hatch, always available via the ERP screen |
| Automated solving | — | **Not planned.** No captcha-solving service/model; the student's own login, solved by the student |

OTP, if recon finds one, follows the same pattern: challenge surfaced to the
student, code entered by the student, never harvested from SMS/email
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
  engine ensures a session, fetches the page, parses, and only then replaces
  the cache — atomically (write temp + rename). A parse failure or an
  `is_empty` result on a previously non-empty page **never overwrites** a
  good cache; it records a layout-drift warning instead. This is the guard
  against an ERP redesign silently blanking the app.
- **Background sync:** periodic worker (WorkManager) walks `pagespec::each()`,
  refetches stale pages serially, and diffs old vs new payloads.
- **Change inbox:** diffs become inbox entries ("Attendance: OS 71% → 73%",
  "Marks: MSE posted for DS", "Fees: ₹X due by <date>", "New notice: …"),
  with notifications for the high-value kinds. Notices and fees are new
  change kinds vs Vitap Mate; outing/biometric kinds are dropped (screens
  decision: keep 2, adapt 12, drop outing/biometric/wrapped+mess).

## How parsers get verified once ERP recon lands

Recon is a one-time, student-present session with the student's own login
(credentials entered by the student, never pasted into chat/repo):

1. **Capture:** for each of the 10 pages, save the real response body
   (HTML or JSON) plus request shape (method, path, form fields, required
   headers) and the login sequence. Note session lifetime and expiry signal.
2. **Redact:** replace name/PRN/marks/fees with invented values before the
   capture enters the repo as a fixture. Redacted-real fixtures replace the
   MOCK ones page by page; a fixture that still says MOCK means that page is
   unverified.
3. **Rewrite extraction:** each parser's mock `data-*` scanning is replaced
   with real-layout extraction (table/JSON walking). Typed output, error
   contract and `PageSpec` entries do not change; request builders stop
   returning `ReconPending` and build the verified request.
4. **Verify:** parser tests run against redacted-real fixtures with asserted
   values; `is_empty` and layout-error paths get a deliberately broken
   fixture each; then a live end-to-end sync on the student's phone compares
   app numbers against the portal screen-by-screen (attendance %, marks
   totals, fee balance) before anything ships.
5. **Drift defence thereafter:** `UnrecognisedLayout` + empty-parse guard
   (above) turn future ERP changes into a visible warning + stale-but-good
   cache, not wrong numbers.

## API vs HTML decision tree

MasterSoft-family ERPs sometimes expose JSON endpoints behind the web UI
(the portal's own XHR calls) and sometimes only server-rendered HTML. Recon
decides per page:

```
Does the page's data arrive as JSON (XHR/API) in the portal?
├─ Yes, stable shape, same session cookies
│    → parse JSON (serde) in the same parser slot; fixture = redacted JSON.
│      Still no separate API key, no unofficial mobile-API reverse
│      engineering beyond what the student's own browser session calls.
├─ Yes, but shape is unstable / needs undocumented signing
│    → treat as HTML: parse the rendered page instead; note the endpoint
│      in recon notes for later.
└─ No, server-rendered HTML only
     → HTML table/DOM parsing (the vtop-proto way); fixture = redacted HTML.

Either way: same PageSpec, same typed output, same cache. The transport
never cares; only the parser body and fixture format differ.
```

Hard rules regardless of branch: only the student's own account and data;
no credential ever leaves the device; no scraping of other students; rate
stays at human-portal levels via cache-first TTLs.

## Screen-field coverage (for shell+screens)

What `erp-proto` types cover today vs what screens want
(`docs/SCREENS.md`: keep 2, adapt 12, drop outing/biometric/wrapped+mess).
"ERP may not supply" = recon must confirm; screens degrade as noted, never
fabricate.

| Screen need | Covered by types | ERP may not supply → degradation |
|---|---|---|
| **Fees**: due headline, year/semester subline, Due/Overdue/Paid state, due-date line | `FeeStatus.total_due/paid_paise`, `balance_paise()`, `due_date`, `academic_year` | Overdue needs a real due date; without one show Due/Paid only. Semester subline: fees may be per-year only — subline shows year alone |
| Fees: per-head rows with paid/due chip | `FeeComponent { head, amount_paise, paid_paise, due_date }` | Per-head paid split may not exist → heads render amount-only, no chip; never allocate payments across heads by guessing |
| Fees: instalments, scholarship/concession rows | Partially: instalment = a `FeeComponent` with `due_date`; concession = negative/zero head if ERP lists it | No dedicated instalment/scholarship type until recon shows the shape; render generically from heads |
| Fees: receipts (date, amount, mode, receipt no.), receipt PDF | `FeeReceipt` fields | Receipt **PDF** is not in types — it's a host download through the session into Docs, like admit card. Receipt numbers/modes may be absent → row shows date+amount only |
| **Notices**: title, date, category filter, body, attachment chip, source/department, expiry | `Notice { id, title, date, category, body, link, source, expires_on }` | Categories/source/expiry/attachments all unverified; missing category → client keyword buckets or All/Unread only. Body may be PDF-only → detail shows attachment, no fake text. Read state is local-only (not a type field) |
| **PYQs**: subject, exam kind, year/session label, pages/size, downloaded state, paper + solution links | **Not covered — no PYQ type or page in erp-proto** | ERP likely does not host PYQs at all. Field list for when a legitimate source is settled: `course_code, course_name, exam_kind (MSE/ESE), session_label, year, pages, size_bytes, download_url/id, solution_url`. Until then screen ships mock-gated; do not scrape third-party sites |
| **Admit card**: exam, seat, centre/block, reporting time, student name + PRN, download state | `AdmitCardData { exam_name, student_name, prn, seat_no, centre, reporting_min, download_available }` | ERP may give only a PDF → identity/seat fields stay `None`, screen shows the PDF, summary mirrors parsed fields only. Paper list on card = join with `exam_schedule`, not duplicated in the type |
| **Marks IA sub-split**: sub-rows (tests/assignments/attendance) under IA 30 | `MarksAssessment.sub_components: Vec<SubComponent { label, obtained, max }>` | Sub-split shape unverified; empty list → IA row shows total only. Render sub-rows generically, never hard-code names/counts |
| Marks: IA 30 + MSE 20 + ESE 50 weight bar, "not posted" segments | `AssessmentKind::{Ia,Mse,Ese}` + `max_marks()` 30/20/50, `obtained: Option` | Lab/project schemes may differ → `Other` kind with printed max; bar adapts to actual maxima |
| **Attendance grain**: per-subject held/present/% ring, 75% calculator | `AttendanceCourse` counts + `percent()/skippable()/classes_needed()` | Threshold is a parameter (75 assumed, config-owned), not baked into types |
| Attendance: per-lecture history calendar, OD/leave status, theory vs practical split | `AttendanceCourse.history: Vec<AttendanceEntry { date, status, label }>`, `component` field | **Biggest unknown:** ERP may post totals only → `history` empty, screen degrades to totals-only (calculator still works). Leave/condonation status exists in the enum only if ERP has it; detention rule wording is recon + config, not a type |
| Timetable: day/time/course/room/faculty/batch | `TimetableSlot` all fields | Division vs batch labelling unverified; fields are optional except day/time/code |
| Results: SGPA/CGPA, grade, points, credits, backlog | `ResultData` + `ResultCourse` | Backlog/ATKT has no dedicated field yet — would surface as grade/total as printed; add a field only when recon shows its shape. Grade scale/formula verified in recon, planner maths stays client-side |
| Profile: name, PRN, branch, division, batch, mentor | `StudentProfile` fields | Parents/address/mentor-messages not in types (unverified, privacy-sensitive); add only what ERP shows and screens need |
| Calendar: entries with kind + date range | `CalendarEntry { title, start_date, end_date, kind }` | May be curated bundled JSON instead of an ERP page; type works for either source |
| Subjects hub, Docs, widgets, inbox | No dedicated types — joins over timetable/attendance/marks + local files | Subjects file/material endpoints unverified; hub works without them |

## Open recon questions (data-layer subset)

Login shape (identifier, captcha/OTP, hidden tokens, session lifetime) ·
attendance grain + detention/condonation rules · IA sub-split + lab scheme ·
grade scale/SGPA formula/backlog display · fee heads/instalments/receipts ·
notice source/metadata · admit-card fields vs PDF-only · calendar source ·
PYQ legitimate source · mentor/class-teacher data. Full list with screen
impact: `docs/SCREENS.md` § Open questions.

## Verification status

Written in a VM with **no cargo**: the crate has not been compiled or tested
here. Code is written to compile plausibly (no `unwrap`/`panic`/indexing
outside tests, mirroring `vtop-proto` lints), and CI is the compiler — first
CI run of `cargo test` in `rust/erp-proto/` is the real check. Fixture tests
pin the typed contract; they prove nothing about the real ERP.
