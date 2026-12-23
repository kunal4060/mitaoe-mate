# MITAOE MasterSoft semester system — FIX H docs truth (23 Dec 2026)

**Provenance:** browser-proven on the live MasterSoft ERP at
**12:44 IST, 23 Dec 2026**. This file is the semester/session truth of
record for MITAOE Mate and supersedes every earlier doc statement that
assumes a Vitap Mate-style semester picker, a global/current-semester
selector, or a synthesised semester list for MITAOE. Where an older doc
conflicts with this file, this file governs; the older text is dated
history.

**Scope of the check:** read-only observation of the semester/session
controls and printed labels named below. **The payment page was not
used** — it was not opened, parsed or navigated to for this check, and
nothing here changes the standing rule: **payment never in the app or
MCP, fees read-only display only.** No credentials are recorded in this
file. No code change, push or submission is claimed by this file; it is
a docs correction (FIX H).

## 1. What the ERP actually does [browser-proven]

| Surface | Semester/session behaviour proven 23 Dec 2026 |
|---|---|
| Global / app-wide | **No global semester picker.** There is no one selector that sets a current semester for the whole ERP. |
| Current semester | **Sem III is fixed printed text**, not a control. The current semester is shown, not chosen. |
| Session | Current session **DECEMBER 2026**, with **MAY 2026** and **DECEMBER 2025** also offered as session options. |
| Attendance | A **dropdown showing III**, with **I** and **II** also offered. History is reached through this per-page dropdown, on this page only. |
| Results | **Radio options I and II.** No III radio was present — the current semester has no result entry to select yet. |
| Course Registered | **No picker.** Opens directly on the current registration. |
| Fees | **No picker.** Opens directly; rows carry their own printed year/semester. Fees stay read-only; the payment page was not used. |
| Marks | **No picker.** Opens directly on the current marks. |
| Dashboard | **No picker.** Opens directly on the current widgets. |
| CGPA | **CGPA printed as 8.17** by the ERP in this check. It is an ERP-printed value for that account at that time — display it verbatim from the ERP, never hard-code 8.17, never recompute it from assumed grade points, and never present it as a default for any other student. |

Reading of the table, precisely:

- "No picker" means the page itself offers no semester/session control
  to change what it shows. It does not mean the page prints no
  semester/session label — printed labels (fixed Sem III text,
  DECEMBER 2026 session, per-row semester) are data to capture
  verbatim, not controls to drive.
- The only semester/session controls proven are **per-page and
  local**: the attendance dropdown (III shown; I, II also offered),
  the results radios (I, II), and the session options
  (DECEMBER 2026 current; MAY 2026, DECEMBER 2025 also offered).
  None of them is a global current-semester switch, and selecting a
  past value on one page must not be modelled as changing the
  student's current semester anywhere else.
- Results offering I/II while attendance offers I/II/III is the ERP's
  own asymmetry (current semester in progress, no result yet). Do not
  "fix" it by synthesising a III result option, and do not infer a
  missing-semester error from it.

## 2. Retired: the Vitap Mate picker model for MITAOE

The following model, carried over from Vitap Mate and still described
in older MITAOE docs, is **retired for MITAOE**:

- a global or per-screen **semester picker** (marks / exams / grades /
  attendance) fed by a semester list, over ERP-style semester ids;
- a required `semester_id` that must be chosen or synthesised before a
  screen can fetch or render;
- an adapter that **synthesises stable semester ids / a semester
  list** to feed such a picker;
- a manual **term picker** (current + archived terms) on
  attendance/marks/results as the way to view a past semester.

None of that matches MasterSoft. Keeping it would invent semesters the
ERP never offered (e.g. a Sem III result), gate direct pages behind a
choice the ERP never asks for, and risk caching rows under a
picker-chosen identity instead of the identity the ERP printed.

## 3. Design that replaces it: direct entry

1. **Direct entry everywhere.** Every screen opens directly on what
   the ERP shows by default — current Sem III, session
   DECEMBER 2026 — with no semester choice asked first. Course
   Registered, Fees, Marks and Dashboard have no picker in the ERP
   and get no picker in the app.
2. **Mirror only the controls the ERP has, where it has them.**
   Attendance may offer the I / II / III choice because the ERP's
   attendance dropdown does; Results may offer I / II because the
   ERP's results radios do; session choice, where surfaced, is
   DECEMBER 2026 / MAY 2026 / DECEMBER 2025 as offered. Each such
   control is local to its screen and defaults to the ERP's shown
   value (III, DECEMBER 2026). No control is promoted to an app-wide
   current-semester state.
3. **Identity comes from printed labels, after fetch.** Cache/term
   identity is taken from what the fetched page prints (Sem III fixed
   text, DECEMBER 2026 session label, per-row semester/session), not
   from a picker selection made before fetching. A past-semester view
   fetched through the attendance dropdown or results radios is keyed
   by the labels that response prints.
4. **Printed values win.** CGPA (8.17 as printed in this check),
   session/semester labels and fee-row terms are displayed as the ERP
   prints them. No CGPA/SGPA recomputation, grade-point assumption or
   hard-coded value stands in for the printed figure.
5. **No invented options.** The app never offers a semester/session
   the ERP did not offer on that page — no Sem III result, no future
   session, no synthesised list. If the ERP later offers more (e.g. a
   III result radio after results publish, or a new session), the
   app reflects the newly offered options from the page, not from a
   locally predicted list.

## 4. Still open (not proven by this check)

- The **request/postback shape** for changing the attendance
  dropdown, results radios or session option (form fields, event
  target, viewstate handling) — existence and option lists are
  proven; mechanics still need capture before they are coded as fact.
- **Rollover behaviour**: how Sem III fixed text, the
  DECEMBER 2026 session and the option lists change when the next
  semester/session starts, and whether past options remain offered.
- Whether every other page (exam registration, admit card, mentor,
  internal marks detail, popups) is likewise picker-free — only
  course/fees/marks/dashboard (no picker), attendance (dropdown),
  results (radios) and the session options above are proven here.
- SGPA/grade schema beyond the printed CGPA: the printed 8.17 proves
  the ERP prints a CGPA; it does not by itself source a grade scale
  or formula, and none may be assumed.

## 5. Docs corrected by FIX H

- This file: new truth of record.
- [ERP-MECHANICS.md](ERP-MECHANICS.md): banner + §2/§3 notes.
- [LIFECYCLE.md](LIFECYCLE.md): §0/§1.1/§1.2/§10 picker and
  label-format statements.
- [SCREENS.md](SCREENS.md): connected-choice and term-table rows.
- [SCREENS-DATA-AUDIT.md](SCREENS-DATA-AUDIT.md): B3
  semester/session identity gap.
- [REAL-STRUCTURE-ASSUMPTIONS.md](REAL-STRUCTURE-ASSUMPTIONS.md):
  the semester/session toggle assumption row.
