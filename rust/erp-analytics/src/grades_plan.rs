//! Grades: a semester's grades with each course's mark breakdown, the grade
//! history across semesters with CGPA, and the GPA planner's arithmetic.
//!
//! Grade points: S 10, A 9, B 8, C 7, D 6, E 5, F 0, N 0, credit-weighted.
//! P (pass/fail) and other grades carry none and are left out. A semester's
//! GPA on the grades page counts N as 0 while the history's session GPAs leave
//! N out.

use std::collections::{HashMap, HashSet};

use page_proto::types::{
    GradeCourseRecord, GradeDetailMark, GradeDetailsData, GradeHistoryData, GradeHistoryRecord,
    GradeViewData, TimetableData,
};

use crate::marks::{ScoreBand, better_attempt, is_reevaluation, normalized, strip_reevaluation};

/// Grades in the order the app lists them; others follow.
const ORDER: [&str; 9] = ["S", "A", "B", "C", "D", "E", "F", "N", "P"];

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct Grades {
    pub semester_id: String,
    /// Unix seconds.
    pub updated_at: i64,
    /// By ERP's serial.
    pub courses: Vec<GradeCourse>,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct GradeCourse {
    /// ERP's class id, for fetching grade details.
    pub course_id: String,
    pub code: String,
    pub title: String,
    /// "Embedded Theory and Lab", "Theory Only", ...
    pub course_type: String,
    /// "RG" (relative) or "AG" (absolute); may be empty.
    pub grading_type: String,
    /// ERP's grand total, as given.
    pub total: String,
    /// Uppercase; empty or "-" when none.
    pub grade: String,
}

/// A grade and how many courses got it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct GradeCount {
    pub grade: String,
    pub count: i32,
}

/// A semester's GPA from its grades, with credits from the grade history.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct SemesterSummary {
    /// None without credits for any graded course.
    pub gpa: Option<f64>,
    /// The credits the GPA counts.
    pub credits: f64,
    /// Each course's credits from the history, in [`Grades::courses`] order.
    pub course_credits: Vec<Option<f64>>,
    /// S, A, ... F, N, P, then any other grade.
    pub counts: Vec<GradeCount>,
}

/// A course's grade cut-offs and marks by section.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct GradeDetails {
    pub semester_id: String,
    pub course_id: String,
    /// Unix seconds.
    pub updated_at: i64,
    /// ERP's grand total, as given.
    pub grand_total: String,
    pub cutoffs: Vec<GradeCutoff>,
    pub sections: Vec<MarkSection>,
    /// A cut-off came as ERP's "#" placeholder: fetch again when opened.
    pub placeholder: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct GradeCutoff {
    /// Uppercase.
    pub grade: String,
    /// ">=83 and <88" → "83–88", ">=88" → "≥88", "<50" → "<50".
    pub range: String,
}

/// The marks before "•" in their title ("ETH • CAT-1"), in first-seen order.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct MarkSection {
    pub title: String,
    /// Weighted scored / weightage ("44.3 / 55"); empty before any mark.
    pub total: String,
    pub marks: Vec<GradeMark>,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct GradeMark {
    pub title: String,
    pub scored: String,
    pub max: String,
    pub weighted: String,
    pub weightage: String,
    /// `scored / max`, 0–100.
    pub percent: Option<f64>,
    pub band: ScoreBand,
}

