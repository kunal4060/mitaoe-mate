//! Dedicated contracts for the Holiday Details parser
//! (`parsers::holidays`). Real structure captured 22 Dec 2026
//! (docs/REAL-STRUCTURE-ANALYSIS-22DEC.md): NO table — heading
//! "Holiday Details" + empty-state text "No records to display".
//! That text counts only inside the Holiday Details heading scope;
//! another widget's identical text (Notifications prints it too)
//! must never become holidays. Non-empty shape uncaptured: a
//! printed table anchors only on literal Holiday/Date (Day
//! optional), guessed synonyms pruned.
//!
//! Pinned: panic-free drift (typed UnrecognisedLayout naming the
//! page), absent optional = `None` never invented (weekday not
//! derived), empty vs failure apart, labels verbatim. Fixtures
//! invented values; mock format is fallback for marked bodies.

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
    let huge = format!("{MARKER}{}", "x".repeat(16 * 1024 * 1024));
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

// ---------------------------------------------------------------------------
// Real-shape HTML table: header anchor Date/Day/Holiday variants,
// mock fallback only when no holiday header exists.
// ---------------------------------------------------------------------------

fn real_table(headers: &[&str], rows: &[&[&str]]) -> String {
    let mut html = String::from("<div class=\"widget\"><h3>Holiday Details</h3><table><thead><tr>");
    for header in headers {
        html.push_str(&format!("<th>{header}</th>"));
    }
    html.push_str("</tr></thead><tbody>");
    for row in rows {
        html.push_str("<tr>");
        for cell in *row {
            html.push_str(&format!("<td>{cell}</td>"));
        }
        html.push_str("</tr>");
    }
    html.push_str("</tbody></table></div>");
    html
}

#[test]
fn real_table_srno_date_day_holiday() {
    let page = real_table(
        &["Sr. No.", "Date", "Day", "Holiday"],
        &[
            &["1", "25-Dec-2026", "Friday", "Mock Winter Holiday"],
            &["2", "01-Jan-2027", "Friday", "Mock New Year Holiday"],
        ],
    );
    let data = holidays::parse_holidays(&page, NOW).expect("real table parses");
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.holidays.len(), 2);
    assert_eq!(data.holidays[0].title, "Mock Winter Holiday");
    assert_eq!(data.holidays[0].date, "25-Dec-2026");
    assert_eq!(data.holidays[0].day.as_deref(), Some("Friday"));
    assert_eq!(data.holidays[1].title, "Mock New Year Holiday");
    assert_eq!(data.holidays[1].date, "01-Jan-2027");
    assert_eq!(data.holidays[1].day.as_deref(), Some("Friday"));
}

#[test]
fn real_literal_headers_anchor_in_any_order() {
    // Literal Holiday/Date (Day optional) in any order, extra
    // columns ignored. Non-empty shape is uncaptured, so nothing
    // broader is claimed.
    for (headers, row) in [
        (vec!["Holiday", "Date"], vec!["Mock A", "2026-12-25"]),
        (
            vec!["Day", "Holiday", "Date", "Remarks"],
            vec!["Friday", "Mock A", "2026-12-25", "ignored"],
        ),
        (
            vec!["Date", "Day", "Holiday"],
            vec!["2026-12-25", "Friday", "Mock A"],
        ),
    ] {
        let page = real_table(&headers, &[&row]);
        let data = holidays::parse_holidays(&page, NOW)
            .unwrap_or_else(|e| panic!("headers {headers:?} must anchor: {e:?}"));
        assert_eq!(data.holidays.len(), 1, "headers {headers:?}");
        assert_eq!(data.holidays[0].title, "Mock A", "headers {headers:?}");
        assert_eq!(data.holidays[0].date, "2026-12-25", "headers {headers:?}");
    }
    // Day printed is read; absent is None, never derived.
    let page = real_table(&["Holiday", "Date"], &[&["Mock A", "2026-12-25"]]);
    let data = holidays::parse_holidays(&page, NOW).expect("no-day table parses");
    assert_eq!(data.holidays[0].day, None, "weekday must not be derived");
}

