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
//! all data is carried, no column is invented. Result Details' real
//! per-semester summary shape was verified 22 Dec 2026.
//!
//! Conventions (same as `page-proto::types`):
//! - Money is integer paise, never float. Salary/package text stays a
//!   verbatim string (the ERP prints it as text, not a plain amount).
//! - Times of day are minutes since midnight (IST) when a slot label
//!   carries a parseable time range; the verbatim slot label is always
//!   kept alongside. Dates stay ISO strings (`YYYY-MM-DD`) when parseable,
//!   else raw ERP text.
//! - `Option` means "the ERP did not show it (yet)", never "zero".
//! - ERP-printed values (attendance %, fee balance) are kept next to
//!   computed ones and preferred for display.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Attendance threshold the **app** applies. Recon-verified: the ERP shows
/// no threshold of its own, so 75% is an app rule, not an ERP fact. It is a
/// parameter to the planner maths, never baked into a parse.
pub const ATTENDANCE_THRESHOLD_PERCENT: f32 = 75.0;

/// One label/value pair from a tab or grid whose exact columns recon did
/// not verify. Carries the data verbatim instead of inventing fields.
/// `Debug` is manual and value-free: these pairs carry identity fields
/// (father's name, address, DOB) on the profile/detail tabs, and a
/// derived `Debug` would put them in any log or panic that formats one.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LabelValue {
    pub label: String,
    pub value: String,
}

/// One generic record row (feedback / grievance / disciplinary /
/// revaluation / marks-details grids). `status` is lifted out when a field
/// is labelled `Status`; every field, status included, stays in `fields`.
///
/// `status` is derived from `fields`, never trusted from the wire:
/// deserialisation recomputes it via [`RecordRow::new`], so a corrupt or
/// hand-edited cache cannot display e.g. `Approved` for a row whose own
/// fields say `Pending` (or carry conflicting statuses).
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct RecordRow {
    pub fields: Vec<LabelValue>,
    pub status: Option<String>,
}

impl<'de> Deserialize<'de> for RecordRow {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct Wire {
            fields: Vec<LabelValue>,
            // Read only so the stored shape stays accepted; the value
            // is discarded and recomputed from `fields` below.
            #[serde(default)]
            #[allow(
                dead_code,
                reason = "read only so the stored shape stays accepted; value discarded and recomputed from fields"
            )]
            status: Option<String>,
        }
        let wire = Wire::deserialize(deserializer)?;
        Ok(Self::new(wire.fields))
    }
}

/// Field value by label for generic rows/sections, never first-wins:
/// blank values are absent (a blank first duplicate must not shadow a
/// real later one), agreeing duplicates yield the value, and
/// conflicting non-blank duplicates are ambiguous — `None`, exactly
/// like a conflicting lifted `Status`, a conflicting page attribute
/// and a conflicting query argument elsewhere in this crate.
fn unique_field_value<'a>(fields: &'a [LabelValue], label: &str) -> Option<&'a str> {
    let label = label.trim();
    if label.is_empty() {
        return None;
    }
    let mut found: Option<&str> = None;
    for field in fields
        .iter()
        .filter(|f| f.label.trim().eq_ignore_ascii_case(label))
    {
        let value = field.value.trim();
        if value.is_empty() {
            continue;
        }
        match found {
            // Trimmed, like the lifted `Status`, a query argument and
            // a page attribute: agreeing duplicates that differ only
            // in padding must yield the same identity value whichever
            // copy came first, never a padded PRN/name.
            None => found = Some(value),
            Some(existing) if existing == value => {}
            Some(_) => return None,
        }
    }
    found
}

impl RecordRow {
    pub fn new(fields: Vec<LabelValue>) -> Self {
        // A blank status is no status, and conflicting duplicate
        // `Status` fields are ambiguous: lifting the first would
        // display e.g. "Pending" for a row that also says "Approved".
        // Withhold (`None`); every field stays in `fields` verbatim.
        let mut status: Option<String> = None;
        for field in &fields {
            if !field.label.trim().eq_ignore_ascii_case("status") {
                continue;
            }
            let value = field.value.trim();
            if value.is_empty() {
                continue;
            }
            match &status {
                None => status = Some(value.to_string()),
                Some(existing) if existing == value => {}
                Some(_) => {
                    status = None;
                    break;
                }
            }
        }
        Self { fields, status }
    }

    /// Field value by label (case-insensitive), when present and
    /// unambiguous (see `unique_field_value`). A blank lookup label
    /// matches nothing (it is a caller bug, not a field).
    pub fn get(&self, label: &str) -> Option<&str> {
        unique_field_value(&self.fields, label)
    }

    /// True when no field carries a non-blank value: a row of labels
    /// with blank values is drift, not data, and must not count as a
    /// non-empty parse for the cache guard.
    pub fn is_empty(&self) -> bool {
        self.fields.iter().all(|f| f.value.trim().is_empty())
    }
}

/// One titled block of label/value fields (a Student Complete Detail tab,
/// the dashboard's Institute Details widget, the Mentor-Mentee tab, …).
/// Manual `Debug`: title and field count only (see [`LabelValue`]).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetailSection {
    pub title: String,
    pub fields: Vec<LabelValue>,
}

impl DetailSection {
    /// Field value by label (case-insensitive), when present and
    /// unambiguous (see `unique_field_value`).
    pub fn get(&self, label: &str) -> Option<&str> {
        unique_field_value(&self.fields, label)
    }

