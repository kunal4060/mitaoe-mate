//! Exam Time Table parser tests (real-shape HTML tables + mock fallback).
//!
//! Real headers captured 22 Dec 2026
//! (docs/REAL-STRUCTURE-ANALYSIS-22DEC.md): exactly [Exam Date |
//! Slot | CCode | Course | Semester | Regular / Backlog], rows
//! Sem III Regular; menu exam pages' shape was not captured and is
//! not guessed. Fixtures are invented values under the exact real
//! headers; guessed synonym headers must NOT anchor. The MOCK
//! fixture format remains as fallback, pinned at the end.

use erp_proto::error::ErpError;
use erp_proto::parsers::exam_schedule::parse_exam_schedule;
use erp_proto::types::ExamRegistrationKind;

const NOW: u64 = 1_800_000_000;

const HEADER: &str = "<tr><th>Exam Date</th><th>Slot</th><th>CCode</th><th>Course</th>\
                      <th>Semester</th><th>Regular / Backlog</th></tr>";

fn page(rows: &str) -> String {
    format!(
        "<html><body><div class=\"widget\"><h3>Exam Time Table</h3>\
         <table class=\"grid\"><thead>{HEADER}</thead><tbody>{rows}</tbody></table>\
         </div></body></html>"
    )
}

fn row() -> String {
    "<tr><td>2027-05-03</td><td>10:00-13:00</td><td>EXM301</td>\
     <td>Invented Data Structures</td><td>III</td><td>Regular</td></tr>"
        .to_string()
}

fn assert_layout<T: std::fmt::Debug>(result: Result<T, ErpError>) {
    assert_layout_ctx(result, "");
}

fn assert_layout_ctx<T: std::fmt::Debug>(result: Result<T, ErpError>, ctx: &str) {
    match result {
        Err(ErpError::UnrecognisedLayout { page, detail }) => {
            assert_eq!(page, "exam_schedule", "layout error must name the page");
            assert!(!detail.is_empty(), "layout error must say what drifted");
        }
        other => panic!("expected UnrecognisedLayout for exam_schedule {ctx}, got {other:?}"),
    }
}

#[test]
fn full_row_maps_every_verified_column() {
    let data = parse_exam_schedule(&page(&row()), NOW).expect("full row parses");
    // Page-level semester is not invented from the rows.
    assert_eq!(data.semester, None);
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.exams.len(), 1);
    let exam = &data.exams[0];
    assert_eq!(exam.date, "2027-05-03");
    assert_eq!(exam.slot_label, "10:00-13:00");
    assert_eq!(exam.start_min, Some(10 * 60));
    assert_eq!(exam.end_min, Some(13 * 60));
    assert_eq!(exam.course_code, "EXM301");
    assert_eq!(
        exam.course_name.as_deref(),
        Some("Invented Data Structures")
    );
    assert_eq!(exam.semester.as_deref(), Some("III"));
    assert_eq!(exam.registration_kind, ExamRegistrationKind::Regular);
}

#[test]
fn exact_real_headers_anchor_in_any_order_extra_columns_ignored() {
    // Reordered exact headers, an extra Sr. No. column, and <td>
    // header cells map by header text, not fixed position.
    for (header, cells, code, date, slot, name, kind) in [
        (
            "<tr><th>Sr. No.</th><th>Regular / Backlog</th><th>CCode</th><th>Slot</th>\
             <th>Course</th><th>Semester</th><th>Exam Date</th></tr>",
            "<tr><td>1</td><td>Backlog</td><td>EXM301</td><td>Slot 1</td>\
             <td>Invented DS</td><td>III</td><td>2027-05-03</td></tr>",
            "EXM301",
            "2027-05-03",
            "Slot 1",
            "Invented DS",
            ExamRegistrationKind::Backlog,
        ),
        (
            "<tr><td>Exam Date</td><td>Slot</td><td>CCode</td><td>Course</td>\
             <td>Semester</td><td>Regular / Backlog</td></tr>",
            "<tr><td>2027-05-05</td><td>Slot 2</td><td>EXM303</td>\
             <td>Invented OS</td><td>III</td><td>Regular</td></tr>",
            "EXM303",
            "2027-05-05",
            "Slot 2",
            "Invented OS",
            ExamRegistrationKind::Regular,
        ),
    ] {
        let html = format!("<table>{header}{cells}</table>");
        let data = parse_exam_schedule(&html, NOW).expect("exact header parses");
        assert_eq!(data.exams.len(), 1, "header {header}");
        // Exact values, not prefixes: a column swap between the two
        // shapes must fail here, not pass on a shared prefix.
        assert_eq!(data.exams[0].course_code, code, "header {header}");
        assert_eq!(data.exams[0].date, date, "header {header}");
        assert_eq!(data.exams[0].slot_label, slot, "header {header}");
        assert_eq!(data.exams[0].course_name.as_deref(), Some(name));
        assert_eq!(data.exams[0].registration_kind, kind);
        assert_eq!(data.exams[0].semester.as_deref(), Some("III"));
    }
}

