//! Every signed-in read page, once: its name and arguments (as the app
//! sends them to the fetch engine), where it lives in the ERP
//! ([`NavSpec`]), the app's cache file, how fresh the cache may be, how to
//! build its request, how to parse the response, and how to tell an empty
//! result. Same registry contract as `page-proto::spec`: a new read page
//! is one [`PageSpec`] here, listed in [`each`], plus its parser. Names
//! and cache files are stable once shipped (old caches and the change
//! inbox key off them); never rename one.
//!
//! ## Navigation: menu label → session-encrypted path discovery
//!
//! Recon-verified (21 Dec 2026): MasterSoft ERP URLs carry
//! **session-encrypted path segments**, so there is no fixed URL per page
//! to hard-code — a path captured in one session is meaningless in the
//! next. Navigation therefore works like MITAOE Mate's page specs, by
//! *label*, never by guessed URL:
//!
//! 1. After login, the session layer reads the ERP menu and builds a
//!    label → href map for that session only, matching the exact visible
//!    paths in [`MENU_SECTIONS`] (e.g. `Academic > Attendance
//!    Management > OD Apply by Student`). The verbatim structure,
//!    payment items included, is [`REAL_MENU_STRUCTURE`] (real check
//!    22 Dec 2026, docs/REAL-STRUCTURE-ANALYSIS-22DEC.md). Clicking a
//!    section heading in the portal jumps straight to its first child
//!    (`Academic > Student Related` → `Online Payment`), so the app
//!    navigates by item label only and heading anchors are never
//!    stored or resolved — a heading href can be a payment href.
//! 2. A page's [`NavSpec`] says which menu label (and then which Student
//!    Complete Detail tab, dashboard widget, or row popup) leads to it.
//!    The session layer resolves that label to this session's encrypted
//!    href and passes it to the builder as [`Query::discovered_href`].
//! 3. Discovered hrefs are session-scoped secrets-in-effect: never cached
//!    to disk, never logged, never shared across sessions. On
//!    `SessionExpired` the map is rebuilt after re-login.
//! 4. Attendance / Internal Marks / Fees are reached through the
//!    `Student Complete Detail` search and then its tabs (real check
//!    22 Dec 2026, docs/REAL-STRUCTURE-ANALYSIS-22DEC.md) — never through
//!    `Academic > Attendance Management`, which is only the
//!    `OD Apply by Student` form and carries no attendance data. The
//!    menu also carries `My Time Table`, `Student Attendance Details`
//!    and `Assignment Marks` items (noted on the specs they neighbour);
//!    their page shapes are unverified, so the verified dashboard
//!    widget / tab routes stay primary until those pages are captured
//!    — the routes are noted, never assumed equivalent. Notices have
//!    no menu item at all: the dashboard `Notice/News` widget and its
//!    auto-open modal are the only source.
//! 5. Popup pages (`attendance_history`, `internal_marks_detail`) are one
//!    click deeper: the parent table's course-code row carries the popup
//!    target, resolved the same way, keyed by the `course_code` argument.
//!
//! **Request builders are still stubs, popup/results GET excepted.**
//! Structure and labels are recon-verified, but request mechanics
//! (form fields, semester/session toggle posts) are not captured
//! yet, so menu/tab/dashboard builders validate their arguments and
//! then return [`ErpError::ReconPending`]; the session layer's
//! verified fallback for those pages is a plain GET of the
//! discovered menu/tab href (the read navigation the portal menu
//! itself performs). Popup builders are wired one step further
//! (see `popup_request`): a discovered *navigable* row href builds
//! that same plain GET, while a `javascript:__doPostBack` / `#`
//! row link — the ASP.NET shape the real tables may serve — stays
//! an honest `ReconPending` until its postback mechanics are
//! captured at a sitting. `results` builds that plain GET of its
//! discovered Result Details tab href explicitly (FIX E, 23 Dec
//! 2026): the tab's Semester/Year radios (I | II, browser-proven
//! 23 Dec) gate the summary table, and the radio *postback*
//! mechanics are still uncaptured, so a GET that lands on the
//! pre-selection radio page parses as `ReconPending` (see
//! `parsers::results`) — never as "no results published" and never
//! as a guessed form post. Capture still needed before results can
//! fetch every semester: the radio group's field name/values, the
//! postback event target/argument and viewstate handling, and
//! whether one selection returns one row or every row. No builder
//! guesses a form field.
//!
//! Write actions (OD Apply submit, course/elective/exam registration,
//! feedback submit, grievance filing) are deliberately
//! **not** read pages here. Their read sides (records, grids, history,
//! balances) are; submitting anything is a separate, explicitly
//! user-confirmed action spec, never a background sync step. Payment is
//! excluded entirely, not deferred: by Kunal's decision there is no
//! payment in the app (like MITAOE Mate) — fees are read-only display,
//! the ERP's payment menu items are known-but-excluded
//! ([`EXCLUDED_MENU_LABELS`]) and never navigated, and there is no
//! gateway hand-off.
//!
//! ## Term identity, schema version, empty policy (RED-TEAM-2 P0-5/P0-6)
//!
//! Cache identity is a [`TermKey`] (session label + semester label),
//! never a semester label alone: a reused label across sessions must
//! not overwrite the archived term. Each spec declares whether it is
//! `term_scoped`, its parser `schema_version`, and its
//! [`EmptyPolicy`]; [`PageSpec::cache_path`] derives the exact cache
//! path from term + declared args (popup pages key by course code, so
//! course B can never overwrite course A offline), and
//! [`crate::cache_guard`] decides whether a fetch may replace it.
//! Term-scoping errs wide: archiving a duplicate is harmless, while
//! overwriting a previous term is data loss. Only identity/cumulative/
//! announcement pages (profile, student detail, mentor, notices,
//! holidays, placement, fee ledgers spanning years) are global.
//!
//! The term is a cache-filing label only — it is never sent to the
//! ERP — so it never gates fetching or reading real data. A
//! term-scoped page queried without a discovered term files under
//! the reserved [`TERMLESS_CACHE_BUCKET`] instead of refusing; the
//! label is optional provenance, added when discovery proves it.

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::cache_guard::EmptyPolicy;
use crate::error::{ErpError, ErpResult};
use crate::http::Request;
use crate::parsers::{
    admit_card, assignments, attendance, attendance_history, course_registered, dashboard,
    disciplinary, exam_registration, exam_schedule, feedback, fees, grievance_history, holidays,
    hostel_fees, internal_marks, internal_marks_detail, marks_details, mentor, notices, od_records,
    placement, profile, results, revaluation_details, student_detail, timetable,
};
use crate::term::{TermKey, escape_cache_segment};
use crate::types::{
    AdmitCardData, AssignmentsData, AttendanceData, AttendanceHistoryData, CourseRegisteredData,
    DashboardData, DisciplinaryData, ExamRegistrationData, ExamScheduleData, FeeStatus,
    FeedbackData, GrievanceData, HolidaysData, InternalMarksData, InternalMarksDetailData,
    LabelValue, MarksDetailsData, MentorData, NoticesData, OdRecordsData, PlacementData,
    ResultData, RevaluationData, StudentDetailData, StudentProfile, TimetableData,
};

/// The ERP menu exactly as the real check saw it (22 Dec 2026,
/// docs/REAL-STRUCTURE-ANALYSIS-22DEC.md): `(section, subsection, item
/// labels)`, verbatim, in menu order — payment items included. This is
/// the drift-detection reference only; navigation vocabulary is
/// [`MENU_SECTIONS`], which is this structure minus the excluded
/// payment items ([`EXCLUDED_MENU_LABELS`]). Never resolve an href
/// from this list directly. There is no library, mess, transport or
/// notices section in this ERP (notices are a dashboard widget/modal).
pub const REAL_MENU_STRUCTURE: &[(&str, &str, &[&str])] = &[
    (
        "Academic",
        "Student Related",
        &[
            "Online Payment",
            "Payment History",
            "My Time Table",
            "Student Complete Detail",
            "Apply for Bonafide Certificate",
            "Apply for Exam Fees",
            "Assignment Upload",
            "Student Elective Registration",
            "Student Attendance Details",
            "Document Upload",
            "Apply for Scholarship",
            "Scholarship Registration",
            "Student Course Registration",
            "Student Course Feedback",
            "Apply for Branch Change",
            "Assignment Marks",
            "Course Pre-Requisite",
            "Exam Time Table",
            "Syllabus Coverage Status",
            "Hostel Leave Apply",
        ],
    ),
    ("Academic", "FeedBack", &["Feedback Submission"]),
    (
        "Academic",
        "Attendance Management",
        &["OD Apply by Student"],
    ),
    (
        "Examination",
        "Student Related",
        &[
            "EXAM REGISTRATION",
            "ADMIT CARD",
            "Download Grade Card",
            "Improvement Exam Registration",
            "Student Exam TimeTable",
        ],
    ),
    ("Administration", "Grievance Redressal", &["Transaction"]),
];

/// The ERP menu items the app may navigate to: `(section, subsection,
/// item labels)`, verbatim, in menu order. This is the discovery
/// vocabulary for label → encrypted-href mapping:
/// [`REAL_MENU_STRUCTURE`] with the payment items removed (Kunal's
/// decision: no payment in the app, like MITAOE Mate); they live in
/// [`EXCLUDED_MENU_LABELS`] for drift detection only and must never
/// resolve. Section/subsection headings themselves are not items —
/// in the portal a section click jumps to its first child
/// (`Student Related` → `Online Payment`), so a heading anchor is a
/// payment href in disguise and is never stored.
pub const MENU_SECTIONS: &[(&str, &str, &[&str])] = &[
    (
        "Academic",
        "Student Related",
        &[
            "My Time Table",
            "Student Complete Detail",
            "Apply for Bonafide Certificate",
            "Assignment Upload",
            "Student Elective Registration",
            "Student Attendance Details",
            "Document Upload",
            "Apply for Scholarship",
            "Scholarship Registration",
            "Student Course Registration",
            "Student Course Feedback",
            "Apply for Branch Change",
            "Assignment Marks",
            "Course Pre-Requisite",
            "Exam Time Table",
            "Syllabus Coverage Status",
            "Hostel Leave Apply",
        ],
    ),
    ("Academic", "FeedBack", &["Feedback Submission"]),
    (
        "Academic",
        "Attendance Management",
        &["OD Apply by Student"],
    ),
    (
        "Examination",
        "Student Related",
        &[
            "EXAM REGISTRATION",
            "ADMIT CARD",
            "Download Grade Card",
            "Improvement Exam Registration",
            "Student Exam TimeTable",
        ],
    ),
    ("Administration", "Grievance Redressal", &["Transaction"]),
];

/// Menu items the real check saw that the app must **never** navigate
/// to: `(section, subsection, label)`, verbatim, in menu order. Kept
/// known so menu drift detection can recognise them as
/// expected-and-excluded rather than new/unknown, and so the session
/// layer can refuse them explicitly. Kunal's decision: no payment in
/// the app (like MITAOE Mate); fees are read-only display only, with
/// no gateway or hand-off. `Apply for Exam Fees` carries no
/// "payment"/"pay" word, so it is listed here and matched by its own
/// needle in [`is_excluded_menu_label`] — it must fail closed exactly
/// like the two payment-labelled items.
pub const EXCLUDED_MENU_LABELS: &[(&str, &str, &str)] = &[
    ("Academic", "Student Related", "Online Payment"),
    ("Academic", "Student Related", "Payment History"),
    ("Academic", "Student Related", "Apply for Exam Fees"),
];

