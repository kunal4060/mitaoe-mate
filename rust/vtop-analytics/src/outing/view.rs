//! The screen's records from VTOP's outing pages: each request dated, labelled and sorted,
//! and the rules panel's facts.

use std::collections::HashMap;

use vtop_proto::outing;
use vtop_proto::types::{
    GeneralOutingData, GeneralOutingRecord, OutingStudent, WeekendOutingData, WeekendOutingRecord,
};

use super::OPEN_PICKER_DAYS;
use super::form::{weekend_dates, window};
use super::time::{
    clock, day_of, format_day, list_days, minute_of, moment, short_clock, short_date, slot_label,
    time_slot,
};
use super::{
    GeneralOuting, GeneralOutingRules, OutingChoice, OutingFact, OutingKind, OutingRequest,
    OutingStanding, OutingWhen, WeekendOuting, WeekendOutingRules,
};
use crate::records;

impl GeneralOutingRules {
    /// `data`'s rules read as `kind` (General or Vacation).
    pub fn new(kind: OutingKind, data: &GeneralOutingData) -> Self {
        Self {
            kind,
            out_hours: data.out_hours.clone(),
            in_hours: data.in_hours.clone(),
            place_max_length: data.place_max_length,
            purpose_max_length: data.purpose_max_length,
            max_days_ahead: data.max_days_ahead,
            max_days_away: data.max_days_away,
        }
    }
}

impl From<&WeekendOutingData> for WeekendOutingRules {
    fn from(data: &WeekendOutingData) -> Self {
        Self {
            purpose_max_length: data.purpose_max_length,
            max_days_ahead: data.max_days_ahead,
            weekdays: data.weekdays.clone(),
        }
    }
}

impl GeneralOuting {
    /// The general outing (`kind` General) or vacation (Vacation) page.
    pub fn new(kind: OutingKind, data: GeneralOutingData, now: (i32, i32)) -> Self {
        let rules = GeneralOutingRules::new(kind, &data);
        let shared = rules.shared();
        let today = now.0;
        let out = window(&rules.out_hours);
        let back = window(&rules.in_hours);
        let mut facts = vec![fact(
            "Apply",
            if shared.notice_minutes() > 0 && rules.max_days_ahead == 0 {
                "24 h notice".to_string()
            } else if shared.notice_minutes() > 0 {
                format!(
                    "24 h – {} {} ahead",
                    rules.max_days_ahead,
                    if rules.max_days_ahead == 1 {
                        "day"
                    } else {
                        "days"
                    }
                )
            } else {
                "From today, no notice".to_string()
            },
        )];
        if rules.max_days_away > 0 {
            facts.push(fact(
                "Stay",
                format!(
                    "Up to {} {}",
                    rules.max_days_away,
                    if rules.max_days_away == 1 {
                        "day"
                    } else {
                        "days"
                    }
                ),
            ));
        }
        if let Some((earliest, latest)) = out {
            facts.push(fact(
                "Leave",
                format!("{} – {}", short_clock(earliest), short_clock(latest)),
            ));
        }
        if let Some((_, latest)) = back {
            facts.push(fact("Back by", short_clock(latest)));
        }
        let mut requests: Vec<(i64, OutingRequest)> = data
            .records
            .iter()
            .map(|record| general_request(kind, record, now))
            .collect();
        requests.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
        unique_keys(&mut requests);
        Self {
            updated_at: i64::try_from(data.update_time).unwrap_or(0),
            open: data.student.is_some(),
            notice: data.notice.trim().to_string(),
            hostel: data.student.as_ref().and_then(hostel),
            facts,
            out_window: out.map(|(a, b)| format!("{} – {}", clock(a), clock(b))),
            in_window: back.map(|(a, b)| format!("{} – {}", clock(a), clock(b))),
            first_day: today,
            last_day: shared
                .last_leaving_day(i64::from(today))
                .map_or(today.saturating_add(OPEN_PICKER_DAYS), |day| {
                    day.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
                }),
            rules,
            requests: requests.into_iter().map(|(_, r)| r).collect(),
        }
    }
}

