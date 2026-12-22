//! Dedicated contracts for the Holiday List parser
//! (`parsers::holidays`), the dashboard widget recon verified
//! exists (`docs/ERP-DATA-LAYER.md`); its columns were not
//! enumerated there, so these tests pin the current typed shape:
//! required `title`/`date`, optional `day`.
//!
//! Pinned behaviour: panic-free drift (a typed
//! [`ErpError::UnrecognisedLayout`] naming the page, never a panic
//! or a partial list), absent optional = `None` and never invented
//! (the weekday is not derived from the date), legitimately empty
//! vs failure kept apart, and date/day labels verbatim.
//!
//! Fixtures are MOCK (invented values encoding the typed columns).

use erp_proto::error::ErpError;
use erp_proto::parsers::holidays;

const NOW: u64 = 1_767_225_600; // fixed stamp; parsers never read a clock
const MARKER: &str = "<!-- MOCK FIXTURE -->";

fn assert_layout<T: std::fmt::Debug>(result: Result<T, ErpError>) -> String {
    match result {
        Err(ErpError::UnrecognisedLayout { page, detail }) => {
            assert_eq!(page, "holidays", "layout error must name the page");
            assert!(!detail.is_empty(), "layout error must say what drifted");
            detail
        }
        other => panic!("expected UnrecognisedLayout for holidays, got {other:?}"),
    }
}

fn row(attrs: &str) -> String {
    format!("{MARKER}<li data-mock-row=\"holiday\" {attrs}></li>")
}

#[test]
fn fixture_parses_exact_rows_and_stamp() {
    let data = holidays::parse_holidays(include_str!("../fixtures/holidays.html"), NOW)
        .expect("mock holidays parse");
    assert_eq!(holidays::PAGE, "holidays");
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.holidays.len(), 2);
    assert_eq!(data.holidays[0].title, "Mock Winter Holiday");
    assert_eq!(data.holidays[0].date, "2026-12-25");
    assert_eq!(data.holidays[0].day.as_deref(), Some("Friday"));
    assert_eq!(data.holidays[1].title, "Mock New Year Holiday");
    assert_eq!(data.holidays[1].date, "2027-01-01");
    assert_eq!(data.holidays[1].day.as_deref(), Some("Friday"));
}

#[test]
fn recognised_empty_is_empty_not_failure() {
    // Marker with zero holiday rows: a legitimately empty list.
    // The cache guard, not the parser, decides whether empty may
    // replace good data.
    let data = holidays::parse_holidays(MARKER, NOW).expect("empty list parses");
    assert!(data.holidays.is_empty());
    assert_eq!(data.fetched_at_unix, NOW);
}

#[test]
fn unrecognised_body_is_failure_not_empty() {
    // No marker at all — including a body that carries holiday
    // rows in the mock shape — is drift, never a silent empty
    // (or silently trusted) result.
    for body in [
        "",
        "   \n\t  ",
        "<html><body>Please sign in</body></html>",
        "<li data-mock-row=\"holiday\" data-title=\"Mock\" data-date=\"2026-12-25\"></li>",
    ] {
        assert_layout(holidays::parse_holidays(body, NOW));
    }
}

#[test]
fn missing_or_blank_required_fields_are_drift() {
    // Title and date are required: absent, blank, whitespace-only
    // and valueless all fail loudly, naming the field — an empty
    // string is never stored as a holiday's title or date.
    for (attrs, field) in [
        ("data-date=\"2026-12-25\"", "title"),
        ("data-title=\"\" data-date=\"2026-12-25\"", "title"),
        ("data-title=\"   \" data-date=\"2026-12-25\"", "title"),
        ("data-title data-date=\"2026-12-25\"", "title"),
        ("data-title=\"Mock Holiday\"", "date"),
        ("data-title=\"Mock Holiday\" data-date=\"\"", "date"),
        ("data-title=\"Mock Holiday\" data-date=\"  \"", "date"),
        ("data-title=\"Mock Holiday\" data-date", "date"),
    ] {
        let detail = assert_layout(holidays::parse_holidays(&row(attrs), NOW));
        assert!(
            detail.contains(field),
            "detail {detail:?} must name the missing {field}"
        );
    }
}

