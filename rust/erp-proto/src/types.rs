//! Typed page data: what each parser returns and what the cache stores as
//! JSON. Every page payload carries `fetched_at_unix` so the UI can show
//! freshness and background sync can diff old vs new for the change inbox.
//!
//! Shapes below follow the recon-verified MasterSoft ERP structure
//! (21 Dec 2026, read-only recon; see `docs/ERP-DATA-LAYER.md` for the
//! verified-vs-unverified table). Where recon saw a tab/grid exist but not
//! its columns (Mentor-Mentee, Disciplinary, Feedback, Grievance history,
//! Revaluation Details, Marks Details, Personal/Address/Qualification),
//! rows are generic [`RecordRow`]/[`DetailSection`] label-value lists —
//! all data is carried, no column is invented. Result Details was empty
//! this session, so [`ResultData`]'s SGPA schema stays provisional.
//!
//! Conventions (same as `vtop-proto::types`):
//! - Money is integer paise, never float. Salary/package text stays a
//!   verbatim string (the ERP prints it as text, not a plain amount).
//! - Times of day are minutes since midnight (IST) when a slot label
//!   carries a parseable time range; the verbatim slot label is always
//!   kept alongside. Dates stay ISO strings (`YYYY-MM-DD`) when parseable,
//!   else raw ERP text.
//! - `Option` means "the ERP did not show it (yet)", never "zero".
//! - ERP-printed values (attendance %, fee balance) are kept next to
//!   computed ones and preferred for display.

use serde::{Deserialize, Serialize};

/// Attendance threshold the **app** applies. Recon-verified: the ERP shows
/// no threshold of its own, so 75% is an app rule, not an ERP fact. It is a
/// parameter to the planner maths, never baked into a parse.
pub const ATTENDANCE_THRESHOLD_PERCENT: f32 = 75.0;

/// One label/value pair from a tab or grid whose exact columns recon did
/// not verify. Carries the data verbatim instead of inventing fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LabelValue {
    pub label: String,
    pub value: String,
}

/// One generic record row (feedback / grievance / disciplinary /
/// revaluation / marks-details grids). `status` is lifted out when a field
/// is labelled `Status`; every field, status included, stays in `fields`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordRow {
    pub fields: Vec<LabelValue>,
    pub status: Option<String>,
}

impl RecordRow {
    pub fn new(fields: Vec<LabelValue>) -> Self {
        let status = fields
            .iter()
            .find(|f| f.label.trim().eq_ignore_ascii_case("status"))
            .map(|f| f.value.clone());
        Self { fields, status }
    }

    /// Field value by label (case-insensitive), when present.
    pub fn get(&self, label: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|f| f.label.trim().eq_ignore_ascii_case(label))
            .map(|f| f.value.as_str())
    }
}

/// One titled block of label/value fields (a Student Complete Detail tab,
/// the dashboard's Institute Details widget, the Mentor-Mentee tab, …).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetailSection {
    pub title: String,
    pub fields: Vec<LabelValue>,
}

impl DetailSection {
    pub fn get(&self, label: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|f| f.label.trim().eq_ignore_ascii_case(label))
            .map(|f| f.value.as_str())
    }
}

/// Course type as the ERP labels it. Recon-verified values on the
/// attendance table are `Theory` / `Lab`; anything else is kept verbatim.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CourseType {
    Theory,
    Lab,
    Other(String),
}

impl CourseType {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "theory" => CourseType::Theory,
            "lab" | "laboratory" | "practical" => CourseType::Lab,
            _ => CourseType::Other(raw.trim().to_string()),
        }
    }

    pub fn label(&self) -> &str {
        match self {
            CourseType::Theory => "Theory",
            CourseType::Lab => "Lab",
            CourseType::Other(label) => label,
        }
    }
}

// ---------------------------------------------------------------------------
// Attendance (Student Complete Detail → Attendance Details tab; dashboard
// per-subject widget). Recon-verified columns: Code (clickable), Name,
// Type (Theory/Lab), Total, Present, Absent, OD, %. Summary boxes:
// Total / Present / Absent / OD / %. Semester/session toggle on the tab.
// ---------------------------------------------------------------------------

/// One course's attendance line. There is no faculty column in the ERP
/// attendance table, so there is no faculty field here.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AttendanceCourse {
    /// ERP course code (the clickable cell that opens the date-wise popup).
    pub course_code: String,
    pub course_name: String,
    pub course_type: CourseType,
    pub classes_total: u32,
    pub classes_present: u32,
    pub classes_absent: u32,
    /// On-duty count, its own ERP column.
    pub classes_od: u32,
    /// Percentage as the ERP itself prints it. The UI prefers this over
    /// recomputing, so the app never disagrees with the portal on rounding
    /// or on whether OD counts toward the percentage (unverified).
    pub erp_percent: Option<f32>,
    /// Date-wise history from the course-code popup, when fetched (see the
    /// `attendance_history` page). Empty = popup not fetched yet; screens
    /// degrade to totals-only, never fabricate a calendar.
    #[serde(default)]
    pub history: Vec<AttendanceEntry>,
}

/// The summary boxes above the attendance table.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct AttendanceSummary {
    pub total: u32,
    pub present: u32,
    pub absent: u32,
    pub od: u32,
    pub percent: Option<f32>,
}

/// One date-wise popup row: Date, Slot+type, Status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttendanceEntry {
    /// ISO date `YYYY-MM-DD` when parseable, else raw ERP text.
    pub date: String,
    /// Slot label from the popup's Slot+type cell, verbatim.
    pub slot: Option<String>,
    /// Type part of the Slot+type cell (Theory/Lab/…), verbatim.
    pub session_type: Option<String>,
    pub status: AttendanceStatus,
    /// ERP's own status label, verbatim (`PRESENT` / `ABSENT` / `OD`).
    pub label: Option<String>,
}

