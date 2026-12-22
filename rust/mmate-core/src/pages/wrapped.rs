//! Semester Wrapped: reads the selected semester's cached pages for
//! [`erp_analytics::wrapped::build`]. Logs say which facts exist, never their values.

use std::collections::HashMap;

use erp_analytics::calendar::SemesterCalendar;
use erp_analytics::marks::{Assessment, Marks, MarksCourse, ScoreBand};
use erp_analytics::records::ClassKind;
use erp_analytics::wrapped::{
    WrappedInputs, WrappedReport, WrappedStale, build, previous_semester, wrapped_stale,
};
use page_client::types::{AcademicCalendarData, AttendanceData, SemesterData, TimetableData};
use tracing::info;

use crate::{CALENDAR, Core, SEMESTERS, TIMETABLE, traced, traced_sync};
use mmate_domain::policy::problem::CoreError;
use mmate_domain::policy::settings_rows::TunableKey;

impl Core {
    /// The selected semester's story; none until its classes are over (today after the last
    /// instructional day) or without a calendar. No network.
    pub fn cached_wrapped(&self, flow: String) -> Option<WrappedReport> {
        traced_sync("cached_wrapped", &flow, || {
            Ok(self.wrapped(&flow, self.ist_now().0))
        })
        .ok()
        .flatten()
    }

    /// Whether the results envelope is stale for the story: not
    /// saved, or saved while the story lacks grades and older than
    /// [`TunableKey::WrappedRefetch`]. One envelope is both the
    /// grades and their history (the per-semester summaries), so
    /// both stale flags read its stamp; `semester_id` no longer
    /// selects anything (the envelope files under the stored
    /// current term) and stays only for the FFI shape.
    pub fn wrapped_stale(&self, flow: String, _semester_id: String) -> WrappedStale {
        let max_age = i64::from(self.settings().tunable(TunableKey::WrappedRefetch)) * 3600;
        let now = self.shared.runtime.clock().now_ms() / 1000;
        let report = self.cached_wrapped(flow.clone());
        let results_at = self
            .cached_results(flow)
            .map(|r| i64::try_from(r.fetched_at_unix).unwrap_or(i64::MAX));
        wrapped_stale(results_at, results_at, report.as_ref(), now, max_age)
    }

    /// The next older semester's attendance has no clean source:
    /// the bridge envelope is filed under the stored current term
    /// only, and the legacy page fetch is gone with the attendance
    /// swap. Nothing is fetched; the comparison slide stays out
    /// (its GPA half recomputed from the legacy grade history,
    /// whose grade-point scale is unverified for MITAOE).
    pub async fn fetch_wrapped_previous(&self, flow: String) -> Result<(), CoreError> {
        traced("fetch_wrapped_previous", &flow, async {
            info!("no clean previous-semester attendance source");
            Ok(())
        })
        .await
    }
}

impl Core {
    fn wrapped(&self, flow: &str, today: i32) -> Option<WrappedReport> {
        let list = self.read_kept::<SemesterData>(SEMESTERS)?;
        let semester_id = self.pick(&list)?;
        let calendar = self.read_page::<AcademicCalendarData>(CALENDAR)?;
        let semester = SemesterCalendar::of(&calendar);
        let (Some(_first_day), Some(last_day)) =
            (semester.first_class_day(), semester.last_class_day())
        else {
            info!("no class days in the calendar");
            return None;
        };
        // Clean bridge record in the legacy shape Wrapped reads
        // (see `legacy_attendance`); absent without a stored
        // current term's envelope, never the legacy page cache.
        // Class-by-class histories have no bridge record yet, so
        // the history-gated slides do not fire.
        let attendance = self
            .cached_attendance(flow.to_string())
            .map(|record| legacy_attendance(record, &semester_id));
        let histories: HashMap<String, Vec<erp_analytics::records::AttendedClass>> = HashMap::new();
        let timetable = self.read_page::<TimetableData>(TIMETABLE);
        // Results are display-only printed figures: Wrapped's
        // grades/CGPA slides recompute GPA from the legacy grade
        // history on a grade-point scale unverified for MITAOE, so
        // they stay out rather than inventing a scale. The legacy
        // grades/history caches are never read here.
        let grade_history: Option<erp_analytics::grades_plan::GradeHistory> = None;
        let own_grades: Option<erp_analytics::grades_plan::Grades> = None;
        let previous = previous_semester(&list, &semester_id);
        // No clean previous-semester attendance (see
        // `fetch_wrapped_previous`).
        let previous_attendance: Option<AttendanceData> = None;
        // Clean bridge record in the legacy groups shape Wrapped
        // reads (see `now::exam_groups`); absent without a stored
        // current term's envelope, never the legacy page cache.
        let exams =
            self.cached_exams(flow.to_string())
                .map(|schedule| erp_analytics::exams::Exams {
                    semester_id: semester_id.clone(),
                    updated_at: i64::try_from(schedule.fetched_at_unix).unwrap_or(i64::MAX),
                    groups: crate::now::exam_groups(schedule),
                    opens: 0,
                });
        // Clean bridge record in the legacy marks shape Wrapped
        // reads (see `legacy_marks`); absent without a stored
        // current term's envelope, never the legacy page cache.
        let marks = self
            .cached_marks(flow.to_string())
            .map(|record| legacy_marks(record, &semester_id));
        // The tape's seed: the student and semester, so it plays the same every time.
        let regno = self.saved_regno().unwrap_or_default();
        let semester_name = list
            .semesters
            .iter()
            .find(|semester| semester.id == semester_id)
            .map_or("", |semester| semester.name.as_str());
        let Some(report) = build(&WrappedInputs {
            semester_id: &semester_id,
            semester_name,
            today,
            regno: &regno,
            calendar: &calendar,
            attendance: attendance.as_ref(),
            histories: &histories,
            timetable: timetable.as_ref(),
            grade_history: grade_history.as_ref(),
            own_grades: own_grades.as_ref(),
            previous_semester_name: previous.as_ref().map(|(_, name)| name.as_str()),
            previous_attendance: previous_attendance.as_ref(),
            exams: exams.as_ref(),
            marks: marks.as_ref(),
        }) else {
            info!(
                days_left = last_day.saturating_add(1).saturating_sub(today),
                "classes not over"
            );
            return None;
        };
        info!(
            courses = report.courses,
            classes = histories.values().map(Vec::len).sum::<usize>(),
            attendance = report.attendance.is_some(),
            mosaic = report.mosaic.is_some(),
            arc = report.arc.is_some(),
            on_duty = report.on_duty.is_some(),
            streak = report.streak.is_some(),
            comeback = report.comeback.is_some(),
            close_call = report.close_call.is_some(),
            traps = report.traps.is_some(),
            ffcs = report.ffcs.is_some(),
            habits = report.habits.is_some(),
            day_half = report.day_half.is_some(),
            time = report.time.is_some(),
            places = report.places.is_some(),
            marks = report.marks.is_some(),
            full_marks = report.full_marks.is_some(),
            assessments = report.assessments.is_some(),
            exams = report.exams.is_some(),
            crunch = report.crunch.is_some(),
            grades = report.grades.is_some(),
            cgpa = report.cgpa.is_some(),
            degree = report.degree.is_some(),
            roi = report.roi.is_some(),
            mixtape = report.mixtape.is_some(),
            previous = report.previous.is_some(),
            traits = report.traits.len(),
            "wrapped"
        );
        Some(report)
    }
}

