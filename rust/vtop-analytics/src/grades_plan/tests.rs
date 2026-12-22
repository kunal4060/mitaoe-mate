use vtop_proto::types::{
    GradeCourseRecord, GradeHistoryAttempt, GradeHistoryCgpa, GradeHistoryStudentInfo, GradeRange,
    TimetableCourse,
};

use super::*;

fn record(code: &str, kind: &str, credits: &str, grade: &str, month: &str) -> GradeHistoryRecord {
    GradeHistoryRecord {
        serial: String::new(),
        course_code: code.into(),
        course_title: format!("{code} title"),
        course_type: kind.into(),
        credits: credits.into(),
        grade: grade.into(),
        exam_month: month.into(),
        result_declared: String::new(),
        course_distribution: "PC".into(),
        attempts: Vec::new(),
    }
}

fn attempt(kind: &str, grade: &str, declared: &str) -> GradeHistoryAttempt {
    GradeHistoryAttempt {
        course_code: String::new(),
        course_title: String::new(),
        course_type: kind.into(),
        credits: "4".into(),
        grade: grade.into(),
        exam_month: String::new(),
        result_declared: declared.into(),
    }
}

fn history(records: Vec<GradeHistoryRecord>) -> GradeHistory {
    GradeHistory::from(GradeHistoryData {
        student: GradeHistoryStudentInfo {
            reg_no: " 22BCE7000 ".into(),
            name: "Student".into(),
            programme_branch: String::new(),
            programme_mode: String::new(),
            study_system: String::new(),
            gender: String::new(),
            year_joined: String::new(),
            edu_status: String::new(),
            school: String::new(),
            campus: String::new(),
        },
        records,
        cgpa: GradeHistoryCgpa {
            credits_registered: "10.5".into(),
            credits_earned: "10.0".into(),
            cgpa: "9.12".into(),
            s_grades: "1".into(),
            a_grades: "2".into(),
            b_grades: "0".into(),
            c_grades: "0".into(),
            d_grades: "0".into(),
            e_grades: "0".into(),
            f_grades: "1".into(),
            n_grades: "".into(),
        },
        update_time: 5,
    })
}

fn course(code: &str, grade: &str) -> GradeCourse {
    GradeCourse {
        course_id: format!("AP{code}"),
        code: code.into(),
        title: String::new(),
        course_type: String::new(),
        grading_type: String::new(),
        total: String::new(),
        grade: grade.into(),
    }
}

#[test]
fn sessions_group_by_exam_month_with_their_gpa() {
    let mut embedded = record("CSE1001", "ETL", "4", "S", "Jan-2023");
    embedded.attempts = vec![
        attempt("ETL", "S", ""),
        attempt("ETH", "S", "10-Jan-2023"),
        attempt("ELA", "A", "12-Jan-2023"),
    ];
    let history = history(vec![
        embedded,
        record("MAT1001", "TH", "3", "A", "May-2023"),
        record("HUM1001", "TH", "2", "P", "May-2023"),
        record("PHY1001", "TH", "4", "N", "May-2023"),
        record("ENG1001", "TH", "1.5", "B", "Jan-2023"),
    ]);
    let [jan, may] = &history.sessions[..] else {
        panic!("two sessions");
    };
    assert_eq!(
        (jan.label.as_str(), jan.short.as_str()),
        ("Jan 2023", "Jan '23")
    );
    // (4·10 + 1.5·8) / 5.5
    assert_eq!(jan.gpa.map(|g| (g * 1e4).round() / 1e4), Some(9.4545));
    // P and N left out: only MAT1001.
    assert_eq!(may.gpa, Some(9.0));
    let components: Vec<_> = jan.courses[0]
        .components
        .iter()
        .map(|c| c.label.as_str())
        .collect();
    assert_eq!(components, ["Theory component", "Lab component"]);
    assert_eq!(history.reg_no, "22BCE7000");
    assert_eq!(
        (
            history.credits_earned.as_str(),
            history.credits_registered.as_str()
        ),
        ("10", "10.5")
    );
    let mix: Vec<_> = history
        .mix
        .iter()
        .map(|c| (c.grade.as_str(), c.count))
        .collect();
    assert_eq!(mix, [("S", 1), ("A", 2), ("F", 1)]);
    let filters: Vec<_> = history
        .filters
        .iter()
        .map(|c| (c.grade.as_str(), c.count))
        .collect();
    assert_eq!(filters, [("S", 1), ("A", 1), ("B", 1), ("N", 1), ("P", 1)]);
}

