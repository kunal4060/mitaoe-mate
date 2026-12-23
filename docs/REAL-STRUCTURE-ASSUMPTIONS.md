# Real-structure assumption audit — MITAOE Mate parsers

Audit date: 22 Dec 2026 (Kunal's order 08:53 IST: no work on assumptions;
the app runs on real data; parsers must match real ERP HTML/format, not a
guessed header/structure). **Audit only** — no parser code was changed for
this document, no login was attempted, nothing was pushed or built.

**Update 22 Dec 2026:** every checkbox below was re-checked against
`docs/REAL-STRUCTURE-ANALYSIS-22DEC.md` (read-only real-structure report).
Verdicts: `- [x] CONFIRMED` = real structure confirms it, evidence cited;
`- [ ] CONTRADICTED — parser-fix pending` = real structure disproves it,
parser must change before it can be ticked; `- [ ] UNVERIFIED` = still not
captured, exact capture-needed stated. A checkbox with a confirmed part
and an uncaptured part stays UNVERIFIED/CONTRADICTED with the remainder
named — no partial ticks. Headline contradictions: Student Complete Detail
has **11 tabs, not 13** (no Marks Details / Revaluation / Disciplinary
tab); menu is **20 + 5** items; Class Time Table is a **filled weekday
grid**; attendance / internal marks / fees each have **dual shapes** on
record (earlier check vs 22 Dec tab — which page each belongs to must be
verified, parser must handle both); Admit Card has **no Seat No** column;
Exam Registration has **no Status** column; captcha is **4-character
text**. Payment page is never in any capture list below.

Sources read: all 26 files in `rust/erp-proto/src/parsers/` (+ `mod.rs`,
`mock_html.rs`), their tests under `rust/erp-proto/tests/parser_*.rs`,
`docs/ERP-REAL-CHECK-2026-12-22.md`, `docs/ERP-DATA-LAYER.md`,
`docs/ERP-MECHANICS.md`, `docs/PHASE-F-AUTH-DESIGN.md`, the captcha docs,
and `rust/erp-proto/src/{pagespec,auth,login_flow,captcha_solver,http}.rs`.

## How to use this checklist

When the full ERP structure analysis lands, tick a box **only** when real
HTML evidence (redacted capture or a structure report naming the exact
printed header/label/id) confirms that exact assumption. A synonym list
being "close" is not confirmation: if the real header is one of the guessed
synonyms, tick it and note which one; the rest of the synonym list should
then be deleted or kept only as deliberate drift tolerance, flagged as such.

Risk column: **drift** = assumption wrong ⇒ loud `UnrecognisedLayout` /
empty-parse guard, stale-but-good cache, no wrong number shown.
**🔴 SILENT** = assumption wrong ⇒ parser succeeds with wrong/missing/
misattributed data and the app shows it as truth. Silent risks are the
priority order for verification.

## Verification tiers (do not upgrade without evidence)

- **REAL-STRUCTURE-ANALYSIS (22 Dec 2026, `REAL-STRUCTURE-ANALYSIS-22DEC.md`)**
  — dashboard widgets/order, 11 Student Complete Detail tabs, attendance /
  internal marks / fees / course registered / result / mentor tab shapes,
  20+5 menu, exam registration + admit card shapes, 4-char text captcha.
  This is a structure report, not captured HTML: ids/classes, header-row
  markup, request/popup mechanics, field names and cookies remain
  UNVERIFIED wherever a checkbox says so. Where it conflicts with the
  earlier check below (attendance/internal/fees dual shapes), both records
  stand until the page each shape belongs to is verified.
- **REAL-VERIFIED (22 Dec 2026 read-only check)** — only these 5 areas:
  1. Dashboard counters + headers-only timetable widgets, no Time Table menu. (Superseded 22 Dec update: Class Time Table is now a filled weekday grid; My Time Table menu item exists.)
  2. Attendance summary + 8-column subject table (exact headers below).
  3. Internal Marks obtained-only, no printed maximum.
  4. Fees Applied/Paid/Excess/Outstanding columns, no summary block.
  5. Navigation: Attendance/Internal/Fees via Student Complete Detail
     search + tabs; Academic > Attendance Management is only the OD Apply form.
- **RECON-COLUMN (21 Dec 2026, `ERP-DATA-LAYER.md`)** — a human saw the
  page and recorded column *concepts*; **no HTML was captured**, so exact
  header spelling, table shape, ids/classes, empty-state wording and value
  formats are still guesses. This tier is **not** real-HTML verification.
- **UNVERIFIED** — built from recon docs + generic header-synonym guessing.

### Counts (after 22 Dec real-structure update)

- Assumption checkboxes in this file: **166** (153 original + 5 profile-photo, §26, + 8 from splitting composite login boxes into captured vs open parts).
- **Ticked CONFIRMED: 26 / 166** (25 at the 22 Dec update; +1 login identifier, 23 Dec 2026, 18:58 IST).
- **CONTRADICTED — parser-fix pending: 45 / 166.**
- **Still UNVERIFIED: 95 / 166** (96 at the 22 Dec update — 89 original + 5 profile-photo + 2 login remainders/live-proof — minus the login identifier confirmed 23 Dec 2026, 18:58 IST).
- Parsers fully verified against real structure: **0 / 26** (every parser
  still has contradicted and/or unverified checkboxes).
- Parsers with at least one CONFIRMED checkbox: **13 / 26** (`dashboard`, `attendance`, `internal_marks`, `fees`, `results`, `admit_card`, `exam_schedule`, `exam_registration`, `course_registered`, `holidays`, `placement`, `assignments`, `notices`; 17 parser ticks, cross-cutting 0, login 8).
- 🔴 SILENT wrong-data risks: **135** (131 original audit + 4 profile-photo;
  contradicted silent risks stay silent until the parser fix lands).

| Section | Ticked | Contradicted | Unverified | Total |
|---|---:|---:|---:|---:|
| Cross-cutting | 0 | 4 | 8 | 12 |
| `dashboard` | 1 | 3 | 2 | 6 |
| `timetable` | 0 | 1 | 4 | 5 |
| `attendance` | 1 | 1 | 5 | 7 |
| `attendance_history` | 0 | 0 | 6 | 6 |
| `internal_marks` | 1 | 2 | 3 | 6 |
| `internal_marks_detail` | 0 | 0 | 6 | 6 |
| `fees` | 1 | 3 | 3 | 7 |
| `hostel_fees` | 0 | 0 | 2 | 2 |
| `results` | 1 | 3 | 2 | 6 |
| `marks_details` | 0 | 4 | 0 | 4 |
| `revaluation_details` | 0 | 4 | 0 | 4 |
| `admit_card` | 1 | 2 | 2 | 5 |
| `exam_schedule` | 2 | 0 | 2 | 4 |
| `exam_registration` | 1 | 3 | 1 | 5 |
| `course_registered` | 2 | 2 | 1 | 5 |
| `feedback` | 0 | 0 | 4 | 4 |
| `holidays` | 1 | 1 | 2 | 4 |
| `mentor` | 0 | 2 | 3 | 5 |
| `placement` | 2 | 0 | 2 | 4 |
| `student_detail` | 0 | 1 | 4 | 5 |
| `od_records` | 0 | 0 | 4 | 4 |
| `grievance_history` | 0 | 0 | 4 | 4 |
| `disciplinary` | 0 | 4 | 0 | 4 |
| `assignments` | 2 | 0 | 2 | 4 |
| `notices` | 1 | 3 | 2 | 6 |
| `profile` | 0 | 1 | 4 | 5 |
| Login | 9 | 1 | 12 | 22 |
| **Total** | **26** | **45** | **90** | **161** |

Payment is never in scope anywhere below: fee figures are read-only
display, payment pages are never navigated/captured, and no checkbox here
authorises capturing one. Personal details are never recorded: captures
must be redacted (name/PRN/marks/fees replaced) before entering the repo.

## Cross-cutting assumptions (apply to nearly every parser) — 22DEC: 0 ticked / 4 contradicted / 8 unverified

| ☐ Assumption | Evidence needed | Risk if wrong |
|---|---|---|
| - [ ] **CONTRADICTED — parser-fix pending** — Real pages are server-rendered HTML tables/label-value blocks in one response body (not JSON/XHR, not JS-rendered, not paginated via postback) | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Notice/News auto-modal is an iframe grid, 1 entry/page — not everything is one body / unpaginated. Parser-fix pending: modal+pagination handling. Capture still needed: per-page response type/XHR vs initial HTML. Original evidence needed: Per page: response content type + whether data is in initial HTML or an XHR; pager presence | drift mostly; 🔴 SILENT if page 1 of a pager parses as the whole list |
| - [ ] **UNVERIFIED** — ASP.NET WebForms shape: `ctl00_ContentPlaceHolder1_…` id prefixes, `__VIEWSTATE`-style hidden fields, GridView/ListView tables | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Analysis names no ids/hidden fields. Capture needed: one real page's id attributes + hidden input names only (values redacted). Original evidence needed: One real page's id attributes + hidden inputs (names only, values redacted) | drift (id-anchored parsers), 🔴 SILENT where id preference picks the wrong table |
| - [ ] **UNVERIFIED** — A body containing the literal text `MOCK FIXTURE` is a fixture, never real ERP text; real bodies never contain `data-mock-row` attributes | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** No evidence either way in analysis. Capture needed: confirm marker absent on real pages; remove mock fallback before ship regardless. Original evidence needed: Confirm no ERP page prints that string (trivially true, but the fallback must be removed before ship regardless) | 🔴 SILENT: real page containing the marker would parse through invented mock extraction |
| - [ ] **UNVERIFIED** — Session expiry returns the login page (password field present) rather than 401/403/redirect-to-login with a different shape | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** No expiry observed. Capture needed: expiry signal shape (login bounce vs 401/403) from a naturally expired session, never by probing. Original evidence needed: Expiry signal capture (`ERP-MECHANICS.md` §1.7, still open) | 🔴 SILENT if an expired-session page anchors some parser's generic header rule and caches junk/empty |
| - [ ] **CONTRADICTED — parser-fix pending** — Student Complete Detail: search step exists before tabs (search field/button, results row to click), then 13 tabs with the exact labels in `pagespec::STUDENT_COMPLETE_DETAIL_TABS` | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Tabs are 11, exact order Personal|Parents|Fees|Course Registered|Attendance|Address|Result|Previous Education|Educational Gap|Internal Marks|Mentor-Mentee — not 13. Parser-fix pending: pagespec tab list. Capture still needed: search step before tabs + all-panes vs per-tab fragment. Original evidence needed: Search form fields + tab label list verbatim + whether tab content is all-in-one-body or per-tab postback/fragment | drift; 🔴 SILENT for `mentor`/`student_detail` if all panes ride in one body and pane-slicing guesses wrong (cross-tab leak into cache) |
| - [ ] **CONTRADICTED — parser-fix pending** — Menu labels in `pagespec` are verbatim (`EXAM REGISTRATION` all-caps, `OD Apply`, `Student Feedback Form`, `Grievance Redressal`, `Admit Card`, `Student Information`) and hrefs are session-encrypted per session | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Menu is Academic>Student Related 20 items + Examination>Student Related 5 items; labels include ADMIT CARD (caps), OD Apply by Student, Feedback Submission, Grievance Redressal>Transaction; no Student Information / Student Feedback Form label. Session-encrypted URLs confirmed. Parser-fix pending: pagespec labels. Capture still needed: verbatim label list per section (hrefs never recorded). Original evidence needed: Menu HTML label list from one session (hrefs themselves never recorded) | drift (label→href discovery fails loudly) |
| - [ ] **UNVERIFIED** — Every request builder still returns `ReconPending`; no page's request mechanics (form fields, popup endpoint, toggle post, `__EVENTTARGET` shape) are known | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Analysis gives navigation labels/controls only, no request mechanics. Capture needed per page: method, form field names, popup/toggle post shape. Original evidence needed: Per page: method + form fields + popup/toggle mechanics | Not a data risk yet — blocks all real fetching; guessing here would be 🔴 SILENT (wrong semester/student scope) |
| - [x] **CONFIRMED in part — FIX H (23 Dec 2026, 12:44 IST, browser-proven; SEMESTER-SYSTEM-FIX-H-23DEC.md governs)** — No global semester picker; current Sem III fixed text; session DECEMBER 2026 with MAY 2026 / DECEMBER 2025 also offered; attendance dropdown III with I, II also offered; results radios I, II; course/fees/marks/dashboard no picker; CGPA printed 8.17 in that check. Vitap Mate picker model retired for MITAOE — direct entry, mirror only per-page ERP controls. Payment page not used. | **Still capture-needed:** postback/request shape + markup ids for changing the attendance dropdown / results radios / session option, and rollover behaviour. Existence, option lists and picker-free pages above are proven; mechanics are not. Original evidence needed: Toggle/control markup on each page that has one | 🔴 SILENT: rows cached under the wrong semester identity if a synthesised picker identity is used instead of printed labels |
| - [ ] **CONTRADICTED — parser-fix pending** — Empty grids print a "no records"-style row (wording guessed per parser below) or a header-only table | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Empty states are three shapes: headers-only table, literal 'No records to display', headings with no table (Mentor). Parser-fix pending: third shape. Capture still needed: empty shape per page that is currently populated. Original evidence needed: Empty-state capture per page (several are legitimately empty right now — capture before they fill) | 🔴 SILENT if unrecognised empty wording parses as a data row, or a real row is eaten as an empty marker |
| - [ ] **UNVERIFIED** — Dates print in a parseable shape (`dd/mm/yyyy`, `dd-Mon-yyyy`, ISO…) and money as Indian-grouped rupees with `.00` | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Only decimal amount shape seen (fees outstanding printed with .00). Capture needed: one printed date + one grouped amount per page that has them (values redacted). Original evidence needed: One printed date + one printed amount per page that has them | 🔴 SILENT: day/month swap, paise mis-scale |
| - [ ] **UNVERIFIED** — Header cells are `<th>` (or a first `<tr>` of `<td>`) with the header text as the cell's whole visible text (no nested sort links/icons splitting it) | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** No header-row HTML in analysis. Capture needed: header row HTML of one grid per page. Original evidence needed: Header row HTML of one grid per page | drift mostly; 🔴 SILENT if a sort-link header still matches a synonym for a different column |
| - [ ] **UNVERIFIED** — No grid is split across multiple tables (theory/lab, semester-wise) unless the parser explicitly handles a second anchored table | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Dashboard alone has many widget tables; per-page table counts elsewhere unproven. Capture needed: table count/order per page, esp. split theory/lab grids. Original evidence needed: Table count per page | 🔴 SILENT: second table's rows silently dropped (only first anchored table read in most parsers) |


