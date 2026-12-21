//! Typed page data: what each parser returns and what the cache stores as
//! JSON. Every page payload carries `fetched_at_unix` so the UI can show
//! freshness and background sync can diff old vs new for the change inbox.
//!
//! Conventions (same as `vtop-proto::types`):
//! - Money is integer paise, never float.
//! - Times of day are minutes since midnight (IST); dates stay ISO strings
//!   (`YYYY-MM-DD`) exactly as parsed, so no timezone math hides in here.
//! - `Option` means "the ERP did not show it (yet)", never "zero".

use serde::{Deserialize, Serialize};

/// One course's attendance line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AttendanceCourse {
    /// ERP course code, e.g. `CS301` (format to verify in recon).
    pub course_code: String,
    pub course_name: String,
    /// Theory / Lab / Tutorial as the ERP labels it, kept verbatim.
    pub component: Option<String>,
    pub faculty: Option<String>,
    pub classes_held: u32,
    pub classes_present: u32,
    /// Percentage as the ERP itself prints it, when it prints one. The UI
    /// prefers this over recomputing, so the app never disagrees with the
    /// portal on rounding.
    pub erp_percent: Option<f32>,
    /// Per-lecture history when the ERP posts it; empty = totals-only grain.
    /// Screens must degrade to totals-only (no history calendar) when empty
    /// — whether MasterSoft exposes per-lecture rows is a recon question.
    #[serde(default)]
    pub history: Vec<AttendanceEntry>,
}

/// One lecture's attendance mark, when the ERP exposes that grain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AttendanceEntry {
    /// ISO date `YYYY-MM-DD` when parseable, else raw ERP text.
    pub date: String,
    pub status: AttendanceStatus,
    /// ERP's own status label, verbatim (`P`, `A`, `Leave`, …).
    pub label: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AttendanceStatus {
    Present,
    Absent,
    /// Approved leave / condonation, only if the ERP has such a status.
    Leave,
    Other,
}

impl AttendanceStatus {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_uppercase().as_str() {
            "P" | "PRESENT" => AttendanceStatus::Present,
            "A" | "ABSENT" => AttendanceStatus::Absent,
            "L" | "LEAVE" | "OD" | "ON DUTY" => AttendanceStatus::Leave,
            _ => AttendanceStatus::Other,
        }
    }
}

impl AttendanceCourse {
    /// Present/held as a percentage, `None` before any class is held.
    pub fn computed_percent(&self) -> Option<f32> {
        if self.classes_held == 0 {
            None
        } else {
            Some(self.classes_present as f32 * 100.0 / self.classes_held as f32)
        }
    }

    /// The percentage to display: ERP-printed first, computed as fallback.
    pub fn percent(&self) -> Option<f32> {
        self.erp_percent.or_else(|| self.computed_percent())
    }

    /// Classes that can still be skipped while staying at or above
    /// `threshold_percent` (75 by default at MITAOE — verify in recon),
    /// assuming no further classes are added to `classes_held` beyond the
    /// ones skipped. Negative headroom clamps to 0; pair with
    /// [`Self::classes_needed`].
    pub fn skippable(&self, threshold_percent: f32) -> u32 {
        // present / (held + skip) >= t  =>  skip <= present/t - held
        let t = threshold_percent / 100.0;
        if t <= 0.0 {
            return 0;
        }
        let headroom = self.classes_present as f32 / t - self.classes_held as f32;
        if headroom <= 0.0 {
            0
        } else {
            headroom.floor() as u32
        }
    }