/// True when `label` is a known-but-excluded menu item (see
/// [`EXCLUDED_MENU_LABELS`]): recognised for drift detection, never
/// resolved to an href or navigated.
pub fn is_excluded_menu_label(section: &str, label: &str) -> bool {
    // Normalised compare: menu HTML varies in case/whitespace, and an
    // excluded payment item must not slip through as "unknown" (or worse,
    // navigable) because the portal printed "online payment ".
    // Punctuation is stripped too ("Online-Payment", "Online Payment.")
    // and the label alone decides: a payment item that drifted into a
    // renamed/other section is still a payment item, so a section
    // mismatch must never make it navigable. `section` stays in the
    // signature for call-site clarity and future non-payment exclusions.
    let _ = section;
    fn norm(text: &str) -> String {
        text.chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_ascii_lowercase()
    }
    // Fail closed on payment variants, not just the exact
    // real-check labels: "Online Payments", "Hostel Online Payment",
    // "Payment Online", "Payment History" and a bare "Payment" are
    // payment items too, and a renamed payment item must never
    // become navigable because it stopped matching exactly. The
    // verb forms are the same item under a shorter name — "Pay
    // Online", "Online Pay", "Pay Fees", "Fee Pay", "Pay Now",
    // "Checkout" and a bare "Pay" carry no "payment" substring, so
    // they need their own needles. No navigable label contains any
    // of these (fees are the read-only "Fees Details" tab).
    const PAYMENT_NEEDLES: &[&str] = &[
        "payment",
        "payonline",
        "onlinepay",
        "payfee",
        "feepay",
        "paynow",
        "proceedtopay",
        "checkout",
        // "Apply for Exam Fees" (real menu) has no payment/pay
        // word; the exam-fee phrase itself is the payment action,
        // forward short/long ("examinationfee" does not contain
        // "examfee") and reversed, as the Kotlin guards hold it.
        // No navigable label contains it ("Fees Details" is the
        // read-only tab; "Apply for Bonafide Certificate" /
        // "Apply for Scholarship" / "Apply for Branch Change" /
        // "Hostel Leave Apply" stay navigable).
        "examfee",
        "examinationfee",
        "feeexam",
        "feesexam",
        "feeexamination",
        "feesexamination",
        // Fee-office names flat ("GenerateChallan", "FeeRemittance",
        // "NetBanking"): the payment page under its office name, as
        // the Kotlin label guard holds it. The bank-transfer
        // acronyms are word-scanned below, never substring needles,
        // so "Glimpses" stays navigable.
        "challan",
        "remit",
        "netbanking",
        "internetbanking",
    ];
    // Fold lookalike spellings to ASCII before any matching: an
    // excluded item printed fullwidth ("Ｐａｙｍｅｎｔ"), accented
    // ("Pàymént"), with combining marks, or circled must not read
    // as an unknown (navigable) label just because `norm` keeps
    // only ASCII alphanumerics. Separators are preserved so the
    // standalone-word scan below still sees word boundaries.
    let folded: String = label
        .chars()
        .filter_map(|c| match c {
            '\u{ff01}'..='\u{ff5e}' => char::from_u32(u32::from(c) - 0xfee0),
            '\u{3000}' => Some(' '),
            // Combining diacritics: drop, keeping the base letter.
            '\u{0300}'..='\u{036f}' => None,
            'à'..='å' | 'ā' | 'ă' | 'ą' => Some('a'),
            'À'..='Å' | 'Ā' | 'Ă' | 'Ą' => Some('A'),
            'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => Some('e'),
            'È'..='Ë' | 'Ē' | 'Ĕ' | 'Ė' | 'Ę' | 'Ě' => Some('E'),
            'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => Some('i'),
            'Ì'..='Ï' | 'Ĩ' | 'Ī' | 'Ĭ' | 'Į' | 'İ' => Some('I'),
            'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => Some('o'),
            'Ò'..='Ö' | 'Ø' | 'Ō' | 'Ŏ' | 'Ő' => Some('O'),
            'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => Some('u'),
            'Ù'..='Ü' | 'Ũ' | 'Ū' | 'Ŭ' | 'Ů' | 'Ű' | 'Ų' => Some('U'),
            'ý' | 'ÿ' | 'ŷ' => Some('y'),
            'Ý' | 'Ŷ' | 'Ÿ' => Some('Y'),
            'ñ' | 'ń' | 'ņ' | 'ň' => Some('n'),
            'Ñ' | 'Ń' | 'Ņ' | 'Ň' => Some('N'),
            'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => Some('c'),
            'Ç' | 'Ć' | 'Ĉ' | 'Ċ' | 'Č' => Some('C'),
            // Cyrillic/Greek homoglyphs: "P\u{430}yment" (Cyrillic а)
            // or "\u{3a1}ayment" (Greek Rho) must not read as an
            // unknown navigable label.
            'а' | 'α' => Some('a'),
            'е' | 'ε' => Some('e'),
            'о' | 'ο' => Some('o'),
            'р' | 'ρ' => Some('p'),
            'с' => Some('c'),
            'у' => Some('y'),
            'х' | 'χ' => Some('x'),
            'і' | 'ι' => Some('i'),
            'ј' => Some('j'),
            'ѕ' => Some('s'),
            'һ' => Some('h'),
            'κ' => Some('k'),
            'μ' | 'υ' => Some('u'),
            'ν' => Some('v'),
            'τ' => Some('t'),
            'ω' => Some('w'),
            'А' | 'Α' => Some('A'),
            'В' | 'Β' => Some('B'),
            'Е' | 'Ε' => Some('E'),
            'К' | 'Κ' => Some('K'),
            'М' | 'Μ' => Some('M'),
            'Н' | 'Η' => Some('H'),
            'О' | 'Ο' => Some('O'),
            'Р' | 'Ρ' => Some('P'),
            'С' => Some('C'),
            'Т' | 'Τ' => Some('T'),
            'Х' | 'Χ' => Some('X'),
            'І' | 'Ι' => Some('I'),
            'Ј' => Some('J'),
            'Ѕ' => Some('S'),
            'Ν' => Some('N'),
            'Ζ' => Some('Z'),
            'Ⓐ'..='Ⓩ' => char::from_u32(u32::from(c) - u32::from('Ⓐ') + u32::from('A')),
            'ⓐ'..='ⓩ' => char::from_u32(u32::from(c) - u32::from('ⓐ') + u32::from('a')),
            other => Some(other),
        })
        .collect();
    // A standalone (or camel-case) "pay"/"payments" word is the same
    // action with words added — "Proceed to Pay", "Pay Hostel",
    // "PayHostel", "Pay Dues" — mirroring Kotlin's isBlockedErpTitle,
    // which this list had drifted from. "Payroll"/"Payable" are
    // information, not an action, and stay navigable. Word boundaries
    // also fall at acronym-to-word transitions ("PAYHostel" is
    // PAY/Hostel, "HOSTELPay" is HOSTEL/Pay — a lowercase-to-uppercase
    // split alone reads both as one unknown word) and at
    // letter/digit transitions ("Pay123", "123Pay"). The scan is
    // allocation-free: a hostile menu label must not force a String
    // per word out of the exclusion check.
    // The same scan also carries the fee-office words named on their
    // own ("NEFT", "Generate Challan", "Remittance") and the exam-fee
    // word pair with its words apart or reversed ("Fees for Exam",
    // "Examination Fee"), which no flat needle sees. "Exam Feedback"
    // carries only the exam side and "Fees Details" only the fee
    // side, so both stay navigable.
    let (standalone_pay, exam_fee_words) = {
        let bytes = folded.as_bytes();
        let mut found = false;
        let mut seen_exam_word = false;
        let mut seen_fee_word = false;
        let mut scan_word = |start: usize, end: usize| {
            if let Some(word) = folded.get(start..end) {
                found |= [
                    "pay",
                    "payments",
                    "remit",
                    "remittance",
                    "challan",
                    "echallan",
                    "neft",
                    "rtgs",
                    "imps",
                ]
                .iter()
                .any(|pay_word| word.eq_ignore_ascii_case(pay_word));
                seen_exam_word |=
                    word.eq_ignore_ascii_case("exam") || word.eq_ignore_ascii_case("examination");
                seen_fee_word |=
                    word.eq_ignore_ascii_case("fee") || word.eq_ignore_ascii_case("fees");
            }
        };
        let mut word_start: Option<usize> = None;
        for (index, &byte) in bytes.iter().enumerate() {
            if !byte.is_ascii_alphanumeric() {
                if let Some(start) = word_start.take() {
                    scan_word(start, index);
                }
                continue;
            }
            let Some(start) = word_start else {
                word_start = Some(index);
                continue;
            };
            let prev = bytes.get(index - 1).copied().unwrap_or_default();
            let next_is_lowercase = bytes
                .get(index + 1)
                .is_some_and(|next| next.is_ascii_lowercase());
            let boundary = (prev.is_ascii_lowercase() && byte.is_ascii_uppercase())
                || (prev.is_ascii_uppercase() && byte.is_ascii_uppercase() && next_is_lowercase)
                || (prev.is_ascii_alphabetic() && byte.is_ascii_digit())
                || (prev.is_ascii_digit() && byte.is_ascii_alphabetic());
            if boundary {
                scan_word(start, index);
                word_start = Some(index);
            }
        }
        if let Some(start) = word_start {
            scan_word(start, bytes.len());
        }
        (found, seen_exam_word && seen_fee_word)
    };
    let label = norm(&folded);
    // "Exam Feedback"/"Examination Feedback" squashes to a string
    // carrying the "examfee"/"examinationfee" needle (exam + feedback,
    // not an exam fee), so the feedback spelling is removed before
    // the needle scan, as the Kotlin guard does; a label naming both
    // ("Exam Feedback and Exam Fees") still carries the needle after.
    let without_feedback = label
        .replace("examinationfeedback", "")
        .replace("examfeedback", "");
    !label.is_empty()
        && (label == "pay"
            // All-caps suffix forms have no word boundary for the
            // standalone scan: "HOSTELPAY" / "BILLPAY" / "FEESPAY"
            // are pay actions. No navigable label ends in "pay"
            // ("Display"/"Company" do not).
            || (label.len() > 3 && label.ends_with("pay"))
            || standalone_pay
            || exam_fee_words
            || PAYMENT_NEEDLES
                .iter()
                .any(|needle| without_feedback.contains(needle))
            || EXCLUDED_MENU_LABELS
                .iter()
                .any(|(_, _, excluded)| norm(excluded) == label))
}

/// Student Complete Detail tabs exactly as the real check saw them
/// (22 Dec 2026), verbatim, in tab order. The earlier recon list
/// (`Student Info`, `Personal`, `Address`, `Qualification`,
/// `Disciplinary`, `Revaluation Details`, `Marks Details`) does not
/// exist on the real page; specs that pointed at those invented tabs
/// are remapped to real tabs or flagged disabled (see `MARKS_DETAILS`,
/// `DISCIPLINARY`, `REVALUATION_DETAILS`).
pub const STUDENT_COMPLETE_DETAIL_TABS: &[&str] = &[
    "Personal Details",
    "Parents Details",
    "Fees Details",
    "Course Registered",
    "Attendance Details",
    "Address Details",
    "Result Details",
    "Previous Education",
    "Educational Gap",
    "Internal Marks",
    "Mentor-Mentee",
];