## 1. `dashboard` — PARTIALLY REAL-VERIFIED — 22DEC: 1 ticked / 3 contradicted / 2 unverified

Real-verified: attendance overall 89.23%, assignments 0, notices 2;
Today's/Class Time Table headers only, zero rows; no separate Time Table
menu (`ERP-REAL-CHECK-2026-12-22.md` §1). Recon-column: widget list +
Today (Slot, CCode), Class (Mon–Sat slot+code), per-subject attendance
(Subject, Lectures present/total, %), Exam Time Table columns, Placement
columns, Holiday List, Notice/News + View Attachment, Institute Details,
Announcement, Notifications (`ERP-DATA-LAYER.md` Dashboard widgets).

| ☐ Assumption | Evidence needed | Risk if wrong |
|---|---|---|
| - [ ] **CONTRADICTED — parser-fix pending** — Widget headings print exactly as guessed anchor phrases: `Today's Time Table`/`Todays…`/`Today Time Table`, `Class Time Table`, `Exam Time Table`, `Institute Details`, `Attendance Per Subject`/`Subject Wise Attendance`/`Attendance By Subject`, `Placement Scheduled`, `Holiday List`, `Notice/News`→normalised `notice news`, `Announcement(s)`, `Notification(s)`, `Assignments`, `Overall Attendance`/`Attendance` (heading = whole line, ≤48 chars for counter widgets, optional bare count badge / date suffix) | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Real widget order/names: Institute Details, Attendance, Assignments, Announcement, Notifications, Today's Time Table, Class Time Table, Attendance, Exam Time Table, Placement Details, Holiday Details, Notice/News — not Placement Scheduled/Holiday List/Attendance Per Subject. Parser-fix pending: anchors. Original evidence needed: Dashboard HTML: every widget heading's exact text + surrounding tag/class | drift for a missed widget; 🔴 SILENT if `Attendance` anchors the per-subject widget (or vice versa) and the wrong % becomes "overall" |
| - [x] **CONFIRMED** — Overall % and assignments count sit on/near their label line (`Attendance 89.23%`, `Assignments 0` shapes) | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Analysis: Attendance widget prints overall % and Assignments prints 0 adjacent to labels. Capture still needed: label/value node relationship in DOM. Original evidence needed: Counter widget HTML (label + value node relationship) | 🔴 SILENT: neighbouring widget's number borrowed as attendance/assignments |
| - [ ] **UNVERIFIED** — Widgets are sequential sections in one body, each widget's table/list lies between its heading and the next heading (section slicing by heading position) | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Widget order confirmed; DOM section-slicing unproven. Capture needed: dashboard DOM order/portlet structure. Original evidence needed: Dashboard DOM order + whether widgets are separate portlets/tables | 🔴 SILENT: rows attributed to the wrong widget (e.g. exam rows as class timetable) |
| - [ ] **UNVERIFIED** — Per-subject attendance widget columns are Subject / present-total / % under guessed synonyms, present/total prints as `116/130`-style combined cell | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Headers confirmed [Subject|Lectures|%], 1 combined row; Lectures cell shape not recorded. Capture needed: that widget's data-row cell shapes. Original evidence needed: That widget's header row + one data row shape | 🔴 SILENT: present and total swapped, or % read as a count |
| - [ ] **CONTRADICTED — parser-fix pending** — Institute Details is label/value pairs; Announcement/Notifications rows share the Notice row shape (title line, date somewhere, View Attachment) | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Institute Details is label/value, but Announcement is a count, Notifications is 'No records to display', Notice/News is article blocks — they do not share one row shape. Parser-fix pending. Original evidence needed: Both widgets' HTML | 🔴 SILENT: announcement text cached as notices or dropped |
| - [ ] **CONTRADICTED — parser-fix pending** — Empty-widget wording is one of the guessed markers (`no notices`, `no notice`, …) or header-only table | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Real empty wording is 'No records to display' (Notifications/Holiday) plus headers-only tables (Today/Placement) — guessed marker list misses it. Parser-fix pending. Original evidence needed: Empty widget HTML (timetable widgets are empty now — capture this state) | 🔴 SILENT: empty-state line cached as a notice/holiday title |

## 2. `timetable` — PARTIALLY REAL-VERIFIED (empty state only) — 22DEC: 0 ticked / 1 contradicted / 4 unverified

Real-verified: no Time Table menu; dashboard Today's/Class widgets
headers-only with zero rows; empty slot list is legitimate
(`LegitimatelyEmpty`). Recon-column: slot + course code only, no
faculty/room/name anywhere.

| ☐ Assumption | Evidence needed | Risk if wrong |
|---|---|---|
| - [ ] **CONTRADICTED — parser-fix pending** — Populated Class Time Table is a table anchored by Day / Slot / Course-code headers (synonyms guessed: `days/weekday(s)`, `timeslot/slottime/time/timing(s)/classtime/lecturetime/period/lecture/slotno/slotnumber`, `coursecode/ccode/subjectcode/papercode/course/subject`) — or a Mon–Sat grid with days as columns and slots as rows, which this anchor does **not** model | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Populated Class Time Table is a filled grid: headers [Time|Day|Monday..Saturday], 7 time-slot rows, course codes filled — the Day/Slot/Code anchor does not model it. Parser-fix pending: weekday-grid model. My Time Table page shape still UNVERIFIED (see capture list). Original evidence needed: A populated timetable (another semester/student state, or wait until rows appear): full grid shape, day axis, slot axis | 🔴 SILENT: grid transposed (day↔slot swapped) or only one day's column read as the whole week |
| - [ ] **UNVERIFIED** — Slot labels are time ranges (`09:00-10:00`) from which start/end minutes derive, not named slots (`Slot 1`, `P1`) | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** 7 time-slot rows seen, Time cell labels not recorded. Capture needed: printed Time labels verbatim. Original evidence needed: Printed slot labels | 🔴 SILENT: wrong class times shown; named slots silently lose start/end |
| - [ ] **UNVERIFIED** — Cell content is the bare course code (digits+T/L), not `CODE - Name` or code+faculty text | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Cells contain course codes; exact cell text (bare code vs code+name/faculty) not recorded. Capture needed: one populated cell verbatim (code redacted if needed). Original evidence needed: One populated cell verbatim | 🔴 SILENT: join to course name fails / faculty text cached as code |
| - [ ] **UNVERIFIED** — Heading prints `Class Time Table`/`Class Timetable` as a standalone line; empty rows print guessed markers (`no timetable`, `no classes`, `not available`, …) | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Heading 'Class Time Table' confirmed and now populated; Today's widget headers [Slot|CCode] 0 rows. Capture needed: empty-state HTML for both widgets. Original evidence needed: Widget heading + empty-state HTML (capturable now) | drift; 🔴 SILENT if empty marker row becomes a slot |
| - [ ] **UNVERIFIED** — Semester/session are not printed near the widget (parser leaves both `None`) | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Analysis does not state absence of term chrome. Capture needed: widget chrome HTML. Original evidence needed: Widget chrome HTML | 🔴 SILENT: timetable cached without term identity, stale week shown as current |

## 3. `attendance` — PARTIALLY REAL-VERIFIED (closest to verified) — 22DEC: 1 ticked / 1 contradicted / 5 unverified

Real-verified: summary 5×2 label/value (`Total Classes`/`Present`/`Absent`/
`OD`/`Total Attendance (%)`), Sem III 130/116/14/0/89.23%; subject table in
ListView `lvAttendanceDetails`, 8 columns `Course Code` (link `lnkccode`)/
`Course Name`/`Subject Type`/`Total Classes`/`Total Present`/`Total Absent`/
`Total OD`/`Total Attendance(%)` (no space); 7 subjects; `ENVORONMENTAL
SCIENCE` verbatim; T/L suffix is identity. Route: Student Complete Detail
search + Attendance Details tab.

| ☐ Assumption | Evidence needed | Risk if wrong |
|---|---|---|
| - [ ] **UNVERIFIED** — Summary block is label/value cell pairs in that order/shape on every semester (not only Sem III), and summary labels never collide with subject-table headers during anchoring | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Sem III summary label/value confirmed (Total Classes/Present/Absent/OD/%); other semesters + anchor collision unproven. Capture needed: summary block HTML + a second semester. Original evidence needed: Summary block HTML + a second semester's tab | 🔴 SILENT: summary read from subject row (or vice versa) ⇒ wrong headline % |
| - [ ] **UNVERIFIED** — `lvAttendanceDetails`/`lnkccode` id segments are stable across sessions/semesters (only the `ctl00_…` prefix varies) | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** First cell is a LINK (course code); id segments not in analysis. Capture needed: id attributes from a second session. Dual-shape note: earlier 8-col shape vs new 9-col tab shape — verify which page (Attendance Details tab vs Student Attendance Details menu page) each belongs to. Original evidence needed: Id attributes from a second session | drift (parser requires ListView + link cells) |
| - [ ] **CONTRADICTED — parser-fix pending** — Subject Type prints `Theory`/`Lab` verbatim; counts are plain integers; % prints with/without `%` sign consistently | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** New tab shape headers [Course Code|Course Name|Component|Course Type|Faculty Name|Total Classes|Present|Absent|%], 7 rows — no Subject Type/Total Present/Total OD headers; earlier check recorded a different 8-col shape. Dual shapes: parser-fix pending to handle both, verify real page. Capture still needed: Component/Course Type values. Original evidence needed: One row's cell texts | 🔴 SILENT: type misread breaks T/L twin distinction in UI joins |
| - [x] **CONFIRMED** — Semester/session toggle markup (parser currently leaves both `None` on real path) and which semester the tab defaults to | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Controls confirmed: Attendance Type radios [Semester checked|Session], Semester combobox = III (default). Capture still needed: toggle markup ids for request building. Original evidence needed: Toggle HTML + default selection | 🔴 SILENT: attendance cached under wrong/no term; planner maths on wrong semester |
| - [ ] **UNVERIFIED** — Whether ERP % counts OD as present (116/130 = 89.23% with OD 0 proves nothing) | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** OD is 0 in analysis, proves nothing. Capture needed: a semester/subject with OD>0, printed % vs present/total. Original evidence needed: A semester/subject with OD > 0: printed % vs present/total and (present+OD)/total | 🔴 SILENT: app-side 75% planner disagrees with ERP detention reality |
| - [ ] **UNVERIFIED** — Empty/new-semester state: header-only table vs no-records row wording; footer/total row presence (a total row must not parse as a subject) | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Populated 7 rows; empty state and footer/total row not recorded. Capture needed: empty tab + footer check. Original evidence needed: Empty tab capture; check for `<tfoot>`/total row in current HTML | 🔴 SILENT: total row cached as an 8th subject, double-counting |
| - [ ] **UNVERIFIED** — Course-code click (`lnkccode`) is a postback/popup whose mechanics reach the date-wise grid (see `attendance_history`) | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Course-code LINK confirmed; click mechanics not captured. Capture needed: popup/postback request shape + how course identity is carried. Original evidence needed: Click request shape (endpoint, event target/argument, course identity carried how) | Blocks popup fetch; guessing = 🔴 SILENT wrong-course history |

