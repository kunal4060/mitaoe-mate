//! Mentor-Mentee tab parser (`parsers::mentor`): last of the 11 real
//! Student Complete Detail tabs (22 Dec 2026 check), populated
//! columns unverified, so generic sections verbatim and `mentor_name`
//! lifted only from a plainly labelled field (docs/ERP-DATA-LAYER.md,
//! `mentor` page). Blank values are absent, conflicting duplicates are
//! ambiguous identity (withheld, never first-wins), and section drift
//! fails loudly naming the `mentor` page — not the shared
//! student-detail helper.
//!
//! Real-shape bodies anchor on the Mentor-Mentee tab label and read
//! label/value blocks only inside its pane (the other 10 Complete
//! Detail tabs in the same body never leak in); the real empty pane
//! (Session combobox, Counselling/Attendance headings, legend, no
//! data table) parses to empty sections with no invented mentor
//! name. The mock fixture format is the fallback. Every name/value
//! below is invented.

use erp_proto::error::ErpError;
use erp_proto::parsers::mentor::{self, parse_mentor};

const NOW: u64 = 1_767_225_600; // fixed stamp; parsers never read a clock
const MARKER: &str = "<!-- MOCK FIXTURE -->";

fn section(title: &str, fields: &str) -> String {
    format!(
        "<div data-mock-row=\"mentor-section\" data-title=\"{title}\" \
         data-fields=\"{fields}\"></div>"
    )
}

fn assert_mentor_layout<T: std::fmt::Debug>(result: Result<T, ErpError>) {
    match result {
        Err(ErpError::UnrecognisedLayout { page, detail }) => {
            assert_eq!(page, "mentor", "drift must name the mentor page");
            assert!(!detail.is_empty(), "drift must say what drifted");
        }
        other => panic!("expected mentor layout drift, got {other:?}"),
    }
}

#[test]
fn page_name_and_fetched_at_pass_through() {
    assert_eq!(mentor::PAGE, "mentor");
    let html = format!(
        "{MARKER}{}",
        section(
            "Mentor-Mentee",
            "Mentor Name=Prof. Mock;Department=Mock Dept"
        )
    );
    let data = parse_mentor(&html, NOW).expect("mentor parses");
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.mentor_name.as_deref(), Some("Prof. Mock"));
    // Sections stay verbatim: title and every field, in order.
    assert_eq!(data.sections.len(), 1);
    assert_eq!(data.sections[0].title, "Mentor-Mentee");
    let fields: Vec<(&str, &str)> = data.sections[0]
        .fields
        .iter()
        .map(|f| (f.label.as_str(), f.value.as_str()))
        .collect();
    assert_eq!(
        fields,
        [("Mentor Name", "Prof. Mock"), ("Department", "Mock Dept")]
    );
}

#[test]
fn marker_only_page_is_empty_not_drift() {
    let data = parse_mentor(MARKER, NOW).expect("empty mentor page parses");
    assert_eq!(data.mentor_name, None);
    assert!(data.sections.is_empty());
}

#[test]
fn explicit_mentor_name_beats_bare_mentor_anywhere() {
    // Bare "Mentor" first (may name a role/department), explicit later.
    let html = format!(
        "{MARKER}{}{}",
        section("A", "Mentor=Mock Department"),
        section("B", "Mentor Name=Prof. Mock")
    );
    let data = parse_mentor(&html, NOW).expect("mentor parses");
    assert_eq!(data.mentor_name.as_deref(), Some("Prof. Mock"));

    // Explicit first, bare later: still the explicit name.
    let html = format!(
        "{MARKER}{}{}",
        section("A", "Mentor Name=Prof. Mock"),
        section("B", "Mentor=Mock Department")
    );
    let data = parse_mentor(&html, NOW).expect("mentor parses");
    assert_eq!(data.mentor_name.as_deref(), Some("Prof. Mock"));

    // A conflict among bare "Mentor" values is irrelevant once an
    // explicit "Mentor Name" exists.
    let html = format!(
        "{MARKER}{}{}",
        section("A", "Mentor Name=Prof. Mock;Mentor=Dept One"),
        section("B", "Mentor=Dept Two")
    );
    let data = parse_mentor(&html, NOW).expect("mentor parses");
    assert_eq!(data.mentor_name.as_deref(), Some("Prof. Mock"));
}

