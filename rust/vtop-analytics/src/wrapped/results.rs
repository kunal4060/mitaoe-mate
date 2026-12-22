//! Wrapped's results slides: marks, assessments, exams, grades and CGPA.

use super::*;
use crate::grades_plan::{HistoryCourse, weighted_gpa};

/// Assessment kinds, in the order [`assessment_kind`] tries them.
pub(super) const KINDS: [&str; 8] = [
    "quizzes",
    "CATs",
    "FATs",
    "lab experiments",
    "digital assessments",
    "reviews and reports",
    "assignments",
    "other",
];
/// Papers the exam crunch's week needs.
pub(super) const CRUNCH_MIN: i32 = 3;
/// A paper's length when the schedule gives no times.
pub(super) const CAT_MINUTES: i32 = 90;
pub(super) const FAT_MINUTES: i32 = 180;
/// Did Showing Up Pay Off needs this many courses with both attendance and a score.
pub(super) const ROI_MIN: usize = 3;
/// The hardest grind's attendance is at least this many points over its score.
pub(super) const GRIND_GAP: i32 = 5;
/// A marks course counts with this much of its 100 assessed.
pub(super) const ROI_MARKS_MIN: f64 = 40.0;
/// Correlations for the verdict.
pub(super) const PAID_OFF_R: f64 = 0.4;
pub(super) const BUNKED_R: f64 = -0.3;
/// The Degree Journey needs this many graded semesters.
pub(super) const DEGREE_MIN: usize = 2;

/// The CAT a marks title names, as it is named: "CAT" for a semester's only one (freshers'
/// first semester), else "CAT-I", "CAT-II", ... ("Continuous Assessment Test - II", "CAT1",
/// "CAT 2 (Theory)").
pub(super) fn cat_of(title: &str) -> Option<String> {
    // Hyphens are separators too: "Continuous-Assessment-Test - I"
    // names the same CAT as the spaced form.
    let lower = title
        .trim()
        .to_lowercase()
        .replace(['\u{2013}', '\u{2014}', '-'], " ");
    let rest = lower
        .strip_prefix("continuous assessment test")
        .or_else(|| lower.strip_prefix("cat"))?;
    // The number, before any note in brackets or trailing words:
    // "CAT-1 Theory" is CAT-I, not a distinct "cat-1 theory" exam
    // that the CAT-I→CAT-II rise then never matches.
    let number = rest
        .split('(')
        .next()
        .unwrap_or_default()
        .trim()
        .trim_start_matches(['-', '_', ' '])
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .split('-')
        .next()
        .unwrap_or_default()
        .trim_end_matches('_');
    if number.is_empty() {
        return Some("CAT".to_string());
    }
    Some(exam_name(&format!("cat {number}"))).filter(|name| name.starts_with("CAT-"))
}