## 4. `attendance_history` — UNVERIFIED (recon-column only) — 22DEC: 0 ticked / 0 contradicted / 6 unverified

Recon-column: course-code click popup, Date / Slot+type / Status
(PRESENT/ABSENT/OD) (`ERP-DATA-LAYER.md` verified-columns paragraph).
No HTML captured.

| ☐ Assumption | Evidence needed | Risk if wrong |
|---|---|---|
| - [ ] **UNVERIFIED** — Popup is an HTML table (not JSON, not a new page, not a modal iframe) with header row naming Date + Slot/Time + Status under guessed synonyms | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Popup not opened in analysis. Capture needed: popup response body shape for one course (table vs JSON vs iframe). Original evidence needed: Popup response body shape for one course | drift |
| - [ ] **UNVERIFIED** — Status vocabulary is exactly `PRESENT`/`ABSENT`/`OD` (not `P`/`A`, `Present`/`Absent` mixed case handled, no `Leave`/`Holiday`/`Cancelled` states) | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: distinct status values in a real popup. Original evidence needed: Distinct status values in a real popup | 🔴 SILENT: unknown status coerced/dropped ⇒ wrong present count reconstruction |
| - [ ] **UNVERIFIED** — Slot cell carries slot+type combined (`09:00 Theory`-style) or a separate Type column exists (guessed type words: theory/lab/practical/tutorial/lecture/seminar/workshop) | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: popup header row + one row verbatim (slot/type shape). Original evidence needed: Header row + one row verbatim | 🔴 SILENT: theory/lab sessions merged, per-type attendance wrong |
| - [ ] **UNVERIFIED** — Popup prints the course code somewhere readable (explicit `Course Code:`/`Subject Code:` label, `Course: CODE - Name` line, `CODE - Name` heading, or `course_code`/`data-course-code` attribute) — parser fails loudly if it prints none | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: popup heading/labels/attributes naming the course. Original evidence needed: Popup heading/labels/attributes | drift by design; fix needs signature change to carry requested code |
| - [ ] **UNVERIFIED** — Date format + one row per session (not one row per day with multiple slots packed) | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: date cell shape + row grain vs subject total. Original evidence needed: Date cell shape; row grain vs subject total count | 🔴 SILENT: calendar view misplaces sessions |
| - [ ] **UNVERIFIED** — Empty popup wording / header-only shape for a course with no sessions yet | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: empty popup shape for a course with no sessions. Original evidence needed: Empty popup capture | 🔴 SILENT if marker row becomes a session |

## 5. `internal_marks` — PARTIALLY REAL-VERIFIED — 22DEC: 1 ticked / 2 contradicted / 3 unverified

Real-verified: DEC 2026 tab, 9 subjects, obtained only 20–24, **max not
printed**; theory codes present that attendance lacks; full-code identity.
Route: Student Complete Detail search + Internal Marks tab.

| ☐ Assumption | Evidence needed | Risk if wrong |
|---|---|---|
| - [ ] **CONTRADICTED — parser-fix pending** — Exact header texts: code column header contains `code`; obtained column header matches tier guesses (`obtained`, else `internal…marks`, else any `marks` not containing `max`/`out of`/`maximum`); name column is a subject/course/paper header preferring `name`/`title` | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Real headers [Show|SESSION NAME|COURSE NAME|Internal Mark], 9 rows, course-code LINK under Show — no code header; earlier check recorded a different shape/marks range. Dual shapes: parser-fix pending, verify which shape app uses. Original evidence needed: Header row verbatim | 🔴 SILENT: a `Total Marks`-style column (if one appears) read as obtained; name column swapped with code |
| - [ ] **UNVERIFIED** — One row per subject, obtained is a plain number; unposted prints guessed placeholders (`na`, `n/a`, `not posted`, `not available`, blank) ⇒ `None`, distinct from posted 0 | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Obtained values are plain numbers; unposted placeholder never seen. Capture needed: an unposted subject cell. Original evidence needed: Cell shapes incl. an unposted subject | 🔴 SILENT: unposted shown as 0 (student thinks they scored zero) |
| - [x] **CONFIRMED** — No total/grand-total footer row, or it prints `total`/`grand total` wording the parser skips | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Analysis: no summary on Internal Marks tab. Capture still needed: footer HTML to rule out a total row. Original evidence needed: Table footer HTML | 🔴 SILENT: total row cached as a 10th subject |
| - [ ] **CONTRADICTED — parser-fix pending** — Tab heading/semester label (`Internal Marks DEC 2026` shape) — parser trusts no semester/session label and leaves both `None` | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Session DECEMBER 2026 is printed — term identity is available, parser leaving it None is wrong. Parser-fix pending: capture session label. Original evidence needed: Heading + any semester selector HTML | 🔴 SILENT: marks cached without term; next semester overwrites/compares wrongly |
| - [ ] **UNVERIFIED** — Empty state wording (`no record`/`no data`/`not found` guesses) or header-only | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Tab populated. Capture needed: empty/new-semester tab shape. Original evidence needed: Empty tab capture (new semester) | drift / 🔴 SILENT marker-as-row |
| - [ ] **UNVERIFIED** — Row click/popup mechanics to component detail exist per course (see `internal_marks_detail`) | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** First-cell LINK confirmed; detail popup mechanics not captured. Capture needed: click request shape. Original evidence needed: Click request shape | Blocks detail fetch |

## 6. `internal_marks_detail` — UNVERIFIED (recon-column only) — 22DEC: 0 ticked / 0 contradicted / 6 unverified

Recon-column: component popup Assessment Type / Obtained / Max. Note the
tension: the tab prints no maximum anywhere, so whether the popup prints
Max is itself unconfirmed.

| ☐ Assumption | Evidence needed | Risk if wrong |
|---|---|---|
| - [ ] **UNVERIFIED** — Popup exists as HTML table anchored by an `assessment`/`component` header + `obtained` header (synonym tiers guessed as in `internal_marks`) | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Popup not opened. Capture needed: popup body for one course. Original evidence needed: Popup body for one course | drift |
| - [ ] **UNVERIFIED** — Max column exists (`max`/`maximum marks`/`out of` guesses) — or does not, in which case max stays `None` everywhere and percent is never computed | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Tab prints no maximum; popup Max existence unconfirmed. Capture needed: popup header row verbatim — never invent a max. Original evidence needed: Header row verbatim | 🔴 SILENT: invented/assumed max ⇒ wrong percentages (the exact failure the real check warned against) |
| - [ ] **UNVERIFIED** — Assessment-type vocabulary (IA/MSE/ESE/assignment/quiz…?) is free text carried verbatim; one row per component; no subtotal rows except guessed `total`/`grand total` skips | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: distinct assessment labels + footer shape. Original evidence needed: Distinct assessment labels + footer shape | 🔴 SILENT: subtotal double-counted as a component |
| - [ ] **UNVERIFIED** — Popup prints course identity (`Course/Subject/Paper Code` label or a code column agreeing on every row) and optionally course name label | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: popup heading/labels naming course identity. Original evidence needed: Popup heading/labels | drift by design if absent |
| - [ ] **UNVERIFIED** — Obtained placeholders: `na`/`n/a`/`not posted`/`not available`/`absent`/`ab`/blank ⇒ `None` (absent ≠ 0) | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: unposted/absent component cell shape. Original evidence needed: Unposted/absent component cell | 🔴 SILENT: absent shown as 0 or vice versa |
| - [ ] **UNVERIFIED** — Empty popup wording (`no record`/`no data`/`not found`) | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: empty popup shape. Original evidence needed: Empty popup capture | drift / marker-as-row |

## 7. `fees` — PARTIALLY REAL-VERIFIED (read-only, payment never) — 22DEC: 1 ticked / 3 contradicted / 3 unverified

Real-verified: columns Applied/Paid/Excess/Outstanding Amount, no
Total/Paid/Balance summary, all Outstanding 0. Route: Student Complete
Detail search + Fees Details tab.

| ☐ Assumption | Evidence needed | Risk if wrong |
|---|---|---|
| - [ ] **CONTRADICTED — parser-fix pending** — Exact header texts contain `applied`/`paid`/`excess`/`outstanding` as substrings and no other column also contains them (e.g. `Paid Date`, `Amount Paid` duplicates) — first match wins per column | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Real headers [Academic Year|Semester|Fees Type|Receipt Date|Receipt No|Actual Fees|Paid|Fees Outstanding|Excess Fees|Cancelled], 6 rows — no Applied column; earlier check recorded Applied/Paid/Excess/Outstanding shape. Dual shapes: parser-fix pending to handle both. Original evidence needed: Header row verbatim, all columns incl. dropped ones | 🔴 SILENT: wrong column read as Paid/Outstanding ⇒ wrong money shown (highest-stakes silent risk in the app) |
| - [ ] **CONTRADICTED — parser-fix pending** — Row grain: one row per fee head/category/year/semester; category header guessed (`category`/`particular`/`feehead`/`description`/`fee` without `amount`), year/semester headers guessed (`year`, `semester`/`sem`) | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Row grain is receipt rows (Fees Type/Receipt Date/Receipt No), not fee-head category rows. Parser-fix pending. Original evidence needed: Full header row + row count vs fee heads | 🔴 SILENT: rows mislabelled/duplicated; derived outstanding sum double-counts a total row |
| - [x] **CONFIRMED** — No total/grand-total footer row, or it is recognisable (`total`/`grandtotal`/`totalamount` filler guesses) and excluded from the derived outstanding sum | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Analysis: no summary block on Fees Details tab. Capture still needed: footer HTML to rule out a total row. Original evidence needed: Table footer HTML | 🔴 SILENT: outstanding doubled |
| - [ ] **UNVERIFIED** — Money prints as Indian-grouped rupees (`1,10,000.00`, optional `₹`), `-`/`Nil` = zero, no paise-only or `Rs.` shapes, never negative (negative = drift by design) | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Decimal .00 shape seen; Indian grouping/Nil/non-zero shapes not recorded. Capture needed: amount cell shapes incl. non-zero Outstanding and Excess>0 (values redacted). Original evidence needed: Amount cell shapes incl. a non-zero Outstanding and an Excess > 0 row | 🔴 SILENT: paise mis-scale (×100 / ÷100) |
| - [ ] **UNVERIFIED** — Instalment schedule (Due Date / Fine / Amount Due second table, header synonyms guessed: `duedate`, `installment`/`instalment`, `fine`/`latefee`, `amountdue`/`dueamount`/`payable`/…) prints on this tab — recon left open whether it only exists on the out-of-scope payment page | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** No instalment table described on the tab; absence in full HTML unproven. Capture needed: Fees Details tab full structure only — payment page is never captured. Original evidence needed: Fees tab full HTML: second table present or absent. **Do not capture the payment page to answer this** | 🔴 SILENT if a look-alike table (receipts?) anchors as instalments; honest degradation if absent |
| - [ ] **CONTRADICTED — parser-fix pending** — Receipt rows/columns on the read tab: existence and shape unknown; parser drops unmapped columns | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Receipt columns exist: Receipt Date, Receipt No (LINK), Cancelled. Parser-fix pending: map/drop them deliberately, not by accident. Original evidence needed: Full tab HTML | 🔴 SILENT: receipt amount column matching `paid` substring (see first row) |
| - [ ] **UNVERIFIED** — Empty/zero state: rows with all-zero amounts vs no-records wording | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Rows exist with zero outstanding on last row; empty state unseen. Capture needed: empty/new-student tab shape. Original evidence needed: New-student/empty tab shape | 🔴 SILENT: "no fees" shown when rows exist, or vice versa |

