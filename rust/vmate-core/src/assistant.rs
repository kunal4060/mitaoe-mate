//! Answers for Android's assistant (app functions): the saved timetable, attendance, exams,
//! marks, grades, outings, academic calendar and mess menu as JSON, read only and never from the
//! network. Kotlin's `AssistantFunctions` checks the setting and the arguments and hands the JSON
//! on; the field names are its schema, described in its KDoc.

use serde_json::{Value, json};
use vtop_client::dates::{civil_date, iso_date};

use crate::Core;
use crate::now::{self};
use vmate_domain::now::AssistantAsk;
use vmate_domain::now::ClassUp;
use vmate_domain::pages::mess_menu::{Meal, MessMenu, read_mess_menu, window_at};
use vmate_domain::policy::settings_rows::MealWindow;
use vtop_analytics::outing::OutingKind;
use vtop_analytics::records::{ClassKind, ClassSlot};

impl Core {
    /// `ask`'s answer as JSON; `null` when nothing is saved for it.
    pub fn assistant(&self, flow: String, ask: AssistantAsk) -> String {
        let (today, minute) = self.ist_now();
        let insights = self.settings().calculated_insights;
        let answer = match ask {
            AssistantAsk::NextClass => match self.now(flow, now::at(today, minute)).class_up {
                ClassUp::Up { day, slot, .. } => class_json(&slot, day),
                ClassUp::NoTimetable | ClassUp::NoneAhead => Value::Null,
            },
            AssistantAsk::Classes { days_from_today } => {
                // Clamped: an absurd offset must not overflow the day maths.
                let day = today.saturating_add(days_from_today.clamp(-3660, 3660));
                let slots = self
                    .scheduled_days(&flow, day, 1)
                    .and_then(|days| days.into_iter().next())
                    .map(|(_, slots)| slots)
                    .unwrap_or_default();
                slots.iter().map(|s| class_json(s, day)).collect()
            }
            AssistantAsk::Attendance => self
                .cached_attendance(flow)
                .map(|a| a.courses)
                .unwrap_or_default()
                .into_iter()
                .map(|c| {
                    let percent = attendance_percent(
                        c.total,
                        c.sessions_held,
                        c.percent,
                        c.reported_percent,
                        insights,
                    );
                    json!({
                        "course": c.name, "code": c.code, "lab": c.kind == ClassKind::Lab,
                        "attended": c.attended, "total": c.total, "percent": percent,
                    })
                })
                .collect(),
            AssistantAsk::AttendancePlan => self.attendance_plan_json(flow, insights),
            AssistantAsk::Exams { include_past } => {
                let exams = self.cached_exams(flow, String::new());
                let opens = exams.as_ref().map(|e| e.opens);
                let groups = exams.map(|e| e.groups).unwrap_or_default();
                let mut papers = Vec::new();
                for (i, g) in groups.into_iter().enumerate() {
                    let opened = include_past && i32::try_from(i).ok() == opens;
                    for p in g.papers {
                        // A corrupt end before the start (or a 0
                        // placeholder) must not call a paper that is
                        // sitting now already over.
                        let ends = [p.end, p.start]
                            .into_iter()
                            .flatten()
                            .max()
                            .unwrap_or(1440);
                        let ahead = p
                            .day
                            .is_none_or(|d| d > today || (d == today && ends > minute));
                        if !(ahead || opened) {
                            continue;
                        }
                        papers.push(json!({
                            "exam": g.name, "course": p.name, "code": p.code,
                            "lab": p.kind == ClassKind::Lab, "date": p.day.map(|d| iso_date(i64::from(d))),
                            "start": p.start.map(hhmm), "end": p.end.map(hhmm),
                            "reporting": p.reporting.map(hhmm),
                            "session": p.session.unwrap_or_default(),
                            "venue": p.venue.unwrap_or_default(), "seat": p.seat.unwrap_or_default(),
                        }));
                    }
                }
                Value::Array(papers)
            }
            AssistantAsk::Marks => self
                .cached_marks(flow, String::new())
                .map(|m| m.courses)
                .unwrap_or_default()
                .into_iter()
                .map(|m| {
                    let (weighted, max_weighted) =
                        assessed_totals(insights, m.weighted, m.max_weighted);
                    let assessments: Vec<Value> = m
                        .assessments
                        .into_iter()
                        .map(|a| {
                            let weighted = if insights {
                                a.weighted
                            } else {
                                a.reported_weighted
                            };
                            json!({
                                "title": a.title, "scored": sane_figure(a.scored),
                                "max": assessment_max(a.max),
                                "weightage": sane_figure(a.weightage),
                                "weighted": sane_figure(weighted), "status": a.status,
                            })
                        })
                        .collect();
                    json!({
                        "course": m.name, "code": m.code, "lab": m.kind == ClassKind::Lab,
                        // Withheld/unassessed is null, never 0: "weighted
                        // 0 of 0" reads as scored nothing, not insights-off
                        // or nothing assessed yet (as canMiss).
                        "weighted": weighted,
                        "maxWeighted": max_weighted,
                        "percent": sane_figure(m.percent.filter(|_| insights)),
                        "assessments": assessments,
                    })
                })
                .collect(),
            AssistantAsk::Grades => self.cached_grade_history(flow).map_or(Value::Null, |g| {
                let semesters: Vec<Value> = g
                    .sessions
                    .into_iter()
                    .map(|s| {
                        let courses: Vec<Value> = s
                            .courses
                            .into_iter()
                            .map(|c| {
                                json!({
                                    "code": c.code, "title": c.title,
                                    "credits": c.credits, "grade": c.grade,
                                })
                            })
                            .collect();
                        json!({
                            "session": s.label, "gpa": s.gpa.filter(|_| insights),
                            "courses": courses,
                        })
                    })
                    .collect();
                json!({
                    "cgpa": g.cgpa, "creditsEarned": g.credits_earned,
                    "creditsRegistered": g.credits_registered, "semesters": semesters,
                })
            }),
            AssistantAsk::Outings => {
                let general = self.cached_general_outing(flow.clone());
                let weekend = self.cached_weekend_outing(flow.clone());
                let vacation = self.cached_vacation_outing(flow);
                general
                    .map(|o| o.requests)
                    .unwrap_or_default()
                    .into_iter()
                    .chain(weekend.map(|o| o.requests).unwrap_or_default())
                    .chain(vacation.map(|o| o.requests).unwrap_or_default())
                    .map(|r| {
                        let times: Vec<String> = r
                            .when
                            .into_iter()
                            .filter(|w| insights || w.label.as_deref() != Some("Away"))
                            .map(|w| match w.label {
                                Some(label) => format!("{label}: {}", w.text),
                                None => w.text,
                            })
                            .collect();
                        json!({
                            "weekend": r.kind == OutingKind::Weekend,
                            "vacation": r.kind == OutingKind::Vacation, "place": r.place,
                            "purpose": r.purpose,
                            "standing": format!("{:?}", r.standing).to_lowercase(),
                            "status": r.status, "times": times, "upcoming": r.highlight,
                        })
                    })
                    .collect()
            }
            AssistantAsk::Calendar {
                from_days_from_today,
                days,
            } => {
                let from = today.saturating_add(from_days_from_today.clamp(-3660, 3660));
                let days = days.clamp(0, 3660);
                self.cached_calendar(flow, String::new())
                    .map(|c| c.months)
                    .unwrap_or_default()
                    .into_iter()
                    .flat_map(|m| m.days)
                    .filter(|d| (from..from.saturating_add(days)).contains(&d.day))
                    .filter_map(|d| {
                        let mark = snake(&format!("{:?}", d.mark?));
                        Some(json!({ "date": d.date, "mark": mark, "title": d.title }))
                    })
                    .collect()
            }
            AssistantAsk::MessMenu {
                tables,
                name,
                days_from_today,
            } => {
                let day = today.saturating_add(days_from_today.clamp(-3660, 3660));
                // The menu's year is inferred nearest to *today*, not to
                // the day asked about: passing the target day made a
                // year-less October menu "cover" next October too.
                let (year, month, _) = civil_date(i64::from(today));
                let settings = self.settings();
                read_mess_menu(tables, name, year as i32, month as i32).map_or(
                    Value::Null,
                    |menu| {
                        let windows = settings.mess_windows();
                        mess_day(&menu, settings.mess_sheet.as_deref(), &windows, day)
                    },
                )
            }
        };
        answer.to_string()
    }
}

