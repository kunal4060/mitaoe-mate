//! `check_row_count` had no caller and no test, so its boundary could
//! drift from the cap `split_feed` enforces during the scan. Both must
//! agree: exactly `MAX_FEED_ROWS` data rows are allowed, one more is
//! refused — otherwise a future caller wiring the helper in would
//! reject feeds the parser accepts (or accept feeds it refuses).

use public_proto::common::{MAX_FEED_ROWS, check_row_count, split_feed};

#[test]
fn check_row_count_boundary_matches_split_feed() {
    let at_cap: Vec<Vec<String>> = vec![vec!["a".to_string()]; MAX_FEED_ROWS];
    assert!(check_row_count("test", &at_cap).is_ok());

    let mut over_cap = at_cap;
    over_cap.push(vec!["a".to_string()]);
    assert!(check_row_count("test", &over_cap).is_err());

    assert!(check_row_count("test", &[]).is_ok());

    // The parser's own scan cap draws the line at the same row.
    let body_at_cap = "a\n".repeat(MAX_FEED_ROWS);
    let (_, rows) = split_feed("test", &body_at_cap).expect("exactly the cap parses");
    assert_eq!(rows.len(), MAX_FEED_ROWS);
    let body_over_cap = "a\n".repeat(MAX_FEED_ROWS + 1);
    assert!(split_feed("test", &body_over_cap).is_err());
}
