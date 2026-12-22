//! What's on now and next, in India time, from the saved timetable, exam schedule, attendance
//! and mess timings: one answer for the live updates, In class, the widgets, the Quick Settings
//! tile, the Mess or exams tab, the assistant and the phone calendar. Kotlin only draws it and
//! does the Android part (notifications, the Do Not Disturb rule, the alarm at `wake_at_ms`).

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};
use tracing::info;

use crate::{Core, traced_sync};
use vmate_domain::pages::mess_menu::{Meal, current_or_next_meal, window_at as window};
use vtop_analytics::calendar_diff::{CalendarDiff, CalendarRow, SyncEvent, calendar_diff};
use vtop_analytics::exams::{ExamGroup, ScheduledPaper};
use vtop_analytics::outing::{OutingRequest, OutingStanding};
use vtop_analytics::records::{AttendanceCourse, CalendarMark, ClassDay, ClassKind, ClassSlot};

impl Core {
    /// [`ist_at`](vtop_analytics::records::ist_at) now, by the runtime's clock.
    pub(crate) fn ist_now(&self) -> (i32, i32) {
        vtop_analytics::records::ist_at(self.shared.runtime.clock().now_ms())
    }
}
use vmate_domain::now::ClassAdvice;
use vmate_domain::now::ClassUp;
use vmate_domain::now::ExamNow;
use vmate_domain::now::LiveClass;
use vmate_domain::now::MealNow;
use vmate_domain::now::Now;
use vmate_domain::now::NowPaper;
use vmate_domain::now::NowTab;
use vmate_domain::now::OutingUpdate;
use vmate_domain::policy::settings_rows::MealWindow;
use vmate_domain::policy::settings_rows::{LiveUpdateKind, Settings};
use vtop_client::dates::{self, DAY_MS};

const DAY: i32 = 1440;
/// Days ahead the next class and In class look.
const AHEAD: i32 = 8;
/// The Mess or exams tab shows a meal from this many minutes before it is served.
const MEAL_LEAD: i32 = 30;
/// Exams show (the tab, the live update) from this many minutes before a paper.
const EXAM_LEAD: i32 = 60;
/// The tab leaves Exams this many minutes after a paper starts.
const EXAM_TAIL: i32 = 20;
/// The live update shows the next class from this many minutes before the day's first.
const CLASS_LEAD: i32 = 30;
/// A live paper's length when VTOP gives no end and no paper of its exam has one.
const EXAM_LENGTH: i32 = 90;
/// A paper's length without an end, for In class and the calendar.
const EXAM_SITTING: i32 = 180;
/// How often the live update's bar moves on.
const TICK: i32 = 5;
/// Days of classes the phone calendar gets.
const CALENDAR_DAYS: i32 = 14;
/// How far ahead a dated paper or marked day may sit and still be written:
/// a corrupt far-future date (the parser accepts years to 1,000,000) must
/// not land in the phone calendar or be retried against the provider on
/// every sync. Ten years is past any semester either source describes.
const CALENDAR_HORIZON_DAYS: i32 = 3660;
pub(crate) const OUTINGS_FILE: &str = "live_outings.json";

impl Core {
    /// What's on at `at_ms` (unix ms).
    pub fn now(&self, flow: String, at_ms: i64) -> Now {
        let inputs = self.now_inputs(&flow, at_ms);
        let now = now_of(at_ms, &inputs);
        info!(
            classes = inputs.days.as_ref().map(Vec::len),
            papers = now.papers_ahead.as_ref().map(Vec::len),
            live = now.live_class.is_some(),
            exam = now.exam_now.is_some(),
            quiet = now.quiet.is_some(),
            wake_in_min = now.wake_at_ms.map(|w| w.saturating_sub(at_ms) / 60_000),
            "now"
        );
        now
    }

    /// The Mess or exams tab at `at_ms` (unix ms): reads only the exam schedule.
    pub fn now_tab(&self, flow: String, at_ms: i64) -> NowTab {
        let (today, minute) = ist(at_ms);
        let groups = self
            .cached_exams(flow.clone(), String::new())
            .map(|e| e.groups)
            .unwrap_or_default();
        let menu = self.docs_active_mess_menu(flow).is_some();
        tab_of(
            today,
            minute,
            &groups,
            &self.settings().mess_windows(),
            menu,
        )
    }