#[test]
fn blank_values_are_absent_never_some_empty() {
    // Blank explicit name must not shadow a real name later.
    let html = format!(
        "{MARKER}{}{}",
        section("A", "Mentor Name=;Department=Mock"),
        section("B", "Mentor Name=Prof. Mock")
    );
    let data = parse_mentor(&html, NOW).expect("mentor parses");
    assert_eq!(data.mentor_name.as_deref(), Some("Prof. Mock"));

    // Blank explicit name everywhere falls through to a real bare one.
    let html = format!(
        "{MARKER}{}{}",
        section("A", "Mentor Name=  ;Department=Mock"),
        section("B", "Mentor=Prof. Mock")
    );
    let data = parse_mentor(&html, NOW).expect("mentor parses");
    assert_eq!(data.mentor_name.as_deref(), Some("Prof. Mock"));

    // Only blanks (with a real unrelated field keeping the section
    // alive): no lifted name, never `Some("")`.
    let html = format!(
        "{MARKER}{}",
        section("A", "Mentor Name=;Mentor= ;Department=Mock")
    );
    let data = parse_mentor(&html, NOW).expect("mentor parses");
    assert_eq!(data.mentor_name, None);
    assert_eq!(data.sections.len(), 1, "section itself stays verbatim");
}

#[test]
fn conflicting_names_are_withheld_never_first_wins() {
    // Conflicting explicit names across sections: withheld, and no
    // fall-through to the bare label (which may name a department).
    let html = format!(
        "{MARKER}{}{}",
        section("A", "Mentor Name=Prof. One;Mentor=Mock Department"),
        section("B", "Mentor Name=Prof. Two")
    );
    let data = parse_mentor(&html, NOW).expect("mentor parses");
    assert_eq!(data.mentor_name, None);
    assert_eq!(data.sections.len(), 2, "sections stay verbatim");

    // Conflicting explicit names within one section, blank between
    // them does not reset the conflict.
    let html = format!(
        "{MARKER}{}",
        section(
            "A",
            "Mentor Name=Prof. One;Mentor Name=;Mentor Name=Prof. Two"
        )
    );
    let data = parse_mentor(&html, NOW).expect("mentor parses");
    assert_eq!(data.mentor_name, None);

    // Conflicting bare "Mentor" values with no explicit name: also
    // ambiguous, withheld rather than first-wins.
    let html = format!(
        "{MARKER}{}{}",
        section("A", "Mentor=Prof. One"),
        section("B", "Mentor=Prof. Two")
    );
    let data = parse_mentor(&html, NOW).expect("mentor parses");
    assert_eq!(data.mentor_name, None);
}

#[test]
fn agreeing_duplicates_and_label_case_still_lift() {
    // Same name repeated (padding trimmed) agrees.
    let html = format!(
        "{MARKER}{}{}",
        section("A", "Mentor Name=Prof. Mock"),
        section("B", "Mentor Name=  Prof. Mock  ")
    );
    let data = parse_mentor(&html, NOW).expect("mentor parses");
    assert_eq!(data.mentor_name.as_deref(), Some("Prof. Mock"));

    // Label match is trim + ASCII case-insensitive, like the rest of
    // the crate's generic-field lookups.
    let html = format!("{MARKER}{}", section("A", " mentor name =Prof. Mock"));
    let data = parse_mentor(&html, NOW).expect("mentor parses");
    assert_eq!(data.mentor_name.as_deref(), Some("Prof. Mock"));

    // Bare label alone, agreeing duplicates: lifts.
    let html = format!(
        "{MARKER}{}{}",
        section("A", "Mentor=Prof. Mock"),
        section("B", "Mentor=Prof. Mock")
    );
    let data = parse_mentor(&html, NOW).expect("mentor parses");
    assert_eq!(data.mentor_name.as_deref(), Some("Prof. Mock"));
}

#[test]
fn unlabelled_or_similar_fields_do_not_lift_a_name() {
    // No plainly-labelled mentor field: sections carry the data, the
    // lifted name stays `None` (columns are unverified — no guessing).
    let html = format!(
        "{MARKER}{}",
        section(
            "A",
            "Mentee=Mock Student;Department=Mock;Mentor Email=mock@example.invalid"
        )
    );
    let data = parse_mentor(&html, NOW).expect("mentor parses");
    assert_eq!(data.mentor_name, None);
    assert_eq!(data.sections[0].fields.len(), 3);
}

