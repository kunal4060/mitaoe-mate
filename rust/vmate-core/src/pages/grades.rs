//! Grades and the grade history, read and fetched; [`vtop_analytics::grades_plan`] builds
//! the records and does the GPA arithmetic.

use tracing::info;
use vtop_analytics::grades_plan::{GradeDetails, GradeHistory, Grades, PlanCourse, plan_courses};
use vtop_client::spec;
use vtop_client::types::{
    GradeDetailsData, GradeHistoryData, GradeViewData, SemesterData, TimetableData,
};

use crate::{Core, PAGES, SEMESTERS, TIMETABLE, plain_semester_id, traced, traced_sync};
use vmate_domain::policy::page_state::PageId;
use vmate_domain::policy::problem::CoreError;

pub(crate) const GRADES: &str = spec::GRADES.file;

/// One course's breakdown: `pages/<semester>/grade_details/<course id>.json`.
const DETAILS: &str = spec::GRADE_DETAILS.file;

/// Not per semester: `pages/grade_history.json`.
const HISTORY: &str = spec::GRADE_HISTORY.file;

impl Core {
    /// `semester_id`'s cached grades. With an empty id, defaults to the second-to-last
    /// semester chronologically (falling back to the only semester when there is just one).
    pub fn cached_grades(&self, flow: String, semester_id: String) -> Option<Grades> {
        traced_sync("cached_grades", &flow, || {
            let semester = self.grade_semester(&semester_id)?;
            Ok(self.cached_grade_view(&semester).map(logged))
        })
        .ok()
        .flatten()
    }

    /// Fetches `semester_id`'s grades and caches them. With an empty id, defaults to the
    /// second-to-last semester chronologically (falling back to the only semester when there
    /// is just one).
    pub async fn fetch_grades(
        &self,
        flow: String,
        semester_id: String,
    ) -> Result<Grades, CoreError> {
        traced("fetch_grades", &flow, async {
            let semester = self.grade_semester(&semester_id)?;
            let grades = self.fetch_grade_view(&semester).await?;
            Ok(logged(grades))
        })
        .await
    }

    /// The cached breakdown of `course_id` in `semester_id`'s grades.
    pub fn cached_grade_details(
        &self,
        flow: String,
        semester_id: String,
        course_id: String,
    ) -> Option<GradeDetails> {
        traced_sync("cached_grade_details", &flow, || {
            let (_, path) = self.details_path(&semester_id, &course_id)?;
            Ok(self
                .read_kept::<GradeDetailsData>(&path)
                .map(GradeDetails::from))
        })
        .ok()
        .flatten()
    }

    /// Fetches the breakdown of `course_id` (in `semester_id`'s cached
    /// grades) and caches it.
    pub async fn fetch_grade_details(
        &self,
        flow: String,
        semester_id: String,
        course_id: String,
    ) -> Result<GradeDetails, CoreError> {
        traced("fetch_grade_details", &flow, async {
            let (semester, path) = self.details_path(&semester_id, &course_id)?;
            let data = self
                .saved(
                    &spec::GRADE_DETAILS,
                    Some(&semester),
                    &[("course_id", &course_id)],
                    Some(path),
                )
                .await?;
            let details = GradeDetails::from(data);
            info!(
                cutoffs = details.cutoffs.len(),
                sections = details.sections.len(),
                placeholder = details.placeholder,
                "grade details"
            );
            Ok(details)
        })
        .await
    }

    /// The cached grade history (not per semester).
    pub fn cached_grade_history(&self, flow: String) -> Option<GradeHistory> {
        traced_sync("cached_grade_history", &flow, || {
            Ok(self
                .read_kept::<GradeHistoryData>(&format!("{PAGES}/{HISTORY}"))
                .map(|data| logged_history(GradeHistory::from(data))))
        })
        .ok()
        .flatten()
    }

