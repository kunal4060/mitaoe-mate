//! Every signed-in read page, once: its name and arguments (as the app
//! sends them to the fetch engine), where it lives in the ERP
//! ([`NavSpec`]), the app's cache file, how fresh the cache may be, how to
//! build its request, how to parse the response, and how to tell an empty
//! result. Same registry contract as `vtop-proto::spec`: a new read page
//! is one [`PageSpec`] here, listed in [`each`], plus its parser. Names
//! and cache files are stable once shipped (old caches and the change
//! inbox key off them); never rename one.
//!
//! ## Navigation: menu label → session-encrypted path discovery
//!
//! Recon-verified (21 Dec 2026): MasterSoft ERP URLs carry
//! **session-encrypted path segments**, so there is no fixed URL per page
//! to hard-code — a path captured in one session is meaningless in the
//! next. Navigation therefore works like Vitap Mate's page specs, by
//! *label*, never by guessed URL:
//!
//! 1. After login, the session layer reads the ERP menu and builds a
//!    label → href map for that session only, matching the exact visible
//!    labels in [`MENU_SECTIONS`] (e.g. `Academic` → `OD Apply`).
//! 2. A page's [`NavSpec`] says which menu label (and then which Student
//!    Complete Detail tab, dashboard widget, or row popup) leads to it.
//!    The session layer resolves that label to this session's encrypted
//!    href and passes it to the builder as [`Query::discovered_href`].
//! 3. Discovered hrefs are session-scoped secrets-in-effect: never cached
//!    to disk, never logged, never shared across sessions. On
//!    `SessionExpired` the map is rebuilt after re-login.
//! 4. Popup pages (`attendance_history`, `internal_marks_detail`) are one
//!    click deeper: the parent table's course-code row carries the popup
//!    target, resolved the same way, keyed by the `course_code` argument.
//!
//! **Request builders are still stubs.** Structure and labels are
//! recon-verified, but request mechanics (form fields, popup endpoints,
//! semester/session toggle posts) are not captured yet, so each builder
//! validates its arguments and then returns
//! [`ErpError::ReconPending`] — even with a discovered href, no request
//! may be sent until its mechanics are verified against a captured
//! session. When they are, builders return the real [`Request`] built on
//! `discovered_href`; the signature does not change.
//!
//! Write actions (OD Apply submit, Course/Backlog/Re-Medial Registration,
//! Revaluation Form, Feedback submit, Grievance filing) are deliberately
//! **not** read pages here. Their read sides (records, grids, history,
//! balances) are; submitting anything is a separate, explicitly
//! user-confirmed action spec, never a background sync step. Payment is
//! excluded entirely, not deferred: by Kunal's decision there is no
//! payment in the app (like Vitap Mate) — fees are read-only display,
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

/// The ERP menu items the app may navigate to: section → item labels,
/// verbatim, as recon saw them. This is the discovery vocabulary for
/// label → encrypted-href mapping. Payment items are deliberately absent
/// (Kunal's decision: no payment in the app, like Vitap Mate); they live
/// in [`EXCLUDED_MENU_LABELS`] for drift detection only. There is no
/// library, mess or transport section in this ERP.
pub const MENU_SECTIONS: &[(&str, &[&str])] = &[
    (
        "Academic",
        &[
            "Student Complete Detail",
            "Student Information",
            "Course Registration",
            "Student Feedback Form",
            "OD Apply",
        ],
    ),
    (
        "Examination",
        &[
            "Revaluation Form",
            "Backlog Registration",
            "Re-Medial Registration",
            "EXAM REGISTRATION",
            "Admit Card",
        ],
    ),
    ("Administration", &["Grievance Redressal"]),
];

/// Menu items recon saw that the app must **never** navigate to:
/// `(section, label)`, verbatim. Kept known so menu drift detection can
/// recognise them as expected-and-excluded rather than new/unknown, and
/// so the session layer can refuse them explicitly. Kunal's decision:
/// no payment in the app (like Vitap Mate); fees are read-only display
/// only, with no gateway or hand-off.
pub const EXCLUDED_MENU_LABELS: &[(&str, &str)] = &[
    ("Academic", "Online Payment"),
    ("Academic", "Online Payment Hostel"),
];

