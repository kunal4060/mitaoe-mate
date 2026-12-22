//! VITian's answers as the pages VTOP's parsers give, written the same way so that switching
//! between the two reports no change that did not happen.
//!
//! VITian's lists disagree on which semester is current and can mix two, so every mapper keeps
//! only the requested semester's rows and gives none without any: an empty page would overwrite a
//! good one. What VITian leaves out is kept from `existing`, the page as saved, when it is the same
//! semester's.

use std::collections::{HashMap, HashSet};

use vtop_proto::dates::Weekday;
use vtop_proto::parser::marks::in_fixed_order;
use vtop_proto::types::{
    AttendanceData, AttendanceRecord, ClassKind, ExamScheduleData, ExamScheduleRecord,
    FullAttendanceData, FullAttendanceRecord, MarksData, MarksRecord, MarksRecordEach, MentorData,
    MentorMessage, PerExamScheduleRecord, ProfileField, SemesterData, SemesterInfo,
    TimetableCourse, TimetableData, TimetableSlot,
};
use vtop_proto::{CourseTypeKind, classify_course_type};

use crate::wire::{
    AllDayTimetableResponse, AttendanceCalculatorResponse, AttendanceViewResponse, ExamPaperRow,
    ExamScheduleResponse, MarksResponse, ProctorDetailResponse, ProctorMessageResponse,
    RegisteredCourse, RegisteredCoursesResponse, SemesterListResponse, VitianAttendanceMeta,
};

/// Minutes by which VITian's and VTOP's times for one class may differ (VTOP starts some at
/// 11:01); a class that really moves goes further.
const SAME_CLASS: i32 = 10;
/// A lab period, in minutes.
const PERIOD: i32 = 50;
/// Most rows one mapper will read from an answer (or a saved page).
/// A student's pages hold tens of rows; the 16 MiB body cap alone
/// still lets a broken/hostile answer carry tens of thousands,
/// and several mappers match rows against saved/registered lists —
/// past this cap the page is refused whole (the saved page stands)
/// instead of being matched quadratically or published bloated.
const MAX_ROWS: usize = 5_000;

/// VTOP's long name for a course type: "ETH" is "Embedded Theory".
fn full_type(course_type: &str) -> &str {
    match course_type {
        "ETH" => "Embedded Theory",
        "ELA" => "Embedded Lab",
        "EPJ" => "Embedded Project",
        "TH" => "Theory Only",
        "LO" => "Lab Only",
        "SS" => "Soft Skill",
        other => other,
    }
}

/// "04:00 PM" or "16:00" as minutes since midnight.
fn minutes(raw: &str) -> Option<i32> {
    let upper = raw.trim().to_ascii_uppercase();
    let (clock, shift) = if let Some(clock) = upper.strip_suffix("PM") {
        (clock, Some(12))
    } else if let Some(clock) = upper.strip_suffix("AM") {
        (clock, Some(0))
    } else {
        (upper.as_str(), None)
    };
    let (hour, minute) = clock.trim().split_once(':')?;
    // Printed shape only (`hh:mm`, as the API writes it): a bare
    // integer parse read `8:5`, `+8:00` and `08:005` as real times.
    let printed = |field: &str, widths: std::ops::RangeInclusive<usize>| {
        widths.contains(&field.len()) && field.bytes().all(|b| b.is_ascii_digit())
    };
    if !printed(hour, 1..=2) || !printed(minute, 2..=2) {
        return None;
    }
    let (hour, minute): (i32, i32) = (hour.parse().ok()?, minute.parse().ok()?);
    let hour = match shift {
        Some(shift) if (1..=12).contains(&hour) => hour % 12 + shift,
        Some(_) => return None,
        None => hour,
    };
    ((0..24).contains(&hour) && (0..60).contains(&minute)).then_some(hour * 60 + minute)
}

fn hh_mm(minutes: i32) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// "88.0" as "88"; text that is no number as it is.
fn short_number(raw: &str) -> String {
    // An integer keeps every digit: through f64 a long count would come
    // back rounded (99999999999999999999 as 100000000000000000000).
    let digits = raw.strip_prefix(['+', '-']).unwrap_or(raw);
    if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
        let trimmed = digits.trim_start_matches('0');
        if trimmed.is_empty() {
            return "0".into();
        }
        return if raw.starts_with('-') {
            format!("-{trimmed}")
        } else {
            trimmed.to_string()
        };
    }
    // Finite only: "NaN"/"inf" parse as f64 but are not counts or percents,
    // and must stay as the raw text rather than become a number.
    match raw.parse::<f64>() {
        Ok(n) if n.is_finite() => n.to_string(),
        _ => raw.to_string(),
    }
}

/// [`short_number`], a missing count as 0.
fn count(raw: &str) -> String {
    if raw.is_empty() {
        "0".into()
    } else {
        short_number(raw)
    }
}

/// An attendance percentage with its `%`: only a finite number earns
/// one — `NaN`/`inf`/text stay as printed, never `NaN%`.
fn percent_label(raw: &str) -> String {
    let percent = short_number(raw);
    let numeric = raw.parse::<f64>().is_ok_and(|n| n.is_finite());
    if percent.is_empty() || !numeric {
        percent
    } else {
        format!("{percent}%")
    }
}

fn or_dash(raw: &str) -> String {
    if raw.is_empty() { "-" } else { raw }.to_string()
}

/// Two spellings of one person: titles, dots, case and word order aside.
fn same_person(a: &str, b: &str) -> bool {
    let words = |name: &str| {
        let mut words: Vec<String> = name
            .split(|c: char| !c.is_alphanumeric())
            .map(str::to_lowercase)
            .filter(|w| !matches!(w.as_str(), "" | "dr" | "prof" | "mr" | "mrs" | "ms"))
            .collect();
        words.sort();
        words
    };
    // Two title-only/empty names are not the same person.
    let (a, b) = (words(a), words(b));
    !a.is_empty() && a == b
}

