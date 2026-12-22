//! The academic calendar, read and fetched; [`vtop_analytics::calendar`] builds the months.

use tracing::{Instrument, Span, info};
use vtop_analytics::calendar::{AcademicCalendar, SemesterCalendar};
use vtop_client::VtopError;
use vtop_client::dates::civil_date;
use vtop_client::spec;
use vtop_client::types::AcademicCalendarData;

use crate::{CALENDAR, Core, PAGES, traced, traced_sync, transport};
use vmate_domain::client_config::page_scope;
use vmate_domain::policy::page_state::PageId;
use vmate_domain::policy::problem::CoreError;

impl Core {
    /// `semester_id`'s cached academic calendar (empty: the selected
    /// semester's) as months, as of today in India.
    pub fn cached_calendar(&self, flow: String, semester_id: String) -> Option<AcademicCalendar> {
        traced_sync("cached_calendar", &flow, || {
            // A misfiled/restored copy stamped for another semester is
            // not this semester's calendar, however it got into the folder.
            let wanted = self.semester_of(&semester_id).ok();
            Ok(self
                .read_page_in::<AcademicCalendarData>(&semester_id, CALENDAR)
                .filter(|data| {
                    data.semester_id.is_empty()
                        || wanted.as_deref() == Some(data.semester_id.as_str())
                })
                .map(|data| calendar_view(&data, self.ist_now().0)))
        })
        .ok()
        .flatten()
    }

    /// Fetches `semester_id`'s academic calendar (empty: the selected
    /// semester's; one request for the month list, then one per uncached or
    /// current/future month) and caches it.
    pub async fn fetch_calendar(
        &self,
        flow: String,
        semester_id: String,
    ) -> Result<AcademicCalendar, CoreError> {
        traced("fetch_calendar", &flow, async {
            let mut data = self.fetch_calendar_data(&semester_id).await?;
            // The pick changed while the explicitly named selected
            // semester was queued under "": that copy is the new pick's,
            // not the semester asked for. Fetch the asked one by name.
            if !semester_id.is_empty()
                && !data.semester_id.is_empty()
                && data.semester_id != semester_id
            {
                data = self.fetch_calendar_data(&semester_id).await?;
            }
            Ok(calendar_view(&data, self.ist_now().0))
        })
        .await
    }

    async fn fetch_calendar_data(
        &self,
        semester_id: &str,
    ) -> Result<AcademicCalendarData, CoreError> {
        // The selected semester queues under "" however it was named (the
        // screen's watch item, and `fetch_in`'s empty form): naming it
        // explicitly must join that run, not start a second fetch of the
        // same calendar racing the first one's write.
        let semester_id = if self.selected_semester().as_deref() == Some(semester_id) {
            ""
        } else {
            semester_id
        };
        let use_incremental = !self.is_demo() && !self.is_demo_preview() && {
            #[cfg(test)]
            {
                self.shared.test_pages.is_none()
            }
            #[cfg(not(test))]
            {
                true
            }
        };
        if !use_incremental {
            return self
                .fetch_in(PageId::Calendar, &spec::ACADEMIC_CALENDAR, semester_id)
                .await;
        }
        let Some(cached) = self.read_page_in::<AcademicCalendarData>(semester_id, CALENDAR) else {
            return self
                .fetch_in(PageId::Calendar, &spec::ACADEMIC_CALENDAR, semester_id)
                .await;
        };
        if cached.entries.is_empty() {
            return self
                .fetch_in(PageId::Calendar, &spec::ACADEMIC_CALENDAR, semester_id)
                .await;
        }
        self.current()?;
        let semester = self.semester_of(semester_id)?;
        // The cached copy's own semester must be this one: merging another
        // semester's past months (a restored/misfiled copy) into this one
        // would keep them as this semester's calendar. Fetch in full.
        if cached.semester_id != semester {
            return self
                .fetch_in(PageId::Calendar, &spec::ACADEMIC_CALENDAR, semester_id)
                .await;
        }
        let path = format!("{PAGES}/{semester}/{CALENDAR}");
        let key = if semester_id.is_empty() {
            self.run_key(PageId::Calendar, "")
        } else {
            self.run_key(PageId::Calendar, semester.as_str())
        };
        let cached_entries = cached.entries;
        let Some(core) = self.me.get().and_then(std::sync::Weak::upgrade) else {
            return self
                .fetch_calendar_incremental_now(semester, path, cached_entries)
                .await;
        };
        let flow = transport::flow();
        let span = Span::current();
        Box::pin(self.schedule.flight.request(key, &flow, || {
            let core = core.clone();
            let semester = semester.clone();
            let path = path.clone();
            let cached_entries = cached_entries.clone();
            transport::with_flow(
                flow.clone(),
                async move {
                    core.fetch_calendar_incremental_now(semester, path, cached_entries)
                        .await
                }
                .instrument(span.clone()),
            )
        }))
        .await
    }

    async fn fetch_calendar_incremental_now(
        &self,
        semester: String,
        path: String,
        cached_entries: Vec<vtop_client::types::CalendarEntry>,
    ) -> Result<AcademicCalendarData, CoreError> {
        self.require_scope(&page_scope(spec::ACADEMIC_CALENDAR.name))?;
        // This run may have queued behind another fetch of the same
        // calendar: merge into the copy on disk now, not the snapshot
        // taken before queueing, or corrected past months from the run
        // ahead would be overwritten by the stale ones. The current
        // month is likewise read now, not when the call started.
        let cached_entries = self
            .read_page_in::<AcademicCalendarData>(&semester, CALENDAR)
            .filter(|data| data.semester_id == semester && !data.entries.is_empty())
            .map_or(cached_entries, |data| data.entries);
        let (year, month, _) = civil_date(i64::from(self.ist_now().0));
        let current_ym = (
            u32::try_from(year).unwrap_or(0),
            u32::try_from(month).unwrap_or(1),
        );
        let clock = self.schedule.runtime.clock().clone();
        let start = clock.now_ms();
        let prompts = self.shared.otp.mark();
        self.ensure_proxy(&transport::flow()).await;
        let data = signed_in!(self, |client| {
            client.fetch_academic_calendar_incremental(
                &semester,
                cached_entries.clone(),
                current_ym,
            )
        })?;
        if !self.shared.otp.opened_since(prompts) {
            let flow = transport::flow();
            self.schedule.flight.fetched(&flow, clock.now_ms() - start);
        }
        self.make_folder_of(&path);
        self.write(&path, &data);
        Ok(data)
    }
}

/// The month view of `data` as of `today`, with what it holds logged.
fn calendar_view(data: &AcademicCalendarData, today: i32) -> AcademicCalendar {
    let view = SemesterCalendar::of(data).view(data, today);
    info!(
        entries = data.entries.len(),
        months = view.months.len(),
        days_left = view.days_left,
        "calendar"
    );
    view
}