pub(super) fn marks(marks: &Marks) -> Option<WrappedMarks> {
    let mut best_cat: Option<(f64, WrappedCat)> = None;
    let mut rises: Vec<(&str, f64)> = Vec::new();
    for course in &marks.courses {
        // The course's CATs as named, each its first scored attempt.
        let cats: Vec<(String, f64)> = course
            .assessments
            .iter()
            .filter(|a| !a.reevaluation)
            // A non-finite percent would win/lose every comparison
            // unpredictably (NaN first becomes "best" and sticks).
            // Clamped to a percent, as the ROI score is: a drifted
            // scored/max (1e300 of 1) is finite, and its round() as i32
            // saturated the slide at 2147483647%, the CAT rise at the
            // same. Bonus marks past 100 read 100, as attendance does.
            .filter_map(|a| {
                Some((
                    cat_of(&a.title)?,
                    a.percent.filter(|p| p.is_finite())?.clamp(0.0, 100.0),
                ))
            })
            .fold(Vec::new(), |mut cats, (exam, percent)| {
                if !cats.iter().any(|(seen, _)| *seen == exam) {
                    cats.push((exam, percent));
                }
                cats
            });
        let cat = |exam: &str| cats.iter().find(|(name, _)| name == exam).map(|c| c.1);
        for (exam, percent) in &cats {
            if best_cat.as_ref().is_none_or(|(best, _)| percent > best) {
                best_cat = Some((
                    *percent,
                    WrappedCat {
                        course: course.name.clone(),
                        exam: exam.clone(),
                        percent: percent.round() as i32,
                    },
                ));
            }
        }
        if let (Some(one), Some(two)) = (cat("CAT-I"), cat("CAT-II")) {
            rises.push((&course.name, two - one));
        }
    }
    let best_course = marks
        .courses
        .iter()
        .filter(|course| course.max_weighted.is_finite() && course.max_weighted >= 50.0)
        .filter_map(|course| {
            Some((
                course,
                course.percent.filter(|p| p.is_finite())?.clamp(0.0, 100.0),
            ))
        })
        // First of equals, as best_cat above: max_by keeps the last.
        .reduce(|best, course| if course.1 > best.1 { course } else { best });
    let report = WrappedMarks {
        best_cat: best_cat.map(|(_, cat)| cat),
        best_course: best_course.map(|(course, _)| course.name.clone()),
        best_course_percent: best_course.map_or(0, |(_, percent)| percent.round() as i32),
        cat_change: (!rises.is_empty())
            .then(|| (rises.iter().map(|r| r.1).sum::<f64>() / rises.len() as f64).round() as i32),
        most_improved: rises
            .iter()
            .filter(|r| r.1.round() >= 1.0)
            .reduce(|best, rise| if rise.1 > best.1 { rise } else { best })
            .map(|r| WrappedRise {
                course: r.0.to_string(),
                points: r.1.round() as i32,
            }),
    };
    (report.best_cat.is_some() || report.best_course.is_some() || report.cat_change.is_some())
        .then_some(report)
}

/// A marks title's kind of [`KINDS`], the first that matches ignoring case: "QUIZ1" is
/// quizzes, "Exp1+2" and "Final LAB Report" lab experiments, "DA-1" a digital assessment.
pub(super) fn assessment_kind(title: &str) -> &'static str {
    let lower = title.to_lowercase();
    let da = lower
        .split(|c: char| !c.is_ascii_alphabetic())
        .any(|word| word == "da");
    // Whole words (with an optional number stuck on: "FAT1", "Exp2"), so
    // "Father's Day", "expected" and "available" are not FATs/lab work.
    let word = |stems: &[&str]| {
        lower
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|token| {
                stems.iter().any(|stem| {
                    token == *stem
                        || token.strip_prefix(stem).is_some_and(|rest| {
                            !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit())
                        })
                })
            })
    };
    // Whole words throughout, not substrings: "Quizzical", "Projected"
    // and "Reported" are not a quiz, a project or a report.
    let rules = [
        word(&["quiz", "quizzes"]),
        // Whole-word CAT/CATs only: "CATALOG Review" is not a CAT.
        cat_of(title).is_some() || word(&["cat", "cats"]),
        word(&["fat"]),
        word(&["exp", "experiment", "experiments", "lab"]),
        // "Digital-Assessment" too, not only the spaced form; the
        // two words adjacent, so an assessment of digital systems
        // is not one.
        da || lower
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|token| !token.is_empty())
            .collect::<Vec<_>>()
            .windows(2)
            .any(|pair| {
                pair.first() == Some(&"digital")
                    && matches!(pair.get(1), Some(&"assessment" | &"assessments"))
            }),
        word(&[
            "review", "reviews", "project", "projects", "report", "reports",
        ]),
        word(&["assignment", "assignments"]),
    ];
    rules
        .iter()
        .position(|&hit| hit)
        .and_then(|at| KINDS.get(at))
        .or(KINDS.last())
        .copied()
        .unwrap_or_default()
}

/// Posted assessments, re-evaluations left out, with their course's name.
/// An absence is not a scored assessment: a stray scored value riding
/// along with it (which `marks` already refuses as a percent) must not
/// count it here either, or as a full mark.
pub(super) fn posted(marks: &Marks) -> impl Iterator<Item = (&str, &Assessment)> {
    marks.courses.iter().flat_map(|course| {
        course
            .assessments
            .iter()
            // A negative scored value is corrupt, not a posted mark
            // (marks.rs gives it no percent): it must not inflate the
            // assessment count or full marks' denominator.
            .filter(|a| {
                a.scored.is_some_and(|scored| scored >= 0.0)
                    && !a.reevaluation
                    && a.band != ScoreBand::Absent
            })
            .map(move |a| (course.name.as_str(), a))
    })
}