#[test]
fn a_reregistered_course_keeps_one_row_and_unique_keys() {
    let mut failed_then_passed = record("MAT1001", "TH", "4", "A", "May-2023");
    failed_then_passed.attempts = vec![attempt("TH", "F", ""), attempt("TH", "A", "")];
    let history = history(vec![
        failed_then_passed,
        record("MAT1001", "TH", "4", "A", "Jan-2024"),
    ]);
    let courses: Vec<_> = history.sessions.iter().flat_map(|s| &s.courses).collect();
    assert!(courses[0].components.is_empty());
    assert_eq!(
        (courses[0].key.as_str(), courses[1].key.as_str()),
        ("MAT1001", "MAT1001.2")
    );
}

#[test]
fn semester_gpa_weights_by_history_credits() {
    let semester_history = history(vec![
        record("CSE2001", "ETL", "4", "A", "Jan-2026"),
        record("MAT1001", "TH", "3", "B", "Jan-2026"),
        record("HUM1001", "TH", "2", "P", "Jan-2026"),
        record("SOC1001", "TH", "0", "N", "Jan-2026"),
    ]);
    let summary = semester_summary(
        vec![
            course("CSE2001", "A"),
            course("mat1001 ", "B"),
            course("HUM1001", "P"),
            course("SOC1001", "N"),
            course("NEW1001", "S"),
        ],
        Some(semester_history),
    );
    // (4·9 + 3·8) / 7; P has no points, SOC has no credits, NEW no history.
    assert_eq!(summary.gpa.map(|g| (g * 1e4).round() / 1e4), Some(8.5714));
    assert_eq!(summary.credits, 7.0);
    assert_eq!(
        summary.course_credits,
        [Some(4.0), Some(3.0), Some(2.0), Some(0.0), None]
    );
    let counts: Vec<_> = summary
        .counts
        .iter()
        .map(|c| (c.grade.as_str(), c.count))
        .collect();
    assert_eq!(counts, [("S", 1), ("A", 1), ("B", 1), ("N", 1), ("P", 1)]);
    // N counts as 0 on this page, as in Flutter.
    let n = semester_summary(
        vec![course("A1", "S"), course("N1", "N")],
        Some(GradeHistory::from(history_data(vec![
            record("A1", "TH", "3", "S", ""),
            record("N1", "TH", "3", "N", ""),
        ]))),
    );
    assert_eq!(n.gpa, Some(5.0));
    assert_eq!(semester_summary(vec![course("A1", "S")], None).gpa, None);
    // Drift-scale credits are weighted, not dropped on overflow:
    // equal S and F halves average 5.0 in both GPA paths.
    let huge = format!("6{}", "0".repeat(307));
    let huge_history = history(vec![
        record("A1", "TH", &huge, "S", "Jan-2026"),
        record("B1", "TH", &huge, "F", "Jan-2026"),
    ]);
    assert_eq!(huge_history.sessions[0].gpa, Some(5.0));
    let summary = semester_summary(
        vec![course("A1", "S"), course("B1", "F")],
        Some(huge_history),
    );
    assert_eq!(summary.gpa, Some(5.0));
    assert!(summary.credits.is_finite());
}

fn history_data(records: Vec<GradeHistoryRecord>) -> GradeHistoryData {
    GradeHistoryData {
        student: GradeHistoryStudentInfo {
            reg_no: String::new(),
            name: String::new(),
            programme_branch: String::new(),
            programme_mode: String::new(),
            study_system: String::new(),
            gender: String::new(),
            year_joined: String::new(),
            edu_status: String::new(),
            school: String::new(),
            campus: String::new(),
        },
        records,
        cgpa: GradeHistoryCgpa {
            credits_registered: String::new(),
            credits_earned: String::new(),
            cgpa: String::new(),
            s_grades: String::new(),
            a_grades: String::new(),
            b_grades: String::new(),
            c_grades: String::new(),
            d_grades: String::new(),
            e_grades: String::new(),
            f_grades: String::new(),
            n_grades: String::new(),
        },
        update_time: 0,
    }
}

