//! Academic calendar and exam-day freshness refreshes: ports of Kotlin's `CalendarRefresh` and
//! `ExamDayRefresh`.
//!
//! - [`Freshness::calendar_if_old`]: fetches the academic calendar again when none is saved or the
//!   saved one is older than `CalendarMaxAge` (catches holidays announced mid-semester). With Auto
//!   Refresh off only a missing calendar is fetched, unless `anyway` (after an attendance refresh
//!   or during the open-app sweep).
//! - [`Freshness::exams_if_exam_today`]: fetches the exam schedule again on a day with one of the
//!   student's papers, so a moved venue, seat or time shows. Only with Auto Refresh on and a saved
//!   schedule.
//!
//! Each serialises its own fetches and tries at most once per semester in [`RETRY_MS`]; cancelling
//! a running fetch forgets its try so the next open tries again.

use std::collections::HashMap;
use std::sync::Arc;

use super::PageFetcher;
use super::flight::{FlightError, RunOpts};
use crate::Core;
use vmate_domain::policy::page_state::PageId;
use vmate_domain::policy::problem::CoreError;
use vmate_domain::policy::problem::Problem;
use vmate_domain::policy::queue::RunKey;
use vmate_domain::policy::queue::RunSource;
use vmate_domain::policy::settings_rows::TunableKey;

/// One fetch at a time, at most one try per semester in this long (offline, VTOP down).
pub(crate) const RETRY_MS: i64 = 15 * 60_000;

/// Short 8-hex flow id, matching Kotlin's `flow()`.
pub(crate) fn flow_id() -> String {
    crate::obs::mint_flow_id("sync")
}

/// Writes one structured log line into the app's log pipeline.
pub(crate) fn log(level: &str, src: &str, flow: &str, msg: &str, fields: Vec<(&str, String)>) {
    let fields: HashMap<String, String> = fields
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect();
    crate::obs::log_event(
        level.into(),
        src.into(),
        Some(flow.into()),
        msg.into(),
        fields,
    );
}

/// Reports a failure of automatic work (calendar refresh, exam-day refresh, open-app sweep) through
/// [`crate::AppEvents::on_background_problem`], only when [`Problem::toasts`] allows it.
pub(crate) fn report_background_problem(fetcher: &dyn PageFetcher, error: &CoreError, flow: &str) {
    let problem = Problem {
        user_initiated: false,
        ..Problem::of(error, flow, false)
    };
    if problem.toasts(fetcher.settings().show_background_errors) {
        fetcher.report_background_problem(problem);
    }
}

/// One Rust-initiated flow (`<src>.calendar`, `<src>.exams`, `sync.stale`): logs `start`, `done`,
/// or `cancelled` (on drop) as Kotlin's `flow()` does, and marks unattended flows via
/// [`PageFetcher::mark_unattended`] until it ends or is dropped.
pub(crate) struct FlowRun<'a> {
    fetcher: &'a dyn PageFetcher,
    name: String,
    id: String,
    started_ms: i64,
    unattended: bool,
    armed: bool,
}

impl<'a> FlowRun<'a> {
    pub(crate) fn start_with_id(
        fetcher: &'a dyn PageFetcher,
        name: impl Into<String>,
        id: String,
        unattended: bool,
    ) -> Self {
        let name = name.into();
        let started_ms = fetcher.schedule().runtime.clock().now_ms();
        if unattended {
            fetcher.mark_unattended(&id, true);
        }
        log(
            "info",
            "flow",
            &id,
            &format!("{name} start"),
            vec![("step", name.clone()), ("ev", "start".into())],
        );
        Self {
            fetcher,
            name,
            id,
            started_ms,
            unattended,
            armed: true,
        }
    }

    pub(crate) fn id(&self) -> &str {
        &self.id
    }

    pub(crate) fn done(mut self) {
        self.armed = false;
        if self.unattended {
            self.fetcher.mark_unattended(&self.id, false);
        }
        let ms = self
            .fetcher
            .schedule()
            .runtime
            .clock()
            .now_ms()
            .saturating_sub(self.started_ms)
            .max(0)
            .to_string();
        log(
            "info",
            "flow",
            &self.id,
            &format!("{} done", self.name),
            vec![
                ("step", self.name.clone()),
                ("ev", "done".into()),
                ("ms", ms),
                ("outcome", "ok".into()),
            ],
        );
    }
}

impl Drop for FlowRun<'_> {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        if self.unattended {
            self.fetcher.mark_unattended(&self.id, false);
        }
        let ms = self
            .fetcher
            .schedule()
            .runtime
            .clock()
            .now_ms()
            .saturating_sub(self.started_ms)
            .max(0)
            .to_string();
        log(
            "info",
            "flow",
            &self.id,
            &format!("{} cancelled", self.name),
            vec![
                ("step", self.name.clone()),
                ("ev", "cancelled".into()),
                ("ms", ms),
                ("outcome", "cancelled".into()),
            ],
        );
    }
}

