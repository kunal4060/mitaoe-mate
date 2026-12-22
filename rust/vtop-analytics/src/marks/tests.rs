use super::*;

fn mark(
    title: &str,
    max: &str,
    weightage: &str,
    status: &str,
    scored: &str,
    weighted: &str,
) -> MarksRecordEach {
    MarksRecordEach {
        serial: String::new(),
        markstitle: title.into(),
        maxmarks: max.into(),
        weightage: weightage.into(),
        status: status.into(),
        scoredmark: scored.into(),
        weightagemark: weighted.into(),
        remark: String::new(),
    }
}

fn record(code: &str, kind: &str, marks: Vec<MarksRecordEach>) -> MarksRecord {
    MarksRecord {
        serial: "1".into(),
        coursecode: code.into(),
        coursetitle: "Analysis of Algorithms".into(),
        coursetype: kind.into(),
        faculity: "BILEESH P BABU".into(),
        slot: "A2+TA2".into(),
        marks,
    }
}

fn data(records: Vec<MarksRecord>) -> MarksData {
    MarksData {
        records,
        semester_id: "AP1".into(),
        update_time: 1_000,
    }
}

#[test]
fn courses_are_keyed_like_attendance_with_totals_so_far() {
    let marks = Marks::new(
        data(vec![
            record(
                "SWE2009",
                "Embedded Theory",
                vec![
                    mark("CAT1", "50", "15", "Present", "43.0", "12.9"),
                    mark("CAT2", "50", "15", "Present", "48.0", "14.4"),
                    mark("QUIZ1", "10", "10", "Present", "10.0", "10"),
                ],
            ),
            record("SWE2009", "Embedded Lab", vec![]),
            record("SWE2009", "Embedded Project", vec![]),
            record("CSE4007", "Lab Only", vec![]),
        ]),
        &HashMap::new(),
    );
    let keys: Vec<_> = marks.courses.iter().map(|c| c.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "SWE2009.theory",
            "SWE2009.lab",
            "SWE2009.project",
            "CSE4007.lab"
        ]
    );
    assert_eq!(marks.courses[2].kind, ClassKind::Lab);
    let theory = &marks.courses[0];
    assert_eq!((theory.weighted, theory.max_weighted), (37.3, 40.0));
    assert_eq!(theory.band, ScoreBand::Strong);
    assert_eq!(theory.faculty, "Bileesh P Babu");
    assert_eq!(theory.assessments[0].percent, Some(86.0));
    // Nothing assessed yet.
    let lab = &marks.courses[1];
    assert_eq!(
        (lab.percent, lab.band, lab.latest),
        (None, ScoreBand::NotPosted, None)
    );
}

#[test]
fn unposted_and_absent_marks() {
    let course = MarksCourse::new(
        record(
            "MAT1001",
            "Theory Only",
            vec![
                mark("CAT1", "50", "15", "Absent", "", ""),
                mark("CAT2", "50", "15", "", "", ""),
                mark("Quiz", "10", "0", "Present", "8", ""),
            ],
        ),
        &HashMap::new(),
    );
    let [absent, unposted, unweighted] = &course.assessments[..] else {
        panic!("three assessments");
    };
    assert_eq!(
        (
            absent.band,
            absent.scored,
            absent.weighted,
            absent.reported_weighted
        ),
        (ScoreBand::Absent, None, None, None)
    );
    assert_eq!(
        (unposted.band, unposted.scored, unposted.reported_weighted),
        (ScoreBand::NotPosted, None, None)
    );
    assert_eq!(
        (
            unweighted.weightage,
            unweighted.weighted,
            unweighted.reported_weighted,
            unweighted.percent
        ),
        (None, None, None, Some(80.0))
    );
    // The absence counts against the total; the unposted CAT does not.
    assert_eq!(
        (course.weighted, course.max_weighted, course.band),
        (0.0, 15.0, ScoreBand::Low)
    );
    assert_eq!(course.latest, Some(2));
}