    /// What the phone calendar sync writes over `rows` at `at_ms`: the next two weeks of
    /// classes, the dated papers and the academic calendar's holidays, exam and no-class days.
    pub fn calendar_plan(&self, flow: String, at_ms: i64, rows: Vec<CalendarRow>) -> CalendarDiff {
        // Demo preview serves sample pages from RAM over the real student's
        // account: diffing them against the phone calendar would delete the
        // student's future events and insert the sample ones, outside the
        // preview's nothing-on-disk promise. No writes at all; the real
        // calendar is left exactly as it was. (A genuine demo sign-in is
        // not a preview and still syncs its sample schedule.)
        if self.is_demo_preview() {
            info!("calendar plan skipped in demo preview");
            return CalendarDiff::default();
        }
        let (today, _) = ist(at_ms);
        let days = self
            .scheduled_days(&flow, today, CALENDAR_DAYS)
            .unwrap_or_default();
        let groups = self
            .cached_exams(flow.clone(), String::new())
            .map(|e| e.groups)
            .unwrap_or_default();
        let marked: Vec<_> = (self
            .cached_calendar(flow, String::new())
            .map(|c| c.months)
            .unwrap_or_default())
        .into_iter()
        .flat_map(|m| m.days)
        .filter_map(|d| Some((d.day, d.mark?, d.title, d.label)))
        .collect();
        let wanted = calendar_events(today, &days, &groups, marked);
        let events = wanted.len();
        let diff = calendar_diff(rows, wanted, at(today, 0));
        info!(events, "calendar plan");
        diff
    }

    /// The cached outing requests against the last look: one pending for a trip still ahead
    /// (VTOP keeps old ones pending) shows, one that went from pending to decided shows its
    /// outcome, one gone (cancelled) or pending without a trip ahead goes. With outing Live
    /// updates off every one goes, and the look is still saved so turning them on again doesn't
    /// replay old outcomes.
    pub fn outing_updates(&self, flow: String) -> Vec<OutingUpdate> {
        // Demo preview serves sample outings over the real student's
        // account: showing them would post live updates for a fake trip,
        // and saving their standings would overwrite the real student's
        // last look, replaying or swallowing a real outcome after exit.
        if self.is_demo_preview() {
            info!("outing updates skipped in demo preview");
            return Vec::new();
        }
        // Serialised: two concurrent looks both read the same `seen`, both
        // showed a just-decided outcome, and the later write could resurrect
        // standings the earlier one had already moved past.
        static LOOK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _look = LOOK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        traced_sync("outing_updates", &flow, || {
            let requests: Vec<OutingRequest> = (self.cached_general_outing(flow.clone()))
                .map(|o| o.requests)
                .unwrap_or_default()
                .into_iter()
                .chain(
                    self.cached_weekend_outing(flow.clone())
                        .map(|o| o.requests)
                        .unwrap_or_default(),
                )
                .chain(
                    self.cached_vacation_outing(flow.clone())
                        .map(|o| o.requests)
                        .unwrap_or_default(),
                )
                .collect();
            let seen = self.read::<SeenOutings>(OUTINGS_FILE);
            let on = self.settings().live_update_enabled(LiveUpdateKind::Outings);
            let (updates, now) = outing_updates(seen, requests, on);
            self.write_plain(OUTINGS_FILE, &now);
            info!(updates = updates.len(), "outing updates");
            Ok(updates)
        })
        .unwrap_or_default()
    }
}

impl Core {
    /// Classes per day from `from` for `count` days, in start order; None without a saved
    /// timetable. With calculated insights the academic calendar applies, else the weekday's.
    pub(crate) fn scheduled_days(
        &self,
        flow: &str,
        from: i32,
        count: i32,
    ) -> Option<Vec<(i32, Vec<ClassSlot>)>> {
        let timetable = self.cached_timetable(flow.to_owned())?;
        let mut days: Vec<(i32, Vec<ClassSlot>)> = if self.settings().calculated_insights {
            self.timetable_days(flow.to_owned(), from, count)
                .into_iter()
                .map(|d| {
                    let slots = d.classes.into_iter().filter(|c| c.state != ClassDay::Off);
                    (d.day, slots.map(|c| c.slot).collect())
                })
                .collect()
        } else {
            (from..from.saturating_add(count))
                .map(|day| {
                    let weekday = i32::from(dates::weekday(i64::from(day)).mon0());
                    let slots = timetable.slots.iter().filter(|s| s.day == weekday);
                    (day, slots.cloned().collect())
                })
                .collect()
        };
        for (_, slots) in &mut days {
            slots.sort_by_key(|s| s.start);
        }
        Some(days)
    }