/// Dashboard widgets exactly as the real check saw them (22 Dec 2026),
/// in dashboard order. `Attendance` appears twice on the real
/// dashboard (the summary card and the subject table widget); both
/// are recorded. Notices live here (`Notice/News` widget + auto-open
/// modal) — there is no notices menu item.
pub const DASHBOARD_WIDGETS: &[&str] = &[
    "Institute Details",
    "Attendance",
    "Assignments",
    "Announcement",
    "Notifications",
    "Today's Time Table",
    "Class Time Table",
    "Attendance",
    "Exam Time Table",
    "Placement Details",
    "Holiday Details",
    "Notice/News",
];

/// Where a page lives in the ERP, by visible label. Exactly one route is
/// primary: a menu item, a Student Complete Detail tab (reached via the
/// `Student Complete Detail` menu item), a dashboard widget, or a row
/// popup on a parent page. Labels are verbatim ERP text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NavSpec {
    /// Menu section (`Academic` / `Examination` / `Administration`).
    pub menu_section: Option<&'static str>,
    /// Menu subsection (`Student Related` / `FeedBack` /
    /// `Attendance Management` / `Grievance Redressal`): the middle
    /// segment of the real menu path, so a spec's full path
    /// (`Academic > Student Related > Student Complete Detail`) is
    /// machine-readable, not just a comment. Headings are context
    /// only — never resolved themselves (a section click in the
    /// portal jumps to its first child, `Online Payment`).
    pub menu_subsection: Option<&'static str>,
    /// Menu item label to resolve to this session's encrypted href.
    pub menu_label: Option<&'static str>,
    /// Student Complete Detail tab label, when the page is a tab.
    pub tab_label: Option<&'static str>,
    /// Dashboard widget title, when the page is sourced from the dashboard.
    pub dashboard_widget: Option<&'static str>,
    /// Parent page name when this page is a row-click popup on it
    /// (course-code click); the popup target is discovered per row.
    pub popup_of: Option<&'static str>,
}

impl NavSpec {
    const fn menu(section: &'static str, subsection: &'static str, label: &'static str) -> Self {
        Self {
            menu_section: Some(section),
            menu_subsection: Some(subsection),
            menu_label: Some(label),
            tab_label: None,
            dashboard_widget: None,
            popup_of: None,
        }
    }

    const fn tab(label: &'static str) -> Self {
        Self {
            menu_section: Some("Academic"),
            menu_subsection: Some("Student Related"),
            menu_label: Some("Student Complete Detail"),
            tab_label: Some(label),
            dashboard_widget: None,
            popup_of: None,
        }
    }

    const fn dashboard(widget: &'static str) -> Self {
        Self {
            menu_section: None,
            menu_subsection: None,
            menu_label: None,
            tab_label: None,
            dashboard_widget: Some(widget),
            popup_of: None,
        }
    }

    /// No route: the spec is disabled/out-of-scope and must never be
    /// navigated (its only source is an excluded payment page, or —
    /// flagged, not invented — the real menu/tabs have no such page).
    const fn disabled() -> Self {
        Self {
            menu_section: None,
            menu_subsection: None,
            menu_label: None,
            tab_label: None,
            dashboard_widget: None,
            popup_of: None,
        }
    }

    const fn popup(parent: &'static str) -> Self {
        Self {
            menu_section: None,
            menu_subsection: None,
            menu_label: None,
            tab_label: None,
            dashboard_widget: None,
            popup_of: Some(parent),
        }
    }
}

/// A page's arguments as they travel: the [`TermKey`] (session +
/// semester; `None` for global pages and for a term-scoped page
/// whose term is not discovered yet — see
/// [`TERMLESS_CACHE_BUCKET`]), [`PageSpec::args`] by
/// name, and the session's discovered href for the page's [`NavSpec`]
/// label. There is deliberately no semester-only field: a semester
/// label without its session is not an identity (RED-TEAM-2 P0-5).
#[derive(Clone, Copy, Default)]
pub struct Query<'a> {
    pub term: Option<&'a TermKey>,
    pub args: &'a [(&'a str, &'a str)],
    /// This session's encrypted href for the page, resolved by the session
    /// layer from the menu/tab/widget label. `None` until discovery runs.
    /// Session-scoped: never persisted or logged.
    pub discovered_href: Option<&'a str>,
}

impl std::fmt::Debug for Query<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // `discovered_href` is session-scoped and must never be logged;
        // arg values can carry course/student identifiers, so names only.
        f.debug_struct("Query")
            .field("term", &self.term)
            .field(
                "arg_names",
                &self.args.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
            )
            .field(
                "discovered_href",
                &self.discovered_href.map(|_| "<redacted>"),
            )
            .finish()
    }
}

impl Query<'static> {
    pub const NONE: Self = Query {
        term: None,
        args: &[],
        discovered_href: None,
    };
}

impl<'a> Query<'a> {
    pub fn for_term(term: &'a TermKey) -> Self {
        Self {
            term: Some(term),
            args: &[],
            discovered_href: None,
        }
    }

    /// Session label of the query's term, when it has one.
    pub fn session(&self) -> Option<&'a str> {
        self.term.map(|term| term.session())
    }

    /// Semester label of the query's term, when it has one. Display /
    /// toggle selection only — never a cache key on its own.
    pub fn semester(&self) -> Option<&'a str> {
        self.term.map(|term| term.semester())
    }

    /// Argument value by name, trimmed, `""` when absent — and `""`
    /// when duplicate entries conflict, never silently first-wins.
    /// Same form [`Query::require_arg`] returns and `cache_path`
    /// keys on, so a builder reading `arg` and the cache can never
    /// disagree about which course a popup payload belongs to.
    pub fn arg(&self, name: &str) -> &'a str {
        let mut values = self
            .args
            .iter()
            .filter(|(key, _)| *key == name)
            .map(|(_, value)| value.trim());
        let value = values.next().unwrap_or_default();
        if values.any(|other| other != value) {
            ""
        } else {
            value
        }
    }

    /// Argument value, or a typed error before any sign-in/network use.
    /// The value is returned trimmed — the same form `cache_path` keys
    /// on, so a builder and the cache can never disagree about which
    /// course a popup payload belongs to. Duplicate entries with
    /// differing values, control characters and absurd lengths are
    /// refused rather than silently first-wins / path-forming.
    pub fn require_arg(&self, name: &str) -> ErpResult<&'a str> {
        let mut values = self
            .args
            .iter()
            .filter(|(key, _)| *key == name)
            .map(|(_, value)| value.trim());
        let value = values.next().unwrap_or_default();
        if values.any(|other| other != value) {
            return Err(ErpError::InvalidArgument(format!(
                "conflicting duplicate argument: {name}"
            )));
        }
        if value.is_empty() {
            Err(ErpError::InvalidArgument(format!(
                "missing required argument: {name}"
            )))
        } else if value.chars().count() > 256 || value.chars().any(char::is_control) {
            Err(ErpError::InvalidArgument(format!(
                "malformed argument: {name}"
            )))
        } else {
            Ok(value)
        }
    }
}

/// Parser schema version shared by every page at mock-extraction
/// stage. Bump per page when its real-layout extraction lands or its
/// payload shape changes; cached payloads stamped with another version
/// are refetched before their shape is trusted
/// ([`crate::cache_guard::PageStamp`]).
pub const SCHEMA_VERSION: u32 = 1;

/// Reserved cache bucket for a term-scoped page fetched/read before
/// its term is discovered: `pages/~current/<cache_file>` (popups:
/// `pages/~current/<stem>/<arg>.json`), envelope stamp term `None`.
/// A real label can never collide with it: `escape_cache_segment`
/// percent-encodes `~` (a session literally named `~current` files
/// as `%7Ecurrent/<semester>/…`). `term_scoped` stays true — once a
/// term is known the page files under that term as before, and the
/// termless envelope is only a fallback read.
pub const TERMLESS_CACHE_BUCKET: &str = "~current";

/// One read page of the ERP.
pub struct PageSpec<T> {
    /// Stable page name (`attendance`, `od_records`, …).
    pub name: &'static str,
    /// Argument names the page takes, beyond the term.
    pub args: &'static [&'static str],
    /// Where the page lives in the ERP, by label (see module docs).
    pub nav: NavSpec,
    /// The app's cache file name for this page. The full path is
    /// derived by [`PageSpec::cache_path`] from term + args; this is
    /// only the final component. Parsed JSON, rendered cache-first.
    pub cache_file: &'static str,
    /// How old the cache may be before background sync refetches it.
    /// A hint for the sync scheduler, not a correctness bound: the UI
    /// always renders cache first regardless of age.
    pub freshness_ttl_secs: u64,
    /// Parser/payload schema version (see [`SCHEMA_VERSION`]).
    pub schema_version: u32,
    /// True when the payload belongs to one term and is cached under
    /// that term's directory (archived on rollover, never overwritten
    /// by the next term), or under [`TERMLESS_CACHE_BUCKET`] while no
    /// term is discovered yet. False for global pages cached once.
    pub term_scoped: bool,
    /// Whether a first-fetch empty parse is a legitimate state or a
    /// suspect one (see [`crate::cache_guard`]). Either way, an empty
    /// parse never overwrites a non-empty cache.
    pub empty_policy: EmptyPolicy,
    /// Validates arguments, then builds the request for the authenticated
    /// session on `Query::discovered_href`. Stub
    /// ([`ErpError::ReconPending`], session-layer GET fallback) until
    /// request mechanics are captured — except popup pages and
    /// `results`, whose builders GET a discovered navigable href
    /// and refuse postback/fragment shapes honestly (see
    /// `popup_request` / `discovered_get_request`).
    pub build_request: fn(&Query) -> ErpResult<Request>,
    /// Parses a response body into typed data, stamped `fetched_at_unix`.
    pub parse: fn(&str, u64) -> ErpResult<T>,
    /// True when the parsed result holds no meaningful data. Used to warn
    /// when a large 200 OK body parses empty after an ERP layout change,
    /// and to keep an empty parse from overwriting a good cache. Pages
    /// that are legitimately empty right now (results, marks_details,
    /// admit_card, disciplinary) still report empty here; the sync layer
    /// treats first-fetch empty as a valid state for them, not drift.
    pub is_empty: fn(&T) -> bool,
}

impl<T> PageSpec<T> {
    /// Method form of the `is_empty` field, for call-site ergonomics.
    pub fn is_empty(&self, data: &T) -> bool {
        (self.is_empty)(data)
    }

    /// The exact cache path for this page under `query`:
    ///
    /// - term-scoped with a term: `pages/<session>/<semester>/<cache_file>`
    /// - term-scoped without one: `pages/~current/<cache_file>` (the
    ///   reserved [`TERMLESS_CACHE_BUCKET`]; the term is a filing
    ///   label, never sent to the ERP, so its absence must not gate
    ///   real data)
    /// - global: `pages/<cache_file>`
    /// - with declared args (popups): each arg value becomes a path
    ///   segment before the file, e.g.
    ///   `pages/2026-27/Sem%205/attendance_history/MOCK301.json` or
    ///   termless `pages/~current/attendance_history/MOCK301.json` —
    ///   one file per course, so popups never overwrite each other.
    ///
    /// A missing declared arg is [`ErpError::InvalidArgument`] before
    /// any file is touched. Extra undeclared args are ignored (they
    /// cannot widen the path).
    pub fn cache_path(&self, query: &Query) -> ErpResult<String> {
        let path = if self.term_scoped {
            let Some(term) = query.term else {
                // No discovered term yet: the reserved termless
                // bucket, never a refusal and never a guessed term.
                return self.cache_path_under(format!("pages/{TERMLESS_CACHE_BUCKET}"), query);
            };
            // `TermKey` caps labels at 128 chars, but escaping
            // triples every non-ASCII byte: a 128-char multibyte
            // session/semester label escapes to a >700-byte segment,
            // past the 255-byte filename limit, and would only fail
            // at cache-write time (ENAMETOOLONG) after a fetch — the
            // same trap the arg-segment cap below closes. Refuse
            // here, before any file or network use.
            for label in [term.session(), term.semester()] {
                if escape_cache_segment(label).len() > 255 {
                    return Err(ErpError::InvalidArgument(format!(
                        "page {} term label is too long for a cache path segment",
                        self.name
                    )));
                }
            }
            term.cache_dir()
        } else {
            "pages".to_string()
        };
        self.cache_path_under(path, query)
    }