## 8. `hostel_fees` — UNVERIFIED, DISABLED (decision flag only) — 22DEC: 0 ticked / 0 contradicted / 2 unverified

Real-verified: nothing. Its only recon source was the Online Payment
Hostel menu item, which is out of scope; page spec stays disabled.
Re-enabling is Kunal's decision — never done silently, never routed
through a payment page.

| ☐ Assumption | Evidence needed | Risk if wrong |
|---|---|---|
| - [ ] **UNVERIFIED** — A non-payment read page prints hostel Applied/Paid/Excess/Outstanding at all (parser reuses the academic `fees` shape wholesale, instalment table included) | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** No non-payment hostel read page in analysis (menu lists Online Payment only). Capture needed: only a named non-payment read source if one exists — payment page never captured; stays disabled. Original evidence needed: A verified read-only hostel source named by structure analysis — **not** the payment page | 🔴 SILENT if ever enabled on the academic shape and hostel figures differ in grain/columns |
| - [ ] **UNVERIFIED** — Hostel ledger is separate from academic (not rows inside the Fees Details tab) | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Fees tab row categories not recorded. Capture needed: Fees Type values (labels only) to see if hostel rows sit inside academic fees. Original evidence needed: Fees tab row categories | 🔴 SILENT: hostel rows double-shown or hidden inside academic fees |


## 9. `results` — UNVERIFIED (tab empty at recon and at real check) — 22DEC: 1 ticked / 3 contradicted / 2 unverified

Recon: Result Details tab exists, empty both times; SGPA/grade schema
entirely unverified, shape provisional.

| ☐ Assumption | Evidence needed | Risk if wrong |
|---|---|---|
| - [ ] **CONTRADICTED — parser-fix pending** — Anchor: code column + (`grade`/`grade points` column, or `credits` + `total`/`obtained` marks column) — header synonym tiers guessed (`code`, `credit(s)`, `point(s)`, `grade point`, `total marks`, `internal`/`external`/`max` recognised-but-dropped, name via subject/course/paper/title) | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Real headers [Show|Session|Section|Registered Courses|Failed Courses|Registered Credits|Earned Credits|SGPA|CGPA|Result Date], 1 summary row/semester, Show cell empty — no code/grade course rows. Parser-fix pending: semester-summary model. Original evidence needed: First non-empty Result Details header row verbatim | drift until then; 🔴 SILENT if it anchors Course Registered/Internal Marks shape on a wrong-tab body and files those rows as results |
| - [ ] **CONTRADICTED — parser-fix pending** — Grade vocabulary/scale (letter grades? grade points numeric range?) and credits numeric shape — parser assumes no scale/cap | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** No grade column at all; credits print as integers. Parser-fix pending. Original evidence needed: One populated row's grade/points/credits cells | 🔴 SILENT: grade-points read as credits or vice versa |
| - [x] **CONFIRMED** — SGPA/CGPA print as labelled figures in one of four guessed shapes (label/value row, `SGPA \ | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** SGPA/CGPA print as header columns with value row beneath — that guessed shape is the real one. Parser anchor still needs the fix above. Original evidence needed: CGPA` summary header + value row, footer row, inline `SGPA : 8.75`) and are never derived | Summary block HTML of a declared result | 🔴 SILENT: wrong SGPA headline (or a semester SGPA read as CGPA) |
| - [ ] **CONTRADICTED — parser-fix pending** — Semester/session print as label/value rows (`academic session` guess included), not only in a heading/selector | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Term is Semester/Year radios [I|II] + Session column, table appears after radio select — not label/value rows. Parser-fix pending. Original evidence needed: Term label HTML | 🔴 SILENT: result cached under wrong semester |
| - [ ] **UNVERIFIED** — Empty state: anchored header with no rows, or page-level marker (`no record`/`no data`/`not found`/`not declared`/`not published`/`no result` guesses) beside a `result` heading/id/class | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Now populated for Sem I/II. Capture needed: pre-select state + a semester with no result declared. Original evidence needed: Current empty tab HTML (capturable now) | 🔴 SILENT: "not declared" shown after declaration if marker wording overlaps a populated page |
| - [ ] **UNVERIFIED** — Placeholder cells (`na`/`n/a`/`not declared`/`not available`) ⇒ absent, not zero | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** No withheld/backlog row seen. Capture needed: placeholder cell shape if one ever prints. Original evidence needed: Withheld/backlog subject row | 🔴 SILENT: withheld subject shown as failed/zero |

## 10. `marks_details` — UNVERIFIED (tab empty at recon) — 22DEC: 0 ticked / 4 contradicted / 0 unverified

Recon: Marks Details tab exists, empty; schema unverified; generic rows.

| ☐ Assumption | Evidence needed | Risk if wrong |
|---|---|---|
| - [ ] **CONTRADICTED — parser-fix pending** — Anchor: subject-grain header (subject/course/paper/assessment/component/exam/test) + marks-grain header (marks/obtained/score/grade/percentage/percent/sgpa/cgpa/point(s)/%) in one header row; `Total`/`Result` alone never anchor | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** No Marks Details tab among the real 11 tabs. Parser-fix pending: remove/repoint. Assignment Marks menu page shape is UNVERIFIED — capture needed: its header row. Original evidence needed: First non-empty Marks Details header row | drift; 🔴 SILENT if it anchors the Internal Marks or Results grid on a wrong-tab body |
| - [ ] **CONTRADICTED — parser-fix pending** — Row grain (per subject? per component? per exam?) and whether every printed column should ride verbatim (current design) vs typed columns | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Tab absent; row grain unknown. Capture needed: Assignment Marks page shape before any grain assumption. Original evidence needed: Populated tab shape | 🔴 SILENT: component rows presented as subject totals |
| - [ ] **CONTRADICTED — parser-fix pending** — How Marks Details differs from Internal Marks + Result Details at all (possible overlap/duplicate source) | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Tab absent; Internal Marks and Result Details shapes are now known and distinct. Capture needed: Assignment Marks contents to check overlap. Original evidence needed: Side-by-side tab contents when populated | 🔴 SILENT: same marks shown twice with different values, no way to tell which is authoritative |
| - [ ] **CONTRADICTED — parser-fix pending** — Empty wording (`no record`/`no data`/`no marks`/`no result`/`not found`/`not available`) or header-only; semester/session labels untrusted ⇒ `None` | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Tab absent, so no empty wording exists to capture. Capture needed: Assignment Marks empty/populated shape. Original evidence needed: Current empty tab HTML | drift / marker-as-row |

## 11. `revaluation_details` — UNVERIFIED (generic rows) — 22DEC: 0 ticked / 4 contradicted / 0 unverified

Recon: tab exists; columns unverified. Examination → Revaluation Form is
the write side, never parsed/submitted.

| ☐ Assumption | Evidence needed | Risk if wrong |
|---|---|---|
| - [ ] **CONTRADICTED — parser-fix pending** — Anchor combinations guessed: `revaluation` header beside course/status/marks/applied header, or course/subject beside status/marks/applied-on, or marks beside applied-on (header words: revaluation/course/subject/paper/marks/mark/applied/applicationdate/applydate/submitted/exam/semester/status) | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** No Revaluation tab among the 11; Examination menu is EXAM REGISTRATION|ADMIT CARD|Download Grade Card|Improvement Exam Registration|Student Exam TimeTable. Parser-fix pending: decide source or drop. Original evidence needed: Tab header row verbatim (empty or populated) | drift; 🔴 SILENT if it anchors a neighbouring tab's grid in an all-panes body |
| - [ ] **CONTRADICTED — parser-fix pending** — Status header ends in `Status` (`Revaluation Status`/`Application Status`) and is canonicalised; a payment/fee status is never lifted as the revaluation status | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Tab/page absent in real menu+tabs. Capture needed: only if a revaluation page is found via menu labels — none seen. Original evidence needed: Header row + status vocabulary | 🔴 SILENT: fee-paid status shown as revaluation outcome |
| - [ ] **CONTRADICTED — parser-fix pending** — Write columns are blank/`Action`/`Apply`/`Pay Now`/`Payment`/`Select`/checkbox/edit/delete and are dropped; a printed fee amount (if any) is read-only data carried verbatim | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Tab/page absent. No write columns to strip; parser-fix pending as above. Original evidence needed: Full header row | 🔴 SILENT: apply/pay affordance or amount misfiled (payment itself never acted on) |
| - [ ] **CONTRADICTED — parser-fix pending** — Pager row shape (`page …` guess) and empty wording (`no record`/`no data` family) | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Tab/page absent. No pager/empty shape exists to capture. Original evidence needed: Empty tab + pager HTML if present | 🔴 SILENT: pager parsed as a record, or records beyond page 1 dropped |

## 12. `admit_card` — UNVERIFIED (recon-column: Seat No table, empty) — 22DEC: 1 ticked / 2 contradicted / 2 unverified

Recon: Examination → Admit Card table with Seat No, empty in recon.

| ☐ Assumption | Evidence needed | Risk if wrong |
|---|---|---|
| - [ ] **CONTRADICTED — parser-fix pending** — Header row carries a Seat No column (synonyms guessed: `seatno`/`seatnumber`/`seatnum`/`seat`), course code (`coursecode`/`subjectcode`/`ccode`/`papercode`/`courseid`/`subjectid`), course name (`coursename`/`coursetitle`/`subject(name/title)`/`paper(name)`/`title`), exam (`examname`/`examination(name)`/`examtype`); all other columns ride in `extra` | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Real headers [Session|Registration Type|Semester|Course|Exam Type|Download], 2 rows, heading 'Exam Hall Ticket' — no Seat No, no course code/name columns. Parser-fix pending: session-row model. Original evidence needed: Issued-card header row verbatim (needs an exam cycle) | drift; 🔴 SILENT: seat read from a serial/roll column if real header is outside synonyms but a look-alike matches |
| - [ ] **UNVERIFIED** — Table id suffix names the admit card (`…_gvAdmitCard`, `hallticket` shapes) and breaks ties between multiple Seat-No tables | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Heading confirmed; table id not in analysis. Capture needed: table id attributes. Original evidence needed: Table id attributes | 🔴 SILENT: wrong table's seats cached |
| - [x] **CONFIRMED** — Download/print control exists as a button/link whose id suffix or text says `download`/`print` (+ admit/hall-ticket naming) ⇒ `download_available`; card document itself is a host download | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Download cell is a LINK labelled 'Hall Ticket' on both rows — download_available is real. Document itself not downloaded. Original evidence needed: Control HTML when issued | 🔴 SILENT: "download available" shown when it is not (or hidden when it is) |
| - [ ] **UNVERIFIED** — Empty state wording (`no record`/`no data`/`not issued`/`no admit`/`not available`/`no seat`, mock `no card issued`) or header-only; pager row `page …` shape | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Populated (Sem I + Sem III rows). Capture needed: empty/no-card state shape when it occurs. Original evidence needed: Current empty page HTML (capturable now) | 🔴 SILENT: not-issued state misread once cards issue |
| - [ ] **CONTRADICTED — parser-fix pending** — Personal columns (name/PRN/roll/contact) and payment columns may print and must be dropped — guessed token lists decide what is personal/payment | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Exact header list has no personal/payment columns. Parser-fix pending: drop seat/personal-column assumptions, keep guard only as drift tolerance. Original evidence needed: Header row (names only, no values recorded) | 🔴 SILENT: personal/payment field reaching cache if its header evades the token lists |

## 13. `exam_schedule` — UNVERIFIED (recon-column only) — 22DEC: 2 ticked / 0 contradicted / 2 unverified

Recon-column: dashboard Exam Time Table widget — Date, Slot, CCode,
Course, Semester, Regular/Backlog; no venue/seat.

