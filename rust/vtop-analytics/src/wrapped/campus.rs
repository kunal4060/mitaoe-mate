//! Wrapped's campus slides: outings, time on campus, hostel and moves, from biometric.

use super::*;

/// A return counts as late after this minute.
pub(super) const EVENING: i32 = 17 * 60;
/// The biometric slides need this many class days with their punches.
pub(super) const BIOMETRIC_MIN_DAYS: i32 = 5;
/// The hostel bar's half hours, from this minute.
pub(super) const HALF_HOURS: usize = 36;
pub(super) const DAY_START: i32 = 6 * 60;

/// Approved requests starting from `first` to `end`, the outing window up to yesterday. A
/// leave's length counts only days before `today` and inside the window. A leave is one
/// trip: its longest run of days without a punch (`on_campus`: the complete cached
/// biometric days with one), since students apply for more days than they take; without
/// biometric it is the whole leave.
pub(super) fn outings(
    general: Option<&GeneralOutingData>,
    weekend: Option<&WeekendOutingData>,
    first: i32,
    end: i32,
    today: i32,
    on_campus: &HashSet<i32>,
) -> Option<WrappedOutings> {
    let window = first..=end;
    let approved = |status: &str| outing::view::standing(status) == OutingStanding::Approved;
    // One pass id is one request, however often the page lists it:
    // a duplicated row is not a second trip (or a second vote for
    // the top place). A blank id identifies nothing.
    let mut seen_passes: HashSet<&str> = HashSet::new();
    let leaves: Vec<(Option<(i32, i32)>, &str)> = general
        .iter()
        .flat_map(|data| &data.records)
        .filter(|record| approved(&record.status))
        .filter(|record| {
            record.pass_id.trim().is_empty() || seen_passes.insert(record.pass_id.trim())
        })
        .filter_map(|record| {
            let from = records::epoch_day(&record.from_date).filter(|day| window.contains(day))?;
            // Clip to the window before picking the trip, not after: a
            // leave running past the semester's end, split by a punch
            // near the end, otherwise picks the post-window run (no
            // punches are cached there) and reports only its clipped
            // tail as the days away.
            let to = records::epoch_day(&record.to_date)
                .filter(|&to| to >= from)
                .unwrap_or(from)
                .min(today.saturating_sub(1))
                .min(end)
                .max(from);
            Some((trip(from, to, on_campus), record.place.trim()))
        })
        .collect();
    let mut seen_passes: HashSet<&str> = HashSet::new();
    let weekends: Vec<(i32, &str)> = weekend
        .iter()
        .flat_map(|data| &data.records)
        .filter(|record| approved(&record.status))
        .filter(|record| {
            record.pass_id.trim().is_empty() || seen_passes.insert(record.pass_id.trim())
        })
        .filter_map(|record| {
            let day = records::epoch_day(&record.date).filter(|day| window.contains(day))?;
            Some((day, record.place.trim()))
        })
        .collect();
    if leaves.is_empty() && weekends.is_empty() {
        return None;
    }
    let trips = || leaves.iter().filter_map(|leave| leave.0);
    // Interval union, not one entry per day: a drifted calendar window
    // spanning centuries must not materialise or walk every day of it
    // (the mosaic already skips such a window).
    let merge = |mut away: Vec<(i64, i64)>| -> Vec<(i64, i64)> {
        away.sort_unstable();
        let mut merged: Vec<(i64, i64)> = Vec::new();
        for (from, to) in away {
            match merged.last_mut() {
                Some((_, last)) if from <= *last + 1 => *last = (*last).max(to),
                _ => merged.push((from, to)),
            }
        }
        merged
    };
    let merged = merge(
        trips()
            .map(|(from, to)| (i64::from(from), i64::from(to)))
            .collect(),
    );
    let days_away: i64 = merged.iter().map(|(from, to)| to - from + 1).sum();
    // The longest stay is broken by a weekend outing day too, not
    // only by a leave: "straight days on campus" must not run
    // through a day the student went out. (Days away stays the
    // leaves' count, as before.)
    let stay_merged = merge(
        merged
            .iter()
            .copied()
            .chain(
                weekends
                    .iter()
                    .map(|&(day, _)| (i64::from(day), i64::from(day))),
            )
            .collect(),
    );
    let mut longest_stay: i64 = 0;
    let mut stay_from = i64::from(first);
    for (from, to) in &stay_merged {
        longest_stay = longest_stay.max(from - stay_from);
        stay_from = stay_from.max(to + 1);
    }
    longest_stay = longest_stay.max(i64::from(end) + 1 - stay_from);
    let places = leaves
        .iter()
        .map(|leave| leave.1)
        .chain(weekends.iter().map(|&(_, place)| place))
        .filter(|place| !place.is_empty())
        .map(|place| (place.to_string(), 1));
    Some(WrappedOutings {
        leaves: leaves.len() as i32,
        weekends: weekends.len() as i32,
        top_place: most(places).map(|(place, _)| place),
        longest_leave_days: trips()
            .map(|(from, to)| i64::from(to) - i64::from(from) + 1)
            .max()
            .map(|days| i32::try_from(days).unwrap_or(i32::MAX)),
        days_away: i32::try_from(days_away).unwrap_or(i32::MAX),
        longest_stay_days: i32::try_from(longest_stay.max(0)).unwrap_or(i32::MAX),
    })
}

