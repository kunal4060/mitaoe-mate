use super::*;
use vtop_analytics::outing::{OutingKind, OutingWhen};

/// 2026-10-01, a Thursday.
const D: i32 = 20_727;

fn class(start: i32, name: &str) -> ClassSlot {
    ClassSlot {
        day: 3,
        start,
        end: start + 50,
        code: name.to_uppercase(),
        name: name.into(),
        kind: ClassKind::Theory,
        room: "204".into(),
        block: "AB1".into(),
        slot: "A1".into(),
        faculty: String::new(),
        credits: None,
    }
}

fn paper(name: &str, day: i32, start: Option<i32>) -> ScheduledPaper {
    ScheduledPaper {
        key: format!("{name}.theory"),
        code: name.into(),
        name: name.into(),
        kind: ClassKind::Theory,
        course_type: "ETH".into(),
        slot: "A1".into(),
        day: Some(day),
        start,
        end: start.map(|s| s + 90),
        reporting: start.map(|s| s - 20),
        session: None,
        venue: Some("AB1-204".into()),
        seat: None,
        seat_no: None,
    }
}

fn inputs() -> Inputs {
    Inputs {
        days: Some(vec![
            (D, vec![class(540, "Maths"), class(600, "Physics")]),
            (D + 1, vec![class(480, "Biology")]),
        ]),
        exams: Some(vec![ExamGroup {
            name: "CAT-I".into(),
            papers: vec![paper("Chem", D, Some(840)), paper("Art", D + 2, None)],
        }]),
        attendance: HashMap::new(),
        settings: Settings {
            live_updates: true,
            class_mode: true,
            ..Settings::default()
        },
        mess_menu: true,
    }
}

#[test]
fn a_class_on_now_shows_live_silences_and_wakes_on_the_tick() {
    let now = now_of(at(D, 560), &inputs());
    assert_eq!((now.today, now.minute), (D, 560));
    let ClassUp::Up {
        day,
        slot,
        on_now,
        classes,
    } = now.class_up
    else {
        panic!("no class up");
    };
    assert_eq!(
        (day, slot.name.as_str(), on_now, classes.len()),
        (D, "Maths", true, 2)
    );
    let live = now.live_class.unwrap();
    assert_eq!(
        (live.on_now, live.then.unwrap().name),
        (true, "Physics".to_owned())
    );
    assert_eq!((live.from_ms, live.to_ms), (at(D, 540), at(D, 590)));
    assert_eq!(now.quiet.as_deref(), Some("Maths"));
    assert_eq!(now.tab, NowTab::Menu);
    assert_eq!(now.wake_at_ms, Some(at(D, 565)));
    let ahead = now.papers_ahead.unwrap();
    assert_eq!(ahead.iter().map(|p| p.day).collect::<Vec<_>>(), [D, D + 2]);
}

#[test]
fn an_exam_takes_over_from_an_hour_before_and_in_class_from_reporting() {
    let now = now_of(at(D, 800), &inputs());
    let exam = now.exam_now.unwrap();
    assert_eq!((exam.from_ms, exam.paper.end), (at(D, 780), Some(930)));
    assert_eq!(now.live_class, None);
    assert_eq!(now.tab, NowTab::Exams);
    assert_eq!(now.quiet, None);
    assert_eq!(now.wake_at_ms, Some(at(D, 805)));
    assert_eq!(
        now_of(at(D, 825), &inputs()).quiet.as_deref(),
        Some("CAT-I, Chem")
    );
    // 20 minutes into the paper the tab is back to the mess; lunch is on.
    let lunch = now_of(at(D, 860), &inputs());
    assert_eq!(lunch.tab, NowTab::Menu);
    assert_eq!(
        now_of(at(D, 730), &inputs()).tab,
        NowTab::Meal { meal: Meal::Lunch }
    );
    // Without a mess menu the tab stays the Mess screen, which asks for one.
    let no_menu = Inputs {
        mess_menu: false,
        ..inputs()
    };
    assert_eq!(now_of(at(D, 730), &no_menu).tab, NowTab::Menu);
}

#[test]
fn an_exam_whose_end_equals_its_start_still_silences() {
    // VTOP noise the parser keeps (end == start): In class must not switch off
    // at the start minute; the sitting fallback applies as for a missing end.
    let mut zero = paper("Chem", D, Some(840));
    zero.end = Some(840);
    let inputs = Inputs {
        exams: Some(vec![ExamGroup {
            name: "CAT-I".into(),
            papers: vec![zero],
        }]),
        ..inputs()
    };
    assert_eq!(
        now_of(at(D, 870), &inputs).quiet.as_deref(),
        Some("CAT-I, Chem")
    );
}