    fn now_inputs(&self, flow: &str, at_ms: i64) -> Inputs {
        let settings = self.settings();
        let attendance = if settings.calculated_insights {
            (self
                .cached_attendance(flow.to_owned())
                .map(|a| a.courses)
                .unwrap_or_default())
            .into_iter()
            .map(|c| (c.key.clone(), c))
            .collect()
        } else {
            HashMap::new()
        };
        Inputs {
            mess_menu: self.docs_active_mess_menu(flow.to_owned()).is_some(),
            days: self.scheduled_days(flow, ist(at_ms).0, AHEAD),
            exams: self
                .cached_exams(flow.to_owned(), String::new())
                .map(|e| e.groups),
            attendance,
            settings,
        }
    }
}

/// What [`now_of`] reads.
pub(crate) struct Inputs {
    pub(crate) days: Option<Vec<(i32, Vec<ClassSlot>)>>,
    pub(crate) exams: Option<Vec<ExamGroup>>,
    /// By `AttendanceCourse::key`; empty without calculated insights.
    pub(crate) attendance: HashMap<String, AttendanceCourse>,
    pub(crate) settings: Settings,
    /// Whether a mess menu is set: without one the tab never names a meal.
    pub(crate) mess_menu: bool,
}

pub(crate) fn now_of(at_ms: i64, inputs: &Inputs) -> Now {
    let (today, minute) = ist(at_ms);
    let days = inputs.days.as_deref().unwrap_or_default();
    let groups = inputs.exams.as_deref().unwrap_or_default();
    let todays = days
        .iter()
        .find(|(d, _)| *d == today)
        .map_or(&[][..], |(_, s)| s);
    let windows = inputs.settings.mess_windows();

    // A corrupt cache slot (negative start, end at/before start, end past
    // midnight) is dropped here as `quiet`/the calendar drop it: taken
    // literally it showed as the live class for days (end i32::MAX) or
    // woke in the past (a negative start tomorrow).
    let valid_slot =
        |s: &ClassSlot| (0..DAY).contains(&s.start) && s.start < s.end && s.end <= DAY;
    let class_up = match &inputs.days {
        None => ClassUp::NoTimetable,
        Some(days) => days
            .iter()
            .find_map(|(day, slots)| {
                let slot = slots
                    .iter()
                    .find(|s| valid_slot(s) && (*day > today || s.end > minute))?;
                Some(ClassUp::Up {
                    day: *day,
                    slot: slot.clone(),
                    on_now: *day == today && slot.start <= minute,
                    // The day's list as drawn: a corrupt slot dropped
                    // above must not ride along here either.
                    classes: slots.iter().filter(|s| valid_slot(s)).cloned().collect(),
                })
            })
            .unwrap_or(ClassUp::NoneAhead),
    };

    // Timed papers from today on, by start, in minutes from today's midnight.
    let mut live_papers: Vec<(i32, i32, NowPaper)> = groups
        .iter()
        .flat_map(|g| {
            // A malformed end at/before its start must not make every
            // end-less paper of the exam end before it begins.
            // Bounded to a day, as `quiet` bounds its spans: one corrupt
            // end (100000) otherwise made every end-less paper of the exam
            // "live" for days, blocking the class live update throughout.
            let length = g
                .papers
                .iter()
                .find_map(|p| {
                    Some(p.end?.saturating_sub(p.start?)).filter(|len| (1..=DAY).contains(len))
                })
                .unwrap_or(EXAM_LENGTH);
            g.papers.iter().filter_map(move |p| {
                // Bounded horizon: a corrupt far-future day would overflow
                // the minutes-from-today maths below.
                let day = p
                    .day
                    .filter(|d| *d >= today && *d <= today.saturating_add(3660))?;
                // Bounded to the day, as `quiet`/the calendar bound it: a
                // corrupt start (negative, or past midnight) otherwise made
                // the paper live at the wrong time or woke days out, and a
                // corrupt far end kept it live a full day past its start.
                let start = p.start.filter(|s| (0..DAY).contains(s))?;
                let end = p
                    .end
                    .filter(|end| *end > start)
                    .unwrap_or_else(|| start.saturating_add(length))
                    .min(DAY);
                let base = (day - today) * DAY;
                Some((
                    base.saturating_add(start),
                    base.saturating_add(end),
                    paper(g, p, Some(end)),
                ))
            })
        })
        .collect();
    live_papers.sort_by_key(|(start, ..)| *start);
    let s = &inputs.settings;
    let classes_live = s.live_update_enabled(LiveUpdateKind::Timetable);
    let exams_live = s.live_update_enabled(LiveUpdateKind::Exams);
    // With exam Live updates off a paper doesn't take the class one's place.
    let live_paper = (live_papers.iter())
        .find(|(start, end, _)| start.saturating_sub(EXAM_LEAD) <= minute && minute < *end)
        .filter(|_| exams_live);
    let exam_now = live_paper.map(|(start, _, p)| ExamNow {
        paper: p.clone(),
        from_ms: at(today, start.saturating_sub(EXAM_LEAD)),
    });

    let advice =
        |slot: &ClassSlot| advice(&inputs.settings, inputs.attendance.get(&course_key(slot)));
    let current = todays
        .iter()
        .find(|s| valid_slot(s) && s.start <= minute && minute < s.end);
    let next = todays.iter().find(|s| valid_slot(s) && s.start > minute);
    let before = todays
        .iter()
        .rev()
        .find(|s| valid_slot(s) && s.end <= minute);
    let (live_class, class_wake, paper_wake) = if let Some((start, end, _)) = live_paper {
        let wake = if minute < *start { *start } else { *end };
        (None, None, Some(wake.min(minute.saturating_add(TICK))))
    } else if let Some(c) = current {
        let then = todays
            .iter()
            .find(|s| valid_slot(s) && s.start >= c.end)
            .cloned();
        let live = live(c, true, then, c.start, c.end, today, advice(c));
        (
            Some(live),
            Some(c.end.min(minute.saturating_add(TICK))),
            None,
        )
    } else if let Some(n) =
        next.filter(|n| before.is_some() || n.start.saturating_sub(minute) <= CLASS_LEAD)
    {
        let from = before.map_or(n.start.saturating_sub(CLASS_LEAD), |b| b.end);
        (
            Some(live(n, false, None, from, n.start, today, advice(n))),
            Some(n.start.min(minute.saturating_add(TICK))),
            None,
        )
    } else {
        let later = days.iter().find_map(|(d, slots)| {
            if *d <= today {
                return None;
            }
            let first = slots.iter().find(|s| valid_slot(s))?;
            Some(
                d.saturating_sub(today)
                    .saturating_mul(DAY)
                    .saturating_add(first.start),
            )
        });
        (
            None,
            next.map(|n| n.start).or(later).map(|m| {
                let wake = m.saturating_sub(CLASS_LEAD);
                // Tomorrow's first class just after midnight: its lead
                // minute is already past tonight, and a wake in the past
                // fires at once and re-arms itself until midnight. Wake
                // at midnight instead, when it becomes today's next class.
                if wake <= minute { DAY } else { wake }
            }),
            None,
        )
    };
    let live_class = live_class.filter(|_| classes_live);
    let exam_wake = live_papers
        .iter()
        .map(|(s, ..)| s.saturating_sub(EXAM_LEAD))
        .find(|m| *m > minute);
    // Each kind wakes only for itself, so one turned off never redraws the others early.
    let live_wake = [
        class_wake.filter(|_| classes_live),
        paper_wake,
        exam_wake.filter(|_| exams_live),
    ]
    .into_iter()
    .flatten()
    .min();

    let (quiet, quiet_wake) = quiet(today, minute, days, groups);
    // In class looks AHEAD days out; with nothing in that window its wake
    // was None, so after a longer break nothing re-armed the alarm and the
    // first class/exam back silenced only if the app happened to open (or
    // the tile was tapped, or the phone rebooted). A midnight re-check
    // rolls the window forward a day at a time until the span enters it.
    // Only with saved data to roll towards — a saved timetable (whose
    // classes may all sit beyond a holiday stretch) or a paper still
    // ahead; no timetable and no papers has nothing to wake for. Filtered
    // by class_mode below, so this never wakes a phone with In class off.
    let quiet_wake = quiet_wake.or_else(|| {
        let roll = inputs.days.is_some()
            || inputs.exams.as_ref().is_some_and(|groups| {
                groups.iter().flat_map(|g| &g.papers).any(|p| {
                    // Bounded like the live papers: a corrupt far-future
                    // day otherwise re-armed the midnight wake for good.
                    p.day.is_some_and(|d| {
                        (today..=today.saturating_add(CALENDAR_HORIZON_DAYS)).contains(&d)
                    })
                })
            });
        roll.then_some(DAY)
    });

    let papers_ahead = inputs.exams.as_ref().map(|groups| {
        let mut ahead: Vec<NowPaper> = groups
            .iter()
            .flat_map(|g| {
                g.papers.iter().filter_map(move |p| {
                    // Same horizon as the live papers: a corrupt
                    // far-future day must not ride into the assistant /
                    // live update (its start_ms maths included).
                    let day = p.day.filter(|d| *d <= today.saturating_add(3660))?;
                    // A corrupt start/end must not ride into the assistant
                    // as a saturated start_ms/end_ms: an invalid start
                    // drops the paper, an invalid end reads as none.
                    if p.start.is_some_and(|s| !(0..DAY).contains(&s)) {
                        return None;
                    }
                    let end = p
                        .end
                        .filter(|e| *e <= DAY && p.start.is_none_or(|s| *e > s));
                    // No usable end: the paper is on for the usual sitting
                    // from its start (as the live paper counts it), not
                    // over at the start minute itself.
                    let ends = end
                        .or_else(|| p.start.map(|s| s.saturating_add(EXAM_LENGTH).min(DAY)))
                        .unwrap_or(DAY);
                    (day > today || (day == today && ends > minute)).then(|| paper(g, p, end))
                })
            })
            .collect();
        ahead.sort_by_key(|p| (p.day, p.paper.start.unwrap_or(i32::MIN)));
        ahead
    });

    let next_meal = current_or_next_meal(minute, windows.clone());
    let meal = MealNow {
        meal: next_meal.unwrap_or(Meal::Breakfast),
        day: today.saturating_add(i32::from(next_meal.is_none())),
        started: next_meal.is_some_and(|m| minute >= window(&windows, m).start),
        windows: windows.clone(),
    };

    let wakes = [live_wake, quiet_wake.filter(|_| s.class_mode)];
    Now {
        today,
        minute,
        class_up,
        live_class,
        exam_now,
        papers_ahead,
        meal,
        tab: tab_of(today, minute, groups, &windows, inputs.mess_menu),
        quiet,
        wake_at_ms: wakes.into_iter().flatten().min().map(|m| at(today, m)),
    }
}