    /// [`Self::cache_path`] below an already-derived base directory
    /// (`pages`, a term's `pages/<session>/<semester>`, or the
    /// termless `pages/~current`): the file, or for popup pages the
    /// stem plus one escaped segment per declared arg.
    fn cache_path_under(&self, mut path: String, query: &Query) -> ErpResult<String> {
        if self.args.is_empty() {
            path.push('/');
            path.push_str(self.cache_file);
        } else {
            // `attendance_history.json` + course arg ->
            // `attendance_history/<course>.json`.
            let stem = self
                .cache_file
                .strip_suffix(".json")
                .unwrap_or(self.cache_file);
            path.push('/');
            path.push_str(stem);
            for arg in self.args {
                let value = query.require_arg(arg)?;
                let segment = escape_cache_segment(value.trim());
                // `require_arg` caps characters (256), but escaping
                // triples every non-ASCII byte: a 256-char multibyte
                // value escapes to >1.5 KB, far past the 255-byte
                // filename limit, and would only fail at cache-write
                // time (ENAMETOOLONG) after a fetch. Refuse here,
                // before any file or network use. Real course codes
                // are a handful of bytes; 200 leaves room for
                // `.json` on the final segment.
                if segment.len() > 200 {
                    return Err(ErpError::InvalidArgument(format!(
                        "page {} argument {arg} is too long for a cache path segment",
                        self.name
                    )));
                }
                path.push('/');
                path.push_str(&segment);
            }
            path.push_str(".json");
        }
        Ok(path)
    }
}

/// Each [`PageSpec`] in turn, for a list of every page (sync scheduler,
/// cache warmer, diagnostics). Pages are read back too (the phone's cache,
/// older apps), hence `DeserializeOwned`.
pub trait Visit {
    fn page<T: Serialize + DeserializeOwned + Send + 'static>(
        &mut self,
        spec: &'static PageSpec<T>,
    );
}

pub fn each(visit: &mut impl Visit) {
    visit.page(&DASHBOARD);
    visit.page(&ATTENDANCE);
    visit.page(&ATTENDANCE_HISTORY);
    visit.page(&TIMETABLE);
    visit.page(&INTERNAL_MARKS);
    visit.page(&INTERNAL_MARKS_DETAIL);
    // MARKS_DETAILS / DISCIPLINARY / REVALUATION_DETAILS are flagged
    // disabled (see their specs): the real menu/tabs have no such
    // page, so they are not visited and sync never fetches them.
    visit.page(&RESULTS);
    visit.page(&FEES);
    // HOSTEL_FEES is disabled/out-of-scope (see its spec): not visited,
    // so sync/cache-warming never fetch it.
    visit.page(&NOTICES);
    visit.page(&EXAM_SCHEDULE);
    visit.page(&EXAM_REGISTRATION);
    visit.page(&ADMIT_CARD);
    visit.page(&PROFILE);
    visit.page(&STUDENT_DETAIL);
    visit.page(&COURSE_REGISTERED);
    visit.page(&OD_RECORDS);
    visit.page(&PLACEMENT);
    visit.page(&HOLIDAYS);
    visit.page(&ASSIGNMENTS);
    visit.page(&MENTOR);
    visit.page(&FEEDBACK);
    visit.page(&GRIEVANCE_HISTORY);
}

/// Each spec's name, in [`each`]'s order.
pub fn names() -> Vec<&'static str> {
    struct Names(Vec<&'static str>);

    impl Visit for Names {
        fn page<T: Serialize + DeserializeOwned + Send + 'static>(
            &mut self,
            spec: &'static PageSpec<T>,
        ) {
            self.0.push(spec.name);
        }
    }

    let mut names = Names(Vec::new());
    each(&mut names);
    names.0
}

/// The stub every builder shares until its request mechanics are captured.
/// Argument validation still runs first in each builder, so callers get
/// `InvalidArgument` for a malformed query even before mechanics land.
fn recon_pending(page: &str) -> ErpResult<Request> {
    Err(ErpError::ReconPending(page.to_string()))
}

/// Popup request builder (`attendance_history`, `internal_marks_detail`).
///
/// What the real check verified (22 Dec 2026,
/// docs/REAL-STRUCTURE-ANALYSIS-22DEC.md): the parent table's first
/// cell is a link whose text is the course code (Attendance Details
/// `Course Code` column; Internal Marks `Show` column). What it did
/// **not** verify: the popup mechanics behind that link. The served
/// href may be a plain navigable path (a browser click is then a
/// GET — the same read navigation the menu itself performs), an
/// ASP.NET `javascript:__doPostBack(...)` postback, or a bare `#`
/// fragment with a script handler. Only the first is wired: a
/// discovered navigable href builds a plain GET. No href yet, a
/// postback/fragment href, or any other script-driven shape is an
/// honest [`ErpError::ReconPending`] — the postback form fields
/// (`__EVENTTARGET` & friends) are captured at the captcha sitting,
/// never guessed here. A malformed href (controls, whitespace, a
/// non-http(s) scheme that is not the postback shape) is
/// `InvalidArgument` before any network use. The href itself is
/// session-scoped: it is never echoed into an error.
fn popup_request(page: &str, query: &Query) -> ErpResult<Request> {
    query.require_arg("course_code")?;
    discovered_get_request(page, query)
}

/// Generic page fetch: a plain GET of the session-discovered href
/// for the page's label — the read navigation the portal menu/tab
/// itself performs, and the safest fetch that needs no captured
/// form mechanics. Shared by the popup builders (row href) and
/// `results` (Result Details tab href; its radio postback is
/// uncaptured, so this GET is all that may be sent — see the
/// module docs). Same refusal shapes as `popup_request` documents:
/// no href, fragment or `javascript:` postback href is
/// [`ErpError::ReconPending`]; a malformed href is
/// `InvalidArgument` before any network use, and the href is never
/// echoed into an error.
fn discovered_get_request(page: &str, query: &Query) -> ErpResult<Request> {
    let Some(href) = query.discovered_href else {
        return recon_pending(page);
    };
    let href = href.trim();
    if href.is_empty() || href.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(ErpError::InvalidArgument(format!(
            "page {page} discovered href is malformed"
        )));
    }
    // Fragment-only (`#`, `#popup`): the click is script-driven.
    if href.starts_with('#') {
        return recon_pending(page);
    }
    // A scheme is present when a `:` precedes any `/`, `?` or `#`.
    let scheme = href.split_once(':').and_then(|(head, _)| {
        (!head.is_empty()
            && head
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
            && !head.contains(['/', '?', '#']))
        .then_some(head)
    });
    if let Some(scheme) = scheme {
        if scheme.eq_ignore_ascii_case("javascript") {
            // ASP.NET postback link: mechanics uncaptured.
            return recon_pending(page);
        }
        if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
            return Err(ErpError::InvalidArgument(format!(
                "page {page} discovered href has an unsupported scheme"
            )));
        }
    }
    Ok(Request::get(href.to_string()))
}

/// Blank-primary-row helpers for the specs' `is_empty` checks. A
/// vector of rows whose every meaningful field is blank is drift
/// (an empty grid row in a changed layout, a corrupt cache), not
/// data: counting it non-empty would let it overwrite a good cache,
/// which is exactly what the cache guard exists to prevent. The
/// generic-row pages already check this via `RecordRow::is_empty`;
/// typed rows get the same treatment here. Misreading a real row as
/// blank only delays an update (guard keeps the old cache); the
/// opposite direction loses data.
fn blank(text: &str) -> bool {
    text.trim().is_empty()
}

fn opt_blank(text: Option<&String>) -> bool {
    text.is_none_or(|text| blank(text))
}

fn fields_blank(fields: &[LabelValue]) -> bool {
    fields.iter().all(|field| blank(&field.value))
}

/// A marks/credits/SGPA figure that is absent or impossible
/// (non-finite or negative, from a corrupt cache): not data, so it
/// alone must not count as a non-empty parse. No upper cap — the
/// scales are unverified. The parser already refuses such values;
/// this is the same guard for payloads read back from cache.
fn number_blank(value: Option<f32>) -> bool {
    value.is_none_or(|value| !(value.is_finite() && value >= 0.0))
}

const HOUR: u64 = 3_600;
const DAY: u64 = 24 * HOUR;

pub const DASHBOARD: PageSpec<DashboardData> = PageSpec {
    name: dashboard::PAGE,
    args: &[],
    // The landing page after login; every widget rides on it.
    nav: NavSpec::dashboard("Dashboard"),
    cache_file: "dashboard.json",
    freshness_ttl_secs: 6 * HOUR,
    schema_version: SCHEMA_VERSION,
    term_scoped: true,
    empty_policy: EmptyPolicy::ExpectedNonEmpty,
    build_request: |_| recon_pending(dashboard::PAGE),
    parse: dashboard::parse_dashboard,
    is_empty: |d| d.is_empty(),
};

pub const ATTENDANCE: PageSpec<AttendanceData> = PageSpec {
    name: attendance::PAGE,
    args: &[],
    // Student Complete Detail search → Attendance Details tab (not
    // Academic > Attendance Management, which is only the OD Apply
    // by Student form). New real route noted: Academic > Student
    // Related > Student Attendance Details also exists; its page
    // shape is unverified, so the verified tab stays primary until
    // that page is captured — not assumed equivalent.
    nav: NavSpec::tab("Attendance Details"),
    cache_file: "attendance.json",
    freshness_ttl_secs: 6 * HOUR,
    schema_version: SCHEMA_VERSION,
    term_scoped: true,
    empty_policy: EmptyPolicy::ExpectedNonEmpty,
    build_request: |_| recon_pending(attendance::PAGE),
    parse: attendance::parse_attendance,
    // Primary rows decide emptiness: summary boxes surviving while
    // every course row vanished (or went blank) is drift, and the
    // guard must treat the parse as empty so it cannot overwrite
    // good cache.
    is_empty: |d| {
        d.courses
            .iter()
            .all(|c| blank(&c.course_code) && blank(&c.course_name))
    },
};

pub const ATTENDANCE_HISTORY: PageSpec<AttendanceHistoryData> = PageSpec {
    name: attendance_history::PAGE,
    args: &["course_code"],
    nav: NavSpec::popup(attendance::PAGE),
    cache_file: "attendance_history.json",
    freshness_ttl_secs: 6 * HOUR,
    schema_version: SCHEMA_VERSION,
    term_scoped: true,
    empty_policy: EmptyPolicy::LegitimatelyEmpty,
    build_request: |q| popup_request(attendance_history::PAGE, q),
    parse: attendance_history::parse_attendance_history,
    is_empty: |d| {
        d.entries.iter().all(|e| {
            blank(&e.date)
                && opt_blank(e.slot.as_ref())
                && opt_blank(e.session_type.as_ref())
                && opt_blank(e.label.as_ref())
        })
    },
};