/// Every graded course across semesters, with ERP's CGPA.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct GradeHistory {
    /// Unix seconds.
    pub updated_at: i64,
    pub name: String,
    pub reg_no: String,
    /// ERP's, as given ("9.12").
    pub cgpa: String,
    /// "10", "10.5".
    pub credits_earned: String,
    pub credits_registered: String,
    /// Credits the CGPA is actually over, for the planner's prefill:
    /// the latest attempt of each graded course (S–F; P and N carry no
    /// points), never `credits_registered`, which also counts the
    /// in-progress semester the planner then adds a second time.
    /// Floored at `credits_earned` less the latest P credits, so
    /// partial records cannot understate it.
    pub completed_credits: String,
    /// ERP's grade counts, S to N, without zeros.
    pub mix: Vec<GradeCount>,
    /// The grades the courses have, with how many: S to N, then others.
    pub filters: Vec<GradeCount>,
    pub course_count: i32,
    /// By exam session, in ERP's order.
    pub sessions: Vec<GradeSession>,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct GradeSession {
    /// ERP's "Jan-2025"; empty for courses without one.
    pub month: String,
    /// "Jan 2025", "Other".
    pub label: String,
    /// "Jan '25", for the GPA trend.
    pub short: String,
    /// The session's credit-weighted GPA; P and N left out.
    pub gpa: Option<f64>,
    pub courses: Vec<HistoryCourse>,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct HistoryCourse {
    /// Unique in the history.
    pub key: String,
    pub code: String,
    pub title: String,
    /// "PC", "UE", ...
    pub distribution: String,
    pub credits: Option<f64>,
    /// Uppercase.
    pub grade: String,
    /// The theory, lab and project parts of an embedded course.
    pub components: Vec<GradeComponent>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct GradeComponent {
    /// "Theory component", "Lab component", "Project component".
    pub label: String,
    /// When its result was declared, as ERP gives it.
    pub declared: String,
}

/// A course of this semester for the planner: its parts' credits combined.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct PlanCourse {
    pub code: String,
    pub name: String,
    pub credits: f64,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct PlannedCourse {
    pub credits: f64,
    /// S to F.
    pub grade: String,
}

/// What the planned semester needs for the target CGPA.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum TargetOutlook {
    /// Reached whatever the semester's grades.
    Reached,
    /// The planned grades get there.
    OnTrack,
    /// Needs [`GpaPlan::needed`].
    Needs,
    /// Needs over 10.
    OutOfReach,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct GpaPlan {
    /// 0 without credits.
    pub semester_gpa: f64,
    pub credits: f64,
    /// The CGPA typed in, when it reads as 0–10.
    pub current: Option<f64>,
    /// The CGPA after the semester; none without a current one,
    /// or with no completed or planned credits to average over.
    pub projected: Option<f64>,
    /// `projected - current`.
    pub delta: f64,
    /// The target given, else the next quarter point above the current CGPA
    /// (9 without one).
    pub target: f64,
    /// The semester GPA the target needs; none without a current CGPA or
    /// credits.
    pub needed: Option<f64>,
    pub outlook: Option<TargetOutlook>,
    /// The letter nearest the semester GPA (for its colour).
    pub letter: String,
}

/// S 10 ... E 5, F and N 0; none for P and anything else.
pub fn grade_points(grade: &str) -> Option<f64> {
    Some(match grade.trim().to_uppercase().as_str() {
        "S" => 10.0,
        "A" => 9.0,
        "B" => 8.0,
        "C" => 7.0,
        "D" => 6.0,
        "E" => 5.0,
        "F" | "N" => 0.0,
        _ => return None,
    })
}

/// Counts passed (`S`..`E`, `P`) and failed (`F`, `N`) courses across `counts`.
pub fn pass_fail_counts(counts: &[GradeCount]) -> (i32, i32) {
    let mut passed: i32 = 0;
    let mut failed: i32 = 0;
    for entry in counts {
        let count = entry.count.max(0);
        match entry.grade.trim().to_uppercase().as_str() {
            "S" | "A" | "B" | "C" | "D" | "E" | "P" => passed = passed.saturating_add(count),
            "F" | "N" => failed = failed.saturating_add(count),
            _ => {}
        }
    }
    (passed, failed)
}

/// Credit-weighted GPA over `(credits, points)` pairs, with the
/// saturating credit total. The scaled sums halve whenever the next
/// course would overflow them (as in [`plan_gpa`]): dropping such a
/// course instead silently changed the GPA — 6e307 S + 6e307 F read
/// as 10.0, the F vanishing on overflow, rather than 5.0.
pub(crate) fn weighted_gpa(pairs: impl Iterator<Item = (f64, f64)>) -> (Option<f64>, f64) {
    let (mut total, mut scaled_credits, mut scaled_points, mut divisor) = (0.0, 0.0, 0.0, 1.0);
    for (credit, value) in pairs {
        if !credit.is_finite() || credit <= 0.0 || !value.is_finite() {
            continue;
        }
        total = (total + credit).min(f64::MAX);
        let mut credit = credit / divisor;
        while !(scaled_credits + credit).is_finite()
            || !(scaled_points + credit * value).is_finite()
        {
            scaled_credits /= 2.0;
            scaled_points /= 2.0;
            credit /= 2.0;
            divisor *= 2.0;
        }
        scaled_credits += credit;
        scaled_points += credit * value;
    }
    let gpa = (scaled_credits > 0.0)
        .then_some((scaled_points / scaled_credits).clamp(0.0, 10.0))
        .filter(|gpa| gpa.is_finite());
    (gpa, total)
}

/// A session's GPA: N and grades without points left out, as are courses
/// without credits.
pub fn session_gpa<'a>(records: impl Iterator<Item = &'a GradeHistoryRecord>) -> Option<f64> {
    weighted_gpa(records.filter_map(|record| {
        let grade = record.grade.trim().to_uppercase();
        if grade == "N" {
            return None;
        }
        Some((parse_credits(&record.credits)?, grade_points(&grade)?))
    }))
    .0
}

/// The first number in `raw` ("4", "1.5 credits", "2,5"), when above 0.
/// A leading minus makes it no credit count at all ("-4" is not 4), and
/// a comma grouping thousands is not a decimal point ("1,000" is 1000,
/// while "2,5" and "0,500" stay decimal commas). A separator directly
/// before the first digit is the decimal point (".5" and ",5" are 0.5,
/// not 5; "-.5" is negative, not 5) — the planner's completed-credits
/// field reaches it by typing the decimal key first. An exponent
/// suffix is part of the number ("1.5e2" is 150): the completed-credits
/// prefill writes drift-scale totals that way instead of as a
/// 309-digit integer the planner field and saved state then truncate.
pub fn parse_credits(raw: &str) -> Option<f64> {
    let text = raw.trim();
    let start = text.find(|c: char| c.is_ascii_digit())?;
    let before = text.get(..start).unwrap_or_default();
    // ".5" / ",5": the separator hugs the digit, so the digits are
    // the fraction. A spaced separator ("Sem. 5") is not part of it.
    let leading_fraction = before.ends_with(['.', ',']);
    // "-4" / "credits: - 4" / "-.5": the number is negative, not 4.
    let sign_zone = if leading_fraction {
        before.trim_end_matches(['.', ','])
    } else {
        before
    };
    if sign_zone.trim_end().ends_with(['-', '−']) {
        return None;
    }
    if leading_fraction {
        let rest = text.get(start..)?;
        let fraction: String = rest.chars().take_while(char::is_ascii_digit).collect();
        let exponent = exponent_suffix(rest.get(fraction.len()..).unwrap_or_default());
        return format!("0.{fraction}{exponent}")
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite() && *value > 0.0);
    }
    let rest = text.get(start..)?;
    let end = rest
        .find(|c: char| !c.is_ascii_digit() && c != ',' && c != '.')
        .unwrap_or(rest.len());
    let token = rest.get(..end)?.trim_end_matches([',', '.']);
    if token.is_empty() {
        return None;
    }
    let normalised = if token.contains(',') && token.contains('.') {
        // The last separator is the decimal one; the other groups
        // thousands ("1,000.5" and "1.000,5" are both 1000.5).
        if token.rfind(',') > token.rfind('.') {
            token.replace('.', "").replace(',', ".")
        } else {
            token.replace(',', "")
        }
    } else if token.contains(',') {
        let groups: Vec<&str> = token.split(',').collect();
        // Thousands grouping: "1,000", "12,500", Indian "1,00,000".
        // A leading zero group ("0,500") is a decimal comma instead.
        let thousands = groups.first().is_some_and(|first| {
            !first.is_empty()
                && first.trim_start_matches('0').len() == first.len()
                && first.len() <= 3
        }) && groups.last().is_some_and(|last| last.len() == 3)
            && groups
                .get(1..groups.len().saturating_sub(1))
                .is_some_and(|middle| {
                    middle
                        .iter()
                        .all(|group| group.len() == 2 || group.len() == 3)
                });
        if thousands {
            token.replace(',', "")
        } else if groups.len() == 2 {
            token.replace(',', ".")
        } else if groups
            .last()
            .is_some_and(|last| !last.is_empty() && last.len() < 3)
            && groups
                .get(..groups.len().saturating_sub(1))
                .is_some_and(|head| {
                    head.first().is_some_and(|f| !f.is_empty() && f.len() <= 3)
                        && head
                            .iter()
                            .skip(1)
                            .all(|group| group.len() == 2 || group.len() == 3)
                })
        {
            // "1,000,5": thousands groups then a decimal comma.
            let (last, head) = groups.split_last()?;
            format!("{}.{}", head.concat(), last)
        } else {
            // "1,2,3": no grouping reads; keep the first decimal.
            format!("{}.{}", groups.first()?, groups.get(1)?)
        }
    } else {
        // One decimal point at most: "1.5.2" reads as 1.5.
        match token.split_once('.') {
            Some((whole, fraction)) => {
                let fraction = fraction.split('.').next().unwrap_or_default();
                if fraction.is_empty() {
                    whole.to_string()
                } else {
                    format!("{whole}.{fraction}")
                }
            }
            None => token.to_string(),
        }
    };
    let exponent = exponent_suffix(rest.get(end..).unwrap_or_default());
    format!("{normalised}{exponent}")
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite() && *value > 0.0)
}

