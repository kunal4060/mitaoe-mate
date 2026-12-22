//! Timetable parser contract tests (docs/ERP-DATA-LAYER.md):
//! Class Time Table is a Mon–Sat grid of slot + course code only —
//! no faculty, no room, no course name is ever carried — and slot
//! labels are kept verbatim with start/end minutes derived only
//! when the label is a time range. Real structure 22 Dec 2026
//! (docs/REAL-STRUCTURE-ANALYSIS-22DEC.md): the dashboard widget
//! headers are `[Time | Day | Monday..Saturday]` with seven
//! time-slot rows of course codes, Today's Time Table is
//! `[Slot | CCode]` with zero rows, and an earlier check found
//! both widgets headers-only, so empty is legitimate too. A
//! `My Time Table` menu item exists but its page shape is not
//! captured, so no shape is assumed for it. The mock fixture
//! format remains as a fallback. All values are invented.

use erp_proto::cache_guard::EmptyPolicy;
use erp_proto::error::ErpError;
use erp_proto::pagespec;
use erp_proto::parsers::timetable::parse_timetable;
use erp_proto::types::Weekday;

const NOW: u64 = 1_767_225_600; // fixed stamp; parsers never read a clock

fn row(day: &str, slot: &str, code: &str) -> String {
    format!(
        "<tr data-mock-row=\"timetable\" data-day=\"{day}\" \
         data-slot=\"{slot}\" data-code=\"{code}\">"
    )
}

fn page(rows: &[String]) -> String {
    format!("<!-- MOCK FIXTURE -->{}", rows.concat())
}

fn one(day: &str, slot: &str, code: &str) -> erp_proto::types::TimetableData {
    parse_timetable(&page(&[row(day, slot, code)]), NOW).expect("single mock row parses")
}

#[test]
fn fixture_parses_mon_sat_slot_and_code_only() {
    let data = parse_timetable(include_str!("../fixtures/timetable.html"), NOW)
        .expect("mock timetable fixture parses");
    assert_eq!(data.semester.as_deref(), Some("Sem 5"));
    assert_eq!(data.session.as_deref(), Some("2026-27"));
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.slots.len(), 4);

    let days: Vec<Weekday> = data.slots.iter().map(|s| s.weekday).collect();
    assert_eq!(
        days,
        [Weekday::Mon, Weekday::Mon, Weekday::Wed, Weekday::Sat]
    );
    assert_eq!(data.slots[0].slot_label, "09:00-10:00");
    assert_eq!(data.slots[0].start_min, Some(540));
    assert_eq!(data.slots[0].end_min, Some(600));
    assert_eq!(data.slots[0].course_code, "MOCK301");
    assert_eq!(data.slots[2].start_min, Some(780)); // 13:00
    assert_eq!(data.slots[2].end_min, Some(900)); // 15:00
                                                  // Named slot: verbatim label, no invented minutes.
    assert_eq!(data.slots[3].slot_label, "Slot 1");
    assert_eq!(data.slots[3].start_min, None);
    assert_eq!(data.slots[3].end_min, None);
    // Recon-verified absent from the ERP grid: never filled.
    for slot in &data.slots {
        assert_eq!(slot.course_name, None);
        assert_eq!(slot.faculty, None);
        assert_eq!(slot.room, None);
    }
}

#[test]
fn every_mon_sat_spelling_parses() {
    let cases = [
        ("Mon", Weekday::Mon),
        ("Monday", Weekday::Mon),
        ("TUE", Weekday::Tue),
        ("Tues", Weekday::Tue),
        ("Tuesday", Weekday::Tue),
        ("Wed", Weekday::Wed),
        ("Wednesday", Weekday::Wed),
        ("Thu", Weekday::Thu),
        ("Thurs", Weekday::Thu),
        ("Thursday", Weekday::Thu),
        ("Fri", Weekday::Fri),
        ("Friday", Weekday::Fri),
        ("Sat", Weekday::Sat),
        ("Saturday", Weekday::Sat),
        (" sat ", Weekday::Sat),
    ];
    for (raw, want) in cases {
        let data = one(raw, "09:00-10:00", "MOCK301");
        assert_eq!(data.slots[0].weekday, want, "day {raw:?}");
    }
}

