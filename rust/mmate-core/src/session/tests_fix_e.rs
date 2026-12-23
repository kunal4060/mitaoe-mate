//! FIX E (23 Dec 2026): scripted real-shape current-term
//! discovery. The semester truth is docs/SEMESTER-SYSTEM-FIX-H-23DEC.md
//! (browser-proven 12:44 IST, 23 Dec 2026): no global picker, Sem
//! III fixed, session DECEMBER 2026, attendance dropdown III with
//! I/II also offered, results radios I/II only, course/marks no
//! picker. These tests drive `fetch_semesters` (term discovery:
//! Course Registered → Attendance Details → Internal Marks →
//! dashboard/admit-card corroboration) over a scripted transport with invented rows in the
//! verified real shapes — no mock-fixture markers, no network, no
//! real credential, and no payment page is ever requested.
//!
//! The older mock-fixture discovery assertions in `tests.rs`
//! (`Sem 5 (2026-27)` from `data-mock-*` fixtures) are quarantined
//! plumbing checks only; this file is the real-shape proof.

use std::fs;
use std::sync::Arc;

use erp_client::mock::ScriptedTransport;
use erp_proto::http::Method;

use super::*;
use crate::Shared;

const LOGIN_PAGE: &str = r#"<!DOCTYPE html><html><body>
<h1>Student Login</h1>
<form action="/enc-session-1/authenticate" method="post">
  <input type="hidden" name="_token" value="mock-token-1">
  <input type="text" name="txtUserId" placeholder="User ID">
  <input type="password" name="txtPassword">
  <img src="/enc-session-1/captcha.png" alt="Captcha">
  <input type="text" name="txtCaptcha" placeholder="Enter captcha">
  <input type="submit" name="btnLogin" value="Login">
</form>
</body></html>"#;

/// Post-login landing: real menu labels (payment items in place,
/// never navigated) plus the Class Time Table dashboard grid —
/// discovery's corroborating hops read it label-free.
const DASHBOARD_PAGE: &str = r#"<!DOCTYPE html><html><body>
<div>Academic</div>
<div>Student Related</div>
<a href="/enc-session-1/online-payment">Online Payment</a>
<a href="/enc-session-1/payment-history">Payment History</a>
<a href="/enc-session-1/my-time-table">My Time Table</a>
<a href="/enc-session-1/student-complete-detail">Student Complete Detail</a>
<a href="/enc-session-1/apply-exam-fees">Apply for Exam Fees</a>
<a href="/enc-session-1/student-attendance-details">Student Attendance Details</a>
<div>Examination</div>
<div>Student Related</div>
<a href="/enc-session-1/admit-card">ADMIT CARD</a>
<h3>Class Time Table</h3>
<table>
<tr><th>Time</th><th>Day</th><th>Monday</th><th>Tuesday</th><th>Wednesday</th>
<th>Thursday</th><th>Friday</th><th>Saturday</th></tr>
<tr><td>09:00-10:00</td><td></td><td>2310212T</td><td></td><td>2310218T</td>
<td></td><td>2310212T</td><td></td></tr>
</table>
</body></html>"#;

/// Student Complete Detail parent: plain navigable tab anchors.
const TABS_PAGE: &str = r#"<!DOCTYPE html><html><body>
<a href="/enc-session-1/tab/personal">Personal Details</a>
<a href="/enc-session-1/tab/fees">Fees Details</a>
<a href="/enc-session-1/tab/course-registered">Course Registered</a>
<a href="/enc-session-1/tab/attendance">Attendance Details</a>
<a href="/enc-session-1/tab/internal-marks">Internal Marks</a>
<a href="/enc-session-1/tab/results">Result Details</a>
</body></html>"#;

/// Course Registered tab, real nine-header shape. Bare heading:
/// rows print semester III, no session anywhere on the page, so
/// discovery must continue to the next label source.
const COURSE_TAB: &str = r##"<!DOCTYPE html><html><body>
<h2>Course Registered</h2>
<table class="grid">
<tr><th>Course Code</th><th>Course Name</th><th>Course Credit</th>
<th>Semester</th><th>Section</th><th>Course Status</th><th>Course Type</th>
<th>Exam Type</th><th>Registration Type</th></tr>
<tr><td><a href="#">2310212T</a></td><td>Sample Programming</td><td>3</td>
<td>III</td><td>A</td><td>Registered</td><td>Theory</td>
<td>Regular</td><td>Regular</td></tr>
<tr><td><a href="#">2310214L</a></td><td>Sample Programming Lab</td><td>1</td>
<td>III</td><td>A</td><td>Registered</td><td>Lab</td>
<td>Regular</td><td>Regular</td></tr>
</table>
<button>Registration Slip</button>
</body></html>"##;