/// The longest run of days from `from` to `to` not in `on_campus` (the earliest of
/// equals); none when every day is. Only the punch days inside the leave break a run,
/// so this walks those, not every day of a possibly drifted leave.
pub(super) fn trip(from: i32, to: i32, on_campus: &HashSet<i32>) -> Option<(i32, i32)> {
    let mut punches: Vec<i64> = on_campus
        .iter()
        .map(|&day| i64::from(day))
        .filter(|&day| (i64::from(from)..=i64::from(to)).contains(&day))
        .collect();
    punches.sort_unstable();
    let (mut best, mut start): (Option<(i64, i64)>, i64) = (None, i64::from(from));
    for punch in punches.into_iter().chain([i64::from(to) + 1]) {
        if punch > start && best.is_none_or(|(a, b)| punch - start > b - a + 1) {
            best = Some((start, punch - 1));
        }
        start = punch + 1;
    }
    best.map(|(a, b)| (a as i32, b as i32))
}

/// From the cached days of the semester's `total` class days; none without class days
/// or without a cached day (no cache is no data, not zero days on campus). A
/// hosteller's day starts at a hostel gate's OUT and ends at its IN; a day scholar's starts and
/// ends at a campus gate's IN.
pub(super) fn campus(days: &[BiometricDay], total: i32) -> Option<WrappedCampus> {
    if total <= 0 || days.is_empty() {
        return None;
    }
    let minutes = |day: &BiometricDay, starts: bool| -> Vec<i32> {
        day.punches
            .iter()
            .filter(|punch| match (is_hostel(punch), starts) {
                (true, true) => punch.kind == PunchKind::Exit,
                (true, false) | (false, _) => punch.kind == PunchKind::Entry,
            })
            .filter_map(|punch| punch.minute)
            .collect()
    };
    let earliest = days
        .iter()
        .filter_map(|day| minutes(day, true).into_iter().min())
        .min();
    let latest = days
        .iter()
        .filter_map(|day| minutes(day, false).into_iter().max())
        .filter(|&minute| minute > EVENING)
        .max();
    Some(WrappedCampus {
        days_cached: days.len() as i32,
        days_total: total,
        earliest_entry: earliest.map(clock),
        latest_return: latest.map(clock),
        days_on_campus: days.iter().filter(|day| !day.punches.is_empty()).count() as i32,
    })
}

/// A class punch's block, room and floor.
pub(super) struct ClassPunch {
    pub(super) block: String,
    pub(super) room: String,
    pub(super) floor: i32,
}

