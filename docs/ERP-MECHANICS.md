# ERP mechanics — MITAOE Mate (no-probe record)

> **Current truth — 23 Dec 2026 (supersedes the present-tense framing
> below).** Real ERP page structure was captured on 22 Dec 2026, and
> manual-captcha login wiring is done locally; that work is **push
> pending** — it is not yet on the remote. **23 Dec 2026 live check:**
> the ERP root serves "Sign In ERP Portal" with "User Name",
> "Password", "Forgot Password", "Remember Me" and "Sign In". The
> app's first live exercise of **Continue** failed with
> `LayoutChanged` **pre-captcha**; the password was **not sent** and no
> login-attempt/lockout budget was consumed (§1.12). The login form has
> since been **captured** (§1.4/§1.14): fields `txt_username`,
> `txt_password` and `txtcaptcha`, captcha image `imgCaptcha` as a data
> URI, `btnLogin` postback via `__EVENTTARGET`, RSA-2048 encryption of
> `nonce|value` into `hdnusername`/`hdnpassword` with `txt_password`
> submitted empty, and captcha refresh via the `GetLoginCaptcha`
> PageMethod. No nonce or key values are recorded here. The fix is
> **implemented in source**, but live login is still **unproven**:
> no end-to-end login with the captcha filled
> in by hand has yet been shown to return real ERP data matching the
> website, so nothing here claims live login works. See §1.12–§1.14.
> **Update — 23 Dec 2026, 10:04 IST (§1.15):** the captcha now
> **shows live** in the app (the pre-captcha `LayoutChanged` blocker
> is past), but the submit returned **`OutcomeUnknown` at transport
> level** — the response never reached login-response classification,
> so it is evidence of neither success nor captcha/credential
> rejection, and **live login is still not proven**. Captured
> unauthenticated facts: root `302` to an encrypted path segment
> (~1.6 s observed), login page **63,127 B** observed, and the
> pre-login cookie `ASP.NET_SessionId` (host-only, no `Domain`,
> `Path=/`, `Secure`, `HttpOnly`). The post-login dashboard's size,
> redirect chain and `Set-Cookie` are still **uncaptured**, pending a
> browser sitting where Kunal reads the captcha himself.
> **Update — 23 Dec 2026, 18:58 IST (§1.16):** the identifier question
> is settled — a **bare numeric ID as username is rejected** by the ERP,
> while the **email-form username is the browser-proven working
> identifier**. The app now **normalises a bare numeric ID to the
> college-email form** before submit; the **password is unchanged**
> (same password, no transformation). A diff check showed the login
> path had **no regression since `9baa8802`** — the failure was the
> identifier form, not a code change. **Concurrent-session and lockout
> wording remain unverified** (1.7/1.8): nothing in this finding proves
> either, and rejection wording must not be read as lockout or
> concurrent-session evidence. **Stop-attempts caution:** do not keep
> retrying identifier/password variants against the live ERP — each
> rejected attempt may count toward the unknown lockout budget (1.8);
> one user-initiated attempt, then stop and reassess.
> **Semester system — FIX H (23 Dec 2026, 12:44 IST, browser-proven;
> [SEMESTER-SYSTEM-FIX-H-23DEC.md](SEMESTER-SYSTEM-FIX-H-23DEC.md)
> governs):** MasterSoft has **no global semester picker**; current
> **Sem III is fixed printed text**; session **DECEMBER 2026** with
> **MAY 2026 / DECEMBER 2025** also offered; **attendance dropdown III**
> (I, II also offered); **results radios I, II**; **course/fees/marks/
> dashboard have no picker**; **CGPA printed 8.17** (that account, that
> check — display verbatim, never hard-code). The Vitap Mate picker
> model is **retired for MITAOE**; screens use **direct entry** and
> mirror only the per-page controls the ERP itself offers. The
> **payment page was not used** in that check.
> **Payment is never in the app or MCP; fees are read-only display.**
> Only uncaptured popup/postback mechanics remain `ReconPending` —
> not every builder, as the head below states. Everything below this
> banner is preserved as dated history (the 21 Dec 2026 no-probe
> record, with later dated notes inline): its present-tense
> `ReconPending`/mock-fixture head and the §8 "what remains
> unverified / Phase 2" framing describe the state when they were
> written, not the current state. Where they conflict with this
> banner, this banner governs.

What can be stated about the MasterSoft/IITMS ERP at
`mitaoe.mastersofterp.in` **without probing it**. Written 21 Dec 2026 from
repo sources only (`docs/ERP-DATA-LAYER.md`, `docs/ARCHITECTURE.md`,
`docs/PLAN.md`, `rust/erp-proto/`) plus the read-only recon facts of
21 Dec 2026 already recorded there. **No ERP login, no credentials and no
network call to the ERP were used to write this file.** Request mechanics
(form fields, endpoints, cookies) were not captured in recon, so nothing
below invents them: every builder in `erp-proto` still returns
`ErpError::ReconPending`, and all 26 fixtures are invented MOCK values
encoding verified columns, not real pages.

