//! Marks: each course's assessments with numbers parsed, its weighted total
//! so far, and when the app first saw each mark posted (VTOP dates none).

use std::collections::{HashMap, HashSet};

use vtop_proto::types::{MarksData, MarksRecord, MarksRecordEach};

use crate::records::ClassKind;

/// How an assessment, or a course so far, went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum ScoreBand {
    /// 75% or more.
    Strong,
    /// 60% to 75%.
    Fair,
    /// Under 60%.
    Low,
    Absent,
    NotPosted,
}

impl ScoreBand {
    pub fn of(percent: Option<f64>) -> Self {
        match percent.filter(|p| p.is_finite()) {
            None => Self::NotPosted,
            Some(p) if p >= 75.0 => Self::Strong,
            Some(p) if p >= 60.0 => Self::Fair,
            Some(_) => Self::Low,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct Marks {
    pub semester_id: String,
    /// Unix seconds.
    pub updated_at: i64,
    pub courses: Vec<MarksCourse>,
}

/// One course's marks: theory and lab of an embedded course are two.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct MarksCourse {
    /// `<code>.theory` or `<code>.lab`, as `AttendanceCourse::key`, or `<code>.project` (kind
    /// [`ClassKind::Lab`]).
    pub key: String,
    pub code: String,
    pub name: String,
    pub kind: ClassKind,
    /// True for project components (`EPJ`, `PJT`, `Embedded Project`, `Project`).
    pub is_project: bool,
    /// VTOP's "Embedded Theory", "Lab Only", ...
    pub course_type: String,
    pub faculty: String,
    pub slot: String,
    /// In VTOP's order, numbers first ("Experiment-2" before "Experiment-10").
    pub assessments: Vec<Assessment>,
    /// Weighted marks scored so far, out of [`Self::max_weighted`]; a
    /// re-evaluation counts once, the better of the two.
    pub weighted: f64,
    /// The weightage of what was assessed so far (out of 100).
    pub max_weighted: f64,
    /// `weighted / max_weighted`, 0–100; none before anything is assessed.
    pub percent: Option<f64>,
    pub band: ScoreBand,
    /// The assessment posted last, as far as the app saw: an index into
    /// [`Self::assessments`].
    pub latest: Option<i32>,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct Assessment {
    pub title: String,
    /// None until posted.
    pub scored: Option<f64>,
    pub max: f64,
    /// The share of the course's 100 it counts for; none when VTOP gives 0.
    pub weightage: Option<f64>,
    /// What it adds to the course's total: VTOP's, else worked out.
    pub weighted: Option<f64>,
    /// VTOP's own weighted mark when it sends one; none when omitted.
    pub reported_weighted: Option<f64>,
    /// `scored / max`, 0–100.
    pub percent: Option<f64>,
    pub band: ScoreBand,
    /// VTOP's status ("Present", "Absent", ...).
    pub status: String,
    /// VTOP's remark; none when blank or it only repeats the score.
    pub remark: Option<String>,
    /// Re-marks an earlier assessment of the same title.
    pub reevaluation: bool,
    /// When the app first saw it posted, Unix seconds.
    pub posted_at: Option<i64>,
}

/// Adds the fetch time for each posted assessment not seen before; whether
/// any was new.
pub fn note_posted(data: &MarksData, seen: &mut HashMap<String, i64>) -> bool {
    let mut added = false;
    for course in Marks::new(data.clone(), seen).courses {
        let ids = seen_ids(
            &course.key,
            course.assessments.iter().map(|a| a.title.as_str()),
        );
        for (assessment, id) in course.assessments.into_iter().zip(ids) {
            if assessment.scored.is_some() || assessment.band == ScoreBand::Absent {
                seen.entry(id).or_insert_with(|| {
                    added = true;
                    // Saturate, never wrap: a drift-scale u64 cast to
                    // i64 went negative and read as seen in 1970.
                    i64::try_from(data.update_time).unwrap_or(i64::MAX)
                });
            }
        }
    }
    added
}

/// First-seen ids for one course's assessments, in order. Two ordinary
/// rows may share a title (two "Quiz" components both count), so a
/// repeat title gets its occurrence appended: keyed by title alone,
/// the second Quiz inherited the first's first-seen time, was never
/// noted as new when it posted later, and could steal `latest`.
/// The first occurrence keeps the historical bare id, so existing
/// `marks_seen.json` entries still match.
fn seen_ids<'a>(key: &str, titles: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    titles
        .into_iter()
        .map(|title| {
            let occurrence = counts.entry(title).or_insert(0);
            let id = if *occurrence == 0 {
                format!("{key}/{title}")
            } else {
                // Unit separator: a title cannot practically carry it,
                // so "Quiz<US>#1" never collides with a literal title.
                format!("{key}/{title}\u{1f}#{occurrence}")
            };
            *occurrence += 1;
            id
        })
        .collect()
}

impl Marks {
    pub fn new(data: MarksData, seen: &HashMap<String, i64>) -> Self {
        let mut keys = HashSet::new();
        let courses = data
            .records
            .into_iter()
            .map(|record| {
                let mut course = MarksCourse::new(record, seen);
                // Two rows of one code and kind would share a key; tell repeats
                // apart by slot, then by a counter when the slot repeats too
                // (or is blank), so keys stay unique in the list.
                if !keys.insert(course.key.clone()) {
                    let base = if course.slot.is_empty() {
                        course.key.clone()
                    } else {
                        format!("{}.{}", course.key, course.slot)
                    };
                    let mut candidate = base.clone();
                    let mut n = 2;
                    while !keys.insert(candidate.clone()) {
                        candidate = format!("{base}.{n}");
                        n += 1;
                    }
                    course.key = candidate;
                    // `note_posted` records under the deduped key, so look the
                    // first-seen times up under it too, not the shared one.
                    let ids = seen_ids(
                        &course.key,
                        course.assessments.iter().map(|a| a.title.as_str()),
                    );
                    for (assessment, id) in course.assessments.iter_mut().zip(ids) {
                        assessment.posted_at = seen.get(&id).copied();
                    }
                    // The latest is by first-seen time, which just changed.
                    course.latest = course
                        .assessments
                        .iter()
                        .enumerate()
                        .filter(|(_, a)| a.scored.is_some() || a.band == ScoreBand::Absent)
                        .max_by_key(|(_, a)| a.posted_at.unwrap_or(i64::MIN))
                        .map(|(i, _)| i as i32);
                }
                course
            })
            .collect();
        Self {
            // Trimmed like every other id: a padded semester id
            // never equals the selected one downstream.
            semester_id: data.semester_id.trim().to_string(),
            updated_at: i64::try_from(data.update_time).unwrap_or(i64::MAX),
            courses,
        }
    }
}

impl MarksCourse {
    pub fn new(record: MarksRecord, seen: &HashMap<String, i64>) -> Self {
        let course_kind = vtop_proto::classify_course_type(&record.coursetype);
        // A project ("Embedded Project", "Project") is lab work, keyed apart from its course's lab.
        let is_project = course_kind == vtop_proto::CourseTypeKind::Project;
        let lab = is_project || course_kind == vtop_proto::CourseTypeKind::Lab;
        let code = record.coursecode.trim().to_string();
        let key = crate::records::course_key(&code, &record.coursetype);
        let mut assessments: Vec<Assessment> = record.marks.iter().map(Assessment::from).collect();
        let ids = seen_ids(&key, assessments.iter().map(|a| a.title.as_str()));
        for (assessment, id) in assessments.iter_mut().zip(ids) {
            assessment.posted_at = seen.get(&id).copied();
        }
        let (weighted, max_weighted, unknown) = totals(&assessments);
        // A corrupt scored value (negative: present, but not a mark)
        // poisons the course percent, as in the app's totals: printing
        // a percent over the remaining components would hide it — unless
        // the folded component's other attempt supersedes it (see
        // `totals`), as a known gain supersedes an unknown one. The
        // raw scored value stays on the assessment so the app can
        // label it invalid instead of "not posted". A component whose
        // weighted gain is unknown (see `totals`) poisons it the same
        // way rather than diluting it as a fake zero.
        let percent = (!unknown && max_weighted > 0.0)
            .then_some(weighted / max_weighted * 100.0)
            .filter(|p| p.is_finite());
        // Ties (one fetch saw them all) go to the last in order. An
        // unseen assessment is oldest, not epoch 0: at 0 it tied with
        // (and, listed later, stole `latest` from) one first seen at 0.
        let latest = assessments
            .iter()
            .enumerate()
            .filter(|(_, a)| a.scored.is_some() || a.band == ScoreBand::Absent)
            .max_by_key(|(_, a)| a.posted_at.unwrap_or(i64::MIN))
            .map(|(i, _)| i as i32);
        Self {
            key,
            name: record.coursetitle.trim().to_string(),
            code,
            kind: if lab {
                ClassKind::Lab
            } else {
                ClassKind::Theory
            },
            is_project,
            course_type: record.coursetype.trim().to_string(),
            faculty: title_case(&record.faculity),
            slot: record.slot.trim().to_string(),
            weighted: round2(weighted),
            max_weighted: round2(max_weighted),
            percent,
            band: ScoreBand::of(percent),
            latest,
            assessments,
        }
    }
}

impl From<&MarksRecordEach> for Assessment {
    fn from(mark: &MarksRecordEach) -> Self {
        let absent = mark.status.trim().eq_ignore_ascii_case("absent");
        let scored = number(&mark.scoredmark);
        // A negative or zero Max is the omitted encoding, never a real
        // maximum the app should print as a denominator.
        let max = number(&mark.maxmarks).filter(|m| *m > 0.0).unwrap_or(0.0);
        let weightage = number(&mark.weightage).filter(|w| *w > 0.0);
        // Absent is its own result: a stray scored value riding along
        // is not a percent, and a negative scored value is corrupt,
        // not a negative percent. Both stay raw in `scored` below.
        let percent = scored
            .filter(|s| !absent && *s >= 0.0 && max > 0.0)
            .map(|s| s / max * 100.0)
            .filter(|p| p.is_finite());
        // Absent gains nothing (below), so a stray weighted mark printed
        // beside it is not a reported gain either: consumers that fall
        // back to `reported_weighted` (the assistant with insights off)
        // would otherwise credit an absent assessment.
        let reported_weighted = number(&mark.weightagemark)
            .filter(|w| *w >= 0.0)
            .filter(|_| !absent && scored.is_some_and(|s| s >= 0.0));
        // Absent gains nothing, whatever VTOP printed beside it; its
        // weightage still counts against the course in `totals`.
        let weighted = if absent {
            None
        } else {
            reported_weighted
                .or_else(|| Some(percent? / 100.0 * weightage?))
                .filter(|w| w.is_finite())
        };
        let remark = mark.remark.trim();
        Self {
            title: mark.markstitle.trim().to_string(),
            weighted: weighted.map(round2),
            reported_weighted: reported_weighted.map(round2),
            percent,
            band: if absent {
                ScoreBand::Absent
            } else if percent.is_none() && scored.is_some_and(|s| s >= 0.0) && max > 0.0 {
                // Posted, but scored/max overflowed Double range and the
                // finite filter dropped the percent: the strongest
                // possible score, not "not posted" (the app's bandOf
                // already reads an overflowing percent this way).
                ScoreBand::Strong
            } else {
                ScoreBand::of(percent)
            },
            status: mark.status.trim().to_string(),
            remark: (!remark.is_empty() && !number(remark).is_some_and(|r| Some(r) == scored))
                .then(|| remark.to_string()),
            reevaluation: is_reevaluation(&mark.markstitle),
            posted_at: None,
            scored,
            max,
            weightage,
        }
    }
}

/// Weighted scored and assessed so far. A re-evaluation counts as the
/// assessment it re-marks, and only the better attempt is kept — as a
/// (gained, weightage) pair, never the max of each taken separately,
/// which could print a ratio neither attempt scored. Two ordinary
/// rows that merely share a title both count (as the ERP marks totals
/// in the app do); only a re-evaluation folds, into the first
/// ordinary row of its base title, wherever it is listed.
///
/// Returns weighted gained, weightage assessed, and whether the
/// course percent must be withheld: a folded component's gain is
/// unknown (scored with a weightage, but no reported weighted mark
/// and no percent to derive one from — Max omitted, or scored/max
/// overflowing), or a corrupt (negative) scored value was not
/// superseded by its folded component's other attempt. Such a
/// component is left out of both sums and reported so the course
/// percent is withheld, instead of counting its weightage against a
/// fake gained of 0 and diluting the percent.
fn totals(assessments: &[Assessment]) -> (f64, f64, bool) {
    // (group, gained, weightage, reevaluation); group is the base
    // row's index for a folded re-evaluation, else the row's own.
    // Gained is none while unknown (absent is a known 0).
    let mut best: Vec<(usize, Option<f64>, f64, bool)> = Vec::new();
    // Groups carrying a corrupt scored value, checked against the
    // folded winners below.
    let mut corrupt_groups: Vec<usize> = Vec::new();
    for (index, assessment) in assessments.iter().enumerate() {
        let base = normalized(&strip_reevaluation(&assessment.title));
        let group = if assessment.reevaluation && !base.is_empty() {
            assessments
                .iter()
                .position(|other| !other.reevaluation && normalized(&other.title) == base)
                .unwrap_or(index)
        } else {
            index
        };
        // A corrupt (negative) scored value is not assessed: its
        // weightage must not dilute the denominator as a fake zero.
        // It poisons the course percent instead, unless the folded
        // component's other attempt supersedes it (a posted or absent
        // re-evaluation over a corrupt base, a posted base over a
        // corrupt re-evaluation) — the app's fold keeps that attempt
        // and prints the percent, so this must agree.
        if assessment.band != ScoreBand::Absent && assessment.scored.is_some_and(|s| s < 0.0) {
            corrupt_groups.push(group);
            continue;
        }
        let assessed =
            assessment.band == ScoreBand::Absent || assessment.scored.is_some_and(|s| s >= 0.0);
        let (Some(weightage), true) = (assessment.weightage.filter(|w| w.is_finite()), assessed)
        else {
            continue;
        };
        let gained = if assessment.band == ScoreBand::Absent {
            Some(0.0)
        } else {
            assessment
                .weighted
                .filter(|w| w.is_finite())
                .map(|w| w.max(0.0))
        };
        let candidate = (group, gained, weightage.max(0.0), assessment.reevaluation);
        match best.iter_mut().find(|entry| entry.0 == group) {
            // A known gain beats an unknown one (a re-evaluation with
            // a derivable gain supersedes a base without one, and
            // vice versa); two known gains compare as attempts.
            Some(entry) => {
                let replace = match (candidate.1, entry.1) {
                    (Some(_), None) => true,
                    (None, Some(_)) => false,
                    (None, None) => !candidate.3 && entry.3,
                    (Some(g), Some(e)) => better_attempt(
                        (group, g, candidate.2, candidate.3),
                        (group, e, entry.2, entry.3),
                    ),
                };
                if replace {
                    *entry = candidate;
                }
            }
            None => best.push(candidate),
        }
    }
    let unknown = best.iter().any(|entry| entry.1.is_none())
        || corrupt_groups.iter().any(|group| {
            !best
                .iter()
                .any(|entry| entry.0 == *group && entry.1.is_some())
        });
    let mut known: Vec<(f64, f64)> = best
        .into_iter()
        .filter_map(|(_, gained, weightage, _)| gained.map(|g| (g, weightage)))
        .collect();
    // Sum in a listing-independent order: float addition is not
    // associative, so the same rows permuted must not move the total
    // by a last bit (the old title-keyed map summed sorted).
    known.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    // Saturate, never overflow to infinity (as in
    // `grades_plan::weighted_total`): an infinite sum round2s to a
    // printed weighted total of 0 and the percent to NaN, hiding
    // two drift-scale components entirely.
    let (gained, possible) = known
        .iter()
        .fold((0.0, 0.0), |(gained, possible), &(g, p)| {
            ((gained + g).min(f64::MAX), (possible + p).min(f64::MAX))
        });
    (gained, possible, unknown)
}

/// Whether attempt `a` beats `b`: the higher share of its weightage,
/// then the higher gained; on a tie the base row beats its
/// re-evaluation, so listing order cannot change the total. A zero
/// weightage has no share and loses to any real one.
pub(crate) fn better_attempt(a: (usize, f64, f64, bool), b: (usize, f64, f64, bool)) -> bool {
    let share = |(_, gained, possible, _): (usize, f64, f64, bool)| {
        (possible > 0.0).then_some((gained, possible))
    };
    match (share(a), share(b)) {
        (Some((ag, ap)), Some((bg, bp))) => match cmp_share(ag, ap, bg, bp) {
            std::cmp::Ordering::Greater => true,
            std::cmp::Ordering::Less => false,
            std::cmp::Ordering::Equal if a.1 != b.1 => a.1 > b.1,
            std::cmp::Ordering::Equal => !a.3 && b.3,
        },
        (Some(_), None) => true,
        (None, Some(_)) => false,
        _ if a.1 != b.1 => a.1 > b.1,
        _ => !a.3 && b.3,
    }
}

/// `ag/ap` against `bg/bp`, exactly. Cross-multiplying in f64
/// overflowed both products to infinity at drift scale (1.5e308 of
/// 1.7e308 then beat 1e308 of 1e308 on gained alone, though its
/// share is lower), so the products are compared as integer
/// mantissas (53 bits each, 106 in u128) with their exponents.
fn cmp_share(ag: f64, ap: f64, bg: f64, bp: f64) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    // Callers pass gained >= 0 and possible > 0, all finite.
    match (ag <= 0.0, bg <= 0.0) {
        (true, true) => return Ordering::Equal,
        (true, false) => return Ordering::Less,
        (false, true) => return Ordering::Greater,
        (false, false) => {}
    }
    // (mantissa, exponent) with value = mantissa * 2^exponent.
    let parts = |value: f64| -> (u128, i32) {
        let bits = value.to_bits();
        let exponent = ((bits >> 52) & 0x7ff) as i32;
        let fraction = u128::from(bits & ((1u64 << 52) - 1));
        if exponent == 0 {
            (fraction, -1074)
        } else {
            (fraction | (1u128 << 52), exponent - 1023 - 52)
        }
    };
    let product = |x: f64, y: f64| {
        let ((xm, xe), (ym, ye)) = (parts(x), parts(y));
        (xm * ym, xe + ye)
    };
    let (lm, le) = product(ag, bp);
    let (rm, re) = product(bg, ap);
    // Magnitude first: exponent + bit length. On a tie, mantissas
    // normalised to the top of u128 compare exactly.
    let magnitude =
        |(mantissa, exponent): (u128, i32)| exponent + (128 - mantissa.leading_zeros() as i32);
    match magnitude((lm, le)).cmp(&magnitude((rm, re))) {
        Ordering::Equal => {
            let normalise = |mantissa: u128| mantissa << mantissa.leading_zeros();
            normalise(lm).cmp(&normalise(rm))
        }
        order => order,
    }
}

/// Where "re-evaluation", "re evaluation" or "reevaluation" stands as a
/// word in `lower` (lowercase).
fn reevaluation_at(lower: &str) -> Option<(usize, usize)> {
    let boundary = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
    lower.match_indices("re").find_map(|(start, _)| {
        let rest = lower.get(start + 2..)?.trim_start_matches([' ', '-']);
        let after = rest.strip_prefix("evaluation")?;
        let end = lower.len() - after.len();
        (boundary(lower.get(..start)?.chars().next_back()) && boundary(after.chars().next()))
            .then_some((start, end))
    })
}

pub fn is_reevaluation(title: &str) -> bool {
    reevaluation_at(&title.to_lowercase()).is_some()
}

/// `title` lowercase, without its "re-evaluation" phrases. Every
/// occurrence goes, as the app's `baseKey` strips them: stripping
/// only the first left "Re-evaluation CAT1 re-evaluation" keyed
/// "cat1 re evaluation", so it folded in the app's totals but
/// counted twice here.
pub fn strip_reevaluation(title: &str) -> String {
    let mut lower = title.to_lowercase();
    while let Some((start, end)) = reevaluation_at(&lower) {
        match (lower.get(..start), lower.get(end..)) {
            (Some(head), Some(tail)) => lower = format!("{head}{tail}"),
            _ => break,
        }
    }
    lower
}

/// Lowercase, with every run of non-alphanumerics folded to one space:
/// "CAT-1", "CAT 1" and the "CAT-1 ()" a stripped
/// "CAT-1 (Re-evaluation)" leaves behind are one key. Whitespace-only
/// folding left the punctuation in, so a parenthesised or colon'd
/// re-evaluation never matched its base and the weighted totals
/// counted the component twice (the app's `baseKey` already folds
/// this way; the two must agree on which rows are one component).
pub fn normalized(title: &str) -> String {
    let mut out = String::new();
    for c in title.to_lowercase().chars() {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out.trim_end().to_string()
}

/// VTOP's cell as a number: "10.65", "15 %"; none when empty or not one.
fn number(raw: &str) -> Option<f64> {
    raw.replace('%', "")
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
}

fn round2(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    let scaled = value * 100.0;
    if !scaled.is_finite() {
        return value;
    }
    scaled.round() / 100.0
}

/// "SHAIK WASIM AKRAM" → "Shaik Wasim Akram"; mixed case is kept (as
/// `records::person_name`, whose names carry a school suffix).
fn title_case(raw: &str) -> String {
    let name = raw.trim();
    if name != name.to_uppercase() {
        return name.to_string();
    }
    name.split_whitespace()
        .map(|word| match word.chars().next() {
            Some(first) if word.chars().count() > 1 && !word.contains('.') => {
                format!(
                    "{first}{}",
                    word.get(first.len_utf8()..)
                        .unwrap_or_default()
                        .to_lowercase()
                )
            }
            _ => word.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests;

// Inline, not in marks/tests.rs: that file is outside this round's
// shard, these cover this round's fixes in this file.
#[cfg(test)]
mod round2_tests {
    use super::*;

    fn assessment(title: &str, weighted: f64, weightage: f64) -> Assessment {
        Assessment {
            title: title.into(),
            scored: Some(1.0),
            max: 1.0,
            weightage: Some(weightage),
            weighted: Some(weighted),
            reported_weighted: Some(weighted),
            percent: Some(100.0),
            band: ScoreBand::Strong,
            status: String::new(),
            remark: None,
            reevaluation: false,
            posted_at: None,
        }
    }

    #[test]
    fn semester_id_is_trimmed() {
        let marks = Marks::new(
            MarksData {
                records: Vec::new(),
                semester_id: " AP1 ".into(),
                update_time: 0,
            },
            &HashMap::new(),
        );
        assert_eq!(marks.semester_id, "AP1");
    }

    #[test]
    fn drift_scale_attempts_and_totals_do_not_overflow() {
        // 1.5e308/1.7e308 (~88%) must not beat 1e308/1e308 (100%):
        // f64 cross-products both overflowed to infinity and the
        // higher gained won.
        assert!(!better_attempt(
            (0, 1.5e308, 1.7e308, true),
            (0, 1e308, 1e308, false)
        ));
        assert!(better_attempt(
            (0, 1e308, 1e308, true),
            (0, 1.5e308, 1.7e308, false)
        ));
        // Equal shares at different scales still tie to the base.
        assert!(better_attempt(
            (0, 1e308, 2e307, false),
            (0, 5e307, 1e307, true)
        ));
        assert!(!better_attempt(
            (0, 5e307, 1e307, true),
            (0, 1e308, 2e307, false)
        ));
        // Two drift-scale components saturate, never sum to an
        // infinity that prints as a weighted total of 0.
        let (gained, possible, unknown) = totals(&[
            assessment("A", 1.5e308, 1.5e308),
            assessment("B", 1.5e308, 1.5e308),
        ]);
        assert_eq!((gained, possible, unknown), (f64::MAX, f64::MAX, false));
    }
}
