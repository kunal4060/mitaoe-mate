# erp-proto — MITAOE ERP data layer (mock stage)

Sans-I/O protocol crate for the MITAOE MasterSoft ERP
(`mitaoe.mastersofterp.in`), modelled exactly on Vitap Mate's `vtop-proto`:
typed data, a `PageSpec` registry (name + args + cache file + request builder
+ parser + empty check), and pure parsers that turn a response body into typed
data. No async runtime, networking, TLS or logging lives here; the app/engine
transport carries the [`http::Request`]/[`http::Response`] shapes.

## Status: ERP recon PENDING — read this first

- **No login has been performed and no real ERP page has been seen.** Every
  parser here parses only the invented fixtures in `fixtures/`, which are
  labelled `MOCK` and contain no real student data.
- **Request builders are stubs that refuse to build.** Each one returns
  `ErpError::ReconPending` instead of a guessed URL, so nothing in this crate
  can accidentally hit an unverified ERP path. Real paths, form fields and
  session mechanics get filled in only after recon against the live ERP with
  the student's own login (see `../../docs/ERP-DATA-LAYER.md`).
- **Not in the workspace yet.** This crate is deliberately *not* listed in
  `../Cargo.toml` workspace members. Its own `Cargo.toml` carries an empty
  `[workspace]` table so it builds/tests standalone. Wiring it into the
  workspace is a later, separate step (instructions in `Cargo.toml`).

## Layout

| Path | What |
|---|---|
| `src/types.rs` | Typed page data (`AttendanceCourse`, `TimetableSlot`, `MarksAssessment`, `FeeStatus`, `Notice`, `ExamSlot`, `StudentProfile`, …) |
| `src/pagespec.rs` | The registry: 10 pages, `each()`/`names()` visitor, `Query` args |
| `src/parsers/` | One stub parser per page, typed errors, mock-fixture parsing |
| `src/error.rs` | `ErpError` — every failure the layer can report |
| `src/http.rs` | Request/response shapes a transport carries (no I/O) |
| `fixtures/*.html` | **MOCK** invented pages the parsers/tests run against |
| `tests/fixtures.rs` | Fixture parse tests + registry invariants |

## Marks scheme assumed (to verify in recon)

`MarksAssessment` encodes MITAOE's IA 30 / MSE 20 / ESE 50 split
(`AssessmentKind::max_marks`). If recon shows a different scheme for some
course type (labs, projects), the kind enum grows — the shape stays.