#[test]
fn absent_day_is_none_and_never_derived_from_date() {
    // 2026-12-25 is a Friday, but the parser must not invent the
    // weekday: absent, blank and valueless day are all `None`.
    for attrs in [
        "data-title=\"Mock Holiday\" data-date=\"2026-12-25\"",
        "data-title=\"Mock Holiday\" data-date=\"2026-12-25\" data-day=\"\"",
        "data-title=\"Mock Holiday\" data-date=\"2026-12-25\" data-day=\"   \"",
        "data-title=\"Mock Holiday\" data-date=\"2026-12-25\" data-day",
    ] {
        let data = holidays::parse_holidays(&row(attrs), NOW).expect("holiday parses");
        assert_eq!(data.holidays.len(), 1);
        assert_eq!(data.holidays[0].day, None, "day must not be invented");
    }
}

#[test]
fn date_and_day_labels_are_verbatim() {
    // No reformatting to ISO, no case normalisation, and a printed
    // weekday that disagrees with the date is kept as printed —
    // the ERP's label is the truth the app renders.
    let page = format!(
        "{MARKER}\
         <li data-mock-row=\"holiday\" data-title=\"Mock A\" \
             data-date=\"25/12/2026\" data-day=\"fri\"></li>\
         <li data-mock-row=\"holiday\" data-title=\"Mock B\" \
             data-date=\"Dec 25, 2026\" data-day=\"Monday\"></li>\
         <li data-mock-row=\"holiday\" data-title=\"Mock C\" \
             data-date=\"2026-12-25\" data-day=\"Mockday\"></li>"
    );
    let data = holidays::parse_holidays(&page, NOW).expect("holidays parse");
    assert_eq!(data.holidays[0].date, "25/12/2026");
    assert_eq!(data.holidays[0].day.as_deref(), Some("fri"));
    assert_eq!(data.holidays[1].date, "Dec 25, 2026");
    assert_eq!(data.holidays[1].day.as_deref(), Some("Monday"));
    assert_eq!(data.holidays[2].date, "2026-12-25");
    assert_eq!(data.holidays[2].day.as_deref(), Some("Mockday"));
}

#[test]
fn order_and_duplicates_are_preserved() {
    // Rows are neither sorted by date nor deduplicated: the list
    // renders in the ERP's order, repeats included.
    let page = format!(
        "{MARKER}\
         <li data-mock-row=\"holiday\" data-title=\"Mock Later\" \
             data-date=\"2027-01-01\" data-day=\"Friday\"></li>\
         <li data-mock-row=\"holiday\" data-title=\"Mock Earlier\" \
             data-date=\"2026-12-25\" data-day=\"Friday\"></li>\
         <li data-mock-row=\"holiday\" data-title=\"Mock Later\" \
             data-date=\"2027-01-01\" data-day=\"Friday\"></li>"
    );
    let data = holidays::parse_holidays(&page, NOW).expect("holidays parse");
    let titles: Vec<&str> = data.holidays.iter().map(|h| h.title.as_str()).collect();
    assert_eq!(titles, ["Mock Later", "Mock Earlier", "Mock Later"]);
}

#[test]
fn padding_trimmed_but_inner_text_kept() {
    // Outer padding is not part of the label; inner spacing,
    // entities and non-ASCII text survive untouched.
    let page = row("data-title=\"  Mock  Winter &amp; New Year — छुट्टी  \" \
         data-date=\" 2026-12-25 \" data-day=\" Friday \"");
    let data = holidays::parse_holidays(&page, NOW).expect("holiday parses");
    assert_eq!(data.holidays[0].title, "Mock  Winter & New Year — छुट्टी");
    assert_eq!(data.holidays[0].date, "2026-12-25");
    assert_eq!(data.holidays[0].day.as_deref(), Some("Friday"));
}

#[test]
fn other_row_kinds_and_unknown_attrs_are_ignored() {
    // The dashboard body carries many widget kinds; only holiday
    // rows belong to this list, and unknown attributes on a
    // holiday row do not drift it.
    let page = format!(
        "{MARKER}\
         <li data-mock-row=\"placement-drive\" data-company=\"Mock Co\"></li>\
         <li data-mock-row=\"holiday\" data-title=\"Mock Holiday\" \
             data-date=\"2026-12-25\" data-unknown=\"whatever\"></li>"
    );
    let data = holidays::parse_holidays(&page, NOW).expect("holidays parse");
    assert_eq!(data.holidays.len(), 1);
    assert_eq!(data.holidays[0].title, "Mock Holiday");

    // Only other kinds: recognised layout, empty holiday list.
    let page =
        format!("{MARKER}<li data-mock-row=\"placement-drive\" data-company=\"Mock Co\"></li>");
    let data = holidays::parse_holidays(&page, NOW).expect("empty list parses");
    assert!(data.holidays.is_empty());
}