**No payment in app (decision: Kunal, 21 Dec 2026 — like Vitap Mate;
PLAN §4d).** The Online Payment / Online Payment Hostel pages exist in
the ERP [V] but are **OUT OF SCOPE — not parsed, not navigated to, not
captured**: no HDFC gateway, no pay button, no payment WebView, in app
or MCP. Fees are read-only display (applied/paid/excess/outstanding/
instalments/fine as printed on read-only fee pages). Where this file
records payment-page facts, they are recon history only, marked out of
scope; the `hostel_fees` spec as routed via Online Payment Hostel is
suspended until a non-payment read source for hostel figures is
verified.

**Claim labels — every factual claim carries one:**

- **[V] verified** — seen in the 21 Dec 2026 read-only recon, or present in
  repo code/docs as recon output.
- **[I] inferred** — design consequence or assumption drawn from [V] facts
  (e.g. the Vitap Mate technique applied to this ERP); not observed.
- **[O] open** — unknown until Phase 2 capture (§8); must not be coded as fact.

## 1. Login and session: verified vs assumed

| # | Claim | Label |
|---|---|---|
| 1.1 | Login form = username + password + **text captcha**, with a **Remember Me** option. **23 Dec 2026 live web check:** the ERP root serves "Sign In ERP Portal" with "User Name", "Password", "Forgot Password", "Remember Me" and "Sign In". The form has since been captured (1.4/1.14): the captcha sits on the login form as image `imgCaptcha`, delivered as a **data URI**, with answer field `txtcaptcha`. Captured presence on the form does **not** settle how often the captcha is required (1.5). | [V] labels + captured form/captcha; [O] captcha frequency (1.5) |
| 1.2 | A login with the student's own credentials succeeded in recon and reached the dashboard/menu. | [V] |
| 1.3 | Post-login URLs carry **session-encrypted path segments under the root**; a path from one session is meaningless in the next, so there are no stable deep links. | [V] |
| 1.4 | **Captured form fields:** identifier `txt_username` (visible label "User Name", 1.1), password `txt_password`, captcha answer `txtcaptcha`, captcha image `imgCaptcha` (data URI), and hidden `hdnusername`/`hdnpassword` carrying the encrypted values (1.14). **Identifier settled 23 Dec 2026, 18:58 IST (1.16):** `txt_username` takes the **email-form username** (browser-proven working); a **bare numeric ID is rejected**. The app normalises a bare numeric ID to the college-email form; the password is unchanged. **Still open:** any other hidden tokens, form action/method, the full POST shape beyond the captured fields/postback (1.14), and the redirect chain. | [V] label + captured field names; [V] email-form identifier, bare-ID rejection (1.16); [O] other tokens, action/method, full POST shape, redirect chain |
| 1.5 | Whether the captcha is required on **every** login, only first login, or also on re-login after expiry. Recon saw it once and the captured form carries it (1.1/1.4); frequency is still unmeasured. The first 23 Dec 2026 app exercise failed **pre-captcha** (1.12); the 10:04 IST exercise **showed the captcha live** (1.15) — one showing, still no frequency evidence. | [O] |
| 1.6 | What Remember Me actually does (cookie lifetime, whether it skips captcha, whether it survives password change). | [O] |
| 1.7 | Session lifetime, idle-vs-absolute expiry, concurrent-session behaviour (does app login kick the portal session, or vice versa), and the expiry signal (login-page bounce vs 401/403 vs error text). | [O] |
| 1.8 | Lockout policy: attempts allowed, lock duration, unlock route. To be sourced by asking the student/college or published policy — **never by probing with failed logins**. | [O] |
| 1.9 | Server-side session exists (encrypted paths imply it); the app will hold it as a cookie jar owned by the transport/host layer, sealed at rest with an Android Keystore AES-GCM key, never logged, never in `Debug` output, wiped on sign-out. | [I] |
| 1.10 | Transport never follows redirects silently; each 3xx and `Set-Cookie` surfaces to the session machine (the `page-proto::http` shape), so the login dance is explicit and fixture-testable. | [I] |
| 1.11 | Password, if saved at all, is opt-in, Keystore-sealed, plaintext only transiently in memory before the RSA-2048 encryption of 1.14 (only the encrypted `hdnpassword` value is submitted; `txt_password` goes empty), backup-excluded; the plaintext never leaves the phone. Default: not saved. | [I] design; [V] captured submission shape (1.14) |
| 1.12 | **23 Dec 2026 — first live exercise:** the app's **Continue** step failed with `LayoutChanged` **pre-captcha**, before any captcha was shown or answered. The login form had not been captured at that point, which is consistent with the app not recognising the served layout; it has since been captured (1.4/1.14), the fix implemented in source, and the captcha shown live — with live login still unproven (1.15). The password was **not sent**, so no login attempt reached the ERP and **no attempt/lockout budget was consumed**; this failure is not evidence about credentials, captcha, lockout or session behaviour. | [V] |
| 1.13 | **Still unverified** (capture/observe before coding as fact): any hidden tokens beyond `hdnusername`/`hdnpassword`, form action/method, and the full POST shape beyond the captured fields/postback (1.4/1.14); captcha frequency (1.5, §5) and whether a `GetLoginCaptcha` refresh invalidates the prior answer; Remember Me effect (1.6); session lifetime/expiry/concurrent-session behaviour **and its wording** (1.7); lockout policy **and its wording** (1.8) — the 18:58 IST identifier finding (1.16) verified neither; **post-login** cookie names/attributes (only the unauthenticated `ASP.NET_SessionId` attributes are captured, 1.15); failure wording per failure kind; the **post-login/dashboard** redirect chain and dashboard size/`Set-Cookie` (only the root `302` is captured, 1.15); logout shape; and live end-to-end login itself (1.14/1.15). | [O] |
| 1.14 | **Captured login mechanics + fix status.** Sign-in is a `btnLogin` **postback** sent via `__EVENTTARGET`. Username and password are each encrypted with **RSA-2048** over `nonce\|value` and submitted in hidden `hdnusername`/`hdnpassword`; `txt_password` is submitted **empty**. Captcha refresh is the **`GetLoginCaptcha` PageMethod**; the refreshed image is `imgCaptcha` as a data URI, answered in `txtcaptcha` (1.4). No nonce or key values are recorded in this repo. The fix for the 1.12 `LayoutChanged` failure is **implemented in source** against this captured shape and the captcha now **shows live** (1.15), but **live login is still unproven** — the one submit so far ended `OutcomeUnknown` at transport level before any classification (1.15), which is not evidence the ERP accepted or rejected the login. | [V] captured mechanics; [V, repo] fix implemented; [V] captcha shows live (1.15); [O] live login proof |
| 1.15 | **23 Dec 2026, 10:04 IST — captcha shows live; submit `OutcomeUnknown` (transport-level).** Continue now reaches and displays the captcha live, past the 1.12 pre-captcha `LayoutChanged`. The submit returned **`OutcomeUnknown` from the transport layer** (sent-unknown / unusable-answer class), i.e. it failed **before login-response classification ever ran** — so it must not be read as captcha-wrong, credentials-rejected, locked-out, or success, and whether the ERP counted the attempt is unknown (treat as possibly counted; no blind retry). The **2 s cooldown figure is app-side arithmetic, not an ERP wait**: an abandoned/unknown attempt sets the gate's cooldown to the 30 s base (`until = abandon_time + 30 s`) and the UI shows the remainder `until − now`, so "2 s" means ~28 s of that 30 s had already elapsed — it is not a 2 s ERP/policy cooldown and not lockout evidence. **Unauthenticated capture:** the root answers **`302` to a session-encrypted path segment** (~1.6 s observed; the segment value is never recorded), the login page was **63,127 B** as observed (a per-load observation, not a guaranteed invariant), and the pre-login cookie is **`ASP.NET_SessionId`, host-only (no `Domain` attribute), `Path=/`, `Secure`, `HttpOnly`** (value never recorded). **Still uncaptured:** the post-login **dashboard's size, redirect chain and `Set-Cookie`** — pending a browser sitting where **Kunal reads/types the captcha himself**; until then, and until a classified success returns real data matching the website, **do not claim login works**. | [V] captcha live + transport-level `OutcomeUnknown` + unauthenticated root/cookie/page-size facts; [V, repo] 30 s abandon-cooldown arithmetic; [O] dashboard size/redirect/`Set-Cookie`, live login proof |
| 1.16 | **23 Dec 2026, 18:58 IST — identifier form settled; no login-path regression.** A **bare numeric ID** entered as the username is **rejected** by the ERP; the **email-form username is the browser-proven working identifier** (proven in the browser, not inferred from the "User Name" label). The app now **normalises a bare numeric ID to the college-email form** before submit, so either form typed by the student reaches the ERP as the email form; the **password is unchanged** — same password, no transformation, and no password change is implied by this finding. **No regression:** a diff check of the login path since **`9baa8802`** showed no login-path change that explains the failure — the cause was the identifier form being submitted, not a code regression. **Still unverified:** concurrent-session behaviour/wording (1.7) and lockout policy/wording (1.8) — this finding is not evidence for either, and a rejection must not be labelled lockout or concurrent-session in UI copy or error taxonomy until that wording is actually captured. **Stop-attempts caution:** stop after a rejected attempt; do not probe further identifier/password variants against the live ERP, since each rejection may consume the unknown lockout budget (1.8). No credential or personal values are recorded here. | [V] bare-ID rejection + email-form browser proof; [V, repo] normalisation + diff-no-regression since `9baa8802`; [O] concurrent-session/lockout wording (1.7/1.8) |