#[test]
fn guessed_synonym_headers_do_not_anchor() {
    // Only the captured headers anchor: each synonym substitution
    // makes it some other table, and with no mock marker the body
    // is unrecognised — never a schedule read off guessed columns.
    for (real, synonym) in [
        ("Exam Date", "Date"),
        ("Slot", "Time"),
        ("Slot", "Exam Slot"),
        ("CCode", "Course Code"),
        ("CCode", "Subject Code"),
        ("CCode", "Code"),
        ("Course", "Course Name"),
        ("Course", "Subject"),
        ("Semester", "Sem"),
        ("Regular / Backlog", "Exam Type"),
        ("Regular / Backlog", "Type"),
        ("Regular / Backlog", "Reg/Backlog"),
    ] {
        let header = HEADER.replacen(real, synonym, 1);
        let html = format!("<table>{header}{}</table>", row());
        assert_layout_ctx(
            parse_exam_schedule(&html, NOW),
            &format!("synonym header {synonym:?} must not anchor"),
        );
    }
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
        let html = page(&row().replace("<td>Regular</td>", &format!("<td>{label}</td>")));
        let data = parse_exam_schedule(&html, NOW).expect("kind label parses");
        assert_eq!(data.exams[0].registration_kind, expected, "label {label:?}");
    }
}

#[test]
fn each_required_column_blank_or_missing_is_drift() {
    // Exam Date, Slot, CCode and Regular / Backlog are required: blank or
    // absent cell must fail the page, never default/invent a value
    // (in particular never Other("") for a missing kind).
    for cell in [
        "<td>2027-05-03</td>",
        "<td>10:00-13:00</td>",
        "<td>EXM301</td>",
        "<td>Regular</td>",
    ] {
        let blank = page(&row().replace(cell, "<td>   </td>"));
        assert_layout_ctx(
            parse_exam_schedule(&blank, NOW),
            &format!("blank {cell} must be drift"),
        );
    }
    // Row shorter than the header: the trailing kind cell is absent.
    let short = page(
        "<tr><td>2027-05-03</td><td>Slot 1</td><td>EXM301</td>\
         <td>Invented DS</td><td>III</td></tr>",
    );
    assert_layout(parse_exam_schedule(&short, NOW));
}

#[test]
fn table_without_a_required_header_is_not_the_exam_table() {
    // Date/Slot/CCode but no Regular/Backlog column: not anchored,
    // and with no mock marker either the body is unrecognised —
    // never a schedule with an invented kind.
    let html = "<table><tr><th>Exam Date</th><th>Slot</th><th>CCode</th></tr>\
                <tr><td>2027-05-03</td><td>Slot 1</td><td>EXM301</td></tr></table>";
    assert_layout(parse_exam_schedule(html, NOW));
    // A repeated required column is ambiguous, hence drift.
    let html = "<table><tr><th>Exam Date</th><th>Exam Date</th><th>Slot</th><th>CCode</th>\
                <th>Course</th><th>Semester</th><th>Regular / Backlog</th></tr>\
                <tr><td>2027-05-03</td><td>2027-05-03</td><td>Slot 1</td>\
                <td>EXM301</td><td>Invented DS</td><td>III</td><td>Regular</td></tr></table>";
    assert_layout(parse_exam_schedule(html, NOW));
}