#[test]
fn one_bad_row_fails_whole_parse_no_partial_list() {
    // A drifted row among good ones is a loud failure, never a
    // silently shortened list presented as complete.
    let page = format!(
        "{MARKER}\
         <li data-mock-row=\"holiday\" data-title=\"Mock Good\" \
             data-date=\"2026-12-25\"></li>\
         <li data-mock-row=\"holiday\" data-title=\"Mock Bad\"></li>\
         <li data-mock-row=\"holiday\" data-title=\"Mock Also Good\" \
             data-date=\"2027-01-01\"></li>"
    );
    assert_layout(holidays::parse_holidays(&page, NOW));
}

#[test]
fn duplicate_attribute_and_unterminated_tag_are_drift() {
    // Duplicate keys are ambiguous, never first-wins; a truncated
    // row tag is never a partial row accepted as truth.
    for page in [
        row("data-title=\"Mock A\" data-title=\"Mock B\" data-date=\"2026-12-25\""),
        format!(
            "{MARKER}<li data-mock-row=\"holiday\" data-title=\"Mock\" data-date=\"2026-12-25\""
        ),
        format!(
            "{MARKER}<li data-mock-row=\"holiday\" data-title=\"Mock\" data-date=\"2026-12-25>"
        ),
    ] {
        assert_layout(holidays::parse_holidays(&page, NOW));
    }
}

#[test]
fn attribute_spelling_variants_parse() {
    // HTML attribute names are case-insensitive and values may be
    // single-quoted; both spellings carry the same columns.
    let page = format!(
        "{MARKER}<li DATA-MOCK-ROW=\"holiday\" DATA-TITLE='Mock Holiday' \
         DATA-DATE='2026-12-25' DATA-DAY='Friday'></li>"
    );
    let data = holidays::parse_holidays(&page, NOW).expect("holiday parses");
    assert_eq!(data.holidays[0].title, "Mock Holiday");
    assert_eq!(data.holidays[0].date, "2026-12-25");
    assert_eq!(data.holidays[0].day.as_deref(), Some("Friday"));
}

#[test]
fn fake_rows_in_script_or_comment_are_not_invented() {
    // Row markup inside script text or a comment is text, not a
    // holiday: the recognised layout parses empty.
    for page in [
        format!(
            "{MARKER}<script>var x = '<li data-mock-row=\"holiday\" \
             data-title=\"Fake\" data-date=\"2026-12-25\">';</script>"
        ),
        format!(
            "{MARKER}<!-- <li data-mock-row=\"holiday\" \
             data-title=\"Fake\" data-date=\"2026-12-25\"> -->"
        ),
    ] {
        let data = holidays::parse_holidays(&page, NOW).expect("empty list parses");
        assert!(data.holidays.is_empty(), "fake row must not be invented");
    }
}

#[test]
fn row_cap_is_a_layout_error_not_truncation_or_panic() {
    // The shared page budget caps materialised rows: at the cap
    // the list parses whole, past it the parse fails loudly
    // instead of silently truncating.
    let one = "<li data-mock-row=\"holiday\" data-title=\"Mock\" data-date=\"2026-12-25\"></li>";
    let at_cap = format!("{MARKER}{}", one.repeat(10_000));
    let data = holidays::parse_holidays(&at_cap, NOW).expect("at-cap list parses");
    assert_eq!(data.holidays.len(), 10_000);

    let over_cap = format!("{MARKER}{}", one.repeat(10_001));
    assert_layout(holidays::parse_holidays(&over_cap, NOW));
}

#[test]
fn oversized_body_is_a_layout_error_not_a_panic() {
    let huge = format!("{MARKER}{}", "x".repeat(4 * 1024 * 1024));
    assert_layout(holidays::parse_holidays(&huge, NOW));
}

#[test]
fn fetched_at_stamp_passes_through_untouched() {
    // The parser never reads a clock and never clamps the stamp.
    for stamp in [0, NOW, u64::MAX] {
        let data = holidays::parse_holidays(MARKER, stamp).expect("empty list parses");
        assert_eq!(data.fetched_at_unix, stamp);
    }
}