pub const TIMETABLE: PageSpec<TimetableData> = PageSpec {
    name: timetable::PAGE,
    args: &[],
    // Dashboard Class Time Table widget (verified shape: Time | Day |
    // Monday..Saturday grid). New real route noted: Academic >
    // Student Related > My Time Table exists in the real menu; its
    // page shape is unverified, so the widget stays primary until
    // that page is captured. The Today's widget showed headers with
    // zero rows, so an empty grid is a legitimate state, not drift;
    // the cache guard still never lets it overwrite a non-empty
    // cache.
    nav: NavSpec::dashboard("Class Time Table"),
    cache_file: "timetable.json",
    freshness_ttl_secs: DAY,
    schema_version: SCHEMA_VERSION,
    term_scoped: true,
    empty_policy: EmptyPolicy::LegitimatelyEmpty,
    build_request: |_| recon_pending(timetable::PAGE),
    parse: timetable::parse_timetable,
    is_empty: |d| {
        d.slots
            .iter()
            .all(|s| blank(&s.slot_label) && blank(&s.course_code))
    },
};

pub const INTERNAL_MARKS: PageSpec<InternalMarksData> = PageSpec {
    name: internal_marks::PAGE,
    args: &[],
    // Student Complete Detail search → Internal Marks tab.
    nav: NavSpec::tab("Internal Marks"),
    cache_file: "internal_marks.json",
    freshness_ttl_secs: 6 * HOUR,
    // v2: course-level obtained (tab prints obtained, no max).
    schema_version: SCHEMA_VERSION + 1,
    term_scoped: true,
    empty_policy: EmptyPolicy::ExpectedNonEmpty,
    build_request: |_| recon_pending(internal_marks::PAGE),
    parse: internal_marks::parse_internal_marks,
    is_empty: |d| {
        d.courses.iter().all(|c| {
            blank(&c.course_code)
                && opt_blank(c.course_name.as_ref())
                && number_blank(c.obtained)
                && c.components.iter().all(|m| {
                    blank(&m.assessment_type) && number_blank(m.obtained) && number_blank(m.max)
                })
        })
    },
};

pub const INTERNAL_MARKS_DETAIL: PageSpec<InternalMarksDetailData> = PageSpec {
    name: internal_marks_detail::PAGE,
    args: &["course_code"],
    nav: NavSpec::popup(internal_marks::PAGE),
    cache_file: "internal_marks_detail.json",
    freshness_ttl_secs: 6 * HOUR,
    schema_version: SCHEMA_VERSION,
    term_scoped: true,
    empty_policy: EmptyPolicy::LegitimatelyEmpty,
    build_request: |q| popup_request(internal_marks_detail::PAGE, q),
    parse: internal_marks_detail::parse_internal_marks_detail,
    is_empty: |d| {
        d.components
            .iter()
            .all(|m| blank(&m.assessment_type) && number_blank(m.obtained) && number_blank(m.max))
    },
};

/// FLAGGED — no real route. The real Student Complete Detail tabs
/// (22 Dec 2026) have no `Marks Details` tab, and no menu item
/// carries that name. `Assignment Marks` (Academic > Student
/// Related) is a new real route, but its page shape is unverified
/// and assignment marks are not assumed to be this generic marks
/// grid, so this spec is disabled rather than repointed on a guess.
/// Not listed in [`each`]; re-enable only when a real source page is
/// captured and matched to this parser. Name/cache file kept.
pub const MARKS_DETAILS: PageSpec<MarksDetailsData> = PageSpec {
    name: marks_details::PAGE,
    args: &[],
    nav: NavSpec::disabled(),
    cache_file: "marks_details.json",
    freshness_ttl_secs: DAY,
    schema_version: SCHEMA_VERSION,
    term_scoped: true,
    empty_policy: EmptyPolicy::LegitimatelyEmpty,
    // Disabled means disabled (see HOSTEL_FEES): never navigable
    // until a real route is verified.
    build_request: |_| {
        Err(ErpError::ConfigurationError(
            "marks_details is disabled: no Marks Details tab/menu in the real ERP".to_string(),
        ))
    },
    parse: marks_details::parse_marks_details,
    is_empty: |d| d.rows.iter().all(|r| r.is_empty()),
};

pub const RESULTS: PageSpec<ResultData> = PageSpec {
    name: results::PAGE,
    args: &[],
    // Result Details tab. Examination > Student Related > Download
    // Grade Card is a separate document route, not this tab.
    // Browser-proven 23 Dec 2026: the tab offers Semester/Year
    // radios I | II only (no current-semester radio — its result
    // is not published yet) and the summary table, with the ERP's
    // printed SGPA/CGPA, appears after a radio is selected. The
    // generic tab GET below is wired honestly; the radio postback
    // mechanics are uncaptured (module docs list the capture
    // needed), so a pre-selection page is ReconPending from the
    // parser, never an empty "not published" cache and never a
    // guessed POST. When a selection *is* printed (checked radio
    // beside the table) the parser labels the payload with that
    // radio's semester; figures stay exactly as printed, CGPA is
    // never recomputed and there is no planner.
    nav: NavSpec::tab("Result Details"),
    cache_file: "results.json",
    freshness_ttl_secs: DAY,
    schema_version: SCHEMA_VERSION,
    // Term-scoped under the current term even though summaries
    // span past semesters: each row carries its own printed
    // session label, and archiving a duplicate on rollover is
    // harmless while a global file could be overwritten by a
    // partial (single-radio) fetch.
    term_scoped: true,
    empty_policy: EmptyPolicy::LegitimatelyEmpty,
    build_request: |q| discovered_get_request(results::PAGE, q),
    parse: results::parse_results,
    // A non-finite/negative figure (SGPA/CGPA, credits, grade
    // points, total marks; corrupt cache or drift) is not data:
    // it alone must not count as a published result. No upper
    // cap — the scales are unverified (see `number_blank`).
    is_empty: |d| {
        d.courses.iter().all(|c| {
            blank(&c.course_code)
                && opt_blank(c.course_name.as_ref())
                && opt_blank(c.grade.as_ref())
                && number_blank(c.credits)
                && number_blank(c.grade_points)
                && number_blank(c.total_marks)
        }) && number_blank(d.sgpa)
            && number_blank(d.cgpa)
            // Real tab prints per-semester summary rows, no course
            // rows: a summary carrying figures is data even when
            // the mirrored SGPA/CGPA are absent.
            && d.summaries.iter().all(|summary| {
                opt_blank(summary.session.as_ref())
                    && summary.registered_courses.is_none()
                    && summary.failed_courses.is_none()
                    && number_blank(summary.registered_credits)
                    && number_blank(summary.earned_credits)
                    && number_blank(summary.sgpa)
                    && number_blank(summary.cgpa)
            })
    },
};

pub const FEES: PageSpec<FeeStatus> = PageSpec {
    name: fees::PAGE,
    args: &[],
    // Student Complete Detail search → Fees Details tab carries the
    // read-only ledger (Applied/Paid/Excess/Outstanding). Instalments are
    // read-only due-date/balance info only when a read-only source shows
    // them; payment pages are excluded and never navigated (Kunal's
    // decision: no payment in the app, like MITAOE Mate).
    nav: NavSpec::tab("Fees Details"),
    cache_file: "fees.json",
    freshness_ttl_secs: DAY,
    // v2: Applied/Paid/Excess/Outstanding columns (real check).
    schema_version: SCHEMA_VERSION + 1,
    term_scoped: false,
    empty_policy: EmptyPolicy::ExpectedNonEmpty,
    build_request: |_| recon_pending(fees::PAGE),
    parse: fees::parse_fees,
    // Instalments are data too: an instalment-only payload (rows
    // vanished, schedule surviving) is not empty, and blank rows
    // alone are not data.
    is_empty: |d| {
        d.rows.iter().all(|r| {
            blank(&r.year)
                && opt_blank(r.semester.as_ref())
                && blank(&r.category)
                // Non-positive paise is not data: a negative figure
                // is corrupt-cache/drift, like a NaN mark, and must
                // not alone count as a ledger that overwrites cache.
                && r.applied_paise <= 0
                && r.paid_paise <= 0
                && r.excess_paise <= 0
                && r.outstanding_paise <= 0
                && opt_blank(r.receipt_date.as_ref())
                && opt_blank(r.receipt_no.as_ref())
                && opt_blank(r.cancelled.as_ref())
        }) && d.installments.iter().all(|i| {
            opt_blank(i.label.as_ref())
                && opt_blank(i.due_date.as_ref())
                && i.fine_paise.is_none_or(|v| v <= 0)
                && i.payable_paise.is_none_or(|v| v <= 0)
        })
    },
};

/// Disabled / out-of-scope. The real menu has no hostel-fees item
/// (`Hostel Leave Apply` is a leave form, not a ledger; there is no
/// `Online Payment Hostel` item either), and Kunal's decision is
/// no payment in the app (like MITAOE Mate): hostel fees stay a read-only
/// display type/parser, but this spec must not route through a payment
/// page. It is not repointed at the Fees Details tab either — that tab
/// is the academic ledger (`FEES`) and there is no evidence it carries
/// hostel rows, so repointing would mislabel academic data as hostel.
/// Not listed in [`each`]; re-enable only if a read-only hostel source
/// is verified. Name/cache file kept for cache stability.
pub const HOSTEL_FEES: PageSpec<FeeStatus> = PageSpec {
    name: hostel_fees::PAGE,
    args: &[],
    nav: NavSpec::disabled(),
    cache_file: "hostel_fees.json",
    freshness_ttl_secs: DAY,
    // v2: same FeeRow columns as the academic ledger.
    schema_version: SCHEMA_VERSION + 1,
    term_scoped: false,
    empty_policy: EmptyPolicy::ExpectedNonEmpty,
    // Disabled means disabled, not "pending capture": a builder that
    // only says ReconPending would silently become navigable the day
    // request mechanics land for other pages.
    build_request: |_| {
        Err(ErpError::ConfigurationError(
            "hostel_fees is disabled: no verified non-payment source".to_string(),
        ))
    },
    parse: hostel_fees::parse_hostel_fees,
    // Instalments are data too: an instalment-only payload (rows
    // vanished, schedule surviving) is not empty, and blank rows
    // alone are not data.
    is_empty: |d| {
        d.rows.iter().all(|r| {
            blank(&r.year)
                && opt_blank(r.semester.as_ref())
                && blank(&r.category)
                // Non-positive paise is not data: a negative figure
                // is corrupt-cache/drift, like a NaN mark, and must
                // not alone count as a ledger that overwrites cache.
                && r.applied_paise <= 0
                && r.paid_paise <= 0
                && r.excess_paise <= 0
                && r.outstanding_paise <= 0
                && opt_blank(r.receipt_date.as_ref())
                && opt_blank(r.receipt_no.as_ref())
                && opt_blank(r.cancelled.as_ref())
        }) && d.installments.iter().all(|i| {
            opt_blank(i.label.as_ref())
                && opt_blank(i.due_date.as_ref())
                && i.fine_paise.is_none_or(|v| v <= 0)
                && i.payable_paise.is_none_or(|v| v <= 0)
        })
    },
};