/// Calendar and exam-day freshness refreshes; joins concurrent runs on [`super::Flight`] and
/// gates retries with [`super::Tries`].
/// Whether a calendar of `age_s` needs no fetch: fresh enough (a copy dated far in
/// the future, clock set back, is not fresh), or fetching is not allowed now.
fn calendar_settled(age_s: i64, max_age_s: i64, allowed: bool) -> bool {
    let max_age_s = max_age_s.max(0);
    (age_s < max_age_s && age_s >= -max_age_s) || !allowed
}

#[derive(Default)]
pub(crate) struct Freshness;

impl Freshness {
    /// Fetches `semester`'s calendar if missing or older than `CalendarMaxAge`, in flow
    /// `<src>.calendar` (log src `ui.<src>`); returns true when a fresh one arrived. With Auto
    /// Refresh off only a missing calendar is fetched, unless `anyway`.
    pub(crate) async fn calendar_if_old(
        &self,
        fetcher: &Arc<dyn PageFetcher>,
        semester: &str,
        src: &str,
        anyway: bool,
    ) -> bool {
        let key = RunKey::Calendar {
            semester: semester.to_owned(),
        };
        let schedule = fetcher.schedule();
        // Two passes at most: joining a run another caller started can
        // settle under that caller's `anyway`/Auto Refresh (an old calendar
        // with Auto Refresh off returns false without fetching), which must
        // not answer for this caller. The second pass re-checks settled/
        // tries, so a fetch that landed or failed is not repeated.
        for attempt in 0..2 {
            let now_ms = schedule.runtime.clock().now_ms();
            let settings = fetcher.settings();
            let max_age_s = i64::from(settings.tunable(TunableKey::CalendarMaxAge)) * 3600;
            let age = fetcher
                .cached_at(&PageId::Calendar, semester, "")
                .map(|updated_at| (now_ms / 1000).saturating_sub(updated_at));
            if !schedule.flight.is_running(&key) {
                if let Some(age) = age
                    && calendar_settled(age, max_age_s, anyway || settings.auto_refresh)
                {
                    return false;
                }
                if schedule.tries.is_recent(&key, RETRY_MS) {
                    return false;
                }
            }
            let id = flow_id();
            let opts = RunOpts {
                source: if src == "sync" {
                    RunSource::Sync
                } else {
                    RunSource::Screen
                },
                user: false,
                has_cache: age.is_some(),
                priority: None,
            };
            let fetcher_run = fetcher.clone();
            let src_owned = src.to_owned();
            let key_run = key.clone();
            let id_run = id.clone();
            let semester_run = semester.to_owned();
            let run = schedule.flight.start(key.clone(), &id, opts, async move {
                let flow = FlowRun::start_with_id(
                    fetcher_run.as_ref(),
                    format!("{src_owned}.calendar"),
                    id_run,
                    src_owned == "sync",
                );
                let id = flow.id().to_owned();
                let schedule = fetcher_run.schedule();
                let now_ms = schedule.runtime.clock().now_ms();
                let age = fetcher_run
                    .cached_at(&PageId::Calendar, &semester_run, &id)
                    .map(|updated_at| (now_ms / 1000).saturating_sub(updated_at));
                let settings = fetcher_run.settings();
                let max_age_s = i64::from(settings.tunable(TunableKey::CalendarMaxAge)) * 3600;
                if let Some(age) = age
                    && calendar_settled(age, max_age_s, anyway || settings.auto_refresh)
                {
                    flow.done();
                    return Ok(false);
                }
                let Some(retry) = schedule.tries.begin(key_run, RETRY_MS) else {
                    flow.done();
                    return Ok(false);
                };
                let age_s = age.map_or_else(|| "null".to_owned(), |value| value.to_string());
                let log_src = format!("ui.{src_owned}");
                let result = schedule
                    .activity
                    .track(
                        "Refreshing calendar",
                        &id,
                        fetcher_run
                            .clone()
                            .fetch_page(PageId::Calendar, &semester_run, id.clone()),
                    )
                    .await;
                retry.keep();
                let fetched = match result {
                    Ok(data) => {
                        let months = data.count.unwrap_or(0);
                        log(
                            "info",
                            &log_src,
                            &id,
                            "calendar fetched",
                            vec![("months", months.to_string()), ("age_s", age_s)],
                        );
                        true
                    }
                    Err(error) => {
                        log(
                            "warn",
                            &log_src,
                            &id,
                            "calendar not fetched",
                            vec![("error", error.kind().to_owned()), ("age_s", age_s)],
                        );
                        report_background_problem(fetcher_run.as_ref(), &error, &id);
                        false
                    }
                };
                flow.done();
                Ok(fetched)
            });
            let joined = run.joined;
            match run.result.await {
                Ok(true) => return true,
                // Only a run that settled without fetching under the other
                // caller's gates earns the second pass. A cancelled
                // (sign-out) run must not be resurrected by a
                // joiner: `cancel_all` forgets the tries too, so retrying
                // here would fetch again after sign-out, possibly under
                // the next account's session.
                Ok(false) if joined && attempt == 0 => {}
                // A joined run dropped from the queue never fetched and
                // recorded no try; this caller may still fetch itself.
                // (Its own run dropping, attempt 1, still returns false.)
                Err(FlightError::Dropped) if joined && attempt == 0 => {}
                _ => return false,
            }
        }
        false
    }