/// The faculty as VTOP writes them, "Name - SCHOOL". VITian has the name only: the same person
/// stays as saved, and another takes over the school, since a course rarely leaves it.
fn faculty(name: &str, saved: &str) -> String {
    let (saved_name, school) = saved.rsplit_once(" - ").unwrap_or((saved, ""));
    if name.is_empty() || same_person(name, saved) || same_person(name, saved_name) {
        saved.to_string()
    } else if school.is_empty() || name.contains(" - ") {
        name.to_string()
    } else {
        format!("{name} - {school}")
    }
}

/// "CB - 423" as its block and room; a room without a block has "".
fn block_and_room(raw: &str) -> (&str, &str) {
    raw.split_once('-')
        .map_or(("", raw), |(block, room)| (block.trim(), room.trim()))
}

/// Puts `items` in the order they were saved in, new ones last.
/// Keyed lookup, not a scan per item: both lists are
/// server/cache-controlled, so the pairwise form was quadratic in
/// exactly the sizes a broken answer can reach.
fn in_saved_order<T, S, K: Eq + std::hash::Hash>(
    items: &mut [T],
    saved: &[S],
    item_key: impl Fn(&T) -> K,
    saved_key: impl Fn(&S) -> K,
) {
    let mut positions: HashMap<K, usize> = HashMap::new();
    for (index, entry) in saved.iter().enumerate() {
        positions.entry(saved_key(entry)).or_insert(index);
    }
    items.sort_by_cached_key(|item| {
        positions
            .get(&item_key(item))
            .copied()
            .unwrap_or(usize::MAX)
    });
}

/// The requested semester's registered courses.
fn registered_in<'a>(
    registered: &'a RegisteredCoursesResponse,
    semester: &str,
) -> Vec<&'a RegisteredCourse> {
    registered
        .course_page
        .iter()
        .filter(|c| &*c.semester_sub_id == semester)
        .collect()
}

pub fn map_semesters(resp: &SemesterListResponse, now_unix: u64) -> Option<SemesterData> {
    if resp.semester_list.len() > MAX_ROWS {
        return None;
    }
    let mut seen: HashSet<String> = HashSet::new();
    let semesters: Vec<SemesterInfo> = resp
        .semester_list
        .iter()
        .filter(|s| !s.semester_sub_id.is_empty())
        // A duplicated id would mark two semesters current downstream.
        .filter(|s| seen.insert(s.semester_sub_id.to_string()))
        .map(|s| SemesterInfo {
            id: s.semester_sub_id.to_string(),
            // As VTOP's parser does.
            name: s.semester_description.replace("- AMR", ""),
        })
        .collect();
    (!semesters.is_empty()).then_some(SemesterData {
        semesters,
        update_time: now_unix,
    })
}

/// The attendance summary, and for each course what its class-by-class page is asked for with.
pub fn map_attendance(
    resp: &AttendanceViewResponse,
    registered_courses: &RegisteredCoursesResponse,
    requested_semester: &str,
    existing: Option<&AttendanceData>,
    now_unix: u64,
) -> Option<(AttendanceData, Vec<VitianAttendanceMeta>)> {
    if requested_semester.is_empty()
        || resp.view_attendance_cal.len() > MAX_ROWS
        || registered_courses.course_page.len() > MAX_ROWS
        || existing.is_some_and(|e| e.records.len() > MAX_ROWS)
    {
        return None;
    }
    let saved = existing
        .filter(|e| e.semester_id == requested_semester)
        .map_or(&[][..], |e| &e.records);
    let registered = registered_in(registered_courses, requested_semester);
    // First match wins, as the scans these replace did.
    let mut saved_by_course: HashMap<(&str, &str), &AttendanceRecord> = HashMap::new();
    for record in saved {
        saved_by_course
            .entry((&record.course_id, &record.course_type))
            .or_insert(record);
    }
    let mut registered_by_class_type: HashMap<(&str, &str), &RegisteredCourse> = HashMap::new();
    let mut registered_by_class: HashMap<&str, &RegisteredCourse> = HashMap::new();
    for &course in &registered {
        registered_by_class_type
            .entry((&course.class_id, &course.course_type))
            .or_insert(course);
        registered_by_class
            .entry(&course.class_id)
            .or_insert(course);
    }
    let mut paired: Vec<(AttendanceRecord, VitianAttendanceMeta)> = Vec::new();
    // One summary row per course+type: an exact repeat (a merged
    // duplicate group, an extraction repeat) is one row, and a
    // conflicting second row for the same course is drift the
    // whole page must not publish over a good saved one.
    let mut seen_rows: HashMap<(String, String), Vec<String>> = HashMap::new();
    for row in &resp.view_attendance_cal {
        if &*row.semester_sub_id != requested_semester {
            continue;
        }
        // A row naming no course/class/slot cannot be placed or
        // asked about class-by-class; publishing it would overwrite
        // a good page with a blank record and empty calculator ids.
        if row.course_id.is_empty()
            || row.class_id.is_empty()
            || row.course_code.is_empty()
            || row.course_type.is_empty()
            || row.slot_name.is_empty()
        {
            return None;
        }
        let fingerprint = vec![
            row.class_group_id.to_string(),
            row.course_code.to_string(),
            row.course_title.to_string(),
            row.class_id.to_string(),
            row.slot_name.to_string(),
            row.attendance_slot.to_string(),
            row.pattern_id.to_string(),
            row.total_student_units.to_string(),
            row.total_units.to_string(),
            row.attendance_percentage.to_string(),
        ];
        match seen_rows.entry((row.course_id.to_string(), row.course_type.to_string())) {
            std::collections::hash_map::Entry::Occupied(seen) => {
                if *seen.get() == fingerprint {
                    continue;
                }
                return None;
            }
            std::collections::hash_map::Entry::Vacant(slot) => {
                slot.insert(fingerprint);
            }
        }
        let was = saved_by_course
            .get(&(&*row.course_id, &*row.course_type))
            .copied();
        let course = registered_by_class_type
            .get(&(&*row.class_id, &*row.course_type))
            .copied()
            .or_else(|| registered_by_class.get(&*row.class_id).copied());
        let room = course.map_or("", |c| block_and_room(&c.room_number).1);
        // "AP2026272000055 - B2+TB2 - 315".
        // Only the saved room is kept when VITian names none: keeping the
        // whole saved code would also keep its old slot after a slot change.
        let saved_room = was
            .filter(|_| room.is_empty())
            .and_then(|was| was.course_code.strip_prefix(&*row.class_id))
            .and_then(|rest| rest.strip_prefix(" - "))
            .and_then(|rest| rest.rsplit_once(" - "))
            .map(|(_, room)| room)
            .filter(|room| !room.is_empty());
        let course_code = format!(
            "{} - {} - {}",
            row.class_id,
            row.slot_name,
            saved_room.map_or_else(|| or_dash(room), str::to_string)
        );
        let percent = percent_label(&row.attendance_percentage);
        let record = AttendanceRecord {
            serial: String::new(),
            category: was.map_or_default(|r| r.category.clone()),
            course_name: format!(
                "{} - {} - {}",
                row.course_code,
                row.course_title,
                full_type(&row.course_type)
            ),
            course_code,
            course_type: row.course_type.to_string(),
            faculty_detail: faculty(
                course.map_or("", |c| &c.emp_name),
                was.map_or("", |r| &r.faculty_detail),
            ),
            classes_attended: count(&row.total_student_units),
            total_classes: count(&row.total_units),
            attendance_percentage: percent,
            attendence_fat_cat: was.map_or_else(|| "-".into(), |r| r.attendence_fat_cat.clone()),
            debar_status: was.map_or_else(|| "-".into(), |r| r.debar_status.clone()),
            course_id: row.course_id.to_string(),
        };
        paired.push((
            record,
            VitianAttendanceMeta {
                course_id: row.course_id.to_string(),
                course_type: row.course_type.to_string(),
                semester_sub_id: row.semester_sub_id.to_string(),
                class_id: row.class_id.to_string(),
                attendance_slot: row.attendance_slot.to_string(),
                pattern_id: row.pattern_id,
                class_group_id: row.class_group_id.to_string(),
            },
        ));
    }
    if paired.is_empty() {
        return None;
    }
    // Records and their calculator metas move together, so a caller
    // zipping the two lists cannot pair a course with another's ids.
    in_saved_order(
        &mut paired,
        saved,
        |(r, _)| (r.course_id.clone(), r.course_type.clone()),
        |s| (s.course_id.clone(), s.course_type.clone()),
    );
    let (mut records, metas): (Vec<_>, Vec<_>) = paired.into_iter().unzip();
    for (n, record) in (1..).zip(&mut records) {
        record.serial = format!("{n}");
    }
    let data = AttendanceData {
        records,
        semester_id: requested_semester.to_string(),
        update_time: now_unix,
    };
    Some((data, metas))
}

