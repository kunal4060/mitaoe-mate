//! Sitting-ready wiring proof (23 Dec 2026): the whole read path
//! the captcha sitting will exercise — login dance → menu/tab/
//! dashboard GET fallback → real-shape parse → record shape —
//! plus popup row-href discovery, against a scripted transport.
//! Invented credentials, invented session hrefs, invented rows
//! in the verified 22 Dec 2026 shapes
//! (docs/REAL-STRUCTURE-ANALYSIS-22DEC.md). No network, no real
//! credential, and no payment page is ever requested: the menu
//! carries the three excluded payment items in their real
//! positions and every request URL is asserted clean.

use std::sync::Arc;

use erp_client::mock::ScriptedTransport;
use erp_client::{
    ChallengeFetch, ClientError, ErpClient, ErpClientConfig, LoginCredentials, SessionState,
};
use erp_proto::error::ErpError;
use erp_proto::http::Method;
use erp_proto::pagespec::{self, Query};
use erp_proto::types::{AttendanceStatus, Weekday};

const NOW: u64 = 1_800_000_000;
const ORIGIN: &str = "https://mitaoe.mastersofterp.in";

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

/// Post-login landing: real menu (payment items in place) plus
/// the Class Time Table dashboard widget grid
/// `[Time | Day | Monday..Saturday]`.
const DASHBOARD_PAGE: &str = r#"<!DOCTYPE html><html><body>
<div>Academic</div>
<div>Student Related</div>
<a href="/enc-session-1/online-payment">Online Payment</a>
<a href="/enc-session-1/payment-history">Payment History</a>
<a href="/enc-session-1/my-time-table">My Time Table</a>
<a href="/enc-session-1/student-complete-detail">Student Complete Detail</a>
<a href="/enc-session-1/apply-exam-fees">Apply for Exam Fees</a>
<a href="/enc-session-1/student-attendance-details">Student Attendance Details</a>
<div>Attendance Management</div>
<a href="/enc-session-1/od-apply">OD Apply by Student</a>
<div>Examination</div>
<div>Student Related</div>
<a href="/enc-session-1/admit-card">ADMIT CARD</a>
<h3>Class Time Table</h3>
<table>
<tr><th>Time</th><th>Day</th><th>Monday</th><th>Tuesday</th><th>Wednesday</th>
<th>Thursday</th><th>Friday</th><th>Saturday</th></tr>
<tr><td>09:00-10:00</td><td></td><td>2310212T</td><td></td><td>2310218T</td>
<td></td><td>2310212T</td><td></td></tr>
<tr><td>10:00-11:00</td><td></td><td></td><td>2310214L</td><td></td>
<td>2310214L</td><td></td><td></td></tr>
</table>
</body></html>"#;

/// Student Complete Detail landing: the verified tab anchors.
const STUDENT_DETAIL_PAGE: &str = r#"<!DOCTYPE html><html><body>
<a href="/enc-session-1/tab-personal">Personal Details</a>
<a href="/enc-session-1/tab-fees">Fees Details</a>
<a href="/enc-session-1/tab-attendance">Attendance Details</a>
<a href="/enc-session-1/tab-marks">Internal Marks</a>
<a href="/enc-session-1/tab-result">Result Details</a>
<a href="/enc-session-1/online-payment">Online Payment</a>
</body></html>"#;

/// Attendance Details tab, real 9-column shape; first cell is
/// the course-code link (navigable href in this script — the
/// postback variant is refused in the test below).
const ATTENDANCE_TAB: &str = r#"<!DOCTYPE html><html><body>
<table><tr><td>Total Classes</td><td>40</td></tr>
<tr><td>Present</td><td>36</td></tr><tr><td>Absent</td><td>4</td></tr>
<tr><td>OD</td><td>0</td></tr><tr><td>%</td><td>90.00</td></tr></table>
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
</body></html>"#;