    /// True when no field carries a non-blank value (see
    /// [`RecordRow::is_empty`]).
    pub fn is_empty(&self) -> bool {
        self.fields.iter().all(|f| f.value.trim().is_empty())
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
// Attendance — two real shapes (22 Dec 2026 checks, see
// docs/REAL-STRUCTURE-ANALYSIS-22DEC.md). Shape A (Student Complete
// Detail → Attendance Details tab): Course Code (link) / Course Name /
// Component / Course Type / Faculty Name / Total Classes / Present /
// Absent / % — no per-subject OD column (OD is summary-only there).
// Shape B (Student Attendance Details page): Course Code (link) /
// Course Name / Subject Type / Total Classes / Total Present /
// Total Absent / Total OD / Total Attendance(%) — no Component or
// Faculty Name column. Summary in both: Total Classes / Present /
// Absent / OD / percent (`%` in A, `Total Attendance (%)` in B).
// ---------------------------------------------------------------------------

/// One course's attendance line. Columns a shape does not print stay
/// `None` — never zero, never distributed from the summary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AttendanceCourse {
    /// ERP course code (the clickable cell that opens the date-wise popup).
    pub course_code: String,
    pub course_name: String,
    /// Shape A's `Course Type` / Shape B's `Subject Type`, verbatim
    /// (`Other` keeps any label that is not Theory/Lab).
    pub course_type: CourseType,
    /// Shape A's `Component` column, verbatim; `None` in Shape B.
    /// Its value vocabulary is unverified, so it is stored as printed
    /// rather than guessed into [`CourseType`].
    #[serde(default)]
    pub component: Option<String>,
    /// Shape A's `Faculty Name` column, verbatim; `None` in Shape B.
    #[serde(default)]
    pub faculty_name: Option<String>,
    pub classes_total: u32,
    pub classes_present: u32,
    pub classes_absent: u32,
    /// On-duty count: Shape B's `Total OD` column. `None` in Shape A,
    /// whose table prints no per-subject OD (summary OD is never
    /// distributed across subjects).
    #[serde(default)]
    pub classes_od: Option<u32>,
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
    /// Both rules produce the printed % (typically OD = 0), or the
    /// per-subject OD is unprinted (Shape A) so the OD-counts figure
    /// is unknown: the rule cannot be told apart from this line.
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
/// computed one: covers 2-decimal printing and any integer printing
/// (rounded, floored or ceiled — the mode is unverified, and a ceiled
/// present-only figure can sit nearer the OD-counts figure than its
/// own, which must read `Ambiguous`, never evidence for the wrong rule).
/// The match is strict (`<`): every one of those printings lands within
/// less than a point of the true figure (an exact integer prints as
/// itself), so a printed % a full point away — 75 over a true 74.0 —
/// is evidence for neither rule, not for the nearer one.
pub const PERCENT_MATCH_TOLERANCE: f32 = 1.0;

fn percent_consistency(
    erp_percent: Option<f32>,
    present: u32,
    od: Option<u32>,
    total: u32,
) -> PercentConsistency {
    // A non-finite or out-of-range printed percent (corrupt cache) is
    // no evidence for either rule, exactly as `percent()` treats it.
    let (Some(erp), true) = (
        erp_percent.filter(|p| p.is_finite() && (0.0..=100.0).contains(p)),
        total > 0,
    ) else {
        return PercentConsistency::NoErpPercent;
    };
    let present_only = (f64::from(present) * 100.0 / f64::from(total)) as f32;
    let Some(od) = od else {
        // Per-subject OD unprinted (Shape A): the OD-counts figure is
        // unknown, so the printed % is evidence for neither rule —
        // unless present alone already exceeds total, which no OD
        // value can repair. `od_counts_percent` then carries the
        // present-only lower bound.
        return if present > total {
            PercentConsistency::Inconsistent {
                erp_percent: erp,
                present_only_percent: present_only,
                od_counts_percent: present_only,
            }
        } else {
            PercentConsistency::Ambiguous
        };
    };
    // u64 sum, never saturating u32: present = u32::MAX, OD = 1,
    // total = u32::MAX must not saturate into attended == total.
    let attended = u64::from(present) + u64::from(od);
    let od_counts = (attended as f64 * 100.0 / f64::from(total)) as f32;
    if present > total || od > total || attended > u64::from(total) {
        // Counts that cannot all be true (drift/corrupt cache): even
        // a printed 100% within tolerance of 201/200 = 100.5% — or of
        // (98 + 3)/100 = 101% — is not evidence for either rule. The
        // OD-counts planner itself withholds on present + OD > total
        // (`effective_present`), so consistency must not claim that
        // rule from the same counts.
        return PercentConsistency::Inconsistent {
            erp_percent: erp,
            present_only_percent: present_only,
            od_counts_percent: od_counts,
        };
    }
    let matches_present = (erp - present_only).abs() < PERCENT_MATCH_TOLERANCE;
    let matches_od = (erp - od_counts).abs() < PERCENT_MATCH_TOLERANCE;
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

/// Threshold percent as basis points, rounded **up** to the next
/// 0.01%: quantising can only make the planner stricter (fewer
/// skippable, more needed), never laxer. `None` for a non-finite or
/// out-of-range threshold.
fn threshold_basis_points(threshold_percent: f32) -> Option<u32> {
    if !threshold_percent.is_finite() || !(0.0..=100.0).contains(&threshold_percent) {
        return None;
    }
    // f64 intermediate so 75.0 lands on exactly 7500, not 7501.
    Some((f64::from(threshold_percent) * 100.0).ceil() as u32)
}

impl AttendanceSummary {
    /// See [`PercentConsistency`]: which OD rule the summary boxes'
    /// printed % is consistent with.
    pub fn percent_consistency(&self) -> PercentConsistency {
        percent_consistency(self.percent, self.present, Some(self.od), self.total)
    }
}

impl AttendanceCourse {
    /// Classes counting as attended under `rule`; `None` when the rule
    /// is unknown, so no planner figure can be derived from a guess,
    /// and `None` when the counts are impossible under that rule
    /// (attended above total — drift/corrupt cache, or OD already
    /// inside the present column). Withholding the verdict is the
    /// safe direction: `skippable` reads 0 and `classes_needed`
    /// reads `u32::MAX`, never "skip freely, already safe" from a
    /// 50-of-40 line.
    pub fn effective_present(&self, rule: OdRule) -> Option<u32> {
        // Checked, never saturating: present = u32::MAX, OD = 1,
        // total = u32::MAX is attended above total, not a perfect
        // line the planner may skip from.
        let effective = match rule {
            OdRule::PresentOnly => Some(self.classes_present),
            // OD unprinted (Shape A): the OD-counts figure is unknown,
            // so the verdict withholds — never present + 0.
            OdRule::OdCountsAsPresent => self
                .classes_od
                .and_then(|od| self.classes_present.checked_add(od)),
            OdRule::Unknown => None,
        }?;
        (effective <= self.classes_total).then_some(effective)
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
        if effective > self.classes_total {
            // Counts that cannot both be true (drift/corrupt cache):
            // no honest percent exists, and >100% must never display.
            return None;
        }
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

    /// True when the printed counts add up to total: present + absent
    /// + OD in Shape B; present + absent alone in Shape A, where OD
    ///   is unprinted (a gap there may be the unprinted OD — still a
    ///   consistency warning, never a parse error). The identity is
    ///   inferred \[I\], so a mismatch is a warning (OD may be
    ///   double-counted in another column), never a parse error.
    pub fn counts_add_up(&self) -> bool {
        // Checked, never saturating: present=u32::MAX, absent=1,
        // total=u32::MAX must not saturate into a false "adds up".
        let printed = self.classes_present.checked_add(self.classes_absent);
        match self.classes_od {
            Some(od) => printed.and_then(|sum| sum.checked_add(od)) == Some(self.classes_total),
            None => printed == Some(self.classes_total),
        }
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
        let basis_points = threshold_basis_points(threshold_percent)?;
        if basis_points == 0 {
            // A 0% threshold can never be crossed by skipping: the
            // headroom is unbounded, not zero. `u32::MAX` is the
            // documented sentinel (pair with `classes_needed` == 0).
            return Some(u32::MAX);
        }
        // Exact integer maths, never f32: a float headroom that rounds
        // 2.9999999 up to 3.0 would tell a student they may skip one
        // class too many and land below the line.
        // effective/(total+skip) >= bp/10000
        //   => skip <= (effective*10000 - bp*total) / bp
        let numerator = i128::from(effective) * 10_000
            - i128::from(basis_points) * i128::from(self.classes_total);
        if numerator < 0 {
            return Some(0);
        }
        let skip = numerator / i128::from(basis_points);
        Some(u32::try_from(skip).unwrap_or(u32::MAX))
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
        let basis_points = threshold_basis_points(threshold_percent)?;
        if basis_points == 0 {
            return Some(0);
        }
        if basis_points >= 10_000 {
            // 100% is reachable only when already perfect; attending more
            // classes can never erase a past absence.
            return (effective >= self.classes_total).then_some(0);
        }
        // Exact integer maths (see `skippable_with_rule`):
        // (effective+n)/(total+n) >= bp/10000
        //   => n*(10000-bp) >= bp*total - effective*10000
        let numerator = i128::from(basis_points) * i128::from(self.classes_total)
            - i128::from(effective) * 10_000;
        if numerator <= 0 {
            return Some(0);
        }
        let denominator = i128::from(10_000 - basis_points);
        let need = (numerator + denominator - 1) / denominator;
        // Unreachable within u32 is `None`, never a saturated figure
        // that still leaves the student below the line.
        u32::try_from(need).ok()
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
    /// on every dimension the rows print (total/present/absent, plus
    /// OD when every row prints it — Shape A rows do not, and the
    /// summary OD is never distributed to check them). Inferred
    /// identity \[I\]: a mismatch is a consistency warning — partial
    /// table, double-counted OD, or drift — never a reason to blank
    /// the screen.
    pub fn summary_matches_courses(&self) -> bool {
        // u128 sums, never saturating u32: corrupt course counts
        // summing past u32::MAX must not saturate into a false match
        // with a summary box that also reads u32::MAX.
        let (mut total, mut present, mut absent, mut od) = (0u128, 0u128, 0u128, 0u128);
        let mut od_printed = true;
        for course in &self.courses {
            total += u128::from(course.classes_total);
            present += u128::from(course.classes_present);
            absent += u128::from(course.classes_absent);
            match course.classes_od {
                Some(value) => od += u128::from(value),
                None => od_printed = false,
            }
        }
        u128::from(self.summary.total) == total
            && u128::from(self.summary.present) == present
            && u128::from(self.summary.absent) == absent
            && (!od_printed || u128::from(self.summary.od) == od)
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
// Internal Marks (Student Complete Detail search → Internal Marks tab;
// real check 22 Dec 2026, docs/ERP-REAL-CHECK-2026-12-22.md): the tab
// prints obtained marks per course and NO maximum — max stays absent
// (`None`), never invented. A course row may also open a component-wise
// popup (Assessment Type, Obtained, Max). No IA/MSE/ESE scheme or
// maxima are assumed — a printed Max is the only maximum. Course codes
// are digits + `T`/`L` suffix (theory/lab): the suffix is part of the
// identity, so joins key on the full code (`2310218T` != `2310218L`),
// never on the digits alone.
// ---------------------------------------------------------------------------

/// One component row of the Internal Marks popup.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InternalMarkComponent {
    /// Assessment Type verbatim as the ERP labels it.
    pub assessment_type: String,
    /// `None` = not yet declared/entered. Never conflated with 0.
    pub obtained: Option<f32>,
    /// Max as printed in the popup; `None` when the ERP does not print
    /// one (the real Internal Marks tab prints no maximum at all).
    pub max: Option<f32>,
}

/// One course line of the Internal Marks table, with its popup components
/// when fetched (see the `internal_marks_detail` page).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InternalMarksCourse {
    /// Full ERP code including the `T`/`L` type suffix, verbatim.
    pub course_code: String,
    pub course_name: Option<String>,
    /// Obtained marks as printed on the Internal Marks tab itself
    /// (real check 22 Dec 2026: obtained only, no max column).
    /// `None` = not printed/posted, never 0.
    #[serde(default)]
    pub obtained: Option<f32>,
    #[serde(default)]
    pub components: Vec<InternalMarkComponent>,
}

impl InternalMarksCourse {
    /// Sum of posted components' obtained marks; with no posted
    /// component, the tab's own course-level obtained figure. The two
    /// are never added together (the popup breaks the same marks
    /// down). `None` when nothing is posted yet (never a fake 0).
    pub fn obtained_total(&self) -> Option<f32> {
        let mut total = 0.0;
        let mut any = false;
        for component in &self.components {
            if let Some(obtained) = component.obtained {
                // A NaN/inf/negative component (corrupt cache) poisons
                // the whole total: `None`, never a NaN sum to display.
                if !obtained.is_finite() || obtained < 0.0 {
                    return None;
                }
                total += obtained;
                any = true;
            }
        }
        if any {
            return total.is_finite().then_some(total);
        }
        match self.obtained {
            Some(obtained) if obtained.is_finite() && obtained >= 0.0 => Some(obtained),
            _ => None,
        }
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
// Result Details tab. Real shape verified 22 Dec 2026
// (docs/REAL-STRUCTURE-ANALYSIS-22DEC.md): after a Semester/Year radio
// (I | II) is selected, one summary row per semester under the exact
// headers [Show | Session | Section | Registered Courses | Failed
// Courses | Registered Credits | Earned Credits | SGPA | CGPA |
// Result Date]; the Show cell is empty (expand cell). There is no
// per-course grade table on this tab.
// ---------------------------------------------------------------------------

/// One semester summary row from Result Details, exactly as printed.
/// SGPA/CGPA are the ERP's printed figures, carried verbatim and
/// never recomputed from credits or each other; registered and
/// earned credits stay separate, as do the course counts. `Option`
/// is "not printed", never zero — a printed `0` failed count is
/// `Some(0)`. Session/section/result date are verbatim text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResultSummary {
    pub session: Option<String>,
    pub section: Option<String>,
    pub registered_courses: Option<u32>,
    pub failed_courses: Option<u32>,
    pub registered_credits: Option<f32>,
    pub earned_credits: Option<f32>,
    pub sgpa: Option<f32>,
    pub cgpa: Option<f32>,
    pub result_date: Option<String>,
}

/// One course line on a semester result. Legacy provisional shape:
/// the real tab prints no per-course rows, so the real parser leaves
/// `courses` empty; only the mock-fixture fallback fills these.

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
    /// Printed SGPA/CGPA of the (last) summary row, mirrored for
    /// existing consumers; per-semester figures live in `summaries`.
    pub sgpa: Option<f32>,
    pub cgpa: Option<f32>,
    /// Real Result Details rows, one per semester, in printed order.
    /// `serde(default)` so pre-22-Dec cache JSON still deserialises.
    #[serde(default)]
    pub summaries: Vec<ResultSummary>,
    pub fetched_at_unix: u64,
}

// ---------------------------------------------------------------------------
// Fees, read-only display only (Fees Details tab). Kunal's decision: no
// payment in the app, like MITAOE Mate — the ERP's payment menu items are
// known-but-excluded and never navigated (see
// `pagespec::EXCLUDED_MENU_LABELS`), so there is no gateway, hand-off or
// pay action anywhere in these types. Two real shapes (22 Dec 2026,
// docs/REAL-STRUCTURE-ANALYSIS-22DEC.md): (A) Student Complete Detail >
// Fees Details — Academic Year / Semester / Fees Type / Receipt Date /
// Receipt No / Actual Fees / Paid / Fees Outstanding / Excess Fees /
// Cancelled; (B) the earlier check — Applied / Paid / Excess /
// Outstanding Amount. Neither prints a Total/Paid/Balance summary.
// Instalments are read-only schedule info (due date, fine, amount
// due), populated only when a read-only source page shows them.
// ---------------------------------------------------------------------------

/// Which fee ledger a [`FeeStatus`] came from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FeeKind {
    #[default]
    Academic,
    Hostel,
}

/// One Fees Details row, amounts in paise. Shape A prints Actual
/// Fees / Paid / Fees Outstanding / Excess Fees (mapped onto
/// applied / paid / outstanding / excess below) beside Receipt
/// Date / Receipt No / Cancelled; shape B prints Applied / Paid /
/// Excess / Outstanding Amount and none of the receipt columns.
/// No Total/Balance/Concession/Refund/Total-Due column exists on
/// either real shape, so none exists here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeeRow {
    /// Year column, verbatim (e.g. an academic-year label).
    pub year: String,
    pub semester: Option<String>,
    /// Category column, verbatim (the fee category/head as ERP names it).
    pub category: String,
    /// Applied Amount as printed.
    pub applied_paise: i64,
    /// Paid Amount as printed.
    pub paid_paise: i64,
    /// Excess Amount as printed (overpayment sits here, so
    /// Outstanding is never a negative credit figure).
    pub excess_paise: i64,
    /// Outstanding Amount as printed (preferred over applied − paid).
    pub outstanding_paise: i64,
    /// Receipt Date as printed (shape A only), ISO `YYYY-MM-DD` when
    /// parseable, else raw ERP text; `None` on shape B / blank.
    #[serde(default)]
    pub receipt_date: Option<String>,
    /// Receipt No link *text* as printed (shape A only). The link
    /// href is session-scoped and is never stored.
    #[serde(default)]
    pub receipt_no: Option<String>,
    /// Cancelled flag verbatim as printed (shape A only, e.g. `NO`);
    /// never converted to a bool in storage. `None` on shape B / blank.
    #[serde(default)]
    pub cancelled: Option<String>,
}

impl FeeRow {
    /// True only for an exact `YES` Cancelled flag (case-insensitive).
    /// The parser rejects any other non-`NO` value as drift, so an
    /// unknown flag can never silently count — or silently vanish
    /// from — the money verdicts below.
    pub fn is_cancelled(&self) -> bool {
        self.cancelled
            .as_deref()
            .is_some_and(|flag| flag.trim().eq_ignore_ascii_case("yes"))
    }
}

/// One instalment line: read-only schedule info (due date / amount),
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
/// app (like MITAOE Mate): no gateway field, no hand-off, no pay action.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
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
    // Same 1970..=2100 bound the Kotlin fee-due reader uses: a year
    // outside it is a corrupt print, not a due date — `0001-01-15`
    // would otherwise sort as the earliest instalment and read as
    // long overdue, and `9999-01-15` as a real far-future due date.
    if !(1970..=2100).contains(&year) || !(1..=12).contains(&month) || day == 0 {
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

/// Exact paise sum, clamped to `i64` only at the end. A saturating
/// `i64` fold is order-dependent — `[MAX, MAX, -MAX]` folds to 0, not
/// MAX — so corrupt/extreme cache values could display a balance of
/// zero for a ledger that owes a fortune. `i128` cannot overflow for
/// any row count that fits in memory.
fn clamped_paise_sum(values: impl Iterator<Item = i64>) -> i64 {
    values
        .fold(0i128, |acc, value| acc + i128::from(value))
        .clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
}

impl FeeStatus {
    /// Sum of the ERP-printed Outstanding column over live
    /// (non-cancelled) rows — a cancelled receipt is void, so its
    /// printed outstanding must not read as money still owed.
    /// Exact, clamped to `i64`: corrupt cache values must not
    /// overflow-panic, wrap, or saturate away in fold order. The
    /// ERP prints no summary total; this derived sum is labelled as
    /// such wherever it is shown.
    pub fn outstanding_paise(&self) -> i64 {
        // Per row, never netted (as `is_cleared`): a negative
        // outstanding is corrupt (excess sits in its own column),
        // and summing it would mask another row's real debt.
        clamped_paise_sum(
            self.rows
                .iter()
                .filter(|r| !r.is_cancelled())
                .map(|r| r.outstanding_paise.max(0)),
        )
    }

    pub fn is_cleared(&self) -> bool {
        // Per row, never netted: one row's excess must not mask
        // another row's outstanding amount, and a positive
        // instalment payable — or a positive fine, even when the
        // payable is absent/zero — blocks "cleared" even if rows
        // net to 0. An instalment whose payable the ERP did not
        // print is unknown, never zero (module convention), so it
        // blocks "cleared" too: `next_due_date` already counts such
        // an instalment as due, and the two verdicts must not
        // contradict each other ("Cleared" beside a due date).
        // Cancelled rows are void: they neither block nor prove
        // "cleared" — a ledger of only cancelled rows is unknown.
        // An unknown Cancelled flag (neither YES nor NO/blank —
        // corrupt cache; the parser rejects it as drift) is not
        // proof of settlement either: it blocks "cleared" rather
        // than silently counting as a live, settled row.
        self.rows.iter().all(|r| {
            r.cancelled.as_deref().is_none_or(|flag| {
                let flag = flag.trim();
                flag.is_empty()
                    || flag.eq_ignore_ascii_case("yes")
                    || flag.eq_ignore_ascii_case("no")
            })
        }) && self.rows.iter().any(|r| !r.is_cancelled())
            && self
                .rows
                .iter()
                .filter(|r| !r.is_cancelled())
                // Exactly zero: a negative outstanding/payable/fine
                // is corrupt data, not proof of settlement.
                .all(|r| r.outstanding_paise == 0)
            && self.installments.iter().all(|i| {
                i.payable_paise.is_some_and(|p| p == 0) && i.fine_paise.is_none_or(|f| f == 0)
            })
    }

    /// Earliest instalment due date with an amount still due (or an
    /// amount the ERP did not print), for Due/Overdue state (may be
    /// in the past: that is the overdue case). A settled instalment
    /// (payable known zero and no non-zero fine) never counts: its
    /// past date would read as overdue on a cleared ledger. Only
    /// real ISO calendar dates count; raw-text or impossible dates
    /// (`2026-99-99`, year 0000) are skipped rather than guessed at.
    pub fn next_due_date(&self) -> Option<&str> {
        self.installments
            .iter()
            .filter(|i| {
                // Non-zero, not just positive: a negative payable/fine
                // is corrupt, and `is_cleared` blocks on it — the two
                // verdicts must not contradict each other.
                i.payable_paise.is_none_or(|p| p != 0) || i.fine_paise.is_some_and(|f| f != 0)
            })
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
/// `url` is retained only when it is a plain public https URL — a
/// session-discovered href (relative or absolute), a private/localhost/
/// IP-literal host, or any other non-public target is dropped by the
/// parser (`url: None`, label kept) and re-discovered through the live
/// session, never persisted in the cached payload.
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

/// Shape class of a profile-photo `<img src>`, never the src itself.
/// The real element is UNVERIFIED (no photo element was captured in the
/// 22 Dec 2026 structure analysis; see
/// `docs/REAL-STRUCTURE-ASSUMPTIONS.md` §26 photo checklist): a src may
/// be session-shaped, so — exactly like a notice attachment href — the
/// raw value is never cached, logged or recorded, and no URL is ever
/// constructed from a guessed pattern. The live session re-discovers
/// the src from the page it just fetched and fetches the bytes through
/// the origin pin; only the bytes reach app-private storage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhotoSrcShape {
    /// No `src` attribute, or a blank one.
    Missing,
    /// `data:` URI (bytes inline in the page; handling unconfirmed).
    DataUri,
    /// Relative or root-relative path: resolvable against the page URL
    /// under the origin pin.
    SameOriginPath,
    /// Absolute `http(s)://…` URL (host may or may not be the ERP's;
    /// the origin pin decides at fetch time, never here).
    AbsoluteUrl,
    /// `//host/…` protocol-relative URL.
    ProtocolRelative,
    /// Anything else (`javascript:`, `blob:`, …): never fetched.
    Other,
}

/// Pattern metadata for the one unambiguous profile-photo candidate on
/// a recognised profile page. Metadata only — no src, no
/// alt/title text (either could carry the student's name), no id/class
/// values. Present only when exactly one non-chrome `<img>` carries a
/// photo label signal; zero or several candidates leave the field
/// `None` and the app shows its initials placeholder rather than risk
/// displaying a logo or another element as the student's photo. Which
/// signal the real ERP prints is unconfirmed until the next real
/// structure analysis ticks the §26 photo checklist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhotoPattern {
    pub src_shape: PhotoSrcShape,
    /// The src carries a `?…` query (a session-token signal). The query
    /// itself is never stored.
    pub src_has_query: bool,
    pub alt_present: bool,
    pub title_present: bool,
    /// Printed `width`/`height` attributes when they parse as plain
    /// pixel counts; `None` when absent or CSS-shaped.
    pub width: Option<u32>,
    pub height: Option<u32>,
}

/// The signed-in student's profile summary (Student Information). Column
/// set beyond identity is unverified, so anything else the ERP shows rides
/// in `extra` verbatim. Manual `Debug`: presence and counts only, never
/// name/PRN/email/phone (see [`LabelValue`]).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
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
    /// Photo pattern metadata when one unambiguous candidate was found;
    /// never a URL (see [`PhotoPattern`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo_pattern: Option<PhotoPattern>,
    pub fetched_at_unix: u64,
}

/// Student Complete Detail identity tabs (Student Info, Personal, Address,
/// Qualification) as generic sections — all data, no invented columns.
/// Privacy-sensitive: cache stays on-device, never logged. Manual
/// `Debug` (section/field counts only) so formatting one cannot break
/// that rule by accident.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudentDetailData {
    pub sections: Vec<DetailSection>,
    pub fetched_at_unix: u64,
}

impl fmt::Debug for LabelValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LabelValue")
            .field("label", &self.label)
            .field("value", &"<redacted>")
            .finish()
    }
}