#[test]
fn section_drift_fails_loudly_naming_the_mentor_page() {
    // No mock marker (e.g. a login bounce / real layout): drift.
    assert_mentor_layout(parse_mentor("<html><body>Sign in</body></html>", NOW));
    // Section without a title.
    assert_mentor_layout(parse_mentor(
        &format!(
            "{MARKER}<div data-mock-row=\"mentor-section\" \
             data-fields=\"Mentor Name=Prof. Mock\"></div>"
        ),
        NOW,
    ));
    // Section with no fields at all.
    assert_mentor_layout(parse_mentor(
        &format!(
            "{MARKER}<div data-mock-row=\"mentor-section\" \
             data-title=\"Mentor-Mentee\"></div>"
        ),
        NOW,
    ));
    // Section whose values are all blank: a blank card, not data.
    assert_mentor_layout(parse_mentor(
        &format!(
            "{MARKER}{}",
            section("Mentor-Mentee", "Mentor Name=;Department=  ")
        ),
        NOW,
    ));
    // Malformed field (no '=') and empty label.
    assert_mentor_layout(parse_mentor(
        &format!(
            "{MARKER}{}",
            section("Mentor-Mentee", "Mentor Name Prof. Mock")
        ),
        NOW,
    ));
    assert_mentor_layout(parse_mentor(
        &format!("{MARKER}{}", section("Mentor-Mentee", "=Prof. Mock")),
        NOW,
    ));
    // One good section does not rescue a drifting second section.
    assert_mentor_layout(parse_mentor(
        &format!(
            "{MARKER}{}{}",
            section("A", "Mentor Name=Prof. Mock"),
            section("B", "Department=")
        ),
        NOW,
    ));
}

// ---------------------------------------------------------------------
// Real-shape HTML: Mentor-Mentee tab anchor + label/value blocks.
// All names/values invented; no ERP capture, no personal data.
// ---------------------------------------------------------------------

fn fields_of(data: &erp_proto::types::MentorData, section: usize) -> Vec<(&str, &str)> {
    data.sections[section]
        .fields
        .iter()
        .map(|f| (f.label.as_str(), f.value.as_str()))
        .collect()
}

#[test]
fn real_tab_pane_reads_label_value_blocks_and_scopes_out_other_tabs() {
    // Bootstrap tab shape: the Mentor-Mentee link names its pane by
    // href fragment. Personal Details / Fees Details panes in the same
    // body must not leak into the mentor sections.
    let html = "<html><body><ul class=\"nav nav-tabs\">\
        <li><a href=\"#personal\" data-toggle=\"tab\">Personal Details</a></li>\
        <li><a href=\"#fees\" data-toggle=\"tab\">Fees Details</a></li>\
        <li class=\"active\"><a href=\"#mentor\" data-toggle=\"tab\">Mentor-Mentee</a></li></ul>\
        <div class=\"tab-content\">\
        <div id=\"personal\" class=\"tab-pane\">\
          <div class=\"form-group\"><label>Student Name</label><span>Invented Student</span></div>\
          <div class=\"form-group\"><label>Mentor Name</label><span>Wrong Tab Mentor</span></div>\
        </div>\
        <div id=\"fees\" class=\"tab-pane\">\
          <div class=\"form-group\"><label>Fees Paid</label><span>Invented Amount</span></div>\
        </div>\
        <div id=\"mentor\" class=\"tab-pane active\">\
          <div class=\"form-group\"><label>Mentor Name:</label>\
            <div><input type=\"text\" value=\"Prof. Invented Mentor\" readonly></div></div>\
          <div class=\"form-group\"><label>Department</label><span>Invented Department</span></div>\
          <div class=\"form-group\"><label>Mentee</label>\
            <select disabled><option>Other Invented</option>\
            <option selected>Invented Student</option></select></div>\
          <div class=\"form-group\"><label>Remarks</label>\
            <textarea readonly>Invented remark</textarea></div>\
        </div></div></body></html>";
    let data = parse_mentor(html, NOW).expect("real mentor pane parses");
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.mentor_name.as_deref(), Some("Prof. Invented Mentor"));
    assert_eq!(data.sections.len(), 1);
    assert_eq!(data.sections[0].title, "Mentor-Mentee");
    assert_eq!(
        fields_of(&data, 0),
        [
            ("Mentor Name", "Prof. Invented Mentor"),
            ("Department", "Invented Department"),
            ("Mentee", "Invented Student"),
            ("Remarks", "Invented remark"),
        ]
    );
    assert!(!format!("{data:?}").contains("Wrong Tab"));
    assert!(!format!("{data:?}").contains("Invented Amount"));
}

