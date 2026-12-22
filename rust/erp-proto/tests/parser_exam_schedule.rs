//! Exam Time Table parser tests (mock fixture format).
//!
//! Recon-verified columns (docs/ERP-DATA-LAYER.md): Date, Slot, CCode,
//! Course, Semester, Regular/Backlog. No venue/seat on this widget.
//! All values below are invented mock data; no real exam dates.

use erp_proto::parsers::exam_schedule::parse_exam_schedule;
use erp_proto::types::ExamRegistrationKind;

const NOW: u64 = 1_800_000_000;

/// One complete exam row; tests remove/blank single attributes from it.
fn page(rows: &str) -> String {
    format!(
        "<!-- MOCK FIXTURE --><html><body data-mock-semester=\"Sem 5\"><table>{rows}</table></body></html>"
    )
}

fn row(extra: &str) -> String {
    format!(
        "<tr data-mock-row=\"exam\" data-date=\"2027-05-03\" data-slot=\"10:00-13:00\" \
         data-code=\"MOCK301\" data-course=\"Mock Data Structures\" data-semester=\"Sem 5\" \
         data-regular-backlog=\"Regular\" {extra}></tr>"
    )
}

#[test]
fn full_row_maps_every_verified_column() {
    let data = parse_exam_schedule(&page(&row("")), NOW).expect("full row parses");
    assert_eq!(data.semester.as_deref(), Some("Sem 5"));
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.exams.len(), 1);
    let exam = &data.exams[0];
    assert_eq!(exam.date, "2027-05-03");
    assert_eq!(exam.slot_label, "10:00-13:00");
    assert_eq!(exam.start_min, Some(10 * 60));
    assert_eq!(exam.end_min, Some(13 * 60));
    assert_eq!(exam.course_code, "MOCK301");
    assert_eq!(exam.course_name.as_deref(), Some("Mock Data Structures"));
    assert_eq!(exam.semester.as_deref(), Some("Sem 5"));
    assert_eq!(exam.registration_kind, ExamRegistrationKind::Regular);
}

#[test]
fn backlog_and_kind_label_normalisation() {
    for (label, expected) in [
        ("Backlog", ExamRegistrationKind::Backlog),
        (" backlog ", ExamRegistrationKind::Backlog),
        ("REGULAR", ExamRegistrationKind::Regular),
        // A printed label the app does not recognise is kept verbatim
        // (trimmed), never coerced to Regular/Backlog.
        (
            " Improvement ",
            ExamRegistrationKind::Other("Improvement".to_string()),
        ),
    ] {
        let html = page(&row("").replace(
            "data-regular-backlog=\"Regular\"",
            &format!("data-regular-backlog=\"{label}\""),
        ));
        let data = parse_exam_schedule(&html, NOW).expect("kind label parses");
        assert_eq!(data.exams[0].registration_kind, expected, "label {label:?}");
    }
}

#[test]
fn each_required_column_missing_or_blank_is_drift() {
    // Date, Slot, CCode and Regular/Backlog are required: absent or
    // whitespace-only must fail the page, never default/invent a value
    // (in particular never Other("") for a missing kind).
    for attr in [
        "data-date=\"2027-05-03\"",
        "data-slot=\"10:00-13:00\"",
        "data-code=\"MOCK301\"",
        "data-regular-backlog=\"Regular\"",
    ] {
        let missing = page(&row("").replace(attr, ""));
        assert!(
            parse_exam_schedule(&missing, NOW).is_err(),
            "missing {attr} must be drift"
        );
        let key = attr.split('=').next().expect("attr key");
        let blank = page(&row("").replace(attr, &format!("{key}=\"   \"")));
        assert!(
            parse_exam_schedule(&blank, NOW).is_err(),
            "blank {attr} must be drift"
        );
    }
}

#[test]
fn absent_optional_columns_are_none_never_invented() {
    // Course and per-row Semester are Option fields: absent or blank
    // reads as None ("ERP didn't show it"), not "" and not a guess
    // copied from the page semester.
    let html = page(
        "<tr data-mock-row=\"exam\" data-date=\"2027-05-03\" data-slot=\"Slot 2\" \
         data-code=\"MOCK301\" data-course=\"  \" data-regular-backlog=\"Regular\"></tr>",
    );
    let data = parse_exam_schedule(&html, NOW).expect("row without optionals parses");
    assert_eq!(data.exams[0].course_name, None);
    assert_eq!(data.exams[0].semester, None);
    // Page semester is still reported separately, not merged into rows.
    assert_eq!(data.semester.as_deref(), Some("Sem 5"));
}

#[test]
fn absent_page_semester_is_none() {
    let html = format!("<!-- MOCK FIXTURE --><table>{}</table>", row(""));
    let data = parse_exam_schedule(&html, NOW).expect("no page semester parses");
    assert_eq!(data.semester, None);
    assert_eq!(data.exams.len(), 1);
}