/// Recon-verified popup statuses are exactly PRESENT / ABSENT / OD.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AttendanceStatus {
    Present,
    Absent,
    /// On duty — approved absence, its own column and status in the ERP.
    Od,
    Other,
}

impl AttendanceStatus {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_uppercase().as_str() {
            "P" | "PRESENT" => AttendanceStatus::Present,
            "A" | "ABSENT" => AttendanceStatus::Absent,
            "OD" | "ON DUTY" | "ON-DUTY" => AttendanceStatus::Od,
            _ => AttendanceStatus::Other,
        }
    }
}

/// Whether the ERP's printed attendance % counts OD as attended.
/// Unverified \[O\] (docs/ERP-MECHANICS.md §3): recon saw the OD column
/// and the % column but never measured the rule. Until it is measured,
/// display uses the ERP-printed % and the planner must not present a
/// verdict that contradicts it (RED-TEAM-2 P0-6: display 95% vs
/// planner 70%, or worse, skip-into-detention).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OdRule {
    /// % = present / total; OD is neither present nor absent.
    PresentOnly,
    /// % = (present + OD) / total; approved OD counts as attended.
    OdCountsAsPresent,
    /// Rule not yet measured for this cohort. Planner verdicts are
    /// withheld (`None`); only ERP-printed values may be shown.
    Unknown,
}

/// How an ERP-printed % relates to the two candidate OD rules.
/// Computed from the printed counts, so a capture can measure the rule
/// from data instead of guessing it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PercentConsistency {
    /// ERP printed no % (or no classes held): nothing to check.
    NoErpPercent,
    /// Both rules produce the printed % (typically OD = 0): the rule
    /// cannot be told apart from this line.
    Ambiguous,
    /// Exactly one rule produces the printed %: evidence for that rule.
    /// Never [`OdRule::Unknown`].
    ConsistentWith(OdRule),
    /// Neither rule produces the printed %: counts and % disagree.
    /// Surface as a data/drift warning; trust neither computed figure.
    Inconsistent {
        erp_percent: f32,
        present_only_percent: f32,
        od_counts_percent: f32,
    },
}

/// Tolerance (percentage points) when matching a printed % against a
/// computed one: covers 2-decimal printing and integer rounding.
pub const PERCENT_MATCH_TOLERANCE: f32 = 0.6;

fn percent_consistency(
    erp_percent: Option<f32>,
    present: u32,
    od: u32,
    total: u32,
) -> PercentConsistency {
    let (Some(erp), true) = (erp_percent, total > 0) else {
        return PercentConsistency::NoErpPercent;
    };
    let present_only = present as f32 * 100.0 / total as f32;
    let od_counts = present.saturating_add(od) as f32 * 100.0 / total as f32;
    let matches_present = (erp - present_only).abs() <= PERCENT_MATCH_TOLERANCE;
    let matches_od = (erp - od_counts).abs() <= PERCENT_MATCH_TOLERANCE;
    match (matches_present, matches_od) {
        (true, true) => PercentConsistency::Ambiguous,
        (true, false) => PercentConsistency::ConsistentWith(OdRule::PresentOnly),
        (false, true) => PercentConsistency::ConsistentWith(OdRule::OdCountsAsPresent),
        (false, false) => PercentConsistency::Inconsistent {
            erp_percent: erp,
            present_only_percent: present_only,
            od_counts_percent: od_counts,
        },
    }
}

impl AttendanceSummary {
    /// See [`PercentConsistency`]: which OD rule the summary boxes'
    /// printed % is consistent with.
    pub fn percent_consistency(&self) -> PercentConsistency {
        percent_consistency(self.percent, self.present, self.od, self.total)
    }
}

impl AttendanceCourse {
    /// Classes counting as attended under `rule`; `None` when the rule
    /// is unknown, so no planner figure can be derived from a guess.
    pub fn effective_present(&self, rule: OdRule) -> Option<u32> {
        match rule {
            OdRule::PresentOnly => Some(self.classes_present),
            OdRule::OdCountsAsPresent => Some(self.classes_present.saturating_add(self.classes_od)),
            OdRule::Unknown => None,
        }
    }

    /// Present/total as a percentage, `None` before any class is held.
    /// Whether the ERP's own % counts OD as present is unverified, so this
    /// stays the conservative present-only figure and display prefers
    /// `erp_percent`.
    pub fn computed_percent(&self) -> Option<f32> {
        self.computed_percent_with_rule(OdRule::PresentOnly)
    }

    /// Percentage under an explicit OD rule; `None` for
    /// [`OdRule::Unknown`] or before any class is held. When
    /// [`Self::percent_consistency`] reports `ConsistentWith(rule)`,
    /// this agrees with the ERP-printed % within
    /// [`PERCENT_MATCH_TOLERANCE`] — display and planner cannot
    /// contradict each other under the measured rule.
    pub fn computed_percent_with_rule(&self, rule: OdRule) -> Option<f32> {
        if self.classes_total == 0 {
            return None;
        }
        let effective = self.effective_present(rule)?;
        Some(effective as f32 * 100.0 / self.classes_total as f32)
    }

    /// Which OD rule this course's ERP-printed % is consistent with.
    pub fn percent_consistency(&self) -> PercentConsistency {
        percent_consistency(
            self.erp_percent,
            self.classes_present,
            self.classes_od,
            self.classes_total,
        )
    }