/// The kinds of `titles` with one or more, most first, ties in [`KINDS`] order.
pub(super) fn by_kind<'a>(titles: impl Iterator<Item = &'a str>) -> Vec<WrappedKindCount> {
    let kinds: Vec<&str> = titles.map(assessment_kind).collect();
    let mut counts: Vec<WrappedKindCount> = KINDS
        .iter()
        .map(|&kind| WrappedKindCount {
            kind: kind.to_string(),
            count: kinds.iter().filter(|&&k| k == kind).count() as i32,
        })
        .filter(|kind| kind.count > 0)
        .collect();
    counts.sort_by_key(|kind| std::cmp::Reverse(kind.count));
    counts
}

/// None without a full mark.
pub(super) fn full_marks(marks: &Marks) -> Option<WrappedFullMarks> {
    let full: Vec<(&str, &Assessment)> = posted(marks)
        // An absence with a stray full score printed beside it is not
        // a full mark (marks.rs already gains it nothing).
        .filter(|(_, a)| {
            a.band != ScoreBand::Absent
                && a.max > 0.0
                && a.scored.is_some_and(|scored| scored >= a.max)
        })
        .collect();
    let (course, top_count) = most(full.iter().map(|(name, _)| (name.to_string(), 1)))?;
    Some(WrappedFullMarks {
        count: full.len() as i32,
        of: posted(marks).count() as i32,
        by_kind: by_kind(full.iter().map(|(_, a)| a.title.as_str())),
        top_course: (top_count > 1).then_some(course),
        top_count,
    })
}

/// None without a posted assessment.
pub(super) fn assessments(marks: &Marks) -> Option<WrappedAssessments> {
    let total = posted(marks).count() as i32;
    (total > 0).then(|| WrappedAssessments {
        total,
        by_kind: by_kind(posted(marks).map(|(_, a)| a.title.as_str())),
    })
}

/// Papers dated before `today`: the ones already sat.
pub(super) fn exams(exams: &Exams, today: i32) -> Option<WrappedExams> {
    let sat = |group: &'_ crate::exams::ExamGroup| {
        group
            .papers
            .iter()
            .filter(|paper| paper.day.is_some_and(|day| day < today))
            .count() as i32
    };
    let papers = |matches: &dyn Fn(&str) -> bool| -> i32 {
        exams
            .groups
            .iter()
            .filter(|group| matches(&group.name))
            .map(sat)
            .sum()
    };
    // Every sat paper counts, as crunch/minutes/venue already did: a final-named
    // group (FAT, Lab FAT) is a final, anything else (CAT, Mid-Term, MSE) internal.
    // Counting only CAT/FAT names dropped papers the rest of the slide included.
    let is_final = |n: &str| n.to_uppercase().contains("FAT") || n.to_uppercase().contains("FINAL");
    let (cats, fats) = (papers(&|n| !is_final(n)), papers(&is_final));
    let venues = exams
        .groups
        .iter()
        .flat_map(|group| &group.papers)
        .filter(|paper| paper.day.is_some_and(|day| day < today))
        // "-" and blank are VTOP's no-venue, not a venue: they must
        // not win top venue over a real room.
        .filter_map(|paper| {
            let venue = paper.venue.as_deref()?.trim();
            (!venue.is_empty() && venue != "-").then(|| (venue.to_string(), 1))
        });
    let minutes = exams
        .groups
        .iter()
        .flat_map(|group| group.papers.iter().map(move |paper| (group, paper)))
        .filter(|(_, paper)| paper.day.is_some_and(|day| day < today))
        .map(|(group, paper)| match (paper.start, paper.end) {
            (Some(start), Some(end)) if end > start => end.saturating_sub(start),
            _ if is_final(&group.name) => FAT_MINUTES,
            _ => CAT_MINUTES,
        })
        .fold(0i32, i32::saturating_add);
    (cats.saturating_add(fats) > 0).then(|| WrappedExams {
        cats,
        fats,
        top_venue: most(venues).map(|(venue, _)| venue),
        minutes,
    })
}