#[test]
fn a_reevaluation_counts_once_the_better_mark() {
    let course = MarksCourse::new(
        record(
            "X",
            "Theory Only",
            vec![
                mark("CAT1", "50", "15", "Present", "20", "6"),
                mark("CAT1 Re-Evaluation", "50", "15", "Present", "30", "9"),
                mark("Quiz", "10", "10", "Present", "5", ""),
            ],
        ),
        &HashMap::new(),
    );
    assert!(course.assessments[1].reevaluation && !course.assessments[0].reevaluation);
    // VTOP's weighted mark is blank for the quiz: worked out, while reported_weighted stays None.
    assert_eq!(course.assessments[0].reported_weighted, Some(6.0));
    assert_eq!(course.assessments[2].weighted, Some(5.0));
    assert_eq!(course.assessments[2].reported_weighted, None);
    assert_eq!((course.weighted, course.max_weighted), (14.0, 25.0));
    assert!(!is_reevaluation("Prerevaluation") && is_reevaluation("re evaluation CAT2"));
    assert!(is_reevaluation("Report Re-Evaluation"));
    assert_eq!(normalized(&strip_reevaluation("CAT2 reevaluation")), "cat2");
    // Every phrase goes, as the app's baseKey strips them.
    assert_eq!(
        normalized(&strip_reevaluation("Re-evaluation CAT2 re-evaluation")),
        "cat2"
    );
}

#[test]
fn the_latest_is_the_last_seen_posted() {
    let marks = data(vec![record(
        "X",
        "Theory Only",
        vec![
            mark("CAT1", "50", "15", "Present", "40", "12"),
            mark("QUIZ1", "10", "10", "Present", "8", "8"),
        ],
    )]);
    let mut seen = HashMap::new();
    assert!(note_posted(&marks, &mut seen));
    assert!(!note_posted(&marks, &mut seen), "seen already");
    // One fetch saw both: the last in order.
    assert_eq!(Marks::new(marks.clone(), &seen).courses[0].latest, Some(1));
    seen.insert("X.theory/CAT1".into(), 2_000);
    let course = &Marks::new(marks, &seen).courses[0];
    assert_eq!(course.latest, Some(0));
    assert_eq!(course.assessments[0].posted_at, Some(2_000));
}

#[test]
fn a_remark_repeating_the_score_is_dropped() {
    let mut repeated = mark("CAT1", "50", "15", "Present", "35.0", "10.5");
    repeated.remark = "35".into();
    assert_eq!(Assessment::from(&repeated).remark, None);
    repeated.remark = "  ".into();
    assert_eq!(Assessment::from(&repeated).remark, None);
    repeated.remark = "Good".into();
    assert_eq!(Assessment::from(&repeated).remark.as_deref(), Some("Good"));
}

#[test]
fn round2_avoids_overflow_on_huge_finite_values() {
    assert_eq!(round2(12.345), 12.35);
    assert_eq!(round2(f64::NAN), 0.0);
    assert_eq!(round2(f64::INFINITY), 0.0);
    assert_eq!(round2(f64::NEG_INFINITY), 0.0);

    let huge = 1e307;
    assert!(round2(huge).is_finite());
    assert_eq!(round2(huge), huge);
    assert!(round2(-huge).is_finite());
    assert_eq!(round2(-huge), -huge);
}

#[test]
fn duplicate_course_rows_get_unique_keys_and_their_own_posted_times() {
    // Three rows of one code/kind/slot: keys must not repeat.
    let row = || {
        record(
            "CSE1001",
            "Embedded Theory",
            vec![mark("CAT1", "50", "15", "Present", "40", "12")],
        )
    };
    let mut seen = HashMap::new();
    assert!(note_posted(&data(vec![row(), row(), row()]), &mut seen));
    let marks = Marks::new(data(vec![row(), row(), row()]), &seen);
    let keys: Vec<_> = marks.courses.iter().map(|c| c.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "CSE1001.theory",
            "CSE1001.theory.A2+TA2",
            "CSE1001.theory.A2+TA2.2"
        ]
    );
    // Each deduped course reads back the time note_posted recorded for it.
    assert!(
        marks
            .courses
            .iter()
            .all(|c| c.assessments[0].posted_at == Some(1_000))
    );
}