#[test]
fn planner_projects_the_cgpa_and_what_a_target_needs() {
    let planned = |grades: &[(f64, &str)]| {
        grades
            .iter()
            .map(|(credits, grade)| PlannedCourse {
                credits: *credits,
                grade: grade.to_string(),
            })
            .collect::<Vec<_>>()
    };
    let plan = plan_gpa(
        planned(&[(4.0, "S"), (3.0, "B"), (1.0, "F")]),
        "8.0".into(),
        "40".into(),
        None,
    );
    // (40 + 24 + 0) / 8
    assert_eq!(plan.semester_gpa, 8.0);
    assert_eq!(plan.projected, Some(8.0));
    assert_eq!(plan.target, 8.25);
    // (8.25·48 − 8·40) / 8
    assert_eq!(plan.needed, Some(9.5));
    assert_eq!(plan.outlook, Some(TargetOutlook::Needs));
    assert_eq!(plan.letter, "B");

    let plan = plan_gpa(
        planned(&[(4.0, "S")]),
        "9,1".into(),
        "100 credits".into(),
        Some(9.1),
    );
    assert_eq!(plan.current, Some(9.1));
    assert!(plan.delta > 0.0);
    assert_eq!(plan.outlook, Some(TargetOutlook::OnTrack));
    let plan = plan_gpa(
        planned(&[(4.0, "S")]),
        "9.0".into(),
        "100".into(),
        Some(8.0),
    );
    assert_eq!(plan.outlook, Some(TargetOutlook::Reached));
    let plan = plan_gpa(
        planned(&[(1.0, "S")]),
        "6.0".into(),
        "100".into(),
        Some(9.0),
    );
    assert_eq!(plan.outlook, Some(TargetOutlook::OutOfReach));
    // A 9.95 CGPA tops out at 10; no CGPA, no projection.
    assert_eq!(
        plan_gpa(Vec::new(), "9.95".into(), "10".into(), None).target,
        10.0
    );
    let none = plan_gpa(planned(&[(4.0, "A")]), "11".into(), "".into(), None);
    assert_eq!(
        (none.current, none.projected, none.needed, none.target),
        (None, None, None, 9.0)
    );
    assert_eq!(
        plan_gpa(Vec::new(), String::new(), String::new(), None).semester_gpa,
        0.0
    );
    // Targets clamp to the 0–10 scale; needed stays unclamped.
    let clamped = plan_gpa(
        planned(&[(25.0, "S")]),
        "8.75".into(),
        "42".into(),
        Some(15.0),
    );
    assert_eq!(clamped.target, 10.0);
    // (10·67 − 8.75·42) / 25 = 12.1, still out of reach.
    assert_eq!(
        clamped.needed.map(|n| (n * 10.0).round() / 10.0),
        Some(12.1)
    );
    assert_eq!(clamped.outlook, Some(TargetOutlook::OutOfReach));
    assert_eq!(
        plan_gpa(
            planned(&[(4.0, "S")]),
            "8.0".into(),
            "40".into(),
            Some(-2.0)
        )
        .target,
        0.0
    );
    // The default target is the next quarter above the CGPA:
    // 8.245 targets 8.25 (not 8.50), an exact 8.25 targets 8.50.
    assert_eq!(
        plan_gpa(planned(&[(4.0, "A")]), "8.245".into(), "40".into(), None).target,
        8.25
    );
    assert_eq!(
        plan_gpa(planned(&[(4.0, "A")]), "8.25".into(), "40".into(), None).target,
        8.5
    );
    // A CGPA over no credits with nothing planned is 0/0: no
    // projection, not a fabricated 0.00.
    let empty = plan_gpa(Vec::new(), "8.5".into(), "0".into(), None);
    assert_eq!((empty.projected, empty.delta), (None, 0.0));
    // A huge completed count cannot overflow the projection or
    // hide the target verdict.
    let huge = format!("1{}", "0".repeat(308));
    let plan = plan_gpa(planned(&[(25.0, "S")]), "8.0".into(), huge.clone(), None);
    assert!(plan.projected.is_some_and(|p| (p - 8.0).abs() < 1e-12));
    assert!(plan.needed.is_some_and(|n| n > 1e300));
    assert_eq!(plan.outlook, Some(TargetOutlook::OutOfReach));
    let plan = plan_gpa(planned(&[(1.0, "S")]), "0".into(), huge, Some(10.0));
    assert_eq!(plan.needed, Some(f64::MAX));
    assert_eq!(plan.outlook, Some(TargetOutlook::OutOfReach));
    // Huge planned credits are weighted, not dropped on overflow:
    // a lone 1e308-credit S is a 10.0 semester (it used to vanish
    // to 0 credits / 0.0), and equal S and F halves average 5.0
    // (the S used to drop, leaving 0.0).
    let plan = plan_gpa(planned(&[(1e308, "S")]), "8.0".into(), "40".into(), None);
    assert_eq!((plan.semester_gpa, plan.credits), (10.0, 1e308));
    let plan = plan_gpa(
        planned(&[(6e307, "S"), (6e307, "F")]),
        "8.0".into(),
        "40".into(),
        None,
    );
    assert_eq!(plan.semester_gpa, 5.0);
    assert!(plan.credits.is_finite());
    assert!(plan.projected.is_some_and(|p| (p - 5.0).abs() < 1e-12));
    // Both sides huge: the planned total saturates at f64::MAX for
    // display, but the share must use the true 2:1 ratio — two
    // 1.7e308 S courses over 1.7e308 completed at CGPA 0 project
    // 20/3, not the saturated total's 5.14, and target 10 needs
    // 15.0, not 19.46.
    let plan = plan_gpa(
        planned(&[(1.7e308, "S"), (1.7e308, "S")]),
        "0".into(),
        "1.7e308".into(),
        Some(10.0),
    );
    assert_eq!(plan.credits, f64::MAX);
    assert!(
        plan.projected
            .is_some_and(|p| (p - 20.0 / 3.0).abs() < 1e-12)
    );
    assert!(plan.needed.is_some_and(|n| (n - 15.0).abs() < 1e-9));
}