#[test]
fn sunday_is_drift_never_a_stored_slot() {
    for day in ["Sun", "Sunday", "SUNDAY", " Sunday "] {
        let err = parse_timetable(&page(&[row(day, "09:00-10:00", "MOCK301")]), NOW)
            .expect_err("Sunday row must fail the Mon-Sat grid");
        assert!(
            matches!(err, ErpError::UnrecognisedLayout { .. }),
            "{day}: {err:?}"
        );
        assert!(err.to_string().contains("Sunday"), "{day}: {err}");
    }
    // One Sunday row poisons the whole page: no partial timetable
    // with the drifted row silently dropped.
    let html = page(&[
        row("Mon", "09:00-10:00", "MOCK301"),
        row("Sun", "09:00-10:00", "MOCK302"),
    ]);
    assert!(parse_timetable(&html, NOW).is_err());
}

#[test]
fn unknown_weekday_is_drift_and_error_stays_bounded() {
    for day in ["Funday", "MonXYZ", "Sundayy", "M", "1"] {
        assert!(
            parse_timetable(&page(&[row(day, "09:00-10:00", "MOCK301")]), NOW).is_err(),
            "{day:?} must not parse as a weekday"
        );
    }
    let huge = "x".repeat(10_000);
    let err = parse_timetable(&page(&[row(&huge, "09:00-10:00", "MOCK301")]), NOW)
        .expect_err("unknown weekday fails");
    assert!(err.to_string().len() < 200, "error bounded: {err}");
}

#[test]
fn slot_label_is_verbatim_minutes_only_when_a_range() {
    // Spacing inside the label is the ERP's, kept as printed.
    let data = one("Mon", "09:00 - 10:00", "MOCK301");
    assert_eq!(data.slots[0].slot_label, "09:00 - 10:00");
    assert_eq!(data.slots[0].start_min, Some(540));
    assert_eq!(data.slots[0].end_min, Some(600));

    // En-dash spelling kept verbatim; minutes still derived.
    let data = one("Mon", "09:00–10:00", "MOCK301");
    assert_eq!(data.slots[0].slot_label, "09:00–10:00");
    assert_eq!(data.slots[0].start_min, Some(540));
    assert_eq!(data.slots[0].end_min, Some(600));

    // 12-hour text is not a derivable range: label verbatim, no
    // invented minutes, but the slot itself is real and kept.
    let data = one("Mon", "9:00 AM - 10:00 AM", "MOCK301");
    assert_eq!(data.slots[0].slot_label, "9:00 AM - 10:00 AM");
    assert_eq!(data.slots[0].start_min, None);
    assert_eq!(data.slots[0].end_min, None);

    // Reversed / zero ranges derive nothing; label speaks.
    for label in ["10:00-09:00", "09:00-09:00"] {
        let data = one("Mon", label, "MOCK301");
        assert_eq!(data.slots[0].slot_label, label);
        assert_eq!(data.slots[0].start_min, None, "{label}");
        assert_eq!(data.slots[0].end_min, None, "{label}");
    }

    // Outer padding is cell padding, not label content.
    let data = one("Mon", " 09:00-10:00 ", " MOCK301 ");
    assert_eq!(data.slots[0].slot_label, "09:00-10:00");
    assert_eq!(data.slots[0].course_code, "MOCK301");
}

#[test]
fn faculty_room_name_are_never_adopted_from_the_page() {
    // Even if a drifted page prints them, the recon-verified grid
    // has no such columns: the parser must not start carrying them.
    let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"timetable\" \
                data-day=\"Mon\" data-slot=\"09:00-10:00\" data-code=\"MOCK301\" \
                data-name=\"Mock Course\" data-faculty=\"Mock Faculty\" \
                data-room=\"MOCK-101\">";
    let data = parse_timetable(html, NOW).expect("row parses");
    assert_eq!(data.slots[0].course_name, None);
    assert_eq!(data.slots[0].faculty, None);
    assert_eq!(data.slots[0].room, None);
}

#[test]
fn exact_duplicate_rows_collapse_to_one_slot() {
    let html = page(&[
        row("Mon", "09:00-10:00", "MOCK301"),
        row("Mon", "09:00-10:00", "MOCK301"),
        row("Monday", "09:00-10:00", "MOCK301"),
    ]);
    let data = parse_timetable(&html, NOW).expect("agreeing duplicates parse");
    assert_eq!(data.slots.len(), 1);
}

#[test]
fn agreeing_duplicate_in_another_spelling_keeps_first_label() {
    let html = page(&[
        row("Mon", "09:00-10:00", "MOCK301"),
        row("Mon", "9:00 - 10:00", "MOCK301"),
        row("Mon", "09:00–10:00", "MOCK301"),
    ]);
    let data = parse_timetable(&html, NOW).expect("agreeing duplicates parse");
    assert_eq!(data.slots.len(), 1);
    assert_eq!(data.slots[0].slot_label, "09:00-10:00");
}