/// The exponent at the head of `rest` ("e2", "E-1"), or empty: a bare
/// "E" starting a word ("4ETH") is not an exponent.
fn exponent_suffix(rest: &str) -> String {
    let mut chars = rest.chars();
    if !matches!(chars.next(), Some('e' | 'E')) {
        return String::new();
    }
    let tail = chars.as_str();
    let (sign, digits) = match tail.strip_prefix('-').or_else(|| tail.strip_prefix('−')) {
        Some(rest) => ("-", rest),
        None => ("", tail.strip_prefix('+').unwrap_or(tail)),
    };
    let count = digits.chars().take_while(char::is_ascii_digit).count();
    if count == 0 {
        return String::new();
    }
    // Leading zeros are not significant: truncating "e00002" to four
    // digits read it as e0000 (= 1) instead of 100. Past four
    // significant digits the result is infinity or zero either way;
    // keep the string handed to the parser bounded.
    let significant = digits
        .get(..count)
        .unwrap_or_default()
        .trim_start_matches('0');
    if significant.is_empty() {
        return "e0".to_string();
    }
    format!(
        "e{sign}{}",
        significant
            .get(..significant.len().min(4))
            .unwrap_or_default()
    )
}

/// The letter nearest a GPA.
pub fn letter_for(gpa: f64) -> &'static str {
    if !gpa.is_finite() {
        return "F";
    }
    match gpa {
        g if g >= 9.5 => "S",
        g if g >= 8.5 => "A",
        g if g >= 7.5 => "B",
        g if g >= 6.5 => "C",
        g if g >= 5.5 => "D",
        g if g >= 4.5 => "E",
        _ => "F",
    }
}

/// The timetable's courses with their parts' credits added up, a part
/// counted once however many slots it has.
pub fn plan_courses(data: &TimetableData) -> Vec<PlanCourse> {
    let mut seen = HashSet::new();
    let mut courses: Vec<PlanCourse> = Vec::new();
    // The first non-empty name per code: a later part with a blank
    // name (drift) must not erase the title the planner row shows.
    let mut names: HashMap<String, String> = HashMap::new();
    for course in &data.courses {
        let name = course.name.trim();
        if !name.is_empty() {
            names
                .entry(course.course_code.trim().to_uppercase())
                .or_insert_with(|| name.to_string());
        }
    }
    // Code -> index in `courses`, so a drift timetable with many
    // distinct codes stays linear instead of rescanning the list
    // (and comparing strings) for every part.
    let mut by_code: HashMap<String, usize> = HashMap::new();
    for course in &data.courses {
        let code = course.course_code.trim().to_uppercase();
        let kind = course.course_type.trim().to_uppercase();
        let Some(credits) = parse_credits(&course.credits) else {
            continue;
        };
        // A part repeated per slot dedups, but parts sharing a code
        // (and a blank or repeated kind) with different credits are
        // distinct parts: collapsing them undercounts the planner.
        if code.is_empty() || !seen.insert((code.clone(), kind, credits.to_bits())) {
            continue;
        }
        match by_code.get(&code) {
            // Saturate, never overflow to infinity: an infinite row
            // is dropped by the planner's arithmetic and its credit
            // stepper cannot step it back down.
            Some(&at) => {
                if let Some(course) = courses.get_mut(at) {
                    course.credits = (course.credits + credits).min(f64::MAX);
                }
            }
            None => {
                by_code.insert(code.clone(), courses.len());
                courses.push(PlanCourse {
                    name: names.get(&code).cloned().unwrap_or_default(),
                    code,
                    credits,
                });
            }
        }
    }
    courses
}