pub const NOTICES: PageSpec<NoticesData> = PageSpec {
    name: notices::PAGE,
    args: &[],
    // No notices menu item exists; the dashboard Notice/News widget
    // and its auto-open modal are the only source (real check).
    nav: NavSpec::dashboard("Notice/News"),
    cache_file: "notices.json",
    freshness_ttl_secs: 6 * HOUR,
    schema_version: SCHEMA_VERSION,
    term_scoped: false,
    empty_policy: EmptyPolicy::LegitimatelyEmpty,
    build_request: |_| recon_pending(notices::PAGE),
    parse: notices::parse_notices,
    is_empty: |d| {
        d.notices.iter().all(|n| {
            blank(&n.title)
                && opt_blank(n.date.as_ref())
                && opt_blank(n.category.as_ref())
                && opt_blank(n.body.as_ref())
                && opt_blank(n.source.as_ref())
                && opt_blank(n.expires_on.as_ref())
                && n.attachment
                    .as_ref()
                    .is_none_or(|a| opt_blank(a.label.as_ref()) && opt_blank(a.url.as_ref()))
        })
    },
};

pub const EXAM_SCHEDULE: PageSpec<ExamScheduleData> = PageSpec {
    name: exam_schedule::PAGE,
    args: &[],
    // Dashboard Exam Time Table widget (verified shape). The menu
    // also carries Academic > Student Related > Exam Time Table and
    // Examination > Student Related > Student Exam TimeTable; their
    // page shapes are unverified, so the widget stays primary.
    nav: NavSpec::dashboard("Exam Time Table"),
    cache_file: "exam_schedule.json",
    freshness_ttl_secs: DAY,
    schema_version: SCHEMA_VERSION,
    term_scoped: true,
    empty_policy: EmptyPolicy::LegitimatelyEmpty,
    build_request: |_| recon_pending(exam_schedule::PAGE),
    parse: exam_schedule::parse_exam_schedule,
    is_empty: |d| {
        d.exams.iter().all(|e| {
            blank(&e.date)
                && blank(&e.slot_label)
                && blank(&e.course_code)
                && opt_blank(e.course_name.as_ref())
                && opt_blank(e.semester.as_ref())
        })
    },
};

pub const EXAM_REGISTRATION: PageSpec<ExamRegistrationData> = PageSpec {
    name: exam_registration::PAGE,
    args: &[],
    nav: NavSpec::menu("Examination", "Student Related", "EXAM REGISTRATION"),
    cache_file: "exam_registration.json",
    freshness_ttl_secs: DAY,
    schema_version: SCHEMA_VERSION,
    term_scoped: true,
    empty_policy: EmptyPolicy::LegitimatelyEmpty,
    build_request: |_| recon_pending(exam_registration::PAGE),
    parse: exam_registration::parse_exam_registration,
    is_empty: |d| {
        d.rows.iter().all(|r| {
            opt_blank(r.course_code.as_ref())
                && opt_blank(r.course_name.as_ref())
                && opt_blank(r.semester.as_ref())
                && opt_blank(r.status.as_ref())
                && fields_blank(&r.extra)
        })
    },
};

pub const ADMIT_CARD: PageSpec<AdmitCardData> = PageSpec {
    name: admit_card::PAGE,
    args: &[],
    // Real label is all-caps ADMIT CARD (Examination > Student
    // Related); "Admit Card" was the earlier recon spelling.
    nav: NavSpec::menu("Examination", "Student Related", "ADMIT CARD"),
    cache_file: "admit_card.json",
    freshness_ttl_secs: DAY,
    schema_version: SCHEMA_VERSION,
    term_scoped: true,
    empty_policy: EmptyPolicy::LegitimatelyEmpty,
    build_request: |_| recon_pending(admit_card::PAGE),
    parse: admit_card::parse_admit_card,
    is_empty: |d| {
        !d.download_available
            && d.rows.iter().all(|r| {
                opt_blank(r.course_code.as_ref())
                    && opt_blank(r.course_name.as_ref())
                    && opt_blank(r.exam_name.as_ref())
                    && opt_blank(r.seat_no.as_ref())
                    && fields_blank(&r.extra)
            })
    },
};

pub const PROFILE: PageSpec<StudentProfile> = PageSpec {
    name: profile::PAGE,
    args: &[],
    // FLAGGED remap: there is no `Student Information` menu item in
    // the real menu. Identity fields live on Student Complete
    // Detail → Personal Details tab; that tab's exact field shape
    // for this parser is unverified, so the route is real but the
    // extraction still needs a captured page before it is trusted.
    nav: NavSpec::tab("Personal Details"),
    cache_file: "profile.json",
    freshness_ttl_secs: 7 * DAY,
    schema_version: SCHEMA_VERSION,
    term_scoped: false,
    empty_policy: EmptyPolicy::ExpectedNonEmpty,
    build_request: |_| recon_pending(profile::PAGE),
    parse: profile::parse_profile,
    is_empty: |d| {
        blank(&d.name)
            && opt_blank(d.prn.as_ref())
            && opt_blank(d.programme.as_ref())
            && opt_blank(d.branch.as_ref())
            && opt_blank(d.semester.as_ref())
            && opt_blank(d.division.as_ref())
            && opt_blank(d.batch.as_ref())
            && opt_blank(d.email.as_ref())
            && opt_blank(d.phone.as_ref())
            && fields_blank(&d.extra)
    },
};

pub const STUDENT_DETAIL: PageSpec<StudentDetailData> = PageSpec {
    name: student_detail::PAGE,
    args: &[],
    // Covers the identity tabs (Personal Details primary; Parents
    // Details / Address Details / Previous Education / Educational
    // Gap feed the same sections). `Student Info` was an invented
    // tab name; the real first tab is Personal Details.
    nav: NavSpec::tab("Personal Details"),
    cache_file: "student_detail.json",
    freshness_ttl_secs: 7 * DAY,
    schema_version: SCHEMA_VERSION,
    term_scoped: false,
    empty_policy: EmptyPolicy::ExpectedNonEmpty,
    build_request: |_| recon_pending(student_detail::PAGE),
    parse: student_detail::parse_student_detail,
    // Sections of blank values are drift, not identity data.
    is_empty: |d| d.sections.iter().all(|s| s.is_empty()),
};

pub const COURSE_REGISTERED: PageSpec<CourseRegisteredData> = PageSpec {
    name: course_registered::PAGE,
    args: &[],
    // Course Registered tab (read list). Student Course
    // Registration / Student Elective Registration menu items are
    // the registration actions, not this read page.
    nav: NavSpec::tab("Course Registered"),
    cache_file: "course_registered.json",
    freshness_ttl_secs: DAY,
    schema_version: SCHEMA_VERSION,
    term_scoped: true,
    empty_policy: EmptyPolicy::ExpectedNonEmpty,
    build_request: |_| recon_pending(course_registered::PAGE),
    parse: course_registered::parse_course_registered,
    is_empty: |d| {
        d.courses.iter().all(|c| {
            blank(&c.course_code)
                && blank(&c.course_name)
                && number_blank(c.credits)
                && !c.is_audit
                && !c.is_honor
                && !c.is_backlog
                // A blank `Other(" ")` type is no type (corrupt
                // cache): like a blank string/number above, it alone
                // must not count as data and overwrite a good cache.
                && c.course_type.as_ref().is_none_or(|t| blank(t.label()))
                && opt_blank(c.session.as_ref())
                && opt_blank(c.semester.as_ref())
                && opt_blank(c.section.as_ref())
                && opt_blank(c.course_status.as_ref())
                && opt_blank(c.exam_type.as_ref())
                && opt_blank(c.registration_type.as_ref())
        })
    },
};

pub const OD_RECORDS: PageSpec<OdRecordsData> = PageSpec {
    name: od_records::PAGE,
    args: &[],
    // Academic > Attendance Management > OD Apply by Student is
    // only this OD form (real check 22 Dec 2026); attendance data
    // itself lives on the Student Complete Detail → Attendance
    // Details tab. Read side only: submitting the form is a
    // separate user-confirmed action, never a sync step.
    nav: NavSpec::menu("Academic", "Attendance Management", "OD Apply by Student"),
    cache_file: "od_records.json",
    freshness_ttl_secs: 6 * HOUR,
    schema_version: SCHEMA_VERSION,
    term_scoped: true,
    empty_policy: EmptyPolicy::LegitimatelyEmpty,
    build_request: |_| recon_pending(od_records::PAGE),
    parse: od_records::parse_od_records,
    is_empty: |d| {
        d.records.iter().all(|r| {
            opt_blank(r.id.as_ref())
                && opt_blank(r.from_date.as_ref())
                && opt_blank(r.to_date.as_ref())
                && opt_blank(r.reason.as_ref())
                && opt_blank(r.status.as_ref())
                && fields_blank(&r.extra)
        })
    },
};

pub const PLACEMENT: PageSpec<PlacementData> = PageSpec {
    name: placement::PAGE,
    args: &[],
    nav: NavSpec::dashboard("Placement Details"),
    cache_file: "placement.json",
    freshness_ttl_secs: DAY,
    schema_version: SCHEMA_VERSION,
    term_scoped: false,
    empty_policy: EmptyPolicy::LegitimatelyEmpty,
    build_request: |_| recon_pending(placement::PAGE),
    parse: placement::parse_placement,
    is_empty: |d| {
        d.drives.iter().all(|r| {
            blank(&r.company)
                && opt_blank(r.date.as_ref())
                && opt_blank(r.salary.as_ref())
                && opt_blank(r.eligibility.as_ref())
                && opt_blank(r.degree_branch.as_ref())
        })
    },
};

pub const HOLIDAYS: PageSpec<HolidaysData> = PageSpec {
    name: holidays::PAGE,
    args: &[],
    nav: NavSpec::dashboard("Holiday Details"),
    cache_file: "holidays.json",
    freshness_ttl_secs: 7 * DAY,
    schema_version: SCHEMA_VERSION,
    term_scoped: false,
    empty_policy: EmptyPolicy::ExpectedNonEmpty,
    build_request: |_| recon_pending(holidays::PAGE),
    parse: holidays::parse_holidays,
    is_empty: |d| {
        d.holidays
            .iter()
            .all(|h| blank(&h.title) && blank(&h.date) && opt_blank(h.day.as_ref()))
    },
};

pub const ASSIGNMENTS: PageSpec<AssignmentsData> = PageSpec {
    name: assignments::PAGE,
    args: &[],
    // Dashboard Assignments widget (count). Academic > Student
    // Related > Assignment Upload (write) and > Assignment Marks
    // (new real route, shape unverified) are separate menu pages,
    // not this widget.
    nav: NavSpec::dashboard("Assignments"),
    cache_file: "assignments.json",
    freshness_ttl_secs: 6 * HOUR,
    schema_version: SCHEMA_VERSION,
    term_scoped: true,
    empty_policy: EmptyPolicy::LegitimatelyEmpty,
    build_request: |_| recon_pending(assignments::PAGE),
    parse: assignments::parse_assignments,
    is_empty: |d| d.count.is_none(),
};

pub const MENTOR: PageSpec<MentorData> = PageSpec {
    name: mentor::PAGE,
    args: &[],
    nav: NavSpec::tab("Mentor-Mentee"),
    cache_file: "mentor.json",
    freshness_ttl_secs: 7 * DAY,
    schema_version: SCHEMA_VERSION,
    term_scoped: false,
    empty_policy: EmptyPolicy::ExpectedNonEmpty,
    build_request: |_| recon_pending(mentor::PAGE),
    parse: mentor::parse_mentor,
    is_empty: |d| {
        d.mentor_name
            .as_deref()
            .is_none_or(|name| name.trim().is_empty())
            && d.sections.iter().all(|s| s.is_empty())
    },
};