/// "CB-214-FACE" is block CB, room 214, floor 2 (the hundreds); a room starting G ("G05"), or a
/// "GF" part, is the ground floor, and an "<n>F" part gives the floor too. The older form
/// "AB1-GF-(101)" has the room in brackets. None for a gate's IN or OUT ("MH2-FACE-IN-7", and
/// July 2026's "MH2-IN-3-(358)" with the gate's number in brackets) and without a room
/// ("LIB-FACE").
pub(super) fn class_punch(venue: &str) -> Option<ClassPunch> {
    let mut parts = venue.split('-').map(str::trim);
    // Normalised: "cb" and "CB" are one block for hops/rooms.
    let block = parts
        .next()
        .filter(|block| !block.is_empty())?
        .to_uppercase();
    let rest: Vec<&str> = parts.collect();
    if rest
        .iter()
        .any(|part| part.eq_ignore_ascii_case("IN") || part.eq_ignore_ascii_case("OUT"))
    {
        return None;
    }
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let room = rest
        .iter()
        .map(|part| part.trim_start_matches('(').trim_end_matches(')'))
        .find(|part| {
            (part.len() >= 3 && digits(part))
                || part
                    .strip_prefix(['G', 'g'])
                    .is_some_and(|rest| !rest.is_empty() && digits(rest))
        })?;
    let floor = rest
        .iter()
        .find_map(|part| {
            if part.eq_ignore_ascii_case("GF") {
                Some(0)
            } else {
                part.strip_suffix(['F', 'f'])
                    .filter(|n| digits(n))?
                    .parse()
                    .ok()
            }
        })
        .unwrap_or_else(|| room.parse::<i32>().map_or(0, |number| number / 100));
    Some(ClassPunch {
        block,
        room: room.to_string(),
        floor,
    })
}

/// A hostel gate's IN or OUT: a place starting MH or LH.
pub(super) fn is_hostel(punch: &Punch) -> bool {
    let place = punch.place.to_uppercase();
    (place.starts_with("MH") || place.starts_with("LH")) && punch.kind != PunchKind::Other
}

/// Hostellers only: none under [`BIOMETRIC_MIN_DAYS`] days out of the hostel.
pub(super) fn hostel(days: &[BiometricDay]) -> Option<WrappedHostel> {
    let (mut out_days, mut out_minutes): (i32, i32) = (0, 0);
    let (mut halves, mut naps) = ([0; HALF_HOURS], [0; 7]);
    for day in days {
        // In time order, with a time. Sorted by minute, not merely
        // reversed: a cached copy whose rows are not newest-first
        // would otherwise pair exits with earlier entries and report
        // negative time out of the hostel.
        let mut punches: Vec<(i32, &Punch)> = day
            .punches
            .iter()
            .rev()
            .filter_map(|punch| Some((punch.minute?, punch)))
            .collect();
        punches.sort_by_key(|&(minute, _)| minute);
        let gates: Vec<(i32, PunchKind)> = punches
            .iter()
            .filter(|(_, punch)| is_hostel(punch))
            .map(|&(minute, punch)| (minute, punch.kind))
            .collect();
        let classes: Vec<i32> = punches
            .iter()
            .filter(|(_, punch)| class_punch(&punch.venue).is_some())
            .map(|&(minute, _)| minute)
            .collect();
        for pair in gates.windows(2) {
            if let &[(entry, PunchKind::Entry), (exit, PunchKind::Exit)] = pair
                && classes.first().is_some_and(|&first| first < entry)
                && classes.last().is_some_and(|&last| last > exit)
                && let Some(naps) = naps.get_mut(usize::from(
                    vtop_proto::dates::weekday(i64::from(day.day)).mon0(),
                ))
            {
                *naps += 1;
            }
        }
        let (mut out, mut left): (Vec<(i32, i32)>, Option<i32>) = (Vec::new(), None);
        for &(minute, kind) in &gates {
            if kind == PunchKind::Exit {
                left.get_or_insert(minute);
            } else if let Some(from) = left.take() {
                out.push((from, minute));
            }
        }
        if out.is_empty() {
            continue;
        }
        out_days += 1;
        out_minutes = out_minutes.saturating_add(
            out.iter()
                .map(|(from, to)| to.saturating_sub(*from))
                .fold(0i32, i32::saturating_add),
        );
        for (at, half) in halves.iter_mut().enumerate() {
            let middle = DAY_START + 30 * at as i32 + 15;
            if out.iter().any(|&(from, to)| from <= middle && middle < to) {
                *half += 1;
            }
        }
    }
    if out_days < BIOMETRIC_MIN_DAYS {
        return None;
    }
    Some(WrappedHostel {
        days: out_days,
        // i64: out_minutes * 10 overflowed i32 on a saturated total.
        out_tenths: ((i64::from(out_minutes) * 10 + 30 * i64::from(out_days))
            / (60 * i64::from(out_days))) as i32,
        out_by_half_hour: halves.iter().map(|&n| n * 2 >= out_days).collect(),
        naps: naps.iter().sum(),
        nap_weekday: naps
            .iter()
            .enumerate()
            .max_by_key(|&(day, &n)| (n, std::cmp::Reverse(day)))
            .filter(|&(_, &n)| n > 0)
            .map(|(day, _)| day as i32),
    })
}