/// Papers dated before `today`, across every exam: the busiest 7 days from a paper's day, the
/// earliest of equals; none under [`CRUNCH_MIN`] papers in it.
pub(super) fn crunch(exams: &Exams, today: i32) -> Option<WrappedCrunch> {
    let mut days: Vec<i32> = exams
        .groups
        .iter()
        .flat_map(|group| &group.papers)
        .filter_map(|paper| paper.day.filter(|&day| day < today))
        .collect();
    days.sort_unstable();
    let on = |day: i32| days.iter().filter(|&&d| d == day).count() as i32;
    let (papers, first_day) = days
        .iter()
        .map(|&from| ((from..from.saturating_add(7)).map(on).sum::<i32>(), from))
        .max_by_key(|&(n, from)| (n, std::cmp::Reverse(from)))
        .filter(|&(n, _)| n >= CRUNCH_MIN)?;
    let (most_in_a_day, most_day) = days
        .iter()
        .map(|&day| (on(day), day))
        .max_by_key(|&(n, day)| (n, std::cmp::Reverse(day)))?;
    // Always 7 long, as documented: a first day near i32::MAX
    // truncated the range form.
    let by_day = (0..7).map(|i| on(first_day.saturating_add(i))).collect();
    days.dedup();
    Some(WrappedCrunch {
        papers,
        first_day,
        last_day: first_day.saturating_add(6),
        by_day,
        most_in_a_day,
        most_day,
        exam_days: days.len() as i32,
    })
}

/// The semester's course codes, uppercase. Blank is no identity: it must
/// not match a blank-code history course into this semester's session.
pub(super) fn grade_codes(grades: &Grades) -> HashSet<String> {
    grades
        .courses
        .iter()
        .map(|course| course.code.trim().to_uppercase())
        .filter(|code| !code.is_empty())
        .collect()
}

/// A session's exam month ("Nov-2025") as months since year 0; none for "Other".
pub(super) fn session_month(session: &GradeSession) -> Option<i32> {
    let month = session.month.trim();
    if month.is_empty() {
        return None;
    }
    day_month(records::history_day(&format!("01-{month}"))?)
}

/// `day`'s month, as [`session_month`].
pub(super) fn day_month(day: i32) -> Option<i32> {
    let (year, month, _) = vtop_proto::dates::civil_date(i64::from(day));
    Some(year as i32 * 12 + month as i32 - 1)
}

/// The indices in `history.sessions` of this semester's exam session and of the one before it.
/// This semester's is the newest dated session after the month classes started (`first_day`),
/// or in it when classes also ended that month (`last_day`, a short summer semester), that
/// holds one of its course `codes`, so an earlier attempt of a re-registered course stays in its
/// own session. A session more than two months after classes ended is a later retake of the
/// same code, not this semester, when an in-window session exists; with none in window the
/// newest candidate still wins, as before. The one before is the newest dated session older
/// than that; while this semester isn't in the history yet, the newest session no later
/// than the month classes started — a later session is a future semester, not the
/// previous one, however the history came to hold it.
pub(super) fn sessions(
    history: &GradeHistory,
    codes: &HashSet<String>,
    first_day: i32,
    last_day: i32,
) -> (Option<usize>, Option<usize>) {
    let dated = || {
        history
            .sessions
            .iter()
            .enumerate()
            .filter_map(|(at, session)| Some((at, session_month(session)?, session)))
    };
    let (started, ended) = (day_month(first_day), day_month(last_day));
    let candidates: Vec<(usize, i32)> = dated()
        .filter(|&(_, month, session)| {
            started.is_some_and(|started| {
                month > started || (month == started && ended == Some(started))
            }) && session
                .courses
                .iter()
                .any(|c| codes.contains(&c.code.trim().to_uppercase()))
        })
        .map(|(at, month, _)| (at, month))
        .collect();
    let in_window = candidates
        .iter()
        .copied()
        .filter(|&(_, month)| ended.is_some_and(|ended| month <= ended + 2))
        .max_by_key(|&(at, month)| (month, at));
    let this = in_window.or_else(|| {
        candidates
            .into_iter()
            .max_by_key(|&(at, month)| (month, at))
    });
    let before = dated()
        .filter(|&(at, month, _)| match this {
            Some((this, newest)) => at != this && month < newest,
            None => started.is_some_and(|started| month <= started),
        })
        .max_by_key(|&(at, month, _)| (month, at))
        .map(|(at, _, _)| at);
    (this.map(|(at, _)| at), before)
}