/// Attendance Details tab, real Shape A: Attendance Type radios
/// (Semester checked), semester dropdown selected III with I/II
/// also offered, summary block, nine-column subject table. No
/// session printed: corroborates III, completes nothing alone.
const ATTENDANCE_TAB: &str = r#"<!DOCTYPE html><html><body>
<form id="form1">
<span>Attendance Type</span>
<input type="radio" name="attendanceType" value="Semester" checked>Semester
<input type="radio" name="attendanceType" value="Session">Session
<span>Semester</span>
<select name="semester">
<option value="I">I</option><option value="II">II</option>
<option value="III" selected>III</option></select>
<table>
<tr><td>Total Classes</td><td>40</td></tr>
<tr><td>Present</td><td>36</td></tr>
<tr><td>Absent</td><td>4</td></tr>
<tr><td>OD</td><td>0</td></tr>
<tr><td>%</td><td>90.00</td></tr>
</table>
<table>
<tr><th>Course Code</th><th>Course Name</th><th>Component</th>
<th>Course Type</th><th>Faculty Name</th><th>Total Classes</th>
<th>Present</th><th>Absent</th><th>%</th></tr>
<tr><td><a href="/enc-session-1/attendance-history-2310212T">2310212T</a></td>
<td>Sample Programming</td><td>Theory</td><td>Regular</td>
<td>Sample Faculty</td><td>20</td><td>18</td><td>2</td><td>90.00</td></tr>
<tr><td><a href="/enc-session-1/attendance-history-2310218T">2310218T</a></td>
<td>Sample Physics</td><td>Theory</td><td>Regular</td>
<td>Sample Faculty Two</td><td>20</td><td>18</td><td>2</td><td>90.00</td></tr>
</table>
</form>
</body></html>"#;

/// Internal Marks tab, real Shape A: session DECEMBER 2026 in the
/// heading parenthetical and on every row, no semester printed.
/// This is the hop that completes the composition.
const MARKS_TAB: &str = r#"<!DOCTYPE html><html><body>
<h2>Internal Marks (Session DECEMBER 2026)</h2>
<table>
<tr><th>Show</th><th>SESSION NAME</th><th>COURSE NAME</th><th>Internal Mark</th></tr>
<tr><td><a href="/enc-session-1/marks-detail-2310212T">2310212T</a></td>
<td>DECEMBER 2026</td><td>Sample Programming</td><td>14</td></tr>
<tr><td><a href="/enc-session-1/marks-detail-2310214L">2310214L</a></td>
<td>DECEMBER 2026</td><td>Sample Programming (Practical)</td><td>25</td></tr>
</table>
</body></html>"#;

/// Admit Card page, real shape, past row only: corroborating
/// evidence that matches no known label, so it completes nothing.
const ADMIT_CARD_PAST_ONLY: &str = r#"<!DOCTYPE html><html><body>
<h2>Exam Hall Ticket</h2>
<table>
<tr><th scope="col">Session</th><th scope="col">Registration Type</th>
<th scope="col">Semester</th><th scope="col">Course</th>
<th scope="col">Exam Type</th><th scope="col">Download</th></tr>
<tr><td>DECEMBER 2025</td><td>Regular</td><td>I</td>
<td>Sample Course</td><td>Regular</td>
<td><a href="/enc-session-1/hall-ticket">Hall Ticket</a></td></tr>
</table>
</body></html>"#;

fn core_with(name: &str, transport: Arc<ScriptedTransport>) -> (Arc<Core>, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("mmate-core-fix-e-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let core = Core::for_test_on(
        &dir,
        Shared {
            erp_test_transport: Some(transport),
            ..Shared::default()
        },
    )
    .into_arc();
    (core, dir)
}

async fn sign_in(core: &Core, transport: &ScriptedTransport) {
    transport.push_redirect("/login", Vec::new());
    transport.push_html(LOGIN_PAGE);
    transport.push_response(
        200,
        vec![("Content-Type".to_string(), "image/png".to_string())],
        Vec::new(),
        b"\x89PNG-mock-captcha".to_vec(),
    );
    core.fetch_login_challenge("f".into(), "MOCK0000001".into(), "mock-password".into())
        .await
        .unwrap();
    transport.push_redirect(
        "/enc-session-1/home",
        vec!["sid=mock-session; Path=/; Secure; HttpOnly".to_string()],
    );
    transport.push_html(DASHBOARD_PAGE);
    core.submit_login("f".into(), "Ab3dE".into(), false)
        .await
        .unwrap();
}