#[test]
fn planner_prefill_counts_completed_credits_not_registered() {
    // 42 credits graded (20 S + 18 A + 4 F; the 2-credit P carries no
    // points), 25 more registered in progress: registered = 67.
    let mut data = history_data(vec![
        record("CSE1001", "TH", "20", "S", "Jan-2026"),
        record("CSE1002", "TH", "18", "A", "May-2026"),
        record("CSE1003", "TH", "4", "F", "May-2026"),
        record("HUM1001", "TH", "2", "P", "May-2026"),
        record("CSE2001", "TH", "25", "", ""),
    ]);
    data.cgpa.cgpa = "8.75".into();
    data.cgpa.credits_earned = "40".into();
    data.cgpa.credits_registered = "67".into();
    let history = GradeHistory::from(data);
    assert_eq!(history.completed_credits, "42");
    // Prefilled with 42, a 25-credit S semester projects
    // (8.75·42 + 250) / 67 = 9.216; the old registered prefill
    // double-counted the in-progress 25: (8.75·67 + 250) / 92 = 9.092.
    let plan = plan_gpa(
        vec![PlannedCourse {
            credits: 25.0,
            grade: "S".into(),
        }],
        history.cgpa.clone(),
        history.completed_credits.clone(),
        None,
    );
    assert_eq!(
        plan.projected.map(|p| (p * 1000.0).round() / 1000.0),
        Some(9.216)
    );
    // A re-registered course counts its latest attempt once.
    let retake = GradeHistory::from(history_data(vec![
        record("MAT1001", "TH", "4", "F", "Jan-2026"),
        record("MAT1001", "TH", "4", "A", "May-2026"),
        record("CSE1001", "TH", "4", "S", "May-2026"),
    ]));
    assert_eq!(retake.completed_credits, "8");
    // No record credits at all: fall back to earned, never registered.
    let mut drift = history_data(vec![record("CSE1001", "TH", "", "S", "Jan-2026")]);
    drift.cgpa.credits_earned = "10.0".into();
    drift.cgpa.credits_registered = "35".into();
    assert_eq!(GradeHistory::from(drift).completed_credits, "10");
}

#[test]
fn planner_prefill_floors_at_earned_when_records_are_partial() {
    // The demo's shape: one 4-credit record against 40 earned at
    // 8.50. Trusting the record sum prefills "8.50 over 4 credits"
    // and a 25-credit S semester projects (8.5·4 + 250) / 29 = 9.79;
    // over the earned 40 it is (8.5·40 + 250) / 65 = 9.077.
    let mut data = history_data(vec![record("23CS201", "Theory", "4", "A", "May-2026")]);
    data.cgpa.cgpa = "8.50".into();
    data.cgpa.credits_earned = "40".into();
    data.cgpa.credits_registered = "40".into();
    let history = GradeHistory::from(data);
    assert_eq!(history.completed_credits, "40");
    let plan = plan_gpa(
        vec![PlannedCourse {
            credits: 25.0,
            grade: "S".into(),
        }],
        history.cgpa.clone(),
        history.completed_credits.clone(),
        None,
    );
    assert_eq!(
        plan.projected.map(|p| (p * 1000.0).round() / 1000.0),
        Some(9.077)
    );
    // Earned includes P, the denominator does not: with a known
    // 2-credit P among partial records the floor is 40 − 2, not 40.
    let mut data = history_data(vec![
        record("CSE1001", "TH", "4", "A", "May-2026"),
        record("HUM1001", "TH", "2", "P", "May-2026"),
    ]);
    data.cgpa.credits_earned = "40".into();
    assert_eq!(GradeHistory::from(data).completed_credits, "38");
}

#[test]
fn planner_prefill_keeps_graded_attempt_under_an_ungraded_retake() {
    // A retake in progress (blank or "-", even dated later) is not a
    // result: the CGPA still counts the earlier attempt, so it must
    // not zero the course out of the denominator. 4 F + 3 B + 4 S.
    let mut data = history_data(vec![
        record("MAT1001", "TH", "4", "F", "Jan-2026"),
        record("MAT1001", "TH", "4", "", "May-2026"),
        record("PHY1001", "TH", "3", "B", "Jan-2026"),
        record("PHY1001", "TH", "3", "-", "May-2026"),
        record("CSE1001", "TH", "4", "S", "May-2026"),
    ]);
    // Only the B and S are earned; the floor (7) stays under 11.
    data.cgpa.credits_earned = "7".into();
    assert_eq!(GradeHistory::from(data).completed_credits, "11");
}