pub const FEEDBACK: PageSpec<FeedbackData> = PageSpec {
    name: feedback::PAGE,
    args: &[],
    // Academic > FeedBack > Feedback Submission (real label/path;
    // `Student Feedback Form` does not exist). Academic > Student
    // Related > Student Course Feedback is a distinct menu item
    // whose shape is unverified — not assumed to be this page.
    nav: NavSpec::menu("Academic", "FeedBack", "Feedback Submission"),
    cache_file: "feedback.json",
    freshness_ttl_secs: DAY,
    schema_version: SCHEMA_VERSION,
    term_scoped: true,
    empty_policy: EmptyPolicy::LegitimatelyEmpty,
    build_request: |_| recon_pending(feedback::PAGE),
    parse: feedback::parse_feedback,
    is_empty: |d| d.rows.iter().all(|r| r.is_empty()),
};

pub const GRIEVANCE_HISTORY: PageSpec<GrievanceData> = PageSpec {
    name: grievance_history::PAGE,
    args: &[],
    // Administration > Grievance Redressal > Transaction: the leaf
    // item is `Transaction`; `Grievance Redressal` is the
    // subsection heading, never resolved itself.
    nav: NavSpec::menu("Administration", "Grievance Redressal", "Transaction"),
    cache_file: "grievance_history.json",
    freshness_ttl_secs: DAY,
    schema_version: SCHEMA_VERSION,
    term_scoped: true,
    empty_policy: EmptyPolicy::LegitimatelyEmpty,
    build_request: |_| recon_pending(grievance_history::PAGE),
    parse: grievance_history::parse_grievance_history,
    is_empty: |d| d.history.iter().all(|r| r.is_empty()),
};

/// FLAGGED — no real route. The real Student Complete Detail tabs
/// (22 Dec 2026) have no `Disciplinary` tab and no menu item carries
/// it. Disabled rather than repointed on a guess; not listed in
/// [`each`]. Name/cache file kept for cache stability.
pub const DISCIPLINARY: PageSpec<DisciplinaryData> = PageSpec {
    name: disciplinary::PAGE,
    args: &[],
    nav: NavSpec::disabled(),
    cache_file: "disciplinary.json",
    freshness_ttl_secs: 7 * DAY,
    schema_version: SCHEMA_VERSION,
    term_scoped: true,
    empty_policy: EmptyPolicy::LegitimatelyEmpty,
    build_request: |_| {
        Err(ErpError::ConfigurationError(
            "disciplinary is disabled: no Disciplinary tab/menu in the real ERP".to_string(),
        ))
    },
    parse: disciplinary::parse_disciplinary,
    is_empty: |d| d.rows.iter().all(|r| r.is_empty()),
};