/// None until VTOP posts a grade with points. From the semester's own grades page, else from
/// `this`, its session in the grade history (an old semester's page isn't cached); the S record
/// needs `this` too.
pub(super) fn grades(
    own: Option<&Grades>,
    history: Option<&GradeHistory>,
    this: Option<usize>,
) -> Option<WrappedGrades> {
    let session = history
        .zip(this)
        .and_then(|(history, this)| history.sessions.get(this));
    let graded = own.filter(|own| own.courses.iter().any(|c| grade_points(&c.grade).is_some()));
    let (gpa, mix) = match graded {
        Some(own) => {
            let summary = semester_summary(own.courses.clone(), history.cloned());
            (summary.gpa?, summary.counts)
        }
        None => {
            let session = session?;
            let mix = counts(session.courses.iter().map(|c| c.grade.as_str()));
            (session.gpa?, mix)
        }
    };
    let s_count = mix
        .iter()
        .find(|count| count.grade == "S")
        .map_or(0, |count| count.count);
    // The S grades of each earlier semester (dated exam session) in the history.
    let this_month = session.and_then(session_month);
    let earlier: Vec<i32> = history
        .iter()
        .flat_map(|history| &history.sessions)
        .filter(|session| {
            !session.courses.is_empty()
                && this_month
                    .zip(session_month(session))
                    .is_some_and(|(this, m)| m < this)
        })
        // Normalised like `counts`/`passed`: a lowercase/padded " s "
        // in an earlier session is still an S to beat.
        .map(|session| {
            session
                .courses
                .iter()
                .filter(|c| c.grade.trim().eq_ignore_ascii_case("S"))
                .count() as i32
        })
        .collect();
    Some(WrappedGrades {
        gpa,
        mix,
        s_count,
        s_record: s_count > 0 && !earlier.is_empty() && earlier.iter().all(|&n| s_count > n),
    })
}

/// `this` is this semester's session in the grade history. The CGPA as it was then: before over
/// the dated sessions older than this one (none for a first semester), after over those and
/// this one, so later semesters are left out of an old semester's story. After is VTOP's own
/// while no later session exists.
pub(super) fn cgpa(history: &GradeHistory, this: usize) -> Option<WrappedCgpa> {
    let session = history.sessions.get(this)?;
    let month = session_month(session)?;
    let newest = !history
        .sessions
        .iter()
        .any(|s| session_month(s).is_some_and(|m| m > month));
    // One course's credits once, as `cumulative` counts the total:
    // a code listed twice in the session (a duplicate row, a second
    // attempt) must not earn its credits twice in the semester
    // figure while the total counts it once. A blank code is its
    // own course, as there.
    let mut earned_by_code: Vec<(String, f64)> = Vec::new();
    for (at, course) in session.courses.iter().enumerate() {
        if !passed(&course.grade) {
            continue;
        }
        let Some(credit) = course
            .credits
            .filter(|credit| credit.is_finite() && *credit > 0.0)
        else {
            continue;
        };
        let code = course.code.trim().to_uppercase();
        let code = if code.is_empty() {
            format!("\0{at}")
        } else {
            code
        };
        match earned_by_code.iter_mut().find(|(seen, _)| *seen == code) {
            Some((_, earned)) => *earned = credit,
            None => earned_by_code.push((code, credit)),
        }
    }
    // Saturate, as in `cumulative`: drift-scale credits must not
    // sum to an infinite semester total.
    let earned = earned_by_code
        .into_iter()
        .fold(0.0, |sum, (_, credit)| (sum + credit).min(f64::MAX));
    let vtop = |raw: &str| raw.trim().parse::<f64>().ok().filter(|n| n.is_finite());
    let (after, total) = if newest {
        (
            // A CGPA outside 0–10 is drift, not a story fact.
            vtop(&history.cgpa).filter(|n| (0.0..=10.0).contains(n))?,
            vtop(&history.credits_earned)
                .filter(|n| *n >= 0.0)
                .unwrap_or(0.0),
        )
    } else {
        let (cgpa, total) = cumulative(history, |m| m <= month);
        (cgpa?, total)
    };
    Some(WrappedCgpa {
        before: cumulative(history, |m| m < month).0,
        after,
        credits_semester: earned,
        credits_total: total,
    })
}