#[test]
fn conflicting_duplicate_cell_is_drift() {
    // Same day + slot, two course codes: one cell cannot hold both,
    // and neither first-wins nor last-wins may pick a timetable.
    for second_slot in ["09:00-10:00", "9:00 - 10:00", "09:00–10:00"] {
        let html = page(&[
            row("Mon", "09:00-10:00", "MOCK301"),
            row("Mon", second_slot, "MOCK302"),
        ]);
        let err = parse_timetable(&html, NOW).expect_err("conflicting cell must fail");
        assert!(
            matches!(err, ErpError::UnrecognisedLayout { .. }),
            "{second_slot}: {err:?}"
        );
    }
    // Named slots: same name + different code conflicts too.
    let html = page(&[
        row("Sat", "Slot 1", "MOCK301"),
        row("Sat", "Slot 1", "MOCK302"),
    ]);
    assert!(parse_timetable(&html, NOW).is_err());
    // Agreeing named duplicate collapses.
    let html = page(&[
        row("Sat", "Slot 1", "MOCK301"),
        row("Saturday", "Slot 1", "MOCK301"),
    ]);
    let data = parse_timetable(&html, NOW).expect("agreeing named duplicate parses");
    assert_eq!(data.slots.len(), 1);
}

#[test]
fn distinct_cells_are_all_kept() {
    let html = page(&[
        // Same slot, different days, different courses.
        row("Mon", "09:00-10:00", "MOCK301"),
        row("Tue", "09:00-10:00", "MOCK302"),
        // Same course twice in one day (theory + lab shape).
        row("Mon", "10:00-11:00", "MOCK301"),
        row("Mon", "13:00-15:00", "MOCK301"),
        // Overlapping but not identical ranges are not duplicates;
        // whether the ERP may print them is a capture question, so
        // they are carried, not merged or rejected here.
        row("Wed", "09:00-10:00", "MOCK303"),
        row("Wed", "09:30-10:30", "MOCK304"),
    ]);
    let data = parse_timetable(&html, NOW).expect("distinct cells parse");
    assert_eq!(data.slots.len(), 6);
}

#[test]
fn printed_order_is_preserved() {
    let html = page(&[
        row("Sat", "13:00-14:00", "MOCK304"),
        row("Mon", "09:00-10:00", "MOCK301"),
        row("Wed", "10:00-11:00", "MOCK303"),
    ]);
    let data = parse_timetable(&html, NOW).expect("rows parse");
    let codes: Vec<&str> = data.slots.iter().map(|s| s.course_code.as_str()).collect();
    assert_eq!(codes, ["MOCK304", "MOCK301", "MOCK303"]);
}

#[test]
fn missing_or_blank_required_cells_are_drift() {
    let cases = [
        // No day / slot / code at all.
        "<tr data-mock-row=\"timetable\" data-slot=\"09:00-10:00\" data-code=\"MOCK301\">",
        "<tr data-mock-row=\"timetable\" data-day=\"Mon\" data-code=\"MOCK301\">",
        "<tr data-mock-row=\"timetable\" data-day=\"Mon\" data-slot=\"09:00-10:00\">",
        // Blank is absent, not a value.
        "<tr data-mock-row=\"timetable\" data-day=\" \" data-slot=\"09:00-10:00\" data-code=\"MOCK301\">",
        "<tr data-mock-row=\"timetable\" data-day=\"Mon\" data-slot=\" \" data-code=\"MOCK301\">",
        "<tr data-mock-row=\"timetable\" data-day=\"Mon\" data-slot=\"09:00-10:00\" data-code=\" \">",
    ];
    for case in cases {
        let html = format!("<!-- MOCK FIXTURE -->{case}");
        assert!(parse_timetable(&html, NOW).is_err(), "{case} must fail");
    }
}

#[test]
fn control_character_in_course_code_is_drift() {
    // The code keys popup requests and cache paths; a control
    // character makes it an identity no later fetch may use.
    let html = page(&[row("Mon", "09:00-10:00", "MOCK\u{1}301")]);
    assert!(parse_timetable(&html, NOW).is_err());
}

#[test]
fn empty_grid_parses_empty_for_the_cache_guard() {
    // No rows is not a parse error: the page spec is
    // LegitimatelyEmpty (real-check widgets were headers-only) and
    // its is_empty/cache guard decides whether this may replace a
    // good cache.
    let data = parse_timetable("<!-- MOCK FIXTURE --><html><body></body></html>", NOW)
        .expect("empty grid parses");
    assert!(data.slots.is_empty());
    assert_eq!(data.semester, None);
    assert_eq!(data.session, None);
    assert_eq!(data.fetched_at_unix, NOW);
}