#[test]
fn planner_prefill_survives_blank_codes_unknown_grades_and_float_dust() {
    // Blank codes are distinct courses, an unrecognised grade
    // marker does not erase the graded attempt under it, and
    // 0.1 + 0.2 credits prefill as 0.3, not float dust.
    let history = GradeHistory::from(history_data(vec![
        record("", "TH", "4", "A", "Jan-2026"),
        record("", "TH", "3", "B", "May-2026"),
        record("MAT1001", "TH", "4", "F", "Jan-2026"),
        record("MAT1001", "TH", "4", "X", "May-2026"),
    ]));
    assert_eq!(history.completed_credits, "11");
    let dust = GradeHistory::from(history_data(vec![
        record("CSE1001", "TH", "0.1", "A", "Jan-2026"),
        record("CSE1002", "TH", "0.2", "B", "Jan-2026"),
    ]));
    assert_eq!(dust.completed_credits, "0.3");
    // A denominator sum past f64::MAX saturates; it must not reset
    // to a "0" prefill that lets the planned semester replace the
    // whole CGPA.
    let huge = format!("1{}", "0".repeat(308));
    let history = GradeHistory::from(history_data(vec![
        record("CSE1001", "TH", &huge, "A", "Jan-2026"),
        record("CSE1002", "TH", &huge, "B", "Jan-2026"),
    ]));
    assert_ne!(history.completed_credits, "0");
    assert!(parse_credits(&history.completed_credits).is_some_and(|c| c > 1e307));
    // Exponent form, not the 309-digit integer the planner field
    // and saved state would truncate into a different denominator.
    assert!(
        history.completed_credits.len() < 32,
        "{}",
        history.completed_credits
    );
}

#[test]
fn details_split_sections_and_shorten_cutoffs() {
    let mark = |title: &str, weightage: &str, weighted: &str| GradeDetailMark {
        serial: String::new(),
        mark_title: title.into(),
        max_mark: "50".into(),
        weightage: weightage.into(),
        status: String::new(),
        scored_mark: "40".into(),
        weightage_mark: weighted.into(),
    };
    let range = |grade: &str, range: &str| GradeRange {
        grade: grade.into(),
        range: range.into(),
    };
    let details = GradeDetails::from(GradeDetailsData {
        semester_id: "AP1".into(),
        course_id: "C1".into(),
        class_number: String::new(),
        class_course_type: "TH".into(),
        grand_total: " 88.5 ".into(),
        marks: vec![
            mark("ETH • CAT-1", "15", "12.30"),
            mark("ETH • CAT-1 Re-Evaluation", "15", "13.5"),
            mark("ELA • Lab FAT", "50", "45.00"),
            mark("Quiz", "10", ""),
        ],
        grade_ranges: vec![
            range("s", ">= 90"),
            range("A", ">=83 and <88"),
            range("F", "< 50"),
            range("E", "#"),
        ],
        update_time: 0,
    });
    let sections: Vec<_> = details
        .sections
        .iter()
        .map(|s| (s.title.as_str(), s.total.as_str(), s.marks.len()))
        .collect();
    assert_eq!(
        sections,
        [
            ("ETH", "13.5 / 15", 2),
            ("ELA", "45 / 50", 1),
            // No weighted mark sent: derived 40/50 × 10, as in
            // `marks::Assessment`, not an empty total under a
            // posted score.
            ("TH", "8 / 10", 1)
        ]
    );
    assert_eq!(details.grand_total, "88.5");
    assert_eq!(details.sections[0].marks[1].title, "CAT-1 Re-Evaluation");
    assert_eq!(details.sections[0].marks[0].band, ScoreBand::Strong);
    let cutoffs: Vec<_> = details
        .cutoffs
        .iter()
        .map(|c| (c.grade.as_str(), c.range.as_str()))
        .collect();
    assert_eq!(cutoffs, [("S", "≥90"), ("A", "83–88"), ("F", "<50")]);
    assert!(details.placeholder);
}

#[test]
fn grades_sort_by_serial() {
    let row = |serial: &str, code: &str| GradeCourseRecord {
        serial: serial.into(),
        course_code: code.into(),
        course_title: String::new(),
        course_type: String::new(),
        grading_type: String::new(),
        grand_total: String::new(),
        grade: " a ".into(),
        course_id: String::new(),
    };
    let grades = Grades::new(
        GradeViewData {
            courses: vec![row("10", "B"), row("2", "A")],
            semesters: Vec::new(),
            semester_id: String::new(),
            update_time: 3,
        },
        "AP1",
    );
    let codes: Vec<_> = grades.courses.iter().map(|c| c.code.as_str()).collect();
    assert_eq!(codes, ["A", "B"]);
    assert_eq!(
        (
            grades.semester_id.as_str(),
            grades.courses[0].grade.as_str()
        ),
        ("AP1", "A")
    );
}