/// True when `(section, label)` is a known-but-excluded menu item (see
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
    // Fail closed on payment variants, not just the two exact
    // recon labels: "Online Payments", "Hostel Online Payment",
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
    ];
    // A standalone (or camel-case) "pay"/"payments" word is the same
    // action with words added — "Proceed to Pay", "Pay Hostel",
    // "PayHostel", "Pay Dues" — mirroring Kotlin's isBlockedVtopTitle,
    // which this list had drifted from. "Payroll"/"Payable" are
    // information, not an action, and stay navigable. Word boundaries
    // also fall at acronym-to-word transitions ("PAYHostel" is
    // PAY/Hostel, "HOSTELPay" is HOSTEL/Pay — a lowercase-to-uppercase
    // split alone reads both as one unknown word) and at
    // letter/digit transitions ("Pay123", "123Pay"). The scan is
    // allocation-free: a hostile menu label must not force a String
    // per word out of the exclusion check.
    let standalone_pay = {
        let bytes = label.as_bytes();
        let is_pay_word = |start: usize, end: usize| {
            label
                .get(start..end)
                .is_some_and(|w| w.eq_ignore_ascii_case("pay") || w.eq_ignore_ascii_case("payments"))
        };
        let mut found = false;
        let mut word_start: Option<usize> = None;
        for (index, &byte) in bytes.iter().enumerate() {
            if !byte.is_ascii_alphanumeric() {
                if let Some(start) = word_start.take() {
                    found |= is_pay_word(start, index);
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
                found |= is_pay_word(start, index);
                word_start = Some(index);
            }
        }
        if let Some(start) = word_start {
            found |= is_pay_word(start, bytes.len());
        }
        found
    };
    let label = norm(label);
    !label.is_empty()
        && (label == "pay"
            || standalone_pay
            || PAYMENT_NEEDLES.iter().any(|needle| label.contains(needle))
            || EXCLUDED_MENU_LABELS
                .iter()
                .any(|(_, excluded)| norm(excluded) == label))
}

/// Student Complete Detail tabs exactly as recon saw them, verbatim.
pub const STUDENT_COMPLETE_DETAIL_TABS: &[&str] = &[
    "Student Info",
    "Personal",
    "Address",
    "Qualification",
    "Fees Details",
    "Course Registered",
    "Attendance Details",
    "Disciplinary",
    "Result Details",
    "Revaluation Details",
    "Marks Details",
    "Internal Marks",
    "Mentor-Mentee",
];

/// Where a page lives in the ERP, by visible label. Exactly one route is
/// primary: a menu item, a Student Complete Detail tab (reached via the
/// `Student Complete Detail` menu item), a dashboard widget, or a row
/// popup on a parent page. Labels are verbatim ERP text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NavSpec {
    /// Menu section (`Academic` / `Examination` / `Administration`).
    pub menu_section: Option<&'static str>,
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
    const fn menu(section: &'static str, label: &'static str) -> Self {
        Self {
            menu_section: Some(section),
            menu_label: Some(label),
            tab_label: None,
            dashboard_widget: None,
            popup_of: None,
        }
    }

    const fn tab(label: &'static str) -> Self {
        Self {
            menu_section: Some("Academic"),
            menu_label: Some("Student Complete Detail"),
            tab_label: Some(label),
            dashboard_widget: None,
            popup_of: None,
        }
    }

    const fn dashboard(widget: &'static str) -> Self {
        Self {
            menu_section: None,
            menu_label: None,
            tab_label: None,
            dashboard_widget: Some(widget),
            popup_of: None,
        }
    }

    /// No route: the spec is disabled/out-of-scope and must never be
    /// navigated (e.g. its only source is an excluded payment page).
    const fn disabled() -> Self {
        Self {
            menu_section: None,
            menu_label: None,
            tab_label: None,
            dashboard_widget: None,
            popup_of: None,
        }
    }

    const fn popup(parent: &'static str) -> Self {
        Self {
            menu_section: None,
            menu_label: None,
            tab_label: None,
            dashboard_widget: None,
            popup_of: Some(parent),
        }
    }
}