## 2. Navigation model: page-spec registry, not URLs

- [V] Top-level menu has exactly 3 sections — **Academic / Examination /
  Administration** — and there is **no library, mess or transport** module.
  Exact labels are the navigation vocabulary, recorded verbatim in
  `pagespec::MENU_SECTIONS` (13 items: 7 Academic, 5 Examination,
  1 Administration) and `STUDENT_COMPLETE_DETAIL_TABS` (13 tabs, §3).
- [V] Because paths are session-encrypted (1.3), no page has a hard-codable
  URL. [I] Therefore a `PageSpec` names a page by **where it lives**, like
  MITAOE Mate: `NavSpec` = menu section+label, or Complete Detail tab, or
  dashboard widget, or row popup on a parent page (keyed by `course_code`).
  The registry is `pagespec::each()` — **26 pages listed, 1 out of
  scope as routed** (`hostel_fees` via Online Payment Hostel; payment
  pages are not parsed or navigated to), each with name, args,
  `NavSpec`, cache file, TTL, builder, parser and `is_empty` drift check.
  [I] The two Online Payment menu labels are never resolved to an href
  for navigation, whatever the menu prints.
- [I] Per session, after login, the session layer reads the menu/dashboard
  and builds a label → href map **for that session only**, resolves each
  spec's label to this session's encrypted href, and passes it as
  `Query::discovered_href`. Builders construct requests on that href once
  mechanics are captured; signatures do not change.