    /// Consecutive classes that must be attended to reach
    /// `threshold_percent`; 0 when already at/above it.
    pub fn classes_needed(&self, threshold_percent: f32) -> u32 {
        let t = threshold_percent / 100.0;
        if t <= 0.0 || t >= 1.0 {
            return 0;
        }
        // (present + n) / (held + n) >= t  =>  n >= (t*held - present)/(1-t)
        let need = (t * self.classes_held as f32 - self.classes_present as f32) / (1.0 - t);
        if need <= 0.0 {
            0
        } else {
            need.ceil() as u32
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AttendanceData {
    /// Semester label as the ERP names it, e.g. `Sem 5` (verify in recon).
    pub semester: Option<String>,
    pub courses: Vec<AttendanceCourse>,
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
        let lower = raw.trim().to_ascii_lowercase();
        match lower.get(..3)? {
            "mon" => Some(Weekday::Mon),
            "tue" => Some(Weekday::Tue),
            "wed" => Some(Weekday::Wed),
            "thu" => Some(Weekday::Thu),
            "fri" => Some(Weekday::Fri),
            "sat" => Some(Weekday::Sat),
            "sun" => Some(Weekday::Sun),
            _ => None,
        }
    }
}

/// One recurring weekly class slot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimetableSlot {
    pub weekday: Weekday,
    /// Minutes since midnight IST.
    pub start_min: u16,
    pub end_min: u16,
    pub course_code: String,
    pub course_name: Option<String>,
    pub component: Option<String>,
    pub faculty: Option<String>,
    pub room: Option<String>,
    /// Batch/division the slot applies to, when the ERP splits batches.
    pub batch: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimetableData {
    pub semester: Option<String>,
    pub slots: Vec<TimetableSlot>,
    pub fetched_at_unix: u64,
}

/// MITAOE assessment kinds. Theory scheme: IA 30 + MSE 20 + ESE 50 = 100.
/// Labs/projects may differ — recon verifies; new kinds get added, existing
/// maxima never silently change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AssessmentKind {
    /// Internal Assessment, out of 30.
    Ia,
    /// Mid-Semester Exam, out of 20.
    Mse,
    /// End-Semester Exam, out of 50.
    Ese,
    /// Anything else the ERP shows (lab, project, term work…), with the
    /// ERP's own label kept in `MarksAssessment::label`.
    Other,
}

impl AssessmentKind {
    pub fn max_marks(self) -> Option<f32> {
        match self {
            AssessmentKind::Ia => Some(30.0),
            AssessmentKind::Mse => Some(20.0),
            AssessmentKind::Ese => Some(50.0),
            AssessmentKind::Other => None,
        }
    }

    /// Classifies an ERP label (`IA`, `Internal`, `MSE`, `Mid Sem`, `ESE`,
    /// `End Sem`, …). Unmatched labels stay `Other`, never guessed.
    pub fn parse(raw: &str) -> Self {
        let upper = raw.trim().to_ascii_uppercase();
        if upper == "IA" || upper.contains("INTERNAL") {
            AssessmentKind::Ia
        } else if upper == "MSE" || upper.contains("MID") {
            AssessmentKind::Mse
        } else if upper == "ESE" || upper.contains("END") {
            AssessmentKind::Ese
        } else {
            AssessmentKind::Other
        }
    }
}

/// One assessment's marks for one course.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MarksAssessment {
    pub course_code: String,
    pub course_name: Option<String>,
    pub kind: AssessmentKind,
    /// The ERP's own label, verbatim (`IA-1`, `MSE`, `Term Work`, …).
    pub label: String,
    /// `None` = not yet declared/entered. Never conflated with 0.
    pub obtained: Option<f32>,
    /// Maximum as printed by the ERP; falls back to the kind's scheme max.
    pub max: Option<f32>,
    /// IA sub-split (tests / assignments / attendance component …) when the
    /// ERP posts it; empty = only the IA total is known. Screens render
    /// sub-rows generically from this list, never hard-coded — the exact
    /// sub-split is a recon question.
    #[serde(default)]
    pub sub_components: Vec<SubComponent>,
}

/// One component inside an assessment (mainly the IA 30 sub-split).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SubComponent {
    pub label: String,
    pub obtained: Option<f32>,
    pub max: Option<f32>,
}

impl MarksAssessment {
    pub fn effective_max(&self) -> Option<f32> {
        self.max.or_else(|| self.kind.max_marks())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MarksData {
    pub semester: Option<String>,
    pub assessments: Vec<MarksAssessment>,
    pub fetched_at_unix: u64,
}

/// One course line on a semester result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResultCourse {
    pub course_code: String,
    pub course_name: Option<String>,
    pub credits: Option<f32>,
    pub grade: Option<String>,
    pub grade_points: Option<f32>,
    /// Total marks out of 100 when the ERP prints them.
    pub total_marks: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResultData {
    pub semester: Option<String>,
    pub courses: Vec<ResultCourse>,
    pub sgpa: Option<f32>,
    pub cgpa: Option<f32>,
    pub fetched_at_unix: u64,
}

/// One fee head (tuition, development, exam, …) for an academic year.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FeeComponent {
    pub head: String,
    pub amount_paise: i64,
    /// Paid against this head, when the ERP breaks payments down per head.
    /// `None` = only the year-level totals are known; screens then show
    /// heads without paid/due chips rather than guessing an allocation.
    pub paid_paise: Option<i64>,
    /// ISO date `YYYY-MM-DD` when parseable, else raw ERP text.
    pub due_date: Option<String>,
}

/// One recorded payment/receipt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FeeReceipt {
    pub receipt_no: Option<String>,
    /// ISO date `YYYY-MM-DD` when parseable, else the ERP's raw text.
    pub date: Option<String>,
    pub amount_paise: i64,
    pub mode: Option<String>,
}

