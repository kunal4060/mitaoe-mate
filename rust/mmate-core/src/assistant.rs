//! Answers for Android's assistant (app functions): the saved timetable, attendance, exams,
//! marks, grades and academic calendar as JSON, read only and never from the
//! network. Kotlin's `AssistantFunctions` checks the setting and the arguments and hands the JSON
//! on; the field names are its schema, described in its KDoc. The demo
//! account (and its RAM-only preview) is refused with a labelled payload:
//! its fictional sample data must never reach the assistant as the
//! student's real classes, attendance, marks or grades.

use page_client::dates::iso_date;
use serde_json::{Value, json};

use crate::Core;
use crate::now::{self};
use erp_analytics::records::{ClassKind, ClassSlot};
use mmate_domain::now::AssistantAsk;
use mmate_domain::now::ClassUp;

impl Core {
    /// `ask`'s answer as JSON; `null` when nothing is saved for it. In the
    /// demo account or its preview every ask gets the labelled refusal
    /// below instead of the bundle's fictional figures: the assistant
    /// relays what it is handed as the student's own, with no demo label
    /// of its own, and an empty answer would read as "no classes / no
    /// marks" — also false. Checked here, where the signed-in identity
    /// is known, not in Kotlin, whose account view can still be the
    /// cold-start placeholder when the assistant service wakes the app.
    pub fn assistant(&self, flow: String, ask: AssistantAsk) -> String {
        if self.is_demo() || self.is_demo_preview() {
            return json!({
                "demo": true,
                "data": Value::Null,
                "note": "MITAOE Mate is showing its demo account's fictional sample data, \
                         not the student's real data. Nothing real is available to relay.",
            })
            .to_string();
        }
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
            // Clean bridge record: the percent relayed is the
            // ERP-printed one; absent stays null, never a computed
            // figure in its place and never 0.
            AssistantAsk::Attendance => self
                .cached_attendance(flow)
                .map(|a| a.courses)
                .unwrap_or_default()
                .into_iter()
                .map(|c| {
                    json!({
                        "course": c.course_name, "code": c.course_code,
                        "lab": c.course_type.eq_ignore_ascii_case("lab"),
                        "attended": c.classes_present, "total": c.classes_total,
                        "percent": c.erp_percent.filter(|p| p.is_finite()).map(|p| p.clamp(0.0, 100.0)),
                    })
                })
                .collect(),
            AssistantAsk::AttendancePlan => self.attendance_plan_json(flow, insights),
            AssistantAsk::Exams { include_past } => {
                // Clean bridge record: no venue/seat/session/reporting
                // exists to report (seats live on the Admit Card page),
                // so those schema fields stay empty, never invented.
                let exams = self
                    .cached_exams(flow)
                    .map(|schedule| schedule.exams)
                    .unwrap_or_default();
                let mut papers = Vec::new();
                for p in exams {
                    let day = page_client::dates::parse_iso_date(&p.date)
                        .and_then(|d| i32::try_from(d).ok());
                    // A corrupt end before the start must not call a
                    // paper that is sitting now already over.
                    let ends = [p.end_min, p.start_min]
                        .into_iter()
                        .flatten()
                        .map(i32::from)
                        .max()
                        .unwrap_or(1440);
                    let ahead = day.is_none_or(|d| d > today || (d == today && ends > minute));
                    if !(ahead || include_past) {
                        continue;
                    }
                    papers.push(json!({
                        "exam": p.registration_kind,
                        "course": p.course_name.clone().unwrap_or_else(|| p.course_code.clone()),
                        "code": p.course_code,
                        "lab": p.course_code.ends_with('L'),
                        "date": day.map(|d| iso_date(i64::from(d))),
                        "start": p.start_min.map(|m| hhmm(i32::from(m))),
                        "end": p.end_min.map(|m| hhmm(i32::from(m))),
                        "reporting": Value::Null,
                        "session": "", "venue": "", "seat": "",
                    }));
                }
                Value::Array(papers)
            }
            AssistantAsk::Marks => self
                .cached_marks(flow)
                .map(|m| m.courses)
                .unwrap_or_default()
                .into_iter()
                .map(|m| {
                    // Clean bridge record: the ERP prints obtained
                    // only (maxima only from a detail popup) and no
                    // weightage exists, so the schema's weightage
                    // fields stay null, never invented. `weighted`
                    // carries the obtained total of the declared
                    // components, insights-gated as before;
                    // undeclared is null, never 0.
                    let weighted = if insights {
                        sane_figure(m.obtained_total.map(f64::from))
                    } else {
                        None
                    };
                    let assessments: Vec<Value> = m
                        .components
                        .into_iter()
                        .map(|a| {
                            json!({
                                "title": a.assessment_type,
                                "scored": sane_figure(a.obtained.map(f64::from)),
                                "max": a.max.map(f64::from).filter(|max| *max > 0.0),
                                "weightage": Value::Null,
                                "weighted": Value::Null,
                                "status": if a.is_declared { "Declared" } else { "Not declared" },
                            })
                        })
                        .collect();
                    json!({
                        "course": m.course_name.clone().unwrap_or_else(|| m.course_code.clone()),
                        "code": m.course_code,
                        "lab": m.course_code.ends_with('L'),
                        "weighted": weighted,
                        "maxWeighted": Value::Null,
                        "percent": sane_figure(
                            m.percent_of_declared_max.map(f64::from).filter(|_| insights),
                        ),
                        "assessments": assessments,
                    })
                })
                .collect(),
            // Printed Result Details figures only, display-only:
            // SGPA/CGPA exactly as the ERP printed them, never
            // recomputed and never planned from (MITAOE's
            // grade-point/CGPA rules are unverified). The
            // per-semester summaries are the history.
            AssistantAsk::Grades => self.cached_results(flow).map_or(Value::Null, |r| {
                let semesters: Vec<Value> = r
                    .summaries
                    .into_iter()
                    .map(|s| {
                        json!({
                            "session": s.session, "section": s.section,
                            "sgpa": s.sgpa.filter(|_| insights), "cgpa": s.cgpa,
                            "registeredCourses": s.registered_courses,
                            "failedCourses": s.failed_courses,
                            "registeredCredits": s.registered_credits,
                            "earnedCredits": s.earned_credits,
                            "resultDate": s.result_date,
                        })
                    })
                    .collect();
                let courses: Vec<Value> = r
                    .courses
                    .into_iter()
                    .map(|c| {
                        json!({
                            "code": c.course_code, "title": c.course_name,
                            "credits": c.credits, "grade": c.grade,
                        })
                    })
                    .collect();
                json!({
                    "semester": r.semester, "session": r.session,
                    "sgpa": r.sgpa.filter(|_| insights), "cgpa": r.cgpa,
                    "isPublished": r.is_published,
                    "totalCredits": r.total_credits,
                    "semesters": semesters, "courses": courses,
                })
            }),
            AssistantAsk::Calendar {
                from_days_from_today,
                days,
            } => {
                let from = today.saturating_add(from_days_from_today.clamp(-3660, 3660));
                let days = days.clamp(0, 3660);
                // The light clean calendar: holidays and exam
                // sittings only — no instructional/no-class marks
                // exist to relay, and none are invented. A raw-text
                // date cannot sit in the asked window, so it is out.
                self.cached_calendar(flow)
                    .map(|c| c.events)
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|event| {
                        mmate_domain::foundations::dates::iso_day_number(&event.date)
                            .and_then(|day| i32::try_from(day).ok())
                            .is_some_and(|day| {
                                (from..from.saturating_add(days)).contains(&day)
                            })
                    })
                    .map(|event| {
                        let mark = snake(&format!("{:?}", event.kind));
                        json!({ "date": event.date, "mark": mark, "title": event.title })
                    })
                    .collect()
            }
        };
        answer.to_string()
    }
}

impl Core {
    fn attendance_plan_json(&self, _flow: String, _insights: bool) -> Value {
        // No plan verdicts while MITAOE's threshold and OD rule are
        // unmeasured: unknown rule means no verdict (the clean
        // planner maths is `mmate_domain::attendance_planner`, for
        // when the rule is measured). Empty, never a guessed
        // skip/attend figure.
        json!([])
    }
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

/// A marks figure the assistant may relay: a negative or non-finite
/// value is corrupt-cache drift, relayed as null, never as a score.
fn sane_figure(figure: Option<f64>) -> Option<f64> {
    figure.filter(|figure| figure.is_finite() && *figure >= 0.0)
}

#[cfg(test)]
mod tests;
