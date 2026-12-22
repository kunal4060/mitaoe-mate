//! Attendance: debarments, each course's history, and the plan to stay above 75%.

use std::collections::HashMap;

use vtop_proto::types::{self as raw, AttendanceData, FullAttendanceData};

use super::{
    Attendance, AttendanceCourse, AttendanceDetail, AttendancePlan, AttendanceProjection,
    AttendedClass, ClassDay, ClassKind, ClassSlot, ClassStatus, Debar, GoalSplit, PlanDay,
    THRESHOLD, TimetableDay, minutes, person_name, split_course_name,
};
use crate::calendar::{SemesterCalendar, exam_name};

impl Debar {
    /// "CAT - II : Debarred & Permitted" → CAT-II, permitted, next FAT.
    pub fn parse(raw: &str) -> Option<Self> {
        let lower = raw.to_lowercase();
        // Word-spaced form, so "not  debarred", "not-debarred" and
        // "not permitted" all read as the negations they are: a status
        // saying the student is NOT debarred must not debar them here.
        let words = lower
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { ' ' })
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if !words.contains("debar")
            || words.contains("not debar")
            || words.contains("no debar")
            || words.contains("never debar")
            // The same negation with a word between, or prefixed:
            // "No longer debarred" and "Non-debarred" debarred here.
            || words.contains("no longer debar")
            || words.contains("not currently debar")
            || words.contains("non debar")
            // The same negation with "yet"/"been" between: "Not yet
            // debarred" and "Never been debarred" debarred here.
            || words.contains("not yet debar")
            || words.contains("not been debar")
            || words.contains("never been debar")
            || words.contains("not ever debar")
            // Lifted/revoked, or answered "No": the debarment is over
            // or never was, not current.
            || words.contains("debarment lifted")
            || words.contains("debarment revoked")
            || words.contains("debarment removed")
            || words.contains("debarment cleared")
            || words.contains("debarment withdrawn")
            || words.contains("debarment cancelled")
            || words.contains("debarment canceled")
            || words.contains("debarred false")
            || words.contains("debarment false")
            // ("Debarred & No longer permitted" is still debarred.)
            || (format!(" {words} ").contains(" debarred no ")
                && !words.contains("debarred no longer"))
            || format!(" {words} ").contains(" debarment nil ")
            || format!(" {words} ").contains(" debarment none ")
        {
            return None;
        }
        let exam = raw
            .split_once(':')
            .map(|(exam, _)| exam_name(exam))
            .filter(|exam| !exam.is_empty());
        let next_exam = match exam.as_deref().unwrap_or_default() {
            "CAT-I" => Some("CAT-II".to_string()),
            "CAT-II" => Some("FAT".to_string()),
            _ => None,
        };
        Some(Self {
            exam,
            // "Not Permitted" contains "permit" negated, however spaced.
            permitted: words.contains("permit")
                && !words.contains("not permit")
                && !words.contains("non permit")
                && !words.contains("no longer permit")
                && !words.contains("not at all permit")
                && !words.contains("not yet permit")
                && !words.contains("never permit")
                && !words.contains("permission denied")
                && !words.contains("permission refused")
                && !words.contains("permission rejected")
                && !format!(" {words} ").contains(" permitted no ")
                && !words.contains("permitted false"),
            next_exam,
        })
    }

    /// [`AttendanceCourse::debar_line`] for a course standing at `plan`.
    fn line(&self, plan: &Standing, lab: bool) -> String {
        let mut parts = vec![match &self.exam {
            Some(exam) => format!("Debarred for {exam}"),
            None => "Debarred".to_string(),
        }];
        if self.permitted {
            parts.push("Permitted".to_string());
        }
        if let Some(next) = &self.next_exam {
            parts.push(if plan.safe {
                format!("Clear for {next}")
            } else {
                let n = plan.must_attend;
                format!("Clear for {next} after {n}{} more", labs(lab, n))
            });
        }
        parts.join(" · ")
    }
}