#[test]
fn conflicting_semester_page_values_read_as_absent() {
    // Two different semesters on one page: ambiguous identity reads
    // as absent rather than filing slots under the first value.
    let html = format!(
        "<!-- MOCK FIXTURE --><body data-mock-semester=\"Sem 5\" \
         data-mock-semester=\"Sem 6\" data-mock-session=\"2026-27\">{}</body>",
        row("Mon", "09:00-10:00", "MOCK301")
    );
    let data = parse_timetable(&html, NOW).expect("slots still parse");
    assert_eq!(data.semester, None);
    assert_eq!(data.session.as_deref(), Some("2026-27"));
    assert_eq!(data.slots.len(), 1);
}

#[test]
fn headers_only_empty_timetable_is_a_legitimate_state() {
    // An earlier real check found the dashboard Today's/Class
    // widgets headers-only with zero rows, even though a later
    // check found the Class grid filled: a recognised page with
    // no slot rows parses empty — never drift, never invented
    // slots — and the spec treats empty as legitimate (first-fetch
    // stores cleanly; it still never overwrites a non-empty cache,
    // per the cache guard).
    let data = parse_timetable(&page(&[]), NOW).expect("empty timetable parses");
    assert!(data.slots.is_empty());
    assert!(pagespec::TIMETABLE.is_empty(&data));
    assert_eq!(
        pagespec::TIMETABLE.empty_policy,
        EmptyPolicy::LegitimatelyEmpty
    );
}

// ---------------------------------------------------------------------------
// Real dashboard HTML (no mock marker). Verified shape, 22 Dec 2026:
// Class Time Table grid headers [Time | Day | Monday..Saturday],
// seven time-slot rows, course codes in the weekday cells; Today's
// Time Table [Slot | CCode], zero rows. An earlier check found both
// widgets headers-only, so empty is legitimate too. All codes and
// time labels below are invented.
// ---------------------------------------------------------------------------

const GRID_HEADER: &str = "<tr><th>Time</th><th>Day</th><th>Monday</th>\
    <th>Tuesday</th><th>Wednesday</th><th>Thursday</th><th>Friday</th>\
    <th>Saturday</th></tr>";

/// One grid data row: time label, an empty `Day`-column cell, then
/// the Monday–Saturday cells.
fn grid_row(time: &str, codes: [&str; 6]) -> String {
    let cells: String = codes
        .iter()
        .map(|code| format!("<td>{code}</td>"))
        .collect();
    format!("<tr><td>{time}</td><td></td>{cells}</tr>")
}

fn grid_page(rows: &str) -> String {
    format!(
        "<html><body><h3>Class Time Table</h3><table>{GRID_HEADER}{rows}\
         </table></body></html>"
    )
}

