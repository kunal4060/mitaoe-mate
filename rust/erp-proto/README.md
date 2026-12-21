# erp-proto — MITAOE ERP data layer (recon-verified structure)

Sans-I/O protocol crate for the MITAOE MasterSoft ERP
(`mitaoe.mastersofterp.in`), modelled exactly on Vitap Mate's `vtop-proto`:
typed data, a `PageSpec` registry (name + args + navigation spec + cache
file + request builder + parser + empty check), and pure parsers that turn a
response body into typed data. No async runtime, networking, TLS or logging
lives here; the app/engine transport carries the
[`http::Request`]/[`http::Response`] shapes.

## Status: ERP recon DONE (21 Dec 2026) — read this first

- **Structure is verified** (read-only recon with the student's own login,
  done outside this repo; no credentials or real student data here): menu
  Academic / Examination / Administration (no library/mess/transport),
  dashboard widgets, the 13 Student Complete Detail tabs, and the columns
  encoded in `src/types.rs`. All ERP data has a page — 26 read pages.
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
- **Not in the workspace yet.** This crate is deliberately *not* listed in
  `../Cargo.toml` workspace members. Its own `Cargo.toml` carries an empty
  `[workspace]` table so it builds/tests standalone. Wiring it into the
  workspace is a later, separate step (instructions in `Cargo.toml`).
- **Not compiled in the authoring VM** (no cargo there). First CI
  `cargo test` in this directory is the real check.

## Layout

| Path | What |
|---|---|
| `src/types.rs` | Typed page data (`DashboardData`, `AttendanceCourse`, `TimetableSlot`, `InternalMarkComponent`, `FeeRow`, `Notice`, `ExamSlot`, `OdRecord`, `PlacementDrive`, …) |
| `src/pagespec.rs` | The registry: 26 pages, `NavSpec` label navigation, `MENU_SECTIONS` / `STUDENT_COMPLETE_DETAIL_TABS` vocabulary, `each()`/`names()` visitor, `Query` args |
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
  Refund, Total Due; instalments with due date/fine/payable; HDFC gateway
  for Online Payment; hostel payment is a separate ledger/page. Paying is
  a write action, never done by this layer.
- Write actions (OD Apply submit, registrations, revaluation form,
  feedback, grievance filing, payment) are not read pages; only their
  read sides (records/grids/history/balances) are.