- [I] Discovered hrefs are session-scoped secrets: in memory only, never
  cached to disk, never logged, never committed in fixtures (fixture hrefs
  are invented placeholders), never reused across sessions. On
  `SessionExpired` the map is rebuilt after re-login.
- [I] Label matching is exact-first, then normalised (trim/case/whitespace)
  **within the expected section** (duplicate labels across sections resolve
  by section). A label that stops matching is a loud drift error
  (`NavTargetMissing` / `UnrecognisedLayout`), never a guessed URL and
  never a silent miss. No fuzzy matching that could fetch the wrong page.
- [O] Whether labels vary by semester/role, whether tabs/popups are
  separate requests or in-page fragments, popup endpoints, and the
  semester/session control **request shape**. The controls themselves
  are now browser-proven (FIX H, 23 Dec 2026 12:44 IST;
  SEMESTER-SYSTEM-FIX-H-23DEC.md): no global picker, Sem III fixed
  text, session DECEMBER 2026 (MAY 2026 / DECEMBER 2025 also offered),
  attendance dropdown III (I, II also offered), results radios I/II,
  course/fees/marks/dashboard no picker. Only the postback mechanics
  of changing those per-page controls remain [O].
  Form actions for write pages are likewise assumed per-session [I] and
  must be extracted from the served form at submit time, never hard-coded.

## 3. Read pages → proto types

[V] Dashboard widgets: Institute Details · Attendance overall % ·
Assignments count · Announcement · Notifications · Today's Time Table
(Slot, CCode) · Class Time Table (Mon–Sat grid, slot + course code only) ·
Attendance per subject (Subject, Lectures present/total, %) · Exam Time
Table (Date, Slot, CCode, Course, Semester, Regular/Backlog) · Placement
Scheduled (Company, Date, Salary, Eligibility, Degree&Branch) · Holiday
List · Notice/News (+ View Attachment).

[V] Student Complete Detail has **13 tabs**: Student Info · Personal ·
Address · Qualification · Fees Details · Course Registered · Attendance
Details · Disciplinary · Result Details · Revaluation Details · Marks
Details · Internal Marks · Mentor-Mentee.

[V] Column-level facts: attendance subject table (Code clickable, Name,
Type Theory/Lab, Total, Present, Absent, OD, %; summary boxes
Total/Present/Absent/OD/%) with a date-wise popup (Date, Slot+type, Status
**PRESENT/ABSENT/OD**); internal marks course table (obtained only, no maximum printed —
22 Dec 2026 real check) + component popup (Assessment Type,
Obtained, Max); fees (Applied, Paid, Excess, Outstanding Amount —
no Total/Paid/Balance summary); instalments with due
date/fine/payable were seen in the Online Payment area and hostel fees
are a separate ledger — but the Online Payment pages are **OUT OF
SCOPE** (no payment in app, PLAN §4d), so whether instalments/fine and
hostel figures also print on the Fees Details tab is [O] below; Course Registered (Code, Name, Credits, Audit/Honor/Backlog flags,
Type, Session, Semester + Registration Slip); EXAM REGISTRATION grid with
`REGISTERED` status; Admit Card table with Seat No (empty at recon); OD
Apply form + record table with status; feedback form table; grievance
form + history. [V] Timetable is **slot + course code only — no faculty,
no room** anywhere. [V] **No attendance threshold exists in the ERP**; the
app applies **75%** itself as config, labelled app-side, until sourced.
[V] Result Details and Marks Details were **empty** that session, so the
SGPA/grade/credit schema was then **unverified** and `ResultData` is
provisional. **Superseded in part (FIX H, 23 Dec 2026 12:44 IST):**
results now offer radios **I, II** and the ERP prints a **CGPA of
8.17** for that account — printed CGPA exists and is displayed
verbatim; a grade scale/formula is still not sourced by that alone
(SEMESTER-SYSTEM-FIX-H-23DEC.md).
[V] Assignments is a verified **count**; detail behind it is unverified.