/// A page's arguments as they travel: the [`TermKey`] (session +
/// semester; `None` only for global pages), [`PageSpec::args`] by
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
    /// by the next term). False for global pages cached once.
    pub term_scoped: bool,
    /// Whether a first-fetch empty parse is a legitimate state or a
    /// suspect one (see [`crate::cache_guard`]). Either way, an empty
    /// parse never overwrites a non-empty cache.
    pub empty_policy: EmptyPolicy,
    /// Validates arguments, then builds the request for the authenticated
    /// session on `Query::discovered_href`. Stub until request mechanics
    /// are captured: returns [`ErpError::ReconPending`].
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
    /// - term-scoped: `pages/<session>/<semester>/<cache_file>`
    /// - global: `pages/<cache_file>`
    /// - with declared args (popups): each arg value becomes a path
    ///   segment before the file, e.g.
    ///   `pages/2026-27/Sem%205/attendance_history/MOCK301.json` — one
    ///   file per course, so popups never overwrite each other.
    ///
    /// Loud, never guessed: a term-scoped page without a term, or a
    /// missing declared arg, is [`ErpError::InvalidArgument`] before
    /// any file is touched. Extra undeclared args are ignored (they
    /// cannot widen the path).
    pub fn cache_path(&self, query: &Query) -> ErpResult<String> {
        let mut path = if self.term_scoped {
            let term = query.term.ok_or_else(|| {
                ErpError::InvalidArgument(format!(
                    "page {} is term-scoped but the query has no term",
                    self.name
                ))
            })?;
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
    visit.page(&MARKS_DETAILS);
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
    visit.page(&DISCIPLINARY);
    visit.page(&REVALUATION_DETAILS);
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
    build_request: |q| {
        q.require_arg("course_code")?;
        recon_pending(attendance_history::PAGE)
    },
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
    nav: NavSpec::dashboard("Class Time Table"),
    cache_file: "timetable.json",
    freshness_ttl_secs: DAY,
    schema_version: SCHEMA_VERSION,
    term_scoped: true,
    empty_policy: EmptyPolicy::ExpectedNonEmpty,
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
    nav: NavSpec::tab("Internal Marks"),
    cache_file: "internal_marks.json",
    freshness_ttl_secs: 6 * HOUR,
    schema_version: SCHEMA_VERSION,
    term_scoped: true,
    empty_policy: EmptyPolicy::ExpectedNonEmpty,
    build_request: |_| recon_pending(internal_marks::PAGE),
    parse: internal_marks::parse_internal_marks,
    is_empty: |d| {
        d.courses.iter().all(|c| {
            blank(&c.course_code)
                && opt_blank(c.course_name.as_ref())
                && c.components
                    .iter()
                    .all(|m| {
                        blank(&m.assessment_type)
                            && number_blank(m.obtained)
                            && number_blank(m.max)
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
    build_request: |q| {
        q.require_arg("course_code")?;
        recon_pending(internal_marks_detail::PAGE)
    },
    parse: internal_marks_detail::parse_internal_marks_detail,
    is_empty: |d| {
        d.components
            .iter()
            .all(|m| {
                blank(&m.assessment_type) && number_blank(m.obtained) && number_blank(m.max)
            })
    },
};

pub const MARKS_DETAILS: PageSpec<MarksDetailsData> = PageSpec {
    name: marks_details::PAGE,
    args: &[],
    nav: NavSpec::tab("Marks Details"),
    cache_file: "marks_details.json",
    freshness_ttl_secs: DAY,
    schema_version: SCHEMA_VERSION,
    term_scoped: true,
    empty_policy: EmptyPolicy::LegitimatelyEmpty,
    build_request: |_| recon_pending(marks_details::PAGE),
    parse: marks_details::parse_marks_details,
    is_empty: |d| d.rows.iter().all(|r| r.is_empty()),
};

pub const RESULTS: PageSpec<ResultData> = PageSpec {
    name: results::PAGE,
    args: &[],
    nav: NavSpec::tab("Result Details"),
    cache_file: "results.json",
    freshness_ttl_secs: DAY,
    schema_version: SCHEMA_VERSION,
    term_scoped: true,
    empty_policy: EmptyPolicy::LegitimatelyEmpty,
    build_request: |_| recon_pending(results::PAGE),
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
    },
};

pub const FEES: PageSpec<FeeStatus> = PageSpec {
    name: fees::PAGE,
    args: &[],
    // Fees Details tab carries the read-only ledger. Instalments are
    // read-only due-date/balance info only when a read-only source shows
    // them; payment pages are excluded and never navigated (Kunal's
    // decision: no payment in the app, like Vitap Mate).
    nav: NavSpec::tab("Fees Details"),
    cache_file: "fees.json",
    freshness_ttl_secs: DAY,
    schema_version: SCHEMA_VERSION,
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
                && r.total_paise == 0
                && r.paid_paise == 0
                && r.balance_paise == 0
                && r.concession_paise == 0
                && r.refund_paise == 0
                && r.total_due_paise == 0
        }) && d.installments.iter().all(|i| {
            opt_blank(i.label.as_ref())
                && opt_blank(i.due_date.as_ref())
                && i.fine_paise.is_none()
                && i.payable_paise.is_none()
        })
    },
};

/// Disabled / out-of-scope. The hostel ledger's only recon-verified
/// source was the excluded payment menu item, and Kunal's decision is
/// no payment in the app (like Vitap Mate): hostel fees stay a read-only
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
    schema_version: SCHEMA_VERSION,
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
                && r.total_paise == 0
                && r.paid_paise == 0
                && r.balance_paise == 0
                && r.concession_paise == 0
                && r.refund_paise == 0
                && r.total_due_paise == 0
        }) && d.installments.iter().all(|i| {
            opt_blank(i.label.as_ref())
                && opt_blank(i.due_date.as_ref())
                && i.fine_paise.is_none()
                && i.payable_paise.is_none()
        })
    },
};