/// `courses`' GPA, with credits looked up by code in `history` (P and other
/// grades without points, and courses without credits, left out).
/// Not FFI-exported: this grade-point scale is unverified for
/// MITAOE, so no screen may recompute a GPA from it — results are
/// the ERP's printed figures, display-only.
pub fn semester_summary(
    courses: Vec<GradeCourse>,
    history: Option<GradeHistory>,
) -> SemesterSummary {
    // The last course of a code wins. A blank code identifies
    // nothing: blank-coded history courses collapsed into one
    // entry and lent their credits to any blank-coded semester
    // course, pricing it into the GPA on another course's credits.
    let by_code: HashMap<String, f64> = history
        .iter()
        .flat_map(|history| &history.sessions)
        .flat_map(|session| &session.courses)
        .filter_map(|course| {
            let code = course.code.trim().to_uppercase();
            if code.is_empty() {
                return None;
            }
            Some((code, course.credits.filter(|c| c.is_finite() && *c >= 0.0)?))
        })
        .collect();
    let course_credits: Vec<Option<f64>> = courses
        .iter()
        .map(|course| {
            let code = course.code.trim().to_uppercase();
            if code.is_empty() {
                None
            } else {
                by_code.get(&code).copied()
            }
        })
        .collect();
    let (gpa, credits) = weighted_gpa(
        courses
            .iter()
            .zip(&course_credits)
            .filter_map(|(course, credit)| Some(((*credit)?, grade_points(&course.grade)?))),
    );
    SemesterSummary {
        gpa,
        credits,
        course_credits,
        counts: counts(courses.iter().map(|course| course.grade.as_str())),
    }
}

/// The planner: the semester GPA of `courses`, the CGPA after it from
/// `cgpa` over `completed_credits` (as typed), and what `target` (else
/// the next quarter point) needs. Not FFI-exported: MITAOE's
/// grade-point scale and CGPA rules are unverified, so the app
/// offers no GPA planner rather than inventing the rules.
pub fn plan_gpa(
    courses: Vec<PlannedCourse>,
    cgpa: String,
    completed_credits: String,
    target: Option<f64>,
) -> GpaPlan {
    // `credits` is the reported total (saturating, so it stays
    // finite); `scaled_credits`/`scaled_points` carry the mean and
    // are halved whenever the next course would overflow them.
    // Dropping such a course instead (the old guard) silently
    // changed the GPA: one 1e308-credit S vanished entirely, and
    // 6e307 S + 6e307 F read as 0.0 rather than 5.0. Halving is
    // exact in binary, so ordinary plans are bit-for-bit unchanged.
    let (mut credits, mut scaled_credits, mut scaled_points, mut divisor) = (0.0, 0.0, 0.0, 1.0);
    for course in &courses {
        let value =
            grade_points(&course.grade).filter(|_| !course.grade.trim().eq_ignore_ascii_case("N"));
        if let Some(value) = value.filter(|_| course.credits.is_finite() && course.credits > 0.0) {
            credits = (credits + course.credits).min(f64::MAX);
            // Every course shares the divisor: scaling only the
            // course that overflowed would shrink its weight
            // against later, unscaled courses.
            let mut credit = course.credits / divisor;
            while !(scaled_credits + credit).is_finite()
                || !(scaled_points + credit * value).is_finite()
            {
                scaled_credits /= 2.0;
                scaled_points /= 2.0;
                credit /= 2.0;
                divisor *= 2.0;
            }
            scaled_credits += credit;
            scaled_points += credit * value;
        }
    }
    let semester_gpa = if scaled_credits == 0.0 {
        0.0
    } else {
        let gpa = scaled_points / scaled_credits;
        if gpa.is_finite() {
            gpa.clamp(0.0, 10.0)
        } else {
            0.0
        }
    };
    let current = cgpa
        .trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite() && (0.0..=10.0).contains(value));
    let completed = parse_credits(&completed_credits).unwrap_or(0.0);
    // The planned total in the same scaled units as `scaled_credits`:
    // `credits` saturates at f64::MAX, so two 1.7e308-credit courses
    // against 1.7e308 completed read as a ~51% share (projected 5.14
    // from 0) instead of the true 2/3 (6.67). Dividing the completed
    // count by the same divisor keeps the ratio exact; it can only
    // underflow when the planned share is already ~100%.
    let completed_scaled = completed / divisor;
    let projected = current.and_then(|current| {
        if completed == 0.0 && credits == 0.0 {
            // 0/0: a CGPA over no credits projects to nothing, not
            // to a fabricated 0.00 with a -current delta.
            return None;
        }
        // Weighted average via the semester's share, scaled so a
        // huge completed count (typed or drift) cannot overflow
        // `current * completed` into a missing projection.
        let scale = completed_scaled.max(scaled_credits);
        let share = if scale > 0.0 {
            (scaled_credits / scale) / ((completed_scaled / scale) + (scaled_credits / scale))
        } else {
            0.0
        };
        let value = current + (semester_gpa - current) * share;
        value.is_finite().then_some(value.clamp(0.0, 10.0))
    });
    // A CGPA target lives on the 0–10 scale: 15 (or -2) from a caller
    // is clamped, not planned against. `needed` itself stays
    // unclamped, so "needs 10.4" still reads as out of reach.
    let target = target
        .filter(|value| value.is_finite())
        .map(|value| value.clamp(0.0, 10.0))
        .unwrap_or_else(|| {
            current.map_or(9.0, |current| {
                // The next quarter above current: a hair over an
                // exact quarter moves to the following one, but
                // 8.245 still targets 8.25, not 8.50.
                (((current + 1e-9) * 4.0).ceil() / 4.0).min(10.0)
            })
        });
    let needed = current.filter(|_| credits != 0.0).map(|current| {
        // `target + (target - current) * completed / credits`,
        // ordered so a huge completed count overflows only when
        // the true need itself is unrepresentable; then it clamps
        // finite so the outlook still reads reached/out of reach
        // instead of the target card vanishing.
        // Scaled units, as in the projection: the saturating
        // `credits` total understated this ratio once the true
        // planned total passed f64::MAX.
        let value = target + ((target - current) / scaled_credits) * completed_scaled;
        if value.is_finite() {
            value
        } else if value.is_nan() {
            // Only from an infinite share of a zero gap, which the
            // ordering above already avoids; keep the target.
            target
        } else {
            value.signum() * f64::MAX
        }
    });
    let outlook = needed.map(|needed| {
        if needed <= 0.0 {
            TargetOutlook::Reached
        } else if needed <= semester_gpa + 0.0001 {
            TargetOutlook::OnTrack
        } else if needed > 10.0 {
            TargetOutlook::OutOfReach
        } else {
            TargetOutlook::Needs
        }
    });
    GpaPlan {
        semester_gpa,
        credits,
        current,
        projected,
        delta: match (projected, current) {
            (Some(projected), Some(current)) if (projected - current).is_finite() => {
                projected - current
            }
            _ => 0.0,
        },
        target,
        needed,
        outlook,
        letter: letter_for(semester_gpa).to_string(),
    }
}