/// Puts each held class's status from `histories` (by course code and
/// kind, as [`AttendanceDetail::classes`]) on `days`: the history row of
/// that date with the same slot, else the same start, else the next unused
/// one. Not posted stays none.
pub fn fill_posted(
    days: &mut [TimetableDay],
    histories: &HashMap<(String, ClassKind), Vec<AttendedClass>>,
) {
    for day in days {
        // Start clean: a re-run with fresher histories must not leave a
        // stale status on a class that no longer matches (or no longer
        // meets) — the old row would read as today's posting.
        for class in &mut day.classes {
            class.posted = None;
        }
        // Match in phases across the whole day — exact slot first, then start
        // time, then any unused row — so an early class with no exact row
        // cannot steal the row a later class matches exactly. A matched row
        // whose status is not posted yet still uses the row up.
        let mut used: HashMap<(String, ClassKind), Vec<usize>> = HashMap::new();
        let mut matched: Vec<bool> = vec![false; day.classes.len()];
        for phase in 0..3 {
            for (at, class) in day.classes.iter_mut().enumerate() {
                if class.state != ClassDay::Held || matched.get(at).copied().unwrap_or(true) {
                    continue;
                }
                let key = (class.slot.code.clone(), class.slot.kind);
                let Some(rows) = histories.get(&key) else {
                    continue;
                };
                let used = used.entry(key).or_default();
                let pick = rows
                    .iter()
                    .enumerate()
                    .filter(|(i, row)| row.day == day.day && !used.contains(i))
                    .find(|(_, row)| match phase {
                        0 => row.slot == class.slot.slot,
                        1 => row.start == Some(class.slot.start),
                        _ => true,
                    })
                    .map(|(i, row)| (i, row.status));
                if let Some((i, status)) = pick {
                    used.push(i);
                    if let Some(flag) = matched.get_mut(at) {
                        *flag = true;
                    }
                    class.posted = status;
                }
            }
        }
    }
}

/// Whether a saved history matches `course`'s summary: as many classes
/// attended (present or on duty) and listed (posted or not) as VTOP counts.
/// History rows are sessions and a lab summary counts periods, so an odd
/// lab total/attended (one period of a session posted) can never match by
/// doubling the rows: compare in sessions instead — listed rows against
/// the total rounded up, attended rows against the attended count rounded
/// either way. A history behind the summary is fetched again.
pub fn history_in_sync(course: &AttendanceCourse, classes: &[AttendedClass]) -> bool {
    let factor: i64 = if course.kind == ClassKind::Lab { 2 } else { 1 };
    // i64 throughout: a huge cached history cast to i32 wraps and could
    // spuriously "match" a drifted summary.
    let attended_rows = classes
        .iter()
        .filter(|class| {
            matches!(
                class.status,
                Some(ClassStatus::Present | ClassStatus::OnDuty)
            )
        })
        .count() as i64;
    let total = i64::from(course.total.max(0));
    // Impossible counts cap at held, as everywhere else: 50 attended of
    // 40 held syncs with a full 40-row history, not with nothing ever.
    let attended = i64::from(course.attended.max(0)).min(total);
    classes.len() as i64 == (total + factor - 1) / factor
        && (attended / factor..=(attended + factor - 1) / factor).contains(&attended_rows)
}

/// The last day VTOP's summary covers: the latest class in a history that
/// matches it.
pub fn counted_through(course: &AttendanceCourse, classes: &[AttendedClass]) -> Option<i32> {
    history_in_sync(course, classes)
        .then(|| classes.iter().map(|class| class.day).max())
        .flatten()
}

/// Where a course stands against 75%, with the strict arithmetic of the
/// attendance calculator.
#[derive(Debug, PartialEq)]
pub(super) struct Standing {
    pub(super) safe: bool,
    pub(super) can_skip: i32,
    pub(super) must_attend: i32,
    pub(super) advice: String,
}

/// The standing for `attended` of `total` classes. VTOP's `reported`
/// percentage decides safe or not (it is what debars); the counts only say
/// by how much, and never contradict it.
/// `lab` names the unit in the advice ("Attend 2 labs").
pub(super) fn standing(attended: i32, total: i32, reported: Option<f64>, lab: bool) -> Standing {
    // Impossible counts (attended above held) cap at held, as in
    // `project_attendance`: 50 of 40 is not headroom to skip 26.
    let t = i128::from(total.max(0));
    let a = i128::from(attended.max(0)).min(t);
    let threshold = i128::from(THRESHOLD);
    let complement = 100 - threshold;
    let by_counts = t == 0 || 100 * a >= threshold * t;
    let safe =
        match reported.filter(|percent| percent.is_finite() && (0.0..=100.0).contains(percent)) {
            Some(percent) if t > 0 => percent >= f64::from(THRESHOLD),
            _ => by_counts,
        };
    let (can_skip, must_attend) = if safe {
        let skip = if t == 0 {
            0
        } else {
            (100 * a - threshold * t).div_euclid(threshold)
        };
        (i32::try_from(skip.max(0)).unwrap_or(i32::MAX), 0)
    } else {
        let need = (threshold * t - 100 * a + complement - 1).div_euclid(complement);
        (0, i32::try_from(need.max(1)).unwrap_or(i32::MAX))
    };
    let advice = match () {
        _ if t == 0 => "No classes yet".to_string(),
        _ if !safe => format!("Attend {must_attend}{}", labs(lab, must_attend)),
        _ if can_skip == 0 => "Don't skip".to_string(),
        _ => format!("Can skip {can_skip}{}", labs(lab, can_skip)),
    };
    Standing {
        safe,
        can_skip,
        must_attend,
        advice,
    }
}