| ☐ Assumption | Evidence needed | Risk if wrong |
|---|---|---|
| - [x] **CONFIRMED** — Required headers Date + Slot + course-code + Regular/Backlog under guessed synonyms (`examdate`, `examslot`/`time`/`examtime`/`timing(s)`, `ccode`/`coursecode`/`subjectcode`, `regularbacklog`/`backlogregular`/`regbacklog`/`examtype`/`type`); Course (`coursename`/`subject(name)`) and Semester (`sem`) optional | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Dashboard widget headers exact [Exam Date|Slot|CCode|Course|Semester|Regular / Backlog], 4 rows. Note: Student Exam TimeTable menu page shape still UNVERIFIED — capture needed separately. Original evidence needed: Widget header row verbatim (populated or empty) | drift; 🔴 SILENT: `type` header from another widget anchoring wrong table |
| - [x] **CONFIRMED** — Regular/Backlog values print as those words (not `R`/`B`, not separate columns) | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Kind values print as words (Regular seen, Sem III). Capture still needed: a Backlog value. Original evidence needed: One row's kind cell | 🔴 SILENT: backlog paper shown as regular (student misses it) |
| - [ ] **UNVERIFIED** — Date + slot formats (slot = time range? named slot?) and row grain one row per paper | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** 4 rows seen; date/slot cell formats not recorded. Capture needed: date + slot cell shapes. Original evidence needed: Date/slot cell shapes | 🔴 SILENT: wrong exam day/time |
| - [ ] **UNVERIFIED** — Empty widget: header-only vs `no record/data/schedule/timetable` marker row | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Widget populated. Capture needed: empty widget shape when no exams scheduled. Original evidence needed: Current widget HTML | drift / marker-as-row |

## 14. `exam_registration` — UNVERIFIED (recon-column: REGISTERED status) — 22DEC: 1 ticked / 3 contradicted / 1 unverified

Recon: Examination → EXAM REGISTRATION grid, `REGISTERED` status rows;
registering is a write.

| ☐ Assumption | Evidence needed | Risk if wrong |
|---|---|---|
| - [ ] **CONTRADICTED — parser-fix pending** — Anchor: status header (`Status`/`Registration Status`) + course/subject or Regular/Backlog header; code/name/semester headers guessed, everything else (kind included) rides in `extra` verbatim | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Real headers [All|Course Code|Course Name|Credit|Course Type|Exam Type], 13 rows — no Status column. Parser-fix pending: registered state from checked disabled checkbox. Original evidence needed: Grid header row verbatim | drift; 🔴 SILENT: another grid's status column anchored |
| - [ ] **CONTRADICTED — parser-fix pending** — Status vocabulary beyond `REGISTERED` (`NOT REGISTERED` mock guess, pending/approved/rejected?) and `is_registered()` semantics | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** No REGISTERED status text; already-registered is shown by checked DISABLED checkboxes. Parser-fix pending: is_registered semantics. Original evidence needed: Distinct status values | 🔴 SILENT: unregistered paper shown registered (exam-entry risk) |
| - [x] **CONFIRMED** — Regular/Backlog kind column header/value shape (mock attr guesses: `regular-backlog`/`exam-type`/`registration-kind`/`registration-type`/`type`) | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Exam Type header with Regular values confirmed. Capture still needed: a Backlog value. Original evidence needed: Header row + kind cells | 🔴 SILENT: backlog registration invisible |
| - [ ] **CONTRADICTED — parser-fix pending** — Register/select action columns and fee/payment columns exist and are stripped via guessed token lists; semester/session toggle untrusted ⇒ page term `None` | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Select column is 'All' + disabled checkboxes; exact headers have no fee/payment columns. Parser-fix pending. Capture still needed: label/value header contents + any term toggle. Original evidence needed: Full header row + toggle HTML | 🔴 SILENT: payment field cached; wrong-term registrations |
| - [ ] **UNVERIFIED** — Empty grid wording / header-only; pager shape | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Populated 13 rows. Capture needed: empty grid + pager shape. Original evidence needed: Empty grid capture | drift / marker-as-row |

## 15. `course_registered` — UNVERIFIED (recon-column only) — 22DEC: 2 ticked / 2 contradicted / 1 unverified

Recon-column: Code, Name, Credits, Audit/Honor/Backlog flags, Type,
Session, Semester + Registration Slip affordance.

| ☐ Assumption | Evidence needed | Risk if wrong |
|---|---|---|
| - [ ] **CONTRADICTED — parser-fix pending** — Header synonyms guessed: code (`ccode`/`coursecode`/`subjectcode`), name (`course`/`subject`/`title`), `credit(s)`, `audit`, `honor`/`honour`, `backlog`, `type`, `session`/`academicyear`, `semester`/`sem`; anchor = code+name+≥2 others | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Real headers [Course Code|Course Name|Course Credit|Semester|Section|Course Status|Course Type|Exam Type|Registration Type], 13 rows, first cell LINK — no audit/honor/backlog/session headers. Parser-fix pending: exact header set. Original evidence needed: Tab header row verbatim | drift; 🔴 SILENT: Internal Marks/Attendance grid anchoring as course list in all-panes body |
| - [ ] **CONTRADICTED — parser-fix pending** — Flags print as separate Audit/Honor/Backlog columns with Yes/No, ✓/✗, `-` values — or one combined column naming the flag (both guessed) | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** No flag columns; state is Course Status=Registered, Registration Type=Regular. Parser-fix pending. Original evidence needed: Flag columns + value shapes | 🔴 SILENT: backlog/audit course shown as regular (credit maths wrong) |
| - [x] **CONFIRMED** — Credits numeric shape (integer? decimal? `3+1` theory+lab split?) and total-credits footer (`total`/`grandtotal`/`totalcredits` skip guesses) | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Credits are plain integers (1-3, total 22). Capture still needed: footer HTML to see if total prints as a row. Original evidence needed: Credits cells + footer HTML | 🔴 SILENT: wrong credit total, footer cached as a course |
| - [ ] **UNVERIFIED** — Type values (`Theory`/`Lab`/…), code shape digits+T/L stored verbatim | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Course Type values and code shape not recorded. Capture needed: type cells + code shape (redacted). Original evidence needed: Type cells | 🔴 SILENT: T/L twin merge in joins |
| - [x] **CONFIRMED** — Page session/semester from selected dropdown option or `Session :` label, else unanimous rows; Registration Slip control text/id contains `registration slip`/`registration-slip` | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Session DECEMBER 2026 + Semester III rows + 'Registration Slip' button confirmed. Capture still needed: selector/label markup. Original evidence needed: Selector/label/slip-control HTML | 🔴 SILENT: courses cached under wrong term; slip availability wrong |

## 16. `feedback` — UNVERIFIED (generic rows; submit is a write) — 22DEC: 0 ticked / 0 contradicted / 4 unverified

Recon: Academic → Student Feedback Form table; columns unverified beyond
a status column.

| ☐ Assumption | Evidence needed | Risk if wrong |
|---|---|---|
| - [ ] **UNVERIFIED** — Anchor guessed: feedback/status header beside course/subject/faculty header, or course beside faculty (words: status/course/subject/faculty/teacher); possibly two grids (theory/lab) both read | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Menu path Academic>FeedBack>Feedback Submission confirmed; page not opened. Capture needed: page header row(s) verbatim. Original evidence needed: Page header row(s) verbatim | drift; 🔴 SILENT: second grid dropped or a faculty list anchored as feedback rows |
| - [ ] **UNVERIFIED** — Status header ends in `Status` (`Feedback Status`/`Submission Status`) ⇒ canonicalised + lifted; status vocabulary (submitted/pending?) unknown | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: status header + distinct status values. Original evidence needed: Header + distinct status values | 🔴 SILENT: pending feedback shown submitted (deadline risk) |
| - [ ] **UNVERIFIED** — Row cells may contain `<select>` (selected option = value) / `<textarea>` text; blank/`Action` columns are the submit affordance and dropped; no href/hidden field stored | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: one row's cell HTML (select/textarea/action shapes). Original evidence needed: One row's cell HTML | 🔴 SILENT: unselected option or control value cached as the student's answer/status |
| - [ ] **UNVERIFIED** — Empty wording (`no record/data` family) or header-only | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: empty page shape. Original evidence needed: Empty page capture | drift / marker-as-row |

## 17. `holidays` — UNVERIFIED (recon: Holiday List widget exists) — 22DEC: 1 ticked / 1 contradicted / 2 unverified

| ☐ Assumption | Evidence needed | Risk if wrong |
|---|---|---|
| - [ ] **CONTRADICTED — parser-fix pending** — Anchor: holiday-title header (`Holiday`/`Holiday Name`/`Occasion`, or generic `Title`/`Name` only beside a `Day` column) + date header (`Date`/`Holiday Date`); synonyms guessed (`holidayname`/`holidaytitle`/`holidaydescription`/`festival`/`description`, `holidaydate`, day: `weekday`/`dayname`/`holidayday`) | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Holiday Details widget has no table/headers when empty — anchor cannot fire. Parser-fix pending: empty shape. Capture still needed: populated header row. Original evidence needed: Widget header row verbatim | drift; 🔴 SILENT: Notice/News `Title\|Date` table anchoring as holidays (guard exists but is itself a guess) |
| - [ ] **UNVERIFIED** — Date format and Day values verbatim (weekday never derived/corrected) | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: populated date/day cell shapes. Original evidence needed: Date/day cell shapes | 🔴 SILENT: holiday on wrong date in calendar |
| - [ ] **UNVERIFIED** — List scope: full year vs upcoming only; duplicates/order preserved | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: populated row count/scope vs academic calendar. Original evidence needed: Row count vs academic calendar | 🔴 SILENT: past holidays presented as upcoming |
| - [x] **CONFIRMED** — Empty wording or header-only | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Empty state confirmed: 'No records to display', no table. Original evidence needed: Empty widget capture | drift / marker-as-row |

## 18. `mentor` — UNVERIFIED (tab exists; columns unverified) — 22DEC: 0 ticked / 2 contradicted / 3 unverified

Recon: Mentor-Mentee tab exists; generic sections; mentor name lifted
only from a plainly labelled field.

| ☐ Assumption | Evidence needed | Risk if wrong |
|---|---|---|
| - [ ] **UNVERIFIED** — Tab pane discovery: visible `Mentor-Mentee` label (hyphen/spacing variants) references its pane via `href="#…"`/`data-target`/`aria-controls`, or the fetch returns just the fragment with the label as heading; other tabs' panes may ride in the same body and must not leak | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Tab label Mentor-Mentee confirmed in 11; pane DOM unproven. Capture needed: tab strip + pane structure (ids/classes, all-panes vs fragment). Original evidence needed: Tab strip + pane HTML structure (ids/classes, all-panes vs fragment) | 🔴 SILENT: another tab's fields (fees/personal) cached as mentor data — privacy-grade leak |
| - [ ] **CONTRADICTED — parser-fix pending** — Field shapes guessed: label/value table rows (incl. two pairs per row, header grids), `dt`/`dd`, form label + readonly input/select/textarea, `Label: Value` blocks | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Current pane: session combobox, headings [Counselling Details|Attendance Details], legend, no data table, 0 rows — no label/value fields. Parser-fix pending: empty shape. Capture still needed: populated field shapes. Original evidence needed: Pane inner HTML shape | 🔴 SILENT: label/value swapped, mentor contact fields misattributed |
| - [ ] **UNVERIFIED** — Mentor-name labels guessed (`Mentor Name`/`Name of Mentor`/`Mentor Faculty Name`/`Faculty Mentor Name`, bare `Mentor`/`Faculty Mentor`); placeholder values (`-`, `na`, `not assigned`, `yet to be assigned`, …) ⇒ no name | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: printed field labels when a mentor is assigned (labels only). Original evidence needed: Printed field labels verbatim (label names only) | 🔴 SILENT: wrong person shown as mentor, or "not assigned" shown as a name |
| - [ ] **CONTRADICTED — parser-fix pending** — Empty-state wording (`No records found`/`Mentor not assigned`/`nomentor`/`noinformationavailable` compact guesses) | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Empty pane prints no 'no records' wording — headings without table. Parser-fix pending. Original evidence needed: Unassigned-mentor pane capture | 🔴 SILENT: empty pane read as drift forever, or marker cached as a field |
| - [ ] **UNVERIFIED** — Payment/credential-labelled fields dropped via guessed token lists; hidden/password inputs never read | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: field label list when populated (labels only). Original evidence needed: Field label list | 🔴 SILENT: secret/contact field reaching cache |

## 19. `placement` — UNVERIFIED (recon-column only) — 22DEC: 2 ticked / 0 contradicted / 2 unverified

Recon-column: dashboard Placement Scheduled widget — Company, Date,
Salary, Eligibility, Degree&Branch.