/// Same tab, ASP.NET postback row links: popup mechanics
/// uncaptured, so discovery must refuse honestly.
const ATTENDANCE_TAB_POSTBACK: &str = r#"<!DOCTYPE html><html><body>
<table>
<tr><th>Course Code</th><th>Course Name</th><th>Component</th>
<th>Course Type</th><th>Faculty Name</th><th>Total Classes</th>
<th>Present</th><th>Absent</th><th>%</th></tr>
<tr><td><a id="ctl00_lvAttendanceDetails_ctrl0_lnkccode"
  href="javascript:__doPostBack('ctl00$lvAttendanceDetails$ctrl0$lnkccode','')">2310212T</a></td>
<td>Sample Programming</td><td>Theory</td><td>Regular</td>
<td>Sample Faculty</td><td>20</td><td>18</td><td>2</td><td>90.00</td></tr>
</table>
</body></html>"#;

const ATTENDANCE_POPUP: &str = r#"<!DOCTYPE html><html><body>
<p>Course Code: 2310212T</p>
<table>
<tr><th>Date</th><th>Slot</th><th>Status</th></tr>
<tr><td>01-12-2026</td><td>09:00-10:00 (Theory)</td><td>PRESENT</td></tr>
<tr><td>02-12-2026</td><td>09:00-10:00 (Theory)</td><td>ABSENT</td></tr>
</table>
</body></html>"#;

/// Fees Details tab, real 10-column shape, read-only. The
/// Receipt No link text is stored; its href never is.
const FEES_TAB: &str = r#"<!DOCTYPE html><html><body>
<table>
<tr><th>Academic Year</th><th>Semester</th><th>Fees Type</th>
<th>Receipt Date</th><th>Receipt No</th><th>Actual Fees</th><th>Paid</th>
<th>Fees Outstanding</th><th>Excess Fees</th><th>Cancelled</th></tr>
<tr><td>2026-27</td><td>III</td><td>Tuition Fee</td><td>01-08-2026</td>
<td><a href="/enc-session-1/receipt-secret">RCPT-001</a></td>
<td>1,10,000.00</td><td>1,10,000.00</td><td>0.00</td><td>0.00</td><td>NO</td></tr>
</table>
</body></html>"#;

/// Internal Marks tab, real shape A; `Show` cell is the
/// course-code link.
const MARKS_TAB: &str = r#"<!DOCTYPE html><html><body>
<table>
<tr><th>Show</th><th>SESSION NAME</th><th>COURSE NAME</th><th>Internal Mark</th></tr>
<tr><td><a href="/enc-session-1/marks-detail-2310212T">2310212T</a></td>
<td>DECEMBER 2026</td><td>Sample Programming</td><td>14</td></tr>
<tr><td><a href="/enc-session-1/marks-detail-2310214L">2310214L</a></td>
<td>DECEMBER 2026</td><td>Sample Programming (Practical)</td><td>25</td></tr>
</table>
</body></html>"#;

const MARKS_POPUP: &str = r#"<!DOCTYPE html><html><body>
<p>Course Code: 2310212T</p>
<table>
<tr><th>Assessment Type</th><th>Obtained</th></tr>
<tr><td>Unit Test 1</td><td>8</td></tr>
<tr><td>Assignment</td><td>6</td></tr>
</table>
</body></html>"#;

type Client = ErpClient<Arc<ScriptedTransport>>;

fn setup() -> (Arc<ScriptedTransport>, Client) {
    let transport = Arc::new(ScriptedTransport::new());
    let client = ErpClient::new(Arc::clone(&transport), ErpClientConfig::default());
    (transport, client)
}

/// The login dance exactly as the sitting will run it: challenge
/// fetch (manual captcha), one user-initiated POST, redirect to
/// the dashboard, menu discovered by label.
async fn login(transport: &ScriptedTransport, client: &mut Client) {
    login_with_dashboard(transport, client, DASHBOARD_PAGE).await;
}