/// " lab" / " labs" after a count for labs, which count in sessions;
/// nothing for theory.
fn labs(lab: bool, n: i32) -> &'static str {
    match (lab, n) {
        (false, _) => "",
        (true, 1) => " lab",
        (true, _) => " labs",
    }
}

/// The longest run of present or on duty in `classes` (day, start, status),
/// by time; only an absence breaks it, and classes not posted yet or
/// cancelled neither extend nor break it. Its length, first day and last day.
pub fn longest_run(classes: &[(i32, Option<i32>, Option<ClassStatus>)]) -> Option<(i32, i32, i32)> {
    let mut classes = classes.to_vec();
    classes.sort_by_key(|&(day, start, _)| (day, start));
    let (mut best, mut run) = (None, None);
    for (day, _, status) in classes {
        match status {
            None | Some(ClassStatus::Other) => {}
            Some(ClassStatus::Present | ClassStatus::OnDuty) => {
                let (length, first, _) = run.unwrap_or((0, day, day));
                let next = (length + 1, first, day);
                run = Some(next);
                if best.is_none_or(|(most, _, _)| next.0 > most) {
                    best = Some(next);
                }
            }
            Some(ClassStatus::Absent) => run = None,
        }
    }
    best
}

/// The total VTOP's whole-number `reported` percentage of `attended` is
/// over: the largest from `attended` to `total` that gives it, rounded up as
/// VTOP rounds (31 of 34 is 92%). VTOP's total counts classes not posted
/// yet, its percentage does not. `total` when nothing matches.
pub(super) fn counted_total(attended: i32, total: i32, reported: Option<f64>) -> i32 {
    if attended < 0 || total <= 0 {
        return total;
    }
    let Some(percent) = reported.filter(|percent| percent.is_finite() && percent.fract() == 0.0)
    else {
        return total;
    };
    // Solved, not scanned: a drifted total near i32::MAX whose matching
    // counted value sits near `attended` would otherwise walk billions of
    // candidates on every attendance parse. ceil(100a/t) == p (p >= 1)
    // exactly when p-1 < 100a/t <= p, i.e. ceil(100a/p) <= t and, for
    // p >= 2, t <= floor((100a-1)/(p-1)); p == 1 needs t >= 100a.
    // attended == 0 reads 0% over any total, and a percent outside
    // 1..=100 matches nothing over t >= attended: both keep `total`.
    if attended == 0 || !(1.0..=100.0).contains(&percent) {
        return total;
    }
    let p = percent as i64;
    let a = i64::from(attended) * 100;
    let lo = i64::from(attended.max(1)).max((a + p - 1) / p);
    let hi = if p == 1 {
        i64::from(total)
    } else {
        i64::from(total).min((a - 1) / (p - 1))
    };
    if hi >= lo {
        i32::try_from(hi).unwrap_or(total)
    } else {
        total
    }
}

/// Attended, held and not-posted counts in sessions: labs meet in two-period
/// sessions VTOP counts twice (an odd held or unposted count rounds up, an odd
/// attended count down).
pub(super) fn course_sessions(
    attended: i32,
    total: i32,
    counted: i32,
    lab: bool,
) -> (i32, i32, i32) {
    let attended = attended.max(0);
    let total = total.max(0);
    // Counted is the posted part of total, so outside 0..=total it is
    // drift (a corrupt cache reaching the projection/plan maths): fall
    // back to total, as `counted_total` does when nothing matches,
    // rather than reading held above total or no classes at all.
    let counted = if (0..=total).contains(&counted) {
        counted
    } else {
        total
    };
    let unposted = total - counted;
    let (attended, held, unposted) = if lab {
        (
            attended / 2,
            ((i64::from(counted) + 1) / 2) as i32,
            ((i64::from(unposted) + 1) / 2) as i32,
        )
    } else {
        (attended, counted, unposted)
    };
    // Impossible counts cap at held, so no surface reads 50 of 40
    // attended or a negative missed count.
    (attended.min(held), held, unposted)
}