impl fmt::Debug for DetailSection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DetailSection")
            .field("title", &self.title)
            .field("fields", &self.fields.len())
            .finish()
    }
}

impl fmt::Debug for StudentProfile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StudentProfile")
            .field("name", &"<redacted>")
            .field("prn", &self.prn.is_some())
            .field("email", &self.email.is_some())
            .field("phone", &self.phone.is_some())
            .field("extra", &self.extra.len())
            .field("photo_pattern", &self.photo_pattern.is_some())
            .field("fetched_at_unix", &self.fetched_at_unix)
            .finish()
    }
}

// Manual `Debug` for payloads carrying identity/money/notice text:
// counts and presence only, never values a log could leak (the same
// rule as `LabelValue`/`StudentProfile` above). Derived `Debug` on
// these printed mentor names, receipt numbers and notice bodies.
impl fmt::Debug for RecordRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RecordRow")
            .field("fields", &self.fields.len())
            .field("status", &self.status.is_some())
            .finish()
    }
}

impl fmt::Debug for MentorData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MentorData")
            .field("mentor_name", &self.mentor_name.is_some())
            .field("sections", &self.sections.len())
            .field("fetched_at_unix", &self.fetched_at_unix)
            .finish()
    }
}

impl fmt::Debug for FeeStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FeeStatus")
            .field("kind", &self.kind)
            .field("rows", &self.rows.len())
            .field("installments", &self.installments.len())
            .field("fetched_at_unix", &self.fetched_at_unix)
            .finish()
    }
}