#[test]
fn real_grid_seven_rows_parse_one_slot_per_filled_cell() {
    // The verified grid shape: seven time-slot rows, a course code
    // per filled weekday cell. Blank and dash cells are free
    // periods and produce no slot: 42 cells − 7 empty = 35 slots.
    let rows = [
        grid_row(
            "09:00 - 10:00",
            [
                "MOCK101", "MOCK102", "MOCK103", "MOCK104", "MOCK105", "MOCK106",
            ],
        ),
        grid_row(
            "10:00-11:00",
            ["MOCK102", "MOCK101", "MOCK104", "", "MOCK103", "MOCK105"],
        ),
        grid_row(
            "11:00-12:00",
            ["MOCK103", "-", "MOCK101", "MOCK102", "MOCK106", "MOCK104"],
        ),
        grid_row(
            "12:00-13:00",
            ["MOCK104", "MOCK105", "MOCK106", "MOCK101", "", ""],
        ),
        grid_row(
            "13:00-14:00",
            ["MOCK105", "MOCK106", "—", "MOCK103", "MOCK102", "MOCK101"],
        ),
        grid_row(
            "14:00-15:00",
            ["MOCK106", "MOCK103", "MOCK102", "MOCK105", "MOCK104", ""],
        ),
        grid_row(
            "15:00-16:00",
            ["MOCK101", "MOCK104", "MOCK105", "MOCK106", "MOCK102", "--"],
        ),
    ]
    .concat();
    let data = parse_timetable(&grid_page(&rows), NOW).expect("real grid parses");
    assert_eq!(data.slots.len(), 35);
    // Printed order is row-major: the first row is Mon–Sat in order.
    let first_row_days: Vec<Weekday> = data.slots[..6].iter().map(|s| s.weekday).collect();
    assert_eq!(
        first_row_days,
        [
            Weekday::Mon,
            Weekday::Tue,
            Weekday::Wed,
            Weekday::Thu,
            Weekday::Fri,
            Weekday::Sat
        ]
    );
    let first_row_codes: Vec<&str> = data.slots[..6]
        .iter()
        .map(|s| s.course_code.as_str())
        .collect();
    assert_eq!(
        first_row_codes,
        ["MOCK101", "MOCK102", "MOCK103", "MOCK104", "MOCK105", "MOCK106"]
    );
    // Time label verbatim as printed; minutes derived from it.
    assert_eq!(data.slots[0].slot_label, "09:00 - 10:00");
    assert_eq!(data.slots[0].start_min, Some(540));
    assert_eq!(data.slots[0].end_min, Some(600));
    // Per-weekday counts match the filled cells exactly.
    for (day, want) in [
        (Weekday::Mon, 7),
        (Weekday::Tue, 6),
        (Weekday::Wed, 6),
        (Weekday::Thu, 6),
        (Weekday::Fri, 6),
        (Weekday::Sat, 4),
    ] {
        assert_eq!(
            data.slots.iter().filter(|s| s.weekday == day).count(),
            want,
            "{day:?} slot count"
        );
    }
    // Last filled cell in printed order: Friday of the seventh row
    // (its Saturday cell is a dash placeholder).
    let last = data.slots.last().expect("slots present");
    assert_eq!(last.weekday, Weekday::Fri);
    assert_eq!(last.slot_label, "15:00-16:00");
    assert_eq!(last.course_code, "MOCK102");
    // The grid carries code only: name/faculty/room never adopted,
    // and no verified real-HTML term label is guessed.
    for slot in &data.slots {
        assert_eq!(slot.course_name, None);
        assert_eq!(slot.faculty, None);
        assert_eq!(slot.room, None);
    }
    assert_eq!(data.semester, None);
    assert_eq!(data.session, None);
    assert_eq!(data.fetched_at_unix, NOW);
}

#[test]
fn real_empty_dashboard_widgets_parse_empty() {
    // Earlier-check dashboard: Today's [Slot | CCode] and the Class
    // grid print their headers with zero rows, beside other widgets
    // that do carry data. Empty slots is the legitimate parse, and
    // the other widgets' rows are never read as classes.
    let html = format!(
        "<html><body>\
         <div class=\"widget\"><h3>Today's Time Table</h3>\
         <table><thead><tr><th>Slot</th><th>CCode</th></tr></thead>\
         <tbody></tbody></table></div>\
         <div class=\"widget\"><h3>Class Time Table</h3>\
         <table><thead>{GRID_HEADER}</thead><tbody></tbody></table></div>\
         <div class=\"widget\"><h3>Attendance</h3>\
         <table><tr><th>Subject</th><th>Lectures</th><th>%</th></tr>\
         <tr><td>Mock Subject</td><td>30/40</td><td>75</td></tr></table></div>\
         </body></html>"
    );
    let data = parse_timetable(&html, NOW).expect("empty real widgets parse");
    assert!(data.slots.is_empty());
    assert_eq!(data.semester, None);
    assert_eq!(data.session, None);
    assert_eq!(data.fetched_at_unix, NOW);
}

#[test]
fn real_empty_widget_heading_and_no_record_row_parse_empty() {
    // Heading with no table at all (widget body rendered empty).
    let html = "<html><body><div><h3>Class Time Table</h3><div></div></div></body></html>";
    let data = parse_timetable(html, NOW).expect("heading-only widget parses empty");
    assert!(data.slots.is_empty());
    // Grid headers plus the ERP's merged empty-state row.
    let html = grid_page("<tr><td colspan=\"8\">No records found</td></tr>");
    let data = parse_timetable(&html, NOW).expect("no-record grid parses empty");
    assert!(data.slots.is_empty());
    // The one-word heading spelling anchors the same widget.
    let html = "<html><body><h3>Class Timetable</h3></body></html>";
    let data = parse_timetable(html, NOW).expect("class timetable heading parses empty");
    assert!(data.slots.is_empty());
}