/// Exact attendance percentage (not VTOP's rounded figure) and 75% standing
/// after attending `attend`, missing `skip`, and turning `od` absences into
/// present (sessions for labs).
#[cfg_attr(feature = "ffi", boltffi::export)]
pub fn project_attendance(
    course: AttendanceCourse,
    attend: i32,
    skip: i32,
    od: i32,
) -> AttendanceProjection {
    let attend = attend.max(0);
    let skip = skip.max(0);
    let (base_attended, base_held, _) = course_sessions(
        course.attended,
        course.total,
        course.counted,
        course.kind == ClassKind::Lab,
    );
    // Impossible counts (attended above held) cap at held, and OD
    // converts absences that exist: 30 of 40 with 20 OD pending is
    // 40 of 40 = 100%, never 50 of 40 = 125%.
    let base_attended = base_attended.min(base_held);
    let od = od.max(0).min(base_held - base_attended);
    let base_percent = if base_held == 0 {
        0.0
    } else {
        f64::from(base_attended) * 100.0 / f64::from(base_held)
    };
    let total = i64::from(base_held) + i64::from(attend) + i64::from(skip);
    let (percent, safe, attended, total, projected_tenths) = if total <= 0 {
        (0.0, true, 0, 0, 0)
    } else {
        let attended = i64::from(base_attended) + i64::from(attend) + i64::from(od);
        let percent = attended as f64 * 100.0 / total as f64;
        (
            percent,
            i128::from(attended) * 100 >= i128::from(total) * i128::from(THRESHOLD),
            i32::try_from(attended).unwrap_or(i32::MAX),
            i32::try_from(total).unwrap_or(i32::MAX),
            tenths_of(attended, total),
        )
    };
    let base_tenths = tenths_of(i64::from(base_attended), i64::from(base_held));
    // No classes held yet means no base figure to move from: attending
    // the first class is 100%, not "+100" over an invented 0% base.
    let delta = (base_held > 0).then(|| projected_tenths - base_tenths);
    AttendanceProjection {
        base_percent,
        percent,
        safe,
        attended,
        total,
        base_label: tenths_text(base_tenths),
        label: tenths_text(projected_tenths),
        delta_label: delta.filter(|delta| *delta != 0).map(|delta| {
            format!(
                "{}{}",
                if delta > 0 { "+" } else { "−" },
                tenths_text(delta.abs())
            )
        }),
    }
}

/// `attended`/`total` in whole tenths of a percent, cut rather than
/// rounded, in exact integer arithmetic: a float percent plus a nudge
/// reads 749,999,999 of 1,000,000,000 (74.9999999%, below the line) as
/// "75", contradicting the exact `safe` beside it.
fn tenths_of(attended: i64, total: i64) -> i64 {
    if total <= 0 || attended <= 0 {
        return 0;
    }
    i64::try_from(i128::from(attended) * 1000 / i128::from(total)).unwrap_or(i64::MAX)
}

/// Tenths as text, the decimal left out when it is 0: 749 → "74.9", 750 → "75".
fn tenths_text(tenths: i64) -> String {
    let sign = if tenths < 0 { "−" } else { "" };
    let abs = tenths.unsigned_abs();
    if abs % 10 == 0 {
        format!("{sign}{}", abs / 10)
    } else {
        format!("{sign}{}.{}", abs / 10, abs % 10)
    }
}