/// One course's classes. The rows name no semester: the request's [`VitianAttendanceMeta`] does,
/// so it must be `requested_semester`'s. VITian has no remarks: a class keeps its saved one while
/// its status stays the same.
pub fn map_full_attendance(
    resp: &AttendanceCalculatorResponse,
    requested_semester: &str,
    course_id: &str,
    course_type: &str,
    existing: Option<&FullAttendanceData>,
    now_unix: u64,
) -> Option<FullAttendanceData> {
    if requested_semester.is_empty()
        || course_id.is_empty()
        || course_type.is_empty()
        || resp.attendance_detail.is_empty()
        || resp.attendance_detail.len() > MAX_ROWS
        || existing.is_some_and(|e| e.records.len() > MAX_ROWS)
    {
        return None;
    }
    let saved = existing
        .filter(|e| {
            e.semester_id == requested_semester
                && e.course_id == course_id
                && e.course_type == course_type
        })
        .map_or(&[][..], |e| &e.records);
    // First saved remark per class identity, as the scan did.
    let mut saved_remarks: HashMap<(&str, &str, &str, &str), &str> = HashMap::new();
    for record in saved {
        saved_remarks
            .entry((&record.date, &record.slot, &record.day_time, &record.status))
            .or_insert(&record.remark);
    }
    let mut records = Vec::new();
    for (n, row) in (1..).zip(&resp.attendance_detail) {
        // A class with no date or no status is not a class record;
        // publishing it overwrites the saved page with a blank row.
        if row.attendance_date.is_empty()
            || (row.attendance_status.is_empty() && row.attendance_status_description.is_empty())
        {
            return None;
        }
        records.push({
            let day = Weekday::parse_word_ascii_ci(&row.attendance_day)
                .map_or(&*row.attendance_day, |day| day.short())
                .to_uppercase();
            let time = row
                .class_time
                .split_once('-')
                .and_then(|(start, end)| Some((minutes(start)?, minutes(end)?)))
                .map_or_else(
                    || row.class_time.to_string(),
                    |(start, end)| format!("{}-{}", hh_mm(start), hh_mm(end)),
                );
            let day_time = format!("{day} / {time}");
            let status = class_status(&row.attendance_status_description, &row.attendance_status);
            let was = saved_remarks
                .get(&(
                    &*row.attendance_date,
                    &*row.attendance_slot,
                    day_time.as_str(),
                    status.as_str(),
                ))
                .copied();
            FullAttendanceRecord {
                serial: format!("{n}"),
                date: row.attendance_date.to_string(),
                slot: row.attendance_slot.to_string(),
                day_time,
                status,
                remark: was.map_or_default(str::to_string),
            }
        });
    }
    Some(FullAttendanceData {
        records,
        semester_id: requested_semester.to_string(),
        update_time: now_unix,
        course_id: course_id.to_string(),
        course_type: course_type.to_string(),
    })
}

/// A class's status in VTOP's words.
fn class_status(description: &str, code: &str) -> String {
    let said = if description.trim().is_empty() {
        code.trim()
    } else {
        description.trim()
    };
    // "On-Duty", "on_duty" and "O.D." are the same status as "On Duty".
    let key: String = said
        .chars()
        .filter(|c| !matches!(c, ' ' | '-' | '_' | '.'))
        .collect::<String>()
        .to_lowercase();
    match key.as_str() {
        "p" | "present" => "Present",
        "a" | "absent" => "Absent",
        "o" | "od" | "onduty" => "On Duty",
        _ => said,
    }
    .to_string()
}