#[test]
fn guessed_synonym_headers_do_not_anchor() {
    // Pruned synonyms: none of these tables is the holiday table,
    // and with no heading-scoped empty state or mock marker either,
    // each is drift.
    for headers in [
        vec!["Holiday Name", "Date"],
        vec!["Holidays", "Date"],
        vec!["Occasion", "Date"],
        vec!["Festival", "Date"],
        vec!["Title", "Date", "Day"],
        vec!["Name", "Day", "Date"],
        vec!["Description", "Date", "Weekday"],
        vec!["Holiday", "Holiday Date"],
    ] {
        let row: Vec<&str> = headers.iter().map(|_| "Mock").collect();
        let page = real_table(&headers, &[&row]);
        assert_layout(holidays::parse_holidays(&page, NOW));
    }
}

#[test]
fn real_non_holiday_tables_do_not_anchor() {
    // A notices-shaped Title|Date table, a Date|Day table with no
    // holiday title, and a Holiday|Day table with no date are all
    // some other widget — with no mock marker either, they are
    // drift, never holidays invented from the wrong table.
    for headers in [
        vec!["Title", "Date"],
        vec!["Name", "Date"],
        vec!["Date", "Day"],
        vec!["Holiday", "Day"],
        vec!["Subject", "Present", "Total"],
    ] {
        let row: Vec<&str> = headers.iter().map(|_| "Mock").collect();
        let page = real_table(&headers, &[&row]);
        assert_layout(holidays::parse_holidays(&page, NOW));
    }
}

#[test]
fn real_header_only_and_no_records_row_are_empty_not_failure() {
    let page = real_table(&["Date", "Day", "Holiday"], &[]);
    let data = holidays::parse_holidays(&page, NOW).expect("header-only parses");
    assert!(data.holidays.is_empty());

    let label = "No records to display";
    let page = format!(
        "<table><tr><th>Date</th><th>Day</th><th>Holiday</th></tr>\
         <tr><td colspan=\"3\">{label}</td></tr></table>"
    );
    let data = holidays::parse_holidays(&page, NOW).expect("empty grid parses");
    assert!(data.holidays.is_empty(), "{label:?} is an empty list");
}

#[test]
fn real_blank_or_missing_required_cell_is_drift_naming_column() {
    for (row, column) in [
        (vec!["2026-12-25", "Friday", ""], "Holiday"),
        (vec!["2026-12-25", "Friday", "   "], "Holiday"),
        (vec!["", "Friday", "Mock A"], "Date"),
        (vec!["2026-12-25"], "Holiday"),
    ] {
        let page = real_table(&["Date", "Day", "Holiday"], &[&row]);
        let detail = assert_layout(holidays::parse_holidays(&page, NOW));
        assert!(
            detail.contains(column),
            "detail {detail:?} must name the missing {column}"
        );
    }
    // One drifted row among good ones fails the whole parse.
    let page = real_table(
        &["Date", "Day", "Holiday"],
        &[
            &["2026-12-25", "Friday", "Mock Good"],
            &["", "Friday", "Mock Bad"],
            &["2027-01-01", "Friday", "Mock Also Good"],
        ],
    );
    assert_layout(holidays::parse_holidays(&page, NOW));
}

#[test]
fn real_blank_day_is_none_and_labels_verbatim() {
    // Blank day cell is None; a printed weekday that disagrees with
    // the date and a non-ISO date are kept exactly as printed.
    let page = real_table(
        &["Holiday", "Date", "Day"],
        &[
            &["Mock A", "25/12/2026", ""],
            &["Mock B", "Dec 25, 2026", "Monday"],
            &["Mock C", "2026-12-25", "fri"],
        ],
    );
    let data = holidays::parse_holidays(&page, NOW).expect("real table parses");
    assert_eq!(data.holidays[0].day, None);
    assert_eq!(data.holidays[0].date, "25/12/2026");
    assert_eq!(data.holidays[1].date, "Dec 25, 2026");
    assert_eq!(data.holidays[1].day.as_deref(), Some("Monday"));
    assert_eq!(data.holidays[2].day.as_deref(), Some("fri"));
}

#[test]
fn real_repeated_header_column_is_drift() {
    for headers in [
        vec!["Holiday", "Date", "Date"],
        vec!["Holiday", "Holiday", "Date"],
        vec!["Holiday", "Date", "Day", "Day"],
    ] {
        let row: Vec<&str> = headers.iter().map(|_| "Mock").collect();
        let page = real_table(&headers, &[&row]);
        assert_layout(holidays::parse_holidays(&page, NOW));
    }
}