/// To finish at `goal`% with `attended` of `held` and `left` still to come:
/// how many must be attended (none when attending all still falls short) and
/// how many can be missed. Strict arithmetic at the chosen goal.
#[cfg_attr(feature = "ffi", boltffi::export)]
pub fn attendance_goal_split(goal: i32, attended: i32, held: i32, left: i32) -> GoalSplit {
    let held = held.max(0);
    let (g, a, h, l) = (
        i128::from(goal.max(0)),
        // Attended above held is impossible counts, not headroom:
        // 50 of 40 with 10 left at a 90% goal still needs 5 of them.
        i128::from(attended.max(0).min(held)),
        i128::from(held),
        i128::from(left.max(0)),
    );
    let total = h + l;
    let need = (g * total - 100 * a + 99).div_euclid(100).max(0);
    GoalSplit {
        must_attend: (need <= l).then_some(i32::try_from(need).unwrap_or(i32::MAX)),
        can_miss: i32::try_from((l - need).clamp(0, l)).unwrap_or(i32::MAX),
    }
}

/// The course's plans from `today` at `minute` (local, India): classes of
/// its kind in `slots` on each day `calendar` holds them (a lab session is
/// one slot), today's only when not started; until the next exam and until
/// the last class day. Not posted: what VTOP lists as such, plus the classes
/// held after `counted_through` (the last day VTOP's summary covers) up to
/// now. Strict 75% arithmetic, like the calculator.
pub fn attendance_plans(
    course: &AttendanceCourse,
    slots: &[ClassSlot],
    calendar: &SemesterCalendar,
    today: i32,
    minute: i32,
    counted_through: Option<i32>,
) -> Vec<AttendancePlan> {
    let Some(last) = calendar.last_class_day() else {
        return Vec::new();
    };
    let lab = course.kind == ClassKind::Lab;
    let (attended, held, unposted) =
        course_sessions(course.attended, course.total, course.counted, lab);
    let attended = attended.min(held);
    let mine: Vec<&ClassSlot> = slots
        .iter()
        .filter(|slot| slot.code == course.code && slot.kind == course.kind)
        .collect();
    let meetings = |day: i32| -> Vec<&&ClassSlot> {
        let weekday = calendar.weekday_of(day);
        mine.iter().filter(|slot| slot.day == weekday).collect()
    };
    // Walk the calendar's listed class days, never the raw day range:
    // holds_classes is false off them, and a drifted calendar (or a
    // counted_through near i32::MIN) would otherwise iterate billions
    // of empty days on every attendance parse.
    let class_days = calendar.class_days();
    // With none counted, an empty history has no last day: VTOP counts
    // nothing before the first class day, so every class since is unposted.
    // Once its kind's classes are over a course VTOP never counted is not
    // tracked there, so nothing is left to post.
    // shortcut: a course added in Add/Drop counts the days before it joined,
    // until VTOP posts its first class; upgrade if VTOP gives a join date.
    let counted_through = counted_through.or_else(|| {
        (course.total == 0
            && class_days
                .iter()
                .any(|&day| (today..=last).contains(&day) && calendar.holds_classes(day, lab)))
        .then(|| calendar.first_class_day())
        .flatten()
        .map(|day| day.saturating_sub(1))
    });
    // Held since the summary's last day, not on VTOP yet. Saturating
    // throughout: a drifted total near i32::MAX makes unposted nearly
    // that large, and upcoming + unposted must not wrap negative and
    // read as nothing left to attend.
    let unposted = unposted.saturating_add(
        counted_through
            .filter(|&through| through < today)
            .map_or(0, |through| {
                class_days
                    .iter()
                    .copied()
                    .filter(|&day| day > through && day <= today.min(last))
                    .filter(|&day| calendar.holds_classes(day, lab))
                    .map(|day| {
                        meetings(day)
                            .into_iter()
                            .filter(|slot| day < today || slot.start <= minute)
                            .count() as i32
                    })
                    .fold(0i32, i32::saturating_add)
            }),
    );
    let upcoming = |until_day: i32| -> Vec<PlanDay> {
        class_days
            .iter()
            .copied()
            .filter(|&day| day >= today && day < until_day.min(last.saturating_add(1)))
            .filter(|&day| calendar.holds_classes(day, lab))
            .map(|day| {
                let weekday = calendar.weekday_of(day);
                let classes = mine
                    .iter()
                    .filter(|slot| slot.day == weekday && (day > today || slot.start > minute))
                    .count() as i32;
                PlanDay { day, classes }
            })
            .filter(|day| day.classes > 0)
            .collect()
    };
    let plan = |until: Option<String>, until_day: i32| {
        let days = upcoming(until_day);
        let upcoming: i32 = days
            .iter()
            .map(|day| day.classes)
            .fold(0i32, i32::saturating_add);
        let left = upcoming.saturating_add(unposted);
        let split = attendance_goal_split(THRESHOLD, attended, held, left);
        let (a, t, l) = (i64::from(attended), i64::from(held), i64::from(left));
        let total = t + l;
        AttendancePlan {
            semester_over: until.is_none() && left == 0,
            until,
            until_day,
            attended,
            held,
            upcoming,
            unposted,
            can_miss: split.can_miss,
            must_attend: split.must_attend,
            best_percent: if total == 0 {
                0.0
            } else {
                (a + l) as f64 / total as f64 * 100.0
            },
            days,
        }
    };
    let mut plans = Vec::new();
    if let Some((day, name)) = calendar
        .upcoming_exam(today)
        .filter(|(day, _)| *day <= last)
    {
        plans.push(plan(Some(name), day));
    }
    plans.push(plan(None, last.saturating_add(1)));
    plans
}