#[test]
fn empty_schedule_is_ok_but_unrecognised_layout_fails() {
    // Marker present, zero exam rows: a legitimately empty timetable
    // (no exams scheduled yet), distinct from a layout failure.
    let data = parse_exam_schedule(&page(""), NOW).expect("empty schedule parses");
    assert!(data.exams.is_empty());
    assert_eq!(data.fetched_at_unix, NOW);

    // No mock marker = unrecognised (real/drifted) layout: failure,
    // never silently an empty schedule.
    assert!(parse_exam_schedule("<html><body></body></html>", NOW).is_err());
    assert!(parse_exam_schedule("", NOW).is_err());
}

#[test]
fn one_drifted_row_fails_whole_page_no_partial_schedule() {
    let bad = "<tr data-mock-row=\"exam\" data-date=\"2027-05-04\" \
               data-slot=\"10:00-13:00\" data-regular-backlog=\"Regular\"></tr>";
    let html = page(&format!("{}{bad}", row("")));
    assert!(parse_exam_schedule(&html, NOW).is_err());
}

#[test]
fn slot_minutes_derived_only_from_a_real_time_range() {
    for (slot, start, end) in [
        ("09:00 - 12:00", Some(9 * 60), Some(12 * 60)),
        ("09:00\u{2013}12:00", Some(9 * 60), Some(12 * 60)), // en dash
        ("Slot 2", None, None),                              // named slot
        ("13:00-10:00", None, None),                         // reversed
        ("10:00-10:00", None, None),                         // zero length
        ("25:00-26:00", None, None),                         // not a time
        ("10:00", None, None),                               // single time
    ] {
        let html = page(&row("").replace(
            "data-slot=\"10:00-13:00\"",
            &format!("data-slot=\"{slot}\""),
        ));
        let data = parse_exam_schedule(&html, NOW).expect("slot label parses");
        // Verbatim label always kept; minutes only when derivable.
        assert_eq!(data.exams[0].slot_label, slot);
        assert_eq!(data.exams[0].start_min, start, "slot {slot:?}");
        assert_eq!(data.exams[0].end_min, end, "slot {slot:?}");
    }
}

#[test]
fn date_and_values_kept_verbatim_trimmed() {
    // Non-ISO date text is carried raw (convention: ISO when parseable,
    // else raw ERP text) — the parser must not invent/reformat a date.
    let html = page(
        "<tr data-mock-row=\"exam\" data-date=\" 03-May-2027 \" data-slot=\" Slot 1 \" \
         data-code=\" MOCK301 \" data-course=\" Mock DS \" data-semester=\" Sem 5 \" \
         data-regular-backlog=\"Regular\"></tr>",
    );
    let data = parse_exam_schedule(&html, NOW).expect("verbatim row parses");
    let exam = &data.exams[0];
    assert_eq!(exam.date, "03-May-2027");
    assert_eq!(exam.slot_label, "Slot 1");
    assert_eq!(exam.course_code, "MOCK301");
    assert_eq!(exam.course_name.as_deref(), Some("Mock DS"));
    assert_eq!(exam.semester.as_deref(), Some("Sem 5"));
}

#[test]
fn row_order_preserved_and_duplicates_not_merged() {
    // ERP order is kept (no date sorting invented by the parser) and
    // identical rows are carried as printed, not silently deduped.
    let later = row("").replace("2027-05-03", "2027-05-10");
    let earlier = row("");
    let html = page(&format!("{later}{earlier}{earlier}"));
    let data = parse_exam_schedule(&html, NOW).expect("rows parse");
    let dates: Vec<&str> = data.exams.iter().map(|e| e.date.as_str()).collect();
    assert_eq!(dates, ["2027-05-10", "2027-05-03", "2027-05-03"]);
}

#[test]
fn other_row_kinds_and_commented_rows_are_not_exams() {
    let html = page(&format!(
        "<tr data-mock-row=\"holiday\" data-date=\"2027-05-03\" data-title=\"Mock\"></tr>\
         <!-- <tr data-mock-row=\"exam\" data-date=\"2027-05-03\" data-slot=\"Slot 1\" \
         data-code=\"FAKE101\" data-regular-backlog=\"Regular\"></tr> -->{}",
        row("")
    ));
    let data = parse_exam_schedule(&html, NOW).expect("page parses");
    assert_eq!(data.exams.len(), 1);
    assert_eq!(data.exams[0].course_code, "MOCK301");
}

#[test]
fn control_characters_in_course_code_are_drift() {
    // CCode is an identity field; a control character in it must fail
    // rather than be stored under an unusable identity.
    let html = page(&row("").replace("MOCK301", "MOCK\u{7}301"));
    assert!(parse_exam_schedule(&html, NOW).is_err());
}

#[test]
fn duplicate_attribute_on_a_row_is_drift_not_first_wins() {
    let html = page(&row("data-code=\"MOCK302\""));
    assert!(parse_exam_schedule(&html, NOW).is_err());
}
