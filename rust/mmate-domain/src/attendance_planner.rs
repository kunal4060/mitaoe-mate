//! Clean MITAOE attendance planner + next-class maths, salvaged from
//! the legacy attendance page (`pages/attendance.rs`, deleted in the
//! attendance swap) and re-expressed over the clean bridge records
//! ([`crate::erp_pages::ErpAttendanceCourse`] /
//! [`crate::erp_pages::ErpTimetableSlot`]).
//!
//! The one rule that matters here: **an unknown rule means no
//! verdict.** MITAOE's attendance threshold and whether OD counts as
//! attended are both unmeasured (docs/DATA-LAYER-BRIDGE.md pending
//! decisions), so neither is baked in — in particular there is no
//! hard-coded 75 anywhere in this module. A caller that one day
//! measures the rule passes it in [`AttendanceRule`]; until then
//! [`planner_verdict`] returns `None` and screens show the ERP's own
//! figures with no skip/attend advice derived from a guess. A guessed
//! rule must never tell a student they may skip into detention.

use crate::erp_pages::ErpTimetableSlot;

/// The institution's attendance rule, as far as it is measured.
/// `None` on either field is "not measured yet", never a default.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AttendanceRule {
    /// Minimum percent to stay eligible, when measured.
    pub threshold_percent: Option<f32>,
    /// Whether an OD class counts as attended, when measured.
    pub od_counts_as_present: Option<bool>,
}

impl AttendanceRule {
    /// Nothing measured: the state MITAOE is in today. Every
    /// planner verdict under this rule is withheld.
    pub const UNKNOWN: Self = Self {
        threshold_percent: None,
        od_counts_as_present: None,
    };
}

impl Default for AttendanceRule {
    fn default() -> Self {
        Self::UNKNOWN
    }
}

/// A planner verdict under a fully measured rule. `classes_needed`
/// is `None` when no number of attended classes reaches the
/// threshold (a 100% threshold with an absence already recorded):
/// unreachable is stated, never capped into a finite lie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlannerVerdict {
    /// Classes that may still be missed while staying at or above
    /// the threshold.
    pub skippable: u32,
    /// Classes that must be attended in a row to reach the
    /// threshold; `Some(0)` when already there.
    pub classes_needed: Option<u32>,
}

/// The planner verdict for `present` of `total` held classes, with
/// `od` OD classes where the ERP prints them (`None` = not printed,
/// never 0), under `rule`.
///
/// Withheld (`None`) when: the threshold is unmeasured or not a
/// sane percent, the OD rule is unmeasured, OD counts as present
/// but the OD count was not printed, or the counts are impossible
/// (present above total, or present + OD above total under an
/// OD-counts rule) — corrupt counts get no verdict either.
pub fn planner_verdict(
    present: u32,
    total: u32,
    od: Option<u32>,
    rule: AttendanceRule,
) -> Option<PlannerVerdict> {
    let threshold = rule
        .threshold_percent
        .filter(|t| t.is_finite() && *t > 0.0 && *t <= 100.0)?;
    let attended = match rule.od_counts_as_present {
        // Unmeasured OD rule: no verdict, even at OD 0 — the rule,
        // not this course's count, is what is unknown.
        None => return None,
        Some(false) => u64::from(present),
        Some(true) => u64::from(present) + u64::from(od?),
    };
    let held = u64::from(total);
    if attended > held {
        return None;
    }
    if held == 0 {
        return Some(PlannerVerdict {
            skippable: 0,
            classes_needed: Some(0),
        });
    }
    // Exact comparisons in f64: counts are u32, so attended/held
    // and the threshold products below are far inside f64's exact
    // integer range; the boundary (exactly at threshold) counts as
    // meeting it, as the ERP's own percent line does.
    let t = f64::from(threshold);
    let a = attended as f64;
    let h = held as f64;
    // Largest s with a / (h + s) >= t/100  <=>  s <= 100a/t - h.
    let skippable = if 100.0 * a >= t * h {
        ((100.0 * a / t) - h).floor().max(0.0)
    } else {
        0.0
    };
    // Smallest n with (a + n) / (h + n) >= t/100
    //   <=>  n * (100 - t) >= t*h - 100a.
    let classes_needed = if 100.0 * a >= t * h {
        Some(0.0)
    } else if t >= 100.0 {
        None
    } else {
        let n = ((t * h - 100.0 * a) / (100.0 - t)).ceil();
        // Verify against float drift at the boundary: step down
        // while the smaller n already meets the line, up while
        // this one does not. Each loop runs at most a step or two.
        let mut n = n.max(1.0);
        while n > 1.0 && 100.0 * (a + n - 1.0) >= t * (h + n - 1.0) {
            n -= 1.0;
        }
        while 100.0 * (a + n) < t * (h + n) {
            n += 1.0;
        }
        Some(n)
    };
    Some(PlannerVerdict {
        skippable: u32::try_from(skippable as u64).unwrap_or(u32::MAX),
        classes_needed: classes_needed.map(|n| u32::try_from(n as u64).unwrap_or(u32::MAX)),
    })
}