Mapping ([V] route/columns where noted; [I] type/TTL design; TTLs from
`ERP-DATA-LAYER.md` — note `ARCHITECTURE.md` §6 lists `dashboard` at 1 h
vs 6 h here, [O] to reconcile before Phase 2):

| Page | Route | Proto type | Cache / TTL |
|---|---|---|---|
| `dashboard` | dashboard widgets | `DashboardData` | `dashboard.json` / 6 h |
| `attendance` | tab Attendance Details | `AttendanceData` | `attendance.json` / 6 h |
| `attendance_history` | popup of `attendance`, arg `course_code` | `AttendanceHistoryData` | `attendance_history.json` / 6 h |
| `timetable` | widget Class Time Table | `TimetableData` (faculty/room `None`) | `timetable.json` / 24 h |
| `internal_marks` | tab Internal Marks | `InternalMarksData` | `internal_marks.json` / 6 h |
| `internal_marks_detail` | popup of `internal_marks`, arg `course_code` | `InternalMarksDetailData` | `internal_marks_detail.json` / 6 h |
| `marks_details` | tab Marks Details (empty [V]) | `MarksDetailsData` (generic rows) | `marks_details.json` / 24 h |
| `results` | tab Result Details (empty [V]) | `ResultData` (provisional) | `results.json` / 24 h |
| `fees` | tab Fees Details | `FeeStatus` (academic, read-only; no gateway field) | `fees.json` / 24 h |
| `hostel_fees` | ~~Academic → Online Payment Hostel~~ **OUT OF SCOPE — not parsed, not navigated to** | suspended; `FeeStatus` (hostel) only if re-routed to a verified non-payment read page | — until sourced |
| `notices` | widget Notice/News | `NoticesData` / `Notice` (+ attachment) | `notices.json` / 6 h |
| `exam_schedule` | widget Exam Time Table | `ExamScheduleData` / `ExamSlot` | `exam_schedule.json` / 24 h |
| `exam_registration` | Examination → EXAM REGISTRATION | `ExamRegistrationData` | `exam_registration.json` / 24 h |
| `admit_card` | Examination → Admit Card (empty [V]) | `AdmitCardData` (Seat No) | `admit_card.json` / 24 h |
| `profile` | Academic → Student Information | `StudentProfile` | `profile.json` / 7 d |
| `student_detail` | tabs Student Info/Personal/Address/Qualification | `StudentDetailData` (generic) | `student_detail.json` / 7 d |
| `course_registered` | tab Course Registered | `CourseRegisteredData` | `course_registered.json` / 24 h |
| `od_records` | Academic → OD Apply (read side) | `OdRecordsData` | `od_records.json` / 6 h |
| `placement` | widget Placement Scheduled | `PlacementData` | `placement.json` / 24 h |
| `holidays` | widget Holiday List | `HolidaysData` | `holidays.json` / 7 d |
| `assignments` | widget Assignments (count only [V]) | `AssignmentsData` | `assignments.json` / 6 h |
| `mentor` | tab Mentor-Mentee | `MentorData` (generic) | `mentor.json` / 7 d |
| `feedback` | Academic → Student Feedback Form (read side) | `FeedbackData` (generic) | `feedback.json` / 24 h |
| `grievance_history` | Administration → Grievance Redressal (read side) | `GrievanceData` (generic) | `grievance_history.json` / 24 h |
| `disciplinary` | tab Disciplinary | `DisciplinaryData` (generic) | `disciplinary.json` / 7 d |
| `revaluation_details` | tab Revaluation Details | `RevaluationData` (generic) | `revaluation_details.json` / 24 h |

- [I] Tabs whose columns recon did not verify (identity tabs, Disciplinary,
  Revaluation Details, Marks Details, Mentor-Mentee) parse into generic
  label/value `RecordRow`/`DetailSection` rows — all data carried, no column
  invented. Typed columns are added only where a capture verifies them.
- [I] Conventions: money is integer **paise** (placement salary verbatim
  text); slot labels verbatim, start/end minutes derived only for time-range
  labels; dates ISO when parseable, else raw ERP text; `Option` = "ERP
  didn't show it (yet)", never zero (unposted component = `obtained: None`).
  ERP-printed values (attendance %, fee balance, printed Max) are stored
  next to computed ones and preferred for display.