/// The clean attendance record as the legacy [`AttendanceData`]
/// Wrapped reads. Only fields the bridge record actually carries
/// are filled: no category, debar status or course id exists on
/// the clean record, so those stay empty/`-` rather than invented,
/// and the percent is the ERP-printed one verbatim (absent stays
/// absent). `semester_id` is the selected semester the envelope
/// was read under, as Wrapped's own-semester check expects.
fn legacy_attendance(
    record: crate::erp_bridge::ErpAttendance,
    semester_id: &str,
) -> AttendanceData {
    AttendanceData {
        records: record
            .courses
            .into_iter()
            .enumerate()
            .map(|(index, course)| page_client::types::AttendanceRecord {
                serial: (index + 1).to_string(),
                category: String::new(),
                course_name: course.course_name,
                course_code: course.course_code,
                course_type: course.course_type,
                faculty_detail: course.faculty_name.unwrap_or_default(),
                classes_attended: course.classes_present.to_string(),
                total_classes: course.classes_total.to_string(),
                attendance_percentage: course
                    .erp_percent
                    .map(|percent| format!("{percent}%"))
                    .unwrap_or_default(),
                attendence_fat_cat: String::new(),
                debar_status: "-".into(),
                course_id: String::new(),
            })
            .collect(),
        semester_id: semester_id.to_string(),
        update_time: record.fetched_at_unix,
    }
}

/// The clean internal-marks record as the analytics [`Marks`]
/// Wrapped reads. The bridge record prints obtained only (maxima
/// only from a detail popup) and carries no weightage, faculty or
/// slot: those fields stay empty/zero rather than invented, so
/// Wrapped's weightage-gated slides simply do not fire. The
/// theory/lab kind follows the exams swap's rule (code suffix `L`
/// is the only printed kind signal).
fn legacy_marks(record: crate::erp_bridge::ErpInternalMarks, semester_id: &str) -> Marks {
    Marks {
        semester_id: semester_id.to_string(),
        updated_at: i64::try_from(record.fetched_at_unix).unwrap_or(i64::MAX),
        courses: record
            .courses
            .into_iter()
            .map(|course| {
                let kind = if course.course_code.ends_with('L') {
                    ClassKind::Lab
                } else {
                    ClassKind::Theory
                };
                MarksCourse {
                    key: format!(
                        "{}.{}",
                        course.course_code,
                        if kind == ClassKind::Lab {
                            "lab"
                        } else {
                            "theory"
                        }
                    ),
                    name: course
                        .course_name
                        .clone()
                        .unwrap_or_else(|| course.course_code.clone()),
                    code: course.course_code,
                    kind,
                    is_project: false,
                    course_type: String::new(),
                    faculty: String::new(),
                    slot: String::new(),
                    assessments: course
                        .components
                        .into_iter()
                        .map(|component| {
                            let scored = component.obtained.map(f64::from);
                            let max = component.max.map(f64::from).unwrap_or(0.0);
                            let percent = scored
                                .filter(|_| max > 0.0)
                                .map(|scored| scored / max * 100.0)
                                .filter(|percent| percent.is_finite());
                            Assessment {
                                title: component.assessment_type,
                                scored,
                                max,
                                weightage: None,
                                weighted: None,
                                reported_weighted: None,
                                percent,
                                band: ScoreBand::of(percent),
                                status: if component.is_declared {
                                    "Declared".into()
                                } else {
                                    "Not declared".into()
                                },
                                remark: None,
                                reevaluation: false,
                                posted_at: None,
                            }
                        })
                        .collect(),
                    weighted: course.obtained_total.map(f64::from).unwrap_or(0.0),
                    max_weighted: 0.0,
                    percent: course.percent_of_declared_max.map(f64::from),
                    band: ScoreBand::of(course.percent_of_declared_max.map(f64::from)),
                    latest: None,
                }
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests;