#[test]
fn duplicate_titles_both_count_and_reevaluation_keeps_one_attempt() {
    // Two ordinary "Quiz" rows are two components, not one: both
    // count. The CAT re-evaluation carries a different weightage
    // than its base (drift): the better attempt is kept as a pair
    // (14/15), never max-gained over max-weightage (14/20, a ratio
    // neither attempt scored).
    let course = MarksCourse::new(
        record(
            "X",
            "Theory Only",
            vec![
                mark("Quiz", "10", "10", "Present", "8", "8"),
                mark("Quiz", "10", "10", "Present", "9", "9"),
                mark("CAT1", "50", "15", "Present", "47", "14"),
                mark("CAT1 Re-Evaluation", "50", "20", "Present", "30", "12"),
            ],
        ),
        &HashMap::new(),
    );
    assert_eq!((course.weighted, course.max_weighted), (31.0, 35.0));
}

#[test]
fn a_parenthesised_reevaluation_folds_into_its_base() {
    // Stripping "Re-evaluation" from "CAT1 (Re-evaluation)" leaves
    // "cat1 ()": punctuation must fold away or the component counts
    // twice in the weighted total.
    assert_eq!(
        normalized(&strip_reevaluation("CAT1 (Re-evaluation)")),
        normalized("CAT1")
    );
    assert_eq!(
        normalized(&strip_reevaluation("CAT-1: Re-evaluation")),
        normalized("CAT 1")
    );
    let course = MarksCourse::new(
        record(
            "X",
            "Theory Only",
            vec![
                mark("CAT1", "50", "15", "Present", "20", "6"),
                mark("CAT1 (Re-evaluation)", "50", "15", "Present", "30", "9"),
            ],
        ),
        &HashMap::new(),
    );
    assert_eq!((course.weighted, course.max_weighted), (9.0, 15.0));
}

#[test]
fn duplicate_titles_get_their_own_first_seen_times() {
    // Two "Quiz" components: the second posting later is new, keeps
    // its own first-seen time, and becomes the latest.
    let one = data(vec![record(
        "X",
        "Theory Only",
        vec![mark("Quiz", "10", "10", "Present", "8", "8")],
    )]);
    let mut seen = HashMap::new();
    assert!(note_posted(&one, &mut seen));
    let mut two = data(vec![record(
        "X",
        "Theory Only",
        vec![
            mark("Quiz", "10", "10", "Present", "8", "8"),
            mark("Quiz", "10", "10", "Present", "9", "9"),
        ],
    )]);
    two.update_time = 2_000;
    assert!(note_posted(&two, &mut seen), "second Quiz is new");
    assert!(!note_posted(&two, &mut seen), "both seen now");
    let course = &Marks::new(two, &seen).courses[0];
    assert_eq!(course.assessments[0].posted_at, Some(1_000));
    assert_eq!(course.assessments[1].posted_at, Some(2_000));
    assert_eq!(course.latest, Some(1));
}

#[test]
fn absent_with_a_stray_score_gains_nothing() {
    // Absent is the result; a scored/weighted value printed beside
    // it is not a percent and not gained marks, though the weightage
    // still counts against the course.
    let course = MarksCourse::new(
        record(
            "X",
            "Theory Only",
            vec![
                mark("CAT1", "50", "15", "Absent", "40", "12"),
                mark("Quiz", "10", "10", "Present", "5", "5"),
            ],
        ),
        &HashMap::new(),
    );
    let absent = &course.assessments[0];
    assert_eq!(absent.band, ScoreBand::Absent);
    assert_eq!(
        (absent.percent, absent.weighted, absent.reported_weighted),
        (None, None, None)
    );
    assert_eq!((course.weighted, course.max_weighted), (5.0, 25.0));
}