#[test]
fn real_label_pairings_for_wrapped_and_two_column_rows() {
    // `for`-referenced control, a label wrapping its control, and
    // the two-column row (label column beside value column).
    let html = "<button aria-controls=\"mentorPane\">Mentor - Mentee</button>\
        <div id=\"mentorPane\">\
        <label for=\"mname\">Mentor Name</label>\
        <input id=\"mname\" type=\"text\" value=\"Prof. Invented Mentor\" readonly>\
        <label>Cabin <input type=\"text\" value=\"Invented Cabin\" readonly></label>\
        <div class=\"row\"><div class=\"col\"><label>Department</label></div>\
        <div class=\"col\">Invented Department</div></div>\
        <div class=\"row\"><div class=\"col\"><label>Email</label></div>\
        <div class=\"col\">mentor@example.invalid</div></div>\
        </div>";
    let data = parse_mentor(html, NOW).expect("label pairings parse");
    assert_eq!(data.mentor_name.as_deref(), Some("Prof. Invented Mentor"));
    assert_eq!(
        fields_of(&data, 0),
        [
            ("Mentor Name", "Prof. Invented Mentor"),
            ("Cabin", "Invented Cabin"),
            ("Department", "Invented Department"),
            ("Email", "mentor@example.invalid"),
        ]
    );
}

#[test]
fn real_table_label_value_rows_pairs_and_colon_cells() {
    let html = "<a data-target=\"#m\">Mentor-Mentee</a><div id=\"m\"><table>\
        <tr><th>Field</th><th>Value</th></tr>\
        <tr><th>Mentor Name</th><td>Prof. Invented Mentor</td>\
            <th>Department</th><td>Invented Department</td></tr>\
        <tr><td>Mentee</td><td>:</td><td>Invented Student</td></tr>\
        <tr><td>Cabin</td><td>Invented Cabin</td></tr>\
        <tr><td colspan=\"2\">Meeting Day: Invented Weekday</td></tr>\
        </table></div>";
    let data = parse_mentor(html, NOW).expect("table pairs parse");
    assert_eq!(data.mentor_name.as_deref(), Some("Prof. Invented Mentor"));
    assert_eq!(
        fields_of(&data, 0),
        [
            ("Mentor Name", "Prof. Invented Mentor"),
            ("Department", "Invented Department"),
            ("Mentee", "Invented Student"),
            ("Cabin", "Invented Cabin"),
            ("Meeting Day", "Invented Weekday"),
        ]
    );
}

#[test]
fn real_header_grid_maps_each_row_to_a_section() {
    // A mentee-list grid: header labels map to each row's cells,
    // one section per row, agreeing mentor names still lift.
    let html = "<a href=\"#m\">Mentor-Mentee</a><div id=\"m\"><table>\
        <tr><th>Sr. No.</th><th>Mentor Name</th><th>Department</th><th>Mentee</th></tr>\
        <tr><td>1</td><td>Prof. Invented Mentor</td><td>Invented Dept</td><td>Invented One</td></tr>\
        <tr><td>2</td><td>Prof. Invented Mentor</td><td>Invented Dept</td><td>Invented Two</td></tr>\
        </table></div>";
    let data = parse_mentor(html, NOW).expect("grid parses");
    assert_eq!(data.mentor_name.as_deref(), Some("Prof. Invented Mentor"));
    assert_eq!(data.sections.len(), 2);
    assert_eq!(
        fields_of(&data, 1),
        [
            ("Sr. No.", "2"),
            ("Mentor Name", "Prof. Invented Mentor"),
            ("Department", "Invented Dept"),
            ("Mentee", "Invented Two"),
        ]
    );
}

#[test]
fn real_heading_fragment_dl_colon_blocks_and_subheadings() {
    // Fragment fetch: the pane heading anchors, a following tab's
    // heading ends the scope, sub-headings title their sections.
    let html = "<div><h3>Mentor-Mentee</h3>\
        <h4>Mentor Details</h4>\
        <dl><div><dt>Mentor Name</dt><dd>Prof. Invented Mentor</dd></div>\
        <div><dt>Department</dt><dd>Invented Department</dd></div></dl>\
        <h4>Meeting</h4>\
        <p><b>Cabin:</b> Invented Cabin</p>\
        <ul><li>Meeting Day: Invented Weekday</li></ul>\
        <h3>Fees Details</h3>\
        <div><label>Fees Paid</label><span>Invented Amount</span></div>\
        </div>";
    let data = parse_mentor(html, NOW).expect("fragment parses");
    assert_eq!(data.mentor_name.as_deref(), Some("Prof. Invented Mentor"));
    assert_eq!(data.sections.len(), 2);
    assert_eq!(data.sections[0].title, "Mentor Details");
    assert_eq!(data.sections[1].title, "Meeting");
    assert_eq!(
        fields_of(&data, 1),
        [
            ("Cabin", "Invented Cabin"),
            ("Meeting Day", "Invented Weekday")
        ]
    );
    assert!(!format!("{data:?}").contains("Invented Amount"));
}

