//! The exam schedule, read and fetched; [`vtop_analytics::exams`] builds the groups.

use tracing::info;
use vtop_analytics::exams::Exams;
use vtop_client::types::ExamScheduleData;

use crate::{Core, traced, traced_sync};
use vmate_domain::policy::page_state::PageId;
use vmate_domain::policy::problem::CoreError;

pub(crate) const EXAMS: &str = vtop_client::spec::EXAM_SCHEDULE.file;

impl Core {
    /// `semester_id`'s cached exam schedule (empty: the selected semester's).
    pub fn cached_exams(&self, flow: String, semester_id: String) -> Option<Exams> {
        traced_sync("cached_exams", &flow, || {
            // A misfiled/restored copy stamped for another semester is
            // not this semester's schedule, however it got into the folder.
            let wanted = self.semester_of(&semester_id).ok();
            Ok(self
                .read_page_in::<ExamScheduleData>(&semester_id, EXAMS)
                .filter(|data| {
                    data.semester_id.is_empty()
                        || wanted.as_deref() == Some(data.semester_id.as_str())
                })
                .map(|data| logged(Exams::new(data, self.ist_now()))))
        })
        .ok()
        .flatten()
    }

    /// Fetches `semester_id`'s exam schedule (empty: the selected
    /// semester's) and caches it; the timetable's days read their papers
    /// from the selected one's copy.
    pub async fn fetch_exams(&self, flow: String, semester_id: String) -> Result<Exams, CoreError> {
        traced("fetch_exams", &flow, async {
            // The selected semester queues under "" however it was named
            // (the screen's watch item, and `fetch_in`'s empty form):
            // naming it explicitly must join that run, not start a second
            // fetch of the same schedule racing the first one's write.
            let requested = semester_id.clone();
            let semester_id = if self.selected_semester().as_deref() == Some(semester_id.as_str()) {
                ""
            } else {
                &semester_id
            };
            let mut data = self
                .fetch_in(
                    PageId::Exams,
                    &vtop_client::spec::EXAM_SCHEDULE,
                    semester_id,
                )
                .await?;
            // The pick changed between the normalisation above and the
            // fetch resolving "": that copy is the new pick's, not the
            // semester explicitly asked for. Fetch the asked one by name.
            if !requested.is_empty()
                && !data.semester_id.is_empty()
                && data.semester_id != requested
            {
                data = self
                    .fetch_in(
                        PageId::Exams,
                        &vtop_client::spec::EXAM_SCHEDULE,
                        &requested,
                    )
                    .await?;
            }
            Ok(logged(Exams::new(data, self.ist_now())))
        })
        .await
    }
}

fn logged(exams: Exams) -> Exams {
    info!(
        groups = exams.groups.len(),
        papers = exams
            .groups
            .iter()
            .map(|group| group.papers.len())
            .sum::<usize>(),
        opens = exams.opens,
        "exams"
    );
    exams
}
