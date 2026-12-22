//! Marks, read and fetched; [`vtop_analytics::marks`] builds the courses.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use tracing::info;
use vtop_analytics::marks::{Marks, note_posted};
use vtop_client::types::MarksData;

use crate::{Core, PAGES, traced, traced_sync};
use vmate_domain::policy::page_state::PageId;
use vmate_domain::policy::problem::CoreError;

pub(crate) const MARKS: &str = vtop_client::spec::MARKS.file;

/// When the app first saw each assessment posted (`<course key>/<title>` →
/// Unix seconds), next to the marks: `pages/<semester>/marks_seen.json`.
const SEEN: &str = "marks_seen.json";

/// Serialises the re-read/merge/write of `marks_seen.json` below: merging
/// alone still left a window where two overlapping fetches both re-read the
/// same copy and the later write dropped the other's first-seen times.
static SEEN_WRITE: Mutex<()> = Mutex::new(());

impl Core {
    /// `semester_id`'s cached marks (empty: the selected semester's).
    pub fn cached_marks(&self, flow: String, semester_id: String) -> Option<Marks> {
        traced_sync("cached_marks", &flow, || {
            Ok(self
                .read_page_in::<MarksData>(&semester_id, MARKS)
                .map(|data| {
                    let seen = self.read_page_in(&semester_id, SEEN).unwrap_or_default();
                    logged(Marks::new(data, &seen))
                }))
        })
        .ok()
        .flatten()
    }

    /// Fetches `semester_id`'s marks (empty: the selected semester's) and
    /// caches them, noting when each assessment first showed up.
    pub async fn fetch_marks(&self, flow: String, semester_id: String) -> Result<Marks, CoreError> {
        traced("fetch_marks", &flow, async {
            // Resolve the cache folder before fetching: the marks are cached
            // under this semester, so the seen-times must be filed (and read
            // back by `cached_marks`) in the same folder. Filing them under
            // the server-returned `data.semester_id` instead lost them when
            // it differed from the requested semester, and polluted that
            // other semester's seen-times with this one's assessments.
            let semester = self.semester_of(&semester_id)?;
            let data = self
                .fetch_in(PageId::Marks, &vtop_client::spec::MARKS, &semester)
                .await?;
            let path = format!("{PAGES}/{semester}/{SEEN}");
            let mut seen = self.read_kept(&path).unwrap_or_default();
            let added = note_posted(&data, &mut seen);
            // Merge with whatever landed while this fetch was in flight
            // instead of overwriting it: two overlapping fetches each
            // noted different assessments from the same snapshot, and the
            // later write silently dropped the other's first-seen times
            // (those assessments then looked newly posted again).
            let merged = {
                let _guard = SEEN_WRITE.lock().unwrap_or_else(PoisonError::into_inner);
                let on_disk: HashMap<String, i64> = self.read_kept(&path).unwrap_or_default();
                let merged = merge_seen(on_disk.clone(), seen);
                if added || merged != on_disk {
                    self.write(&path, &merged);
                }
                merged
            };
            Ok(logged(Marks::new(data, &merged)))
        })
        .await
    }
}

fn logged(marks: Marks) -> Marks {
    info!(
        courses = marks.courses.len(),
        assessments = marks
            .courses
            .iter()
            .map(|course| course.assessments.len())
            .sum::<usize>(),
        "marks"
    );
    marks
}

/// `seen` folded into the copy now on disk, earliest first-seen winning.
fn merge_seen(
    mut on_disk: HashMap<String, i64>,
    seen: HashMap<String, i64>,
) -> HashMap<String, i64> {
    for (id, at) in seen {
        on_disk
            .entry(id)
            .and_modify(|kept| *kept = (*kept).min(at))
            .or_insert(at);
    }
    on_disk
}

#[cfg(test)]
mod tests {
    use super::merge_seen;
    use std::collections::HashMap;

    #[test]
    fn merge_seen_keeps_both_writers_and_the_earliest_time() {
        let on_disk: HashMap<String, i64> =
            [("CSE/Quiz".into(), 200), ("CSE/CAT".into(), 300)].into();
        let seen: HashMap<String, i64> =
            [("CSE/Quiz".into(), 100), ("MAT/Quiz".into(), 400)].into();
        let merged = merge_seen(on_disk, seen);
        assert_eq!(merged.len(), 3);
        assert_eq!(merged["CSE/Quiz"], 100);
        assert_eq!(merged["CSE/CAT"], 300);
        assert_eq!(merged["MAT/Quiz"], 400);
    }
}