#[test]
fn a_corrupt_negative_score_poisons_the_course_percent() {
    // Present but not a mark: no negative percent, its weightage
    // does not dilute the denominator as a fake zero, and the
    // course percent is unknown rather than printed over the rest.
    // The raw value stays so the app can label it invalid.
    let course = MarksCourse::new(
        record(
            "X",
            "Theory Only",
            vec![
                mark("CAT1", "50", "15", "Present", "-5", "-1.5"),
                mark("Quiz", "10", "10", "Present", "5", "5"),
            ],
        ),
        &HashMap::new(),
    );
    let corrupt = &course.assessments[0];
    assert_eq!(corrupt.scored, Some(-5.0));
    assert_eq!((corrupt.percent, corrupt.weighted), (None, None));
    assert_eq!((course.weighted, course.max_weighted), (5.0, 10.0));
    assert_eq!((course.percent, course.band), (None, ScoreBand::NotPosted));
}

#[test]
fn an_unknown_weighted_gain_does_not_dilute_as_a_fake_zero() {
    // Scored with a weightage, but Max omitted and no reported
    // weighted mark: the gain cannot be derived, so its weightage
    // must not count against a gained of 0 (20% over both) — the
    // course percent is withheld, as for a corrupt score.
    let course = MarksCourse::new(
        record(
            "X",
            "Theory Only",
            vec![
                mark("CAT1", "", "15", "Present", "40", ""),
                mark("Quiz", "10", "10", "Present", "5", "5"),
            ],
        ),
        &HashMap::new(),
    );
    assert_eq!(course.assessments[0].weighted, None);
    assert_eq!((course.weighted, course.max_weighted), (5.0, 10.0));
    assert_eq!(course.percent, None);

    // A re-evaluation with a derivable gain supersedes the unknown
    // base, so the percent is known again.
    let folded = MarksCourse::new(
        record(
            "X",
            "Theory Only",
            vec![
                mark("CAT1", "", "15", "Present", "40", ""),
                mark("CAT1 Re-Evaluation", "50", "15", "Present", "30", "9"),
            ],
        ),
        &HashMap::new(),
    );
    assert_eq!((folded.weighted, folded.max_weighted), (9.0, 15.0));
    assert_eq!(folded.percent, Some(60.0));
}

#[test]
fn an_overflowing_percent_is_strong_not_unposted() {
    // scored/max overflows Double range: percent is dropped as
    // non-finite, but the assessment is posted and maximal.
    let course = MarksCourse::new(
        record(
            "X",
            "Theory Only",
            vec![mark("CAT1", "5e-324", "15", "Present", "1", "")],
        ),
        &HashMap::new(),
    );
    assert_eq!(course.assessments[0].percent, None);
    assert_eq!(course.assessments[0].band, ScoreBand::Strong);
    // Its weighted gain is likewise underivable, so no course percent.
    assert_eq!(course.percent, None);
}

#[test]
fn a_superseded_corrupt_score_does_not_poison_the_course_percent() {
    // The app's fold keeps the better attempt and prints the percent;
    // a corrupt attempt folded out by its component's other attempt
    // (posted re-evaluation over a corrupt base, posted base over a
    // corrupt re-evaluation) must not withhold it here either. A
    // corrupt row with no superseding attempt still poisons (above).
    let over_base = MarksCourse::new(
        record(
            "X",
            "Theory Only",
            vec![
                mark("CAT1", "50", "15", "Present", "-5", ""),
                mark("CAT1 Re-Evaluation", "50", "15", "Present", "30", "9"),
            ],
        ),
        &HashMap::new(),
    );
    assert_eq!((over_base.weighted, over_base.max_weighted), (9.0, 15.0));
    assert_eq!(over_base.percent, Some(60.0));

    let over_reevaluation = MarksCourse::new(
        record(
            "X",
            "Theory Only",
            vec![
                mark("CAT1", "50", "15", "Present", "30", "9"),
                mark("CAT1 Re-Evaluation", "50", "15", "Present", "-5", ""),
            ],
        ),
        &HashMap::new(),
    );
    assert_eq!(
        (over_reevaluation.weighted, over_reevaluation.max_weighted),
        (9.0, 15.0)
    );
    assert_eq!(over_reevaluation.percent, Some(60.0));
}