pub const NOTICES: PageSpec<NoticesData> = PageSpec {
    name: notices::PAGE,
    args: &[],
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
    nav: NavSpec::menu("Examination", "EXAM REGISTRATION"),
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
    nav: NavSpec::menu("Examination", "Admit Card"),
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
    nav: NavSpec::menu("Academic", "Student Information"),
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
    // Covers the Student Info / Personal / Address / Qualification tabs.
    nav: NavSpec::tab("Student Info"),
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
        })
    },
};

pub const OD_RECORDS: PageSpec<OdRecordsData> = PageSpec {
    name: od_records::PAGE,
    args: &[],
    nav: NavSpec::menu("Academic", "OD Apply"),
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
    nav: NavSpec::dashboard("Placement Scheduled"),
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
    nav: NavSpec::dashboard("Holiday List"),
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
    nav: NavSpec::menu("Academic", "Student Feedback Form"),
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
    nav: NavSpec::menu("Administration", "Grievance Redressal"),
    cache_file: "grievance_history.json",
    freshness_ttl_secs: DAY,
    schema_version: SCHEMA_VERSION,
    term_scoped: true,
    empty_policy: EmptyPolicy::LegitimatelyEmpty,
    build_request: |_| recon_pending(grievance_history::PAGE),
    parse: grievance_history::parse_grievance_history,
    is_empty: |d| d.history.iter().all(|r| r.is_empty()),
};

pub const DISCIPLINARY: PageSpec<DisciplinaryData> = PageSpec {
    name: disciplinary::PAGE,
    args: &[],
    nav: NavSpec::tab("Disciplinary"),
    cache_file: "disciplinary.json",
    freshness_ttl_secs: 7 * DAY,
    schema_version: SCHEMA_VERSION,
    term_scoped: true,
    empty_policy: EmptyPolicy::LegitimatelyEmpty,
    build_request: |_| recon_pending(disciplinary::PAGE),
    parse: disciplinary::parse_disciplinary,
    is_empty: |d| d.rows.iter().all(|r| r.is_empty()),
};

pub const REVALUATION_DETAILS: PageSpec<RevaluationData> = PageSpec {
    name: revaluation_details::PAGE,
    args: &[],
    nav: NavSpec::tab("Revaluation Details"),
    cache_file: "revaluation_details.json",
    freshness_ttl_secs: DAY,
    schema_version: SCHEMA_VERSION,
    term_scoped: true,
    empty_policy: EmptyPolicy::LegitimatelyEmpty,
    build_request: |_| recon_pending(revaluation_details::PAGE),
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
        FeeStatus, FeedbackData, InternalMarkComponent, InternalMarksDetailData, LabelValue,
        MentorData,
        Notice, NoticesData, RecordRow, RegisteredCourse, ResultCourse, ResultData,
        StudentDetailData,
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
        ] {
            assert!(is_excluded_menu_label("Academic", label), "{label}");
            assert!(is_excluded_menu_label("Renamed", label), "{label}");
        }
        for label in [
            "Student Complete Detail",
            "Fees Details",
            "Payroll",
            "Payable",
            "Payroll2026",
            "Payback",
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
                fetched_at_unix: 0,
            }));
        }
        assert!(!RESULTS.is_empty(&ResultData {
            semester: None,
            session: None,
            courses: Vec::new(),
            sgpa: Some(8.5),
            cgpa: None,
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