impl WeekendOuting {
    pub fn new(data: WeekendOutingData, now: (i32, i32)) -> Self {
        let rules = WeekendOutingRules::from(&data);
        let today = now.0;
        let dates = weekend_dates(&rules, today);
        let taking = data.student.is_some();
        let mut requests: Vec<(i64, OutingRequest)> = data
            .records
            .iter()
            .map(|record| weekend_request(record, now))
            .collect();
        requests.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
        unique_keys(&mut requests);
        let days = outing::weekend_days(&rules.weekdays, i64::from(today));
        Self {
            updated_at: i64::try_from(data.update_time).unwrap_or(0),
            open: taking && !dates.is_empty(),
            notice: if !taking {
                data.notice.trim().to_string()
            } else if dates.is_empty() {
                "No weekend outing days are open this week.".to_string()
            } else {
                String::new()
            },
            hostel: data.student.as_ref().and_then(hostel),
            parent_contact: data
                .student
                .as_ref()
                .map(|s| s.parent_contact_number.trim().to_string())
                .filter(|n| {
                    !matches!(
                        n.to_uppercase().as_str(),
                        "" | "-" | "NA" | "N/A" | "NULL" | "NONE" | "NIL" | "0"
                    )
                }),
            facts: vec![
                fact("Outing days", list_days(&days, "&", true)),
                fact(
                    "Next",
                    dates
                        .first()
                        .map_or("—".to_string(), |d| format_day(*d, "EEE d MMM")),
                ),
                fact("Time slots", data.time_slots.len().to_string()),
                fact("Places", data.places.len().to_string()),
            ],
            days_label: list_days(&days, "and", false),
            dates,
            places: data
                .places
                .iter()
                .map(|o| OutingChoice {
                    value: o.value.clone(),
                    label: o.label.clone(),
                })
                .collect(),
            slots: data
                .time_slots
                .iter()
                .map(|o| OutingChoice {
                    value: o.value.clone(),
                    label: slot_label(&o.value),
                })
                .collect(),
            rules,
            requests: requests.into_iter().map(|(_, r)| r).collect(),
        }
    }
}

fn fact(label: &str, value: String) -> OutingFact {
    OutingFact {
        label: label.to_string(),
        value,
    }
}