#[test]
fn real_fragment_without_tab_label_anchors_on_mentor_labels() {
    // Pane fragment with no tab label/heading at all: plain mentor
    // labels anchor it.
    let html = "<div><div><label>Mentor Name</label><span>Prof. Invented Mentor</span></div>\
        <div><label>Department</label><span>Invented Department</span></div></div>";
    let data = parse_mentor(html, NOW).expect("label fragment parses");
    assert_eq!(data.mentor_name.as_deref(), Some("Prof. Invented Mentor"));

    let html = "<div><label>Mentor</label><span>Prof. Invented Mentor</span>\
        <label>Mentee</label><span>Invented Student</span></div>";
    let data = parse_mentor(html, NOW).expect("mentor/mentee fragment parses");
    assert_eq!(data.mentor_name.as_deref(), Some("Prof. Invented Mentor"));

    // A bare Mentor label alone (could be any page's role field)
    // and a login form anchor nothing: drift naming the mentor page.
    assert_mentor_layout(parse_mentor(
        "<div><label>Mentor</label><span>Prof. Invented Mentor</span></div>",
        NOW,
    ));
    assert_mentor_layout(parse_mentor(
        "<form><label>Username</label><input type=\"text\">\
         <label>Password</label><input type=\"password\"></form>",
        NOW,
    ));
    assert_mentor_layout(parse_mentor(
        "<html><body>Session expired. Please login again.</body></html>",
        NOW,
    ));
}

#[test]
fn real_empty_state_parses_empty_blank_pane_is_drift() {
    for pane in [
        "<table><tr><td colspan=\"2\">No records found</td></tr></table>",
        "<p>Mentor not assigned</p>",
        "<p>No mentor allotted yet</p>",
    ] {
        let html = format!("<a href=\"#m\">Mentor-Mentee</a><div id=\"m\">{pane}</div>");
        let data = parse_mentor(&html, NOW).expect("printed empty state parses");
        assert_eq!(data.mentor_name, None, "{pane}");
        assert!(data.sections.is_empty(), "{pane}");
    }
    // Tab present, pane blank or all-blank fields, no printed empty
    // state: drift, never a silent empty overwriting good cache.
    assert_mentor_layout(parse_mentor(
        "<a href=\"#m\">Mentor-Mentee</a><div id=\"m\"></div>",
        NOW,
    ));
    assert_mentor_layout(parse_mentor(
        "<a href=\"#m\">Mentor-Mentee</a><div id=\"m\">\
         <label>Mentor Name</label><span>  </span>\
         <label>Department</label><span></span></div>",
        NOW,
    ));
    // A placeholder name beside real fields: sections verbatim,
    // lifted name absent — never `Some("-")`.
    let data = parse_mentor(
        "<a href=\"#m\">Mentor-Mentee</a><div id=\"m\">\
         <label>Mentor Name</label><span>-</span>\
         <label>Department</label><span>Invented Department</span></div>",
        NOW,
    )
    .expect("placeholder pane parses");
    assert_eq!(data.mentor_name, None);
    assert_eq!(data.sections.len(), 1);
}

#[test]
fn real_missing_duplicate_or_ambiguous_pane_is_drift() {
    // Tab printed, its pane absent: never scrape another tab.
    assert_mentor_layout(parse_mentor(
        "<a href=\"#m\">Mentor-Mentee</a>\
         <div id=\"personal\"><label>Mentor Name</label><span>Wrong Tab</span></div>",
        NOW,
    ));
    // Duplicated pane id: ambiguous, never first-wins.
    assert_mentor_layout(parse_mentor(
        "<a href=\"#m\">Mentor-Mentee</a>\
         <div id=\"m\"><label>Mentor Name</label><span>Prof. One</span></div>\
         <div id=\"m\"><label>Mentor Name</label><span>Prof. Two</span></div>",
        NOW,
    ));
    // Two tab labels naming two panes: ambiguous.
    assert_mentor_layout(parse_mentor(
        "<a href=\"#m1\">Mentor-Mentee</a><a href=\"#m2\">Mentor-Mentee</a>\
         <div id=\"m1\"><label>Mentor Name</label><span>Prof. One</span></div>\
         <div id=\"m2\"><label>Mentor Name</label><span>Prof. Two</span></div>",
        NOW,
    ));
    // A tab link with no pane reference and no pane heading.
    assert_mentor_layout(parse_mentor(
        "<ul><li><a>Mentor-Mentee</a></li></ul>\
         <div><label>Mentor Name</label><span>Prof. Invented</span></div>",
        NOW,
    ));
}