    /// True when present + absent + OD equals total. The columns are
    /// recon-verified; the identity is inferred \[I\], so a mismatch is
    /// a consistency warning (OD may be double-counted in another
    /// column), never a parse error.
    pub fn counts_add_up(&self) -> bool {
        self.classes_present
            .saturating_add(self.classes_absent)
            .saturating_add(self.classes_od)
            == self.classes_total
    }

    /// The percentage to display: ERP-printed first, computed as fallback.
    pub fn percent(&self) -> Option<f32> {
        // An ERP-printed percent outside 0..=100 (or NaN/inf from a corrupt
        // cache) is not displayable; fall back to the computed value.
        self.erp_percent
            .filter(|p| p.is_finite() && (0.0..=100.0).contains(p))
            .or_else(|| self.computed_percent())
    }

    /// Classes that can still be skipped while staying at or above
    /// `threshold_percent` (app rule, [`ATTENDANCE_THRESHOLD_PERCENT`]),
    /// assuming no further classes are added to `classes_total` beyond the
    /// ones skipped. Negative headroom clamps to 0; pair with
    /// [`Self::classes_needed`].
    ///
    /// Present-only, hence a conservative lower bound: if the ERP
    /// counts OD as attended the true headroom is larger, never
    /// smaller, so this figure alone cannot skip a student into
    /// detention. Prefer [`Self::skippable_with_rule`] once the rule
    /// is measured; withhold the verdict entirely while it is unknown.
    pub fn skippable(&self, threshold_percent: f32) -> u32 {
        self.skippable_with_rule(threshold_percent, OdRule::PresentOnly)
            .unwrap_or(0)
    }

    /// [`Self::skippable`] under an explicit OD rule; `None` when the
    /// rule is [`OdRule::Unknown`] (no verdict from a guessed rule).
    pub fn skippable_with_rule(&self, threshold_percent: f32, rule: OdRule) -> Option<u32> {
        let effective = self.effective_present(rule)?;
        // effective / (total + skip) >= t  =>  skip <= effective/t - total
        if !threshold_percent.is_finite() || !(0.0..=100.0).contains(&threshold_percent) {
            return None;
        }
        let t = threshold_percent / 100.0;
        if t <= 0.0 {
            return Some(0);
        }
        let headroom = effective as f32 / t - self.classes_total as f32;
        if headroom <= 0.0 {
            Some(0)
        } else {
            Some(headroom.floor() as u32)
        }
    }

    /// Consecutive classes that must be attended to reach
    /// `threshold_percent`; 0 when already at/above it. Present-only,
    /// hence a conservative upper bound (see [`Self::skippable`]).
    pub fn classes_needed(&self, threshold_percent: f32) -> u32 {
        // `u32::MAX` when the threshold is unreachable/invalid: never 0,
        // which would falsely read as "already safe".
        self.classes_needed_with_rule(threshold_percent, OdRule::PresentOnly)
            .unwrap_or(u32::MAX)
    }

