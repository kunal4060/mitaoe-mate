//! Timetable parser contract tests (docs/ERP-DATA-LAYER.md):
//! Class Time Table is a Mon–Sat grid of slot + course code only —
//! no faculty, no room, no course name in the ERP — and slot labels
//! are kept verbatim with start/end minutes derived only when the
//! label is a time range. All values are invented MOCK data.

use erp_proto::error::ErpError;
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
    // ExpectedNonEmpty and its is_empty/cache guard decides
    // whether this may replace a good cache.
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