#[test]
fn real_conflicts_withheld_explicit_beats_bare_and_variants_lift() {
    // Conflicting explicit names in the pane: withheld, sections stay.
    let data = parse_mentor(
        "<a href=\"#m\">Mentor-Mentee</a><div id=\"m\">\
         <label>Mentor Name</label><span>Prof. One</span>\
         <label>Name of Mentor</label><span>Prof. Two</span></div>",
        NOW,
    )
    .expect("conflicting pane parses");
    assert_eq!(data.mentor_name, None);
    assert_eq!(data.sections[0].fields.len(), 2);

    // The explicit variant alone lifts; a bare Mentor department
    // label beside it does not beat it.
    let data = parse_mentor(
        "<a href=\"#m\">Mentor-Mentee</a><div id=\"m\">\
         <label>Mentor</label><span>Invented Department</span>\
         <label>Name of Mentor</label><span>Prof. Invented Mentor</span></div>",
        NOW,
    )
    .expect("variant pane parses");
    assert_eq!(data.mentor_name.as_deref(), Some("Prof. Invented Mentor"));
}

#[test]
fn real_payment_credential_and_hidden_fields_never_reach_sections() {
    let html = "<a href=\"#m\">Mentor-Mentee</a><div id=\"m\">\
        <label>Mentor Name</label><span>Prof. Invented Mentor</span>\
        <label>Fees Paid</label><span>Invented Amount</span>\
        <label>Payment Receipt</label><span>Invented Receipt</span>\
        <label>Password</label><input type=\"password\" value=\"invented-secret\">\
        <label>OTP</label><span>invented-otp</span>\
        <input type=\"hidden\" name=\"__RequestVerificationToken\" value=\"invented-token\">\
        <label>Feedback</label><span>Invented Feedback</span>\
        </div>";
    let data = parse_mentor(html, NOW).expect("pane parses");
    assert_eq!(
        fields_of(&data, 0),
        [
            ("Mentor Name", "Prof. Invented Mentor"),
            ("Feedback", "Invented Feedback"),
        ]
    );
    let debug = format!("{data:?}");
    for secret in [
        "Invented Amount",
        "Invented Receipt",
        "invented-secret",
        "invented-otp",
        "invented-token",
    ] {
        assert!(!debug.contains(secret), "{secret} leaked into {debug}");
    }
}

#[test]
fn real_script_and_comment_fake_panes_are_ignored() {
    // A scripted/commented fake pane invents no mentor; the real
    // pane after it is the one read.
    let html = "<script>var x = '<a href=\"#fake\">Mentor-Mentee</a>\
        <div id=\"fake\"><label>Mentor Name</label><span>Scripted Fake</span></div>';</script>\
        <!-- <a href=\"#fake2\">Mentor-Mentee</a>\
        <div id=\"fake2\"><label>Mentor Name</label><span>Commented Fake</span></div> -->\
        <a href=\"#m\">Mentor-Mentee</a>\
        <div id=\"m\"><label>Mentor Name</label><span>Prof. Invented Mentor</span></div>";
    let data = parse_mentor(html, NOW).expect("real pane parses");
    assert_eq!(data.mentor_name.as_deref(), Some("Prof. Invented Mentor"));
    assert!(!format!("{data:?}").contains("Fake"));

    // Only the fake: no anchor, drift.
    assert_mentor_layout(parse_mentor(
        "<script>'<a href=\"#m\">Mentor-Mentee</a>'</script><p>Sign in</p>",
        NOW,
    ));
}