#[test]
fn after_the_last_class_the_next_day_is_up_and_breakfast_is_tomorrow() {
    let now = now_of(at(D, 1300), &inputs());
    let ClassUp::Up { day, on_now, .. } = now.class_up else {
        panic!("no class up");
    };
    assert_eq!((day, on_now), (D + 1, false));
    assert_eq!(
        (now.meal.meal, now.meal.day, now.meal.started),
        (Meal::Breakfast, D + 1, false)
    );
    // The live update wakes 30 minutes before tomorrow's first class.
    assert_eq!(now.wake_at_ms, Some(at(D + 1, 450)));
    let empty = Inputs {
        days: None,
        exams: None,
        ..inputs()
    };
    assert_eq!(now_of(at(D, 600), &empty).class_up, ClassUp::NoTimetable);
}

#[test]
fn outings_show_while_pending_and_once_decided() {
    let request = |key: &str, standing, highlight: Option<&str>| OutingRequest {
        key: key.into(),
        kind: OutingKind::General,
        place: "Vijayawada".into(),
        purpose: String::new(),
        status: String::new(),
        standing,
        status_label: String::new(),
        when: vec![OutingWhen {
            label: None,
            text: "Sat".into(),
        }],
        highlight: highlight.map(str::to_owned),
        pass_id: None,
        cancel_id: None,
    };
    let (first, seen) = outing_updates(
        None,
        vec![
            request("1", OutingStanding::Pending, Some("TOMORROW")),
            request("2", OutingStanding::Pending, None),
        ],
        true,
    );
    assert!(
        matches!(&first[..], [OutingUpdate::Show { key, .. }, OutingUpdate::Hide { .. }] if key == "general.1")
    );
    let (next, _) = outing_updates(
        Some(seen.clone()),
        vec![request("1", OutingStanding::Approved, Some("TOMORROW"))],
        true,
    );
    assert!(
        matches!(&next[..], [OutingUpdate::Show { .. }, OutingUpdate::Hide { key }] if key == "general.2")
    );

    // Outing Live updates off: every one goes, also one just decided, and the look is kept.
    let (off, kept) = outing_updates(
        Some(seen),
        vec![request("1", OutingStanding::Approved, Some("TOMORROW"))],
        false,
    );
    let hidden: Vec<&str> = off
        .iter()
        .map(|u| match u {
            OutingUpdate::Hide { key } => key.as_str(),
            OutingUpdate::Show { .. } => panic!("shown while off"),
        })
        .collect();
    assert_eq!(hidden, ["general.1", "general.2"]);
    // On again, the outcome seen while off isn't replayed.
    let (again, _) = outing_updates(
        Some(kept),
        vec![request("1", OutingStanding::Approved, Some("TOMORROW"))],
        true,
    );
    assert!(again.is_empty());
}

fn with_live_off(off: &[LiveUpdateKind]) -> Inputs {
    let base = inputs();
    Inputs {
        settings: Settings {
            live_updates_off: off.to_vec(),
            ..base.settings.clone()
        },
        ..base
    }
}

#[test]
fn class_live_updates_off_keeps_exams_in_class_and_the_tab() {
    let off = with_live_off(&[LiveUpdateKind::Timetable]);
    // Mid-class: no class update, but In class still silences and wakes at the class's end.
    let now = now_of(at(D, 560), &off);
    assert_eq!(now.live_class, None);
    assert!(matches!(now.class_up, ClassUp::Up { on_now: true, .. }));
    assert_eq!(now.quiet.as_deref(), Some("Maths"));
    assert_eq!(now.wake_at_ms, Some(at(D, 590)));
    // Without In class, the next wake is the exam's hour before, not the class tick.
    let no_quiet = Inputs {
        settings: Settings {
            class_mode: false,
            ..off.settings.clone()
        },
        ..with_live_off(&[LiveUpdateKind::Timetable])
    };
    assert_eq!(now_of(at(D, 560), &no_quiet).wake_at_ms, Some(at(D, 780)));
    // The exam still shows, with its tab.
    let exam = now_of(at(D, 800), &off);
    assert!(exam.exam_now.is_some());
    assert_eq!(exam.tab, NowTab::Exams);
    assert_eq!(exam.wake_at_ms, Some(at(D, 805)));
}