#[test]
fn planner_courses_add_up_parts_once() {
    let part = |code: &str, kind: &str, credits: &str| TimetableCourse {
        course_code: code.into(),
        name: "Data Structures".into(),
        course_type: kind.into(),
        credits: credits.into(),
    };
    let courses = plan_courses(&TimetableData {
        slots: Vec::new(),
        courses: vec![
            part("CSE2001", "ETH", "3"),
            part("CSE2001", "ETH", "3"),
            part("cse2001", "ELA", "1"),
            part("X", "TH", "0"),
        ],
        semester_id: String::new(),
        update_time: 0,
    });
    assert_eq!(
        courses,
        [PlanCourse {
            code: "CSE2001".into(),
            name: "Data Structures".into(),
            credits: 4.0
        }]
    );
    // Parts sharing a code and a blank kind but carrying
    // different credits are distinct; an exact repeat dedups.
    let courses = plan_courses(&TimetableData {
        slots: Vec::new(),
        courses: vec![
            part("CSE2001", "", "3"),
            part("CSE2001", "", "3"),
            part("CSE2001", "", "1"),
        ],
        semester_id: String::new(),
        update_time: 0,
    });
    assert_eq!(courses.len(), 1);
    assert_eq!(courses[0].credits, 4.0);
    // Parts summing past f64::MAX saturate finite, never an
    // infinite planner row the arithmetic then drops.
    let huge = format!("1{}", "0".repeat(308));
    let courses = plan_courses(&TimetableData {
        slots: Vec::new(),
        courses: vec![part("CSE2001", "ETH", &huge), part("CSE2001", "ELA", &huge)],
        semester_id: String::new(),
        update_time: 0,
    });
    assert_eq!(courses[0].credits, f64::MAX);
    // A later part with a blank name must not erase the title.
    let named = |kind: &str, name: &str, credits: &str| TimetableCourse {
        course_code: "CSE2001".into(),
        name: name.into(),
        course_type: kind.into(),
        credits: credits.into(),
    };
    let courses = plan_courses(&TimetableData {
        slots: Vec::new(),
        courses: vec![named("ETH", "Data Structures", "3"), named("ELA", "", "1")],
        semester_id: String::new(),
        update_time: 0,
    });
    assert_eq!(courses[0].name, "Data Structures");
    assert_eq!(courses[0].credits, 4.0);
}

#[test]
fn a_posted_zero_weighted_total_is_not_blank() {
    let details = GradeDetails::from(GradeDetailsData {
        semester_id: "AP1".into(),
        course_id: "C1".into(),
        class_number: String::new(),
        class_course_type: "TH".into(),
        grand_total: String::new(),
        marks: vec![GradeDetailMark {
            serial: String::new(),
            mark_title: "ETH • CAT-1".into(),
            max_mark: "50".into(),
            weightage: "15".into(),
            status: String::new(),
            scored_mark: "0".into(),
            weightage_mark: "0".into(),
        }],
        grade_ranges: Vec::new(),
        update_time: 0,
    });
    assert_eq!(details.sections[0].total, "0 / 15");
    assert_eq!(details.sections[0].marks[0].percent, Some(0.0));
}