/// The weekly timetable. None when a class cannot be placed (no course code, day or time): left
/// out, it would read as removed.
pub fn map_timetable(
    resp: &AllDayTimetableResponse,
    registered_courses: &RegisteredCoursesResponse,
    requested_semester: &str,
    existing: Option<&TimetableData>,
    now_unix: u64,
) -> Option<TimetableData> {
    let total_rows: usize = resp.time_table.0.iter().map(|(_, rows)| rows.len()).sum();
    if requested_semester.is_empty()
        || total_rows > MAX_ROWS
        || registered_courses.course_page.len() > MAX_ROWS
        || existing.is_some_and(|e| e.slots.len() > MAX_ROWS || e.courses.len() > MAX_ROWS)
    {
        return None;
    }
    let existing = existing.filter(|e| e.semester_id == requested_semester);
    let saved = existing.map_or(&[][..], |e| &e.slots);
    let registered = registered_in(registered_courses, requested_semester);
    let courses = timetable_courses(&registered, existing.map_or(&[], |e| &e.courses));
    // First match wins, as the scans these replace did; saved slots
    // grouped by course+kind instead of filtered per class row.
    let mut registered_by_class_type: HashMap<(&str, &str), &RegisteredCourse> = HashMap::new();
    let mut registered_by_class: HashMap<&str, &RegisteredCourse> = HashMap::new();
    for &course in &registered {
        registered_by_class_type
            .entry((&course.class_id, &course.course_type))
            .or_insert(course);
        registered_by_class
            .entry(&course.class_id)
            .or_insert(course);
    }
    let mut saved_by_course: HashMap<(&str, bool), Vec<&TimetableSlot>> = HashMap::new();
    for slot in saved {
        saved_by_course
            .entry((&slot.course_code, slot.kind == ClassKind::Lab))
            .or_default()
            .push(slot);
    }
    // Credits by course+type, first non-empty as the scan took.
    let mut credits_by_course: HashMap<(&str, &str), &str> = HashMap::new();
    for course in &courses {
        if !course.credits.is_empty() {
            credits_by_course
                .entry((&course.course_code, &course.course_type))
                .or_insert(&course.credits);
        }
    }

    // (weekday, start) beside each slot, to sort by.
    let mut slots: Vec<(u8, i32, TimetableSlot)> = Vec::new();
    // An exact repeat of a class row (a duplicated weekday group
    // merged by the wire layer) is one class, not two at once.
    let mut seen_rows: HashSet<Vec<String>> = HashSet::new();
    for (weekday, rows) in &resp.time_table.0 {
        for row in rows {
            if &*row.semester_sub_id != requested_semester {
                continue;
            }
            if !seen_rows.insert(vec![
                weekday.clone(),
                row.class_id.to_string(),
                row.course_code.to_string(),
                row.course_title.to_string(),
                row.course_type.to_string(),
                row.class_start_time.to_string(),
                row.class_end_time.to_string(),
                row.room_number.to_string(),
                row.slot_name.to_string(),
            ]) {
                continue;
            }
            // A class naming no class/title/type/slot cannot be
            // placed honestly; whole-or-none, as for its time.
            if row.class_id.is_empty()
                || row.course_title.is_empty()
                || row.course_type.is_empty()
                || row.slot_name.is_empty()
            {
                return None;
            }
            let weekday = Weekday::parse_word_ascii_ci(weekday.trim())?;
            let start = minutes(&row.class_start_time)?;
            let end = minutes(&row.class_end_time).filter(|&end| end > start)?;
            let course = registered_by_class_type
                .get(&(&*row.class_id, &*row.course_type))
                .copied()
                .or_else(|| registered_by_class.get(&*row.class_id).copied());
            let code = [Some(&row.course_code), course.map(|c| &c.course_code)]
                .into_iter()
                .flatten()
                .find(|code| !code.is_empty())?;
            let kind = match classify_course_type(&row.course_type) {
                CourseTypeKind::Lab => ClassKind::Lab,
                CourseTypeKind::Theory | CourseTypeKind::Project => ClassKind::Theory,
            };

            let of_course: Vec<&TimetableSlot> = saved_by_course
                .get(&(&**code, kind == ClassKind::Lab))
                .cloned()
                .unwrap_or_default();
            let periods = saved_periods(&of_course, weekday, start, end)
                .unwrap_or_else(|| split_periods(&row.slot_name, kind, start, end));
            // Another class of the course stands in for a new one.
            let like = periods
                .first()
                .and_then(|p| p.saved)
                .or(of_course.first().copied());

            let room_number = [Some(&row.room_number), course.map(|c| &c.room_number)]
                .into_iter()
                .flatten()
                .find(|room| !room.is_empty())
                .map_or("", |room| room);
            let (block, room) = block_and_room(room_number);
            let course_type = full_type(&row.course_type);
            for period in periods {
                let was = period.saved.or(like);
                slots.push((
                    weekday.mon0(),
                    period.start,
                    TimetableSlot {
                        serial: period.saved.map_or_default(|s| s.serial.clone()),
                        day: weekday.short().to_uppercase(),
                        slot: period.label,
                        course_code: code.to_string(),
                        course_type: row.course_type.to_string(),
                        room_no: if room.is_empty() {
                            was.map_or_default(|s| s.room_no.clone())
                        } else {
                            room.to_string()
                        },
                        block: vtop_block(block, was, saved.first()),
                        start_time: hh_mm(period.start),
                        end_time: hh_mm(period.end),
                        name: row.course_title.to_string(),
                        kind,
                        faculty: faculty(
                            course.map_or("", |c| &c.emp_name),
                            was.map_or("", |s| &s.faculty),
                        ),
                        credits: credits_by_course
                            .get(&(&**code, course_type))
                            .map(|credits| credits.to_string())
                            .unwrap_or_else(|| was.map_or_default(|s| s.credits.clone())),
                    },
                ));
            }
        }
    }
    if slots.is_empty() {
        return None;
    }
    // VTOP lists a day's theory, then its labs.
    slots.sort_by_key(|(day, start, slot)| (*day, slot.kind == ClassKind::Lab, *start));
    // A new slot's serial must not collide with a preserved VTOP serial,
    // and two preserved slots must not share one either (the same saved
    // slot matched twice): later duplicates are renumbered below.
    let mut used_serials: HashSet<String> = HashSet::new();
    for (_, _, slot) in &mut slots {
        if slot.serial.is_empty() {
            continue;
        }
        if !used_serials.insert(slot.serial.clone()) {
            slot.serial.clear();
        }
    }
    // One rising candidate, not a rescan (with a fresh allocation
    // per comparison) from 1 for every new slot.
    let mut next_serial = 1usize;
    Some(TimetableData {
        slots: slots
            .into_iter()
            .map(|(_, _, mut slot)| {
                if slot.serial.is_empty() {
                    while used_serials.contains(&next_serial.to_string()) {
                        next_serial += 1;
                    }
                    slot.serial = next_serial.to_string();
                    used_serials.insert(slot.serial.clone());
                    next_serial += 1;
                }
                slot
            })
            .collect(),
        courses,
        semester_id: requested_semester.to_string(),
        update_time: now_unix,
    })
}