/// In class: the class or exam on now (the one ending last), and the minute (from today's
/// midnight) of the next flip. Exams count from their reporting time.
fn quiet(
    today: i32,
    minute: i32,
    days: &[(i32, Vec<ClassSlot>)],
    groups: &[ExamGroup],
) -> (Option<String>, Option<i32>) {
    // Span times are bounded to the day they sit on, as the tile bounds
    // its clock text: the parser only makes 0..1440, but a corrupt cache
    // slot (end i32::MAX, a negative start tomorrow) silenced all day or
    // woke in the past — an alarm in the past fires at once, so each
    // refresh re-armed another immediate one. An overnight span (end past
    // midnight) caps at midnight, matching `current` below, which only
    // ever matches today's spans: any refresh after midnight already
    // read it as over.
    let mut spans: Vec<(i32, i32, i32, String)> = days
        .iter()
        .flat_map(|(day, slots)| {
            slots
                .iter()
                .filter(|s| (0..DAY).contains(&s.start) && s.start < s.end && s.end <= DAY)
                .map(move |s| (*day, s.start, s.end, s.name.clone()))
        })
        .collect();
    for g in groups {
        for p in &g.papers {
            let (Some(day), Some(start)) = (
                p.day
                    .filter(|d| (today..today.saturating_add(AHEAD)).contains(d)),
                p.start.filter(|s| (0..DAY).contains(s)),
            ) else {
                continue;
            };
            // A reporting time outside the day up to the start is noise,
            // not a reporting time: a negative one silenced from midnight,
            // and one after the start already counted as the start.
            let from = p
                .reporting
                .filter(|r| (0..=start).contains(r))
                .unwrap_or(start);
            spans.push((
                day,
                from,
                // An end at or before the start is VTOP noise (the parser keeps
                // end == start), not a zero-length sitting: taking it literally
                // switched DND off at the exam's start minute. Same fallback as
                // a missing end.
                p.end
                    .filter(|&end| end > start)
                    .unwrap_or_else(|| start.saturating_add(EXAM_SITTING))
                    .min(DAY),
                format!("{}, {}", g.name, p.name),
            ));
        }
    }
    spans.sort_by_key(|(day, start, ..)| (*day, *start));
    let current = (spans.iter())
        .filter(|(day, start, end, _)| *day == today && *start <= minute && minute < *end)
        .max_by_key(|(_, _, end, _)| *end);
    let wake = current.map(|(_, _, end, _)| *end).or_else(|| {
        (spans.iter())
            .find(|(day, start, ..)| *day > today || *start > minute)
            .map(|(day, start, ..)| {
                day.saturating_sub(today)
                    .saturating_mul(DAY)
                    .saturating_add(*start)
            })
    });
    (current.map(|(.., name)| name.clone()), wake)
}