#[test]
fn real_grid_without_day_column_parses_the_same() {
    // The `Day` header column carries no slot data; a grid printed
    // without it is the same verified shape.
    let html = "<html><body><h3>Class Time Table</h3><table>\
        <tr><th>Time</th><th>Monday</th><th>Tuesday</th><th>Wednesday</th>\
        <th>Thursday</th><th>Friday</th><th>Saturday</th></tr>\
        <tr><td>09:00-10:00</td><td>MOCK101</td><td></td><td>MOCK103</td>\
        <td></td><td></td><td>MOCK106</td></tr>\
        </table></body></html>";
    let data = parse_timetable(html, NOW).expect("grid without Day column parses");
    assert_eq!(data.slots.len(), 3);
    let days: Vec<Weekday> = data.slots.iter().map(|s| s.weekday).collect();
    assert_eq!(days, [Weekday::Mon, Weekday::Wed, Weekday::Sat]);
    assert_eq!(data.slots[2].course_code, "MOCK106");
}

#[test]
fn real_day_faculty_room_columns_and_today_rows_are_never_adopted() {
    // The `Day`-column cell text and any Faculty/Room columns beside
    // the grid are ignored, never carried; the Today's widget above
    // it (Slot/CCode) is the dashboard parser's grain and its rows
    // are not class slots here.
    let html = "<html><body>\
        <div><h3>Today's Time Table</h3><table>\
        <tr><th>Slot</th><th>CCode</th></tr>\
        <tr><td>09:00-10:00</td><td>TODAY999</td></tr></table></div>\
        <div><h3>Class Time Table</h3><table>\
        <tr><th>Time</th><th>Day</th><th>Monday</th><th>Tuesday</th>\
        <th>Wednesday</th><th>Thursday</th><th>Friday</th><th>Saturday</th>\
        <th>Faculty</th><th>Room</th></tr>\
        <tr><td>09:00-10:00</td><td>Mock Day Text</td><td><span>MOCK</span>101</td>\
        <td>&nbsp;MOCK102&nbsp;</td><td></td><td></td><td></td><td></td>\
        <td>Mock Faculty</td><td>MOCK-101</td></tr>\
        </table></div></body></html>";
    let data = parse_timetable(html, NOW).expect("grid with extra columns parses");
    assert_eq!(data.slots.len(), 2);
    assert_eq!(data.slots[0].weekday, Weekday::Mon);
    assert_eq!(data.slots[0].course_code, "MOCK101");
    assert_eq!(data.slots[1].weekday, Weekday::Tue);
    assert_eq!(data.slots[1].course_code, "MOCK102");
    for slot in &data.slots {
        assert_eq!(slot.course_name, None);
        assert_eq!(slot.faculty, None);
        assert_eq!(slot.room, None);
    }
}

#[test]
fn real_sunday_column_is_drift_never_a_stored_slot() {
    // The real grid has no Sunday column: one printing beside
    // Mon–Sat is drift whether or not a Sunday cell carries a code,
    // and so is Sunday replacing Saturday.
    // Each data row matches its header's width, so the Sunday
    // column is the only possible cause of drift (a width mismatch
    // would fail even if Sunday were silently accepted).
    for (header, data_row) in [
        (
            "<tr><th>Time</th><th>Day</th><th>Monday</th><th>Tuesday</th>\
             <th>Wednesday</th><th>Thursday</th><th>Friday</th><th>Saturday</th>\
             <th>Sunday</th></tr>",
            "<tr><td>09:00-10:00</td><td></td><td>MOCK101</td><td></td>\
             <td></td><td></td><td></td><td></td><td>MOCK107</td></tr>",
        ),
        (
            "<tr><th>Time</th><th>Monday</th><th>Tuesday</th><th>Wednesday</th>\
             <th>Thursday</th><th>Friday</th><th>Sunday</th></tr>",
            "<tr><td>09:00-10:00</td><td>MOCK101</td><td></td><td></td>\
             <td></td><td></td><td>MOCK107</td></tr>",
        ),
    ] {
        for rows in ["", data_row] {
            let html = format!(
                "<html><body><h3>Class Time Table</h3><table>{header}{rows}\
                 </table></body></html>"
            );
            let err = parse_timetable(&html, NOW).expect_err("Sunday column must fail");
            assert!(
                matches!(err, ErpError::UnrecognisedLayout { .. }),
                "{err:?}"
            );
            assert!(err.to_string().contains("Sunday"), "{err}");
        }
    }
    // Saturday, the grid's last column, still parses.
    let data = parse_timetable(
        &grid_page(&grid_row("09:00-10:00", ["", "", "", "", "", "MOCK106"])),
        NOW,
    )
    .expect("Saturday column parses");
    assert_eq!(data.slots.len(), 1);
    assert_eq!(data.slots[0].weekday, Weekday::Sat);
}

