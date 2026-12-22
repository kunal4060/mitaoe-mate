//! What a phone calendar sync writes: the difference between the app's "MITAOE Mate" calendar
//! rows and the events it wants there. Kotlin reads and writes the rows (CalendarContract).

use std::collections::{HashMap, HashSet};

/// An event the calendar sync writes; `key` stays the same across syncs. Times are epoch ms.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct SyncEvent {
    pub key: String,
    pub title: String,
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
    pub location: String,
    pub description: String,
}

/// One row of the calendar: its id and what it holds (None without a key).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct CalendarRow {
    pub id: i64,
    pub event: Option<SyncEvent>,
}

/// What a sync writes: `insert` new events, `update` changed rows, `delete` row ids.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct CalendarDiff {
    pub insert: Vec<SyncEvent>,
    pub update: Vec<CalendarRow>,
    pub delete: Vec<i64>,
}

/// From the calendar's `rows` to `wanted`. What ends before `from` is left alone: a past row
/// stays unless `wanted` moves it later, and a past event isn't written. A row without a key,
/// or a second row with the same key, goes.
pub fn calendar_diff(rows: Vec<CalendarRow>, wanted: Vec<SyncEvent>, from: i64) -> CalendarDiff {
    // By key, the last of a key wins, in the order keys first came.
    let mut order: Vec<String> = Vec::new();
    let mut want: HashMap<String, SyncEvent> = HashMap::new();
    for mut event in wanted {
        // An empty (or whitespace-only) key identifies nothing; it
        // must not match rows. Padding is not part of a key either:
        // " a " and "a" are one event, not two inserts (and a padded
        // wanted key must match its unpadded row, not delete and
        // re-insert it every sync).
        event.key = event.key.trim().to_string();
        if event.key.is_empty() {
            continue;
        }
        // The last of a key wins even when it is the past copy: a
        // later past event retracts an earlier future one. An
        // end-before-start event is likewise a retraction, never an
        // insert the calendar provider would reject.
        if event.end < from || event.end < event.start {
            want.remove(&event.key);
            continue;
        }
        if !want.contains_key(&event.key) {
            order.push(event.key.clone());
        }
        want.insert(event.key.clone(), event);
    }
    let mut seen: HashSet<String> = HashSet::new();
    let mut diff = CalendarDiff::default();
    for CalendarRow { id, event: row } in rows {
        // A row with an empty key is a row without a key: it goes.
        // Rows match on the trimmed key, as wanted keys are stored.
        match row
            .filter(|row| !row.key.trim().is_empty())
            .map(|row| (want.get(row.key.trim()), row))
        {
            // A past row stays, but only the first of its key: a second
            // row with the same key goes, past or not (as documented).
            Some((None, row)) if row.end < from && seen.insert(row.key.trim().to_string()) => {}
            Some((Some(wanted), row)) if seen.insert(row.key.trim().to_string()) => {
                if *wanted != row {
                    diff.update.push(CalendarRow {
                        id,
                        event: Some(wanted.clone()),
                    });
                }
            }
            _ => diff.delete.push(id),
        }
    }
    diff.insert = order
        .into_iter()
        .filter(|key| !seen.contains(key))
        .filter_map(|key| want.remove(&key))
        .collect();
    diff
}

#[cfg(test)]
mod tests;