    /// Fetches the grade history and caches it.
    pub async fn fetch_grade_history(&self, flow: String) -> Result<GradeHistory, CoreError> {
        traced("fetch_grade_history", &flow, async {
            let path = format!("{PAGES}/{HISTORY}");
            let data = self
                .saved(&spec::GRADE_HISTORY, None, &[], Some(path))
                .await?;
            Ok(logged_history(GradeHistory::from(data)))
        })
        .await
    }

    /// The picked semester's courses from the cached timetable, for the
    /// planner; empty without one. No network.
    pub fn planner_courses(&self, flow: String) -> Vec<PlanCourse> {
        traced_sync("planner_courses", &flow, || {
            let courses = self
                .read_page::<TimetableData>(TIMETABLE)
                .map_or_default(|data| plan_courses(&data));
            info!(courses = courses.len(), "planner courses");
            Ok(courses)
        })
        .unwrap_or_default()
    }
}

impl Core {
    /// The semester to show for `requested`: `requested` when given, otherwise the
    /// second-to-last semester chronologically (index 1 in VTOP's newest-first list),
    /// falling back to the only semester when there is just one.
    fn grade_semester(&self, requested: &str) -> Result<String, CoreError> {
        let list = self
            .read_kept::<SemesterData>(SEMESTERS)
            .ok_or(CoreError::SemesterNeeded)?;
        if !requested.is_empty() {
            return self.semester_of(requested);
        }
        let picked = self.pick(&list).ok_or(CoreError::SemesterNeeded)?;
        // The default names a cache folder too: a traversal id in the list
        // falls back to the (plain-checked) pick instead of a path.
        Ok(default_grade_semester(&list)
            .filter(|id| plain_semester_id(id))
            .map_or(picked, str::to_owned))
    }

    fn cached_grade_view(&self, semester: &str) -> Option<Grades> {
        self.read_kept::<GradeViewData>(&format!("{PAGES}/{semester}/{GRADES}"))
            .map(|data| Grades::new(data, semester))
    }

    /// `semester` (one VTOP lists) fetched and cached.
    async fn fetch_grade_view(&self, semester: &str) -> Result<Grades, CoreError> {
        let path = format!("{PAGES}/{semester}/{GRADES}");
        let data = self
            .saved_as(
                Some(self.run_key(PageId::Grades, semester)),
                &spec::GRADES,
                Some(semester),
                &[],
                Some(path),
            )
            .await?;
        Ok(Grades::new(data, semester))
    }

    /// The breakdown's cache file and the semester it belongs to, named
    /// from the course found in that semester's cached grades, never from
    /// the caller's text alone. An empty `semester` resolves to the same
    /// default [`Self::cached_grades`] shows (the resolved id was computed
    /// and discarded, so an empty id always failed here).
    fn details_path(&self, semester: &str, course_id: &str) -> Result<(String, String), CoreError> {
        let semester = self.grade_semester(semester)?;
        let known = !course_id.is_empty()
            && self
                .cached_grade_view(&semester)
                .is_some_and(|grades| grades.courses.iter().any(|c| c.course_id == course_id));
        if !known {
            return Err(CoreError::Other {
                reason: "Grade breakdown isn't available for this course.".into(),
            });
        }
        let path = format!(
            "{PAGES}/{semester}/{DETAILS}/{}.json",
            details_file(course_id)
        );
        Ok((semester, path))
    }
}