fn request_paths(transport: &ScriptedTransport) -> Vec<String> {
    transport
        .requests()
        .iter()
        .map(|request| {
            request
                .url
                .strip_prefix("https://mitaoe.mastersofterp.in")
                .unwrap_or(&request.url)
                .to_string()
        })
        .collect()
}

fn assert_no_payment_requested(transport: &ScriptedTransport) {
    for path in request_paths(transport) {
        for banned in ["payment", "pay-now", "exam-fees", "checkout"] {
            assert!(
                !path.to_ascii_lowercase().contains(banned),
                "payment surface requested: {path}"
            );
        }
    }
}

/// Script one discovery pass: each tab hop is SCD parent + tab.
fn script_discovery(transport: &ScriptedTransport, tabs_page: &str, pages: &[&str]) {
    for page in pages {
        transport.push_html(tabs_page);
        transport.push_html(page);
    }
}

fn assert_term_iii_december_2026(core: &Core) {
    let term = core.erp_current_term().expect("current term stored");
    assert_eq!(term.semester(), "III");
    assert_eq!(term.session(), "DECEMBER 2026");
}

#[tokio::test]
async fn real_shape_discovery_course_attendance_marks_composes_iii_december_2026() {
    let transport = Arc::new(ScriptedTransport::new());
    let (core, dir) = core_with("real-shape", transport.clone());
    sign_in(&core, &transport).await;
    assert!(core.erp_current_term().is_none(), "no term stored yet");
    let before = transport.requests().len();

    // Course (III only) → Attendance (III corroborated, no
    // session) → Internal Marks (DECEMBER 2026): no page alone
    // carries both labels; the composition does, and discovery
    // stops there — the timetable hop is never spent.
    script_discovery(
        &transport,
        TABS_PAGE,
        &[COURSE_TAB, ATTENDANCE_TAB, MARKS_TAB],
    );
    let semesters = core.fetch_semesters("f".into()).await.unwrap();
    assert_eq!(semesters.items.len(), 1, "{semesters:?}");
    assert_eq!(semesters.items[0].name, "III (DECEMBER 2026)");
    assert_eq!(
        semesters.selected.as_deref(),
        Some(semesters.items[0].id.as_str()),
        "the one fixed term is picked, not left for a picker"
    );
    assert_eq!(
        core.selected_semester().as_deref(),
        Some(semesters.items[0].id.as_str())
    );
    assert_term_iii_december_2026(&core);
    assert_eq!(
        request_paths(&transport)[before..],
        [
            "/enc-session-1/student-complete-detail",
            "/enc-session-1/tab/course-registered",
            "/enc-session-1/student-complete-detail",
            "/enc-session-1/tab/attendance",
            "/enc-session-1/student-complete-detail",
            "/enc-session-1/tab/internal-marks",
        ],
        "exact discovery hop order, stopping at completion"
    );
    assert_eq!(transport.remaining(), 0, "script fully consumed");
    assert_eq!(transport.count_method(Method::Post), 1, "login POST only");
    assert_no_payment_requested(&transport);
    let _ = fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn decorated_tab_anchors_still_resolve_for_discovery() {
    // Tab anchors wrapped in icon/badge/arrow decoration, as
    // MasterSoft-style themes render them: the visible label is
    // still the tab label, so discovery resolves by label and
    // composes the same term. (Signed-in classification already
    // strips this decoration in menu.rs; tab resolution must too.)
    let decorated_tabs = r#"<!DOCTYPE html><html><body>
<a href="/enc-session-1/tab/course-registered"><span class="material-icons">menu_book</span><span>Course Registered</span><span class="badge">2</span></a>
<a href="/enc-session-1/tab/attendance"><i class="fa fa-calendar"></i> Attendance Details <span aria-hidden="true">›</span></a>
<a href="/enc-session-1/tab/internal-marks"><span class="material-symbols-outlined">assignment</span> Internal Marks</a>
<a href="/enc-session-1/tab/results"><span class="material-icons">emoji_events</span> Result Details</a>
</body></html>"#;
    let transport = Arc::new(ScriptedTransport::new());
    let (core, dir) = core_with("decorated-tabs", transport.clone());
    sign_in(&core, &transport).await;

    script_discovery(
        &transport,
        decorated_tabs,
        &[COURSE_TAB, ATTENDANCE_TAB, MARKS_TAB],
    );
    let semesters = core.fetch_semesters("f".into()).await.unwrap();
    assert_eq!(semesters.items[0].name, "III (DECEMBER 2026)");
    assert_term_iii_december_2026(&core);
    assert_eq!(transport.remaining(), 0, "script fully consumed");
    assert_no_payment_requested(&transport);
    let _ = fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn postback_tab_anchors_refuse_honestly_without_a_guessed_post() {
    // Every SCD tab is an ASP.NET `__doPostBack` anchor: tab
    // mechanics are uncaptured (FIX H §4), so discovery must not
    // invent a postback POST or a term. Each tab hop fails
    // page-class, the label-free timetable completes nothing, and
    // fetch_semesters refuses honestly with nothing stored.
    let postback_tabs = r#"<!DOCTYPE html><html><body>
<form id="form1" method="post" action="./StudentCompleteDetail.aspx">
<input type="hidden" name="__VIEWSTATE" value="mock-viewstate">
<a id="ctl00_lnkCourse" href="javascript:__doPostBack('ctl00$lnkCourse','')">Course Registered</a>
<a id="ctl00_lnkAttendance" href="javascript:__doPostBack('ctl00$lnkAttendance','')">Attendance Details</a>
<a id="ctl00_lnkMarks" href="javascript:__doPostBack('ctl00$lnkMarks','')">Internal Marks</a>
<a id="ctl00_lnkResult" href="javascript:__doPostBack('ctl00$lnkResult','')">Result Details</a>
</form>
</body></html>"#;
    let transport = Arc::new(ScriptedTransport::new());
    let (core, dir) = core_with("postback-tabs", transport.clone());
    sign_in(&core, &transport).await;
    let before = transport.requests().len();

    // Three tab hops read the parent and stop; the dashboard hop
    // reads the landing grid and the admit-card hop its past-only
    // rows. Nothing else is scripted: any guessed tab POST or
    // extra fetch fails the script.
    transport.push_html(postback_tabs);
    transport.push_html(postback_tabs);
    transport.push_html(postback_tabs);
    transport.push_html(DASHBOARD_PAGE);
    transport.push_html(ADMIT_CARD_PAST_ONLY);
    let error = core
        .fetch_semesters("f".into())
        .await
        .expect_err("postback tabs name no term");
    let CoreError::Other { reason } = error else {
        panic!("honest refusal expected, got {error:?}");
    };
    assert!(
        reason.starts_with("Couldn't read the ERP pages that name your current term"),
        "tab-label drift is a read failure, never \"unnamed\": {reason}"
    );
    assert!(core.erp_current_term().is_none(), "no term guessed/stored");
    assert!(core.selected_semester().is_none(), "no pick invented");
    assert_eq!(
        request_paths(&transport)[before..],
        [
            "/enc-session-1/student-complete-detail",
            "/enc-session-1/student-complete-detail",
            "/enc-session-1/student-complete-detail",
            "/enc-session-1/home",
            "/enc-session-1/admit-card",
        ],
        "parent reads + corroborating hops only; no tab target requested"
    );
    assert_eq!(transport.remaining(), 0, "script fully consumed");
    assert_eq!(transport.count_method(Method::Post), 1, "login POST only");
    assert_no_payment_requested(&transport);
    let _ = fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn all_panes_page_parses_each_tab_from_its_own_pane_only() {
    // Bootstrap-style SCD: every pane rendered inline on one page
    // (inactive panes present in the DOM), tab anchors navigable,
    // and each tab GET returns the same all-panes page. Each
    // parser must anchor its own pane: the Results pane's checked
    // II radio and the Fees pane's rows are traps that must not
    // relabel the term, and no pane's rows leak into another.
    let all_panes = format!(
        r#"<!DOCTYPE html><html><body>
<ul class="nav nav-tabs">
<li><a href="/enc-session-1/tab/course-registered">Course Registered</a></li>
<li><a href="/enc-session-1/tab/attendance">Attendance Details</a></li>
<li><a href="/enc-session-1/tab/internal-marks">Internal Marks</a></li>
<li><a href="/enc-session-1/tab/results">Result Details</a></li>
<li><a href="/enc-session-1/tab/fees">Fees Details</a></li>
</ul>
<div class="tab-content">
<div class="tab-pane active" id="pane-course">{COURSE_TAB}</div>
<div class="tab-pane" id="pane-attendance">{ATTENDANCE_TAB}</div>
<div class="tab-pane" id="pane-marks">{MARKS_TAB}</div>
<div class="tab-pane" id="pane-results">
<h2>Result Details</h2>
<input type="radio" name="resultSemester" value="I">I
<input type="radio" name="resultSemester" value="II" checked>II
</div>
<div class="tab-pane" id="pane-fees">
<table>
<tr><th>Academic Year</th><th>Semester</th><th>Fees Type</th>
<th>Receipt Date</th><th>Receipt No</th><th>Actual Fees</th><th>Paid</th>
<th>Fees Outstanding</th><th>Excess Fees</th><th>Cancelled</th></tr>
<tr><td>2026-27</td><td>III</td><td>Tuition Fee</td><td>01-08-2026</td>
<td><a href="/enc-session-1/receipt-secret">RCPT-001</a></td>
<td>1,10,000.00</td><td>1,10,000.00</td><td>0.00</td><td>0.00</td><td>NO</td></tr>
</table>
</div>
</div>
</body></html>"#
    );
    let transport = Arc::new(ScriptedTransport::new());
    let (core, dir) = core_with("all-panes", transport.clone());
    sign_in(&core, &transport).await;

    // Parent and every tab answer with the same all-panes page.
    for _ in 0..3 {
        transport.push_html(&all_panes);
        transport.push_html(&all_panes);
    }
    let semesters = core.fetch_semesters("f".into()).await.unwrap();
    assert_eq!(semesters.items[0].name, "III (DECEMBER 2026)");
    assert_term_iii_december_2026(&core);
    assert_eq!(transport.remaining(), 0, "script fully consumed");
    assert_eq!(transport.count_method(Method::Post), 1, "login POST only");
    assert_no_payment_requested(&transport);
    let _ = fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn labels_missing_everywhere_is_an_honest_refusal_never_a_guess() {
    // Session missing: every page parses in its real shape but
    // none prints a session (course rows III, attendance with no
    // combobox selected, Shape B marks with no session column,
    // label-free dashboard, past-only admit card). Semester
    // alone is not a term.
    let attendance_no_combobox = ATTENDANCE_TAB.replace(
        "<option value=\"III\" selected>III</option>",
        "<option value=\"III\">III</option>",
    );
    let marks_shape_b = r#"<!DOCTYPE html><html><body>
<h2>Internal Marks</h2>
<table>
<tr><th>Sr. No.</th><th>Subject Code</th><th>Subject Name</th>
<th>Obtained Marks</th></tr>
<tr><td>1</td><td>2310212T</td><td>Sample Programming</td><td>22</td></tr>
</table>
</body></html>"#;
    let transport = Arc::new(ScriptedTransport::new());
    let (core, dir) = core_with("labels-missing-session", transport.clone());
    sign_in(&core, &transport).await;
    script_discovery(
        &transport,
        TABS_PAGE,
        &[COURSE_TAB, &attendance_no_combobox, marks_shape_b],
    );
    transport.push_html(DASHBOARD_PAGE);
    transport.push_html(ADMIT_CARD_PAST_ONLY);
    let error = core
        .fetch_semesters("f".into())
        .await
        .expect_err("no session printed anywhere");
    let CoreError::Other { reason } = error else {
        panic!("honest refusal expected, got {error:?}");
    };
    assert!(
        reason.contains("didn't name your current semester"),
        "{reason}"
    );
    assert!(core.erp_current_term().is_none(), "no term guessed/stored");
    assert!(core.selected_semester().is_none(), "no pick invented");
    assert_eq!(transport.remaining(), 0, "every label source was tried");
    assert_no_payment_requested(&transport);
    let _ = fs::remove_dir_all(&dir);

    // Semester missing: course page drifted (page-class failure,
    // discovery falls through), attendance prints no selected
    // semester, marks print only the session. Session alone is
    // not a term either — and the printed session must not be
    // paired with an invented semester.
    let transport = Arc::new(ScriptedTransport::new());
    let (core, dir) = core_with("labels-missing-semester", transport.clone());
    sign_in(&core, &transport).await;
    script_discovery(
        &transport,
        TABS_PAGE,
        &[
            "<html><body><p>Course list unavailable</p></body></html>",
            &attendance_no_combobox,
            MARKS_TAB,
        ],
    );
    transport.push_html(DASHBOARD_PAGE);
    transport.push_html(ADMIT_CARD_PAST_ONLY);
    let error = core
        .fetch_semesters("f".into())
        .await
        .expect_err("no semester printed anywhere");
    // The drifted course page is a read failure with its own
    // reason — distinct from labels simply being absent.
    let CoreError::Other { reason } = error else {
        panic!("honest refusal expected, got {error:?}");
    };
    assert!(
        reason.starts_with("Couldn't read the ERP pages that name your current term"),
        "{reason}"
    );
    assert!(core.erp_current_term().is_none(), "no term guessed/stored");
    assert!(core.selected_semester().is_none(), "no pick invented");
    assert_eq!(transport.remaining(), 0, "every label source was tried");
    assert_no_payment_requested(&transport);
    let _ = fs::remove_dir_all(&dir);
}