fn tab_of(
    today: i32,
    minute: i32,
    groups: &[ExamGroup],
    windows: &[MealWindow],
    menu: bool,
) -> NowTab {
    let exam = groups
        .iter()
        .flat_map(|g| &g.papers)
        .filter(|p| p.day == Some(today))
        .any(|p| match p.start {
            // Untimed today: the Exams tab all day. A corrupt start past
            // midnight is not untimed and must not claim the tab tonight.
            None => true,
            Some(s) => {
                (0..DAY).contains(&s)
                    && (s.saturating_sub(EXAM_LEAD)..s.saturating_add(EXAM_TAIL)).contains(&minute)
            }
        });
    if exam {
        return NowTab::Exams;
    }
    if !menu {
        return NowTab::Menu;
    }
    Meal::ALL
        .into_iter()
        .find(|m| {
            let w = window(windows, *m);
            (w.start.saturating_sub(MEAL_LEAD)..w.end).contains(&minute)
        })
        .map_or(NowTab::Menu, |meal| NowTab::Meal { meal })
}

/// Shown when it is close to 75% (no class to spare, or one or two with skip advice on).
fn advice(settings: &Settings, course: Option<&AttendanceCourse>) -> Option<ClassAdvice> {
    // No counted class yet has no advice to show — sessions_held is checked
    // too, so a corrupt cache with a positive total but nothing counted
    // cannot surface "Don't skip" / "Attend N" (nor can a drifted can_skip
    // of 1–2 at total 0). The app reads the same course as "No classes yet".
    let course = course
        .filter(|_| settings.calculated_insights)
        .filter(|c| c.total > 0 && c.sessions_held > 0)?;
    let skips = settings.effective_skip_advice();
    let danger = !course.safe || course.debarred || (skips && course.can_skip == 0);
    (!course.advice.is_empty() && (danger || (skips && (1..=2).contains(&course.can_skip)))).then(
        || ClassAdvice {
            text: course.advice.clone(),
            danger,
        },
    )
}