impl From<AttendanceData> for Attendance {
    fn from(data: AttendanceData) -> Self {
        let course = |record: raw::AttendanceRecord| {
            // "31.0" is 31 classes, not 0: a decimal-spelled count
            // parsed as i32 failed and read as no classes at all.
            let count = |raw: &str| {
                let raw = raw.trim();
                raw.parse::<i32>()
                    .ok()
                    .or_else(|| {
                        raw.parse::<f64>().ok().and_then(|value| {
                            (value.is_finite() && value.fract() == 0.0)
                                .then(|| i32::try_from(value as i64).ok())
                                .flatten()
                                .filter(|_| value.abs() <= f64::from(i32::MAX))
                        })
                    })
                    .unwrap_or(0)
                    .max(0)
            };
            let attended = count(&record.classes_attended);
            let total = count(&record.total_classes);
            let lab = vtop_proto::classify_course_type(&record.course_type)
                == vtop_proto::CourseTypeKind::Lab;
            let reported: Option<f64> = record
                .attendance_percentage
                .replace('%', "")
                .trim()
                .parse::<f64>()
                .ok()
                // A percent outside 0–100 is drift, not a standing:
                // fall back to the counts like a missing figure.
                .filter(|percent| percent.is_finite() && (0.0..=100.0).contains(percent));
            let counted = counted_total(attended, total, reported);
            let (sessions_attended, sessions_held, sessions_unposted) =
                course_sessions(attended, total, counted, lab);
            let plan = standing(sessions_attended, sessions_held, reported, lab);
            let computed = if counted == 0 {
                0.0
            } else {
                (f64::from(attended) / f64::from(counted) * 100.0).clamp(0.0, 100.0)
            };
            let (code, name) = split_course_name(&record.course_name, &record.course_code);
            let debar = Debar::parse(&record.debar_status);
            let debar_line = debar.as_ref().map(|debar| debar.line(&plan, lab));
            let raw_debar_status = match record.debar_status.trim() {
                "" | "-" => String::new(),
                text => text.to_string(),
            };
            AttendanceCourse {
                key: super::course_key(&code, &record.course_type),
                code,
                name,
                kind: if lab {
                    ClassKind::Lab
                } else {
                    ClassKind::Theory
                },
                category: record.category,
                faculty: person_name(&record.faculty_detail),
                attended,
                total,
                counted,
                sessions_attended,
                sessions_held,
                sessions_unposted,
                percent: reported.unwrap_or(computed),
                reported_percent: reported,
                safe: plan.safe,
                can_skip: plan.can_skip,
                must_attend: plan.must_attend,
                advice: plan.advice,
                debarred: debar.is_some(),
                debar,
                debar_line,
                raw_debar_status,
                course_id: record.course_id,
                course_type: record.course_type,
            }
        };
        // Two rows of one code and kind would share a key (and one history);
        // tell repeats apart by course id, then by a counter.
        let mut keys = std::collections::HashSet::new();
        let courses = data
            .records
            .into_iter()
            .map(course)
            .map(|mut course| {
                if !keys.insert(course.key.clone()) {
                    let base = if course.course_id.trim().is_empty() {
                        course.key.clone()
                    } else {
                        format!("{}.{}", course.key, course.course_id.trim())
                    };
                    let mut candidate = base.clone();
                    let mut n = 2;
                    while !keys.insert(candidate.clone()) {
                        candidate = format!("{base}.{n}");
                        n += 1;
                    }
                    course.key = candidate;
                }
                course
            })
            .collect();
        Self {
            semester_id: data.semester_id,
            // A corrupt update_time past i64::MAX is not the far future
            // (never stale) nor a negative wrap: epoch, so it refetches.
            updated_at: i64::try_from(data.update_time).unwrap_or(0),
            courses,
        }
    }
}