| ☐ Assumption | Evidence needed | Risk if wrong |
|---|---|---|
| - [x] **CONFIRMED** — Required headers Company+Date+Salary+Eligibility under guessed synonyms (`companyname`/`organisation(name)`/`organization(name)`, `drivedate`/`placementdate`, `package`/`ctc`/`salarypackage`/…/`annualsalary`, `eligibilitycriteria`); Degree&Branch optional (`degreebranch`/`branchdegree`/`degreeandbranch`/`degree`/`branch`) | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Headers exact [Company Name|Scheduled Date|Salary / Stipend|Eligibility|Degree & Branch], 0 rows, widget name Placement Details. Original evidence needed: Widget header row verbatim | drift; 🔴 SILENT: `branch`/`degree` header from another widget anchoring |
| - [ ] **UNVERIFIED** — Salary verbatim text shapes (`6.5 LPA`, ranges, Indian-grouped ₹) — never coerced; date format unknown | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** 0 rows. Capture needed: populated salary/date cell shapes. Original evidence needed: Salary/date cell shapes | 🔴 SILENT: salary misread by UI if shape differs (parser keeps verbatim, display may not) |
| - [ ] **UNVERIFIED** — Eligibility text grain (CGPA cut-off, branch list packed in one cell?) and duplicate drives kept in order | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: populated eligibility cell shape. Original evidence needed: Eligibility cell shape | 🔴 SILENT: student thinks they are eligible/ineligible wrongly |
| - [x] **CONFIRMED** — Empty wording or header-only | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Empty state confirmed: headers-only table, 0 rows. Original evidence needed: Empty widget capture | drift / marker-as-row |

## 20. `student_detail` — UNVERIFIED (identity tabs; generic sections) — 22DEC: 0 ticked / 1 contradicted / 4 unverified

Recon: Student Info / Personal / Address / Qualification tabs exist;
fields unverified. Privacy-sensitive: on-device only, labels-only capture.

| ☐ Assumption | Evidence needed | Risk if wrong |
|---|---|---|
| - [ ] **CONTRADICTED — parser-fix pending** — Section discovery: panel heading or tab-pane id naming one of the four tabs opens a section; a heading/pane naming another tab (Fees Details, Online Payment, … guessed list) closes it and drops its rows | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Real tabs are 11; identity tabs are Personal/Parents/Address/Previous Education/Educational Gap — no Qualification tab name. Parser-fix pending: section list. Capture still needed: pane/heading DOM. Original evidence needed: Pane/heading structure for all 13 tabs (structure only, no values) | 🔴 SILENT: fees/payment/personal fields from another pane cached as identity data |
| - [ ] **UNVERIFIED** — Field shapes: 2-cell or 4-cell (two pairs) label/value rows, values as text or readonly input/select, `dt`/`dd`; Qualification is a header grid (guessed grid words: exam/qualification/board/university/year/percentage/marks/division/grade/school/college/stream/subject/result/session/passing) | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: row shapes per identity tab (labels only, no values). Original evidence needed: Row shapes per tab (labels only) | 🔴 SILENT: label/value swap; qualification grid read as label/value pairs |
| - [ ] **UNVERIFIED** — All four sections present in one body (parser requires the four identity sections; a per-tab fragment fetch would fail) | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: whether fetch returns whole body or one pane. Original evidence needed: Whether fetch returns whole Complete Detail body or one pane | drift by design; fix = per-tab fetch contract |
| - [ ] **UNVERIFIED** — Payment/credential-labelled fields stripped via guessed token lists; login bounce (password field, no identity section) ⇒ `SessionExpired` | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: field label list per tab + expiry bounce shape. Original evidence needed: Field label list per tab | 🔴 SILENT: credential/payment field cached |
| - [ ] **UNVERIFIED** — Empty section shape (tab with no fields printed) vs missing section | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: empty tab shape (e.g. Educational Gap if empty). Original evidence needed: Empty tab capture | drift / 🔴 SILENT empty identity overwriting good cache (guard should catch) |

## 21. `od_records` — UNVERIFIED (form verified, records not) — 22DEC: 0 ticked / 0 contradicted / 4 unverified

Real-verified: Academic > Attendance Management is only the OD Apply
form, no attendance data. Recon: OD Apply form + record table with status.
Applying is a write, never done here.

| ☐ Assumption | Evidence needed | Risk if wrong |
|---|---|---|
| - [ ] **UNVERIFIED** — A record table prints on the same page as the form (vs records living elsewhere/nowhere), anchored by Status header + ≥1 OD-context header (synonyms guessed: status/approval/state; from: `fromdate`/`startdate`/`leavefrom`…; to: `todate`/`enddate`…; reason/purpose/remarks; id: `odid`/`applicationid`…; date: `appliedon`/`applydate`…) | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Menu label OD Apply by Student confirmed; page not opened in analysis. Capture needed: OD page structure — form labels + any record table header row. Original evidence needed: OD Apply page full HTML: form + any table header row | 🔴 SILENT: form-only signature reads page as "no records" while records print in an unanchored shape — OD status silently lost |
| - [ ] **UNVERIFIED** — Form-only signature: OD Apply title + `<form>` + From/To/Reason field labels, no record header; title/id guesses (`odapply`/`ondutyapply`/`applyforod`/`applyod`) | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: form field labels + page title verbatim. Original evidence needed: Form field labels + page title verbatim | drift; 🔴 SILENT as above |
| - [ ] **UNVERIFIED** — Status vocabulary (pending/approved/rejected?) and date formats; serial/action columns are furniture and dropped | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: distinct status values + date formats if records print. Original evidence needed: Distinct status values; header row | 🔴 SILENT: rejected OD shown pending/approved |
| - [ ] **UNVERIFIED** — Empty-records wording (`norecords`/`nodata`/`notfound` compact guesses) | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: page shape with zero records. Original evidence needed: Page with form + zero records | 🔴 SILENT marker-as-record or records-as-empty |

## 22. `grievance_history` — UNVERIFIED (generic rows; filing is a write) — 22DEC: 0 ticked / 0 contradicted / 4 unverified

Recon: Administration → Grievance Redressal form + history; columns
unverified beyond status.

| ☐ Assumption | Evidence needed | Risk if wrong |
|---|---|---|
| - [ ] **UNVERIFIED** — Anchor: status header (`Status`/`Grievance Status`/`Current Status`) + ≥1 companion header (guessed: subject/category/description/submitted-on family — `grievancesubject`/`grievancetitle`/`grievancecategory`/`complaint`/`submittedon`/`createdon`/`remarks`/`refno`/`grievanceid`/`department`/`against`…) | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Menu Administration>Grievance Redressal>Transaction confirmed; page not opened. Capture needed: history table header row verbatim. Original evidence needed: History table header row verbatim | drift; 🔴 SILENT: form's field-label table anchoring as history |
| - [ ] **UNVERIFIED** — Only the first anchored table is history (later widgets must not leak); blank header cell = actions column, position kept, no field | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: page table count/order. Original evidence needed: Page table count/order | 🔴 SILENT: second table's rows dropped or form rows cached as grievances |
| - [ ] **UNVERIFIED** — Status vocabulary; status header canonicalised to `Status` for the lift | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: status vocabulary. Original evidence needed: Distinct status values | 🔴 SILENT: resolved shown open or vice versa |
| - [ ] **UNVERIFIED** — Empty history: header-only or spanning `No records found` row (form only, nothing filed) | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: empty history shape. Original evidence needed: Current page HTML (likely empty now) | drift / marker-as-row |

## 23. `disciplinary` — UNVERIFIED (tab exists; generic rows) — 22DEC: 0 ticked / 4 contradicted / 0 unverified

Recon: Disciplinary tab exists; columns unverified; empty is legitimate.

| ☐ Assumption | Evidence needed | Risk if wrong |
|---|---|---|
| - [ ] **CONTRADICTED — parser-fix pending** — Grid recognised generically: a `<table>` whose header row (`<th>` cells or `<thead>` row) prints ≥2 non-empty labels; no specific column name required | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** No Disciplinary tab among the real 11 tabs. Parser-fix pending: remove/repoint — generic-table anchoring must not run on a wrong pane. Original evidence needed: Tab HTML: table/header shape | 🔴 SILENT: any header table in an all-panes body (fees/attendance) cached as disciplinary records — reputational-grade wrong data |
| - [ ] **CONTRADICTED — parser-fix pending** — Tie-breaking guessed: table id/class/name/title/caption/title-row mentioning `disciplinary` wins; else first header table after first visible `disciplinary` text; else drift | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Tab absent; no tie-breaking target exists. Parser-fix pending as above. Original evidence needed: Table attributes + tab pane structure | 🔴 SILENT as above |
| - [ ] **CONTRADICTED — parser-fix pending** — `Status` field lifted only when a header literally names it and values agree; status vocabulary unknown | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Tab absent; no status field exists. Parser-fix pending as above. Original evidence needed: Header row + status values if populated | 🔴 SILENT: wrong disciplinary status shown |
| - [ ] **CONTRADICTED — parser-fix pending** — Empty: header table with no data rows or only a `no records`-family row (`record not found`/`records not found` guesses) | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Tab absent; no empty shape exists to capture. Original evidence needed: Current empty tab HTML | 🔴 SILENT: empty tab read as records, or records read as empty |

## 24. `assignments` — UNVERIFIED (count value verified, shape not) — 22DEC: 2 ticked / 0 contradicted / 2 unverified

Real-verified: dashboard assignments count prints `0`. Recon: count widget
exists; detail behind it unverified — parser carries count only.

| ☐ Assumption | Evidence needed | Risk if wrong |
|---|---|---|
| - [x] **CONFIRMED** — Label prints as a standalone text node exactly matching guessed labels (`Assignments`, `Total Assignments`, `Pending Assignments`, `Assignments Count`/`Assignment Count`, `Assignments Pending`, `Assignments Due`/`Due Assignments`, singular `Assignment`) | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Dashboard label 'Assignments' with count 0 confirmed. Original evidence needed: Widget label text + tag | drift; 🔴 SILENT: `Pending` vs `Total` semantics — count meaning (due vs total) mislabelled in UI |
| - [x] **CONFIRMED** — Count placement guessed: same node (`Assignments: 0`, `Assignments (0)`, `0 Assignments`) or nearest plain-integer node in the same container (badge sibling, count-above-label, table label/value); container-distance decides ownership | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Count sits with its label in widget order (Assignments 0). Capture still needed: container DOM. Original evidence needed: Widget container HTML | 🔴 SILENT: notices/attendance number borrowed as assignments count |
| - [ ] **UNVERIFIED** — Count is a plain decimal integer (sign/decimal/grouping/overflow = drift); absent/blank/conflicting ⇒ unknown `None`, never zeroed | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Plain integer 0 seen; non-zero/absent shapes unseen. Capture needed: count node at a non-zero value. Original evidence needed: Count node shape at a non-zero value | 🔴 SILENT: printed 0 vs unknown confused |
| - [ ] **UNVERIFIED** — Detail behind the count (click target? list page? subjects/due dates/submission state) — currently not parsed at all | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Menu has Assignment Upload + Assignment Marks; detail shape unknown. Capture needed: Assignment Marks page headers/rows shape (upload submit never touched). Original evidence needed: Whether widget is clickable and where it leads | Missing feature, not wrong data; guessing a detail shape would be 🔴 SILENT |

## 25. `notices` — UNVERIFIED (count + View Attachment recon-noted) — 22DEC: 1 ticked / 3 contradicted / 2 unverified

Real-verified: dashboard shows 2 notices. Recon: Notice/News widget,
entries can carry View Attachment; Announcement/Notifications widgets
exist.