impl Core {
    fn attendance_plan_json(&self, flow: String, insights: bool) -> Value {
        if !insights {
            return json!([]);
        }
        let skips = self.settings().effective_skip_advice();
        let courses = self
            .cached_attendance(flow.clone())
            .map(|a| a.courses)
            .unwrap_or_default();
        self.attendance_outlook(flow)
            .into_iter()
            .map(|o| {
                let a = courses.iter().find(|c| c.key == o.key);
                let p = o.plan;
                // No counted class yet (incl. a corrupt total > 0 with
                // nothing counted) has no skip advice: say so, as the
                // producer does at total 0, never relay a drifted
                // "Don't skip" / "Attend N".
                let advice = a
                    .filter(|a| !a.safe || skips)
                    .map(|a| {
                        if a.total <= 0 || a.sessions_held <= 0 {
                            "No classes yet".to_string()
                        } else {
                            a.advice.clone()
                        }
                    })
                    .unwrap_or_default();
                let code = a.map_or_else(
                    || o.key.split('.').next().unwrap_or_default().to_owned(),
                    |a| a.code.clone(),
                );
                json!({
                    "course": a.map(|a| a.name.clone()).unwrap_or_default(), "code": code,
                    // From the course, not the key: a duplicate lab row's
                    // key carries a course-id suffix after ".lab", so a
                    // suffix check would call its sessions classes.
                    "lab": a.map_or_else(
                        || o.key.split('.').any(|part| part == "lab"),
                        |a| a.kind == ClassKind::Lab,
                    ),
                    "until": p.until.unwrap_or_default(),
                    "untilDate": iso_date(i64::from(p.until_day)), "attended": p.attended, "held": p.held,
                    "upcoming": p.upcoming, "unposted": p.unposted,
                    // Withheld is null, never 0: "can miss 0" is a real
                    // verdict (don't skip), not the skip-advice-off state.
                    "canMiss": skips.then(|| p.can_miss.max(0)),
                    // A negative must-attend is drift, not a verdict;
                    // best percent clamps to the day, as attendance does.
                    "mustAttend": p.must_attend.filter(|n| *n >= 0),
                    "bestPercent": p.best_percent.is_finite().then(|| p.best_percent.clamp(0.0, 100.0)),
                    "advice": advice, "debarred": a.is_some_and(|a| a.debarred),
                })
            })
            .collect()
    }
}