/// A course id as one cache filename, injectively for ordinary ids: plain
/// ids (the usual alphanumeric form) pass through unchanged, `_` doubles,
/// and every other byte becomes `_XX` hex (very long ids are hashed,
/// below). Replacing `/`, `\` and `.` all with `_` let two distinct course
/// ids (e.g. `A.B` and `A_B`) share one cache file, so one course could be
/// shown the other's breakdown.
fn details_file(course_id: &str) -> String {
    let mut file = String::with_capacity(course_id.len());
    for byte in course_id.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' => file.push(byte as char),
            b'_' => file.push_str("__"),
            _ => file.push_str(&format!("_{byte:02X}")),
        }
    }
    if file.len() <= 200 {
        return file;
    }
    // A very long (or heavily escaped) id encoded past the filesystem's
    // per-name limit: the cache write failed silently every time, so the
    // breakdown was refetched forever and never read back. Hash the whole
    // id instead. The `_h` prefix cannot be an encoded short id (`_` there
    // is only ever followed by `_` or a hex digit), so the two namespaces
    // never collide; length plus two FNV-1a passes (forward and reversed)
    // keep distinct long ids in distinct files.
    let hash = |seed: u64, bytes: &[u8]| {
        bytes.iter().fold(seed, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
        })
    };
    let bytes = course_id.as_bytes();
    let reversed: Vec<u8> = bytes.iter().rev().copied().collect();
    format!(
        "_h{}-{:016x}{:016x}",
        course_id.len(),
        hash(0xcbf2_9ce4_8422_2325, bytes),
        hash(0x8422_2325_cbf2_9ce4, &reversed)
    )
}

/// Second-to-last semester chronologically (index 1 in VTOP's newest-first list),
/// falling back to the only semester when there is just one.
fn default_grade_semester(list: &SemesterData) -> Option<&str> {
    list.semesters
        .get(1)
        .or_else(|| list.semesters.first())
        .map(|semester| semester.id.as_str())
}

fn logged(grades: Grades) -> Grades {
    info!(semester = %grades.semester_id, courses = grades.courses.len(), "grades");
    grades
}