#[test]
fn numbers_read_like_flutter() {
    assert_eq!(parse_credits("1.5 credits"), Some(1.5));
    assert_eq!(parse_credits("2,5"), Some(2.5));
    assert_eq!(parse_credits("0"), None);
    assert_eq!(parse_credits("4."), Some(4.0));
    // A minus is not decoration, and a thousands comma is not a point.
    assert_eq!(parse_credits("-4"), None);
    assert_eq!(parse_credits("credits: -4"), None);
    assert_eq!(parse_credits("1,000"), Some(1000.0));
    assert_eq!(parse_credits("1,00,000"), Some(100_000.0));
    assert_eq!(parse_credits("1,000.5"), Some(1000.5));
    assert_eq!(parse_credits("0,500"), Some(0.5));
    assert_eq!(parse_credits("12,5"), Some(12.5));
    assert_eq!(parse_credits("00,500"), Some(0.5));
    assert_eq!(parse_credits("1,000,5"), Some(1000.5));
    // A decimal separator hugging the first digit is the point:
    // ".5" completed credits (decimal key typed first) is 0.5, not
    // 5, and "-.5" is negative, not +5.
    assert_eq!(parse_credits(".5"), Some(0.5));
    assert_eq!(parse_credits(",5"), Some(0.5));
    assert_eq!(parse_credits("credits: .5"), Some(0.5));
    assert_eq!(parse_credits("-.5"), None);
    assert_eq!(parse_credits("−,5"), None);
    // A spaced separator is prose, not part of the number.
    assert_eq!(parse_credits("Sem. 5"), Some(5.0));
    // Exponent suffixes are part of the number (the completed
    // prefill writes drift totals that way); a bare E is not.
    assert_eq!(parse_credits("1e3"), Some(1000.0));
    assert_eq!(parse_credits("1.5e2"), Some(150.0));
    assert_eq!(parse_credits(".5e1"), Some(5.0));
    assert_eq!(parse_credits("2,5e1"), Some(25.0));
    assert_eq!(parse_credits("4E-1"), Some(0.4));
    assert_eq!(parse_credits("4ETH"), Some(4.0));
    assert_eq!(parse_credits("4e"), Some(4.0));
    // Leading zeros in the exponent are not significant digits:
    // truncating to four read "1e00002" as 1, not 100.
    assert_eq!(parse_credits("1e00002"), Some(100.0));
    assert_eq!(parse_credits("1e-00002"), Some(0.01));
    assert_eq!(parse_credits(".5e00001"), Some(5.0));
    assert_eq!(parse_credits("4E−1"), Some(0.4));
    assert_eq!(short_range("#>=88#"), "≥88");
    assert_eq!(short_range("<=50"), "≤50");
    assert_eq!(short_range("below 50"), "<50");
    assert_eq!(short_range(">88"), ">88");
    assert_eq!(short_range("above 83"), ">83");
    assert_eq!(short_range("up to 50"), "≤50");
    assert_eq!(short_range("<88 and >=83"), "83–88");
    assert_eq!(plain_number("-0"), "0");
    // A real zero credit count stays, with or without its unit.
    let zero = history(vec![record("CSE1001", "TH", "0 credits", "S", "Jan-2026")]);
    assert_eq!(zero.sessions[0].courses[0].credits, Some(0.0));
    assert_eq!(short_range("fail"), "fail");
    assert_eq!(short_range(">=.5"), "≥.5");
    assert_eq!(exam_month_key("Jan-999999999"), i32::MIN);
    assert_eq!(short_session("Jan-abcd"), "Jan-abcd");
    assert_eq!(
        pass_fail_counts(&[
            GradeCount {
                grade: "s".into(),
                count: 2
            },
            GradeCount {
                grade: "F".into(),
                count: -3
            },
        ]),
        (2, 0)
    );
    assert_eq!(
        (one_decimal(12.25), one_decimal(2.0)),
        ("12.3".to_string(), "2".to_string())
    );
    assert_eq!(plain_number(" x "), "x");
    assert_eq!(short_session("Other"), "Other");
}

#[test]
fn weighted_total_counts_duplicate_titles_and_keeps_one_attempt() {
    // As in marks::totals: two ordinary "Quiz" rows both count, and
    // a re-evaluation with a drifted weightage keeps the better
    // attempt as a pair (14/15), not max-gained over max-weightage.
    let mark = |title: &str, weightage: &str, weighted: &str| GradeDetailMark {
        serial: String::new(),
        mark_title: title.into(),
        max_mark: "50".into(),
        weightage: weightage.into(),
        status: String::new(),
        scored_mark: "40".into(),
        weightage_mark: weighted.into(),
    };
    let details = GradeDetails::from(GradeDetailsData {
        semester_id: "AP1".into(),
        course_id: "C1".into(),
        class_number: String::new(),
        class_course_type: "TH".into(),
        grand_total: String::new(),
        marks: vec![
            mark("TH • Quiz", "10", "8"),
            mark("TH • Quiz", "10", "9"),
            mark("TH • CAT-1", "15", "14"),
            mark("TH • CAT-1 Re-Evaluation", "20", "12"),
        ],
        grade_ranges: Vec::new(),
        update_time: 0,
    });
    assert_eq!(details.sections[0].total, "31 / 35");
}