/// A grade that earns the course's credits: S–E and P, as
/// `pass_fail_counts` counts them. Anything else (F, N, blank, or an
/// unknown code like I/W/X) earns nothing until VTOP says otherwise —
/// the old "not F/N" rule credited every unknown grade.
pub(super) fn passed(grade: &str) -> bool {
    matches!(
        grade.trim().to_uppercase().as_str(),
        "S" | "A" | "B" | "C" | "D" | "E" | "P"
    )
}

/// The CGPA (none without a graded credit) and credits earned over the dated sessions whose
/// month `counts`. A course taken more than once counts its latest attempt only, as VTOP's CGPA
/// does; N and grades without points are left out of the CGPA, as in a session's GPA.
pub(super) fn cumulative(
    history: &GradeHistory,
    counts: impl Fn(i32) -> bool,
) -> (Option<f64>, f64) {
    // The scaled weighted mean, as in a session's GPA: plain sums
    // overflowed to inf/inf = NaN on drift-scale credits, and earned
    // saturated instead of reading infinite.
    let mut earned = 0.0;
    let mut pairs = Vec::new();
    for course in latest(history, counts) {
        let Some(credit) = course
            .credits
            .filter(|credit| credit.is_finite() && *credit > 0.0)
        else {
            continue;
        };
        if passed(&course.grade) {
            earned = (earned + credit).min(f64::MAX);
        }
        // Normalised like grade_points: a lowercase/padded " n " is
        // still N and stays out of the CGPA denominator.
        if let Some(value) =
            grade_points(&course.grade).filter(|_| course.grade.trim().to_uppercase() != "N")
        {
            pairs.push((credit, value));
        }
    }
    (weighted_gpa(pairs.into_iter()).0, earned)
}

/// `value` in hundredths, as the story draws a GPA.
pub(super) fn hundredths(value: f64) -> f64 {
    (value * 100.0).round()
}