/// Every registered course, those without a class in the week too; as saved when VITian lists none.
fn timetable_courses(
    registered: &[&RegisteredCourse],
    saved: &[TimetableCourse],
) -> Vec<TimetableCourse> {
    if registered.is_empty() {
        return saved.to_vec();
    }
    let mut saved_credits: HashMap<(&str, &str), &str> = HashMap::new();
    for course in saved {
        saved_credits
            .entry((&course.course_code, &course.course_type))
            .or_insert(&course.credits);
    }
    let mut seen: HashSet<(String, String)> = HashSet::new();
    let mut courses: Vec<TimetableCourse> = Vec::new();
    for c in registered {
        let mut course = TimetableCourse {
            course_code: c.course_code.to_string(),
            name: c.course_title.to_string(),
            course_type: full_type(&c.course_type).to_string(),
            credits: String::new(),
        };
        if !seen.insert((course.course_code.clone(), course.course_type.clone())) {
            continue;
        }
        if let Some(credits) =
            saved_credits.get(&(course.course_code.as_str(), course.course_type.as_str()))
        {
            course.credits = credits.to_string();
        }
        courses.push(course);
    }
    in_saved_order(
        &mut courses,
        saved,
        |c| (c.course_code.clone(), c.course_type.clone()),
        |s| (s.course_code.clone(), s.course_type.clone()),
    );
    courses
}

/// One slot's time and label, and the saved slot they are from.
struct Period<'a> {
    start: i32,
    end: i32,
    label: String,
    saved: Option<&'a TimetableSlot>,
}

/// The saved slots of a course that make up its class from `start` to `end`: one for theory, two
/// for a lab. They have VTOP's exact times and each day's own label, where VITian has "A1+TA1".
fn saved_periods<'a>(
    of_course: &[&'a TimetableSlot],
    weekday: Weekday,
    start: i32,
    end: i32,
) -> Option<Vec<Period<'a>>> {
    let mut periods: Vec<Period<'a>> = of_course
        .iter()
        .filter(|s| Weekday::parse_word_ascii_ci(s.day.trim()) == Some(weekday))
        .filter_map(|s| {
            Some(Period {
                start: minutes(&s.start_time)?,
                end: minutes(&s.end_time)?,
                label: s.slot.clone(),
                saved: Some(s),
            })
        })
        .filter(|p| p.end > p.start && p.start >= start - SAME_CLASS && p.end <= end + SAME_CLASS)
        .collect();
    periods.sort_by_key(|p| p.start);
    // The periods must tile the class: a gap (or an overlap) between two
    // saved slots of the course that day is two classes, not this one,
    // even when the first start and last end line up.
    let tiles = periods.windows(2).all(|pair| match pair {
        [before, after] => {
            (before.end - SAME_CLASS..=before.end + SAME_CLASS).contains(&after.start)
        }
        _ => true,
    });
    let fills = tiles
        && periods.first()?.start <= start + SAME_CLASS
        && periods.last()?.end >= end - SAME_CLASS;
    fills.then_some(periods)
}

/// A class not saved yet. VTOP has a slot for each period of a lab, VITian one for both, so
/// "L37+L38" is split when its labels are one per period.
fn split_periods(slot_name: &str, kind: ClassKind, start: i32, end: i32) -> Vec<Period<'static>> {
    let labels: Vec<&str> = slot_name.split('+').map(str::trim).collect();
    let periods = (end - start + PERIOD / 2) / PERIOD;
    // "L37+" would split into a period with no label: keep it whole.
    let labels = if kind == ClassKind::Lab
        && labels.iter().all(|label| !label.is_empty())
        && i32::try_from(labels.len()) == Ok(periods)
    {
        labels
    } else {
        vec![slot_name]
    };
    let length = (end - start) / i32::try_from(labels.len()).unwrap_or(1);
    let last = labels.len() - 1;
    (0..)
        .zip(labels.iter().enumerate())
        .map(|(n, (index, label))| Period {
            start: start + n * length,
            end: if index == last {
                end
            } else {
                start + (n + 1) * length
            },
            label: label.to_string(),
            saved: None,
        })
        .collect()
}

/// VITian's block as VTOP writes it: "CB" is "CB ALL", going by a saved slot.
/// `was` is this class's saved slot; `example` is any saved slot, used
/// only for the suffix shape — a class naming no block keeps its own
/// saved block or none, never an unrelated slot's.
fn vtop_block(block: &str, was: Option<&TimetableSlot>, example: Option<&TimetableSlot>) -> String {
    let own = was.map_or("", |s| s.block.trim());
    if block.is_empty() {
        return own.to_string();
    }
    let saved = if own.is_empty() {
        example.map_or("", |s| s.block.trim())
    } else {
        own
    };
    let (name, rest) = saved.split_once(' ').unwrap_or((saved, ""));
    if block.eq_ignore_ascii_case(name) {
        saved.to_string()
    } else {
        format!("{block} {rest}").trim_end().to_string()
    }
}