#[test]
fn exam_live_updates_off_hands_the_paper_time_back_to_classes() {
    let off = with_live_off(&[LiveUpdateKind::Exams]);
    let now = now_of(at(D, 800), &off);
    assert_eq!(now.exam_now, None);
    // The tab and papers ahead don't depend on Live updates.
    assert_eq!(now.tab, NowTab::Exams);
    assert!(now.papers_ahead.is_some());
    // No paper wake: the next is tomorrow's class, 30 minutes before.
    let none_quiet = Inputs {
        settings: Settings {
            class_mode: false,
            ..off.settings.clone()
        },
        ..with_live_off(&[LiveUpdateKind::Exams])
    };
    assert_eq!(
        now_of(at(D, 800), &none_quiet).wake_at_ms,
        Some(at(D + 1, 450))
    );
    // Before the paper the class shows as ever, and its wake stays.
    let class = now_of(at(D, 560), &none_quiet);
    assert!(class.live_class.is_some());
    assert_eq!(class.wake_at_ms, Some(at(D, 565)));
}

#[test]
fn every_kind_off_wakes_only_for_in_class() {
    let all = with_live_off(&LiveUpdateKind::ALL);
    let now = now_of(at(D, 560), &all);
    assert_eq!(
        (now.live_class.is_none(), now.exam_now.is_none()),
        (true, true)
    );
    assert_eq!(now.wake_at_ms, Some(at(D, 590)));
    let quiet_off = Inputs {
        settings: Settings {
            class_mode: false,
            ..all.settings.clone()
        },
        ..with_live_off(&LiveUpdateKind::ALL)
    };
    assert_eq!(now_of(at(D, 560), &quiet_off).wake_at_ms, None);
}

#[test]
fn in_class_wakes_at_midnight_to_roll_its_window_over_a_long_break() {
    // Nothing inside the AHEAD window: without a wake, no alarm is armed
    // and the first class after a >8-day break silences only if the app
    // happens to open. Midnight rolls the window a day at a time.
    let on_break = Inputs {
        days: Some(vec![(D, vec![]), (D + 1, vec![])]),
        exams: None,
        ..with_live_off(&LiveUpdateKind::ALL)
    };
    let now = now_of(at(D, 600), &on_break);
    assert_eq!(now.quiet, None);
    assert_eq!(now.wake_at_ms, Some(at(D, DAY)));
    // An exam beyond the window rolls the same way.
    let exam_far = Inputs {
        days: None,
        exams: Some(vec![ExamGroup {
            name: "FAT".into(),
            papers: vec![paper("Chem", D + 20, Some(840))],
        }]),
        ..with_live_off(&LiveUpdateKind::ALL)
    };
    assert_eq!(now_of(at(D, 600), &exam_far).wake_at_ms, Some(at(D, DAY)));
    // No saved timetable and no papers: nothing to roll towards, no wake.
    let no_data = Inputs {
        days: None,
        exams: None,
        ..with_live_off(&LiveUpdateKind::ALL)
    };
    assert_eq!(now_of(at(D, 600), &no_data).wake_at_ms, None);
}

#[test]
fn corrupt_spans_never_silence_all_day_or_wake_in_the_past() {
    // A cache slot with an unbounded end, and a paper whose reporting
    // time is negative: the class is dropped and reporting counts as the
    // start, so In class wakes at the paper, not in the past.
    let mut bad = class(540, "Maths");
    bad.end = i32::MAX;
    let mut neg = paper("Chem", D, Some(840));
    neg.reporting = Some(-600);
    let inputs = Inputs {
        days: Some(vec![(D, vec![bad])]),
        exams: Some(vec![ExamGroup {
            name: "CAT-I".into(),
            papers: vec![neg],
        }]),
        ..with_live_off(&LiveUpdateKind::ALL)
    };
    let now = now_of(at(D, 600), &inputs);
    assert_eq!(now.quiet, None);
    assert_eq!(now.wake_at_ms, Some(at(D, 840)));
    // A late paper's end caps at midnight instead of waking past it.
    let late = Inputs {
        days: None,
        exams: Some(vec![ExamGroup {
            name: "FAT".into(),
            papers: vec![paper("Chem", D, Some(1380))],
        }]),
        ..with_live_off(&LiveUpdateKind::ALL)
    };
    let now = now_of(at(D, 1430), &late);
    assert_eq!(now.quiet.as_deref(), Some("FAT, Chem"));
    assert_eq!(now.wake_at_ms, Some(at(D, DAY)));
}