/// Each course code's pooled attendance (theory and lab together) against its score: the grand
/// total when the grades page has one for [`ROI_MIN`] courses, else weighted marks so far (over
/// [`ROI_MARKS_MIN`] assessed). None under [`ROI_MIN`] such courses.
pub(super) fn roi(
    courses: &[AttendanceCourse],
    grades: Option<&Grades>,
    marks: Option<&Marks>,
) -> Option<WrappedRoi> {
    let key = |code: &str| code.trim().to_uppercase();
    // (code, name, attended, counted), codes in the order first seen.
    // Wide sums of per-course capped counts, as in `pooled`: plain i32
    // adds overflowed on drifted counts, and one part's excess over
    // its counted masked the other part's absences.
    let mut pooled: Vec<(String, String, i64, i64)> = Vec::new();
    for course in courses {
        // A blank code has no score to match against: pooling every
        // blank-code course into one point paired their summed
        // attendance with whichever blank-code score came first.
        if course.code.trim().is_empty() {
            continue;
        }
        match pooled.iter_mut().find(|p| p.0 == key(&course.code)) {
            Some(p) => {
                p.2 += i64::from(capped_attended(course));
                p.3 += i64::from(course.counted.max(0));
            }
            None => pooled.push((
                key(&course.code),
                course.name.clone(),
                i64::from(capped_attended(course)),
                i64::from(course.counted.max(0)),
            )),
        }
    }
    let total = |code: &str| -> Option<f64> {
        grades?
            .courses
            .iter()
            .find(|course| key(&course.code) == code)?
            .total
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|total| (0.0..=100.0).contains(total))
    };
    let marked = |code: &str| -> Option<f64> {
        let parts = marks?.courses.iter().filter(|c| key(&c.code) == code);
        let (weighted, max) =
            parts.fold((0.0, 0.0), |(w, m), c| (w + c.weighted, m + c.max_weighted));
        // Non-finite or negative marks are drift: NaN here rounded to
        // a 0 score and poisoned the correlation verdict.
        (max.is_finite() && weighted.is_finite() && weighted >= 0.0 && max >= ROI_MARKS_MIN)
            .then_some(weighted * 100.0 / max)
            .filter(|score| score.is_finite())
    };
    let paired = |score: &dyn Fn(&str) -> Option<f64>| -> Vec<WrappedRoiPoint> {
        pooled
            .iter()
            .filter_map(|(code, name, attended, counted)| {
                Some(WrappedRoiPoint {
                    course: name.clone(),
                    attendance: percent_wide(*attended, *counted)?,
                    // Out of 100, as documented: bonus marks can push the
                    // weighted marks past the assessed maximum.
                    score: (score(code)?.round() as i32).clamp(0, 100),
                })
            })
            .collect()
    };
    let (points, source) = match paired(&total) {
        points if points.len() >= ROI_MIN => (points, WrappedScoreSource::Total),
        _ => (paired(&marked), WrappedScoreSource::Marks),
    };
    if points.len() < ROI_MIN {
        return None;
    }
    let gap = |p: &WrappedRoiPoint| p.score - p.attendance;
    // The most score over attendance, the higher score among equals.
    let best = points
        .iter()
        .enumerate()
        .max_by_key(|&(at, p)| (gap(p), p.score, std::cmp::Reverse(at)))
        .map(|(at, _)| at)?;
    let grind = points
        .iter()
        .enumerate()
        .filter(|&(at, p)| at != best && -gap(p) >= GRIND_GAP)
        .max_by_key(|&(at, p)| (-gap(p), p.attendance, std::cmp::Reverse(at)))
        .map(|(at, _)| at);
    let verdict = match correlation(&points) {
        Some(r) if r >= PAID_OFF_R => WrappedRoiVerdict::ShowedUpPaidOff,
        Some(r) if r <= BUNKED_R => WrappedRoiVerdict::BunkedAndAced,
        _ => WrappedRoiVerdict::NoPattern,
    };
    Some(WrappedRoi {
        points,
        source,
        verdict,
        best: best as i32,
        grind: grind.map(|at| at as i32),
    })
}

/// Pearson's r of attendance and score; none when either never varies.
fn correlation(points: &[WrappedRoiPoint]) -> Option<f64> {
    let n = points.len() as f64;
    let (xs, ys): (Vec<f64>, Vec<f64>) = points
        .iter()
        .map(|p| (f64::from(p.attendance), f64::from(p.score)))
        .unzip();
    let (mx, my) = (xs.iter().sum::<f64>() / n, ys.iter().sum::<f64>() / n);
    let (mut sxy, mut sxx, mut syy) = (0.0, 0.0, 0.0);
    for (x, y) in xs.iter().zip(&ys) {
        sxy += (x - mx) * (y - my);
        sxx += (x - mx) * (x - mx);
        syy += (y - my) * (y - my);
    }
    (sxx > 0.0 && syy > 0.0).then(|| sxy / (sxx * syy).sqrt())
}