    /// Fetches `semester`'s exam schedule when Auto Refresh is on and the saved schedule has a
    /// paper today (IST), in flow `<src>.exams` (log src `ui.<src>`); returns true when a fresh
    /// schedule arrived.
    pub(crate) async fn exams_if_exam_today(
        &self,
        fetcher: &Arc<dyn PageFetcher>,
        semester: &str,
        src: &str,
    ) -> bool {
        let key = RunKey::Exams {
            semester: semester.to_owned(),
        };
        let schedule = fetcher.schedule();
        for attempt in 0..2 {
            if !schedule.flight.is_running(&key) {
                if !fetcher.settings().auto_refresh {
                    return false;
                }
                let today = vtop_analytics::records::ist_day(schedule.runtime.clock().now_ms());
                if !fetcher.has_exam_on("", semester, today) {
                    return false;
                }
                if schedule.tries.is_recent(&key, RETRY_MS) {
                    return false;
                }
            }
            let id = flow_id();
            let opts = RunOpts {
                source: RunSource::Screen,
                user: false,
                has_cache: true,
                priority: None,
            };
            let fetcher_run = fetcher.clone();
            let src_owned = src.to_owned();
            let key_run = key.clone();
            let id_run = id.clone();
            let semester_run = semester.to_owned();
            let run = schedule.flight.start(key.clone(), &id, opts, async move {
                if !fetcher_run.settings().auto_refresh {
                    return Ok(false);
                }
                let flow = FlowRun::start_with_id(
                    fetcher_run.as_ref(),
                    format!("{src_owned}.exams"),
                    id_run,
                    false,
                );
                let id = flow.id().to_owned();
                let schedule = fetcher_run.schedule();
                let today = vtop_analytics::records::ist_day(schedule.runtime.clock().now_ms());
                if !fetcher_run.has_exam_on(&id, &semester_run, today) {
                    flow.done();
                    return Ok(false);
                }
                let Some(retry) = schedule.tries.begin(key_run, RETRY_MS) else {
                    flow.done();
                    return Ok(false);
                };
                let log_src = format!("ui.{src_owned}");
                let result = schedule
                    .activity
                    .track(
                        "Refreshing exams",
                        &id,
                        fetcher_run
                            .clone()
                            .fetch_page(PageId::Exams, &semester_run, id.clone()),
                    )
                    .await;
                retry.keep();
                let fetched = match result {
                    Ok(data) => {
                        let papers = data.count.unwrap_or(0);
                        log(
                            "info",
                            &log_src,
                            &id,
                            "exams fetched (exam day)",
                            vec![("papers", papers.to_string())],
                        );
                        true
                    }
                    Err(error) => {
                        log(
                            "warn",
                            &log_src,
                            &id,
                            "exams not fetched",
                            vec![("error", error.kind().to_owned())],
                        );
                        report_background_problem(fetcher_run.as_ref(), &error, &id);
                        false
                    }
                };
                flow.done();
                Ok(fetched)
            });
            let joined = run.joined;
            match run.result.await {
                Ok(true) => return true,
                // As in `calendar_if_old`: a joined run that settled under
                // the other caller's gates, or was dropped before fetching,
                // must not answer for this caller; the second pass
                // re-checks every gate. A cancelled run is never retried.
                Ok(false) | Err(FlightError::Dropped) if joined && attempt == 0 => {}
                _ => return false,
            }
        }
        false
    }
}

#[cfg(test)]
#[path = "tests/freshness.rs"]
mod tests;

// The timetable asks for these itself: only with calculated insights on, and it reads its days
// again when one returns true. Each opens its own flow (`timetable.calendar`, `timetable.exams`).
impl Core {
    /// The semester's calendar fetched again when old; true when a fresh one arrived.
    pub async fn timetable_calendar_if_old(self: Arc<Self>, semester: String) -> bool {
        let fetcher: Arc<dyn PageFetcher> = self.clone();
        self.schedule
            .freshness
            .calendar_if_old(&fetcher, &semester, "timetable", false)
            .await
    }

    /// The exam schedule fetched again on a day with a paper; true when a fresh one arrived.
    pub async fn timetable_exams_if_exam_today(self: Arc<Self>, semester: String) -> bool {
        let fetcher: Arc<dyn PageFetcher> = self.clone();
        self.schedule
            .freshness
            .exams_if_exam_today(&fetcher, &semester, "timetable")
            .await
    }
}