impl Grades {
    pub fn new(data: GradeViewData, semester: &str) -> Self {
        let serial = |course: &GradeCourseRecord| course.serial.trim().parse::<i64>().unwrap_or(0);
        let mut records = data.courses;
        records.sort_by_key(serial);
        Self {
            // Whitespace-only is empty too, not a semester named " ".
            semester_id: if data.semester_id.trim().is_empty() {
                semester.trim().to_string()
            } else {
                data.semester_id.trim().to_string()
            },
            updated_at: i64::try_from(data.update_time).unwrap_or(i64::MAX),
            courses: records
                .into_iter()
                .map(|course| GradeCourse {
                    course_id: course.course_id.trim().to_string(),
                    code: course.course_code.trim().to_string(),
                    title: course.course_title.trim().to_string(),
                    course_type: course.course_type.trim().to_string(),
                    grading_type: course.grading_type.trim().to_string(),
                    total: course.grand_total.trim().to_string(),
                    grade: course.grade.trim().to_uppercase(),
                })
                .collect(),
        }
    }
}

impl From<GradeDetailsData> for GradeDetails {
    fn from(data: GradeDetailsData) -> Self {
        let cutoffs = data
            .grade_ranges
            .iter()
            .filter(|range| !range.range.replace('#', "").trim().is_empty())
            .map(|range| GradeCutoff {
                grade: range.grade.trim().to_uppercase(),
                range: short_range(&range.range),
            })
            .collect();
        let mut sections: Vec<(String, Vec<GradeDetailMark>)> = Vec::new();
        for mark in &data.marks {
            let parts: Vec<&str> = mark.mark_title.split('•').collect();
            let (section, title) = match parts.split_first() {
                // A blank section ("• CAT-1") names nothing; it
                // falls back to the class type like a title with
                // no bullet, instead of an untitled section.
                Some((section, rest)) if !rest.is_empty() && !section.trim().is_empty() => (
                    section.trim().to_string(),
                    rest.join("•").trim().to_string(),
                ),
                _ => (
                    data.class_course_type.trim().to_string(),
                    mark.mark_title
                        .trim()
                        .trim_start_matches('•')
                        .trim()
                        .to_string(),
                ),
            };
            let mark = GradeDetailMark {
                mark_title: title,
                ..mark.clone()
            };
            // "ETH" and "eth" are one section, not two totals.
            match sections
                .iter_mut()
                .find(|(name, _)| name.eq_ignore_ascii_case(&section))
            {
                Some((_, marks)) => marks.push(mark),
                None => sections.push((section, vec![mark])),
            }
        }
        Self {
            placeholder: data
                .grade_ranges
                .iter()
                .any(|range| range.range.contains('#')),
            // Trimmed like every other id: padded ids never equal
            // the selected semester/course downstream.
            semester_id: data.semester_id.trim().to_string(),
            course_id: data.course_id.trim().to_string(),
            updated_at: i64::try_from(data.update_time).unwrap_or(i64::MAX),
            grand_total: data.grand_total.trim().to_string(),
            cutoffs,
            sections: sections
                .into_iter()
                .map(|(title, marks)| MarkSection {
                    title,
                    total: weighted_total(&marks),
                    marks: marks.iter().map(GradeMark::from).collect(),
                })
                .collect(),
        }
    }
}

impl From<&GradeDetailMark> for GradeMark {
    fn from(mark: &GradeDetailMark) -> Self {
        let scored = number(&mark.scored_mark);
        let max = number(&mark.max_mark).unwrap_or(0.0);
        let absent = mark.status.trim().eq_ignore_ascii_case("absent");
        // Absent is its own result and a negative scored value is
        // corrupt, not a 0% (as in `marks::Assessment`): clamping
        // either to 0 drew an empty bar and a Low band for a mark
        // that was never scored that way.
        let percent = scored
            .filter(|scored| !absent && *scored >= 0.0 && max > 0.0)
            .map(|scored| (scored / max * 100.0).clamp(0.0, 100.0))
            .filter(|percent| percent.is_finite());
        Self {
            title: mark.mark_title.trim().to_string(),
            scored: mark.scored_mark.trim().to_string(),
            max: mark.max_mark.trim().to_string(),
            weighted: mark.weightage_mark.trim().to_string(),
            weightage: mark.weightage.trim().to_string(),
            percent,
            band: if absent {
                ScoreBand::Absent
            } else {
                ScoreBand::of(percent)
            },
        }
    }
}