#[test]
fn real_order_duplicates_entities_and_nested_markup() {
    // Rendered cell text: entities decoded once, nested tags and
    // padding collapse as HTML renders; order/duplicates preserved.
    let page = "<table><tr><th>Holiday</th><th>Date</th><th>Day</th></tr>\
        <tr><td>  Mock  Winter &amp; <span>New Year</span> — छुट्टी </td>\
            <td> 2027-01-01 </td><td> Friday </td></tr>\
        <tr><td>Mock Earlier</td><td>2026-12-25</td><td>Friday</td></tr>\
        <tr><td>Mock&nbsp;Winter &amp; New Year — छुट्टी</td>\
            <td>2027-01-01</td><td>Friday</td></tr></table>";
    let data = holidays::parse_holidays(page, NOW).expect("real table parses");
    let titles: Vec<&str> = data.holidays.iter().map(|h| h.title.as_str()).collect();
    assert_eq!(
        titles,
        [
            "Mock Winter & New Year — छुट्टी",
            "Mock Earlier",
            "Mock Winter & New Year — छुट्टी"
        ]
    );
    assert_eq!(data.holidays[0].date, "2027-01-01");
    assert_eq!(data.holidays[0].day.as_deref(), Some("Friday"));
}

#[test]
fn real_table_wins_over_mock_and_mock_is_fallback_only() {
    // Both shapes in one body: the real table is the truth.
    let page = format!(
        "{MARKER}<li data-mock-row=\"holiday\" data-title=\"Mock Stale\" \
         data-date=\"2020-01-01\"></li>{}",
        real_table(&["Holiday", "Date"], &[&["Mock Real", "2026-12-25"]])
    );
    let data = holidays::parse_holidays(&page, NOW).expect("real table parses");
    assert_eq!(data.holidays.len(), 1);
    assert_eq!(data.holidays[0].title, "Mock Real");

    // No holiday header: the mock rows still parse (fallback).
    let data =
        holidays::parse_holidays(&row("data-title=\"Mock A\" data-date=\"2026-12-25\""), NOW)
            .expect("mock fallback parses");
    assert_eq!(data.holidays[0].title, "Mock A");
}

#[test]
fn real_fake_table_in_script_or_comment_is_not_invented() {
    let fake = "<table><tr><th>Holiday</th><th>Date</th></tr>\
                <tr><td>Fake</td><td>2026-12-25</td></tr></table>";
    for page in [
        format!("<script>var x = '{fake}';</script>"),
        format!("<!-- {fake} -->"),
    ] {
        assert_layout(holidays::parse_holidays(&page, NOW));
    }
    // A scripted fake beside a real table contributes nothing.
    let page = format!(
        "<script>var x = '{fake}';</script>{}",
        real_table(&["Holiday", "Date"], &[&["Mock Real", "2026-12-25"]])
    );
    let data = holidays::parse_holidays(&page, NOW).expect("real table parses");
    assert_eq!(data.holidays.len(), 1);
    assert_eq!(data.holidays[0].title, "Mock Real");
}

#[test]
fn real_other_widgets_around_the_table_are_not_holidays() {
    // A different table before, and another all-<th> header inside
    // the same table markup after: neither leaks rows in.
    let page = "<table><tr><th>Subject</th><th>Present</th></tr>\
                <tr><td>Mock Subject</td><td>40</td></tr></table>\
                <table><tr><th>Date</th><th>Holiday</th></tr>\
                <tr><td>2026-12-25</td><td>Mock Holiday</td></tr>\
                <tr><th>Company Name</th><th>Salary / Stipend</th></tr>\
                <tr><td>Mock Co</td><td>Mock Package</td></tr></table>\
                <table><tr><th>Company Name</th><th>Scheduled Date</th></tr>\
                <tr><td>Mock Co</td><td>2027-01-01</td></tr></table>";
    let data = holidays::parse_holidays(page, NOW).expect("real table parses");
    assert_eq!(data.holidays.len(), 1);
    assert_eq!(data.holidays[0].title, "Mock Holiday");
}

