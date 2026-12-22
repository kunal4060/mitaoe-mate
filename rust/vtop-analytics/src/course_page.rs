//! Ready-to-draw course page, section, lecture plan, and download link records. Zero I/O.

use std::collections::HashSet;
use std::fmt;

use vtop_proto::types::{
    CoursePageClass, CoursePageCourse, CoursePageCourses, CoursePageDetail, TimetableData,
};

use crate::records;

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct CoursePage {
    pub semester_id: String,
    /// Unix seconds.
    pub updated_at: i64,
    /// By code, in VTOP's order.
    pub groups: Vec<CourseGroup>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct CourseGroup {
    pub code: String,
    pub title: String,
    /// Theory, lab, project..., in VTOP's order.
    pub parts: Vec<CoursePart>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct CoursePart {
    pub id: String,
    pub code: String,
    pub title: String,
    /// "Theory", "Lab", "Project", "Soft skills", else VTOP's type.
    pub label: String,
    pub lab: bool,
}

/// One course part: its sections and the shown one's lecture plan.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct CourseView {
    /// Unix seconds; the older of the sections and the plan.
    pub updated_at: i64,
    pub course: CoursePart,
    pub sections: Vec<CourseSection>,
    /// The class id shown: the one asked for, else the student's, else the only one.
    pub selected: Option<String>,
    /// The selected section's plan.
    pub plan: Option<CoursePlan>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct CourseSection {
    pub class_id: String,
    pub faculty: String,
    pub school: String,
    pub slot: String,
    /// The student's own, by the timetable.
    pub mine: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct CoursePlan {
    pub class_id: String,
    pub syllabus_path: String,
    pub general_materials_path: String,
    pub all_materials_path: String,
    pub has_course_plan: bool,
    /// In VTOP's order (by date).
    pub lectures: Vec<Lecture>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct Lecture {
    pub serial: String,
    /// Days since 1970-01-01.
    pub day: Option<i32>,
    /// "TUE".
    pub weekday: String,
    pub topic: String,
    pub materials: Vec<Material>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct Material {
    /// "Material II" for VTOP's "Reference Material II".
    pub label: String,
    pub path: String,
}

/// A course page file or outing pass for DownloadManager. `url` (contains CSRF token) and `cookie`
/// are secrets and are redacted in `Debug`.
#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct FileLink {
    pub url: String,
    pub cookie: String,
    pub name: String,
    pub mime: Option<String>,
}

impl fmt::Debug for FileLink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FileLink")
            .field("name", &self.name)
            .field("mime", &self.mime)
            .finish_non_exhaustive()
    }
}

impl CourseView {
    pub fn add_plan(&mut self, detail: CoursePageDetail) {
        // A plan naming another class (a stale cache file, a VTOP
        // response for the wrong section) is not the selected
        // section's plan; showing its lectures under this section
        // would mislead. A blank class id names nothing either way.
        let named = detail.class.class_id.trim();
        // With nothing selected there is no section this plan is
        // "the selected section's" plan for; attaching a named one
        // would show its lectures under no (or a later-picked) section.
        if !named.is_empty()
            && self
                .selected
                .as_deref()
                .is_none_or(|selected| selected.trim() != named)
        {
            return;
        }
        self.updated_at = self
            .updated_at
            .min(i64::try_from(detail.update_time).unwrap_or(i64::MAX));
        // Paths and ids trimmed like every other VTOP cell here:
        // a padded download path is a broken link, and a padded
        // class id never equals the selected one downstream.
        self.plan = Some(CoursePlan {
            class_id: detail.class.class_id.trim().to_string(),
            syllabus_path: detail.syllabus_path.trim().to_string(),
            general_materials_path: detail.general_materials_path.trim().to_string(),
            all_materials_path: detail.all_materials_path.trim().to_string(),
            has_course_plan: detail.has_course_plan,
            lectures: detail
                .lectures
                .into_iter()
                .map(|lecture| Lecture {
                    day: records::epoch_day(&lecture.date),
                    serial: lecture.serial.trim().to_string(),
                    weekday: lecture.day.trim().to_string(),
                    topic: lecture.topic.trim().to_string(),
                    materials: lecture
                        .materials
                        .into_iter()
                        .map(|material| Material {
                            label: material_label(&material.label),
                            path: material.path.trim().to_string(),
                        })
                        .collect(),
                })
                .collect(),
        });
    }
}

impl From<CoursePageCourses> for CoursePage {
    fn from(data: CoursePageCourses) -> Self {
        let mut groups: Vec<CourseGroup> = Vec::new();
        for course in data.courses {
            let part = CoursePart::from(course);
            // A blank code identifies nothing: blank-coded courses are
            // each their own group, not one merged pseudo-course.
            match groups
                .iter_mut()
                .find(|group| !part.code.is_empty() && group.code.eq_ignore_ascii_case(&part.code))
            {
                Some(group) => {
                    // A first part with a blank title must not leave
                    // the group untitled when a later part is named.
                    if group.title.is_empty() {
                        group.title = part.title.clone();
                    }
                    group.parts.push(part);
                }
                None => groups.push(CourseGroup {
                    code: part.code.clone(),
                    title: part.title.clone(),
                    parts: vec![part],
                }),
            }
        }
        Self {
            semester_id: data.semester_id.trim().to_string(),
            updated_at: i64::try_from(data.update_time).unwrap_or(i64::MAX),
            groups,
        }
    }
}

impl From<CoursePageCourse> for CoursePart {
    fn from(course: CoursePageCourse) -> Self {
        Self {
            label: vtop_proto::course_type_label(&course.course_type),
            lab: is_lab(&course.course_type),
            id: course.id.trim().to_string(),
            code: course.code.trim().to_string(),
            title: course.title.trim().to_string(),
        }
    }
}

pub fn is_lab(kind: &str) -> bool {
    vtop_proto::classify_course_type(kind) == vtop_proto::CourseTypeKind::Lab
}

/// "Reference Material II" → "Material II".
fn material_label(label: &str) -> String {
    let label = label.trim();
    match label.get(..10) {
        Some(head) if head.eq_ignore_ascii_case("reference ") => {
            label.get(10..).unwrap_or_default().trim().to_string()
        }
        _ => label.to_string(),
    }
}

/// A faculty name without VTOP's " - SCHOOL" suffix, normalised.
fn faculty_norm(value: &str) -> String {
    norm(value.split(" - ").next().unwrap_or_default())
}

fn norm(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// "A1/TA1", "A2+TA2" → {a1, ta1}.
fn slot_tokens(value: &str) -> HashSet<String> {
    value
        .to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_string)
        .collect()
}

/// The class the student attends, judged from the timetable: same course
/// code and faculty, and when the faculty teaches several sections, the one
/// sharing a slot. None when the timetable does not settle it.
pub fn my_class<'a>(
    classes: &'a [CoursePageClass],
    timetable: Option<&TimetableData>,
) -> Option<&'a CoursePageClass> {
    let (timetable, first) = (timetable?, classes.first()?);
    // A blank code would match every blank-coded timetable slot.
    if first.course_code.trim().is_empty() {
        return None;
    }
    let mine: Vec<_> = timetable
        .slots
        .iter()
        .filter(|slot| {
            slot.course_code
                .trim()
                .eq_ignore_ascii_case(first.course_code.trim())
        })
        .collect();
    if mine.is_empty() {
        return None;
    }
    let faculty: HashSet<String> = mine
        .iter()
        .map(|slot| faculty_norm(&slot.faculty))
        .filter(|name| !name.is_empty())
        .collect();
    let slots: HashSet<String> = mine
        .iter()
        .flat_map(|slot| slot_tokens(&slot.slot))
        .collect();
    // Only sections of this course, taught by the timetable's faculty.
    // Falling back to slot alone when no faculty matches can pick a
    // different teacher's section that merely shares the slot; the
    // doc's contract is same code and faculty, else unsettled.
    let by_faculty: Vec<_> = classes
        .iter()
        .filter(|class| {
            class
                .course_code
                .trim()
                .eq_ignore_ascii_case(first.course_code.trim())
                && faculty.contains(&faculty_norm(&class.faculty))
        })
        .collect();
    if let [only] = by_faculty.as_slice() {
        return Some(only);
    }
    let by_slot: Vec<_> = by_faculty
        .into_iter()
        .filter(|class| !slot_tokens(&class.slot).is_disjoint(&slots))
        .collect();
    match by_slot.as_slice() {
        [only] => Some(only),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