pub fn map_marks(
    resp: &MarksResponse,
    requested_semester: &str,
    existing: Option<&MarksData>,
    now_unix: u64,
) -> Option<MarksData> {
    let total_courses: usize = resp.0.iter().map(|(_, courses)| courses.len()).sum();
    let total_marks: usize = resp
        .0
        .iter()
        .flat_map(|(_, courses)| courses)
        .map(|c| c.student_mark_list.len())
        .sum();
    if requested_semester.is_empty()
        || total_courses > MAX_ROWS
        || total_marks > MAX_ROWS
        || existing.is_some_and(|e| e.records.len() > MAX_ROWS)
    {
        return None;
    }
    let saved = existing
        .filter(|e| e.semester_id == requested_semester)
        .map_or(&[][..], |e| &e.records);
    let mut records: Vec<MarksRecord> = Vec::new();
    // An exact repeat of a course (a duplicated semester group
    // merged by the wire layer) is one record, not two.
    let mut seen_courses: HashSet<Vec<String>> = HashSet::new();
    for c in resp
        .0
        .iter()
        .flat_map(|(_, courses)| courses)
        .filter(|c| &*c.semester_sub_id == requested_semester)
    {
        // A record naming no course/type cannot be matched to its
        // saved faculty or told from another blank record.
        if c.course_code.is_empty() || c.course_type.is_empty() {
            return None;
        }
        let mut fingerprint = vec![
            c.course_code.to_string(),
            c.course_title.to_string(),
            c.course_type.to_string(),
            c.slot_name.to_string(),
        ];
        for m in &c.student_mark_list {
            fingerprint.extend([
                m.mark_title.to_string(),
                m.marks_given.to_string(),
                m.max_mark.to_string(),
                m.weightage_percent.to_string(),
                m.weightage_mark_view.to_string(),
                m.student_status.to_string(),
                m.remark.to_string(),
            ]);
        }
        if !seen_courses.insert(fingerprint) {
            continue;
        }
        records.push(MarksRecord {
            serial: String::new(),
            coursecode: c.course_code.to_string(),
            coursetitle: c.course_title.to_string(),
            coursetype: full_type(&c.course_type).to_string(),
            faculity: String::new(),
            slot: c.slot_name.to_string(),
            marks: in_fixed_order(
                c.student_mark_list
                    .iter()
                    .map(|m| {
                        // Finite only: "NaN"/"inf" are not marks.
                        let scored = m.marks_given.parse::<f64>().ok().filter(|n| n.is_finite());
                        // VITian repeats the mark as its remark.
                        let echo = m.remark == m.marks_given
                            || scored.is_some_and(|n| m.remark.parse::<f64>() == Ok(n));
                        MarksRecordEach {
                            serial: String::new(),
                            markstitle: m.mark_title.to_string(),
                            maxmarks: short_number(&m.max_mark),
                            weightage: short_number(&m.weightage_percent),
                            status: match m.student_status.to_ascii_uppercase().as_str() {
                                "P" | "PRESENT" => "Present".into(),
                                "A" | "ABSENT" => "Absent".into(),
                                _ => m.student_status.to_string(),
                            },
                            // VTOP's "17.0", unlike its other numbers.
                            scoredmark: scored
                                .map_or_else(|| m.marks_given.to_string(), |n| format!("{n:?}")),
                            weightagemark: short_number(&m.weightage_mark_view),
                            remark: if echo {
                                String::new()
                            } else {
                                m.remark.to_string()
                            },
                        }
                    })
                    .collect(),
            ),
        });
    }
    if records.is_empty() {
        return None;
    }
    in_saved_order(
        &mut records,
        saved,
        |r| (r.coursecode.clone(), r.coursetype.clone()),
        |s| (s.coursecode.clone(), s.coursetype.clone()),
    );
    // First saved faculty per course+type, as the scan took.
    let mut saved_faculty: HashMap<(&str, &str), &str> = HashMap::new();
    for record in saved {
        saved_faculty
            .entry((&record.coursecode, &record.coursetype))
            .or_insert(&record.faculity);
    }
    for (n, record) in (1..).zip(&mut records) {
        record.serial = format!("{n}");
        if let Some(faculty) =
            saved_faculty.get(&(record.coursecode.as_str(), record.coursetype.as_str()))
        {
            record.faculity = faculty.to_string();
        }
    }
    Some(MarksData {
        records,
        semester_id: requested_semester.to_string(),
        update_time: now_unix,
    })
}

/// Names the faculty of courses [`map_marks`] had no saved one for.
pub fn fill_marks_faculty(marks: &mut MarksData, registered_courses: &RegisteredCoursesResponse) {
    if marks.records.len() > MAX_ROWS || registered_courses.course_page.len() > MAX_ROWS {
        return;
    }
    let registered = registered_in(registered_courses, &marks.semester_id);
    // First registered course per code+full-type, as the scan took.
    let mut faculty_by_course: HashMap<(String, String), &str> = HashMap::new();
    for &course in &registered {
        faculty_by_course
            .entry((
                course.course_code.to_string(),
                full_type(&course.course_type).to_string(),
            ))
            .or_insert(&course.emp_name);
    }
    for record in marks.records.iter_mut().filter(|r| r.faculity.is_empty()) {
        if let Some(name) =
            faculty_by_course.get(&(record.coursecode.clone(), record.coursetype.clone()))
        {
            record.faculity = name.to_string();
        }
    }
}