impl fmt::Debug for DashboardData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DashboardData")
            .field("institute", &self.institute.len())
            .field("announcements", &self.announcements.len())
            .field("notifications", &self.notifications.len())
            .field("today_timetable", &self.today_timetable.len())
            .field("class_timetable", &self.class_timetable.len())
            .field("attendance_by_subject", &self.attendance_by_subject.len())
            .field("exam_timetable", &self.exam_timetable.len())
            .field("placement", &self.placement.len())
            .field("holidays", &self.holidays.len())
            .field("notices", &self.notices.len())
            .field("fetched_at_unix", &self.fetched_at_unix)
            .finish()
    }
}

impl fmt::Debug for StudentDetailData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StudentDetailData")
            .field("sections", &self.sections.len())
            .field(
                "fields",
                &self.sections.iter().map(|s| s.fields.len()).sum::<usize>(),
            )
            .field("fetched_at_unix", &self.fetched_at_unix)
            .finish()
    }
}

// ---------------------------------------------------------------------------
// Course Registered tab. Real columns (22 Dec 2026): Course Code |
// Course Name | Course Credit | Semester | Section | Course Status |
// Course Type | Exam Type | Registration Type, plus a Registration
// Slip affordance. Audit/Honor/Backlog have no real column (mock
// fixture only) and stay `false` on the real path.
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
    /// `Section` column verbatim; `None` when not printed.
    /// `serde(default)` so pre-22-Dec cache JSON still deserialises.
    #[serde(default)]
    pub section: Option<String>,
    /// `Course Status` column verbatim (e.g. `Registered`).
    #[serde(default)]
    pub course_status: Option<String>,
    /// `Exam Type` column verbatim.
    #[serde(default)]
    pub exam_type: Option<String>,
    /// `Registration Type` column verbatim (e.g. `Regular`).
    #[serde(default)]
    pub registration_type: Option<String>,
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
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Clone, PartialEq, Serialize, Deserialize)]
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
        // Blank institute values and an invalid printed percent
        // (NaN / outside 0..=100, as `AttendanceCourse::percent`
        // treats it) are drift, not data: either alone must not
        // count as a non-empty parse for the cache guard. The same
        // holds for a widget vector of blank-primary rows (empty
        // grid rows in a drifted layout): length alone is not data.
        fn blank(text: &str) -> bool {
            text.trim().is_empty()
        }
        fn opt_blank(text: Option<&String>) -> bool {
            text.is_none_or(|text| blank(text))
        }
        fn notice_blank(notice: &Notice) -> bool {
            opt_blank(notice.id.as_ref())
                && blank(&notice.title)
                && opt_blank(notice.date.as_ref())
                && opt_blank(notice.category.as_ref())
                && opt_blank(notice.body.as_ref())
                && opt_blank(notice.source.as_ref())
                && opt_blank(notice.expires_on.as_ref())
                && notice.attachment.as_ref().is_none_or(|attachment| {
                    opt_blank(attachment.label.as_ref()) && opt_blank(attachment.url.as_ref())
                })
        }
        self.institute.iter().all(|f| blank(&f.value))
            && self
                .attendance_overall_percent
                .is_none_or(|p| !(p.is_finite() && (0.0..=100.0).contains(&p)))
            && self.assignments_count.is_none()
            && self.announcements.iter().all(notice_blank)
            && self.notifications.iter().all(notice_blank)
            && self
                .today_timetable
                .iter()
                .all(|e| blank(&e.slot_label) && blank(&e.course_code))
            && self
                .class_timetable
                .iter()
                .all(|s| blank(&s.slot_label) && blank(&s.course_code))
            && self.attendance_by_subject.iter().all(|r| {
                blank(&r.subject)
                    && r.lectures_present == 0
                    && r.lectures_total == 0
                    && r.percent
                        .is_none_or(|p| !(p.is_finite() && (0.0..=100.0).contains(&p)))
            })
            && self.exam_timetable.iter().all(|e| {
                blank(&e.date)
                    && blank(&e.slot_label)
                    && blank(&e.course_code)
                    && opt_blank(e.course_name.as_ref())
                    && opt_blank(e.semester.as_ref())
                    && match &e.registration_kind {
                        ExamRegistrationKind::Other(label) => blank(label),
                        _ => true,
                    }
            })
            && self.placement.iter().all(|r| {
                blank(&r.company)
                    && opt_blank(r.date.as_ref())
                    && opt_blank(r.salary.as_ref())
                    && opt_blank(r.eligibility.as_ref())
                    && opt_blank(r.degree_branch.as_ref())
            })
            && self
                .holidays
                .iter()
                .all(|h| blank(&h.title) && blank(&h.date) && opt_blank(h.day.as_ref()))
            && self.notices.iter().all(notice_blank)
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
            component: None,
            faculty_name: None,
            classes_od: Some(0),
            erp_percent: None,
            history: Vec::new(),
        }
    }

    #[test]
    fn profile_debug_redacts_identity_values() {
        let profile = StudentProfile {
            name: "Mock Student".into(),
            prn: Some("PRN-SECRET-1".into()),
            programme: None,
            branch: None,
            semester: None,
            division: None,
            batch: None,
            email: Some("mock@example.invalid".into()),
            phone: Some("9876543210".into()),
            extra: vec![LabelValue {
                label: "Father Name".into(),
                value: "Mock Father".into(),
            }],
            photo_pattern: None,
            fetched_at_unix: 7,
        };
        let detail = StudentDetailData {
            sections: vec![DetailSection {
                title: "Address".into(),
                fields: vec![LabelValue {
                    label: "Current Address".into(),
                    value: "1 Mock Street".into(),
                }],
            }],
            fetched_at_unix: 7,
        };
        for shown in [format!("{profile:?}"), format!("{detail:?}")] {
            for secret in [
                "Mock Student",
                "PRN-SECRET-1",
                "mock@example.invalid",
                "9876543210",
                "Mock Father",
                "1 Mock Street",
            ] {
                assert!(!shown.contains(secret), "{secret} in {shown}");
            }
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
        // Total 0 is safe, not a verdict: no percent, nothing to
        // skip, nothing needed yet.
        let none_held = course(0, 0);
        assert_eq!(none_held.percent(), None);
        assert_eq!(none_held.skippable(ATTENDANCE_THRESHOLD_PERCENT), 0);
        assert_eq!(none_held.classes_needed(ATTENDANCE_THRESHOLD_PERCENT), 0);
    }

    #[test]
    fn impossible_counts_withhold_the_planner_verdict() {
        // 50 present of 40 held (125%): no percent, and the planner
        // must not say "skip 26, already safe" from corrupt counts.
        let mut impossible = course(40, 40);
        impossible.classes_present = 50;
        impossible.classes_absent = 0;
        impossible.erp_percent = Some(100.0);
        assert_eq!(impossible.computed_percent(), None);
        assert_eq!(impossible.effective_present(OdRule::PresentOnly), None);
        assert_eq!(
            impossible.skippable_with_rule(ATTENDANCE_THRESHOLD_PERCENT, OdRule::PresentOnly),
            None
        );
        assert_eq!(impossible.skippable(ATTENDANCE_THRESHOLD_PERCENT), 0);
        assert_eq!(
            impossible.classes_needed(ATTENDANCE_THRESHOLD_PERCENT),
            u32::MAX
        );
        assert!(matches!(
            impossible.percent_consistency(),
            PercentConsistency::Inconsistent { .. }
        ));

        // Present within total but present + OD above it (OD already
        // inside the present column): present-only still computes,
        // the OD-counts rule withholds instead of reading 112.5%.
        let mut od_double = course(40, 40);
        od_double.classes_od = Some(5);
        od_double.classes_absent = 0;
        assert_eq!(od_double.computed_percent(), Some(100.0));
        assert_eq!(
            od_double.computed_percent_with_rule(OdRule::OdCountsAsPresent),
            None
        );
        assert_eq!(
            od_double.skippable_with_rule(ATTENDANCE_THRESHOLD_PERCENT, OdRule::OdCountsAsPresent),
            None
        );
        // 201/200 = 100.5% is within tolerance of a printed 100%,
        // but impossible counts are evidence for neither rule.
        let mut near = course(200, 200);
        near.classes_present = 201;
        near.erp_percent = Some(100.0);
        assert!(matches!(
            near.percent_consistency(),
            PercentConsistency::Inconsistent { .. }
        ));
        // Each count within total, but present + OD above it: the
        // OD-counts figure (101%) sits within tolerance of a printed
        // 100% while present-only (98%) does not — still no evidence
        // for the OD rule, whose planner withholds on these counts.
        let mut over = course(100, 98);
        over.classes_od = Some(3);
        over.classes_absent = 0;
        over.erp_percent = Some(100.0);
        assert!(matches!(
            over.percent_consistency(),
            PercentConsistency::Inconsistent { .. }
        ));
        // Saturating boundary: present = total = u32::MAX with one
        // OD on top is attended above total. A saturating add read
        // it as a perfect line (100%, skippable headroom); the
        // OD-counts verdict must withhold and consistency must not
        // call the printed 100% ambiguous evidence.
        let mut extreme = course(u32::MAX, u32::MAX);
        extreme.classes_od = Some(1);
        extreme.classes_absent = 0;
        extreme.erp_percent = Some(100.0);
        assert_eq!(extreme.effective_present(OdRule::OdCountsAsPresent), None);
        assert_eq!(
            extreme.computed_percent_with_rule(OdRule::OdCountsAsPresent),
            None
        );
        assert_eq!(
            extreme.skippable_with_rule(ATTENDANCE_THRESHOLD_PERCENT, OdRule::OdCountsAsPresent),
            None
        );
        assert!(matches!(
            extreme.percent_consistency(),
            PercentConsistency::Inconsistent { .. }
        ));
    }

    fn course_with_od(
        total: u32,
        present: u32,
        od: u32,
        erp_percent: Option<f32>,
    ) -> AttendanceCourse {
        AttendanceCourse {
            classes_absent: total - present - od,
            classes_od: Some(od),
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
        // Integer-ceiled present-only % (31/34 = 91.2 -> 92) is still
        // evidence for present-only when OD-counts is far away.
        let ceiled = course_with_od(34, 31, 1, Some(92.0));
        assert_eq!(
            ceiled.percent_consistency(),
            PercentConsistency::ConsistentWith(OdRule::PresentOnly)
        );
        // But a ceiled present-only 92 (310/340 = 91.2) sitting nearer
        // the OD-counts figure (314/340 = 92.4) is evidence for
        // neither rule, never for OD-counts.
        let nearer_od = course_with_od(340, 310, 4, Some(92.0));
        assert_eq!(
            nearer_od.percent_consistency(),
            PercentConsistency::Ambiguous
        );
        // A full point away is no printing of the true figure (74.0
        // prints as 74 rounded, floored or ceiled): a printed 75 over
        // present-only 74.0, OD-counts 84.0, is evidence for neither
        // rule — it must not measure the rule as present-only.
        let full_point = course_with_od(100, 74, 10, Some(75.0));
        assert!(matches!(
            full_point.percent_consistency(),
            PercentConsistency::Inconsistent { .. }
        ));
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
        data.courses[0].classes_od = Some(2);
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
        // Blank status is no status; conflicting duplicates withhold.
        let blank = RecordRow::new(vec![LabelValue {
            label: "Status".into(),
            value: "  ".into(),
        }]);
        assert_eq!(blank.status, None);
        assert!(blank.is_empty());
        let conflict = RecordRow::new(vec![
            LabelValue {
                label: "Status".into(),
                value: "Pending".into(),
            },
            LabelValue {
                label: "status".into(),
                value: "Approved".into(),
            },
        ]);
        assert_eq!(conflict.status, None);
        assert_eq!(conflict.get(""), None);
        assert_eq!(conflict.get("  "), None);
        // `get` must not bypass the withheld status by first-wins,
        // a blank duplicate must not shadow a real value, and
        // agreeing duplicates still read as the value.
        assert_eq!(conflict.get("status"), None);
        let blank_first = RecordRow::new(vec![
            LabelValue {
                label: "Mentor Name".into(),
                value: " ".into(),
            },
            LabelValue {
                label: "Mentor Name".into(),
                value: "Prof. Mock".into(),
            },
        ]);
        assert_eq!(blank_first.get("mentor name"), Some("Prof. Mock"));
        let agreeing = DetailSection {
            title: "Student Info".into(),
            fields: vec![
                LabelValue {
                    label: "PRN".into(),
                    value: "MOCK1".into(),
                },
                LabelValue {
                    label: "prn".into(),
                    value: " MOCK1 ".into(),
                },
                LabelValue {
                    label: "Branch".into(),
                    value: " ".into(),
                },
            ],
        };
        assert_eq!(agreeing.get("PRN"), Some("MOCK1"));
        assert_eq!(agreeing.get("Branch"), None, "blank is absent");
        // Padding on the first copy must not leak into the identity
        // value either: agreeing duplicates read trimmed.
        let padded_first = DetailSection {
            title: "Student Info".into(),
            fields: vec![
                LabelValue {
                    label: "PRN".into(),
                    value: " MOCK1 ".into(),
                },
                LabelValue {
                    label: "prn".into(),
                    value: "MOCK1".into(),
                },
            ],
        };
        assert_eq!(padded_first.get("PRN"), Some("MOCK1"));
    }

    #[test]
    fn saturating_counts_never_fake_consistency() {
        let mut c = course(40, 40);
        c.classes_present = u32::MAX;
        c.classes_absent = 1;
        c.classes_total = u32::MAX;
        assert!(!c.counts_add_up(), "MAX + 1 must not saturate to MAX");
        let data = AttendanceData {
            semester: None,
            session: None,
            summary: AttendanceSummary {
                total: u32::MAX,
                present: u32::MAX,
                absent: 0,
                od: 0,
                percent: None,
            },
            courses: vec![c.clone(), c],
            fetched_at_unix: 0,
        };
        assert!(
            !data.summary_matches_courses(),
            "course sums past u32::MAX must not saturate into a match"
        );
    }

    #[test]
    fn fee_fine_blocks_cleared_and_settled_date_is_not_due() {
        let row = FeeRow {
            year: "2099".into(),
            semester: None,
            category: "Mock".into(),
            applied_paise: 0,
            paid_paise: 0,
            excess_paise: 0,
            outstanding_paise: 0,
            receipt_date: None,
            receipt_no: None,
            cancelled: None,
        };
        let installment = |due: &str, fine: Option<i64>, payable: Option<i64>| FeeInstallment {
            label: None,
            due_date: Some(due.into()),
            fine_paise: fine,
            payable_paise: payable,
        };
        let mut status = FeeStatus {
            kind: FeeKind::Academic,
            rows: vec![row],
            installments: vec![installment("2026-08-01", Some(0), Some(0))],
            fetched_at_unix: 0,
        };
        assert!(status.is_cleared());
        assert_eq!(status.next_due_date(), None, "settled date is not due");
        status.installments = vec![installment("2027-01-15", Some(500), None)];
        assert!(!status.is_cleared(), "positive fine blocks cleared");
        assert_eq!(status.next_due_date(), Some("2027-01-15"));
        status.installments = vec![installment("0000-01-01", None, Some(500))];
        assert_eq!(status.next_due_date(), None, "year 0000 is not a date");
        for absurd in ["0001-01-15", "1969-12-31", "2101-01-01", "9999-01-15"] {
            status.installments = vec![installment(absurd, None, Some(500))];
            assert_eq!(status.next_due_date(), None, "{absurd} is not a due date");
        }
        status.installments = vec![installment("2100-12-31", None, Some(500))];
        assert_eq!(status.next_due_date(), Some("2100-12-31"));
        // Dated instalment, payable not printed: unknown is not zero.
        // It counts as due, so it must also block "cleared".
        status.installments = vec![installment("2027-01-15", None, None)];
        assert_eq!(status.next_due_date(), Some("2027-01-15"));
        assert!(!status.is_cleared(), "unknown payable blocks cleared");
        // Sums are exact until the final clamp, in any fold order:
        // a saturating i64 fold of [MAX, MAX, -MAX] would read 0.
        let base = status.rows.first().expect("row").clone();
        let extreme = |outstanding: i64| FeeRow {
            outstanding_paise: outstanding,
            ..base.clone()
        };
        status.rows = vec![extreme(i64::MAX), extreme(i64::MAX), extreme(-i64::MAX)];
        assert_eq!(status.outstanding_paise(), i64::MAX);
        status.rows = vec![extreme(i64::MIN), extreme(i64::MIN), extreme(i64::MAX)];
        // Negative outstanding is corrupt (excess has its own column)
        // and never nets against a real debt: the MAX row stands.
        assert_eq!(status.outstanding_paise(), i64::MAX);
        assert!(!status.is_cleared(), "negative outstanding blocks cleared");
        // Unknown Cancelled flag: not proof of settlement.
        status.rows = vec![FeeRow {
            cancelled: Some("MAYBE".into()),
            ..base.clone()
        }];
        status.installments = Vec::new();
        assert!(
            !status.is_cleared(),
            "unknown cancelled flag blocks cleared"
        );
    }

    #[test]
    fn dashboard_blank_or_invalid_widgets_are_empty() {
        let mut data = DashboardData {
            institute: vec![LabelValue {
                label: "Institute".into(),
                value: "  ".into(),
            }],
            attendance_overall_percent: Some(f32::NAN),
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
        assert!(data.is_empty());
        data.attendance_overall_percent = Some(150.0);
        assert!(data.is_empty());
        // A widget vector of blank-primary rows is not data either.
        data.notices = vec![Notice {
            id: None,
            title: " ".into(),
            date: None,
            category: None,
            body: None,
            attachment: None,
            source: None,
            expires_on: None,
        }];
        assert!(data.is_empty());
        data.attendance_overall_percent = Some(81.11);
        assert!(!data.is_empty());
    }
}