fn live(
    slot: &ClassSlot,
    on_now: bool,
    then: Option<ClassSlot>,
    from: i32,
    to: i32,
    today: i32,
    advice: Option<ClassAdvice>,
) -> LiveClass {
    LiveClass {
        slot: slot.clone(),
        on_now,
        then,
        from_ms: at(today, from),
        to_ms: at(today, to),
        advice,
    }
}

fn paper(group: &ExamGroup, p: &ScheduledPaper, end: Option<i32>) -> NowPaper {
    let day = p.day.unwrap_or_default();
    NowPaper {
        exam: group.name.clone(),
        paper: p.clone(),
        day,
        end,
        start_ms: p.start.map(|m| at(day, m)),
        end_ms: end.map(|m| at(day, m)),
    }
}

fn course_key(slot: &ClassSlot) -> String {
    format!(
        "{}.{}",
        slot.code,
        if slot.kind == ClassKind::Lab {
            "lab"
        } else {
            "theory"
        }
    )
}

/// Days since 1970 and minutes since midnight in India at `at_ms`.
pub(crate) fn ist(at_ms: i64) -> (i32, i32) {
    let (day, minute) = dates::ist_day_and_minute(at_ms);
    // Clamp, don't truncate: an at_ms at the i64 edge must stay at that
    // edge, not wrap to a day in the opposite era.
    (
        i32::try_from(day).unwrap_or(if day < 0 { i32::MIN } else { i32::MAX }),
        minute,
    )
}

