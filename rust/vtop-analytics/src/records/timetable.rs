//! The agenda built from the weekly timetable, and each course's next class.

use std::collections::{HashMap, HashSet};

use vtop_proto::dates::{self, Weekday};
use vtop_proto::types::TimetableData;

use super::{
    ClassDay, ClassKind, ClassSlot, Course, DayClass, ExamStart, NextClass, Timetable,
    TimetableDay, credits, minutes, person_name,
};
use crate::calendar::SemesterCalendar;

/// `count` days of the weekly timetable from epoch day `from_day`, shaped by
/// the academic calendar when there is one (holidays and exams have no
/// classes, labs on Lab FAT days are the lab exam, working days follow the
/// weekday they name).
pub fn timetable_days(
    slots: &[ClassSlot],
    from_day: i32,
    count: i32,
    calendar: Option<&SemesterCalendar>,
) -> Vec<TimetableDay> {
    let calendar = calendar.filter(|calendar| !calendar.is_empty());
    // The weekdays each course has labs on, for its Lab FAT day.
    let lab_days = |code: &str| -> Vec<i32> {
        slots
            .iter()
            .filter(|slot| slot.kind == ClassKind::Lab && slot.code == code)
            .map(|slot| slot.day)
            .collect()
    };
    let state = |slot: &ClassSlot, day: i32| match calendar {
        Some(calendar) => {
            let lab = slot.kind == ClassKind::Lab;
            calendar.class_day(
                day,
                lab,
                &if lab {
                    lab_days(&slot.code)
                } else {
                    Vec::new()
                },
            )
        }
        None => ClassDay::Held,
    };
    let schedule = |day: i32| -> Vec<&ClassSlot> {
        let weekday = calendar.map_or_else(
            || i32::from(dates::weekday(i64::from(day)).mon0()),
            |calendar| calendar.weekday_of(day),
        );
        slots.iter().filter(|slot| slot.day == weekday).collect()
    };
    let last_day = calendar.and_then(SemesterCalendar::last_class_day);
    // Days from `from_day` to the last class day on which a class meets.
    // Walk the listed class days, not the raw range: off them every
    // slot is Off (the range ends at a listed day, so the calendar
    // covers it), and a drifted far-future last day would otherwise
    // iterate billions of empty days.
    let class_days: Vec<i32> = match (calendar, last_day) {
        (Some(calendar), Some(last)) => calendar
            .class_days()
            .into_iter()
            .filter(|&day| (from_day..=last).contains(&day))
            .filter(|&day| {
                schedule(day)
                    .iter()
                    .any(|slot| state(slot, day) != ClassDay::Off)
            })
            .collect(),
        _ => Vec::new(),
    };
    // The day each course (code, kind) meets for the last time, looking back
    // from the last class day.
    let mut last_class: HashMap<(&str, ClassKind), i32> = HashMap::new();
    if let (Some(last), Some(first)) = (
        last_day,
        calendar.and_then(SemesterCalendar::first_class_day),
    ) {
        let courses = slots
            .iter()
            .map(|slot| (slot.code.as_str(), slot.kind))
            .collect::<HashSet<_>>()
            .len();
        // Listed class days only, newest first (Held happens nowhere
        // else at or before the last class day): the raw day-by-day
        // walk back is unbounded on a drifted calendar.
        if let Some(calendar) = calendar {
            for day in calendar
                .class_days()
                .into_iter()
                .rev()
                .filter(|&day| (first..=last).contains(&day))
            {
                if last_class.len() >= courses {
                    break;
                }
                for slot in schedule(day) {
                    if state(slot, day) == ClassDay::Held {
                        last_class
                            .entry((slot.code.as_str(), slot.kind))
                            .or_insert(day);
                    }
                }
            }
        }
    }
    (from_day..from_day.saturating_add(count.max(0)))
        .map(|day| {
            let classes: Vec<DayClass> = schedule(day)
                .into_iter()
                .map(|slot| {
                    let state = state(slot, day);
                    DayClass {
                        slot: slot.clone(),
                        state,
                        last_class: state == ClassDay::Held
                            && last_class.get(&(slot.code.as_str(), slot.kind)) == Some(&day),
                        posted: None,
                    }
                })
                .collect();
            let (mark, title) = calendar
                .and_then(|calendar| calendar.mark_on(day))
                .map_or((None, None), |(mark, title)| (Some(mark), Some(title)));
            let named = calendar.is_some_and(|calendar| calendar.day_named(day));
            let is_lab_fat = mark == Some(crate::records::CalendarMark::LabFat);
            TimetableDay {
                day,
                holds_theory: match calendar {
                    Some(calendar) if calendar.covers(day) => calendar.holds_classes(day, false),
                    _ => !classes.is_empty(),
                },
                classes,
                mark,
                title,
                named,
                is_lab_fat,
                last_class_day: last_day == Some(day),
                papers: Vec::new(),
                class_days_left: (class_days.len() - class_days.partition_point(|&d| d <= day))
                    as i32,
                upcoming_exam: calendar
                    .and_then(|calendar| calendar.upcoming_exam(day))
                    .map(|(day, name)| ExamStart { name, day }),
            }
        })
        .collect()
}

