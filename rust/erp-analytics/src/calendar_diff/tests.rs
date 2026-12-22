use super::*;

fn ev(key: &str, start: i64, title: &str) -> SyncEvent {
    SyncEvent {
        key: key.into(),
        title: title.into(),
        start,
        end: start + 10,
        all_day: false,
        location: String::new(),
        description: String::new(),
    }
}

fn row(id: i64, event: Option<SyncEvent>) -> CalendarRow {
    CalendarRow { id, event }
}

#[test]
fn inserts_new_updates_changed_deletes_gone_and_duplicates() {
    let rows = vec![
        row(1, Some(ev("a", 100, "a"))),
        row(2, Some(ev("b", 100, "b"))),
        row(3, Some(ev("gone", 100, "gone"))),
        row(4, Some(ev("a", 100, "a"))),
        row(5, None),
    ];
    let wanted = vec![ev("a", 100, "a"), ev("b", 100, "B"), ev("new", 200, "new")];
    let diff = calendar_diff(rows, wanted.clone(), 0);
    assert_eq!(diff.insert, vec![ev("new", 200, "new")]);
    assert_eq!(diff.update, vec![row(2, Some(ev("b", 100, "B")))]);
    assert_eq!(diff.delete, vec![3, 4, 5]);
    // A second sync writes nothing.
    let synced = vec![
        row(1, Some(wanted[0].clone())),
        row(2, Some(wanted[1].clone())),
        row(6, Some(wanted[2].clone())),
    ];
    assert_eq!(calendar_diff(synced, wanted, 0), CalendarDiff::default());
}

#[test]
fn leaves_the_past_alone() {
    // "old" ended before from and is no longer wanted; "past" is wanted but over; "moved" is moved later.
    let rows = vec![
        row(1, Some(ev("old", 10, "old"))),
        row(2, Some(ev("moved", 10, "moved"))),
    ];
    let diff = calendar_diff(
        rows,
        vec![ev("past", 20, "past"), ev("moved", 500, "moved")],
        100,
    );
    assert!(diff.insert.is_empty());
    assert_eq!(diff.update, vec![row(2, Some(ev("moved", 500, "moved")))]);
    assert!(diff.delete.is_empty());
}

#[test]
fn duplicate_past_rows_and_empty_keys_go() {
    let rows = vec![
        row(1, Some(ev("old", 10, "old"))),
        row(2, Some(ev("old", 10, "old"))),
        row(3, Some(ev("", 10, "keyless"))),
    ];
    // The last wanted copy of "x" is past, so it retracts the future one.
    let diff = calendar_diff(rows, vec![ev("x", 500, "x"), ev("x", 10, "x")], 100);
    assert!(diff.insert.is_empty());
    assert_eq!(diff.delete, vec![2, 3]);
}

#[test]
fn whitespace_only_keys_identify_nothing() {
    let diff = calendar_diff(
        vec![row(1, Some(ev("  ", 500, "blank")))],
        vec![ev(" ", 500, "blank")],
        100,
    );
    assert!(diff.insert.is_empty());
    assert_eq!(diff.delete, vec![1]);
}

#[test]
fn padded_keys_are_the_same_key() {
    // A padded row (written before keys were trimmed) against a
    // padded wanted key is the same event, rewritten trimmed once,
    // not a delete plus a fresh insert; two padded spellings of one
    // wanted key insert once. The padding must be on the row for an
    // update to exist: against an already-trimmed "a" row the same
    // padded wanted event is already synced, and demanding an update
    // there would rewrite the identical row on every sync, not once.
    let diff = calendar_diff(
        vec![row(1, Some(ev(" a ", 500, "a")))],
        vec![ev(" a ", 500, "a")],
        100,
    );
    assert!(diff.insert.is_empty());
    assert_eq!(diff.update, vec![row(1, Some(ev("a", 500, "a")))]);
    assert!(diff.delete.is_empty());
    // The second sync, row now trimmed, writes nothing.
    let diff = calendar_diff(
        vec![row(1, Some(ev("a", 500, "a")))],
        vec![ev(" a ", 500, "a")],
        100,
    );
    assert_eq!(diff, CalendarDiff::default());
    let diff = calendar_diff(vec![], vec![ev("x", 500, "x"), ev(" x ", 500, "x")], 100);
    assert_eq!(diff.insert, vec![ev("x", 500, "x")]);
}

#[test]
fn end_before_start_is_a_retraction_not_an_insert() {
    let mut broken = ev("x", 500, "x");
    broken.end = 400;
    let diff = calendar_diff(vec![], vec![ev("x", 500, "x"), broken], 100);
    assert!(diff.insert.is_empty());
}