/// None with class punches on fewer than [`BIOMETRIC_MIN_DAYS`] days.
pub(super) fn moves(days: &[BiometricDay]) -> Option<WrappedMoves> {
    let (mut floors, mut class_days): (i32, i32) = (0, 0);
    let mut hops: Option<(i32, i32)> = None;
    let mut rooms: HashSet<(String, String)> = HashSet::new();
    for day in days {
        // In time order: sorted by minute when every class punch is
        // timed (a cached copy not newest-first would otherwise walk
        // the floors backwards), else newest-first reversed as before.
        let mut timed: Vec<(Option<i32>, ClassPunch)> = day
            .punches
            .iter()
            .rev()
            .filter_map(|punch| Some((punch.minute, class_punch(&punch.venue)?)))
            .collect();
        if timed.iter().all(|(minute, _)| minute.is_some()) {
            timed.sort_by_key(|&(minute, _)| minute);
        }
        let punches: Vec<ClassPunch> = timed.into_iter().map(|(_, punch)| punch).collect();
        let Some(first) = punches.first() else {
            continue;
        };
        class_days += 1;
        // Saturating: a drifted venue ("CB-214-2000000000F") parses to a
        // floor near i32::MAX, and plain adds wrapped the total negative
        // (or panicked in debug) over a few such days.
        floors = floors.saturating_add(first.floor);
        let mut changes = 0;
        for pair in punches.windows(2) {
            if let [from, to] = pair {
                // Another block is down to its ground floor and up again.
                floors = floors.saturating_add(if to.block == from.block {
                    to.floor.saturating_sub(from.floor).max(0)
                } else {
                    to.floor
                });
                changes += i32::from(to.block != from.block);
            }
        }
        // Days are in order, so the earliest keeps a tie.
        if hops.is_none_or(|(most, _)| changes > most) {
            hops = Some((changes, day.day));
        }
        rooms.extend(punches.into_iter().map(|p| (p.block, p.room)));
    }
    if class_days < BIOMETRIC_MIN_DAYS {
        return None;
    }
    let (most_hops, most_hops_day) = hops?;
    let mut blocks: Vec<WrappedBlock> = Vec::new();
    for (block, _) in &rooms {
        match blocks.iter_mut().find(|b| b.block == *block) {
            Some(b) => b.rooms += 1,
            None => blocks.push(WrappedBlock {
                block: block.clone(),
                rooms: 1,
            }),
        }
    }
    blocks.sort_by(|a, b| b.rooms.cmp(&a.rooms).then_with(|| a.block.cmp(&b.block)));
    blocks.truncate(3);
    Some(WrappedMoves {
        floors,
        rooms: rooms.len() as i32,
        most_hops,
        most_hops_day,
        blocks,
    })
}

/// "7:12 AM" for minutes since midnight.
pub(super) fn clock(minute: i32) -> String {
    // Wrap into the day: a drifted minute must not render "12:-30 AM"
    // or a next-day "1:00 PM" for 25:00.
    let minute = minute.rem_euclid(24 * 60);
    let (hour, minute) = (minute / 60, minute % 60);
    let half = if hour < 12 { "AM" } else { "PM" };
    let hour = match hour % 12 {
        0 => 12,
        hour => hour,
    };
    format!("{hour}:{minute:02} {half}")
}