- [O] Whether ERP attendance % counts OD as present; assessment-type
  vocabulary/scheme per course type (no IA 30/MSE 20/ESE 50 assumption);
  whether instalments/fine, hostel figures and fee receipts print on
  the Fees Details tab or only on the OUT OF SCOPE Online Payment pages
  (gateway mechanics themselves are out of scope, not an open capture
  item); concession/refund semantics in Total
  Due; registration-slip and admit-card download shapes; notice attachment
  file types/categories/expiry; slot-label format range across semesters;
  whether dashboard widgets refresh independently or only with the
  dashboard fetch; HTML vs JSON/XHR per page (popups especially) — capture
  decides, same `PageSpec`/type/cache either way [I].

Write actions are **not** read pages [V they exist; I the policy]: OD Apply
submit, Course/Backlog/Re-Medial Registration, Revaluation Form, Feedback
submit and Grievance filing change ERP state. None runs in background
sync; each needs explicit user confirmation on the exact payload
(two-step confirm + read-back). **Payment is not a write action here**:
no payment in app or MCP (Kunal, 21 Dec 2026, like Vitap Mate; PLAN
§4d) — no gateway hand-off, pay button or payment WebView; the Online
Payment pages are not parsed, captured or navigated to.

## 4. Cache and sync implications

- [I] Render path: screen → `pages/<semester>/<cache_file>.json` → render
  immediately with a freshness stamp (`fetched_at_unix` in every payload).
  No network on the render path; fully usable offline on last-synced data.
  Cache is keyed by semester so last semester never renders as current.
- [I] Refresh path: cache older than TTL, or pull-to-refresh → ensure
  session → resolve labels (§2) → fetch stale pages **serially** → parse →
  replace cache atomically (temp + rename) only on a good parse.
- [I] Drift guard: a parse failure, or `is_empty` on a previously non-empty
  page, **never overwrites** a good cache; it records a layout-drift
  warning and keeps stale-but-good data. First-fetch empty is legitimate
  for `results`, `marks_details`, `admit_card`, `disciplinary` [V empty or
  possibly empty at recon], not drift.
- [I] Dashboard-first sync: the dashboard fetch that nav discovery already
  needs also refreshes attendance %, today's TT, exam TT, holidays, notices,
  assignments count and announcements — the cheapest sync, and what makes
  manual refresh feel alive if sessions prove short.
- [I] Popup pages sync per registered course code, bounded by the course
  list (e.g. ~6–8 courses ⇒ that many extra fetches per full sync), still
  serial. A full stale sweep is therefore on the order of 25 in-scope
  pages (26 listed minus out-of-scope `hostel_fees` as routed) + 2×N
  popups, not per-screen traffic — the ERP sees a handful of requests per
  sync at human rate.
- [I] Change inbox: old-vs-new payload diffs ("Attendance 71% → 73%",
  "OD Pending → Approved", "Fees ₹X due by <date>") stored locally.
  [O]/gated: inbox UI, notifications, widgets and **background** sync stay
  gated until session lifetime is measured (guide: session survives
  ~24 h and refreshes without captcha, lockout known, concurrent-session
  behaviour safe). Until then sync is foreground and user-initiated; a
  stale widget is worse than none.

## 5. Captcha handling — open decision

[V] A text captcha exists on the login form (1.1): image `imgCaptcha`
delivered as a **data URI**, answer field `txtcaptcha`, refresh via the
**`GetLoginCaptcha` PageMethod** (1.4/1.14). The 23 Dec 2026 first live
exercise failed `LayoutChanged` **pre-captcha** (1.12) — no captcha was
reached, shown or answered, and the password was not sent. At
**10:04 IST the same day the captcha showed live** in the app, but the
submit ended **`OutcomeUnknown` at transport level**, before any
response classification (1.15) — so that attempt proves neither that
the captcha answer was accepted nor that it was wrong. The manual-entry
fix against the captured shape is implemented in source; live login is
still unproven. [O] The image format/dimensions
inside the data URI, whether refresh invalidates the prior answer, the
failure message, captcha frequency, and whether it gates re-login are
still uncaptured. Options as originally weighed — this section records the
trade-off:

| Option | How it would work | Costs / risks |
|---|---|---|
| **A. Manual entry (student solves)** [I] | App fetches login page, shows the captcha image, student types the answer, one user-initiated POST. `ErpError::CaptchaRequired` already models it. Cookie jar + Remember Me [O effect] make this rare if sessions are long. | Friction every fresh login; background sync impossible while expired; but simplest, most defensible posture (student's own login, solved by the student), no ToS/Play circumvention question. |
| **B. On-device model (Vitap Mate style)** [I] | A small OCR/classifier model in the app reads the captcha image locally and fills the answer; student confirms. Vitap Mate does this for VTOP. | [V, repo] Upstream's solver (767 LOC + model + 40 sample JPEGs) is trained on **VTOP's** captcha and does not transfer; a MasterSoft model needs a labelled sample set that can only be gathered in Phase 2 with consent, plus training/maintenance as the captcha changes. [O] Accuracy on this captcha unknown. Circumvents a deliberate control — ToS/Play deceptive-behaviour risk must be read before adopting; prior docs (PLAN F6, ARCHITECTURE §5) ruled automated solving **out**, so adopting B needs Kunal's explicit reversal with that reading in hand. |
| **C. WebView login fallback** [I] | Student logs in inside the "Open ERP" WebView; app adopts the resulting session cookies for sync. | Escape hatch if login gains unmodelable steps; typing credentials into a WebView must never be the presented normal flow. Always available regardless of A/B. |
| **D. Captcha-solving service** | Send image to a third-party solver. | **Not planned** [I]: credential-adjacent data leaves the device; ruled out in repo docs. |

[O] Decision inputs still to supply: captcha frequency (1.5), refresh
invalidation, session lifetime (1.7), Remember Me effect (1.6),
failure/lockout behaviour (1.8), the MasterSoft/MITAOE terms reading, and
the live-login result (captcha live, submit transport-level
`OutcomeUnknown`, dashboard still uncaptured — 1.15). If sessions
last ~24 h+, A is
nearly free; if sessions die in ~30 min with captcha each time, A means
foreground-only sync (a shippable degraded mode [I]) and B's appeal — and
its policy cost — both rise. OTP, if capture finds one, follows A: surfaced
to the student, typed by the student, never harvested from SMS/email [I].

## 6. Session expiry and re-login design

- [O] Expiry signal and lifetime are unmeasured (1.7); the design must not
  assume either. [I] A fetch landing back on the login page (or whatever
  signal capture identifies) maps to `SessionExpired`.
- [V] The 23 Dec 2026 `LayoutChanged` failure (1.12) happened pre-captcha
  with the password not sent and no budget consumed. [I] It is therefore
  neither an auth failure nor a `SessionExpired` signal: it must not count
  against the auth circuit breaker or any attempt budget. The real login
  form has since been captured (1.4/1.14), the fix implemented in
  source, and the captcha shown live (1.15).
- [V] The 23 Dec 2026 10:04 IST submit ended `OutcomeUnknown` at
  **transport level**, before classification (1.15): it is not an auth
  verdict of any kind, and whether the ERP counted it is unknown, so
  the gate treats it as an abandoned attempt — app-side 30 s base
  cooldown (`until = abandon_time + 30 s`; a displayed "2 s" is just
  the `until − now` remainder, not an ERP-imposed wait or lockout).
  No blind retry; the next step is the browser sitting with a
  Kunal-read captcha to capture the dashboard size/redirect/
  `Set-Cookie` (1.15), not repeated app submits.
- [I] On expiry: discard the label→href map, keep all caches, mark data
  stale with its freshness stamp, and nudge — "session expired, tap to log
  in again". Screens keep rendering cache; nothing blanks, nothing zeroes.
- [O] **Doc conflict to resolve before coding:** `ERP-DATA-LAYER.md`
  sketches silent re-login once with the sealed password + one retry;
  `ARCHITECTURE.md` §5 / PLAN F6–F8 say **no silent auto-relogin** —
  sealed password may prefill, submission with captcha is always
  user-initiated. The stricter rule governs until measurements (1.5–1.8)
  prove a captcha-free refresh exists; if silent re-login is ever enabled,
  it is capped at **one** attempt, then surfaces to the user — no loops,
  precisely because lockout behaviour is unknown.
- [I] Auth-safety hard rules, implemented before any real login: one
  user-initiated attempt = one login POST; never retry after
  `InvalidCredentials` or captcha failure without explicit user action;
  exponential backoff + circuit breaker on auth failure across sync,
  pull-to-refresh and any periodic work; detect password-change/
  expired-password signals and stop rather than replay a dead password;
  if concurrent-session invalidation is ever observed, warn before login
  and never re-login unprompted.
- [I] Writes under expiry: a write whose POST outcome is unknown (network
  died, session expired mid-submit) is labelled unknown with a "check in
  ERP" action, never silently re-sent — duplicate OD/grievance submissions
  are the student's problem to explain otherwise.

## 7. Rate and politeness rules

[I] throughout — design commitments, since no ERP rate limit is published
or measured [O]:

1. **Own credentials, own device, own data only.** The app logs in as the
   student, on the student's phone, fetches only that student's pages. No
   other student's data is fetched, parsed or stored; division notices or
   mentor lists embedding other names render as served, never extracted.
   No credential or cookie ever leaves the device; v1 has no backend.
2. **Cache-first, TTL-bound.** Reads come from cache (§4); the ERP is hit
   only when a page's TTL (6 h / 24 h / 7 d, §3) has lapsed or the student
   explicitly refreshes. No per-screen, per-widget or polling traffic.
3. **Serial, single-session.** Fetches are serialised per session, one
   session at a time; no parallel hammering. Dashboard-first (§4) collapses
   most refreshes into 1 fetch + only the stale detail pages.
4. **Infrequent sync.** Foreground/user-initiated until the §4 gate passes;
   any future periodic worker respects the same TTLs, backs off on 5xx,
   and stops entirely on auth failure (§6 circuit breaker).
5. **Human-portal shape.** Same pages the portal serves the student's
   browser, in menu order; source preference rendered HTML > print views >
   undocumented XHR/JSON > PDF parsing. No unofficial mobile-API reverse
   engineering beyond what the student's own session calls, no scraping of
   third-party sites, PDFs are host downloads into Docs, not parsed.
6. **No probing.** No failed-login experiments (1.8), no URL guessing (§2),
   no load/rate-limit discovery by stress. If the college/MasterSoft asks
   the project to stop, distribution pauses first, discussion second.

## 8. What remains unverified, and Phase 2 verification

Everything [O] above, collected: login mechanics still open (identifier
type is settled — email-form username browser-proven, bare numeric ID
rejected, app normalises bare ID to college email, password unchanged,
no login-path regression since `9baa8802`, §1.16; hidden tokens beyond the
captured `hdnusername`/`hdnpassword`; action/method and full POST shape
beyond the captured `btnLogin`/`__EVENTTARGET` postback, §1.14; captcha
frequency/format/failure and refresh invalidation; Remember Me effect;
post-login dashboard size/redirect chain/`Set-Cookie` and post-login
cookie attributes (unauthenticated root `302`, 63,127 B login page and
host-only `ASP.NET_SessionId` `Path=/` `Secure` `HttpOnly` are captured,
§1.15 — dashboard capture pending the browser sitting with a
Kunal-read captcha);
live login itself, still unproven: captcha shows live since 23 Dec 2026
10:04 IST but the submit ended transport-level `OutcomeUnknown` before
classification, §1.15);
session lifetime, idle/absolute expiry, concurrent-session behaviour
and wording, expiry signal; lockout policy and wording (neither verified
by the 18:58 IST identifier finding, §1.16 — and no further variant
attempts against the live ERP to probe them); per-page request mechanics (form fields,
popup endpoints, toggle posts, HTML-vs-JSON); SGPA/grade/credit schema
(Result/Marks empty [V]); assignments detail; admit-card columns/download
at first issue; generic-tab columns; whether attendance % counts OD;
assessment scheme; instalment/fine + hostel-figure + receipt source
(Fees Details tab vs OUT OF SCOPE payment pages); 75% threshold and
condonation rules as college policy (app-side config until sourced);
dashboard TTL 1 h vs 6 h; MasterSoft/MITAOE automated-access terms.

**Phase 2 verifies these with Kunal's friend's consent** [I, per repo
protocol] — the friend is the MITAOE student whose account recon used;
he is recon participant, fixture capturer and device tester, the only
live-login dependency. Rules:

1. **Consent and custody.** Capture happens in a student-present session
   with the friend's own login, entered by him via the secure-card flow —
   credentials never pasted into chat, never recorded in the repo, never
   used by an agent unattended. Scope agreed up front: which pages, reads
   only, no write submits and no payment during capture — the Online
   Payment pages are OUT OF SCOPE and are not opened for capture either.
2. **Capture.** For each in-scope page (25 of 26 listed; `hostel_fees`
   as routed is out of scope): response body (HTML or JSON) +
   request shape (method, label→href resolution, form fields, popup
   endpoints, toggle posts) and the full login sequence. Note session
   lifetime by observation over days, captcha-on-relogin, Remember Me
   effect, concurrent-session behaviour, expiry signal. Lockout policy by
   asking, never by failed-login probing. Encrypted hrefs themselves are
   never committed — only the label route.
3. **Redact before repo.** Preferred: structural rebuild — rebuild each
   fixture with invented values (name, identifier, marks, amounts, photo
   URLs, hidden tokens, encrypted hrefs) preserving structure; the original
   capture never enters the repo. Scrubbed originals only with scripted
   redaction + second-person grep (scrubber ≠ reviewer). Never another
   student's data in any form. A fixture still saying MOCK means that
   page's extraction is unverified, even if its columns are [V].
4. **Rewrite extraction page by page.** Each parser's mock `data-*`
   scanning is replaced with real-layout extraction; typed output, error
   contract and `PageSpec` entries do not change; generic pages gain typed
   columns only where capture verifies them; builders stop returning
   `ReconPending` one page at a time as mechanics are verified. The §5
   captcha decision and §6 re-login conflict are settled with the measured
   numbers, by Kunal, before the login machine is coded.
5. **Verify.** Parser tests against redacted-real fixtures with asserted
   values; `is_empty`/layout-error paths get a deliberately broken fixture
   each; then a live end-to-end sync on the friend's phone compares app
   numbers against the portal screen-by-screen (attendance %, internal
   marks totals, fee balance) before anything ships. Result/Marks Details
   and Admit Card are re-verified the first time they are non-empty — the
   SGPA schema stays provisional and the planner hidden until then.
6. **Thereafter.** ERP drift becomes a visible warning + stale-but-good
   cache (§4), not wrong numbers; the drift loop is friend reports →
   capture under this protocol → parser fix + golden → CI → release.