#[test]
fn real_partial_or_unverified_table_with_data_rows_is_drift() {
    // A grid missing a weekday column, a duplicated weekday column,
    // weekday columns with no time anchor, and the unverified
    // Day/Slot/Course Code long form (the uncaptured My Time Table
    // shape) must all fail loudly on data rows — never parse empty
    // under the heading and silently drop the rows, and never be
    // parsed by assumption.
    for html in [
        // Missing Saturday.
        "<html><body><h3>Class Time Table</h3><table>\
         <tr><th>Time</th><th>Day</th><th>Monday</th><th>Tuesday</th>\
         <th>Wednesday</th><th>Thursday</th><th>Friday</th></tr>\
         <tr><td>09:00-10:00</td><td></td><td>MOCK101</td><td></td>\
         <td></td><td></td><td></td></tr></table></body></html>",
        // Duplicated Monday.
        "<html><body><h3>Class Time Table</h3><table>\
         <tr><th>Time</th><th>Monday</th><th>Monday</th><th>Tuesday</th>\
         <th>Wednesday</th><th>Thursday</th><th>Friday</th><th>Saturday</th></tr>\
         <tr><td>09:00-10:00</td><td>MOCK101</td><td>MOCK102</td><td></td>\
         <td></td><td></td><td></td><td></td></tr></table></body></html>",
        // No time anchor.
        "<html><body><h3>Class Time Table</h3><table>\
         <tr><th>Day</th><th>Monday</th><th>Tuesday</th><th>Wednesday</th>\
         <th>Thursday</th><th>Friday</th><th>Saturday</th></tr>\
         <tr><td></td><td>MOCK101</td><td></td><td></td><td></td>\
         <td></td><td></td></tr></table></body></html>",
        // Unverified long form.
        "<html><body><h3>Class Time Table</h3><table>\
         <tr><th>Day</th><th>Slot</th><th>Course Code</th></tr>\
         <tr><td>Mon</td><td>09:00-10:00</td><td>MOCK101</td></tr>\
         </table></body></html>",
    ] {
        let err = parse_timetable(html, NOW).expect_err("partial/unverified table must fail");
        assert!(
            matches!(err, ErpError::UnrecognisedLayout { .. }),
            "{html}: {err:?}"
        );
    }
    // The same partial header with no data rows is still the
    // legitimate headers-only empty state.
    let html = "<html><body><h3>Class Time Table</h3><table>\
        <tr><th>Time</th><th>Monday</th><th>Tuesday</th><th>Wednesday</th>\
        <th>Thursday</th><th>Friday</th></tr></table></body></html>";
    let data = parse_timetable(html, NOW).expect("headers-only partial grid parses empty");
    assert!(data.slots.is_empty());
}

#[test]
fn real_grid_blank_cells_free_rows_and_missing_time() {
    // A printed time row with no class in any weekday cell carries
    // no slot; blank/dash cells beside filled ones are skipped.
    let rows = format!(
        "{}{}",
        grid_row("09:00-10:00", ["", "-", "—", "--", "", ""]),
        grid_row("10:00-11:00", ["MOCK101", "", "", "", "", ""])
    );
    let data = parse_timetable(&grid_page(&rows), NOW).expect("free row parses");
    assert_eq!(data.slots.len(), 1);
    assert_eq!(data.slots[0].slot_label, "10:00-11:00");
    // Codes with no time label cannot be placed in the grid: drift,
    // never a slot with an invented label.
    let rows = grid_row("", ["MOCK101", "", "", "", "", ""]);
    assert!(parse_timetable(&grid_page(&rows), NOW).is_err());
    // A control character in a grid course code is drift, as in the
    // mock path: the code keys cache paths and joins.
    let rows = grid_row("09:00-10:00", ["MOCK\u{1}101", "", "", "", "", ""]);
    assert!(parse_timetable(&grid_page(&rows), NOW).is_err());
}

#[test]
fn real_grid_duplicate_rows_collapse_conflicting_one_is_drift() {
    // Double-printed grid row: each cell collapses to one slot.
    let row = grid_row("09:00-10:00", ["MOCK101", "MOCK102", "", "", "", ""]);
    let data = parse_timetable(&grid_page(&format!("{row}{row}")), NOW)
        .expect("agreeing duplicate grid row parses");
    assert_eq!(data.slots.len(), 2);
    // Same time row reprinted with a different Monday code: one
    // cell cannot hold both, never first/last-wins.
    let conflicting = grid_row("09:00-10:00", ["MOCK999", "MOCK102", "", "", "", ""]);
    assert!(parse_timetable(&grid_page(&format!("{row}{conflicting}")), NOW).is_err());
}