#[test]
fn real_entities_whitespace_and_nested_inline_markup_collapse() {
    let html = "<a href=\"#m\">Mentor-Mentee</a><div id=\"m\"><table>\
        <tr><td>Mentor&nbsp;Name</td>\
        <td><span>Prof.&nbsp;Invented</span> <span>&amp; Mentor</span></td></tr>\
        <tr><td>Department</td><td>\n  Invented\n   Department\n</td></tr>\
        </table></div>";
    let data = parse_mentor(html, NOW).expect("entity pane parses");
    assert_eq!(data.mentor_name.as_deref(), Some("Prof. Invented & Mentor"));
    assert_eq!(
        fields_of(&data, 0),
        [
            ("Mentor Name", "Prof. Invented & Mentor"),
            ("Department", "Invented Department"),
        ]
    );
}

#[test]
fn real_oversized_field_value_is_drift_not_truncation() {
    let big = "x".repeat(70_000);
    let html = format!(
        "<a href=\"#m\">Mentor-Mentee</a><div id=\"m\">\
         <label>Mentor Name</label><input type=\"text\" value=\"{big}\" readonly></div>"
    );
    assert_mentor_layout(parse_mentor(&html, NOW));
}

#[test]
fn real_pretty_printed_markup_and_unrecognised_multitab_anchor() {
    // Whitespace text and a hidden input between label and value
    // (how real pages are actually printed) end no pairing.
    let html = "<a href=\"#m\">Mentor-Mentee</a>\n<div id=\"m\">\n\
        <div class=\"form-group\">\n  <label>Mentor Name</label>\n  \
        <input type=\"hidden\" value=\"invented-token\">\n  \
        <span>Prof. Invented Mentor</span>\n</div>\n\
        <div class=\"form-group\">\n  <label>Department</label>\n  \
        <span>Invented Department</span>\n</div>\n</div>";
    let data = parse_mentor(html, NOW).expect("pretty-printed pane parses");
    assert_eq!(data.mentor_name.as_deref(), Some("Prof. Invented Mentor"));
    assert_eq!(data.sections[0].fields.len(), 2);
    assert!(!format!("{data:?}").contains("invented-token"));

    // A multi-tab page whose mentor tab label is not recognised:
    // drift, never a scrape across the other tabs.
    assert_mentor_layout(parse_mentor(
        "<ul><li><a href=\"#personal\">Personal Details</a></li>\
         <li><a href=\"#fees\">Fees Details</a></li></ul>\
         <div id=\"personal\"><label>Mentor Name</label><span>Wrong Tab</span></div>",
        NOW,
    ));
}

#[test]
fn real_empty_pane_in_eleven_tab_page_is_empty_no_leak_no_invented_name() {
    // The real page shape: all 11 tabs on the strip in exact order,
    // the other panes carrying marker fields (a Mentor Name in the
    // wrong tab included), and the Mentor-Mentee pane exactly as
    // checked — Session combobox, Counselling Details and
    // Attendance Details headings, a legend, no data table, no
    // rows. Empty sections, mentor_name absent, nothing leaks.
    let html = "<html><body><ul class=\"nav nav-tabs\">\
        <li><a href=\"#p1\" data-toggle=\"tab\">Personal Details</a></li>\
        <li><a href=\"#p2\" data-toggle=\"tab\">Parents Details</a></li>\
        <li><a href=\"#p3\" data-toggle=\"tab\">Fees Details</a></li>\
        <li><a href=\"#p4\" data-toggle=\"tab\">Course Registered</a></li>\
        <li><a href=\"#p5\" data-toggle=\"tab\">Attendance Details</a></li>\
        <li><a href=\"#p6\" data-toggle=\"tab\">Address Details</a></li>\
        <li><a href=\"#p7\" data-toggle=\"tab\">Result Details</a></li>\
        <li><a href=\"#p8\" data-toggle=\"tab\">Previous Education</a></li>\
        <li><a href=\"#p9\" data-toggle=\"tab\">Educational Gap</a></li>\
        <li><a href=\"#p10\" data-toggle=\"tab\">Internal Marks</a></li>\
        <li class=\"active\"><a href=\"#p11\" data-toggle=\"tab\">Mentor-Mentee</a></li></ul>\
        <div class=\"tab-content\">\
        <div id=\"p1\" class=\"tab-pane\">\
          <label>Mentor Name</label><span>Wrong Tab Mentor</span></div>\
        <div id=\"p3\" class=\"tab-pane\">\
          <label>Receipt No</label><span>Invented Receipt</span></div>\
        <div id=\"p10\" class=\"tab-pane\">\
          <label>Internal Mark</label><span>Invented Mark</span></div>\
        <div id=\"p11\" class=\"tab-pane active\">\
          <div class=\"form-group\"><label>Session</label>\
            <select><option>Invented Earlier Session</option>\
            <option selected>Invented Session</option></select></div>\
          <fieldset><legend>Invented Legend</legend>\
            <h4>Counselling Details</h4>\
            <h4>Attendance Details</h4>\
          </fieldset>\
        </div></div></body></html>";
    let data = parse_mentor(html, NOW).expect("real empty mentor pane parses");
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.mentor_name, None, "absent name is never invented");
    assert!(data.sections.is_empty(), "headings + combobox are not data");
    let debug = format!("{data:?}");
    for secret in ["Wrong Tab Mentor", "Invented Receipt", "Invented Mark"] {
        assert!(!debug.contains(secret), "{secret} leaked into {debug}");
    }
}