    /// [`Self::classes_needed`] under an explicit OD rule; `None` when
    /// the rule is [`OdRule::Unknown`].
    pub fn classes_needed_with_rule(&self, threshold_percent: f32, rule: OdRule) -> Option<u32> {
        let effective = self.effective_present(rule)?;
        if !threshold_percent.is_finite() || !(0.0..=100.0).contains(&threshold_percent) {
            return None;
        }
        let t = threshold_percent / 100.0;
        if t <= 0.0 {
            return Some(0);
        }
        if t >= 1.0 {
            // 100% is reachable only when already perfect; attending more
            // classes can never erase a past absence.
            return (effective >= self.classes_total).then_some(0);
        }
        // (effective + n) / (total + n) >= t
        //   =>  n >= (t*total - effective)/(1-t)
        let need = (t * self.classes_total as f32 - effective as f32) / (1.0 - t);
        if need <= 0.0 {
            Some(0)
        } else {
            Some(need.ceil() as u32)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AttendanceData {
    /// Semester label as the ERP names it (toggle-selected).
    pub semester: Option<String>,
    /// Session label as the ERP names it (toggle-selected).
    pub session: Option<String>,
    pub summary: AttendanceSummary,
    pub courses: Vec<AttendanceCourse>,
    pub fetched_at_unix: u64,
}

impl AttendanceData {
    /// True when the summary boxes equal the sum of the course rows
    /// (total/present/absent/OD). Inferred identity \[I\]: a mismatch is
    /// a consistency warning — partial table, double-counted OD, or
    /// drift — never a reason to blank the screen.
    pub fn summary_matches_courses(&self) -> bool {
        let (mut total, mut present, mut absent, mut od) = (0u32, 0u32, 0u32, 0u32);
        for course in &self.courses {
            total = total.saturating_add(course.classes_total);
            present = present.saturating_add(course.classes_present);
            absent = absent.saturating_add(course.classes_absent);
            od = od.saturating_add(course.classes_od);
        }
        self.summary.total == total
            && self.summary.present == present
            && self.summary.absent == absent
            && self.summary.od == od
    }
}

/// The date-wise popup for one course code (`attendance_history` page).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AttendanceHistoryData {
    pub course_code: String,
    pub course_name: Option<String>,
    pub entries: Vec<AttendanceEntry>,
    pub fetched_at_unix: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Weekday {
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
    Sun,
}

impl Weekday {
    /// Parses `Mon`/`Monday`/`MON` style labels; `None` for anything else.
    pub fn parse(raw: &str) -> Option<Self> {
        // Exact known labels only: a prefix match would read drifted text
        // like "MonXYZ" or "Sundayy" as a weekday.
        match raw.trim().to_ascii_lowercase().as_str() {
            "mon" | "monday" => Some(Weekday::Mon),
            "tue" | "tues" | "tuesday" => Some(Weekday::Tue),
            "wed" | "wednesday" => Some(Weekday::Wed),
            "thu" | "thur" | "thurs" | "thursday" => Some(Weekday::Thu),
            "fri" | "friday" => Some(Weekday::Fri),
            "sat" | "saturday" => Some(Weekday::Sat),
            "sun" | "sunday" => Some(Weekday::Sun),
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------
// Timetable (dashboard Class Time Table Mon–Sat grid + Today's Time Table).
// Recon-verified: slot + course code only. NO faculty, NO room in the ERP.
// ---------------------------------------------------------------------------

/// One recurring weekly class slot: weekday + slot + course code.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimetableSlot {
    pub weekday: Weekday,
    /// Slot label verbatim as the ERP prints it (a time range or a slot
    /// name); `start_min`/`end_min` are derived only when it parses.
    pub slot_label: String,
    /// Minutes since midnight IST, when the slot label is a time range.
    pub start_min: Option<u16>,
    pub end_min: Option<u16>,
    pub course_code: String,
    /// The ERP timetable shows the code only; a name can only come from a
    /// join with Course Registered, so parsers leave this `None`.
    pub course_name: Option<String>,
    /// Always `None` from the ERP (recon-verified absent). Kept as an
    /// explicit `Option` so screens render "not in ERP" instead of the
    /// field silently not existing; never filled by guessing.
    pub faculty: Option<String>,
    /// Always `None` from the ERP (recon-verified absent); see `faculty`.
    pub room: Option<String>,
}

/// One row of the dashboard Today's Time Table widget (Slot, CCode).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TodayTimetableEntry {
    pub slot_label: String,
    pub course_code: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimetableData {
    pub semester: Option<String>,
    pub session: Option<String>,
    /// Class Time Table grid, Mon–Sat.
    pub slots: Vec<TimetableSlot>,
    pub fetched_at_unix: u64,
}

// ---------------------------------------------------------------------------
// Internal Marks (Student Complete Detail → Internal Marks tab): a course
// table whose row opens a component-wise popup (Assessment Type, Obtained,
// Max). No IA/MSE/ESE scheme or maxima are assumed — the popup's printed
// Max is the only maximum.
// ---------------------------------------------------------------------------

/// One component row of the Internal Marks popup.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InternalMarkComponent {
    /// Assessment Type verbatim as the ERP labels it.
    pub assessment_type: String,
    /// `None` = not yet declared/entered. Never conflated with 0.
    pub obtained: Option<f32>,
    /// Max as printed in the popup; `None` only if the ERP omits it.
    pub max: Option<f32>,
}

/// One course line of the Internal Marks table, with its popup components
/// when fetched (see the `internal_marks_detail` page).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InternalMarksCourse {
    pub course_code: String,
    pub course_name: Option<String>,
    #[serde(default)]
    pub components: Vec<InternalMarkComponent>,
}

impl InternalMarksCourse {
    /// Sum of posted components' obtained marks; `None` when nothing is
    /// posted yet (never a fake 0 total).
    pub fn obtained_total(&self) -> Option<f32> {
        let mut total = 0.0;
        let mut any = false;
        for component in &self.components {
            if let Some(obtained) = component.obtained {
                total += obtained;
                any = true;
            }
        }
        if any { Some(total) } else { None }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InternalMarksData {
    pub semester: Option<String>,
    pub session: Option<String>,
    pub courses: Vec<InternalMarksCourse>,
    pub fetched_at_unix: u64,
}

/// The component-wise popup for one course (`internal_marks_detail` page).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InternalMarksDetailData {
    pub course_code: String,
    pub course_name: Option<String>,
    pub components: Vec<InternalMarkComponent>,
    pub fetched_at_unix: u64,
}

/// Marks Details tab. Empty in the recon session and its schema is
/// **unverified**, so rows are generic; an empty list is a legitimate
/// current state, not a parse failure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MarksDetailsData {
    pub semester: Option<String>,
    pub session: Option<String>,
    pub rows: Vec<RecordRow>,
    pub fetched_at_unix: u64,
}

// ---------------------------------------------------------------------------
// Result Details tab. Empty in the recon session — SGPA/grade schema is
// UNVERIFIED. Fields below are provisional and must be corrected against
// the first non-empty result before any screen trusts them.
// ---------------------------------------------------------------------------

/// One course line on a semester result (provisional schema, unverified).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResultCourse {
    pub course_code: String,
    pub course_name: Option<String>,
    pub credits: Option<f32>,
    pub grade: Option<String>,
    pub grade_points: Option<f32>,
    pub total_marks: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResultData {
    pub semester: Option<String>,
    pub session: Option<String>,
    pub courses: Vec<ResultCourse>,
    /// Provisional: whether the ERP prints SGPA at all is unverified.
    pub sgpa: Option<f32>,
    pub cgpa: Option<f32>,
    pub fetched_at_unix: u64,
}

// ---------------------------------------------------------------------------
// Fees, read-only display only (Fees Details tab). Kunal's decision: no
// payment in the app, like Vitap Mate — the ERP's payment menu items are
// known-but-excluded and never navigated (see
// `pagespec::EXCLUDED_MENU_LABELS`), so there is no gateway, hand-off or
// pay action anywhere in these types. Recon-verified row columns: Year,
// Semester, Category, Total, Paid, Balance, Concession, Refund, Total
// Due. Instalments are read-only schedule info (due date, fine, amount
// due), populated only when a read-only source page shows them.
// ---------------------------------------------------------------------------

/// Which fee ledger a [`FeeStatus`] came from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FeeKind {
    #[default]
    Academic,
    Hostel,
}

/// One Fees Details row, columns exactly as recon-verified. Amounts paise.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeeRow {
    /// Year column, verbatim (e.g. an academic-year label).
    pub year: String,
    pub semester: Option<String>,
    /// Category column, verbatim (the fee category/head as ERP names it).
    pub category: String,
    pub total_paise: i64,
    pub paid_paise: i64,
    /// Balance as the ERP prints it (preferred over total − paid).
    pub balance_paise: i64,
    pub concession_paise: i64,
    pub refund_paise: i64,
    pub total_due_paise: i64,
}

/// One instalment line: read-only schedule info (due date / balance),
/// never a pay action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeeInstallment {
    /// Instalment label verbatim, when the ERP names it.
    pub label: Option<String>,
    /// ISO date `YYYY-MM-DD` when parseable, else raw ERP text.
    pub due_date: Option<String>,
    /// Fine/late fee as printed, when shown.
    pub fine_paise: Option<i64>,
    /// Amount due for this instalment as printed (may include the fine).
    pub payable_paise: Option<i64>,
}