#[test]
fn calendar_events_join_runs_of_marked_days() {
    let marked = vec![
        (
            D,
            CalendarMark::Exam,
            "CAT-I".to_owned(),
            "CAT-I".to_owned(),
        ),
        (
            D + 1,
            CalendarMark::Exam,
            "CAT-I".to_owned(),
            "CAT-I".to_owned(),
        ),
        (
            D + 3,
            CalendarMark::Holiday,
            String::new(),
            "Holiday".to_owned(),
        ),
        (D + 4, CalendarMark::Classes, String::new(), String::new()),
    ];
    let events = calendar_events(D, &inputs().days.unwrap(), &inputs().exams.unwrap(), marked);
    let keys: Vec<&str> = events.iter().map(|e| e.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "class.20727.540.MATHS",
            "class.20727.600.PHYSICS",
            "class.20728.480.BIOLOGY",
            "exam.CAT-I.Chem.theory",
            "exam.CAT-I.Art.theory",
            "day.20727",
            "day.20730"
        ]
    );
    assert_eq!(events[3].description, "Reporting 13:40 · A1 · Chem");
    assert!(events[4].all_day);
    assert_eq!((events[5].end - events[5].start) / DAY_MS, 2);
    assert_eq!(events[6].title, "Holiday");
}

#[test]
fn calendar_events_keep_parallel_classes_zero_end_exams_and_drop_far_future() {
    // Two parallel slots of one code at one start share the class key:
    // both must reach the calendar, the second suffixed, or the diff
    // keeps only the last and one class silently never appears.
    let mut lab = class(540, "Maths");
    lab.kind = ClassKind::Lab;
    lab.room = "Lab 2".into();
    let days = vec![(D, vec![class(540, "Maths"), lab])];
    // An exam end equal to its start is VTOP noise, not a zero-length
    // sitting; a paper/marked day past the horizon is corrupt data.
    let mut zero = paper("Chem", D, Some(840));
    zero.end = Some(840);
    let far = paper("Art", D + CALENDAR_HORIZON_DAYS + 1, Some(840));
    let groups = vec![ExamGroup {
        name: "CAT-I".into(),
        papers: vec![zero, far],
    }];
    let marked = vec![(
        D + CALENDAR_HORIZON_DAYS + 1,
        CalendarMark::Holiday,
        "Holiday".to_owned(),
        "Holiday".to_owned(),
    )];
    let events = calendar_events(D, &days, &groups, marked);
    let keys: Vec<&str> = events.iter().map(|e| e.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "class.20727.540.MATHS",
            "class.20727.540.MATHS.2",
            "exam.CAT-I.Chem.theory",
        ]
    );
    assert_eq!(
        (events[2].start, events[2].end),
        (at(D, 840), at(D, 840 + EXAM_SITTING))
    );
}

#[test]
fn no_counted_class_shows_no_advice() {
    // A corrupt cache (positive total, nothing counted) must not surface
    // drifted advice on the live update, however alarming safe/can_skip
    // read; neither may a drifted can_skip of 1–2 at total 0. A counted
    // course keeps its advice.
    let settings = Settings {
        calculated_insights: true,
        show_skip_advice: true,
        ..Settings::default()
    };
    let course = |total: i32, sessions_held: i32, safe: bool, can_skip: i32, advice: &str| {
        AttendanceCourse {
            key: "CSE1001.theory".into(),
            course_id: String::new(),
            course_type: String::new(),
            code: "CSE1001".into(),
            name: "Course".into(),
            kind: ClassKind::Theory,
            category: String::new(),
            faculty: String::new(),
            attended: 0,
            total,
            counted: total,
            sessions_attended: 0,
            sessions_held,
            sessions_unposted: 0,
            percent: 75.0,
            reported_percent: None,
            safe,
            can_skip,
            must_attend: 0,
            advice: advice.into(),
            debarred: false,
            debar: None,
            debar_line: None,
            raw_debar_status: String::new(),
        }
    };
    for corrupt in [
        course(4, 0, false, 0, "Attend 2"),
        course(4, 0, true, 0, "Don't skip"),
        course(4, 0, true, 2, "Can skip 2"),
        course(0, 0, true, 1, "Can skip 1"),
    ] {
        assert_eq!(advice(&settings, Some(&corrupt)), None);
    }
    let counted = course(4, 4, true, 0, "Don't skip");
    assert_eq!(
        advice(&settings, Some(&counted)),
        Some(ClassAdvice {
            text: "Don't skip".into(),
            danger: true,
        })
    );
}