/// When a course next meets, from the clean weekly timetable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NextClass {
    pub course_code: String,
    pub course_name: Option<String>,
    /// `Mon` … `Sun`, as the bridge labels it.
    pub weekday: String,
    pub slot_label: String,
    /// Minutes from midnight; always parsed (an unparsed slot
    /// cannot be ordered, so it never wins "next").
    pub start_min: u16,
    pub end_min: Option<u16>,
    /// 0 = today, 7 = the same weekday next week.
    pub days_ahead: u8,
}

fn weekday_rank(label: &str) -> Option<u8> {
    match label {
        "Mon" => Some(0),
        "Tue" => Some(1),
        "Wed" => Some(2),
        "Thu" => Some(3),
        "Fri" => Some(4),
        "Sat" => Some(5),
        "Sun" => Some(6),
        _ => None,
    }
}

/// The next meeting of each course in `slots` from `weekday`
/// (`Mon` … `Sun`) at `minute` minutes from midnight, soonest
/// first — the clean analogue of the legacy `next_classes`, minus
/// the academic-calendar joins MITAOE has no clean source for yet
/// (holidays/exam days are not invented). A class today counts
/// once it has not started yet; the weekly timetable repeats, so
/// every course with a timed slot meets within 7 days. Courses are
/// keyed by code; slots without a parsed start cannot be ordered
/// and are left out, never timed by guessing. An unknown `weekday`
/// label answers empty rather than guessing a day.
pub fn next_classes(slots: &[ErpTimetableSlot], weekday: &str, minute: u16) -> Vec<NextClass> {
    let Some(today) = weekday_rank(weekday) else {
        return Vec::new();
    };
    let mut next: Vec<NextClass> = Vec::new();
    for days_ahead in 0..=7u8 {
        let rank = (today + days_ahead) % 7;
        let mut meeting: Vec<(&ErpTimetableSlot, u16)> = slots
            .iter()
            .filter_map(|slot| {
                let start = slot.start_min?;
                (weekday_rank(&slot.weekday) == Some(rank) && (days_ahead > 0 || start > minute))
                    .then_some((slot, start))
            })
            .collect();
        meeting.sort_by_key(|(_, start)| *start);
        for (slot, start) in meeting {
            if next
                .iter()
                .any(|known| known.course_code == slot.course_code)
            {
                continue;
            }
            next.push(NextClass {
                course_code: slot.course_code.clone(),
                course_name: slot.course_name.clone(),
                weekday: slot.weekday.clone(),
                slot_label: slot.slot_label.clone(),
                start_min: start,
                end_min: slot.end_min,
                days_ahead,
            });
        }
    }
    next.sort_by_key(|class| (class.days_ahead, class.start_min));
    next
}