#[test]
fn real_empty_shape_variants_and_populated_pane_keeps_session() {
    // Combobox wrapped in its label; headings as the pane's own
    // sub-headings. Still the empty pane.
    let data = parse_mentor(
        "<a href=\"#m\">Mentor-Mentee</a><div id=\"m\">\
         <label>Session <select><option selected>Invented Session</option></select></label>\
         <h4>Counselling Details</h4><h4>Attendance Details</h4></div>",
        NOW,
    )
    .expect("wrapped combobox empty pane parses");
    assert_eq!(data.mentor_name, None);
    assert!(data.sections.is_empty());

    // Session as a table pair row, blank combobox value, and
    // headings with no combobox at all: all the empty pane.
    for pane in [
        "<table><tr><td>Session</td>\
         <td><select><option selected>Invented Session</option></select></td></tr></table>\
         <h4>Counselling Details</h4><h4>Attendance Details</h4>",
        "<label>Session</label><select><option selected></option></select>\
         <h4>Counselling Details</h4><h4>Attendance Details</h4>",
        "<h4>Counselling Details</h4><h4>Attendance Details</h4>",
    ] {
        let html = format!("<a href=\"#m\">Mentor-Mentee</a><div id=\"m\">{pane}</div>");
        let data = parse_mentor(&html, NOW).expect("empty shape variant parses");
        assert_eq!(data.mentor_name, None, "{pane}");
        assert!(data.sections.is_empty(), "{pane}");
    }

    // Only one of the two real headings beside the combobox is not
    // the recognised empty shape: drift, never a silent empty.
    assert_mentor_layout(parse_mentor(
        "<a href=\"#m\">Mentor-Mentee</a><div id=\"m\">\
         <label>Session</label>\
         <select><option selected>Invented Session</option></select>\
         <h4>Counselling Details</h4></div>",
        NOW,
    ));

    // A populated pane under the same headings keeps every field
    // verbatim — Session included — and lifts the labelled name.
    let data = parse_mentor(
        "<a href=\"#m\">Mentor-Mentee</a><div id=\"m\">\
         <label>Session</label>\
         <select><option selected>Invented Session</option></select>\
         <h4>Counselling Details</h4>\
         <label>Mentor Name</label><span>Prof. Invented Mentor</span>\
         <h4>Attendance Details</h4></div>",
        NOW,
    )
    .expect("populated pane parses");
    assert_eq!(data.mentor_name.as_deref(), Some("Prof. Invented Mentor"));
    let fields: Vec<(&str, &str)> = data
        .sections
        .iter()
        .flat_map(|section| &section.fields)
        .map(|f| (f.label.as_str(), f.value.as_str()))
        .collect();
    assert_eq!(
        fields,
        [
            ("Session", "Invented Session"),
            ("Mentor Name", "Prof. Invented Mentor"),
        ]
    );
}

#[test]
fn real_fragment_scope_ends_at_next_real_tab_heading() {
    // Heading-anchored fragment: a following real tab's heading
    // (Parents Details here, Fees Details in the earlier test) ends
    // the mentor scope, so its fields never leak in.
    let html = "<div><h3>Mentor-Mentee</h3>\
        <dl><dt>Mentor Name</dt><dd>Prof. Invented Mentor</dd></dl>\
        <h3>Parents Details</h3>\
        <dl><dt>Father Name</dt><dd>Invented Father</dd></dl></div>";
    let data = parse_mentor(html, NOW).expect("fragment parses");
    assert_eq!(data.mentor_name.as_deref(), Some("Prof. Invented Mentor"));
    assert_eq!(data.sections.len(), 1);
    assert!(!format!("{data:?}").contains("Invented Father"));
}