/// Unix ms of `minute` past midnight in India on `day` (a minute past 1440 is a later day).
pub(crate) fn at(day: i32, minute: i32) -> i64 {
    dates::ist_unix_ms(i64::from(day), minute)
}

/// Classes, dated papers and runs of marked days (day, mark, title, label), each with its key.
/// Papers and marked days past [`CALENDAR_HORIZON_DAYS`] from `today` are dropped.
fn calendar_events(
    today: i32,
    days: &[(i32, Vec<ClassSlot>)],
    groups: &[ExamGroup],
    mut marked: Vec<(i32, CalendarMark, String, String)>,
) -> Vec<SyncEvent> {
    let horizon = today.saturating_add(CALENDAR_HORIZON_DAYS);
    let join = |sep: &str, parts: &[&str]| {
        parts
            .iter()
            .filter(|p| !p.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join(sep)
    };
    let mut events: Vec<SyncEvent> = days
        .iter()
        .flat_map(|(day, slots)| {
            // A corrupt slot time (negative start, end at/before start, end
            // past midnight) written literally is a calendar event the
            // provider rejects or shows wrong, retried on every sync.
            slots
                .iter()
                .filter(|s| (0..DAY).contains(&s.start) && s.start < s.end && s.end <= DAY)
                .map(move |s| SyncEvent {
                    key: format!("class.{day}.{}.{}", s.start, s.code),
                    title: s.name.clone(),
                    start: at(*day, s.start),
                    end: at(*day, s.end),
                    all_day: false,
                    location: join(" ", &[&s.block, &s.room]),
                    description: join(" · ", &[&s.slot, &s.faculty, &s.code]),
                })
        })
        .collect();
    for g in groups {
        for p in &g.papers {
            let Some(day) = p.day.filter(|day| *day <= horizon) else {
                continue;
            };
            let reporting = p
                .reporting
                // Outside the day it is noise, not a time: clamping
                // printed "Reporting 24:00" (or 00:00 for a negative).
                .filter(|r| (0..DAY).contains(r))
                .map(|r| format!("Reporting {:02}:{:02}", r / 60, r % 60))
                .unwrap_or_default();
            let seat = p
                .seat
                .as_ref()
                .map(|s| format!("Seat {s}"))
                .unwrap_or_default();
            let seat_no = p
                .seat_no
                .as_ref()
                .map(|s| format!("Seat no. {s}"))
                .unwrap_or_default();
            let (start, end, all_day) = match p.start.filter(|s| (0..DAY).contains(s)) {
                None => (i64::from(day) * DAY_MS, (i64::from(day) + 1) * DAY_MS, true),
                Some(start) => (
                    at(day, start),
                    at(
                        day,
                        // An end at or before the start is VTOP noise the
                        // parser keeps (end == start), not a zero-length
                        // sitting: written literally it is an invisible
                        // calendar event that never shows busy. Same
                        // fallback as a missing end, as in `quiet`.
                        p.end
                            .filter(|&end| end > start)
                            .unwrap_or_else(|| start.saturating_add(EXAM_SITTING))
                            .min(DAY),
                    ),
                    false,
                ),
            };
            events.push(SyncEvent {
                key: format!("exam.{}.{}", g.name, p.key),
                title: format!("{}: {}", g.name, p.name),
                start,
                end,
                all_day,
                location: p.venue.clone().unwrap_or_default(),
                description: join(" · ", &[&reporting, &seat, &seat_no, &p.slot, &p.code]),
            });
        }
    }
    // A run of days with one title (a week of CATs) is one all-day event.
    marked.retain(|(day, mark, ..)| {
        *day <= horizon
            && matches!(
                mark,
                CalendarMark::Holiday
                    | CalendarMark::Exam
                    | CalendarMark::LabFat
                    | CalendarMark::NoClasses
            )
    });
    // Keyed by title too: two different marked days sharing a date (a
    // holiday inside an exam week) are two events, not one silently
    // dropped. Same title+date duplicates still collapse to the first.
    let mut by_day: BTreeMap<(i32, String), String> = BTreeMap::new();
    for (day, _, title, label) in marked {
        by_day.entry((day, title)).or_insert(label);
    }
    // Runs are per title: grouping by day first interleaved two titles
    // sharing dates (a fest inside an exam week), splitting each run at
    // every shared day into separate calendar events.
    let mut by_title: BTreeMap<String, Vec<(i32, String)>> = BTreeMap::new();
    for ((day, title), label) in by_day {
        by_title.entry(title).or_default().push((day, label));
    }
    let mut runs: Vec<(i32, i32, String, String)> = Vec::new();
    for (title, days) in by_title {
        for (day, label) in days {
            match runs.last_mut() {
                Some((_, last, t, _)) if last.checked_add(1) == Some(day) && *t == title => {
                    *last = day;
                }
                _ => runs.push((day, day, title.clone(), label)),
            }
        }
    }
    runs.sort_by(|a, b| (a.0, &a.2).cmp(&(b.0, &b.2)));
    events.extend(
        runs.into_iter()
            .map(|(first, last, title, label)| SyncEvent {
                key: format!("day.{first}"),
                title: if title.is_empty() {
                    label.clone()
                } else {
                    title
                },
                start: i64::from(first) * DAY_MS,
                end: (i64::from(last) + 1) * DAY_MS,
                all_day: true,
                location: String::new(),
                description: label,
            }),
    );
    // Keys must be unique or the diff keeps only the last of a key: two
    // parallel slots of one code at one start (theory and lab, two rooms)
    // share the class key above, and one class silently never reached the
    // calendar. Suffix later duplicates (`.2`, `.3`, ...), as exam papers
    // do, leaving every first key — and every existing calendar row —
    // exactly as it was.
    let mut seen: HashSet<String> = HashSet::new();
    for event in &mut events {
        if !seen.insert(event.key.clone()) {
            let base = event.key.clone();
            let mut n = 2;
            loop {
                let candidate = format!("{base}.{n}");
                if seen.insert(candidate.clone()) {
                    event.key = candidate;
                    break;
                }
                n += 1;
            }
        }
    }
    events
}

/// [`OUTINGS_FILE`]: the standing each request had at the last look.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SeenOutings {
    #[serde(default)]
    standings: BTreeMap<String, StoredStanding>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum StoredStanding {
    Pending,
    Approved,
    Rejected,
    Other,
}

impl From<OutingStanding> for StoredStanding {
    fn from(standing: OutingStanding) -> Self {
        match standing {
            OutingStanding::Pending => Self::Pending,
            OutingStanding::Approved => Self::Approved,
            OutingStanding::Rejected => Self::Rejected,
            OutingStanding::Other => Self::Other,
        }
    }
}

pub(crate) fn outing_updates(
    seen: Option<SeenOutings>,
    requests: Vec<OutingRequest>,
    on: bool,
) -> (Vec<OutingUpdate>, SeenOutings) {
    let was = seen.unwrap_or_default().standings;
    let mut now = SeenOutings::default();
    let mut updates = Vec::new();
    // One update per key: a duplicated request in the cache otherwise
    // emitted Show and Hide for the same key in one batch (the last copy
    // is the one `now.standings` kept, so it is the one that speaks).
    let mut seen_keys: HashSet<String> = HashSet::new();
    let mut requests: Vec<OutingRequest> = requests
        .into_iter()
        .rev()
        .filter(|request| {
            seen_keys.insert(format!("{:?}.{}", request.kind, request.key).to_lowercase())
        })
        .collect();
    requests.reverse();
    for request in requests {
        let key = format!("{:?}.{}", request.kind, request.key).to_lowercase();
        let standing = StoredStanding::from(request.standing);
        let pending = standing == StoredStanding::Pending;
        now.standings.insert(key.clone(), standing);
        if pending && request.highlight.is_none() {
            updates.push(OutingUpdate::Hide { key });
        } else if pending
            || was
                .get(&key)
                .is_some_and(|w| *w == StoredStanding::Pending && *w != standing)
        {
            // Pending for a trip still ahead (also newly applied), or just decided.
            updates.push(OutingUpdate::Show { key, request });
        }
    }
    for (key, standing) in was {
        if standing == StoredStanding::Pending && !now.standings.contains_key(&key) {
            updates.push(OutingUpdate::Hide { key });
        }
    }
    if !on {
        // Everything seen, so a shown one (pending, or decided within the hour) goes too.
        updates = (now.standings.keys().cloned())
            .map(|key| OutingUpdate::Hide { key })
            .chain(updates.into_iter().filter_map(|u| match u {
                OutingUpdate::Hide { key } if !now.standings.contains_key(&key) => {
                    Some(OutingUpdate::Hide { key })
                }
                _ => None,
            }))
            .collect();
    }
    (updates, now)
}
