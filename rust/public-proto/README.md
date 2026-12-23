# public-proto — MITAOE public-web data layer (no login)

Sans-I/O protocol crate for MITAOE's **public** web surfaces (PLAN.md
§3b/§4b, package Q), modelled exactly on `erp-proto`: typed data and pure
parsers that turn already-fetched text into typed data. No async runtime,
networking, TLS, login or logging lives here; the app/engine transport
fetches, this crate parses and validates.

## Status: types + parsers + MOCK fixtures (21 Dec 2026)

- **Sources verified, layouts not captured.** The second-pass public web
  check (21 Dec 2026, PLAN.md §3b) verified that these surfaces exist:
  academic calendar, published MSE/ESE timetables, the FY 2026-27 fee
  figure, published contacts, the `alumni` jobs feed, 22 active club cards,
  the GitHub org `mitaoe` PYQ/notes links, and a mess-menu PDF dated
  2024-25. It did **not** capture page/PDF layouts into this repo.
- **Parsers therefore parse a documented line format** (header lines +
  pipe-separated rows; see each module's docs) that a future
  HTML/PDF-text extraction adapter feeds, and the **MOCK fixtures** in
  `fixtures/` (labelled MOCK, invented values) pin the typed-output
  contract. A body in no recognised shape fails as
  `UnrecognisedLayout`, never as a silent empty result.
- **Workspace member**, same as `erp-proto` (shared lockfile/lints/deny);
  CI also checks it in isolation.
- **CI has run; per-head green is still pending (23 Dec 2026).**
  App Build #78 failed and Rust Check #42 was green only on an older
  head — neither is a green run at the current head, so this crate
  must not be claimed CI-green until a per-head CI run passes.

## Guards baked into the types (PLAN.md §3b/§4b)

| Guard | Where |
|---|---|
| Every feed carries a source stamp + fetch date; publication date is mandatory for exam/fee/mess feeds | `common::SourceStamp`, required by every parser |
| Exam dates never hard-coded; a published timetable supersedes a provisional calendar window (calendar said MSE 21–28 Sep, actual timetable ran 5–9 Oct) | `exam_timetable` (dates only ever parsed), `exam_timetable::apply_supersession` |
| Fee calculator is read-only and an estimate; FY 2026-27 reference ₹2,12,737; the ERP-printed balance (erp-proto E7) is truth; no payment type exists here | `fees` |
| Contacts hub lists published contacts only; no faculty directory exists; no guessed YourDost URL; OPAC is IP-only HTTP (link-out warning, never embed) | `contacts::ContactsHub::warnings` |
| Alumni jobs shown as printed, salary band verbatim + parsed | `alumni_jobs` |
| 22 active club cards expected; Equilibrium is the tech fest; TEDx dormant since 2023, never listed active | `clubs` |
| PYQ/notes are deep-links only (5,795 papers), permission/credit note required, no bundling/mirroring/scraping | `study_links` |
| Mess menu carries its academic year; a non-current menu (the found PDF is 2024-25) is labelled stale, never shown as today's | `mess::MessMenu::currency` |

## Layout

| Path | What |
|---|---|
| `src/common.rs` | `SourceStamp`, ISO/flexible date parsing, paise money + Indian-format ₹ rendering, header/row line-format helpers |
| `src/error.rs` | `PublicError` — every failure the layer can report |
| `src/calendar.rs` | Academic calendar events (provisional windows labelled) |
| `src/exam_timetable.rs` | MSE/ESE timetable PDF-text parser + calendar supersession |
| `src/fees.rs` | Fee structure parser + read-only category-wise calculator |
| `src/contacts.rs` | Student-support contacts hub (published contacts only) |
| `src/alumni_jobs.rs` | Alumni jobs feed with salary bands |
| `src/clubs.rs` | Club cards + fest/dormant status |
| `src/study_links.rs` | PYQ/notes/cp-reminders deep-links with credit note |
| `src/mess.rs` | Mess menu with currency (stale-menu) label |
| `fixtures/*.txt` | **MOCK** invented feeds the parsers/tests run against |
| `tests/fixtures.rs` | Fixture parse tests + guard invariants |
| `tests/group_e_regressions.rs` | Audit regressions, one test per fixed finding |

Money is integer paise, never float. Dates are ISO strings
(`YYYY-MM-DD`) once parsed. `Option` means "the source did not show
it", never zero. Parsers never read a clock: `fetched_at_unix` is
passed in by the caller.