/// `this` is this semester's session in the grade history. The graded sessions up to it (later
/// ones left out of an old semester's story), its GPA's rank among them, and credits earned up
/// to it by course distribution. None without this semester's GPA or under [`DEGREE_MIN`]
/// graded sessions.
pub(super) fn degree(history: &GradeHistory, this: usize) -> Option<WrappedDegree> {
    let session = history.sessions.get(this)?;
    let month = session_month(session)?;
    let gpa = session.gpa?;
    let mut graded: Vec<(i32, usize, &GradeSession)> = history
        .sessions
        .iter()
        .enumerate()
        .filter(|(_, s)| s.gpa.is_some())
        .filter_map(|(at, s)| Some((session_month(s)?, at, s)))
        .filter(|&(m, _, _)| m <= month)
        .collect();
    if graded.len() < DEGREE_MIN {
        return None;
    }
    graded.sort_by_key(|&(m, at, _)| (m, at));
    // At hundredths, as drawn, so equal GPAs share a rank.
    let rank = 1 + graded
        .iter()
        .filter(|(_, _, s)| s.gpa.is_some_and(|g| hundredths(g) > hundredths(gpa)))
        .count() as i32;
    let (cgpa, credits) = cumulative(history, |m| m <= month);
    let mut by_distribution: Vec<WrappedCredits> = Vec::new();
    for (code, credit) in latest_passed(history, |m| m <= month) {
        let label = distribution(&code);
        match by_distribution.iter_mut().find(|c| c.label == label) {
            // Saturate as `cumulative` does: two drift-scale credits in
            // one distribution summed to infinity here.
            Some(c) => c.credits = (c.credits + credit).min(f64::MAX),
            None => by_distribution.push(WrappedCredits {
                label,
                credits: credit,
            }),
        }
    }
    by_distribution.sort_by(|a, b| {
        b.credits
            .total_cmp(&a.credits)
            .then_with(|| a.label.cmp(&b.label))
    });
    Some(WrappedDegree {
        semesters: graded
            .iter()
            .map(|&(_, at, s)| WrappedSemesterGpa {
                short: s.short.clone(),
                gpa: s.gpa.unwrap_or_default(),
                current: at == this,
            })
            .collect(),
        rank,
        credits,
        by_distribution,
        cgpa,
    })
}

/// "Core" for programme core (PC), "Univ" for university core (UC), "Elect" for electives (PE,
/// UE, OE), else the code itself.
fn distribution(code: &str) -> String {
    match code.trim().to_uppercase().as_str() {
        "PC" | "PCC" => "Core".to_string(),
        "UC" | "UCC" => "Univ".to_string(),
        "PE" | "UE" | "OE" | "PEC" | "UEC" => "Elect".to_string(),
        "" => "Other".to_string(),
        other => other.to_string(),
    }
}

/// Each passed course's distribution and credits, as [`cumulative`] counts credits earned.
fn latest_passed(history: &GradeHistory, counts: impl Fn(i32) -> bool) -> Vec<(String, f64)> {
    let mut passed: Vec<(String, f64)> = latest(history, counts)
        .into_iter()
        .filter(|course| passed(&course.grade))
        .filter_map(|course| {
            Some((
                course.distribution.clone(),
                course.credits.filter(|c| c.is_finite() && *c > 0.0)?,
            ))
        })
        .collect();
    passed.sort_by(|a, b| a.0.cmp(&b.0));
    passed
}

/// Each course's latest attempt in the dated sessions whose month `counts`, by code.
/// A blank code is no identity: each blank-code row is its own course, not
/// the latest attempt of every other blank-code row (which dropped their
/// credits and grades from the CGPA).
fn latest(history: &GradeHistory, counts: impl Fn(i32) -> bool) -> Vec<&HistoryCourse> {
    let mut latest: HashMap<String, (i32, &HistoryCourse)> = HashMap::new();
    for (session_at, session) in history.sessions.iter().enumerate() {
        let Some(month) = session_month(session).filter(|&m| counts(m)) else {
            continue;
        };
        for (course_at, course) in session.courses.iter().enumerate() {
            let code = course.code.trim().to_uppercase();
            let code = if code.is_empty() {
                format!("\0{session_at}:{course_at}")
            } else {
                code
            };
            if latest.get(&code).is_none_or(|&(seen, _)| month >= seen) {
                latest.insert(code, (month, course));
            }
        }
    }
    // Sorted by code: HashMap order varied run to run, and the CGPA's
    // float sums over these pairs could differ in the last ulp.
    let mut latest: Vec<(String, &HistoryCourse)> = latest
        .into_iter()
        .map(|(code, (_, course))| (code, course))
        .collect();
    latest.sort_by(|a, b| a.0.cmp(&b.0));
    latest.into_iter().map(|(_, course)| course).collect()
}