#[test]
fn missing_course_or_semester_header_is_not_the_exam_table() {
    // All six captured headers must print: Course/Semester columns
    // absent from the header means some other table (or an
    // uncaptured menu page shape) — drift, never a partial anchor.
    for header in [
        "<tr><th>Exam Date</th><th>Slot</th><th>CCode</th>\
         <th>Semester</th><th>Regular / Backlog</th></tr>",
        "<tr><th>Exam Date</th><th>Slot</th><th>CCode</th>\
         <th>Course</th><th>Regular / Backlog</th></tr>",
    ] {
        let html = format!(
            "<table>{header}<tr><td>2027-05-03</td><td>Slot 2</td><td>EXM301</td>\
             <td>Invented DS</td><td>Regular</td></tr></table>"
        );
        assert_layout_ctx(parse_exam_schedule(&html, NOW), &format!("header {header}"));
    }
    // Columns printed but blank in the row: None, not "" and not a guess.
    let html = page(
        "<tr><td>2027-05-03</td><td>Slot 2</td><td>EXM301</td><td>  </td>\
         <td>&nbsp;</td><td>Regular</td></tr>",
    );
    let data = parse_exam_schedule(&html, NOW).expect("blank optionals parse");
    assert_eq!(data.exams[0].course_name, None);
    assert_eq!(data.exams[0].semester, None);
}

#[test]
fn empty_schedule_is_ok_but_unrecognised_layout_fails() {
    // Header present, zero data rows: a legitimately empty timetable.
    let data = parse_exam_schedule(&page(""), NOW).expect("empty schedule parses");
    assert!(data.exams.is_empty());
    assert_eq!(data.fetched_at_unix, NOW);
    // The spanning exact empty-state row is the same empty state.
    let data = parse_exam_schedule(
        &page("<tr><td colspan=\"6\">No records to display</td></tr>"),
        NOW,
    )
    .expect("no-records row parses as empty");
    assert!(data.exams.is_empty());

    // No exam header and no mock marker (login bounce / drift):
    // failure, never silently an empty schedule.
    assert_layout(parse_exam_schedule(
        "<html><body><form>Username Password Captcha Login</form></body></html>",
        NOW,
    ));
    assert_layout(parse_exam_schedule("", NOW));
}

#[test]
fn one_drifted_row_fails_whole_page_no_partial_schedule() {
    let bad = "<tr><td>2027-05-04</td><td>10:00-13:00</td><td></td>\
               <td>Invented DS</td><td>III</td><td>Regular</td></tr>";
    let html = page(&format!("{}{bad}", row()));
    assert_layout(parse_exam_schedule(&html, NOW));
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
        let html = page(&row().replace("<td>10:00-13:00</td>", &format!("<td>{slot}</td>")));
        let data = parse_exam_schedule(&html, NOW).expect("slot label parses");
        // Verbatim label always kept; minutes only when derivable.
        assert_eq!(data.exams[0].slot_label, slot);
        assert_eq!(data.exams[0].start_min, start, "slot {slot:?}");
        assert_eq!(data.exams[0].end_min, end, "slot {slot:?}");
    }
}

#[test]
fn rendered_cell_text_is_decoded_and_collapsed_verbatim_otherwise() {
    // Inline markup, entities and padding render away; the date text
    // itself is carried raw (no reformat/invention).
    let html = page(
        "<tr><td> 03-May-2027 </td><td><span>Slot</span> 1</td>\
         <td><a href=\"#\">EXM301</a></td>\
         <td>Invented&nbsp;DS &amp; Algorithms</td><td> III </td>\
         <td>Regular</td></tr>",
    );
    let data = parse_exam_schedule(&html, NOW).expect("rendered row parses");
    let exam = &data.exams[0];
    assert_eq!(exam.date, "03-May-2027");
    assert_eq!(exam.slot_label, "Slot 1");
    assert_eq!(exam.course_code, "EXM301");
    assert_eq!(
        exam.course_name.as_deref(),
        Some("Invented DS & Algorithms")
    );
    assert_eq!(exam.semester.as_deref(), Some("III"));
}