/// Fee status for one ledger (academic or hostel), read-only display.
/// Amounts integer paise. By Kunal's decision there is no payment in the
/// app (like Vitap Mate): no gateway field, no hand-off, no pay action.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FeeStatus {
    pub kind: FeeKind,
    pub rows: Vec<FeeRow>,
    pub installments: Vec<FeeInstallment>,
    pub fetched_at_unix: u64,
}

/// True for a real `YYYY-MM-DD` calendar date (leap years included).
fn is_valid_iso_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() != 10
        || bytes.get(4) != Some(&b'-')
        || bytes.get(7) != Some(&b'-')
        || !bytes
            .iter()
            .enumerate()
            .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit())
    {
        return false;
    }
    let digits = |range: std::ops::Range<usize>| -> Option<u32> { text.get(range)?.parse().ok() };
    let (Some(year), Some(month), Some(day)) = (digits(0..4), digits(5..7), digits(8..10)) else {
        return false;
    };
    if !(1..=12).contains(&month) || day == 0 {
        return false;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    day <= days
}

impl FeeStatus {
    /// Sum of the ERP-printed row balances (saturating: corrupt cache
    /// values must not overflow-panic or wrap).
    pub fn balance_paise(&self) -> i64 {
        self.rows
            .iter()
            .fold(0i64, |acc, r| acc.saturating_add(r.balance_paise))
    }

    /// Sum of the ERP-printed Total Due column.
    pub fn total_due_paise(&self) -> i64 {
        self.rows
            .iter()
            .fold(0i64, |acc, r| acc.saturating_add(r.total_due_paise))
    }

    pub fn is_cleared(&self) -> bool {
        !self.rows.is_empty() && self.balance_paise() <= 0 && self.total_due_paise() <= 0
    }

    /// Earliest instalment due date still shown, for Due/Overdue state
    /// (may be in the past: that is the overdue case). Only real ISO
    /// calendar dates count; raw-text or impossible dates (`2026-99-99`)
    /// are skipped rather than guessed at.
    pub fn next_due_date(&self) -> Option<&str> {
        self.installments
            .iter()
            .filter_map(|i| i.due_date.as_deref())
            .filter(|d| is_valid_iso_date(d))
            .min()
    }
}

// ---------------------------------------------------------------------------
// Notices (dashboard Notice/News widget, with View Attachment; Announcement
// and Notifications widgets reuse the same shape).
// ---------------------------------------------------------------------------

/// A notice attachment behind the ERP's "View Attachment" affordance. The
/// file itself is a host download through the session, never parsed here;
/// `url` is the session-discovered target when the parser can see one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoticeAttachment {
    /// Link label verbatim (`View Attachment` in the ERP).
    pub label: Option<String>,
    pub url: Option<String>,
}

/// One Notice/News, Announcement or Notifications entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    /// Stable id when the ERP provides one (change-inbox dedupe); otherwise
    /// `None` and the host hashes title+date.
    pub id: Option<String>,
    pub title: String,
    /// ISO date `YYYY-MM-DD` when parseable, else raw ERP text.
    pub date: Option<String>,
    pub category: Option<String>,
    pub body: Option<String>,
    pub attachment: Option<NoticeAttachment>,
    /// Issuing source/department as printed, when present.
    pub source: Option<String>,
    /// Expiry date when the ERP prints one; `None` = never auto-hide.
    pub expires_on: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoticesData {
    pub notices: Vec<Notice>,
    pub fetched_at_unix: u64,
}

// ---------------------------------------------------------------------------
// Exam Time Table (dashboard widget). Recon-verified columns: Date, Slot,
// CCode, Course, Semester, Regular/Backlog. No venue/seat here — seat
// numbers live on the Admit Card page.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ExamRegistrationKind {
    Regular,
    Backlog,
    Other(String),
}

impl ExamRegistrationKind {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "regular" => ExamRegistrationKind::Regular,
            "backlog" => ExamRegistrationKind::Backlog,
            _ => ExamRegistrationKind::Other(raw.trim().to_string()),
        }
    }
}

/// One exam sitting from the Exam Time Table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExamSlot {
    /// ISO date `YYYY-MM-DD` when parseable, else raw ERP text.
    pub date: String,
    /// Slot label verbatim; start/end derived only when it is a time range.
    pub slot_label: String,
    pub start_min: Option<u16>,
    pub end_min: Option<u16>,
    pub course_code: String,
    /// Course column, verbatim.
    pub course_name: Option<String>,
    pub semester: Option<String>,
    pub registration_kind: ExamRegistrationKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExamScheduleData {
    pub semester: Option<String>,
    pub exams: Vec<ExamSlot>,
    pub fetched_at_unix: u64,
}