/// The next class of each course from `now_unix` (local time at
/// `utc_offset_minutes`), soonest first; a class today counts once it has
/// not started yet. Without a calendar, the weekly timetable a week ahead.
/// With one, four weeks ahead by its rules, as in [`timetable_days`]:
/// holidays, exams and no-class days skipped, working days following
/// another day's order, labs stopping at the Lab FAT.
pub fn next_classes(
    slots: &[ClassSlot],
    now_unix: i64,
    utc_offset_minutes: i32,
    calendar: Option<&SemesterCalendar>,
) -> Vec<NextClass> {
    let calendar = calendar.filter(|calendar| !calendar.is_empty());
    // Saturating and clamped: an extreme now/offset must not overflow
    // (panic in debug, wrap in release) or cast-wrap to a wrong day.
    let local = now_unix.saturating_add(i64::from(utc_offset_minutes) * 60);
    let today = i32::try_from(local.div_euclid(86_400)).unwrap_or(if local < 0 {
        i32::MIN
    } else {
        i32::MAX
    });
    let minute = (local.rem_euclid(86_400) / 60) as i32;
    let lab_days = |code: &str| -> Vec<i32> {
        slots
            .iter()
            .filter(|slot| slot.kind == ClassKind::Lab && slot.code == code)
            .map(|slot| slot.day)
            .collect()
    };
    let mut next: Vec<NextClass> = Vec::new();
    for days_ahead in 0..=if calendar.is_some() { 28 } else { 7 } {
        let day = today.saturating_add(days_ahead);
        let order = calendar.map_or_else(
            || i32::from(dates::weekday(i64::from(day)).mon0()),
            |calendar| calendar.weekday_of(day),
        );
        let mut meeting: Vec<&ClassSlot> = slots
            .iter()
            .filter(|slot| slot.day == order && (days_ahead > 0 || slot.start > minute))
            .collect();
        meeting.sort_by_key(|slot| slot.start);
        for slot in meeting {
            if next
                .iter()
                .any(|known| known.code == slot.code && known.kind == slot.kind)
            {
                continue;
            }
            let lab = slot.kind == ClassKind::Lab;
            let held = calendar.is_none_or(|calendar| {
                calendar.class_day(
                    day,
                    lab,
                    &if lab {
                        lab_days(&slot.code)
                    } else {
                        Vec::new()
                    },
                ) == ClassDay::Held
            });
            if held {
                next.push(NextClass {
                    code: slot.code.clone(),
                    kind: slot.kind,
                    days_ahead,
                    start: slot.start,
                });
            }
        }
    }
    next.sort_by_key(|class| (class.days_ahead, class.start));
    next
}

impl From<TimetableData> for Timetable {
    fn from(data: TimetableData) -> Self {
        let mut slots: Vec<ClassSlot> = data
            .slots
            .into_iter()
            .filter_map(|slot| {
                let slot_kind = if slot.kind == vtop_proto::types::ClassKind::Lab {
                    vtop_proto::CourseTypeKind::Lab
                } else {
                    vtop_proto::classify_course_type(&slot.course_type)
                };
                // Prefer the matching component's credits from `data.courses` so already-cached
                // timetables where an Embedded Project row overwrote Theory's slot credits heal immediately.
                let slot_credits = data
                    .courses
                    .iter()
                    .find(|course| {
                        course.course_code == slot.course_code
                            && vtop_proto::classify_course_type(&course.course_type) == slot_kind
                    })
                    .and_then(|course| credits(&course.credits))
                    .or_else(|| credits(&slot.credits));
                let start = minutes(&slot.start_time)?;
                let end = minutes(&slot.end_time)?;
                // A reversed/zero range is not a class: keeping it poisons every
                // remaining/countdown/duration computed from it downstream.
                if end <= start {
                    return None;
                }
                Some(ClassSlot {
                    day: i32::from(Weekday::parse_short_ascii_ci(slot.day.trim())?.mon0()),
                    start,
                    end,
                    code: slot.course_code,
                    name: slot.name,
                    kind: slot.kind.into(),
                    room: slot.room_no,
                    block: slot.block,
                    slot: slot.slot,
                    faculty: person_name(&slot.faculty),
                    credits: slot_credits,
                })
            })
            .collect();
        slots.sort_by_key(|slot| (slot.day, slot.start));
        // An exact duplicate row is one class listed twice, not two:
        // it would double in the agenda (next/ffcs already dedupe).
        let mut unique: Vec<ClassSlot> = Vec::with_capacity(slots.len());
        for slot in slots {
            if !unique.contains(&slot) {
                unique.push(slot);
            }
        }
        let slots = unique;
        // Join back-to-back periods of the same lab into one session. VTOP's lab
        // grid leaves a minute or two between periods (08:01-08:49, then
        // 08:51-09:40), so that much of a gap still merges; anything wider, or
        // another room/faculty, is a second session — the same lab code again
        // in the afternoon must not merge across the break into one
        // mega-session covering it.
        let mut merged: Vec<ClassSlot> = Vec::with_capacity(slots.len());
        for slot in slots {
            match merged.last_mut() {
                Some(prev)
                    if prev.day == slot.day
                        && prev.kind == ClassKind::Lab
                        && slot.kind == ClassKind::Lab
                        && prev.code == slot.code
                        && (0..=2).contains(&(slot.start - prev.end))
                        && prev.room == slot.room
                        && prev.block == slot.block
                        && prev.faculty == slot.faculty =>
                {
                    prev.end = slot.end;
                    prev.slot = format!("{}+{}", prev.slot, slot.slot);
                }
                _ => merged.push(slot),
            }
        }
        let courses = data
            .courses
            .into_iter()
            .map(|course| Course {
                kind: if vtop_proto::classify_course_type(&course.course_type)
                    == vtop_proto::CourseTypeKind::Lab
                {
                    ClassKind::Lab
                } else {
                    ClassKind::Theory
                },
                credits: credits(&course.credits),
                code: course.course_code,
                name: course.name,
            })
            .collect();
        Self {
            semester_id: data.semester_id,
            updated_at: i64::try_from(data.update_time).unwrap_or(0),
            slots: merged,
            courses,
        }
    }
}