/// The exam schedule. VITian gives the reporting time with the seat: until it has one, a paper
/// whose date and time stand keeps the saved reporting time.
pub fn map_exam_schedule(
    resp: &ExamScheduleResponse,
    requested_semester: &str,
    existing: Option<&ExamScheduleData>,
    now_unix: u64,
) -> Option<ExamScheduleData> {
    let total_papers: usize = resp.0.iter().map(|(_, papers)| papers.len()).sum();
    let saved_papers: usize = existing.map_or(0, |e| e.exams.iter().map(|g| g.records.len()).sum());
    if requested_semester.is_empty() || total_papers > MAX_ROWS || saved_papers > MAX_ROWS {
        return None;
    }
    let existing = existing.filter(|e| e.semester_id == requested_semester);
    // First saved reporting time per paper identity, as the scan took.
    let mut saved_reporting: HashMap<(String, String, String, String), &str> = HashMap::new();
    if let Some(existing) = existing {
        for group in &existing.exams {
            for record in &group.records {
                saved_reporting
                    .entry((
                        group.exam_type.trim().to_string(),
                        record.course_id.clone(),
                        record.exam_date.clone(),
                        record.exam_time.clone(),
                    ))
                    .or_insert(&record.reporting_time);
            }
        }
    }
    let mut exams: Vec<PerExamScheduleRecord> = Vec::new();
    for (exam, papers) in &resp.0 {
        let requested: Vec<&ExamPaperRow> = papers
            .iter()
            .filter(|p| p.class_id.starts_with(requested_semester))
            .collect();
        if requested.is_empty() {
            continue;
        }
        // Papers under no exam name cannot be told from another
        // exam's; publishing them under a blank heading overwrites
        // a good schedule with an unlabelled one.
        if exam.trim().is_empty() {
            return None;
        }
        let mut records: Vec<ExamScheduleRecord> = Vec::new();
        // An exact repeat of a paper (a duplicated exam group
        // merged by the wire layer) is one paper, not two sittings.
        let mut seen_papers: HashSet<Vec<String>> = HashSet::new();
        for p in requested {
            if !seen_papers.insert(vec![
                p.course_code.to_string(),
                p.course_title.to_string(),
                p.course_type.to_string(),
                p.class_id.to_string(),
                p.slot.to_string(),
                p.exam_date.to_string(),
                p.exam_session.to_string(),
                p.exam_time.to_string(),
                p.venue.to_string(),
                p.seat_no.to_string(),
            ]) {
                continue;
            }
            let (seat_no, seat_location, mut reporting_time) = seat(&p.seat_no);
            if reporting_time.is_empty() {
                reporting_time = saved_reporting
                    .get(&(
                        exam.trim().to_string(),
                        p.class_id.to_string(),
                        p.exam_date.to_string(),
                        p.exam_time.to_string(),
                    ))
                    .copied()
                    .unwrap_or_default();
            }
            records.push(ExamScheduleRecord {
                serial: format!("{}", records.len() + 1),
                slot: p.slot.to_string(),
                course_name: p.course_title.to_string(),
                course_code: p.course_code.to_string(),
                course_type: p.course_type.to_string(),
                course_id: p.class_id.to_string(),
                exam_date: or_dash(&p.exam_date),
                exam_session: or_dash(&p.exam_session),
                reporting_time: or_dash(reporting_time),
                exam_time: or_dash(&p.exam_time),
                venue: or_dash(&p.venue),
                seat_location: or_dash(seat_location),
                seat_no: or_dash(seat_no),
            });
        }
        if !records.is_empty() {
            exams.push(PerExamScheduleRecord {
                exam_type: exam.trim().to_string(),
                records,
            });
        }
    }
    (!exams.is_empty()).then(|| ExamScheduleData {
        exams,
        semester_id: requested_semester.to_string(),
        update_time: now_unix,
    })
}

/// "30/R1C6/09:30 AM" as seat, place in the room and reporting time, blank where not given.
fn seat(raw: &str) -> (&str, &str, &str) {
    let parts: Vec<&str> = raw.splitn(3, '/').map(str::trim).collect();
    match parts.as_slice() {
        [time] if minutes(time).is_some() => ("", "", time),
        [seat] => (seat, "", ""),
        [seat, place] => (seat, place, ""),
        // A third part that is no time is not a reporting time: leave it
        // blank so the saved one (or "-") stands instead.
        [seat, place, time, ..] if minutes(time).is_some() => (seat, place, time),
        [seat, place, ..] => (seat, place, ""),
        [] => ("", "", ""),
    }
}

const FACULTY_ID: &str = "Faculty ID";

pub fn map_mentor(
    detail: &ProctorDetailResponse,
    messages: &ProctorMessageResponse,
    existing: Option<&MentorData>,
    now_unix: u64,
) -> Option<MentorData> {
    if detail.employee_id.is_empty()
        || detail.first_name.is_empty()
        || messages.proctor_message.len() > MAX_ROWS
        || existing.is_some_and(|e| e.details.len() > MAX_ROWS || e.messages.len() > MAX_ROWS)
    {
        return None;
    }
    let saved = |label: &str| {
        existing?
            .details
            .iter()
            .find(|f| f.label.trim().eq_ignore_ascii_case(label))
    };
    // Another mentor's department and intercom are not this one's.
    let same_mentor = saved(FACULTY_ID).is_some_and(|f| f.value.trim() == &*detail.employee_id);
    // VTOP's labels in its order; VITian has no department or intercom.
    let details = [
        (FACULTY_ID, &*detail.employee_id),
        ("Faculty Name", &*detail.first_name),
        ("Faculty Designation", &*detail.designation),
        ("School", &*detail.school),
        ("Cabin", &*detail.cabin),
        ("Faculty Department", ""),
        ("Faculty Email", &*detail.vit_email_id),
        ("Faculty intercom", ""),
        ("Faculty Mobile Number", &*detail.mobile_number),
    ]
    .into_iter()
    .filter_map(|(label, value)| {
        if value.is_empty() {
            return saved(label).filter(|_| same_mentor).cloned();
        }
        Some(field(label, value))
    })
    .collect();
    // An exact repeat of a message is one message, not two.
    let mut seen_messages: HashSet<(String, String, String, String)> = HashSet::new();
    let messages = messages
        .proctor_message
        .iter()
        .filter(|m| !m.message.is_empty())
        .filter(|m| {
            seen_messages.insert((
                m.message.to_string(),
                m.first_name.to_string(),
                m.posted_date.to_string(),
                m.expiry_date.to_string(),
            ))
        })
        .map(|m| MentorMessage {
            fields: [
                ("Message", &m.message),
                ("From", &m.first_name),
                ("Posted on", &m.posted_date),
                ("Expires on", &m.expiry_date),
            ]
            .into_iter()
            .filter(|(_, value)| !value.is_empty())
            .map(|(label, value)| field(label, value))
            .collect(),
        })
        .collect();
    Some(MentorData {
        details,
        messages,
        update_time: now_unix,
    })
}