/// `day`'s meals on the picked sheet; null when the menu doesn't cover that day.
fn mess_day(menu: &MessMenu, picked: Option<&str>, windows: &[MealWindow], day: i32) -> Value {
    let (year, month, dom) = civil_date(i64::from(day));
    let (year, month, dom) = (year as i32, month as i32, dom as i32);
    // A sheet covers `day` when its own month (a workbook can carry
    // another month's sheet first, which is all `menu.month` names) and
    // the menu's year match: last October's menu does not cover this
    // October.
    let covers = |sheet: &vmate_domain::pages::mess_menu::MessSheet| {
        sheet.month.or(menu.month).is_none_or(|m| m == month)
            && menu.year.is_none_or(|y| y == year)
            && sheet.has_day(dom)
    };
    // The picked sheet when it is still there (even if it does not cover
    // the day: the student's pick is not silently swapped); with no pick,
    // or a pick the workbook no longer carries, the first sheet that
    // covers the day instead of blindly the first sheet, which may be
    // another month's and would answer null for a covered day.
    let Some(sheet) = menu
        .sheets
        .iter()
        .find(|s| Some(s.name.as_str()) == picked)
        .or_else(|| menu.sheets.iter().find(|s| covers(s)))
        .or_else(|| menu.sheets.first())
    else {
        return Value::Null;
    };
    if !covers(sheet) {
        return Value::Null;
    }
    // `window_at`, not a zip: saved timings may hold fewer than four
    // windows (a legacy two-window file is valid), and zipping silently
    // dropped Snacks/Dinner instead of falling back to their defaults.
    let meals: Vec<Value> = Meal::ALL
        .into_iter()
        .map(|meal| {
            let w = window_at(windows, meal);
            let dishes: Vec<Value> = sheet
                .items_for(dom, meal)
                .into_iter()
                .map(|i| json!({ "name": i.name, "nonVeg": i.non_veg }))
                .collect();
            json!({
                "meal": meal.label(), "start": hhmm(w.start), "end": hhmm(w.end), "dishes": dishes,
            })
        })
        .collect();
    json!({ "date": iso_date(i64::from(day)), "sheet": sheet.name, "meals": meals })
}