/// One row of the Examination → EXAM REGISTRATION grid. Recon-verified:
/// rows carry a status such as `REGISTERED`. Other columns are carried in
/// `extra` until a populated grid verifies them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExamRegistrationRow {
    pub course_code: Option<String>,
    pub course_name: Option<String>,
    pub semester: Option<String>,
    /// Status verbatim (`REGISTERED`, …).
    pub status: Option<String>,
    #[serde(default)]
    pub extra: Vec<LabelValue>,
}

impl ExamRegistrationRow {
    pub fn is_registered(&self) -> bool {
        self.status
            .as_deref()
            .is_some_and(|s| s.trim().eq_ignore_ascii_case("registered"))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExamRegistrationData {
    pub semester: Option<String>,
    pub session: Option<String>,
    pub rows: Vec<ExamRegistrationRow>,
    pub fetched_at_unix: u64,
}

/// One row of the Examination → Admit Card table. Recon-verified: the
/// table has a Seat No column (empty in the recon session — no card issued
/// yet, which is a legitimate empty state). Remaining columns ride in
/// `extra` until an issued card verifies them. The card document itself
/// stays a host download through the session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdmitCardRow {
    pub course_code: Option<String>,
    pub course_name: Option<String>,
    pub exam_name: Option<String>,
    pub seat_no: Option<String>,
    #[serde(default)]
    pub extra: Vec<LabelValue>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AdmitCardData {
    pub rows: Vec<AdmitCardRow>,
    /// True when the ERP offers a card for download.
    pub download_available: bool,
    pub fetched_at_unix: u64,
}

// ---------------------------------------------------------------------------
// Profile / student detail (Academic → Student Information; Student
// Complete Detail tabs Student Info / Personal / Address / Qualification).
// ---------------------------------------------------------------------------

/// The signed-in student's profile summary (Student Information). Column
/// set beyond identity is unverified, so anything else the ERP shows rides
/// in `extra` verbatim.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudentProfile {
    pub name: String,
    /// PRN / enrolment number as printed.
    pub prn: Option<String>,
    pub programme: Option<String>,
    pub branch: Option<String>,
    pub semester: Option<String>,
    pub division: Option<String>,
    pub batch: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    #[serde(default)]
    pub extra: Vec<LabelValue>,
    pub fetched_at_unix: u64,
}

/// Student Complete Detail identity tabs (Student Info, Personal, Address,
/// Qualification) as generic sections — all data, no invented columns.
/// Privacy-sensitive: cache stays on-device, never logged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudentDetailData {
    pub sections: Vec<DetailSection>,
    pub fetched_at_unix: u64,
}

// ---------------------------------------------------------------------------
// Course Registered tab. Recon-verified columns: Code, Name, Credits,
// Audit/Honor/Backlog flags, Type, Session, Semester, plus a Registration
// Slip affordance.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RegisteredCourse {
    pub course_code: String,
    pub course_name: String,
    pub credits: Option<f32>,
    pub is_audit: bool,
    pub is_honor: bool,
    pub is_backlog: bool,
    pub course_type: Option<CourseType>,
    pub session: Option<String>,
    pub semester: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CourseRegisteredData {
    pub session: Option<String>,
    pub semester: Option<String>,
    pub courses: Vec<RegisteredCourse>,
    /// True when the ERP offers the Registration Slip download.
    pub registration_slip_available: bool,
    pub fetched_at_unix: u64,
}

// ---------------------------------------------------------------------------
// OD (Academic → OD Apply): an application form plus a record table with
// status. This type is the read side (records); submitting the form is a
// write action outside the read registry.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OdRecord {
    pub id: Option<String>,
    /// ISO date `YYYY-MM-DD` when parseable, else raw ERP text.
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub reason: Option<String>,
    /// Status verbatim as the record table prints it.
    pub status: Option<String>,
    /// Any further columns verbatim until a populated table verifies them.
    #[serde(default)]
    pub extra: Vec<LabelValue>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OdRecordsData {
    pub records: Vec<OdRecord>,
    pub fetched_at_unix: u64,
}

// ---------------------------------------------------------------------------
// Placement Scheduled (dashboard widget). Recon-verified columns: Company,
// Date, Salary, Eligibility, Degree&Branch.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlacementDrive {
    pub company: String,
    /// ISO date `YYYY-MM-DD` when parseable, else raw ERP text.
    pub date: Option<String>,
    /// Salary/package verbatim as printed (text, e.g. a range or LPA
    /// figure — never coerced to paise).
    pub salary: Option<String>,
    pub eligibility: Option<String>,
    /// Degree&Branch column, verbatim.
    pub degree_branch: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlacementData {
    pub drives: Vec<PlacementDrive>,
    pub fetched_at_unix: u64,
}

/// One Holiday List entry (dashboard widget).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Holiday {
    pub title: String,
    /// ISO date `YYYY-MM-DD` when parseable, else raw ERP text.
    pub date: String,
    /// Weekday label as printed, when present.
    pub day: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HolidaysData {
    pub holidays: Vec<Holiday>,
    pub fetched_at_unix: u64,
}

/// Assignments widget: recon verified a **count** on the dashboard only.
/// The detail behind it (subjects, due dates, submission state) is
/// unverified, so no detail fields exist yet — count only, honestly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssignmentsData {
    pub count: Option<u32>,
    pub fetched_at_unix: u64,
}

/// Mentor-Mentee tab: exists (recon-verified), columns unverified, so
/// generic sections. `mentor_name` is lifted only when a field is plainly
/// labelled as the mentor's name; screens must tolerate `None`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MentorData {
    pub mentor_name: Option<String>,
    pub sections: Vec<DetailSection>,
    pub fetched_at_unix: u64,
}