#[test]
fn corrupt_class_and_paper_times_never_show_live_or_wake_in_the_past() {
    // A cache slot with an unbounded end and a paper starting past
    // midnight: neither is live, the tab is not Exams, and no wake is
    // in the past or days out.
    let mut bad = class(540, "Maths");
    bad.end = i32::MAX;
    let mut late = paper("Chem", D, Some(1500));
    late.end = Some(100_000);
    let inputs = Inputs {
        days: Some(vec![(D, vec![bad])]),
        exams: Some(vec![ExamGroup {
            name: "CAT-I".into(),
            papers: vec![late],
        }]),
        ..inputs()
    };
    let now = now_of(at(D, 1430), &inputs);
    assert_eq!(now.live_class, None);
    assert_eq!(now.exam_now, None);
    assert_ne!(now.tab, NowTab::Exams);
    assert!(now.papers_ahead.unwrap().is_empty());
    assert!(now.wake_at_ms.is_none_or(|w| w > at(D, 1430)));
}

#[test]
fn tomorrows_first_class_after_midnight_wakes_at_midnight_not_in_the_past() {
    // 23:50, tomorrow's first class at 00:00: its 30-minute lead is
    // already past, so the wake is midnight, not 23:30 re-armed forever.
    let inputs = Inputs {
        days: Some(vec![(D, vec![]), (D + 1, vec![class(0, "Maths")])]),
        exams: None,
        settings: Settings {
            class_mode: false,
            ..inputs().settings.clone()
        },
        ..inputs()
    };
    let now = now_of(at(D, 1430), &inputs);
    assert_eq!(now.live_class, None);
    assert_eq!(now.wake_at_ms, Some(at(D, DAY)));
}

#[test]
fn duplicate_outing_requests_emit_one_update_per_key() {
    let request = |standing, highlight: Option<&str>| OutingRequest {
        key: "1".into(),
        kind: OutingKind::General,
        place: String::new(),
        purpose: String::new(),
        status: String::new(),
        standing,
        status_label: String::new(),
        when: Vec::new(),
        highlight: highlight.map(str::to_owned),
        pass_id: None,
        cancel_id: None,
    };
    // The same key twice, disagreeing: only the last copy speaks.
    let (updates, _) = outing_updates(
        None,
        vec![
            request(OutingStanding::Pending, Some("TOMORROW")),
            request(OutingStanding::Pending, None),
        ],
        true,
    );
    assert!(matches!(&updates[..], [OutingUpdate::Hide { key }] if key == "general.1"));
}

#[test]
fn an_endless_paper_stays_ahead_while_it_sits_and_same_day_marks_both_show() {
    // No end from VTOP: at start+30 the paper is sitting, not already over.
    let mut endless = paper("Chem", D, Some(840));
    endless.end = None;
    let inputs = Inputs {
        exams: Some(vec![ExamGroup {
            name: "CAT-I".into(),
            papers: vec![endless],
        }]),
        ..inputs()
    };
    let ahead = now_of(at(D, 870), &inputs).papers_ahead.unwrap();
    assert_eq!(ahead.len(), 1);
    // Two different marked titles on one date are two calendar events,
    // and sharing both dates does not split either title's run.
    let marked = vec![
        (
            D,
            CalendarMark::Exam,
            "CAT-I".to_owned(),
            "CAT-I".to_owned(),
        ),
        (
            D,
            CalendarMark::Holiday,
            "Fest".to_owned(),
            "Holiday".to_owned(),
        ),
        (
            D + 1,
            CalendarMark::Exam,
            "CAT-I".to_owned(),
            "CAT-I".to_owned(),
        ),
        (
            D + 1,
            CalendarMark::Holiday,
            "Fest".to_owned(),
            "Holiday".to_owned(),
        ),
    ];
    let events = calendar_events(D, &[], &[], marked);
    let titles: Vec<&str> = events.iter().map(|e| e.title.as_str()).collect();
    assert_eq!(titles, ["CAT-I", "Fest"]);
    assert!(
        events
            .iter()
            .all(|e| (e.end - e.start) / DAY_MS == 2),
        "each run covers both days"
    );
}