#[test]
fn real_unclosed_cells_uppercase_tags_and_quoted_gt() {
    // ASP.NET-flavoured sloppiness: uppercase tags, unclosed
    // cells/rows, and a `>` inside a quoted attribute value.
    let page = "<TABLE><TR><TH title=\"a > b\">Holiday<TH>Date<TH>Day\
                <TR><TD>Mock A<TD>2026-12-25<TD>Friday\
                <TR><TD>Mock B<TD>2027-01-01<TD>Friday</TABLE>";
    let data = holidays::parse_holidays(page, NOW).expect("real table parses");
    assert_eq!(data.holidays.len(), 2);
    assert_eq!(data.holidays[0].title, "Mock A");
    assert_eq!(data.holidays[1].day.as_deref(), Some("Friday"));
}

#[test]
fn real_oversized_or_control_cell_is_drift_not_truncated_truth() {
    let big = "x".repeat(64 * 1024 + 1);
    let page = real_table(&["Holiday", "Date"], &[&[big.as_str(), "2026-12-25"]]);
    assert_layout(holidays::parse_holidays(&page, NOW));

    let page = real_table(
        &["Holiday", "Date", "Day"],
        &[&["Mock A", "2026-12-25", "Fri\u{1}day"]],
    );
    assert_layout(holidays::parse_holidays(&page, NOW));
}

#[test]
fn real_row_cap_is_a_layout_error_not_truncation_or_panic() {
    let one = "<tr><td>Mock</td><td>2026-12-25</td></tr>";
    let head = "<table><tr><th>Holiday</th><th>Date</th></tr>";
    let at_cap = format!("{head}{}</table>", one.repeat(10_000));
    let data = holidays::parse_holidays(&at_cap, NOW).expect("at-cap table parses");
    assert_eq!(data.holidays.len(), 10_000);

    let over_cap = format!("{head}{}</table>", one.repeat(10_001));
    assert_layout(holidays::parse_holidays(&over_cap, NOW));
}

// ---------------------------------------------------------------------------
// Captured real empty state: heading-scoped "No records to display".
// ---------------------------------------------------------------------------

#[test]
fn real_holiday_details_no_table_empty_state_is_empty() {
    // Dashboard order at capture: Notifications also prints the same
    // text earlier; Holiday Details scope holds its own copy.
    let page = "<html><body>\
        <div class=\"widget\"><h3>Notifications</h3><p>No records to display</p></div>\
        <div class=\"widget\"><h3>Placement Details</h3><table>\
        <tr><th>Company Name</th><th>Scheduled Date</th><th>Salary / Stipend</th>\
        <th>Eligibility</th><th>Degree &amp; Branch</th></tr></table></div>\
        <div class=\"widget\"><h3>Holiday Details</h3><p>No records to display</p></div>\
        <div class=\"widget\"><h3>Notice/News</h3></div>\
        </body></html>";
    let data = holidays::parse_holidays(page, NOW).expect("scoped empty state parses");
    assert!(data.holidays.is_empty());
    assert_eq!(data.fetched_at_unix, NOW);
}

#[test]
fn other_widgets_no_records_never_becomes_holidays() {
    // No Holiday Details heading at all: Notifications' empty text
    // is not holidays — drift, never a silent empty list.
    let page = "<div><h3>Notifications</h3><p>No records to display</p></div>";
    assert_layout(holidays::parse_holidays(page, NOW));

    // Holiday heading present but its scope is cut by the next
    // widget heading before the empty text: that text is the other
    // widget's, not holidays'.
    let page = "<div><h3>Holiday Details</h3></div>\
                <div><h3>Notice/News</h3><p>No records to display</p></div>";
    assert_layout(holidays::parse_holidays(page, NOW));

    // Empty text before the Holiday heading (Notifications), and
    // nothing inside Holiday scope: still drift.
    let page = "<div><h3>Notifications</h3><p>No records to display</p></div>\
                <div><h3>Holiday Details</h3><p>Something changed</p></div>";
    assert_layout(holidays::parse_holidays(page, NOW));
}

#[test]
fn holiday_scope_table_before_empty_text_is_not_masked() {
    // A printed table inside Holiday scope is the (uncaptured)
    // non-empty shape: the empty text after it must not mask it as
    // an empty list when the table does not anchor.
    let page = "<div><h3>Holiday Details</h3>\
                <table><tr><th>Occasion</th><th>When</th></tr>\
                <tr><td>Mock Day</td><td>2026-12-25</td></tr></table>\
                <p>No records to display</p></div>";
    assert_layout(holidays::parse_holidays(page, NOW));
}