/// The weighted marks over their weightage, a re-evaluation counted once
/// as the better attempt (kept as a gained/weightage pair, as in
/// `marks::totals`); two ordinary rows sharing a title both count.
/// Empty before any.
fn weighted_total(marks: &[GradeDetailMark]) -> String {
    // (group, gained, weightage, reevaluation), as in `marks::totals`.
    let mut best: Vec<(usize, f64, f64, bool)> = Vec::new();
    for (index, mark) in marks.iter().enumerate() {
        let (weighted, weightage) = (number(&mark.weightage_mark), number(&mark.weightage));
        // As in `marks::totals`: a component only counts as a
        // (gained, weightage) pair. Absent gains 0 over its
        // weightage whatever stray weighted mark rides along; a
        // negative weighted/scored value is corrupt, not a fake 0
        // diluting the denominator; and a gain with no positive
        // weightage has no denominator — counting it alone printed
        // totals like "10 / 5" (or a lone "10") over the section.
        // A blank title is still a posted component of the section:
        // skipping it understated the total under its own row.
        let absent = mark.status.trim().eq_ignore_ascii_case("absent");
        let Some(weightage) = weightage.filter(|w| *w > 0.0) else {
            continue;
        };
        let gained = if absent {
            0.0
        } else {
            // The gain needs a posted score behind it, as in
            // `marks::Assessment`: a stray weighted mark with no
            // scored mark is not a gain. When ERP omits the
            // weighted mark, derive it from scored/max × weightage
            // (never from an invented max: no max, no derivation,
            // and the component stays out rather than diluting the
            // section as a fake zero).
            let Some(scored) = number(&mark.scored_mark).filter(|scored| *scored >= 0.0) else {
                continue;
            };
            match weighted {
                Some(weighted) if weighted >= 0.0 => weighted,
                Some(_) => continue,
                None => match number(&mark.max_mark).filter(|max| *max > 0.0) {
                    Some(max) => {
                        let derived = scored / max * weightage;
                        if derived.is_finite() {
                            derived
                        } else {
                            continue;
                        }
                    }
                    None => continue,
                },
            }
        };
        let reevaluation = is_reevaluation(&mark.mark_title);
        let base = normalized(&strip_reevaluation(&mark.mark_title));
        let group = if reevaluation && !base.is_empty() {
            marks
                .iter()
                .position(|other| {
                    !is_reevaluation(&other.mark_title) && normalized(&other.mark_title) == base
                })
                .unwrap_or(index)
        } else {
            index
        };
        let candidate = (group, gained, weightage, reevaluation);
        match best.iter_mut().find(|entry| entry.0 == group) {
            Some(entry) if better_attempt(candidate, *entry) => *entry = candidate,
            Some(_) => {}
            None => best.push(candidate),
        }
    }
    // Listing-independent sum order, as in `marks::totals`.
    best.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.2.total_cmp(&b.2)));
    // Saturate, never overflow to infinity: `one_decimal` of an
    // infinite sum is blank, so the section total read " / ".
    let (gained, possible) = best
        .iter()
        .fold((0.0, 0.0), |(g, p), &(_, gained, possible, _)| {
            ((g + gained).min(f64::MAX), (p + possible).min(f64::MAX))
        });
    // Blank only before any mark: a posted zero is "0 / 15".
    if best.is_empty() {
        String::new()
    } else if possible > 0.0 {
        format!("{} / {}", one_decimal(gained), one_decimal(possible))
    } else {
        one_decimal(gained)
    }
}

/// The planner's completed-credits prefill (see
/// [`GradeHistory::completed_credits`]): each course's latest graded
/// attempt only, so an in-progress course (no grade yet, but already
/// inside `credits_registered`) is not counted before the planner
/// adds the planned semester on top of it.
fn completed_credits(records: &[GradeHistoryRecord], credits_earned: &str) -> String {
    // Code -> (exam month key, credits in the CGPA denominator, P credits).
    // A blank code identifies nothing, so each such record is its
    // own course rather than every blank-coded course collapsing
    // into the latest one.
    let mut latest: HashMap<(Option<String>, usize), (i32, f64, f64)> = HashMap::new();
    for (index, record) in records.iter().enumerate() {
        let grade = record.grade.trim().to_uppercase();
        // No grade yet is not a result: an in-progress retake must not
        // erase the earlier graded attempt the CGPA still counts.
        // An unrecognised grade marker is likewise not a result the
        // denominator can price, so it must not erase one either.
        if grade.is_empty() || grade == "-" || (grade != "P" && grade_points(&grade).is_none()) {
            continue;
        }
        let parsed = parse_credits(&record.credits).unwrap_or(0.0);
        let (credits, pass) = if grade == "P" {
            (0.0, parsed)
        } else if grade != "N" && grade_points(&grade).is_some() {
            (parsed, 0.0)
        } else {
            (0.0, 0.0)
        };
        let month = exam_month_key(&record.exam_month);
        let code = record.course_code.trim().to_uppercase();
        let key = if code.is_empty() {
            (None, index)
        } else {
            (Some(code), 0)
        };
        if latest.get(&key).is_none_or(|&(seen, _, _)| month >= seen) {
            latest.insert(key, (month, credits, pass));
        }
    }
    // Saturate rather than overflow: resetting an infinite sum to
    // 0 prefilled "0 completed credits" and let the planned
    // semester wholly replace the CGPA in the projection.
    let (mut total, mut pass) = (0.0, 0.0);
    for &(_, credits, passed) in latest.values() {
        total = (total + credits).min(f64::MAX);
        pass = (pass + passed).min(f64::MAX);
    }
    // Records can be partial (the demo lists one 4-credit course
    // against 40 earned): trusting their sum alone understates the
    // denominator and overweights the planned semester. Earned counts
    // passed graded credits plus P, never F, so earned less the
    // latest P credits is a floor for the denominator; complete
    // records meet or beat it (an F adds denominator, not earned),
    // so the max keeps their exact total. This also covers records
    // carrying no credits at all (drift), still never registered.
    let earned = parse_credits(credits_earned).unwrap_or(0.0);
    let completed = total.max((earned - pass).max(0.0));
    // Credit sums carry float dust (0.1 + 0.2); the prefill field
    // must not show "0.30000000000000004" credits.
    let completed = if completed.is_finite() && completed.abs() < 1e15 {
        let rounded = (completed * 1000.0).round() / 1000.0;
        // A positive total under half a milli-credit rounds to 0,
        // which would prefill "no completed credits" over a real
        // denominator; keep the tiny figure itself.
        if rounded == 0.0 && completed > 0.0 {
            completed
        } else {
            rounded
        }
    } else {
        completed
    };
    if completed > 0.0 && completed.is_finite() {
        // Drift-scale totals in exponent form: the plain integer
        // runs to 309 digits, which the planner field shows whole
        // and its saved state truncates into a different number.
        // `parse_credits` reads the exponent back exactly.
        if completed >= 1e15 {
            format!("{completed:e}")
        } else {
            plain_number(&completed.to_string())
        }
    } else {
        "0".to_string()
    }
}