impl AttendanceDetail {
    pub fn new(
        course: AttendanceCourse,
        data: FullAttendanceData,
        plans: Vec<AttendancePlan>,
    ) -> Self {
        let mut classes: Vec<AttendedClass> = data
            .records
            .into_iter()
            .filter_map(|record| {
                let day = history_day(&record.date)?;
                // "WED / 11:00-12:40"
                let time = record.day_time.rsplit('/').next().unwrap_or_default();
                let (start, end) = time.split_once('-').unzip();
                Some(AttendedClass {
                    day,
                    weekday: i32::from(vtop_proto::dates::weekday(i64::from(day)).mon0()),
                    slot: record.slot,
                    start: start.and_then(minutes),
                    end: end.and_then(minutes),
                    status: {
                        // The leading word decides: "Absent (Medical)"
                        // and "On Duty (OD)" are that status, not Other
                        // (which neither counts nor breaks a streak).
                        let lower = record.status.to_lowercase();
                        let words: Vec<&str> = lower
                            .split(|c: char| !c.is_alphanumeric())
                            .filter(|word| !word.is_empty())
                            .collect();
                        match words.as_slice() {
                            ["present", ..] | ["marked", "present", ..] => {
                                Some(ClassStatus::Present)
                            }
                            ["on", "duty", ..]
                            | ["onduty", ..]
                            | ["od", ..]
                            | ["marked", "on", "duty", ..] => Some(ClassStatus::OnDuty),
                            // "Not Present" is an absence, not Other
                            // (which neither counts nor breaks a streak).
                            ["absent", ..] | ["marked", "absent", ..] | ["not", "present", ..] => {
                                Some(ClassStatus::Absent)
                            }
                            ["not", "posted", ..] | ["notposted", ..] | [] => None,
                            _ => Some(ClassStatus::Other),
                        }
                    },
                    remark: record.remark,
                })
            })
            .collect();
        classes.sort_by_key(|class| (std::cmp::Reverse(class.day), std::cmp::Reverse(class.start)));
        let posted = || classes.iter().filter_map(|class| class.status);
        let count = |status| posted().filter(|&posted| posted == status).count() as i32;
        Self {
            course,
            updated_at: i64::try_from(data.update_time).unwrap_or(0),
            present: count(ClassStatus::Present),
            on_duty: count(ClassStatus::OnDuty),
            absent: count(ClassStatus::Absent),
            streak: posted()
                .filter(|&status| status != ClassStatus::Other)
                .take_while(|status| matches!(status, ClassStatus::Present | ClassStatus::OnDuty))
                .count() as i32,
            last_missed: classes
                .iter()
                .find(|class| class.status == Some(ClassStatus::Absent))
                .map(|class| class.day),
            classes,
            plans,
        }
    }
}

/// A history date, "19-11-2025" or "01-Jul-2026", as days since 1970-01-01.
pub fn history_day(raw: &str) -> Option<i32> {
    let mut parts = raw.trim().split('-').map(str::trim);
    // Digits only, and exactly three parts: a signed field ("+19-11-2025")
    // or a trailing part ("19-11-2025-extra") is drift, not a date.
    let digits = |part: &str| {
        (!part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
            .then(|| part.parse::<i64>().ok())
            .flatten()
    };
    let day: i64 = digits(parts.next()?)?;
    let month_part = parts.next()?;
    let month: i64 = match digits(month_part) {
        Some(month) => month,
        None => i64::from(vtop_proto::dates::parse_month_prefix_ci(month_part)?),
    };
    let year_part = parts.next()?;
    // The year is YYYY: a two-digit year read as year 25 (or a five-digit
    // one as the far future) sorts the class millennia from its day.
    if year_part.len() != 4 {
        return None;
    }
    let year: i64 = digits(year_part)?;
    if parts.next().is_some() {
        return None;
    }
    if !(-1_000_000..=1_000_000).contains(&year) {
        return None;
    }
    let max_day = vtop_proto::dates::days_in_month(year, month)?;
    if !(1..=max_day).contains(&day) {
        return None;
    }
    i32::try_from(vtop_proto::dates::day_number(day, month, year)).ok()
}