async fn login_with_dashboard(transport: &ScriptedTransport, client: &mut Client, dashboard: &str) {
    transport.push_redirect("/login", Vec::new());
    transport.push_html(LOGIN_PAGE);
    transport.push_response(
        200,
        vec![("Content-Type".to_string(), "image/png".to_string())],
        Vec::new(),
        b"\x89PNG-mock-captcha".to_vec(),
    );
    let fetch = client
        .fetch_login_challenge_default_solver(NOW)
        .await
        .expect("challenge");
    assert!(matches!(fetch, ChallengeFetch::Challenge(_)));
    transport.push_redirect(
        "/enc-session-1/home",
        vec!["sid=mock-session; Path=/; Secure; HttpOnly".to_string()],
    );
    transport.push_html(dashboard);
    client
        .submit_login(
            &LoginCredentials {
                identifier: "MOCK0000001",
                password: "mock-password",
                captcha_answer: "Ab3dE",
                remember_me: false,
            },
            true,
            NOW,
        )
        .await
        .expect("login succeeds");
    assert_eq!(client.state(), SessionState::Active);
    assert_eq!(
        transport.count_method(Method::Post),
        1,
        "one permit, one POST"
    );
}

fn request_paths(transport: &ScriptedTransport) -> Vec<String> {
    transport
        .requests()
        .iter()
        .map(|request| {
            request
                .url
                .strip_prefix(ORIGIN)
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

#[tokio::test]
async fn sitting_read_path_timetable_attendance_fees_marks_and_popups() {
    let (transport, mut client) = setup();
    login(&transport, &mut client).await;

    // Dashboard widget page: builder ReconPending → GET fallback
    // of the landing page → real grid parse → slot records.
    transport.push_html(DASHBOARD_PAGE);
    let timetable = client
        .fetch_page(&pagespec::TIMETABLE, &Query::NONE, NOW)
        .await
        .expect("timetable from dashboard widget");
    assert_eq!(timetable.slots.len(), 5);
    let first = &timetable.slots[0];
    assert_eq!(first.weekday, Weekday::Mon);
    assert_eq!(first.course_code, "2310212T");
    assert_eq!(first.slot_label, "09:00-10:00");
    assert_eq!((first.start_min, first.end_min), (Some(540), Some(600)));
    assert!(!pagespec::TIMETABLE.is_empty(&timetable));

    // Tab page: menu → Student Complete Detail → Attendance
    // Details tab anchor → GET fallback → real 9-column parse.
    transport.push_html(STUDENT_DETAIL_PAGE);
    transport.push_html(ATTENDANCE_TAB);
    let attendance = client
        .fetch_page(&pagespec::ATTENDANCE, &Query::NONE, NOW)
        .await
        .expect("attendance tab");
    assert_eq!(
        (
            attendance.summary.total,
            attendance.summary.present,
            attendance.summary.absent,
            attendance.summary.od
        ),
        (40, 36, 4, 0)
    );
    assert_eq!(attendance.courses.len(), 2);
    let course = &attendance.courses[0];
    assert_eq!(course.course_code, "2310212T");
    assert_eq!(course.component.as_deref(), Some("Theory"));
    assert_eq!(course.faculty_name.as_deref(), Some("Sample Faculty"));
    assert_eq!(course.classes_od, None, "shape A prints no per-subject OD");
    assert_eq!(course.erp_percent, Some(90.0));

    // Popup page, no caller href: parent tab re-fetched, row
    // link discovered by course code, builder GETs it, popup
    // table parses to date-wise entries.
    transport.push_html(STUDENT_DETAIL_PAGE);
    transport.push_html(ATTENDANCE_TAB);
    transport.push_html(ATTENDANCE_POPUP);
    let args = [("course_code", "2310212T")];
    let history = client
        .fetch_page(
            &pagespec::ATTENDANCE_HISTORY,
            &Query {
                term: None,
                args: &args,
                discovered_href: None,
            },
            NOW,
        )
        .await
        .expect("attendance history popup");
    assert_eq!(history.course_code, "2310212T");
    assert_eq!(history.entries.len(), 2);
    assert_eq!(history.entries[0].date, "2026-12-01");
    assert_eq!(history.entries[0].status, AttendanceStatus::Present);
    assert_eq!(history.entries[1].status, AttendanceStatus::Absent);

    // Fees tab: read-only ledger, exact paise, receipt link
    // text stored and href nowhere in the record.
    transport.push_html(STUDENT_DETAIL_PAGE);
    transport.push_html(FEES_TAB);
    let fees = client
        .fetch_page(&pagespec::FEES, &Query::NONE, NOW)
        .await
        .expect("fees tab");
    assert_eq!(fees.rows.len(), 1);
    assert_eq!(fees.rows[0].category, "Tuition Fee");
    assert_eq!(fees.rows[0].applied_paise, 11_000_000);
    assert_eq!(fees.rows[0].paid_paise, 11_000_000);
    assert_eq!(fees.rows[0].outstanding_paise, 0);
    assert_eq!(fees.rows[0].receipt_no.as_deref(), Some("RCPT-001"));
    let fees_json = serde_json::to_string(&fees).expect("fees record JSON");
    assert!(
        !fees_json.contains("receipt-secret"),
        "receipt href leaked into record: {fees_json}"
    );

    // Internal Marks tab + its popup, same discovery route.
    transport.push_html(STUDENT_DETAIL_PAGE);
    transport.push_html(MARKS_TAB);
    let marks = client
        .fetch_page(&pagespec::INTERNAL_MARKS, &Query::NONE, NOW)
        .await
        .expect("internal marks tab");
    assert_eq!(marks.session.as_deref(), Some("DECEMBER 2026"));
    assert_eq!(marks.courses.len(), 2);
    assert_eq!(marks.courses[0].course_code, "2310212T");
    assert_eq!(marks.courses[0].obtained, Some(14.0));
    assert!(marks.courses[0].components.is_empty());

    transport.push_html(STUDENT_DETAIL_PAGE);
    transport.push_html(MARKS_TAB);
    transport.push_html(MARKS_POPUP);
    let detail = client
        .fetch_page(
            &pagespec::INTERNAL_MARKS_DETAIL,
            &Query {
                term: None,
                args: &args,
                discovered_href: None,
            },
            NOW,
        )
        .await
        .expect("internal marks detail popup");
    assert_eq!(detail.course_code, "2310212T");
    assert_eq!(detail.components.len(), 2);
    assert_eq!(detail.components[0].assessment_type, "Unit Test 1");
    assert_eq!(detail.components[0].obtained, Some(8.0));
    assert_eq!(
        detail.components[0].max, None,
        "no max printed, none invented"
    );

    // The exact request sequence the sitting will make, and
    // proof no payment surface was ever touched.
    assert_eq!(transport.remaining(), 0, "script fully consumed");
    assert_eq!(
        request_paths(&transport),
        [
            "/",
            "/login",
            "/enc-session-1/captcha.png",
            "/enc-session-1/authenticate",
            "/enc-session-1/home",
            // timetable: dashboard landing GET
            "/enc-session-1/home",
            // attendance: SCD → tab
            "/enc-session-1/student-complete-detail",
            "/enc-session-1/tab-attendance",
            // attendance history: SCD → tab → discovered row href
            "/enc-session-1/student-complete-detail",
            "/enc-session-1/tab-attendance",
            "/enc-session-1/attendance-history-2310212T",
            // fees: SCD → tab
            "/enc-session-1/student-complete-detail",
            "/enc-session-1/tab-fees",
            // internal marks: SCD → tab
            "/enc-session-1/student-complete-detail",
            "/enc-session-1/tab-marks",
            // marks detail: SCD → tab → discovered row href
            "/enc-session-1/student-complete-detail",
            "/enc-session-1/tab-marks",
            "/enc-session-1/marks-detail-2310212T",
        ]
    );
    assert_no_payment_requested(&transport);
    // Session hrefs/secrets stay out of Debug.
    let shown = format!("{client:?}");
    for secret in ["enc-session-1", "mock-session", "mock-password"] {
        assert!(!shown.contains(secret), "{secret} in {shown}");
    }
}

#[tokio::test]
async fn popup_postback_row_refuses_honestly_without_a_popup_request() {
    let (transport, mut client) = setup();
    login(&transport, &mut client).await;
    let before = transport.requests().len();

    // Parent tab serves ASP.NET postback row links: discovery
    // finds the row, refuses ReconPending, and no popup request
    // (and no guessed postback POST) is sent.
    transport.push_html(STUDENT_DETAIL_PAGE);
    transport.push_html(ATTENDANCE_TAB_POSTBACK);
    let args = [("course_code", "2310212T")];
    let error = client
        .fetch_page(
            &pagespec::ATTENDANCE_HISTORY,
            &Query {
                term: None,
                args: &args,
                discovered_href: None,
            },
            NOW,
        )
        .await
        .expect_err("postback popup is uncaptured mechanics");
    assert_eq!(
        error,
        ClientError::Erp(ErpError::ReconPending("attendance_history".to_string()))
    );
    assert_eq!(
        request_paths(&transport)[before..],
        [
            "/enc-session-1/student-complete-detail",
            "/enc-session-1/tab-attendance",
        ],
        "parent discovery only; no popup request sent"
    );
    assert_eq!(transport.count_method(Method::Post), 1, "login POST only");

    // Caller-supplied postback/fragment hrefs refuse in the
    // builder before any request at all.
    for href in ["javascript:__doPostBack('ctl00$lnkccode','')", "#"] {
        let before = transport.requests().len();
        let error = client
            .fetch_page(
                &pagespec::ATTENDANCE_HISTORY,
                &Query {
                    term: None,
                    args: &args,
                    discovered_href: Some(href),
                },
                NOW,
            )
            .await
            .expect_err("script-driven href refuses");
        assert!(
            matches!(error, ClientError::Erp(ErpError::ReconPending(_))),
            "{href}: {error:?}"
        );
        assert_eq!(
            transport.requests().len(),
            before,
            "nothing sent for {href}"
        );
    }

    // Missing course_code refuses before any parent fetch.
    let before = transport.requests().len();
    let error = client
        .fetch_page(&pagespec::ATTENDANCE_HISTORY, &Query::NONE, NOW)
        .await
        .expect_err("course_code required");
    assert!(matches!(
        error,
        ClientError::Erp(ErpError::InvalidArgument(_))
    ));
    assert_eq!(transport.requests().len(), before, "nothing sent");

    // Caller-supplied navigable href still works without the
    // parent round-trip (discovery done by the caller).
    transport.push_html(ATTENDANCE_POPUP);
    let history = client
        .fetch_page(
            &pagespec::ATTENDANCE_HISTORY,
            &Query {
                term: None,
                args: &args,
                discovered_href: Some("/enc-session-1/attendance-history-2310212T"),
            },
            NOW,
        )
        .await
        .expect("caller-discovered popup href");
    assert_eq!(history.entries.len(), 2);
    assert_no_payment_requested(&transport);
}

#[tokio::test]
async fn menu_page_get_fallback_and_disabled_spec_stay_sitting_safe() {
    let (transport, mut client) = setup();
    login(&transport, &mut client).await;

    // Menu page (OD records via OD Apply by Student label):
    // builder ReconPending → plain GET of the menu href.
    transport.push_html(include_str!("../../erp-proto/fixtures/od_records.html"));
    let od = client
        .fetch_page(&pagespec::OD_RECORDS, &Query::NONE, NOW)
        .await
        .expect("od records via menu label");
    assert!(!pagespec::OD_RECORDS.is_empty(&od));
    assert_eq!(
        request_paths(&transport).last().map(String::as_str),
        Some("/enc-session-1/od-apply")
    );

    // Disabled specs refuse before any request, sitting or not.
    let before = transport.requests().len();
    let error = client
        .fetch_page(&pagespec::HOSTEL_FEES, &Query::NONE, NOW)
        .await
        .expect_err("disabled spec");
    assert!(
        matches!(error, ClientError::Erp(ErpError::ConfigurationError(_))),
        "hostel_fees: {error:?}"
    );
    assert_eq!(
        transport.requests().len(),
        before,
        "hostel_fees: nothing sent"
    );
    assert_no_payment_requested(&transport);
}

/// Result Details tab before a Semester/Year radio is selected
/// (browser-proven 23 Dec 2026: radios I | II only, table after
/// selection; postback mechanics uncaptured). Invented markup in
/// the generic radio+label shape.
const RESULTS_PRE_SELECTION: &str = r#"<!DOCTYPE html><html><body>
<h3>Result Details</h3>
<input id="r1" type="radio" name="sem" value="1"><label for="r1">I</label>
<input id="r2" type="radio" name="sem" value="2"><label for="r2">II</label>
</body></html>"#;

/// Result Details after the Sem II radio: checked radio beside
/// the verified 10-column summary table. Figures invented; the
/// printed CGPA is carried verbatim, never recomputed.
const RESULTS_SEM_II: &str = r#"<!DOCTYPE html><html><body>
<h3>Result Details</h3>
<input id="r1" type="radio" name="sem" value="1"><label for="r1">I</label>
<input id="r2" type="radio" name="sem" value="2" checked="checked"><label for="r2">II</label>
<table>
<tr><th>Show</th><th>Session</th><th>Section</th><th>Registered Courses</th>
<th>Failed Courses</th><th>Registered Credits</th><th>Earned Credits</th>
<th>SGPA</th><th>CGPA</th><th>Result Date</th></tr>
<tr><td></td><td>SESSION-B</td><td>SEC-1</td><td>12</td><td>0</td>
<td>22</td><td>22</td><td>7.58</td><td>7.51</td><td>01-Jun-2026</td></tr>
</table>
</body></html>"#;

#[tokio::test]
async fn results_tab_get_is_honest_until_radio_postback_captured() {
    let (transport, mut client) = setup();
    login(&transport, &mut client).await;

    // FIX E: the generic bridge fetch works — menu → Student
    // Complete Detail → Result Details tab anchor → plain GET
    // built by the spec itself (no ReconPending fallback, no
    // guessed radio POST). Landing on the pre-selection radio
    // page is honestly unavailable: ReconPending, never an
    // empty "not published" payload, and exactly one GET (the
    // tab) after the parent page — no postback is attempted.
    let posts_before = transport.count_method(Method::Post);
    transport.push_html(STUDENT_DETAIL_PAGE);
    transport.push_html(RESULTS_PRE_SELECTION);
    let error = client
        .fetch_page(&pagespec::RESULTS, &Query::NONE, NOW)
        .await
        .expect_err("pre-selection page is unavailable, not empty");
    assert_eq!(
        error,
        ClientError::Erp(ErpError::ReconPending("results".to_string()))
    );
    assert_eq!(
        transport.count_method(Method::Post),
        posts_before,
        "no guessed radio postback sent"
    );
    assert_eq!(
        request_paths(&transport).last().map(String::as_str),
        Some("/enc-session-1/tab-result")
    );

    // When the served tab page prints a checked radio beside
    // the table, the same GET parses it: row labelled by the
    // radio semester, printed SGPA/CGPA verbatim.
    transport.push_html(STUDENT_DETAIL_PAGE);
    transport.push_html(RESULTS_SEM_II);
    let results = client
        .fetch_page(&pagespec::RESULTS, &Query::NONE, NOW)
        .await
        .expect("selected results page parses");
    assert_eq!(results.semester.as_deref(), Some("II"));
    assert_eq!(results.summaries.len(), 1);
    assert_eq!(results.summaries[0].sgpa, Some(7.58));
    assert_eq!(results.summaries[0].cgpa, Some(7.51));
    assert_eq!(results.cgpa, Some(7.51), "printed CGPA, never recomputed");
    assert!(!pagespec::RESULTS.is_empty(&results));
    assert_no_payment_requested(&transport);
}

/// Student Complete Detail parent whose tabs are WebForms
/// postback anchors (decorated) inside the page form.
const STUDENT_DETAIL_POSTBACK_PAGE: &str = r#"<!DOCTYPE html><html><body>
<form method="post" action="/enc-session-1/student-complete-detail">
  <input type="hidden" name="__EVENTTARGET" value="">
  <input type="hidden" name="__EVENTARGUMENT" value="">
  <input type="hidden" name="__VIEWSTATE" value="mock-viewstate">
  <input type="hidden" name="__EVENTVALIDATION" value="mock-validation">
  <select name="ddlSemester">
    <option value="I">I</option>
    <option value="III" selected>III</option>
  </select>
  <input type="password" name="txtPassword" value="never-sent">
  <input type="submit" name="btnPayNow" value="Pay Now">
  <a href="javascript:__doPostBack('ctl00$tabAttendance','')">
    <span class="material-icons">fact_check</span>
    <span>Attendance Details</span><span>›</span></a>
  <a href="javascript:__doPostBack('ctl00$tabMarks','')">Internal Marks</a>
  <a href="javascript:__doPostBack('ctl00$lnkPayment','')">Online Payment</a>
</form>
</body></html>"#;

#[tokio::test]
async fn tab_postback_anchor_posts_the_served_form_once() {
    let (transport, mut client) = setup();
    login(&transport, &mut client).await;
    let posts_before = transport.count_method(Method::Post);

    // Menu → parent (postback tabs) → one form POST → tab body.
    transport.push_html(STUDENT_DETAIL_POSTBACK_PAGE);
    transport.push_html(ATTENDANCE_TAB);
    let attendance = client
        .fetch_page(&pagespec::ATTENDANCE, &Query::NONE, NOW)
        .await
        .expect("attendance via tab postback");
    assert_eq!(attendance.courses.len(), 2);
    assert_eq!(attendance.summary.total, 40);
    assert_eq!(transport.remaining(), 0, "script fully consumed");
    assert_eq!(
        transport.count_method(Method::Post),
        posts_before + 1,
        "exactly one tab postback POST"
    );
    let requests = transport.requests();
    let post = requests.last().expect("postback request recorded");
    assert_eq!(post.method, Method::Post);
    assert_eq!(
        post.url,
        format!("{ORIGIN}/enc-session-1/student-complete-detail")
    );
    let body = String::from_utf8_lossy(&post.body);
    for expected in [
        "__EVENTTARGET=ctl00%24tabAttendance",
        "__EVENTARGUMENT=",
        "__VIEWSTATE=mock-viewstate",
        "__EVENTVALIDATION=mock-validation",
        "ddlSemester=III",
    ] {
        assert!(body.contains(expected), "postback body missing {expected}");
    }
    for banned in ["txtPassword", "never-sent", "btnPayNow", "lnkPayment"] {
        assert!(
            !body.contains(banned),
            "postback body must not carry {banned}"
        );
    }
    assert_no_payment_requested(&transport);
}

#[tokio::test]
async fn all_panes_tab_falls_back_to_the_parent_body() {
    let (transport, mut client) = setup();
    login(&transport, &mut client).await;
    let requests_before = transport.requests().len();

    // Fragment tab toggles with every pane already in the
    // parent body: one parent GET, no tab request at all.
    let parent = format!(
        "<html><body><a href='#pane-attendance'>Attendance Details</a>\
         <a href='#pane-marks'>Internal Marks</a>{ATTENDANCE_TAB}</body></html>"
    );
    transport.push_html(&parent);
    let attendance = client
        .fetch_page(&pagespec::ATTENDANCE, &Query::NONE, NOW)
        .await
        .expect("attendance from all-panes parent body");
    assert_eq!(attendance.courses.len(), 2);
    assert_eq!(transport.remaining(), 0, "script fully consumed");
    assert_eq!(
        transport.requests().len(),
        requests_before + 1,
        "parent body only, no tab fetch"
    );
    assert_no_payment_requested(&transport);
}

#[tokio::test]
async fn absent_tab_label_refreshes_menu_and_retries_once() {
    let (transport, mut client) = setup();
    login(&transport, &mut client).await;

    // First parent answer is a search/default page without
    // the tab strip; the client refreshes the menu from the
    // landing page and retries the parent once.
    transport.push_html("<html><body><p>Search student</p></body></html>");
    transport.push_html(DASHBOARD_PAGE);
    transport.push_html(STUDENT_DETAIL_PAGE);
    transport.push_html(ATTENDANCE_TAB);
    let attendance = client
        .fetch_page(&pagespec::ATTENDANCE, &Query::NONE, NOW)
        .await
        .expect("attendance after menu refresh retry");
    assert_eq!(attendance.courses.len(), 2);
    assert_eq!(transport.remaining(), 0, "script fully consumed");
    let paths = request_paths(&transport);
    assert_eq!(
        &paths[paths.len() - 4..],
        [
            "/enc-session-1/student-complete-detail",
            "/enc-session-1/home",
            "/enc-session-1/student-complete-detail",
            "/enc-session-1/tab-attendance",
        ],
        "parent, menu refresh, parent retry, tab"
    );
    assert_no_payment_requested(&transport);
}

#[tokio::test]
async fn absent_menu_label_refreshes_menu_and_retries_once() {
    let (transport, mut client) = setup();
    // Partial menu at login: signed in, but no Student
    // Complete Detail item yet.
    login_with_dashboard(
        &transport,
        &mut client,
        "<html><body><div>Academic</div><div>Student Related</div>\
         <a href='/enc-session-1/my-time-table'>My Time Table</a>\
         <a href='/enc-session-1/admit-card'>ADMIT CARD</a></body></html>",
    )
    .await;

    transport.push_html(DASHBOARD_PAGE);
    transport.push_html(STUDENT_DETAIL_PAGE);
    transport.push_html(ATTENDANCE_TAB);
    let attendance = client
        .fetch_page(&pagespec::ATTENDANCE, &Query::NONE, NOW)
        .await
        .expect("attendance after partial-menu refresh");
    assert_eq!(attendance.courses.len(), 2);
    assert_eq!(transport.remaining(), 0, "script fully consumed");
    let paths = request_paths(&transport);
    assert_eq!(
        &paths[paths.len() - 3..],
        [
            "/enc-session-1/home",
            "/enc-session-1/student-complete-detail",
            "/enc-session-1/tab-attendance",
        ],
        "menu refresh, parent, tab"
    );
    assert_no_payment_requested(&transport);
}

#[tokio::test]
async fn parent_error_status_is_a_server_error_not_a_missing_tab() {
    let (transport, mut client) = setup();
    login(&transport, &mut client).await;

    // A 500 parent carrying a tab anchor in its error body:
    // status wins, no tab discovery, no tab request.
    transport.push_response(
        500,
        vec![("Content-Type".to_string(), "text/html".to_string())],
        Vec::new(),
        STUDENT_DETAIL_PAGE.as_bytes().to_vec(),
    );
    let error = client
        .fetch_page(&pagespec::ATTENDANCE, &Query::NONE, NOW)
        .await
        .expect_err("500 parent must not read as drift");
    assert!(
        matches!(&error, ClientError::Erp(ErpError::ErpServerError(detail))
            if detail.contains("500")),
        "{error}"
    );
    assert_eq!(transport.remaining(), 0, "script fully consumed");
    assert_eq!(
        request_paths(&transport).last().map(String::as_str),
        Some("/enc-session-1/student-complete-detail"),
        "no tab request after a parent error status"
    );
    assert_no_payment_requested(&transport);
}