/// The single next class overall, or `None` with no timed slot.
pub fn next_class(slots: &[ErpTimetableSlot], weekday: &str, minute: u16) -> Option<NextClass> {
    next_classes(slots, weekday, minute).into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measured(threshold: f32, od_counts: bool) -> AttendanceRule {
        AttendanceRule {
            threshold_percent: Some(threshold),
            od_counts_as_present: Some(od_counts),
        }
    }

    #[test]
    fn unknown_rule_means_no_verdict() {
        // Neither half measured, and each half alone: no verdict.
        // (The threshold values here are test inputs, not a rule
        // this module assumes.)
        assert_eq!(
            planner_verdict(34, 40, Some(2), AttendanceRule::UNKNOWN),
            None
        );
        assert_eq!(
            planner_verdict(
                34,
                40,
                Some(2),
                AttendanceRule {
                    threshold_percent: Some(80.0),
                    od_counts_as_present: None,
                }
            ),
            None
        );
        assert_eq!(
            planner_verdict(
                34,
                40,
                Some(2),
                AttendanceRule {
                    threshold_percent: None,
                    od_counts_as_present: Some(true),
                }
            ),
            None
        );
        // An insane threshold is unmeasured, not a verdict line.
        for bad in [0.0, -5.0, 100.5, f32::NAN, f32::INFINITY] {
            assert_eq!(planner_verdict(34, 40, Some(0), measured(bad, false)), None);
        }
    }

    #[test]
    fn verdict_maths_at_a_measured_threshold() {
        // 34/40 at an 80% line: 34/42 = 80.95% stands, 34/43 falls.
        assert_eq!(
            planner_verdict(34, 40, Some(0), measured(80.0, false)),
            Some(PlannerVerdict {
                skippable: 2,
                classes_needed: Some(0),
            })
        );
        // 28/40 = 70% at 80%: (28+20)/(40+20) = 80% exactly.
        assert_eq!(
            planner_verdict(28, 40, Some(0), measured(80.0, false)),
            Some(PlannerVerdict {
                skippable: 0,
                classes_needed: Some(20),
            })
        );
        // Exactly on the line meets it.
        assert_eq!(
            planner_verdict(32, 40, Some(0), measured(80.0, false)),
            Some(PlannerVerdict {
                skippable: 0,
                classes_needed: Some(0),
            })
        );
        // No classes yet: nothing to skip, nothing owed.
        assert_eq!(
            planner_verdict(0, 0, Some(0), measured(80.0, false)),
            Some(PlannerVerdict {
                skippable: 0,
                classes_needed: Some(0),
            })
        );
        // A 100% line with an absence recorded is unreachable,
        // stated as None, never a capped finite number.
        assert_eq!(
            planner_verdict(39, 40, Some(0), measured(100.0, false)),
            Some(PlannerVerdict {
                skippable: 0,
                classes_needed: None,
            })
        );
    }

    #[test]
    fn od_rule_changes_the_verdict_and_unprinted_od_withholds_it() {
        // 30 present + 4 OD of 40 at 80%: counts-as-present stands
        // (34/40), present-only falls (30/40, needs 10 in a row).
        assert_eq!(
            planner_verdict(30, 40, Some(4), measured(80.0, true)),
            Some(PlannerVerdict {
                skippable: 2,
                classes_needed: Some(0),
            })
        );
        assert_eq!(
            planner_verdict(30, 40, Some(4), measured(80.0, false)),
            Some(PlannerVerdict {
                skippable: 0,
                classes_needed: Some(10),
            })
        );
        // OD counts but the table printed no per-course OD: the
        // count is unknown, so the verdict is withheld.
        assert_eq!(planner_verdict(30, 40, None, measured(80.0, true)), None);
        // Present-only needs no OD count.
        assert!(planner_verdict(30, 40, None, measured(80.0, false)).is_some());
    }

    #[test]
    fn impossible_counts_get_no_verdict() {
        assert_eq!(
            planner_verdict(50, 40, Some(0), measured(80.0, false)),
            None
        );
        assert_eq!(planner_verdict(38, 40, Some(4), measured(80.0, true)), None);
    }

    fn slot(weekday: &str, start: Option<u16>, code: &str) -> ErpTimetableSlot {
        ErpTimetableSlot {
            weekday: weekday.into(),
            slot_label: "slot".into(),
            start_min: start,
            end_min: start.map(|s| s + 60),
            course_code: code.into(),
            course_name: None,
        }
    }

    #[test]
    fn next_classes_wrap_the_week_and_skip_started_and_untimed() {
        let slots = vec![
            slot("Mon", Some(540), "CS301"), // today, already started
            slot("Mon", Some(660), "CS302"), // today, still ahead
            slot("Wed", Some(540), "CS301"),
            slot("Mon", None, "CS303"), // untimed: never ordered in
            slot("Sun", Some(600), "CS304"),
        ];
        let next = next_classes(&slots, "Mon", 600);
        let got: Vec<(&str, u8, u16)> = next
            .iter()
            .map(|c| (c.course_code.as_str(), c.days_ahead, c.start_min))
            .collect();
        assert_eq!(
            got,
            vec![("CS302", 0, 660), ("CS301", 2, 540), ("CS304", 6, 600)]
        );
        assert_eq!(
            next_class(&slots, "Mon", 600).map(|c| c.course_code),
            Some("CS302".into())
        );
        // Same weekday next week when today's only class has passed.
        let only = vec![slot("Mon", Some(540), "CS301")];
        assert_eq!(next_classes(&only, "Mon", 600)[0].days_ahead, 7);
        // Unknown weekday label: empty, never a guessed day.
        assert!(next_classes(&slots, "Funday", 0).is_empty());
        assert!(next_classes(&[], "Mon", 0).is_empty());
    }
}