#[test]
fn real_page_without_class_widget_anchor_is_drift() {
    // Empty is legitimate only from the recognised widget: a login
    // bounce, a maintenance page, or the Today's widget alone must
    // never parse as an empty timetable.
    for html in [
        "",
        "<html><body><form>Username Password Captcha Login</form></body></html>",
        "<html><body>ERP under maintenance. Please try later.</body></html>",
        // Today's widget with rows but no Class widget anywhere.
        "<html><body><h3>Today's Time Table</h3><table>\
         <tr><th>Slot</th><th>CCode</th></tr>\
         <tr><td>09:00-10:00</td><td>MOCK101</td></tr></table></body></html>",
        // The heading quoted in a comment or script is not a widget.
        "<html><body><!-- Class Time Table --><p>Login</p></body></html>",
        "<html><body><script>var w = 'Class Time Table';</script><p>Login</p></body></html>",
    ] {
        let err = parse_timetable(html, NOW).expect_err("anchor-less page must fail");
        assert!(
            matches!(err, ErpError::UnrecognisedLayout { .. }),
            "{html}: {err:?}"
        );
    }
}

#[test]
fn real_grid_colspan_cells_keep_weekday_alignment() {
    // A merged cell occupies every column it spans: the code in a
    // Monday–Tuesday merged cell is both days' class, and the
    // Wednesday cell after it must still land on Wednesday — a
    // scanner counting raw cells would shift it to Tuesday.
    let rows = "<tr><td>09:00-10:00</td><td></td>\
                <td colspan=\"2\">MOCK101</td><td>MOCK103</td>\
                <td></td><td></td><td></td></tr>\
                <tr><td>10:00-11:00</td><td></td>\
                <td colspan=\"2\"></td><td>MOCK203</td>\
                <td></td><td colspan=\"2\">MOCK206</td></tr>";
    let data = parse_timetable(&grid_page(rows), NOW).expect("colspan grid parses");
    let placed: Vec<(Weekday, &str, &str)> = data
        .slots
        .iter()
        .map(|s| (s.weekday, s.slot_label.as_str(), s.course_code.as_str()))
        .collect();
    assert_eq!(
        placed,
        [
            (Weekday::Mon, "09:00-10:00", "MOCK101"),
            (Weekday::Tue, "09:00-10:00", "MOCK101"),
            (Weekday::Wed, "09:00-10:00", "MOCK103"),
            // Blank merged Monday–Tuesday: free, Wednesday unshifted;
            // merged Friday–Saturday code lands on both days.
            (Weekday::Wed, "10:00-11:00", "MOCK203"),
            (Weekday::Fri, "10:00-11:00", "MOCK206"),
            (Weekday::Sat, "10:00-11:00", "MOCK206"),
        ]
    );

    // A spanned header cell shifts the weekday columns with it:
    // data cells are read at the expanded positions.
    let html = "<html><body><h3>Class Time Table</h3><table>\
        <tr><th colspan=\"2\">Time</th><th>Monday</th><th>Tuesday</th>\
        <th>Wednesday</th><th>Thursday</th><th>Friday</th><th>Saturday</th></tr>\
        <tr><td>09:00-10:00</td><td></td><td></td><td>MOCK102</td>\
        <td></td><td></td><td></td><td>MOCK106</td></tr>\
        </table></body></html>";
    let data = parse_timetable(html, NOW).expect("colspan header grid parses");
    let days: Vec<Weekday> = data.slots.iter().map(|s| s.weekday).collect();
    assert_eq!(days, [Weekday::Tue, Weekday::Sat]);
    assert_eq!(data.slots[0].slot_label, "09:00-10:00");
    assert_eq!(data.slots[1].course_code, "MOCK106");

    // A merged footer/message row spanning the whole grid is
    // navigation, never six classes named by the footer text.
    let rows = format!(
        "{}<tr><td colspan=\"8\">Page 1 of 2</td></tr>",
        grid_row("09:00-10:00", ["MOCK101", "", "", "", "", ""])
    );
    let data = parse_timetable(&grid_page(&rows), NOW).expect("footer row parses");
    assert_eq!(data.slots.len(), 1);
    assert_eq!(data.slots[0].course_code, "MOCK101");
}