fn field(label: &str, value: &str) -> ProfileField {
    ProfileField {
        label: label.to_string(),
        value: value.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times() {
        for (raw, at) in [
            ("04:00 PM", Some("16:00")),
            ("12:30 pm", Some("12:30")),
            ("12:05 AM", Some("00:05")),
            ("8:00AM", Some("08:00")),
            ("17:50", Some("17:50")),
            ("13:00 PM", None),
            ("24:00", None),
            ("-", None),
            ("8:5", None),
            ("+8:00", None),
            ("08:005", None),
            ("8:+5", None),
        ] {
            assert_eq!(minutes(raw).map(hh_mm).as_deref(), at, "{raw}");
        }
    }

    #[test]
    fn non_finite_numbers_stay_raw() {
        assert_eq!(short_number("88.0"), "88");
        assert_eq!(short_number("00042"), "42");
        assert_eq!(short_number("-0"), "0");
        assert_eq!(short_number("99999999999999999999"), "99999999999999999999");
        assert_eq!(short_number("NaN"), "NaN");
        assert_eq!(short_number("inf"), "inf");
        assert_eq!(percent_label("88.0"), "88%");
        assert_eq!(percent_label("NaN"), "NaN");
        assert_eq!(percent_label("inf"), "inf");
        assert_eq!(percent_label("abc"), "abc");
        assert_eq!(percent_label(""), "");
        assert!(!same_person("Dr.", ""));
        assert!(same_person("Dr. Asha Rao", "Rao Asha"));
    }

    #[test]
    fn faculty_keeps_vtops_spelling() {
        for (name, saved, kept) in [
            ("ASHA K RAO", "Asha K Rao - SENSE", "Asha K Rao - SENSE"),
            (
                "Dr. Rao Asha K",
                "Asha K. Rao - SENSE",
                "Asha K. Rao - SENSE",
            ),
            ("", "Asha K Rao - SENSE", "Asha K Rao - SENSE"),
            ("Vikram Nair", "Asha K Rao - SENSE", "Vikram Nair - SENSE"),
            ("Vikram Nair", "", "Vikram Nair"),
        ] {
            assert_eq!(faculty(name, saved), kept);
        }
    }

    #[test]
    fn statuses_in_vtops_words() {
        for (description, code, status) in [
            ("Present", "P", "Present"),
            ("ON DUTY", "O", "On Duty"),
            ("OnDuty", "O", "On Duty"),
            ("On-Duty", "O", "On Duty"),
            ("O.D.", "", "On Duty"),
            ("", "A", "Absent"),
            ("", "O", "On Duty"),
            ("Not Posted", "N", "Not Posted"),
            ("  ", "A", "Absent"),
            (" Present ", "", "Present"),
        ] {
            assert_eq!(class_status(description, code), status);
        }
    }

    #[test]
    fn seats() {
        for (raw, parts) in [
            ("30/R1C6/09:30 AM", ("30", "R1C6", "09:30 AM")),
            ("//09:30 AM", ("", "", "09:30 AM")),
            ("09:30 AM", ("", "", "09:30 AM")),
            ("30", ("30", "", "")),
            ("30/R1C6/not-a-time", ("30", "R1C6", "")),
            ("", ("", "", "")),
        ] {
            assert_eq!(seat(raw), parts, "{raw}");
        }
    }

    #[test]
    fn labs_split_only_when_labels_fit() {
        let split = |name, kind, start, end| -> Vec<String> {
            split_periods(name, kind, start, end)
                .iter()
                .map(|p| format!("{} {}-{}", p.label, hh_mm(p.start), hh_mm(p.end)))
                .collect()
        };
        assert_eq!(
            split("L37+L38", ClassKind::Lab, 840, 940),
            ["L37 14:00-14:50", "L38 14:50-15:40"]
        );
        // Two sessions a week: which two labels are this one's is not known.
        assert_eq!(
            split("L1+L2+L37+L38", ClassKind::Lab, 840, 940),
            ["L1+L2+L37+L38 14:00-15:40"]
        );
        assert_eq!(
            split("A1+TA1", ClassKind::Theory, 480, 530),
            ["A1+TA1 08:00-08:50"]
        );
        // An empty label is not a period.
        assert_eq!(
            split("L37+", ClassKind::Lab, 840, 940),
            ["L37+ 14:00-15:40"]
        );
    }

    #[test]
    fn saved_periods_must_tile_the_class() {
        let slot = |start: &str, end: &str| -> TimetableSlot {
            serde_json::from_value(serde_json::json!({
                "serial": "", "day": "MON", "slot": "L1", "course_code": "",
                "course_type": "", "room_no": "", "block": "",
                "start_time": start, "end_time": end, "name": "",
                "kind": "Lab", "faculty": ""
            }))
            .unwrap()
        };
        let monday = Weekday::parse_word_ascii_ci("MON").unwrap();
        // Back-to-back lab periods tile 14:00-15:40.
        let lab = [slot("14:00", "14:50"), slot("14:50", "15:40")];
        let refs: Vec<&TimetableSlot> = lab.iter().collect();
        assert_eq!(
            saved_periods(&refs, monday, 840, 940).map(|p| p.len()),
            Some(2)
        );
        // The same first start and last end with a gap between is two
        // classes, not one.
        let gapped = [slot("14:00", "14:50"), slot("15:10", "15:40")];
        let refs: Vec<&TimetableSlot> = gapped.iter().collect();
        assert!(saved_periods(&refs, monday, 840, 940).is_none());
    }

    #[test]
    fn blocks_follow_the_saved_ones() {
        let saved: TimetableSlot = serde_json::from_value(serde_json::json!({
            "serial": "", "day": "", "slot": "", "course_code": "", "course_type": "",
            "room_no": "", "block": "CB ALL", "start_time": "", "end_time": "", "name": "",
            "kind": "Lab", "faculty": ""
        }))
        .unwrap();
        for (block, was, example, kept) in [
            ("CB", Some(&saved), None, "CB ALL"),
            ("", Some(&saved), None, "CB ALL"),
            ("AB1", Some(&saved), None, "AB1 ALL"),
            ("AB1", None, None, "AB1"),
            // The suffix shape may come from any saved slot, but a
            // class naming no block must not inherit one's block.
            ("AB1", None, Some(&saved), "AB1 ALL"),
            ("", None, Some(&saved), ""),
        ] {
            assert_eq!(vtop_block(block, was, example), kept);
        }
    }
}