| ☐ Assumption | Evidence needed | Risk if wrong |
|---|---|---|
| - [ ] **CONTRADICTED — parser-fix pending** — Widget found by visible label (`Notice/News`, `Announcement`, `Notifications` + spacing variants); first list/table after the label is the row container; other-widget labels guessed as section boundaries (holiday list/placement scheduled/exam time table/class time table/today's time table/institute details) | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Notice/News is article blocks on dashboard + auto-open modal (iframe grid, no headers, 2 entries, 1/page) — not first list/table after label. Parser-fix pending: article+modal model. No separate Notices menu. Original evidence needed: Dashboard widget DOM order + container tags (`ul`/`ol`/`table`) | 🔴 SILENT: neighbouring widget's rows cached as notices, or notices truncated at a wrong boundary |
| - [ ] **CONTRADICTED — parser-fix pending** — Row shape guessed: table columns mapped by header labels (title/notice/news/subject, date, attachment, type/department/issued-by/from/expiry/description/details/message/heading synonym families) or list rows = first line title + date wherever it sits + remaining lines body | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Row shape is date + title link + View Attachment link article blocks; modal grid has no headers. Parser-fix pending. Original evidence needed: Notice row HTML (structure; titles redacted if personal) | 🔴 SILENT: date/title/body mis-split; serial number cached as title |
| - [ ] **UNVERIFIED** — Date formats guessed incl. month-name shapes (`dd MMM yyyy` family, `sept` variant); a date-like number inside a title must not become the notice date | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Dates print but format not recorded. Capture needed: printed date shapes. Original evidence needed: Printed date shapes | 🔴 SILENT: wrong notice date / expiry |
| - [x] **CONFIRMED** — Attachment anchor text `View Attachment` (or `attachment`/`download`); href is session-encrypted ⇒ dropped to `url: None` unless plain public https; host re-discovers live | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Attachment anchor text 'View Attachment' confirmed. Capture still needed: href shape only (href never recorded). Original evidence needed: Anchor text + href shape (shape only, href never recorded) | 🔴 SILENT: session href cached and later dead/leaked; or attachment presence missed |
| - [ ] **UNVERIFIED** — Empty wording (`no record`/`no data`/`no notice`/`no announcement`/`no notification`) or labelled widget with empty container | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Notice widget populated. Capture needed: empty Notice/News shape. Original evidence needed: Empty widget capture | drift / marker-as-notice |
| - [ ] **CONTRADICTED — parser-fix pending** — Announcement/Notifications reuse the same row shape via `parse_notice_rows` | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Announcement is a count (0), Notifications is 'No records to display' — neither reuses the notice article shape. Parser-fix pending. Original evidence needed: Both widgets' row HTML | 🔴 SILENT: announcements filed as notices with wrong dates |

## 26. `profile` — UNVERIFIED (Student Information page; typed identity) — 22DEC: 0 ticked / 1 contradicted / 4 unverified

Recon: Academic → Student Information exists; columns unverified.
Privacy-sensitive: labels-only capture, values never recorded.

| ☐ Assumption | Evidence needed | Risk if wrong |
|---|---|---|
| - [ ] **CONTRADICTED — parser-fix pending** — Page recognised by heading (`Student Information`/`Student Info`/`Student Profile`/`My Profile` guesses) or name + ≥2 other typed fields | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** No Student Information/Student Info menu label in the real 20+5 menu; Personal Details tab is the candidate source. Parser-fix pending: repoint. Original evidence needed: Page heading verbatim | drift; 🔴 SILENT: another label/value page (mentor/detail) cached as profile |
| - [ ] **UNVERIFIED** — Typed-label synonyms guessed: name (`Student Name`/`Full Name`/`Candidate Name`/`Name of Student`…), identifier (`PRN No`/`Enrollment No`/`Registration No`/`Student ID`… — PRN vs roll unverified, `Roll No` deliberately stays in `extra`), programme/branch/semester/division/batch/email/phone families | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: Personal Details printed field labels verbatim (labels only, values never recorded). Original evidence needed: Printed field labels verbatim (labels only) | 🔴 SILENT: roll number typed as PRN (identity join breaks), branch/programme swapped |
| - [ ] **UNVERIFIED** — Field shapes guessed: table label/value rows (incl. two pairs per row), `dt`/`dd`, `<label>`+sibling/`for` target (readonly input/select), two-child form blocks, inline `Label: Value` | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: Personal Details inner HTML shape. Original evidence needed: Page inner HTML shape | 🔴 SILENT: label/value swap in identity cache |
| - [ ] **UNVERIFIED** — Name required (missing/blank/conflicting = drift); optional fields absent/blank/conflicting ⇒ `None` | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: whether name always prints (structure only). Original evidence needed: Whether name always prints | drift |
| - [ ] **UNVERIFIED** — Payment/credential/bank fields stripped via guessed token lists (incl. `bank`/`ifsc`/`username`/`login`); hidden/password/`display:none` never read | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: field label list (labels only). Original evidence needed: Field label list | 🔴 SILENT: bank/credential field reaching cache |

Profile photo (Kunal's order 22 Dec 2026 08:59 IST: the app shows the
student's own ERP photo after login). No photo element was captured in
the 22 Dec analysis — and there is no Student Information menu (above),
so the Personal Details tab is the candidate source page. The seam in
`parsers/profile.rs` (`photo_pattern_report` / `photo_src_live`,
`types::PhotoPattern`) invents no structure and constructs no URL: it
notes pattern metadata only, fires only for exactly one non-chrome
`<img>` with a photo label signal on a page that parses as a profile,
and the raw src is never cached/logged/recorded — the live session
re-discovers it and fetches bytes through the origin pin
(`erp-client::fetch_profile_photo`), exactly like a notice attachment
href. **Capture checklist for the next real analysis — pattern only,
never the student's photo, src, or any personal value:**

| ☐ Assumption | Evidence needed | Risk if wrong |
|---|---|---|
| - [ ] **UNVERIFIED** — Photo `<img>` lives on the profile source page (Personal Details tab candidate; vs another Complete Detail tab, vs dashboard/header chrome on every page) | Which page/tab carries it; whether it repeats in site chrome | 🔴 SILENT: chrome/logo element taken as the student's photo |
| - [ ] **UNVERIFIED** — Photo label signal: alt/title/id/class carries a `photo`/`photograph`/`avatar`-family token (seam's guessed marker list) | Which attribute carries which token — token names only; alt/title text itself may contain the student's name and is never recorded | 🔴 SILENT: unlabelled real photo missed (placeholder forever) or a labelled banner taken as the photo |
| - [ ] **UNVERIFIED** — `src` pattern class: same-origin path vs `data:` URI vs absolute/protocol-relative URL, and whether a `?…` query rides on it (session-shaped?) | Shape class + query presence only — **never the src value** | 🔴 SILENT: session-shaped src cached/logged and later dead or leaked; data-URI photo never fetched |
| - [ ] **UNVERIFIED** — Printed `width`/`height` attributes (plain pixels vs CSS) and rough natural-size class | Attribute presence/shape + size class (e.g. ID-photo ~120×150) | drift: placeholder/aspect only; encoded+decode caps already guard size |
| - [ ] **UNVERIFIED** — Exactly one non-chrome candidate, positioned in the profile block (relative to the heading and the label/value pairs), distinct from the institute logo | Candidate count per page + position relative to heading/labels + logo element's distinguishing signal | 🔴 SILENT: ambiguous candidates first-wins, or logo displayed as the student |


## Login page / session assumptions — 9 ticked / 1 contradicted / 12 unverified (composite boxes split into captured vs open parts; identifier ticked 23 Dec 2026, 18:58 IST)

Verified so far: login form = username + password + **text captcha** +
**Remember Me** (`ERP-MECHANICS.md` §1.1 [V]); server-side session exists
(session-encrypted paths); login succeeded in recon and in the 22 Dec
read-only check.

**23 Dec 2026 live check:** the ERP root serves "Sign In ERP Portal"
with "User Name", "Password", "Forgot Password", "Remember Me" and
"Sign In". The app's first live exercise of **Continue** failed with
`LayoutChanged` **pre-captcha**: no captcha was reached or answered, the
password was **not sent**, and no login-attempt/lockout budget was
consumed. **The login form has since been captured** and the fix is
**implemented in source** (`rust/erp-client/src/login.rs`,
`login_crypto.rs`, `client.rs`): fields `txt_username`, `txt_password`,
`txtcaptcha`; captcha image `imgCaptcha` as a data URI; `btnLogin`
postback via `__EVENTTARGET`; RSA-2048 encryption of `nonce|value` into
hidden `hdnusername`/`hdnpassword` with `txt_password` submitted empty;
captcha refresh via the `GetLoginCaptcha` PageMethod. No nonce or key
values are recorded. **Live login is still unproven pending Kunal's
retest** — captured shape + implemented fix are not evidence the ERP
accepts the login. **Update — 23 Dec 2026, 18:58 IST:** the identifier
type is settled (box below): a **bare numeric ID username is rejected**,
the **email-form username is the browser-proven working identifier**,
the app now **normalises a bare numeric ID to the college-email form**,
and the **password is unchanged**. A diff check showed **no login-path
regression since `9baa8802`** — the failure was the identifier form, not
a code change. **Concurrent-session and lockout wording remain
unverified** (boxes below); this finding proves neither. **Stop-attempts
caution:** do not retry identifier/password variants against the live
ERP — each rejection may count toward the unknown lockout budget. Composite boxes below are split: captured parts are
ticked CONFIRMED, remainders stay UNVERIFIED/CONTRADICTED (other
hidden tokens, action/method, full POST shape, redirect
chain, captcha frequency/refresh-invalidation, Remember Me effect,
cookies, failure wording, lockout, session lifetime, live proof).
Sources: `docs/PHASE-F-AUTH-DESIGN.md`, `docs/ERP-MECHANICS.md`
§1/§5/§6, `docs/AUTO-CAPTCHA-PREP.md`, `docs/CAPTCHA-AUTO-SOLVE-PREP.md`,
`rust/erp-proto/src/{auth,login_flow,captcha_solver,http,error}.rs`.
Note a stale-doc conflict to resolve, not a capture item: PHASE-F says
"no automated captcha solving, ever" while `captcha_solver.rs`/
`login_flow.rs` record Kunal's 22 Dec 08:20 IST activation of auto-captcha
(enabled, uncalibrated, manual fallback). The doc must be updated to the
newer order; the solver still declines every challenge until calibrated.

| ☐ Assumption | Evidence needed | Risk if wrong |
|---|---|---|
| - [x] **CONFIRMED** — Identifier field: visible label "User Name" (23 Dec 2026; root also serves "Sign In ERP Portal", "Password", "Forgot Password", "Remember Me", "Sign In") and captured field name `txt_username` | **Evidence:** 23 Dec 2026 live check (labels) + captured login form (`txt_username`); fix implemented in source against it | drift: label/field rename breaks login loudly (`LayoutChanged`) |
| - [x] **CONFIRMED** — Identifier type: `txt_username` takes the **email-form username**; a **bare numeric ID is rejected**. The app **normalises a bare numeric ID to the college-email form** before submit; the **password is unchanged** (same password, no transformation). No login-path regression since `9baa8802` (diff-checked) — the earlier failure was the identifier form, not a code change | **Evidence:** 23 Dec 2026, 18:58 IST — email-form identifier browser-proven working, bare-ID form rejected; normalisation implemented in the app; login-path diff since `9baa8802` clean. No credential/personal values recorded | 🔴 SILENT if normalisation is removed/bypassed: bare-ID submits are rejected and burn the unknown lockout budget — stop after a rejection, never probe variants |
| - [x] **CONFIRMED** — Form field names: `txt_username`, `txt_password`, captcha answer `txtcaptcha`, captcha image `imgCaptcha` delivered as a **data URI**, hidden `hdnusername`/`hdnpassword`. (The app's first live Continue exercise, 23 Dec 2026, failed `LayoutChanged` pre-captcha with the password not sent and no budget consumed, before this capture.) | **Evidence:** captured login form (names/shape only, no values); fix implemented in source against these names | drift: a renamed field/image breaks login loudly (`LayoutChanged`) |
| - [x] **CONFIRMED** — Submit mechanics: `btnLogin` **postback** via `__EVENTTARGET`; username/password each RSA-2048-encrypted over `nonce\|value` into `hdnusername`/`hdnpassword`; `txt_password` submitted **empty** | **Evidence:** captured login mechanics; implemented in source (`login.rs`/`login_crypto.rs`). No nonce or key values recorded | 🔴 SILENT if the encryption/postback shape drifts and a wrong-shaped submit burns lockout budget — live proof still pending (below) |
| - [ ] **UNVERIFIED** — Form remainder: any hidden tokens beyond `hdnusername`/`hdnpassword` (`__VIEWSTATE`/`__EVENTVALIDATION`-style ASP.NET fields were assumed), form action/method, and the full POST body shape beyond the captured fields/postback above | **Still capture needed:** remaining hidden input names + action/method + full POST shape (names/shape only, values never recorded) | drift; guessing the remainder = failed attempts against unknown lockout |
| - [x] **CONFIRMED** — Captcha presence/placement: the captured login form carries the captcha (`imgCaptcha` data URI + `txtcaptcha` answer field) | **Evidence:** captured login form; recon also saw the text captcha once | drift: captcha moving off the form breaks the manual-entry flow loudly |
| - [ ] **UNVERIFIED** — Captcha frequency: required on every login vs first login vs re-login after expiry (PHASE-F base case assumes every fresh login); captured presence does not settle frequency, and the 23 Dec 2026 pre-captcha failure added no evidence | **Capture needed:** captcha requirement on fresh login vs after expiry vs Remember Me, by observation. Original evidence needed: Login page on fresh session + after expiry + with Remember Me | 🔴 SILENT: background sync design (gated on captcha-free refresh) built on a wrong premise |
| - [x] **CONFIRMED** — Captcha answer/delivery shape: **4-character alphanumeric text**, image `imgCaptcha` delivered as a **data URI**, answered in `txtcaptcha` | **Evidence:** REAL-STRUCTURE-ANALYSIS-22DEC (4-char alphanumeric text) + captured login form (data-URI delivery, field name) | drift: length/charset/delivery change breaks manual entry prompts and any solver |
| - [ ] **CONTRADICTED — parser-fix pending** — Captcha image/solver shape: image format/dimensions inside the data URI, noise style, glyph touching vs blank-column separable — solver pipeline assumes grayscale→Otsu→column-segment→template cells, ≤512 KiB image, ≤1M decoded pixels, confidence ≥900‰, ≥200 labelled samples / ≥95% exact / ≥99% submitted accuracy to calibrate; solver assumptions must be rebuilt around 4-char text | **Evidence:** 4-char text confirmed (above); format/noise/calibration still uncaptured. Capture still needed: labelled samples (consent, no credentials) for format/noise/calibration. Original evidence needed: Labelled captcha samples captured with student consent (image + answer pairs, no credentials) | 🔴 SILENT: auto-fill submits wrong answers, consuming credential budget toward an unknown lockout (mitigated: uncalibrated solver always declines today) |
| - [x] **CONFIRMED** — Captcha refresh mechanics: refresh via the **`GetLoginCaptcha` PageMethod**, refreshed image in `imgCaptcha` (data URI), answer field `txtcaptcha` | **Evidence:** captured login mechanics; refresh implemented in source | drift: PageMethod rename/shape change breaks refresh loudly |
| - [ ] **UNVERIFIED** — Whether a `GetLoginCaptcha` refresh invalidates the prior captcha answer | **Still capture needed:** refresh-then-submit-prior-answer behaviour, observed only in a genuine manual login — never by probing | drift; challenge-farming risk if refresh is unbounded |
| - [ ] **UNVERIFIED** — Remember Me effect: cookie lifetime, captcha skip, survival across password change (PHASE-F assumes session cookies bounded to 7 days locally) | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: cookie names/attributes/expiry with and without Remember Me (values never recorded). Original evidence needed: Cookie attributes (names/expiry only, values never recorded) with/without Remember Me | 🔴 SILENT: session assumed alive when dead (sync silently stale) or vice versa |
| - [ ] **UNVERIFIED** — Session cookie names/attributes (ASP.NET session cookie assumed), host-only vs domain scope, cookie jar host-pinning to `mitaoe.mastersofterp.in` | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Session-encrypted URLs confirmed; cookie names/attributes unknown. Capture needed: Set-Cookie names+attributes (values redacted). Original evidence needed: `Set-Cookie` names + attributes (values redacted) | 🔴 SILENT: cookies dropped by pinning ⇒ every sync is a fresh login + captcha |
| - [x] **CONFIRMED** — Post-login landing page = dashboard with widgets+menu | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** post-login landing is the dashboard with widgets+menu | 🔴 SILENT: failure page read as success (empty cache overwrite) or success read as drift |
| - [ ] **UNVERIFIED** — Post-login redirect chain (3xx hops assumed, never auto-followed) and success-vs-failure signal distinction for the implemented login submit | **Still capture needed:** redirect chain shape + success/failure signals, from Kunal's live retest / a genuine manual login. Original evidence needed: Redirect chain shape | 🔴 SILENT: failure page read as success (empty cache overwrite) or success read as drift |
| - [ ] **UNVERIFIED** — Failure wording: wrong-password vs wrong-captcha vs locked-out vs password-expired messages are distinguishable — `auth.rs` taxonomy (CaptchaRequired/CaptchaWrong/LockedOut/SessionExpired/InvalidCredentials/PasswordExpired) assumes each is separately recognisable; until captured, unknown rejections count as InvalidCredentials for budget | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: failure wording only from a genuine mistype or published policy — never by probing. Original evidence needed: Error text per failure kind — **never by probing**: only from a genuine user mistype or published policy | 🔴 SILENT: captcha-wrong treated as password-wrong (or reverse) ⇒ wrong next step, budget burn |
| - [ ] **UNVERIFIED** — Lockout policy **and wording**: attempts allowed, lock duration, unlock route — assumed unknown and never probed; gate assumes wrong captcha counts toward lockout. The 23 Dec 2026, 18:58 IST bare-ID rejection (identifier box above) is **not** lockout evidence and verified no lockout wording | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: published lockout policy / college office answer — never probed. Original evidence needed: Published policy / college office answer | 🔴 SILENT: account lockout from retry behaviour designed on a guess |
| - [ ] **UNVERIFIED** — Session lifetime: idle vs absolute expiry, concurrent-session behaviour **and wording** (app login kicking portal session or vice versa), expiry signal (login bounce vs 401/403 vs error text). The 23 Dec 2026, 18:58 IST identifier finding verified none of this | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: timed session-lifetime observation + expiry response shape. Original evidence needed: Timed observation over days + expiry response shape | 🔴 SILENT: sync design + re-login cadence wrong; student kicked out of portal by app |
| - [x] **CONFIRMED** — No OTP/2FA step exists (docs design OTP handling only "if capture finds one") | **Evidence (REAL-STRUCTURE-ANALYSIS-22DEC):** Observed login sequence is username+password+text captcha to dashboard — no OTP step. Original evidence needed: Full login sequence | drift (login flow missing a step) |
| - [ ] **UNVERIFIED** — Transport caps fit reality: page ≤16 MiB (raised from 4 MiB 23 Dec after the dashboard exceeded it), download ≤16 MiB, captcha ≤512 KiB (captcha now known to arrive as an `imgCaptcha` data URI; its size is not recorded), ≤128 headers | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: largest real page/download/captcha sizes. Original evidence needed: Largest real page/download sizes | drift (oversized page rejected as layout error) |
| - [ ] **UNVERIFIED** — Logout endpoint/shape and whether logout invalidates the server session | **Capture needed (REAL-STRUCTURE-ANALYSIS-22DEC):** Capture needed: logout control shape + session invalidation effect. Original evidence needed: Logout control + effect on cookie validity | 🔴 SILENT: "signed out" app still holding a live session |
| - [ ] **UNVERIFIED** — Live login works end-to-end with the implemented fix (captured `txt_username`/`txt_password`/`txtcaptcha`/`imgCaptcha`/`btnLogin`/`__EVENTTARGET`/RSA-2048 `nonce\|value`→`hdnusername`/`hdnpassword`/`GetLoginCaptcha` shape) | **Evidence needed:** Kunal's retest — a hand-filled-captcha login returning real ERP data matching the website. Until then: fix implemented in source, live login **unproven** | 🔴 SILENT if implementation is mistaken for proof and shipped as working login |

## Capture-needed list (exact, after 22 Dec update)

Only these captures can move the 89 UNVERIFIED boxes. **The Online Payment
/ payment page is NOT on this list and is never navigated or captured**;
fee figures stay read-only from the Fees Details tab. Write actions
(Assignment Upload submit, OD submit, Feedback submit, exam registration)
are never performed for a capture. Personal values are never recorded —
labels/structure only, redacted before entering the repo.

1. **Pages never opened yet (structure only):** My Time Table page
   (headers/grid/cell shapes/empty state); Student Attendance Details menu
   page shape — and which of the two attendance shapes belongs to it vs
   the Attendance Details tab; Assignment Marks page (headers/row grain/
   empty); Student Exam TimeTable page; Feedback Submission page; OD
   Apply by Student page (form labels + any record table); Grievance
   Redressal > Transaction page.
2. **Identity/mentor tabs (labels only):** Personal / Parents / Address /
   Previous Education / Educational Gap field labels + row shapes +
   empty-tab shape; Mentor-Mentee populated field labels; whether Student
   Complete Detail fetch returns all panes or one fragment, and the
   search step before tabs.
3. **Popup mechanics:** attendance course-code popup (body shape, status
   vocabulary, slot/type, course identity, date format, empty shape,
   click request); internal-marks course popup (component headers, Max
   existence, assessment labels, placeholders, empty shape, click request).
4. **Empty states that are currently populated** (capture when they occur,
   or pre-select states): Internal Marks empty tab; Fees empty tab;
   Result pre-select + no-result semester; Admit Card no-card state;
   Exam Schedule / Exam Registration empty grids + pager; Notice/News
   empty widget; Class/Today's Time Table empty HTML + Time labels + one
   populated cell verbatim; populated Holiday Details + Placement rows
   (date/salary/eligibility cell shapes); assignments count at non-zero.
5. **Dual-shape resolution:** attendance (8-col earlier vs 9-col tab),
   internal marks (earlier shape vs Show/SESSION NAME/COURSE NAME/Internal
   Mark), fees (Applied-shape vs receipt-row shape) — name the exact page
   each shape came from; parser must handle both until then.
6. **HTML/request mechanics:** one page's id attributes + hidden input
   names; header-row HTML per grid; table count/order per page; response
   type (initial HTML vs XHR) + pager presence; toggle/selector markup;
   dashboard DOM/portlet structure; printed date + grouped-money shapes;
   session-expiry signal from a naturally expired session.
7. **Login/session:** Kunal's live retest of the implemented fix first
   (captured form: `txt_username`/`txt_password`/`txtcaptcha`,
   `imgCaptcha` data URI, `btnLogin` postback via `__EVENTTARGET`,
   RSA-2048 `nonce|value` into `hdnusername`/`hdnpassword` with
   `txt_password` empty, `GetLoginCaptcha` refresh — no nonce/key values
   recorded; the 23 Dec 2026 pre-captcha `LayoutChanged` failure sent no
   password and consumed no budget; identifier type settled 23 Dec 2026,
   18:58 IST — email-form username browser-proven, bare numeric ID
   rejected, app normalises bare ID to college email, password unchanged,
   no login-path regression since `9baa8802`; stop after a rejected
   attempt, never probe variants). Still to capture/observe: hidden inputs beyond
   `hdnusername`/`hdnpassword` + action/method + full POST shape; captcha
   frequency (fresh/expiry/Remember Me) and refresh invalidation;
   labelled 4-char samples with consent for solver calibration; cookie
   names/attributes/expiry with and without Remember Me (values never
   recorded); redirect chain; failure wording only from a genuine
   mistype or published policy; lockout policy by asking, never probing;
   session lifetime observation; logout shape; page/download size maxima.

## Verification priority (silent-risk first)

1. **Parser-fix the 45 CONTRADICTED boxes first** — they are known-wrong
   today: 11-tab list + absent Marks/Revaluation/Disciplinary tabs, 20+5
   menu labels, weekday timetable grid, dual attendance/internal/fees
   shapes, Admit Card without Seat No, Exam Registration without Status,
   Result semester-summary rows, Notice article/modal shape, dashboard
   widget names/empty wording, 4-char text captcha solver assumptions.
2. **Money + identity + exam-entry silent risks still unverified**: fees
   amount shapes + instalment-table absence (tab only, never payment
   page), profile/student_detail labels-only capture + cross-pane leak,
   exam-registration registered-state semantics after the fix.
3. **Capture list above in order**: unopened pages (My Time Table,
   Student Attendance Details, Assignment Marks first), popups, then
   empty states before they populate further.
4. **Login/session live proof** — Kunal's retest of the implemented login
   fix (captured form/postback/crypto/refresh shape above); live login is
   unproven until it returns real ERP data matching the website, and the
   remaining login/session captures in item 7 stay open.
5. Everything else per-parser above, ticked only against real evidence.

## What "verified" will mean when boxes get ticked

A parser graduates from UNVERIFIED only when: (a) a redacted real capture
exists as its fixture, (b) every checkbox in its section is ticked or the
parser was changed to match the evidence, and (c) its synonym lists have
been pruned to the printed headers (plus explicitly-flagged drift
tolerance). Until then its tests prove only the invented fixture contract.