/// Fee status for one academic year. Amounts are integer paise.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FeeStatus {
    pub academic_year: Option<String>,
    pub components: Vec<FeeComponent>,
    pub total_due_paise: i64,
    pub total_paid_paise: i64,
    /// Balance as the ERP prints it; `None` if it only shows due/paid.
    pub erp_balance_paise: Option<i64>,
    pub receipts: Vec<FeeReceipt>,
    /// Next/overall due date when the ERP prints one (drives Due/Overdue
    /// state on the fees screen); `None` = screens show Due/Paid only.
    pub due_date: Option<String>,
    pub fetched_at_unix: u64,
}

impl FeeStatus {
    pub fn balance_paise(&self) -> i64 {
        self.erp_balance_paise
            .unwrap_or_else(|| self.total_due_paise - self.total_paid_paise)
    }

    pub fn is_cleared(&self) -> bool {
        self.balance_paise() <= 0 && self.total_due_paise > 0
    }
}

/// One college/department notice.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Notice {
    /// Stable id when the ERP provides one (used to dedupe the change
    /// inbox); otherwise the parser leaves `None` and the host hashes
    /// title+date.
    pub id: Option<String>,
    pub title: String,
    /// ISO date `YYYY-MM-DD` when parseable, else raw ERP text.
    pub date: Option<String>,
    pub category: Option<String>,
    pub body: Option<String>,
    /// Attachment/link target, absolute URL when the ERP gives one.
    pub link: Option<String>,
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

/// One exam sitting.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExamSlot {
    pub course_code: String,
    pub course_name: Option<String>,
    /// `MSE` / `ESE` / practical etc., as labelled.
    pub exam_kind: Option<String>,
    /// ISO date `YYYY-MM-DD` when parseable, else raw ERP text.
    pub date: String,
    pub start_min: Option<u16>,
    pub end_min: Option<u16>,
    pub venue: Option<String>,
    pub seat_no: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExamScheduleData {
    pub semester: Option<String>,
    pub exams: Vec<ExamSlot>,
    pub fetched_at_unix: u64,
}

/// Admit-card / hall-ticket summary. The card itself stays a PDF the host
/// downloads through the session; this is the parsed cover data.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AdmitCardData {
    pub exam_name: Option<String>,
    /// Identity as printed on the card (screens mirror parsed fields only;
    /// if the ERP gives only a PDF these stay `None` and the PDF is shown).
    pub student_name: Option<String>,
    pub prn: Option<String>,
    pub seat_no: Option<String>,
    pub centre: Option<String>,
    /// Reporting time, minutes since midnight IST, when printed.
    pub reporting_min: Option<u16>,
    /// True when the ERP offers the card for download.
    pub download_available: bool,
    pub fetched_at_unix: u64,
}

/// The signed-in student's profile, as the ERP shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudentProfile {
    pub name: String,
    /// PRN / enrolment number as printed (format to verify in recon).
    pub prn: Option<String>,
    pub programme: Option<String>,
    pub branch: Option<String>,
    pub semester: Option<String>,
    pub division: Option<String>,
    pub batch: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub mentor: Option<String>,
    pub fetched_at_unix: u64,
}

/// One academic-calendar entry (holiday, exam window, term dates…).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CalendarEntry {
    pub title: String,
    /// ISO date `YYYY-MM-DD` when parseable, else raw ERP text.
    pub start_date: String,
    pub end_date: Option<String>,
    pub kind: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AcademicCalendarData {
    pub academic_year: Option<String>,
    pub entries: Vec<CalendarEntry>,
    pub fetched_at_unix: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn course(held: u32, present: u32) -> AttendanceCourse {
        AttendanceCourse {
            course_code: "MOCK101".into(),
            course_name: "Mock Course".into(),
            component: None,
            faculty: None,
            classes_held: held,
            classes_present: present,
            erp_percent: None,
            history: Vec::new(),
        }
    }

    #[test]
    fn percent_and_planner_math() {
        let c = course(40, 34); // 85%
        assert_eq!(c.computed_percent(), Some(85.0));
        assert_eq!(c.skippable(75.0), 5); // 34/45 = 75.5%, 34/46 = 73.9%
        assert_eq!(c.classes_needed(75.0), 0);

        let low = course(40, 28); // 70%
        assert_eq!(low.skippable(75.0), 0);
        assert_eq!(low.classes_needed(75.0), 8); // 36/48 = 75%

        assert_eq!(course(0, 0).computed_percent(), None);
    }

    #[test]
    fn assessment_scheme_is_30_20_50() {
        assert_eq!(AssessmentKind::Ia.max_marks(), Some(30.0));
        assert_eq!(AssessmentKind::Mse.max_marks(), Some(20.0));
        assert_eq!(AssessmentKind::Ese.max_marks(), Some(50.0));
        assert_eq!(AssessmentKind::parse("Mid Sem Exam"), AssessmentKind::Mse);
        assert_eq!(AssessmentKind::parse("Term Work"), AssessmentKind::Other);
    }
}