/// Student Feedback Form table (read side; submitting feedback is a write
/// action). Columns unverified, so generic rows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedbackData {
    pub rows: Vec<RecordRow>,
    pub fetched_at_unix: u64,
}

/// Grievance Redressal history (read side; filing a grievance is a write
/// action). Columns unverified beyond the form+history existing, so
/// generic rows with status lifted out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrievanceData {
    pub history: Vec<RecordRow>,
    pub fetched_at_unix: u64,
}

/// Disciplinary tab: exists (recon-verified), columns unverified, generic
/// rows. Empty is a legitimate (and happy) state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisciplinaryData {
    pub rows: Vec<RecordRow>,
    pub fetched_at_unix: u64,
}

/// Revaluation Details tab (the Revaluation Form menu item is the write
/// side). Columns unverified, generic rows with status lifted out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevaluationData {
    pub rows: Vec<RecordRow>,
    pub fetched_at_unix: u64,
}

// ---------------------------------------------------------------------------
// Dashboard: every widget recon saw, in one payload. Dedicated pages carry
// the deeper grain (popups, tabs); the dashboard is the one-fetch summary
// the home screen renders cache-first.
// ---------------------------------------------------------------------------

/// One row of the dashboard Attendance-per-subject widget (Subject,
/// Lectures present/total, %).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DashboardAttendanceRow {
    /// Subject as printed (name and/or code, verbatim).
    pub subject: String,
    pub lectures_present: u32,
    pub lectures_total: u32,
    pub percent: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DashboardData {
    /// Institute Details widget, generic label/value.
    pub institute: Vec<LabelValue>,
    /// Attendance overall % widget, as printed.
    pub attendance_overall_percent: Option<f32>,
    /// Assignments count widget (detail unverified).
    pub assignments_count: Option<u32>,
    pub announcements: Vec<Notice>,
    pub notifications: Vec<Notice>,
    /// Today's Time Table widget (Slot, CCode).
    pub today_timetable: Vec<TodayTimetableEntry>,
    /// Class Time Table widget (Mon–Sat grid, slot + code only).
    pub class_timetable: Vec<TimetableSlot>,
    /// Attendance per subject widget.
    pub attendance_by_subject: Vec<DashboardAttendanceRow>,
    /// Exam Time Table widget.
    pub exam_timetable: Vec<ExamSlot>,
    /// Placement Scheduled widget.
    pub placement: Vec<PlacementDrive>,
    /// Holiday List widget.
    pub holidays: Vec<Holiday>,
    /// Notice/News widget (entries may carry View Attachment).
    pub notices: Vec<Notice>,
    pub fetched_at_unix: u64,
}