/// Counts only: never the name or number.
fn logged_history(history: GradeHistory) -> GradeHistory {
    info!(
        courses = history.course_count,
        sessions = history.sessions.len(),
        "grade history"
    );
    history
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use vtop_client::types::{SemesterData, SemesterInfo};

    use super::{GRADES, default_grade_semester, details_file};
    use crate::{Core, PAGES, SEMESTERS};

    static SEQ: AtomicUsize = AtomicUsize::new(0);

    fn temp_dir(name: &str) -> PathBuf {
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "vmate-core-grades-{name}-{}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_grades(dir: &std::path::Path, semester: &str, code: &str) {
        let folder = dir.join(PAGES).join(semester);
        fs::create_dir_all(&folder).unwrap();
        let json = format!(
            r#"{{"courses":[{{"serial":"1","course_code":"{code}","course_title":"Course","course_type":"ETH","credits":"3.0","grade":"A","grand_total":"85","grading_type":"RG","course_id":"{semester}001"}}],"semesters":[],"semester_id":"{semester}","update_time":1}}"#
        );
        fs::write(folder.join(GRADES), json).unwrap();
    }

    #[test]
    fn default_grade_semester_picks_second_to_last_and_falls_back_for_single() {
        let sem = |id: &str| SemesterInfo {
            id: id.into(),
            name: id.into(),
        };
        let empty = SemesterData {
            semesters: vec![],
            update_time: 1,
        };
        assert_eq!(default_grade_semester(&empty), None);

        let one = SemesterData {
            semesters: vec![sem("AP2026271")],
            update_time: 1,
        };
        assert_eq!(default_grade_semester(&one), Some("AP2026271"));

        let two = SemesterData {
            semesters: vec![sem("AP2026272"), sem("AP2025264")],
            update_time: 1,
        };
        assert_eq!(default_grade_semester(&two), Some("AP2025264"));

        let three = SemesterData {
            semesters: vec![sem("AP2026271"), sem("AP2025264"), sem("AP2025261")],
            update_time: 1,
        };
        assert_eq!(default_grade_semester(&three), Some("AP2025264"));
    }

    #[test]
    fn cached_grades_defaults_to_second_to_last_regardless_of_global_pick() {
        let dir = temp_dir("multi");
        let list = r#"{"semesters":[{"id":"AP2026271","name":"Fall Semester 2026-27"},{"id":"AP2025264","name":"Winter Semester 2025-26"},{"id":"AP2025261","name":"Fall Semester 2025-26"}],"update_time":1}"#;
        fs::write(dir.join(SEMESTERS), list).unwrap();
        write_grades(&dir, "AP2026271", "CURR1001");
        write_grades(&dir, "AP2025264", "PREV2001");
        write_grades(&dir, "AP2025261", "OLD3001");

        let core = Core::for_test(&dir);

        // No global semester picked yet: refuses default grades.
        assert!(core.cached_grades("f".into(), String::new()).is_none());

        // Regardless of which semester is picked globally, default grades is the second-to-last.
        for picked in ["AP2026271", "AP2025264", "AP2025261"] {
            core.select_semester("f".into(), picked.into()).unwrap();
            let grades = core.cached_grades("f".into(), String::new()).unwrap();
            assert_eq!(grades.semester_id, "AP2025264", "picked={picked}");
            assert_eq!(grades.courses[0].code, "PREV2001", "picked={picked}");
        }

        // Explicit semester id still returns that exact semester.
        let explicit = core.cached_grades("f".into(), "AP2026271".into()).unwrap();
        assert_eq!(explicit.semester_id, "AP2026271");
        assert_eq!(explicit.courses[0].code, "CURR1001");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cached_grades_falls_back_to_only_semester_when_just_one() {
        let dir = temp_dir("single");
        let list =
            r#"{"semesters":[{"id":"AP2026271","name":"Fall Semester 2026-27"}],"update_time":1}"#;
        fs::write(dir.join(SEMESTERS), list).unwrap();
        write_grades(&dir, "AP2026271", "ONLY1001");

        let core = Core::for_test(&dir);
        core.select_semester("f".into(), "AP2026271".into())
            .unwrap();

        let grades = core.cached_grades("f".into(), String::new()).unwrap();
        assert_eq!(grades.semester_id, "AP2026271");
        assert_eq!(grades.courses[0].code, "ONLY1001");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn details_path_resolves_empty_semester_to_the_default() {
        let dir = temp_dir("details-default");
        let list = r#"{"semesters":[{"id":"AP2026271","name":"Fall"},{"id":"AP2025264","name":"Winter"}],"update_time":1}"#;
        fs::write(dir.join(SEMESTERS), list).unwrap();
        write_grades(&dir, "AP2025264", "PREV2001");
        let core = Core::for_test(&dir);
        core.select_semester("f".into(), "AP2026271".into())
            .unwrap();
        let (semester, path) = core.details_path("", "AP2025264001").unwrap();
        assert_eq!(semester, "AP2025264");
        assert!(path.starts_with("pages/AP2025264/"), "{path}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn details_file_never_collides_distinct_course_ids() {
        // Plain ids keep their historical cache filename.
        assert_eq!(details_file("AP2025264001"), "AP2025264001");
        let ids = ["A.B", "A_B", "A/B", "A\\B", "A_2E", "A__B", "..", "_", "__"];
        let files: std::collections::HashSet<String> =
            ids.iter().map(|id| details_file(id)).collect();
        assert_eq!(files.len(), ids.len(), "{files:?}");
        assert!(files.iter().all(|f| !f.contains(['/', '\\', '.'])));
    }

    #[test]
    fn details_file_bounds_very_long_course_ids() {
        let long_a = format!("{}A", "X".repeat(300));
        let long_b = format!("{}B", "X".repeat(300));
        let (a, b) = (details_file(&long_a), details_file(&long_b));
        assert_ne!(a, b);
        assert!(a.len() <= 200 && b.len() <= 200, "{a} {b}");
        assert!(!a.contains(['/', '\\', '.']));
        // The hashed namespace never collides with an encoded short id.
        assert_ne!(details_file(&format!("_h{}-x", long_a.len())), a);
    }

    #[test]
    fn traversal_semester_id_cannot_be_selected() {
        let dir = temp_dir("traversal");
        let list = r#"{"semesters":[{"id":"../outside","name":"Evil"}],"update_time":1}"#;
        fs::write(dir.join(SEMESTERS), list).unwrap();
        let core = Core::for_test(&dir);
        assert!(
            core.select_semester("f".into(), "../outside".into())
                .is_err()
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