/// "Jan-2025" as a sortable month key; undated sorts oldest.
fn exam_month_key(month: &str) -> i32 {
    let mut parts = month.trim().split('-');
    let (Some(name), Some(year)) = (parts.next(), parts.next()) else {
        return i32::MIN;
    };
    let month = match name
        .trim()
        .get(..3)
        .unwrap_or_default()
        .to_uppercase()
        .as_str()
    {
        "JAN" => 1,
        "FEB" => 2,
        "MAR" => 3,
        "APR" => 4,
        "MAY" => 5,
        "JUN" => 6,
        "JUL" => 7,
        "AUG" => 8,
        "SEP" => 9,
        "OCT" => 10,
        "NOV" => 11,
        "DEC" => 12,
        _ => return i32::MIN,
    };
    year.trim()
        .parse::<i32>()
        .ok()
        .filter(|year| (0..=9999).contains(year))
        .map_or(i32::MIN, |year| year * 12 + month)
}

impl From<GradeHistoryData> for GradeHistory {
    fn from(data: GradeHistoryData) -> Self {
        let cgpa = &data.cgpa;
        let mix = [
            ("S", &cgpa.s_grades),
            ("A", &cgpa.a_grades),
            ("B", &cgpa.b_grades),
            ("C", &cgpa.c_grades),
            ("D", &cgpa.d_grades),
            ("E", &cgpa.e_grades),
            ("F", &cgpa.f_grades),
            ("N", &cgpa.n_grades),
        ]
        .into_iter()
        .map(|(grade, count)| GradeCount {
            grade: grade.to_string(),
            count: count.trim().parse().unwrap_or(0),
        })
        .filter(|count| count.count > 0)
        .collect();
        let mut filters = counts(data.records.iter().map(|record| record.grade.as_str()));
        // P comes after the others here.
        if let Some(at) = filters.iter().position(|count| count.grade == "P") {
            let pass = filters.remove(at);
            filters.push(pass);
        }
        let mut sessions: Vec<GradeSession> = Vec::new();
        let mut keys = HashSet::new();
        for record in &data.records {
            let month = record.exam_month.trim().to_string();
            let course = HistoryCourse::new(record, &mut keys);
            // "Jan-2026" and "jan-2026" are one session, not two
            // half-GPAs.
            match sessions
                .iter_mut()
                .find(|session| session.month.eq_ignore_ascii_case(&month))
            {
                Some(session) => session.courses.push(course),
                None => sessions.push(GradeSession {
                    label: if month.is_empty() {
                        "Other".to_string()
                    } else {
                        month.replace('-', " ")
                    },
                    short: short_session(&month),
                    gpa: None,
                    courses: vec![course],
                    month,
                }),
            }
        }
        for session in &mut sessions {
            session.gpa = session_gpa(data.records.iter().filter(|record| {
                record
                    .exam_month
                    .trim()
                    .eq_ignore_ascii_case(&session.month)
            }));
        }
        Self {
            updated_at: i64::try_from(data.update_time).unwrap_or(i64::MAX),
            name: data.student.name.trim().to_string(),
            reg_no: data.student.reg_no.trim().to_string(),
            cgpa: cgpa.cgpa.trim().to_string(),
            credits_earned: plain_number(&cgpa.credits_earned),
            credits_registered: plain_number(&cgpa.credits_registered),
            completed_credits: completed_credits(&data.records, &cgpa.credits_earned),
            mix,
            filters,
            course_count: data.records.len() as i32,
            sessions,
        }
    }
}

impl HistoryCourse {
    fn new(record: &GradeHistoryRecord, keys: &mut HashSet<String>) -> Self {
        let code = record.course_code.trim().to_string();
        // A blank code still needs a non-empty list key.
        let base = if code.is_empty() { "course" } else { &code };
        let mut key = base.to_string();
        let mut n = 1;
        while !keys.insert(key.clone()) {
            n += 1;
            key = format!("{base}.{n}");
        }
        Self {
            key,
            title: record.course_title.trim().to_string(),
            distribution: record.course_distribution.trim().to_string(),
            // "-4" is no credit count (not -4, not 4); a real 0 stays,
            // spelled "0" or "0 credits" alike.
            credits: parse_credits(&record.credits).or_else(|| {
                let text = record.credits.trim();
                let first = text.split_whitespace().next().unwrap_or_default();
                first
                    .parse::<f64>()
                    .ok()
                    .filter(|c| *c == 0.0 && !first.starts_with('-'))
                    .map(|_| 0.0)
            }),
            grade: record.grade.trim().to_uppercase(),
            // Attempts of the course's own type are re-registrations, not parts.
            components: record
                .attempts
                .iter()
                .filter(|attempt| {
                    !attempt
                        .course_type
                        .trim()
                        .eq_ignore_ascii_case(record.course_type.trim())
                })
                .map(|attempt| GradeComponent {
                    label: component_label(&attempt.course_type),
                    declared: attempt.result_declared.trim().to_string(),
                })
                .collect(),
            code,
        }
    }
}