#[test]
fn row_order_preserved_and_duplicates_not_merged() {
    // ERP order is kept (no date sorting invented by the parser) and
    // identical rows are carried as printed, not silently deduped.
    let later = row().replace("2027-05-03", "2027-05-10");
    let earlier = row();
    let html = page(&format!("{later}{earlier}{earlier}"));
    let data = parse_exam_schedule(&html, NOW).expect("rows parse");
    let dates: Vec<&str> = data.exams.iter().map(|e| e.date.as_str()).collect();
    assert_eq!(dates, ["2027-05-10", "2027-05-03", "2027-05-03"]);
}

#[test]
fn other_tables_comments_and_scripts_are_not_exams() {
    // Dashboard shape: other widgets' tables before/after, a
    // commented-out exam table and a scripted one must not leak in.
    let html = format!(
        "<html><body>\
         <table><tr><th>Company</th><th>Date</th><th>Salary</th></tr>\
         <tr><td>Invented Co</td><td>2027-05-03</td><td>1</td></tr></table>\
         <!-- <table>{HEADER}<tr><td>2027-05-03</td><td>Slot 1</td><td>FAKE101</td>\
         <td>Fake</td><td>III</td><td>Regular</td></tr></table> -->\
         <script>var t = \"<table>{HEADER}</table>\";</script>\
         <table>{HEADER}{}</table>\
         <table><tr><th>Holiday</th><th>Date</th></tr>\
         <tr><td>Invented Day</td><td>2027-05-06</td></tr></table>\
         </body></html>",
        row()
    );
    let data = parse_exam_schedule(&html, NOW).expect("dashboard shape parses");
    assert_eq!(data.exams.len(), 1);
    assert_eq!(data.exams[0].course_code, "EXM301");
}

#[test]
fn repeated_header_row_mid_table_is_skipped_not_an_exam() {
    let html = page(&format!(
        "{}{HEADER}{}",
        row(),
        row().replace("EXM301", "EXM302")
    ));
    let data = parse_exam_schedule(&html, NOW).expect("rows parse");
    let codes: Vec<&str> = data.exams.iter().map(|e| e.course_code.as_str()).collect();
    assert_eq!(codes, ["EXM301", "EXM302"]);
}

#[test]
fn control_characters_in_course_code_are_drift() {
    // CCode is an identity field; a control character in it must fail
    // rather than be stored under an unusable identity.
    let html = page(&row().replace("EXM301", "EXM\u{7}301"));
    assert_layout(parse_exam_schedule(&html, NOW));
    let html = page(&row().replace("EXM301", "EXM&#7;301"));
    assert_layout(parse_exam_schedule(&html, NOW));
}

#[test]
fn mock_fixture_fallback_still_parses() {
    // No real header anywhere: the invented MOCK format (fixtures/)
    // keeps working, page semester included.
    let html = "<!-- MOCK FIXTURE --><html><body data-mock-semester=\"Sem 5\"><table>\
                <tr data-mock-row=\"exam\" data-date=\"2027-05-03\" data-slot=\"10:00-13:00\" \
                data-code=\"MOCK301\" data-course=\"Mock Data Structures\" \
                data-semester=\"Sem 5\" data-regular-backlog=\"Regular\"></tr>\
                </table></body></html>";
    let data = parse_exam_schedule(html, NOW).expect("mock fallback parses");
    assert_eq!(data.semester.as_deref(), Some("Sem 5"));
    assert_eq!(data.exams.len(), 1);
    assert_eq!(data.exams[0].course_code, "MOCK301");
    // Marker-only body is the mock empty state, not a failure.
    let data = parse_exam_schedule("<!-- MOCK FIXTURE -->", NOW).expect("mock empty parses");
    assert!(data.exams.is_empty());
}

#[test]
fn real_table_wins_over_mock_rows_in_same_body() {
    // A body carrying both shapes is a real page: mock rows must not
    // mask or merge into the header-anchored extraction.
    let html = format!(
        "<!-- MOCK FIXTURE --><tr data-mock-row=\"exam\" data-date=\"2027-05-03\" \
         data-slot=\"Slot 1\" data-code=\"MOCK999\" data-regular-backlog=\"Regular\"></tr>{}",
        page(&row())
    );
    let data = parse_exam_schedule(&html, NOW).expect("real table parses");
    assert_eq!(data.exams.len(), 1);
    assert_eq!(data.exams[0].course_code, "EXM301");
}