impl DashboardData {
    /// True when no widget carried anything — the layout-drift guard.
    pub fn is_empty(&self) -> bool {
        self.institute.is_empty()
            && self.attendance_overall_percent.is_none()
            && self.assignments_count.is_none()
            && self.announcements.is_empty()
            && self.notifications.is_empty()
            && self.today_timetable.is_empty()
            && self.class_timetable.is_empty()
            && self.attendance_by_subject.is_empty()
            && self.exam_timetable.is_empty()
            && self.placement.is_empty()
            && self.holidays.is_empty()
            && self.notices.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn course(total: u32, present: u32) -> AttendanceCourse {
        AttendanceCourse {
            course_code: "MOCK101".into(),
            course_name: "Mock Course".into(),
            course_type: CourseType::Theory,
            classes_total: total,
            classes_present: present,
            classes_absent: total - present,
            classes_od: 0,
            erp_percent: None,
            history: Vec::new(),
        }
    }

    #[test]
    fn percent_and_planner_math() {
        let c = course(40, 34); // 85%
        assert_eq!(c.computed_percent(), Some(85.0));
        assert_eq!(c.skippable(ATTENDANCE_THRESHOLD_PERCENT), 5); // 34/45=75.5%
        assert_eq!(c.classes_needed(ATTENDANCE_THRESHOLD_PERCENT), 0);

        let low = course(40, 28); // 70%
        assert_eq!(low.skippable(ATTENDANCE_THRESHOLD_PERCENT), 0);
        assert_eq!(low.classes_needed(ATTENDANCE_THRESHOLD_PERCENT), 8); // 36/48=75%

        assert_eq!(course(0, 0).computed_percent(), None);
    }

    fn course_with_od(
        total: u32,
        present: u32,
        od: u32,
        erp_percent: Option<f32>,
    ) -> AttendanceCourse {
        AttendanceCourse {
            classes_absent: total - present - od,
            classes_od: od,
            erp_percent,
            ..course(total, present)
        }
    }

    #[test]
    fn od_rule_changes_percent_and_planner_together() {
        // 34 present + 1 OD of 40: present-only 85.0%, OD-counts 87.5%.
        let c = course_with_od(40, 34, 1, Some(85.0));
        assert_eq!(c.computed_percent(), Some(85.0));
        assert_eq!(
            c.computed_percent_with_rule(OdRule::OdCountsAsPresent),
            Some(87.5)
        );
        assert_eq!(c.computed_percent_with_rule(OdRule::Unknown), None);
        // Planner follows the same rule as the percentage: OD-counts
        // headroom is larger, present-only is the safe lower bound.
        assert_eq!(c.skippable(ATTENDANCE_THRESHOLD_PERCENT), 5);
        assert_eq!(
            c.skippable_with_rule(ATTENDANCE_THRESHOLD_PERCENT, OdRule::OdCountsAsPresent),
            Some(6) // 35/46 = 76.1%, 35/47 = 74.5%
        );
        assert_eq!(
            c.skippable_with_rule(ATTENDANCE_THRESHOLD_PERCENT, OdRule::Unknown),
            None,
            "unknown rule: no planner verdict"
        );
        assert_eq!(
            c.classes_needed_with_rule(ATTENDANCE_THRESHOLD_PERCENT, OdRule::Unknown),
            None
        );
    }

    #[test]
    fn percent_consistency_measures_the_od_rule() {
        // Printed % matches present-only exactly, OD-counts is 2.5 away.
        let present_only = course_with_od(40, 34, 1, Some(85.0));
        assert_eq!(
            present_only.percent_consistency(),
            PercentConsistency::ConsistentWith(OdRule::PresentOnly)
        );
        // Printed % matches OD-counts: evidence the ERP counts OD.
        let od_counts = course_with_od(40, 34, 1, Some(87.5));
        assert_eq!(
            od_counts.percent_consistency(),
            PercentConsistency::ConsistentWith(OdRule::OdCountsAsPresent)
        );
        // OD = 0: both rules agree, rule cannot be told apart.
        let no_od = course_with_od(38, 27, 0, Some(71.05));
        assert_eq!(no_od.percent_consistency(), PercentConsistency::Ambiguous);
        // No printed %: nothing to check.
        let unprinted = course_with_od(12, 12, 0, None);
        assert_eq!(
            unprinted.percent_consistency(),
            PercentConsistency::NoErpPercent
        );
        // Neither rule: counts and % disagree — warn, trust neither.
        let broken = course_with_od(40, 34, 1, Some(95.0));
        assert!(matches!(
            broken.percent_consistency(),
            PercentConsistency::Inconsistent { .. }
        ));
        // Integer-rounded printed % still matches within tolerance.
        let rounded = course_with_od(38, 27, 0, Some(71.0));
        assert_eq!(rounded.percent_consistency(), PercentConsistency::Ambiguous);
    }

    #[test]
    fn planner_agrees_with_display_under_measured_rule() {
        // Under the rule the printed % is consistent with, the planner
        // verdict must be brute-force correct against that same %:
        // skipping `skippable` keeps >= threshold, one more breaks it.
        for (erp_percent, rule) in [
            (85.0, OdRule::PresentOnly),
            (87.5, OdRule::OdCountsAsPresent),
        ] {
            let c = course_with_od(40, 34, 1, Some(erp_percent));
            assert_eq!(
                c.percent_consistency(),
                PercentConsistency::ConsistentWith(rule)
            );
            let displayed = c.percent().expect("printed percent");
            let computed = c
                .computed_percent_with_rule(rule)
                .expect("known rule computes");
            assert!(
                (displayed - computed).abs() <= PERCENT_MATCH_TOLERANCE,
                "display {displayed} vs planner basis {computed}"
            );
            let effective = c.effective_present(rule).expect("known rule");
            let skip = c
                .skippable_with_rule(ATTENDANCE_THRESHOLD_PERCENT, rule)
                .expect("known rule");
            let after = |extra: u32| effective as f32 * 100.0 / (c.classes_total + extra) as f32;
            assert!(after(skip) >= ATTENDANCE_THRESHOLD_PERCENT);
            assert!(after(skip + 1) < ATTENDANCE_THRESHOLD_PERCENT);
        }
    }

    #[test]
    fn counts_and_summary_consistency() {
        let mut data = AttendanceData {
            semester: Some("Sem 5".into()),
            session: Some("2026-27".into()),
            summary: AttendanceSummary {
                total: 90,
                present: 73,
                absent: 16,
                od: 1,
                percent: Some(81.11),
            },
            courses: vec![
                course_with_od(40, 34, 1, Some(85.0)),
                course_with_od(38, 27, 0, Some(71.05)),
                course_with_od(12, 12, 0, None),
            ],
            fetched_at_unix: 0,
        };
        assert!(data.courses.iter().all(|c| c.counts_add_up()));
        assert!(data.summary_matches_courses());
        // Summary % 73/90 present-only; OD-counts would be 74/90=82.2.
        assert_eq!(
            data.summary.percent_consistency(),
            PercentConsistency::ConsistentWith(OdRule::PresentOnly)
        );
        data.courses[0].classes_od = 2;
        assert!(!data.courses[0].counts_add_up());
        assert!(!data.summary_matches_courses());
    }

    #[test]
    fn status_and_type_parsing_is_exact() {
        assert_eq!(
            AttendanceStatus::parse("PRESENT"),
            AttendanceStatus::Present
        );
        assert_eq!(AttendanceStatus::parse("ABSENT"), AttendanceStatus::Absent);
        assert_eq!(AttendanceStatus::parse("OD"), AttendanceStatus::Od);
        assert_eq!(AttendanceStatus::parse("Leave"), AttendanceStatus::Other);
        assert_eq!(CourseType::parse("Theory"), CourseType::Theory);
        assert_eq!(CourseType::parse("Lab"), CourseType::Lab);
        assert_eq!(
            CourseType::parse("Tutorial"),
            CourseType::Other("Tutorial".to_string())
        );
        assert_eq!(
            ExamRegistrationKind::parse("Backlog"),
            ExamRegistrationKind::Backlog
        );
    }

    #[test]
    fn record_row_lifts_status() {
        let row = RecordRow::new(vec![
            LabelValue {
                label: "Subject".into(),
                value: "Mock".into(),
            },
            LabelValue {
                label: "Status".into(),
                value: "Pending".into(),
            },
        ]);
        assert_eq!(row.status.as_deref(), Some("Pending"));
        assert_eq!(row.get("subject"), Some("Mock"));
    }
}