fn class_json(s: &ClassSlot, day: i32) -> Value {
    let room: Vec<&str> = [s.room.as_str(), s.block.as_str()]
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect();
    json!({
        "course": s.name, "code": s.code, "date": iso_date(i64::from(day)), "start": hhmm(s.start),
        "end": hhmm(s.end), "room": room.join(" "), "faculty": s.faculty,
        "lab": s.kind == ClassKind::Lab,
    })
}

/// HH:MM on a 24-hour clock. A corrupt cached minute outside the day is
/// clamped to it: `-30` formatted as `00:-30` and `1500` as `25:00`, neither
/// of which the assistant's schema can read as a time.
fn hhmm(minutes: i32) -> String {
    let minutes = minutes.clamp(0, 1440);
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// `LabFat` → `lab_fat`.
fn snake(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_uppercase() && i > 0 {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

/// Course weighted totals the assistant may relay: null with insights
/// off, and null before anything is assessed (`max_weighted` 0), where
/// "0 of 0" would read as scored nothing. A non-finite figure is drift,
/// never a total.
fn assessed_totals(insights: bool, weighted: f64, max_weighted: f64) -> (Option<f64>, Option<f64>) {
    if insights
        && weighted.is_finite()
        && weighted >= 0.0
        && max_weighted.is_finite()
        && max_weighted > 0.0
    {
        (Some(weighted), Some(max_weighted))
    } else {
        (None, None)
    }
}

/// A marks figure the assistant may relay: a negative or non-finite
/// value is corrupt-cache drift, relayed as null, never as a score.
fn sane_figure(figure: Option<f64>) -> Option<f64> {
    figure.filter(|figure| figure.is_finite() && *figure >= 0.0)
}

/// An assessment's maximum: the producer encodes an omitted maximum as
/// 0, which is no denominator, so it relays as null, never "out of 0".
fn assessment_max(max: f64) -> Option<f64> {
    (max.is_finite() && max > 0.0).then_some(max)
}

/// The attendance percent the assistant may relay. No figure is null,
/// never 0: a course with nothing held, or no ERP-reported percent with
/// insights off, must not read as 0% attendance. With insights on the
/// producer's `percent` is the reported figure or the computed one, and
/// the computed one is a 0.0 placeholder until a class is counted — so
/// a course whose total is all not-posted (sessions_held 0) and which
/// ERP printed no percent for has no figure either, while a reported
/// figure still relays as ERP showed it.
fn attendance_percent(
    total: i32,
    sessions_held: i32,
    percent: f64,
    reported_percent: Option<f64>,
    insights: bool,
) -> Option<f64> {
    if total <= 0 {
        return None;
    }
    // The reported figure is the producer's `percent` whenever ERP
    // printed one; the computed figure only fills in under insights.
    // A non-finite reported figure is drift, not a printed percent: it
    // must not block the computed fallback under insights.
    let figure = reported_percent
        .filter(|p| p.is_finite())
        .or_else(|| (insights && sessions_held > 0).then_some(percent));
    figure
        .filter(|p| p.is_finite())
        .map(|p| p.clamp(0.0, 100.0))
}

#[cfg(test)]
mod tests;