fn component_label(kind: &str) -> String {
    match page_proto::course_type_label(kind).as_str() {
        "Theory" => "Theory component".to_string(),
        "Lab" => "Lab component".to_string(),
        "Project" => "Project component".to_string(),
        _ => kind.trim().to_string(),
    }
}

/// How many of each grade, S to F, N, P, then others in first-seen order;
/// blanks and "-" left out.
pub fn counts<'a>(grades: impl Iterator<Item = &'a str>) -> Vec<GradeCount> {
    let mut found: Vec<GradeCount> = Vec::new();
    for grade in grades {
        let grade = grade.trim().to_uppercase();
        if grade.is_empty() || grade == "-" {
            continue;
        }
        match found.iter_mut().find(|count| count.grade == grade) {
            Some(count) => count.count = count.count.saturating_add(1),
            None => found.push(GradeCount { grade, count: 1 }),
        }
    }
    let rank = |grade: &str| {
        ORDER
            .iter()
            .position(|g| *g == grade)
            .unwrap_or(ORDER.len())
    };
    // Stable: others keep their order.
    found.sort_by_key(|count| rank(&count.grade));
    found
}

/// Every number in `raw`, as written.
fn numbers(raw: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let bytes = raw.as_bytes();
    let digit = |at: usize| bytes.get(at).is_some_and(u8::is_ascii_digit);
    let mut at = 0;
    while at < bytes.len() {
        // A leading ".5" is 0.5, not 5: the dot hugging the digits
        // starts the number.
        let leading_dot = bytes.get(at) == Some(&b'.') && digit(at + 1);
        if !digit(at) && !leading_dot {
            at += 1;
            continue;
        }
        let start = at;
        if leading_dot {
            at += 1;
        }
        while digit(at) {
            at += 1;
        }
        if !leading_dot && bytes.get(at) == Some(&b'.') && digit(at + 1) {
            at += 1;
            while digit(at) {
                at += 1;
            }
        }
        found.extend(raw.get(start..at));
    }
    found
}

/// ">=83 and <88" → "83–88", ">=88" → "≥88", "<50" → "<50".
fn short_range(raw: &str) -> String {
    let range = raw.replace('#', "");
    let range = range.trim();
    let lower = range.to_lowercase();
    match numbers(range).as_slice() {
        // "<88 and >=83" names the same band as ">=83 and <88":
        // the low end reads first either way.
        [first, second, ..] => {
            let (a, b) = (
                first.parse::<f64>().unwrap_or(0.0),
                second.parse::<f64>().unwrap_or(0.0),
            );
            if a <= b {
                format!("{first}–{second}")
            } else {
                format!("{second}–{first}")
            }
        }
        [only]
            if range.starts_with("<=")
                || lower.starts_with("at most")
                || lower.starts_with("up to") =>
        {
            format!("≤{only}")
        }
        [only]
            if range.starts_with('<')
                || lower.starts_with("below")
                || lower.starts_with("under")
                || lower.starts_with("less than") =>
        {
            format!("<{only}")
        }
        // "above 83" is strictly over, not "≥83".
        [only]
            if (range.starts_with('>') && !range.starts_with(">="))
                || lower.starts_with("above")
                || lower.starts_with("over")
                || lower.starts_with("more than") =>
        {
            format!(">{only}")
        }
        [only] => format!("≥{only}"),
        _ => range.to_string(),
    }
}

/// "Jan-2025" → "Jan '25".
fn short_session(month: &str) -> String {
    let parts: Vec<&str> = month.trim().split('-').collect();
    match parts.as_slice() {
        [name, year] if year.len() == 4 && year.chars().all(|c| c.is_ascii_digit()) => {
            format!("{name} '{}", year.get(2..).unwrap_or_default())
        }
        _ => month.to_string(),
    }
}

/// "4" for whole numbers, else one decimal: "2.5". An exact half rounds
/// up, as Dart's `toStringAsFixed`.
fn one_decimal(value: f64) -> String {
    if !value.is_finite() {
        return String::new();
    }
    // Drift-scale sums stay bounded (as the app's credits/marks
    // labels do): the fixed form of 1e308 is a 309-digit label.
    if value.abs() >= 1e15 {
        return format!("{value:e}");
    }
    if value == value.round() {
        return format!("{value:.0}");
    }
    let tenths = value * 10.0;
    if tenths.fract().abs() == 0.5 && tenths / 10.0 == value {
        return format!("{:.1}", tenths.round() / 10.0);
    }
    format!("{value:.1}")
}

/// "10" for 10.0, "10.5", or the text when it is no number.
fn plain_number(raw: &str) -> String {
    match raw.trim().parse::<f64>() {
        // Bounded like `one_decimal`: a drift-scale credit total
        // ("1e308") must not expand into a 309-digit label.
        Ok(value) if value.is_finite() && value.abs() >= 1e15 => format!("{value:e}"),
        // "-0" is 0, not a negative credit total.
        Ok(value) if value.is_finite() && value == value.round() => {
            format!("{:.0}", value + 0.0)
        }
        Ok(value) if value.is_finite() => value.to_string(),
        _ => raw.trim().to_string(),
    }
}

/// ERP's cell as a number; none when empty or not one.
fn number(raw: &str) -> Option<f64> {
    raw.replace('%', "")
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
}

#[cfg(test)]
mod tests;
