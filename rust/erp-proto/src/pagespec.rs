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
    MarksDetailsData, MentorData, NoticesData, OdRecordsData, PlacementData, ResultData,
    RevaluationData, StudentDetailData, StudentProfile, TimetableData,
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
    fn norm(text: &str) -> String {
        text.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_lowercase()
    }
    let (section, label) = (norm(section), norm(label));
    EXCLUDED_MENU_LABELS
        .iter()
        .any(|(s, l)| norm(s) == section && norm(l) == label)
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

    /// Argument value by name, `""` when absent (builders validate).
    pub fn arg(&self, name: &str) -> &'a str {
        self.args
            .iter()
            .find(|(key, _)| *key == name)
            .map_or("", |(_, value)| *value)
    }

    /// Argument value, or a typed error before any sign-in/network use.
    pub fn require_arg(&self, name: &str) -> ErpResult<&'a str> {
        let value = self.arg(name);
        if value.trim().is_empty() {
            Err(ErpError::InvalidArgument(format!(
                "missing required argument: {name}"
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
                path.push('/');
                path.push_str(&escape_cache_segment(value.trim()));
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
    is_empty: |d| d.courses.is_empty(),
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
    is_empty: |d| d.entries.is_empty(),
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
    is_empty: |d| d.slots.is_empty(),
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
    is_empty: |d| d.courses.is_empty(),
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
    is_empty: |d| d.components.is_empty(),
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
    is_empty: |d| d.rows.is_empty(),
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
    is_empty: |d| d.courses.is_empty() && d.sgpa.is_none(),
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
    is_empty: |d| d.rows.is_empty(),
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
    build_request: |_| recon_pending(hostel_fees::PAGE),
    parse: hostel_fees::parse_hostel_fees,
    is_empty: |d| d.rows.is_empty(),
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
    is_empty: |d| d.notices.is_empty(),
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
    is_empty: |d| d.exams.is_empty(),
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
    is_empty: |d| d.rows.is_empty(),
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
    is_empty: |d| d.rows.is_empty() && !d.download_available,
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
    is_empty: |d| d.name.trim().is_empty(),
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
    is_empty: |d| d.sections.is_empty(),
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
    is_empty: |d| d.courses.is_empty(),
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
    is_empty: |d| d.records.is_empty(),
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
    is_empty: |d| d.drives.is_empty(),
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
    is_empty: |d| d.holidays.is_empty(),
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
    is_empty: |d| d.sections.is_empty(),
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
    is_empty: |d| d.rows.is_empty(),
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
    is_empty: |d| d.history.is_empty(),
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
    is_empty: |d| d.rows.is_empty(),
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
    is_empty: |d| d.rows.is_empty(),
};