#[test]
fn weighted_total_absent_corrupt_and_denominatorless_rows() {
    // As in marks::totals: absent gains 0 over its weightage (a stray
    // weighted mark beside it is not a gain), a negative weighted
    // value is corrupt rather than a fake 0, and a gain with no
    // positive weightage has no denominator to print over.
    let mark = |title: &str, status: &str, scored: &str, weightage: &str, weighted: &str| {
        GradeDetailMark {
            serial: String::new(),
            mark_title: title.into(),
            max_mark: "50".into(),
            weightage: weightage.into(),
            status: status.into(),
            scored_mark: scored.into(),
            weightage_mark: weighted.into(),
        }
    };
    let details = GradeDetails::from(GradeDetailsData {
        semester_id: "AP1".into(),
        course_id: "C1".into(),
        class_number: String::new(),
        class_course_type: "TH".into(),
        grand_total: String::new(),
        marks: vec![
            mark("TH • Quiz", "", "40", "10", "8"),
            mark("TH • CAT-1", "Absent", "", "15", "14"),
            mark("TH • DA", "", "-5", "10", "-2"),
            mark("TH • Lab", "", "40", "", "10"),
        ],
        grade_ranges: Vec::new(),
        update_time: 0,
    });
    assert_eq!(details.sections[0].total, "8 / 25");
    // Absent and corrupt rows carry no percent/band of 0/Low.
    assert_eq!(details.sections[0].marks[1].percent, None);
    assert_eq!(details.sections[0].marks[1].band, ScoreBand::Absent);
    assert_eq!(details.sections[0].marks[2].percent, None);
    assert_eq!(details.sections[0].marks[2].band, ScoreBand::NotPosted);
    // Drift-scale totals stay bounded labels, never 309 digits or " / ".
    assert!(one_decimal(1e308).len() < 20);
    assert!(plain_number("1e308").len() < 20);
}

#[test]
fn round2_blank_codes_sessions_and_sections() {
    // Blank codes lend no credits: a blank-coded semester course
    // is unpriced, not priced on a blank-coded history course.
    let summary = semester_summary(
        vec![course("", "S"), course("CSE2001", "A")],
        Some(history(vec![
            record("", "TH", "4", "S", "Jan-2026"),
            record("CSE2001", "TH", "3", "A", "jan-2026"),
        ])),
    );
    assert_eq!(summary.course_credits, [None, Some(3.0)]);
    assert_eq!(summary.gpa, Some(9.0));
    // Case-variant months are one session.
    let merged = history(vec![
        record("CSE2001", "TH", "3", "A", "Jan-2026"),
        record("MAT1001", "TH", "3", "B", "jan-2026"),
    ]);
    assert_eq!(merged.sessions.len(), 1);
    assert_eq!(merged.sessions[0].gpa, Some(8.5));
    // A whitespace semester id falls back; case-variant and blank
    // sections merge/fall back instead of splitting totals.
    let grades = Grades::new(
        GradeViewData {
            courses: Vec::new(),
            semesters: Vec::new(),
            semester_id: "  ".into(),
            update_time: 0,
        },
        "AP1",
    );
    assert_eq!(grades.semester_id, "AP1");
    let mark = |title: &str, weighted: &str| GradeDetailMark {
        serial: String::new(),
        mark_title: title.into(),
        max_mark: "50".into(),
        weightage: "10".into(),
        status: String::new(),
        scored_mark: "40".into(),
        weightage_mark: weighted.into(),
    };
    let details = GradeDetails::from(GradeDetailsData {
        semester_id: "AP1".into(),
        course_id: "C1".into(),
        class_number: String::new(),
        class_course_type: " TH ".into(),
        grand_total: String::new(),
        marks: vec![
            mark("ETH • CAT-1", "8"),
            mark("eth • CAT-2", "9"),
            mark("• Quiz", "7"),
        ],
        grade_ranges: Vec::new(),
        update_time: 0,
    });
    let sections: Vec<_> = details
        .sections
        .iter()
        .map(|s| (s.title.as_str(), s.total.as_str()))
        .collect();
    assert_eq!(sections, [("ETH", "17 / 20"), ("TH", "7 / 10")]);
    assert_eq!(details.sections[1].marks[0].title, "Quiz");
}

#[test]
fn weighted_total_needs_a_score_and_no_invented_max() {
    let mark = |title: &str, scored: &str, max: &str, weightage: &str, weighted: &str| {
        GradeDetailMark {
            serial: String::new(),
            mark_title: title.into(),
            max_mark: max.into(),
            weightage: weightage.into(),
            status: String::new(),
            scored_mark: scored.into(),
            weightage_mark: weighted.into(),
        }
    };
    let details = GradeDetails::from(GradeDetailsData {
        semester_id: " AP1 ".into(),
        course_id: " C1 ".into(),
        class_number: String::new(),
        class_course_type: "TH".into(),
        grand_total: String::new(),
        marks: vec![
            // A stray weighted mark with no scored mark is no gain.
            mark("TH • Quiz", "", "50", "10", "8"),
            // Obtained-only (no max printed): no derivation from an
            // invented maximum, and no fake zero in the denominator.
            mark("TH • Internal", "18", "", "10", ""),
            // A blank title is still a posted component: 25/50 × 10.
            mark("TH • ", "25", "50", "10", ""),
        ],
        grade_ranges: Vec::new(),
        update_time: 0,
    });
    assert_eq!(details.sections[0].total, "5 / 10");
    assert_eq!(
        (details.semester_id.as_str(), details.course_id.as_str()),
        ("AP1", "C1")
    );
}