/// FLAGGED — no real route. The real Student Complete Detail tabs
/// have no `Revaluation Details` tab and the real Examination menu
/// (EXAM REGISTRATION | ADMIT CARD | Download Grade Card |
/// Improvement Exam Registration | Student Exam TimeTable) has no
/// revaluation item. Disabled rather than invented; not listed in
/// [`each`]. Name/cache file kept for cache stability.
pub const REVALUATION_DETAILS: PageSpec<RevaluationData> = PageSpec {
    name: revaluation_details::PAGE,
    args: &[],
    nav: NavSpec::disabled(),
    cache_file: "revaluation_details.json",
    freshness_ttl_secs: DAY,
    schema_version: SCHEMA_VERSION,
    term_scoped: true,
    empty_policy: EmptyPolicy::LegitimatelyEmpty,
    build_request: |_| {
        Err(ErpError::ConfigurationError(
            "revaluation_details is disabled: no revaluation tab/menu in the real ERP".to_string(),
        ))
    },
    parse: revaluation_details::parse_revaluation_details,
    is_empty: |d| d.rows.iter().all(|r| r.is_empty()),
};

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Serialize;
    use serde::de::DeserializeOwned;

    use crate::types::{
        CourseRegisteredData, CourseType, DashboardData, DetailSection, FeeInstallment, FeeKind,
        FeeRow, FeeStatus, FeedbackData, InternalMarkComponent, InternalMarksDetailData,
        LabelValue, MentorData, Notice, NoticesData, RecordRow, RegisteredCourse, ResultCourse,
        ResultData, StudentDetailData,
    };

    #[test]
    fn payment_label_variants_stay_excluded() {
        for label in [
            "Online Payment",
            "Online Payments",
            "Hostel Online Payment",
            "Online Payment History",
            "Online-Payment-Receipt",
            "Payment Online",
            "PAYMENT  ONLINE  HOSTEL",
            "Payment",
            "Payment History",
            // Real-menu payment item with no payment/pay word.
            "Apply for Exam Fees",
            "Apply For Exam Fee",
            // Forward long and reversed exam-fee spellings, and the
            // word pair apart ("examinationfee" has no "examfee" in it).
            "Apply for Examination Fees",
            "Examination Fee",
            "ExaminationFees",
            "Fees for Exam",
            "Fee for Examination",
            "FeesExamination",
            "FeeExam",
            "Exam Feedback and Exam Fees",
            // Fee-office names, flat and as words.
            "Generate Challan",
            "GenerateChallan",
            "Fee Remittance",
            "NEFT",
            "NEFT Transfer",
            "Net Banking",
            "NetBanking",
            "Exam Fees Apply",
            "apply-for-exam-fees",
            "APPLY  FOR  EXAM  FEES.",
            // Verb forms carry no "payment" substring.
            "Pay Online",
            "Online Pay",
            "Pay Fees",
            "Fee Pay",
            "Pay Now",
            "Checkout",
            "Pay",
            // Standalone/camel-case "pay" word, as Kotlin blocks it.
            "Proceed to Pay",
            "Pay Hostel",
            "PayHostel",
            "Pay Dues",
            // Acronym-to-word and letter/digit boundaries: a
            // lowercase-to-uppercase split alone reads these as one
            // unknown word and lets them through as merely unknown.
            "PAYHostel",
            "HOSTELPay",
            "EPay",
            "Pay123",
            "123Pay",
            // Lookalike spellings fold to ASCII before matching:
            // fullwidth, accented, combining-mark and circled
            // payment items are still payment items.
            "Ｐａｙｍｅｎｔ",
            "Ｏｎｌｉｎｅ　Ｐａｙｍｅｎｔ",
            "Pàymént",
            "Pa\u{0301}yment",
            "Ⓟⓐⓨⓜⓔⓝⓣ",
            "Ｐａｙ Hostel",
            // All-caps suffix: no boundary for the standalone scan.
            "HOSTELPAY",
            "BILLPAY",
            "FEESPAY",
            // Cyrillic/Greek homoglyphs fold before matching.
            "P\u{430}yment",
            "Paym\u{435}nt",
            "\u{3a1}ayment",
        ] {
            assert!(is_excluded_menu_label("Academic", label), "{label}");
            assert!(is_excluded_menu_label("Renamed", label), "{label}");
        }
        for label in [
            "Student Complete Detail",
            "Fees Details",
            // Real navigable labels that share words with the
            // excluded payment items must stay navigable.
            "My Time Table",
            "Apply for Bonafide Certificate",
            "Assignment Upload",
            "Student Attendance Details",
            "Apply for Scholarship",
            "Scholarship Registration",
            "Student Course Registration",
            "Student Course Feedback",
            "Apply for Branch Change",
            "Assignment Marks",
            "Hostel Leave Apply",
            "Feedback Submission",
            // Exam/examination feedback is not an exam fee, however
            // squashed, and a word merely carrying "imps" is no transfer.
            "Exam Feedback",
            "Examination Feedback",
            "ExamFeedback",
            "Examination Time Table",
            "Glimpses",
            "OD Apply by Student",
            "EXAM REGISTRATION",
            "ADMIT CARD",
            "Download Grade Card",
            "Transaction",
            "Payroll",
            "Payable",
            "Payroll2026",
            "Payback",
            "Display Settings",
            "Company Details",
            "",
        ] {
            assert!(!is_excluded_menu_label("Academic", label), "{label}");
        }
    }

    #[test]
    fn arg_trims_and_conflicting_duplicates_read_absent() {
        let query = Query {
            term: None,
            args: &[("course_code", "  MOCK301  ")],
            discovered_href: None,
        };
        assert_eq!(query.arg("course_code"), "MOCK301");
        assert_eq!(query.arg("missing"), "");
        let conflict = Query {
            term: None,
            args: &[("course_code", "MOCK301"), ("course_code", "MOCK302")],
            discovered_href: None,
        };
        assert_eq!(conflict.arg("course_code"), "", "never first-wins");
        let agreeing = Query {
            term: None,
            args: &[("course_code", "MOCK301"), ("course_code", " MOCK301 ")],
            discovered_href: None,
        };
        assert_eq!(agreeing.arg("course_code"), "MOCK301");
    }

    #[test]
    fn cache_path_arg_segments_are_bounded_and_single() {
        use crate::term::TermKey;

        let term = TermKey::new("2099-2100", "Sem 5").expect("term");
        // Traversal text stays one escaped segment, never a path.
        let traversal = [("course_code", "../fees")];
        let path = ATTENDANCE_HISTORY
            .cache_path(&Query {
                term: Some(&term),
                args: &traversal,
                discovered_href: None,
            })
            .expect("escaped path");
        assert!(!path.contains("/../"), "{path}");
        assert!(path.ends_with(".json"), "{path}");
        // 256 multibyte chars pass `require_arg` but escape past
        // the filename limit: refuse here, not at cache-write time.
        let long = "é".repeat(256);
        let long_args = [("course_code", long.as_str())];
        assert!(matches!(
            ATTENDANCE_HISTORY.cache_path(&Query {
                term: Some(&term),
                args: &long_args,
                discovered_href: None,
            }),
            Err(ErpError::InvalidArgument(_))
        ));
        let ok_args = [("course_code", "MOCK301")];
        assert!(
            ATTENDANCE_HISTORY
                .cache_path(&Query {
                    term: Some(&term),
                    args: &ok_args,
                    discovered_href: None,
                })
                .is_ok()
        );
        // Term segments get the same bound: 128 multibyte chars pass
        // `TermKey::new` (its cap is in chars) but escape to a
        // >700-byte segment. Either label alone must refuse here,
        // not at cache-write time; a label escaping within the
        // 255-byte filename limit still paths fine.
        for (session, semester) in [
            ("é".repeat(128), "Sem 5".to_string()),
            ("2099-2100".to_string(), "é".repeat(128)),
        ] {
            let long_term = TermKey::new(session, semester).expect("term labels accepted");
            assert!(matches!(
                ATTENDANCE.cache_path(&Query::for_term(&long_term)),
                Err(ErpError::InvalidArgument(_))
            ));
        }
        let fits = TermKey::new("é".repeat(42), "Sem 5").expect("term");
        assert!(ATTENDANCE.cache_path(&Query::for_term(&fits)).is_ok());
    }

    #[test]
    fn termless_term_scoped_pages_file_under_reserved_bucket() {
        use crate::term::TermKey;

        // No discovered term: the reserved bucket, not a refusal —
        // the term is a filing label only, never sent to the ERP.
        const { assert!(ATTENDANCE.term_scoped) };
        assert_eq!(
            ATTENDANCE.cache_path(&Query::NONE).expect("termless path"),
            "pages/~current/attendance.json"
        );
        // Popups keep their arg segment under the bucket.
        let args = [("course_code", "MOCK301")];
        assert_eq!(
            ATTENDANCE_HISTORY
                .cache_path(&Query {
                    term: None,
                    args: &args,
                    discovered_href: None,
                })
                .expect("termless popup path"),
            "pages/~current/attendance_history/MOCK301.json"
        );
        // A missing popup arg still refuses, term or not.
        assert!(matches!(
            ATTENDANCE_HISTORY.cache_path(&Query::NONE),
            Err(ErpError::InvalidArgument(_))
        ));
        // No real label collides with the bucket: `~` percent-
        // encodes, in session, semester and popup-arg position.
        let tilde = TermKey::new("~current", "~current").expect("term");
        assert_eq!(
            ATTENDANCE
                .cache_path(&Query::for_term(&tilde))
                .expect("tilde term path"),
            "pages/%7Ecurrent/%7Ecurrent/attendance.json"
        );
        let tilde_args = [("course_code", "~current")];
        assert_eq!(
            ATTENDANCE_HISTORY
                .cache_path(&Query {
                    term: None,
                    args: &tilde_args,
                    discovered_href: None,
                })
                .expect("tilde arg path"),
            "pages/~current/attendance_history/%7Ecurrent.json"
        );
    }

    #[test]
    fn popup_builder_gets_only_a_navigable_discovered_href() {
        use crate::http::Method;

        let args = [("course_code", "2310212T")];
        for spec_build in [
            ATTENDANCE_HISTORY.build_request,
            INTERNAL_MARKS_DETAIL.build_request,
        ] {
            // Navigable row href (absolute or root-relative): the
            // verified link click, as a plain GET.
            for href in [
                "https://mitaoe.mastersofterp.in/enc-session/popup",
                "/enc-session/popup?course=2310212T",
                "enc-session/popup",
            ] {
                let request = spec_build(&Query {
                    term: None,
                    args: &args,
                    discovered_href: Some(href),
                })
                .expect("navigable popup href builds");
                assert_eq!(request.method, Method::Get);
                assert_eq!(request.url, href);
                assert!(request.body.is_empty());
            }
            // Unverified mechanics stay honest ReconPending: no
            // href discovered yet, ASP.NET postback link, bare
            // fragment. Nothing is guessed, nothing sent.
            for href in [
                None,
                Some("javascript:__doPostBack('ctl00$lnkccode','')"),
                Some("JavaScript:__doPostBack('x','')"),
                Some("#"),
                Some("#popup"),
            ] {
                assert!(
                    matches!(
                        spec_build(&Query {
                            term: None,
                            args: &args,
                            discovered_href: href,
                        }),
                        Err(ErpError::ReconPending(_))
                    ),
                    "{href:?} must refuse as ReconPending"
                );
            }
            // Malformed hrefs refuse before any network use, and
            // the href never echoes into the error.
            for href in [
                "",
                "  ",
                "data:text/html,x",
                "mailto:a@b",
                "/enc x",
                "/enc\nx",
            ] {
                let error = spec_build(&Query {
                    term: None,
                    args: &args,
                    discovered_href: Some(href),
                })
                .expect_err("malformed href refuses");
                assert!(
                    matches!(error, ErpError::InvalidArgument(_)),
                    "{href:?}: {error:?}"
                );
                if href.len() > 2 {
                    assert!(!format!("{error}").contains(href), "href echoed: {error}");
                }
            }
            // Missing course_code is InvalidArgument even with a
            // navigable href: the popup identity comes first.
            assert!(matches!(
                spec_build(&Query {
                    term: None,
                    args: &[],
                    discovered_href: Some("/enc-session/popup"),
                }),
                Err(ErpError::InvalidArgument(_))
            ));
        }
    }

    #[test]
    fn results_builder_gets_only_the_discovered_tab_href() {
        use crate::http::Method;

        // FIX E: the generic Result Details tab fetch is wired —
        // a plain GET of the session-discovered tab href, no
        // guessed radio postback fields, no body.
        let request = (RESULTS.build_request)(&Query {
            term: None,
            args: &[],
            discovered_href: Some("https://mitaoe.mastersofterp.in/enc-session/result-details"),
        })
        .expect("discovered tab href builds");
        assert_eq!(request.method, Method::Get);
        assert_eq!(
            request.url,
            "https://mitaoe.mastersofterp.in/enc-session/result-details"
        );
        assert!(request.body.is_empty());
        // No href yet / postback / fragment tab shapes stay honest
        // ReconPending; malformed hrefs refuse before network use.
        for href in [
            None,
            Some("javascript:__doPostBack('ctl00$tabResult','')"),
            Some("#result"),
        ] {
            assert_eq!(
                (RESULTS.build_request)(&Query {
                    term: None,
                    args: &[],
                    discovered_href: href,
                }),
                Err(ErpError::ReconPending("results".to_string())),
                "{href:?} must refuse as ReconPending"
            );
        }
        assert!(matches!(
            (RESULTS.build_request)(&Query {
                term: None,
                args: &[],
                discovered_href: Some("data:text/html,x"),
            }),
            Err(ErpError::InvalidArgument(_))
        ));
    }

    #[test]
    fn blank_or_invalid_payloads_are_empty() {
        let blank_row = RecordRow::new(vec![LabelValue {
            label: "Status".into(),
            value: " ".into(),
        }]);
        let feedback = FeedbackData {
            rows: vec![blank_row],
            fetched_at_unix: 0,
        };
        assert!(FEEDBACK.is_empty(&feedback));
        let blank_section = DetailSection {
            title: "Student Info".into(),
            fields: vec![LabelValue {
                label: "PRN".into(),
                value: "".into(),
            }],
        };
        assert!(STUDENT_DETAIL.is_empty(&StudentDetailData {
            sections: vec![blank_section.clone()],
            fetched_at_unix: 0,
        }));
        assert!(MENTOR.is_empty(&MentorData {
            mentor_name: Some("  ".into()),
            sections: vec![blank_section],
            fetched_at_unix: 0,
        }));
        for sgpa in [f32::NAN, f32::INFINITY, -1.0] {
            assert!(RESULTS.is_empty(&ResultData {
                semester: None,
                session: None,
                courses: Vec::new(),
                sgpa: Some(sgpa),
                cgpa: None,
                summaries: Vec::new(),
                fetched_at_unix: 0,
            }));
        }
        assert!(!RESULTS.is_empty(&ResultData {
            semester: None,
            session: None,
            courses: Vec::new(),
            sgpa: Some(8.5),
            cgpa: None,
            summaries: Vec::new(),
            fetched_at_unix: 0,
        }));
        // The same impossible-figure guard covers course/component
        // numbers, not just SGPA/CGPA: a blank row whose only
        // content is NaN credits / negative marks is not data and
        // must not overwrite a good cache.
        assert!(RESULTS.is_empty(&ResultData {
            semester: None,
            session: None,
            courses: vec![ResultCourse {
                course_code: " ".into(),
                course_name: None,
                credits: Some(f32::NAN),
                grade: None,
                grade_points: Some(-1.0),
                total_marks: Some(f32::INFINITY),
            }],
            sgpa: None,
            cgpa: None,
            summaries: Vec::new(),
            fetched_at_unix: 0,
        }));
        assert!(INTERNAL_MARKS_DETAIL.is_empty(&InternalMarksDetailData {
            course_code: "MOCK301".into(),
            course_name: None,
            components: vec![InternalMarkComponent {
                assessment_type: " ".into(),
                obtained: Some(f32::NAN),
                max: Some(-10.0),
            }],
            fetched_at_unix: 0,
        }));
        assert!(COURSE_REGISTERED.is_empty(&CourseRegisteredData {
            session: None,
            semester: None,
            courses: vec![RegisteredCourse {
                course_code: " ".into(),
                course_name: " ".into(),
                credits: Some(f32::NAN),
                is_audit: false,
                is_honor: false,
                is_backlog: false,
                // A blank `Other` type is no type, not data.
                course_type: Some(CourseType::Other(" ".into())),
                session: None,
                semester: None,
                section: None,
                course_status: None,
                exam_type: None,
                registration_type: None,
            }],
            registration_slip_available: false,
            fetched_at_unix: 0,
        }));
        // Dashboard emptiness is the same guard via its own method.
        let dashboard = DashboardData {
            institute: Vec::new(),
            attendance_overall_percent: Some(999.0),
            assignments_count: None,
            announcements: Vec::new(),
            notifications: Vec::new(),
            today_timetable: Vec::new(),
            class_timetable: Vec::new(),
            attendance_by_subject: Vec::new(),
            exam_timetable: Vec::new(),
            placement: Vec::new(),
            holidays: Vec::new(),
            notices: Vec::new(),
            fetched_at_unix: 0,
        };
        assert!(DASHBOARD.is_empty(&dashboard));
        // A blank-primary typed row is drift, not data.
        assert!(NOTICES.is_empty(&NoticesData {
            notices: vec![Notice {
                id: None,
                title: "  ".into(),
                date: None,
                category: None,
                body: None,
                attachment: None,
                source: None,
                expires_on: None,
            }],
            fetched_at_unix: 0,
        }));
        // Instalments are data: a schedule surviving while fee rows
        // vanished must not read empty (the guard would keep a stale
        // ledger over it / flag a real first fetch suspect).
        assert!(!FEES.is_empty(&FeeStatus {
            kind: FeeKind::Academic,
            rows: Vec::new(),
            installments: vec![FeeInstallment {
                label: None,
                due_date: Some("2027-01-15".into()),
                fine_paise: None,
                payable_paise: Some(500),
            }],
            fetched_at_unix: 0,
        }));
        // A blank row whose only content is a negative paise figure
        // (corrupt cache) is not a ledger, and a lone zero-payable
        // instalment with no label/date is not a schedule.
        assert!(FEES.is_empty(&FeeStatus {
            kind: FeeKind::Academic,
            rows: vec![FeeRow {
                year: " ".into(),
                semester: None,
                category: " ".into(),
                applied_paise: -500,
                paid_paise: 0,
                excess_paise: 0,
                outstanding_paise: 0,
                receipt_date: None,
                receipt_no: None,
                cancelled: None,
            }],
            installments: vec![FeeInstallment {
                label: None,
                due_date: None,
                fine_paise: None,
                payable_paise: Some(0),
            }],
            fetched_at_unix: 0,
        }));
    }

    #[test]
    fn registry_invariants_hold_for_every_page() {
        struct Check {
            names: Vec<&'static str>,
            cache_files: Vec<&'static str>,
        }
        impl Visit for Check {
            fn page<T: Serialize + DeserializeOwned + Send + 'static>(
                &mut self,
                spec: &'static PageSpec<T>,
            ) {
                assert!(!spec.name.is_empty());
                assert!(
                    spec.cache_file.ends_with(".json")
                        && !spec.cache_file.contains('/')
                        && !spec.cache_file.contains('\\'),
                    "{} cache file is one plain component",
                    spec.name
                );
                assert!(spec.freshness_ttl_secs > 0, "{} ttl", spec.name);
                assert!(spec.schema_version > 0, "{} schema", spec.name);
                let mut args = spec.args.to_vec();
                args.sort_unstable();
                args.dedup();
                assert_eq!(args.len(), spec.args.len(), "{} args unique", spec.name);
                assert!(spec.args.iter().all(|a| !a.trim().is_empty()));
                self.names.push(spec.name);
                self.cache_files.push(spec.cache_file);
            }
        }
        let mut check = Check {
            names: Vec::new(),
            cache_files: Vec::new(),
        };
        each(&mut check);
        let mut names = check.names.clone();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), check.names.len(), "page names unique");
        let mut files = check.cache_files.clone();
        files.sort_unstable();
        files.dedup();
        assert_eq!(
            files.len(),
            check.cache_files.len(),
            "cache files unique: two pages must never share one cache"
        );
    }
}
