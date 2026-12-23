# erp-proto — MITAOE ERP data layer (real-structure verified)

> **Current truth (23 Dec 2026) — read this banner first; the 21 Dec
> recon status below is dated history where it conflicts.** Parsers are
> written against the **real ERP structure** captured 22 Dec (menu 20+5
> +3 singles, 3 payment labels excluded-only, Complete Detail 11 tabs,
> registry **22 active pages**; `marks_details`/`disciplinary`/
> `revaluation_details`/`hostel_fees` disabled), not mock-fixture-only
> guesses. Real login is enabled in the app with **manual captcha only**
> (`REAL_ERP_LOGIN_ENABLED = true`); fetch/sweep/term discovery/owner
> stamp are wired and the 11 implemented pages have bridge
> converters/accessors/watch rows (post-wiring local tree, not pushed —
> no CI-green/APK claimed; latest evidenced CI: App Build #78 FAILED,
> Rust Check #42 GREEN). Auto-captcha is uncalibrated/off; **payment
> never, fees read-only**. Live-session sitting verification is still
> owed. Modelled on upstream **Vitap Mate**'s `page-proto` technique
> (itsAster0/vitap-mate); MITAOE logic written clean.

Sans-I/O protocol crate for the MITAOE MasterSoft ERP
(`mitaoe.mastersofterp.in`), modelled on Vitap Mate's `page-proto`:
typed data, a `PageSpec` registry (name + args + navigation spec + cache
file + request builder + parser + empty check), and pure parsers that turn a
response body into typed data. No async runtime, networking, TLS or logging
lives here; the app/engine transport carries the
[`http::Request`]/[`http::Response`] shapes.

## Status at recon (21 Dec 2026, dated history — banner above wins)

- **Structure is verified** (read-only recon with the student's own login,
  done outside this repo; no credentials or real student data here): menu
  Academic / Examination / Administration (no library/mess/transport),
  dashboard widgets, the 13 Student Complete Detail tabs, and the columns
  encoded in `src/types.rs`. All ERP data has a page — 25 read pages in the registry visitor, plus the disabled hostel-fees spec (26 specs total).
- **URLs are session-encrypted.** There is no fixed path per page.
  Navigation is by visible label: the session layer resolves each page's
  `NavSpec` menu/tab/widget label to that session's encrypted href
  (`Query::discovered_href`), never persisting or logging it. See
  `src/pagespec.rs` module docs.
- **Parsers still parse MOCK fixtures only** (`fixtures/`, labelled MOCK,
  verified columns, invented values). Recon verified structure, not HTML;
  real-layout extraction replaces the mock scanning when redacted captures
  land. A real ERP body today fails as `UnrecognisedLayout`, never empty.
- **Request builders are stubs that refuse to build.** Each returns
  `ErpError::ReconPending` until its request mechanics (form fields, popup
  endpoints, semester/session toggle posts) are captured — a discovered
  href alone does not unlock one, and no URL is ever guessed.
- **Still unverified:** SGPA/result schema (Result Details and Marks
  Details were empty), assignments detail behind the dashboard count,
  session lifetime, captcha-on-relogin, lockout behaviour. Generic
  label/value rows carry tabs whose columns recon did not verify
  (Mentor-Mentee, Disciplinary, Feedback, Grievance, Revaluation Details).
- **Workspace member.** Listed in `../Cargo.toml` members (shared lockfile,
  lints and cargo-deny coverage); CI also checks it in isolation for a
  fast signal.
- **Not compiled in the authoring VM** (no cargo there). First CI
  `cargo test` in this directory is the real check.

## Layout

| Path | What |
|---|---|
| `src/types.rs` | Typed page data (`DashboardData`, `AttendanceCourse`, `TimetableSlot`, `InternalMarkComponent`, `FeeRow`, `Notice`, `ExamSlot`, `OdRecord`, `PlacementDrive`, …) |
| `src/pagespec.rs` | The registry: 25 visited pages + 1 disabled hostel spec, `NavSpec` label navigation, `MENU_SECTIONS` / `STUDENT_COMPLETE_DETAIL_TABS` vocabulary, `each()`/`names()` visitor, `Query` args |
| `src/parsers/` | One parser per page, typed errors, mock-fixture parsing |
| `src/error.rs` | `ErpError` — every failure the layer can report |
| `src/http.rs` | Request/response shapes a transport carries (no I/O) |
| `fixtures/*.html` | **MOCK** invented pages the parsers/tests run against |
| `tests/fixtures.rs` | Fixture parse tests + registry/nav invariants |

## Key recon facts baked into the types

- Attendance: Total/Present/Absent/**OD**/% per course, Theory/Lab type,
  summary boxes, semester/session toggle, date-wise popup
  (PRESENT/ABSENT/OD). No ERP threshold — the app applies 75% itself
  (`ATTENDANCE_THRESHOLD_PERCENT`).
- Timetable: slot + course code only. No faculty, no room, no course name
  in the ERP; `faculty`/`room` are explicit `None`, never guessed.
- Internal Marks: course table + component popup (Assessment Type,
  Obtained, Max). No IA/MSE/ESE scheme or maxima assumed — printed Max only.
- Fees: Year, Semester, Category, Total, Paid, Balance, Concession,
  Refund, Total Due; instalments with due date/fine/payable. Read-only
  display only: **no payment in the app, ever** — Online Payment /
  Online Payment Hostel are excluded menu labels, never navigated, and
  there is no gateway field or hand-off. The hostel spec is disabled
  until a non-payment read source is verified.
- Write actions (OD Apply submit, registrations, revaluation form,
  feedback, grievance filing) are not read pages; only their
  read sides (records/grids/history/balances) are.