fn hostel(student: &OutingStudent) -> Option<String> {
    // Blank fields are no hostel line, not " · Room ".
    let block = student.hostel_block.trim();
    let room = student.room_number.trim();
    let parts: Vec<String> = [
        (!block.is_empty()).then(|| block.to_string()),
        (!room.is_empty()).then(|| format!("Room {room}")),
    ]
    .into_iter()
    .flatten()
    .collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// A request's key from what it asks for, never its row: VTOP may list the rows in another
/// order on the next fetch, and a key that moved to another request swapped cards on screen.
/// The status stays out, so a request keeps its key once approved.
fn content_key(kind: &str, parts: &[&str]) -> String {
    // Escape the separator: place "a|b" + purpose "c" and place "a" +
    // purpose "b|c" are different requests and must not share a key
    // (the dedup suffix then depended on row order).
    let parts: Vec<String> = parts
        .iter()
        .map(|part| part.trim().replace('\\', "\\\\").replace('|', "\\|"))
        .collect();
    format!("{kind}.{}", parts.join("|"))
}

/// Tells repeats of one request apart (`.2`, `.3`, ...), so keys stay unique in the list.
fn unique_keys(requests: &mut [(i64, OutingRequest)]) {
    // A suffixed key can itself collide with a later request's own key
    // ("a", "a", "a.2"), so keep counting until the candidate is unused.
    let mut seen: HashMap<String, u32> = HashMap::new();
    let mut used: std::collections::HashSet<String> = std::collections::HashSet::new();
    for (_, request) in requests {
        if used.insert(request.key.clone()) {
            continue;
        }
        let base = request.key.clone();
        let count = seen.entry(base.clone()).or_insert(1);
        loop {
            *count += 1;
            let candidate = format!("{base}.{count}");
            if used.insert(candidate.clone()) {
                request.key = candidate;
                break;
            }
        }
    }
}

fn non_empty(raw: &str) -> Option<String> {
    let raw = raw.trim();
    // A placeholder is no pass and no cancel id: "-" offered a cancel
    // action carrying the id "-".
    (!matches!(
        raw.to_uppercase().as_str(),
        "" | "-" | "NA" | "N/A" | "NULL" | "NONE" | "NIL"
    ))
    .then(|| raw.to_string())
}

/// The request and its start (minutes since 1970 in India; 0 when undated)
/// to sort by, for a general or vacation (`kind`) record.
pub fn general_request(
    kind: OutingKind,
    record: &GeneralOutingRecord,
    now: (i32, i32),
) -> (i64, OutingRequest) {
    let start = moment(&record.from_date, &record.from_time);
    let end = moment(&record.to_date, &record.to_time);
    let has_back_time = records::minutes(&record.to_time).is_some();
    let standing = standing(&record.status);
    let when = match (start, end) {
        (Some(start), Some(end)) => {
            let time = |when: i64, raw: &str| {
                if records::minutes(raw).is_some() {
                    format!(", {}", clock(minute_of(when)))
                } else {
                    String::new()
                }
            };
            let away = away_label(
                start,
                end,
                records::minutes(&record.from_time).is_some(),
                has_back_time,
            )
            .map(|text| OutingWhen {
                label: Some("Away".into()),
                text,
            });
            if day_of(start) == day_of(end) {
                let back = if has_back_time {
                    format!(" – {}", clock(minute_of(end)))
                } else {
                    String::new()
                };
                std::iter::once(OutingWhen {
                    label: None,
                    text: format!(
                        "{}{}{back}",
                        short_date(day_of(start), now.0),
                        time(start, &record.from_time)
                    ),
                })
                .chain(away)
                .collect()
            } else {
                [
                    OutingWhen {
                        label: Some("Out".into()),
                        text: format!(
                            "{}{}",
                            short_date(day_of(start), now.0),
                            time(start, &record.from_time)
                        ),
                    },
                    OutingWhen {
                        label: Some("Back".into()),
                        text: format!(
                            "{}{}",
                            short_date(day_of(end), now.0),
                            time(end, &record.to_time)
                        ),
                    },
                ]
                .into_iter()
                .chain(away)
                .collect()
            }
        }
        // Blank sides are no line at all, not an empty "Out"/"Back" row.
        _ => [
            ("Out", &record.from_date, &record.from_time),
            ("Back", &record.to_date, &record.to_time),
        ]
        .into_iter()
        .filter_map(|(label, date, time)| {
            let text = [date.trim(), time.trim()]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            (!text.is_empty()).then_some(OutingWhen {
                label: Some(label.into()),
                text,
            })
        })
        .collect(),
    };
    let highlight = match (start, end) {
        (Some(start), Some(end)) if standing != OutingStanding::Rejected => {
            // Without a return time the trip lasts the day.
            let end = if has_back_time {
                end
            } else {
                end + 23 * 60 + 59
            };
            upcoming(start, end, now)
        }
        _ => None,
    };
    let request = OutingRequest {
        key: content_key(
            match kind {
                OutingKind::Vacation => "vacation",
                OutingKind::General | OutingKind::Weekend => "general",
            },
            &[
                &record.from_date,
                &record.from_time,
                &record.to_date,
                &record.to_time,
                &record.place,
                &record.purpose,
            ],
        ),
        kind,
        place: record.place.trim().to_string(),
        purpose: record.purpose.trim().to_string(),
        status: record.status.trim().to_string(),
        status_label: status_label(standing, &record.status),
        standing,
        when,
        highlight,
        pass_id: non_empty(&record.pass_id),
        cancel_id: non_empty(&record.cancel_id),
    };
    (start.unwrap_or(0), request)
}

fn weekend_request(record: &WeekendOutingRecord, now: (i32, i32)) -> (i64, OutingRequest) {
    let day = records::epoch_day(&record.date);
    let standing = standing(&record.status);
    let date = day.map_or_else(|| record.date.trim().to_string(), |d| short_date(d, now.0));
    let highlight = match (day, time_slot(&record.time_slot)) {
        (Some(day), Some((start, end))) if standing != OutingStanding::Rejected => {
            let base = i64::from(day) * 1440;
            // A slot across midnight (9 PM – 1 AM) ends the next day;
            // same-day end read as already over before it started.
            let end = if end < start { end + 1440 } else { end };
            upcoming(base + i64::from(start), base + i64::from(end), now)
        }
        _ => None,
    };
    // No dangling separator (or blank line) when VTOP left the date
    // or the slot empty.
    let when_text = [date, slot_label(&record.time_slot)]
        .into_iter()
        .filter(|part| !part.trim().is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    let request = OutingRequest {
        key: content_key(
            "weekend",
            &[
                &record.date,
                &record.time_slot,
                &record.place,
                &record.purpose,
            ],
        ),
        kind: OutingKind::Weekend,
        place: record.place.trim().to_string(),
        purpose: record.purpose.trim().to_string(),
        status: record.status.trim().to_string(),
        status_label: status_label(standing, &record.status),
        standing,
        when: (!when_text.is_empty())
            .then_some(OutingWhen {
                label: None,
                text: when_text,
            })
            .into_iter()
            .collect(),
        highlight,
        pass_id: non_empty(&record.pass_id),
        cancel_id: non_empty(&record.cancel_id),
    };
    (day.map_or(0, |d| i64::from(d) * 1440), request)
}

pub fn standing(status: &str) -> OutingStanding {
    let t = status.to_lowercase().replace('-', " ");
    // A negated terminal word is not terminal ("Not Cancelled", and a
    // cancellation that was itself rejected leaves the trip standing):
    // strip those phrases before the terminal check below, which
    // otherwise read them as the rejection they deny.
    let mut cleaned = t.clone();
    for phrase in [
        "not cancelled",
        "not canceled",
        "not rejected",
        "not denied",
        "not withdrawn",
        "never cancelled",
        "never rejected",
        "cancellation rejected",
        "cancellation denied",
        "cancellation request rejected",
        "withdrawal rejected",
    ] {
        cleaned = cleaned.replace(phrase, " ");
    }
    // "Not Approved" / "Not Accepted" contain the approved words negated,
    // as do "Unapproved", "Disapproved" and "Not yet approved": none of
    // them is an approval (a wrapped leave counted one as approved).
    let negated = [
        "not approved",
        "not accepted",
        "not approve",
        "not accept",
        "not yet approved",
        "not yet accepted",
        "unapproved",
        "unaccepted",
        "disapproved",
        "non-approved",
        "non approved",
        "non-accepted",
        "non accepted",
    ]
    .iter()
    .any(|phrase| t.contains(phrase));
    // A terminal negative wins over an earlier approval in the same
    // status ("Approved, then Cancelled" is not an approval, and a
    // denied/withdrawn trip must not keep its upcoming highlight).
    if cleaned.contains("reject")
        || cleaned.contains("declin")
        || cleaned.contains("cancel")
        || cleaned.contains("denied")
        || cleaned.contains("withdrawn")
    {
        OutingStanding::Rejected
    } else if !negated && (t.contains("accepted") || t.contains("approved")) {
        OutingStanding::Approved
    } else if t.contains("waiting") || t.contains("pending") {
        OutingStanding::Pending
    } else {
        OutingStanding::Other
    }
}

fn status_label(standing: OutingStanding, raw: &str) -> String {
    match standing {
        OutingStanding::Approved => "APPROVED".into(),
        OutingStanding::Pending => "PENDING".into(),
        OutingStanding::Rejected => "REJECTED".into(),
        OutingStanding::Other => raw.trim().to_uppercase(),
    }
}

/// "OUT NOW", "TODAY", "TOMORROW" or "IN 3 DAYS" for a trip from `start`
/// to `end` (minutes since 1970) that is not over.
pub fn upcoming(start: i64, end: i64, (today, minute): (i32, i32)) -> Option<String> {
    let now = i64::from(today) * 1440 + i64::from(minute);
    if end < now {
        return None;
    }
    if start <= now {
        return Some("OUT NOW".into());
    }
    Some(match day_of(start) - today {
        0 => "TODAY".into(),
        1 => "TOMORROW".into(),
        days => format!("IN {days} DAYS"),
    })
}

/// "4 days" for a trip across days, "8 h 30 min" for one inside a day;
/// none for a same-day trip without a return time.
fn away_label(start: i64, end: i64, has_out_time: bool, has_back_time: bool) -> Option<String> {
    // Across midnight but under a day (out 11 PM, back 1 AM) is hours
    // away, not "1 day".
    if has_out_time && has_back_time && end > start && end - start < 1440 {
        let span = end - start;
        let parts: Vec<String> = [
            (span / 60 > 0).then(|| format!("{} h", span / 60)),
            (span % 60 > 0).then(|| format!("{} min", span % 60)),
        ]
        .into_iter()
        .flatten()
        .collect();
        return Some(parts.join(" "));
    }
    let days = day_of(end) - day_of(start);
    if days > 0 {
        return Some(if days == 1 {
            "1 day".into()
        } else {
            format!("{days} days")
        });
    }
    // Same day with an unknown leaving time: `start` is the midnight
    // placeholder, so a span from it ("18 h" for back at 6 PM) is
    // invented, not the trip's length.
    if !has_out_time || !has_back_time || end <= start {
        return None;
    }
    let span = end - start;
    let parts: Vec<String> = [
        (span / 60 > 0).then(|| format!("{} h", span / 60)),
        (span % 60 > 0).then(|| format!("{} min", span % 60)),
    ]
    .into_iter()
    .flatten()
    .collect();
    Some(parts.join(" "))
}
