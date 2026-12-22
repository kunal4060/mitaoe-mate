//! Placement parser contract (`parsers::placement`): Placement
//! Details widget, real headers captured 22 Dec 2026
//! (docs/REAL-STRUCTURE-ANALYSIS-22DEC.md) exactly [Company Name |
//! Scheduled Date | Salary / Stipend | Eligibility | Degree &
//! Branch], 0 rows at capture; Salary / Stipend verbatim text
//! (never paise/number/coerced); `Option` = "ERP didn't show it",
//! never invented. Guessed synonym headers must NOT anchor.
//!
//! Two extraction shapes, one contract: a real HTML table anchored
//! on the exact headers, and the MOCK fixture format as fallback
//! when no such header exists. All companies/values invented.
//! No payment, no credentials, no real data.

use erp_proto::error::ErpError;
use erp_proto::parsers::placement;
use erp_proto::types::PlacementData;

const NOW: u64 = 1_767_225_600; // fixed stamp; parsers never read a clock
const MARKER: &str = "<!-- MOCK FIXTURE -->";

fn page(rows: &str) -> String {
    format!("{MARKER}<table>{rows}</table>")
}

fn drive(attrs: &str) -> String {
    format!(r#"<tr data-mock-row="placement-drive" {attrs}></tr>"#)
}

fn parse(rows: &str) -> PlacementData {
    placement::parse_placement(&page(rows), NOW).expect("placement page parses")
}

fn assert_layout<T: std::fmt::Debug>(result: Result<T, ErpError>) {
    match result {
        Err(ErpError::UnrecognisedLayout { page, detail }) => {
            assert_eq!(page, "placement", "layout error must name the page");
            assert!(!detail.is_empty(), "layout error must say what drifted");
        }
        other => panic!("expected UnrecognisedLayout for placement, got {other:?}"),
    }
}

#[test]
fn full_row_maps_every_verified_column() {
    let data = parse(&drive(
        r#"data-company="MockSoft Systems" data-date="2027-01-20"
           data-salary="Mock 6 LPA" data-eligibility="Mock 7.0 CGPA"
           data-degree-branch="B.Tech &amp; Mock Branch""#,
    ));
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.drives.len(), 1);
    let row = &data.drives[0];
    assert_eq!(row.company, "MockSoft Systems");
    assert_eq!(row.date.as_deref(), Some("2027-01-20"));
    assert_eq!(row.salary.as_deref(), Some("Mock 6 LPA"));
    assert_eq!(row.eligibility.as_deref(), Some("Mock 7.0 CGPA"));
    assert_eq!(row.degree_branch.as_deref(), Some("B.Tech & Mock Branch"));
}

#[test]
fn company_is_required_missing_blank_or_valueless() {
    // Company is the drive's identity: absent, blank, whitespace-only
    // or valueless is drift, never a blank card.
    for attrs in [
        r#"data-date="2027-01-20" data-salary="6 LPA""#,
        r#"data-company="""#,
        r#"data-company="   ""#,
        "data-company",
    ] {
        assert_layout(placement::parse_placement(&page(&drive(attrs)), NOW));
    }
}

#[test]
fn one_bad_row_fails_the_whole_page_no_partial_drives() {
    let rows = format!(
        "{}{}",
        drive(r#"data-company="MockSoft Systems""#),
        drive(r#"data-date="2027-01-20""#)
    );
    assert_layout(placement::parse_placement(&page(&rows), NOW));
}

#[test]
fn optionals_absent_blank_or_valueless_stay_none() {
    // Bare company: every optional is None — salary in particular is
    // never invented or zero-filled.
    let bare = parse(&drive(r#"data-company="MockSoft Systems""#));
    let row = &bare.drives[0];
    assert_eq!(
        (
            row.date.as_ref(),
            row.salary.as_ref(),
            row.eligibility.as_ref(),
            row.degree_branch.as_ref()
        ),
        (None, None, None, None)
    );

    // Blank / whitespace / valueless optionals are the same absence,
    // and a valueless attribute must not swallow the one after it.
    let data = parse(&drive(
        r#"data-company="MockSoft Systems" data-date="" data-salary="  "
           data-eligibility data-degree-branch="B.Tech CSE""#,
    ));
    let row = &data.drives[0];
    assert_eq!(row.date, None);
    assert_eq!(row.salary, None);
    assert_eq!(row.eligibility, None);
    assert_eq!(row.degree_branch.as_deref(), Some("B.Tech CSE"));
}

#[test]
fn salary_shapes_stay_verbatim_never_coerced() {
    // Salary is printed text, not money-as-paise and not a number:
    // comma decimals, ranges, Indian digit grouping, rupee figures,
    // qualifiers and non-numeric answers all survive byte-for-byte
    // (modulo outer padding, pinned separately below).
    for salary in [
        "6,5 LPA",
        "6.5 LPA",
        "6,5-7,5 LPA",
        "6.5-8.5 LPA",
        "6-8 LPA",
        "6.5–8.5 LPA",
        "₹6,50,000 per annum",
        "Rs. 6,00,000/-",
        "CTC: 6,5 LPA + benefits",
        "6.5 LPA (Fixed) + 1 LPA (Variable)",
        "650000",
        "0",
        "+6 LPA",
        "Not disclosed",
        "As per company norms",
    ] {
        let data = parse(&drive(&format!(
            r#"data-company="MockSoft Systems" data-salary="{salary}""#
        )));
        assert_eq!(
            data.drives[0].salary.as_deref(),
            Some(salary),
            "salary {salary:?} must stay verbatim"
        );
    }
}

#[test]
fn salary_outer_padding_trimmed_inner_text_untouched() {
    let data = parse(&drive(
        r#"data-company="  MockSoft  Systems  " data-salary="  6,5  LPA  ""#,
    ));
    assert_eq!(data.drives[0].company, "MockSoft  Systems");
    assert_eq!(data.drives[0].salary.as_deref(), Some("6,5  LPA"));
}

#[test]
fn duplicate_drives_kept_verbatim_in_page_order() {
    // Exact duplicates and same-company repeats are data, not noise:
    // no dedup, no sorting, no merging.
    let same =
        drive(r#"data-company="MockSoft Systems" data-date="2027-01-20" data-salary="6,5 LPA""#);
    let rows = format!(
        "{same}{}{same}{}",
        drive(r#"data-company="Example Analytics" data-salary="8-10 LPA""#),
        drive(r#"data-company="MockSoft Systems" data-date="2027-02-02""#)
    );
    let data = parse(&rows);
    assert_eq!(data.drives.len(), 4);
    assert_eq!(data.drives[0], data.drives[2], "exact duplicate kept as-is");
    assert_eq!(data.drives[1].company, "Example Analytics");
    assert_eq!(data.drives[3].company, "MockSoft Systems");
    assert_eq!(data.drives[3].date.as_deref(), Some("2027-02-02"));
    assert_eq!(data.drives[3].salary, None);
}

#[test]
fn date_eligibility_degree_branch_verbatim() {
    // No date reformatting and no column interpretation at mock
    // stage: whatever shape the ERP prints is what is stored.
    for date in ["2027-01-20", "20-01-2027", "20 Jan 2027", "TBD"] {
        let data = parse(&drive(&format!(
            r#"data-company="MockSoft Systems" data-date="{date}"
               data-eligibility="7.0 CGPA, no active backlog"
               data-degree-branch="B.Tech (CSE/IT) &amp; MCA""#
        )));
        let row = &data.drives[0];
        assert_eq!(row.date.as_deref(), Some(date));
        assert_eq!(
            row.eligibility.as_deref(),
            Some("7.0 CGPA, no active backlog")
        );
        assert_eq!(row.degree_branch.as_deref(), Some("B.Tech (CSE/IT) & MCA"));
    }
}

#[test]
fn empty_recognised_page_is_empty_unmarked_body_is_drift() {
    let data = placement::parse_placement(MARKER, NOW).expect("marker-only page is empty");
    assert!(data.drives.is_empty());
    assert_eq!(data.fetched_at_unix, NOW);

    // A login bounce / real-layout body must fail loudly, naming
    // the placement page — never parse as "no drives scheduled".
    assert_layout(placement::parse_placement(
        "<html><body><form>Username Password Login</form></body></html>",
        NOW,
    ));
    assert_layout(placement::parse_placement("", NOW));
}

#[test]
fn other_row_kinds_and_unknown_attrs_are_ignored() {
    // Dashboard widgets share one body: foreign rows (even ones
    // without a company) are not placement drives, and unknown
    // attributes on a drive row are not invented columns.
    let rows = format!(
        r#"<tr data-mock-row="holiday" data-title="Mock Day"></tr>{}"#,
        drive(r#"data-company="MockSoft Systems" data-venue="Mock Hall" data-apply="yes""#)
    );
    let data = parse(&rows);
    assert_eq!(data.drives.len(), 1);
    assert_eq!(data.drives[0].company, "MockSoft Systems");
    assert_eq!(data.drives[0].salary, None);
}

#[test]
fn duplicate_company_attribute_is_drift_never_first_wins() {
    let rows = drive(r#"data-company="MockSoft Systems" data-company="Example Analytics""#);
    assert_layout(placement::parse_placement(&page(&rows), NOW));
}

#[test]
fn attribute_names_case_insensitive_and_single_quotes_parse() {
    let rows = "<tr data-mock-row=\"placement-drive\" DATA-COMPANY='MockSoft Systems' \
                Data-Salary='6,5 LPA'></tr>";
    let data = parse(rows);
    assert_eq!(data.drives[0].company, "MockSoft Systems");
    assert_eq!(data.drives[0].salary.as_deref(), Some("6,5 LPA"));
}

#[test]
fn fetched_at_passes_through_untouched() {
    for stamp in [0, NOW, u64::MAX] {
        let data = placement::parse_placement(MARKER, stamp).expect("empty page parses");
        assert_eq!(data.fetched_at_unix, stamp);
    }
}

#[test]
fn cache_json_keeps_salary_a_string_and_absent_optionals_null() {
    let data = parse(&drive(
        r#"data-company="MockSoft Systems" data-salary="6,5 LPA""#,
    ));
    let json = serde_json::to_string(&data).expect("serializes");
    assert!(
        json.contains(r#""salary":"6,5 LPA""#),
        "salary must serialise as the printed string, got {json}"
    );
    assert!(
        json.contains(r#""date":null"#),
        "absent date is null: {json}"
    );
    let back: PlacementData = serde_json::from_str(&json).expect("deserializes");
    assert_eq!(back, data);
}

// ── Real HTML table shape (header-anchored) ─────────────────────────

const REAL_HEADER: &str = "<tr><th>Sr. No.</th><th>Company Name</th><th>Scheduled Date</th>\
                           <th>Salary / Stipend</th><th>Eligibility</th>\
                           <th>Degree &amp; Branch</th></tr>";

fn real_page(rows: &str) -> String {
    format!(
        "<html><body><div class=\"widget\"><table><thead>{REAL_HEADER}</thead>\
             <tbody>{rows}</tbody></table></div></body></html>"
    )
}

fn parse_real(rows: &str) -> PlacementData {
    placement::parse_placement(&real_page(rows), NOW).expect("real placement table parses")
}

#[test]
fn real_table_full_row_maps_every_verified_column() {
    // Nested markup, entities and padding are rendered text; the
    // extra Sr. No. column is ignored by position, not by layout.
    let data = parse_real(
        "<tr><td>1</td><td>  <b>MockSoft</b> &amp; Sons  </td><td>20-01-2027</td>\
         <td>6,5 LPA</td><td>7.0 CGPA, no active backlog</td>\
         <td>B.Tech (CSE/IT) &amp; MCA</td></tr>",
    );
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.drives.len(), 1);
    let row = &data.drives[0];
    assert_eq!(row.company, "MockSoft & Sons");
    assert_eq!(row.date.as_deref(), Some("20-01-2027"));
    assert_eq!(row.salary.as_deref(), Some("6,5 LPA"));
    assert_eq!(
        row.eligibility.as_deref(),
        Some("7.0 CGPA, no active backlog")
    );
    assert_eq!(row.degree_branch.as_deref(), Some("B.Tech (CSE/IT) & MCA"));
}

#[test]
fn real_table_column_order_does_not_matter_exact_headers_only() {
    // Reordered exact headers and a <td> header row: anchors are
    // the captured header texts only, in any order.
    let html = "<table><tr><td>Eligibility</td><td>Salary / Stipend</td>\
                <td>Scheduled Date</td><td>Company Name</td>\
                <td>Degree &amp; Branch</td></tr>\
                <tr><td>60% throughout</td><td>₹6,50,000 per annum</td>\
                <td>02 Feb 2027</td><td>Example Analytics</td>\
                <td>B.Tech CSE</td></tr></table>";
    let data = placement::parse_placement(html, NOW).expect("reordered table parses");
    assert_eq!(data.drives.len(), 1);
    let row = &data.drives[0];
    assert_eq!(row.company, "Example Analytics");
    assert_eq!(row.date.as_deref(), Some("02 Feb 2027"));
    // Salary / Stipend verbatim, never coerced to a number.
    assert_eq!(row.salary.as_deref(), Some("₹6,50,000 per annum"));
    assert_eq!(row.eligibility.as_deref(), Some("60% throughout"));
    assert_eq!(row.degree_branch.as_deref(), Some("B.Tech CSE"));
}

#[test]
fn guessed_synonym_headers_do_not_anchor() {
    // Only the captured headers anchor: each synonym substitution
    // makes it some other table — drift, never drives read off
    // guessed columns.
    for (real, synonym) in [
        ("Company Name", "Company"),
        ("Company Name", "Organisation"),
        ("Scheduled Date", "Date"),
        ("Scheduled Date", "Drive Date"),
        ("Salary / Stipend", "Salary"),
        ("Salary / Stipend", "Package"),
        ("Salary / Stipend", "CTC"),
        ("Eligibility", "Eligibility Criteria"),
        ("Degree &amp; Branch", "Degree"),
        ("Degree &amp; Branch", "Branch"),
    ] {
        let header = REAL_HEADER.replacen(real, synonym, 1);
        let html = format!(
            "<html><body><table><thead>{header}</thead><tbody>\
             <tr><td>1</td><td>MockSoft Systems</td><td>2027-01-20</td>\
             <td>6,5 LPA</td><td>7.0 CGPA</td><td>B.Tech CSE</td></tr>\
             </tbody></table></body></html>"
        );
        assert_layout(placement::parse_placement(&html, NOW));
    }
}

#[test]
fn real_salary_shapes_stay_verbatim_never_coerced() {
    for salary in [
        "6,5-7,5 LPA",
        "6.5–8.5 LPA",
        "Rs. 6,00,000/-",
        "CTC: 6,5 LPA + benefits",
        "Not disclosed",
        "As per company norms",
    ] {
        let data = parse_real(&format!(
            "<tr><td>1</td><td>MockSoft Systems</td><td>2027-01-20</td>\
             <td>\n  {salary}  </td><td>7.0 CGPA</td><td>B.Tech CSE</td></tr>"
        ));
        assert_eq!(
            data.drives[0].salary.as_deref(),
            Some(salary),
            "salary {salary:?} must stay verbatim"
        );
    }
}

#[test]
fn real_blank_optionals_and_short_rows_stay_none() {
    // Blank cells and a row that ends before the optional columns:
    // absence is None, never invented — salary above all.
    let data = parse_real(
        "<tr><td>1</td><td>MockSoft Systems</td><td></td><td>   </td>\
         <td>&nbsp;</td><td></td></tr>\
         <tr><td>2</td><td>Example Analytics</td></tr>",
    );
    assert_eq!(data.drives.len(), 2);
    for row in &data.drives {
        assert_eq!(
            (
                row.date.as_ref(),
                row.salary.as_ref(),
                row.eligibility.as_ref(),
                row.degree_branch.as_ref()
            ),
            (None, None, None, None)
        );
    }
}

#[test]
fn real_blank_company_is_drift_and_fails_whole_page() {
    for rows in [
        "<tr><td>1</td><td></td><td>2027-01-20</td><td>6 LPA</td><td>7.0</td><td>CSE</td></tr>",
        "<tr><td>1</td><td>   </td><td>2027-01-20</td><td>6 LPA</td><td>7.0</td><td>CSE</td></tr>",
        // One good drive does not rescue a later blank-company row:
        // no partial list is ever returned.
        "<tr><td>1</td><td>MockSoft Systems</td><td></td><td></td><td></td><td></td></tr>\
         <tr><td>2</td><td></td><td>2027-01-20</td><td>6 LPA</td><td>7.0</td><td>CSE</td></tr>",
    ] {
        assert_layout(placement::parse_placement(&real_page(rows), NOW));
    }
}

#[test]
fn real_header_without_all_exact_anchors_is_not_the_placement_table() {
    // Missing any one of the five captured headers (Degree & Branch
    // included) means some other widget's table: with no mock
    // marker either, the page is drift, never "no drives scheduled".
    for header in [
        "<tr><th>Scheduled Date</th><th>Salary / Stipend</th><th>Eligibility</th><th>Degree &amp; Branch</th></tr>",
        "<tr><th>Company Name</th><th>Salary / Stipend</th><th>Eligibility</th><th>Degree &amp; Branch</th></tr>",
        "<tr><th>Company Name</th><th>Scheduled Date</th><th>Eligibility</th><th>Degree &amp; Branch</th></tr>",
        "<tr><th>Company Name</th><th>Scheduled Date</th><th>Salary / Stipend</th><th>Degree &amp; Branch</th></tr>",
        "<tr><th>Company Name</th><th>Scheduled Date</th><th>Salary / Stipend</th><th>Eligibility</th></tr>",
    ] {
        let html = format!(
            "<table>{header}<tr><td>MockSoft Systems</td><td>2027-01-20</td>\
             <td>6 LPA</td><td>7.0</td></tr></table>"
        );
        assert_layout(placement::parse_placement(&html, NOW));
    }
}

#[test]
fn real_empty_table_and_no_records_row_are_empty_not_drift() {
    assert!(parse_real("").drives.is_empty());
    // The ERP's exact empty-state wording spanning the table.
    let data = parse_real("<tr><td colspan=\"6\">No records to display</td></tr>");
    assert!(data.drives.is_empty());
}

#[test]
fn real_duplicate_header_column_is_drift_never_first_wins() {
    let html = "<table><tr><th>Company Name</th><th>Company Name</th><th>Scheduled Date</th>\
                <th>Salary / Stipend</th><th>Eligibility</th><th>Degree &amp; Branch</th></tr>\
                <tr><td>MockSoft Systems</td><td>Example Analytics</td>\
                <td>2027-01-20</td><td>6 LPA</td><td>7.0</td><td>CSE</td></tr></table>";
    assert_layout(placement::parse_placement(html, NOW));
}

#[test]
fn real_duplicates_kept_verbatim_in_page_order() {
    let same = "<tr><td>1</td><td>MockSoft Systems</td><td>2027-01-20</td>\
                <td>6,5 LPA</td><td>7.0 CGPA</td><td>B.Tech CSE</td></tr>";
    let rows = format!(
        "{same}<tr><td>2</td><td>Example Analytics</td><td></td>\
         <td>8-10 LPA</td><td></td><td></td></tr>{same}"
    );
    let data = parse_real(&rows);
    assert_eq!(data.drives.len(), 3);
    assert_eq!(data.drives[0], data.drives[2], "exact duplicate kept as-is");
    assert_eq!(data.drives[1].company, "Example Analytics");
}

#[test]
fn real_table_wins_over_mock_rows_and_mock_is_only_fallback() {
    // Both shapes in one body: the header-anchored table is the data.
    let html = format!(
        "{}{}",
        page(&drive(
            r#"data-company="Mock Only Ltd" data-salary="1 LPA""#
        )),
        real_page(
            "<tr><td>1</td><td>Real Table Ltd</td><td>2027-01-20</td>\
             <td>6,5 LPA</td><td>7.0 CGPA</td><td>B.Tech CSE</td></tr>"
        )
    );
    let data = placement::parse_placement(&html, NOW).expect("mixed body parses");
    assert_eq!(data.drives.len(), 1);
    assert_eq!(data.drives[0].company, "Real Table Ltd");

    // An incomplete header does not block the mock fallback. The
    // marker still opens the body (the fixture format's documented
    // shape: a marker buried after other markup is page text,
    // never a licence to serve mock rows), so the incomplete
    // table sits between the marker and the mock rows.
    let html = format!(
        "{MARKER}<table><tr><th>Company Name</th><th>Scheduled Date</th></tr></table>\
         <table>{}</table>",
        drive(r#"data-company="Mock Only Ltd""#)
    );
    let data = placement::parse_placement(&html, NOW).expect("mock fallback parses");
    assert_eq!(data.drives.len(), 1);
    assert_eq!(data.drives[0].company, "Mock Only Ltd");
}

#[test]
fn real_foreign_tables_before_and_after_are_not_drives() {
    // Dashboard shape: other widgets' tables surround the placement
    // table; their rows (even company-shaped ones after it ends)
    // are not drives.
    let html = format!(
        "<table><tr><th>Holiday</th><th>Date</th></tr>\
         <tr><td>Mock Day</td><td>2027-01-26</td></tr></table>{}\
         <table><tr><td>After Ltd</td><td>2027-03-01</td><td>9 LPA</td>\
         <td>7.0</td><td>CSE</td></tr></table>",
        real_page(
            "<tr><td>1</td><td>MockSoft Systems</td><td>2027-01-20</td>\
             <td>6,5 LPA</td><td>7.0 CGPA</td><td>B.Tech CSE</td></tr>"
        )
    );
    let data = placement::parse_placement(&html, NOW).expect("dashboard body parses");
    assert_eq!(data.drives.len(), 1);
    assert_eq!(data.drives[0].company, "MockSoft Systems");
}

#[test]
fn real_script_and_comment_tables_do_not_invent_drives() {
    let fake = "<table><tr><th>Company Name</th><th>Scheduled Date</th>\
                <th>Salary / Stipend</th><th>Eligibility</th>\
                <th>Degree &amp; Branch</th></tr><tr><td>Fake Ltd</td><td>2027-01-01</td>\
                <td>99 LPA</td><td>0</td><td>CSE</td></tr></table>";
    let html = format!(
        "<script>var t = '{fake}';</script><!-- {fake} -->{}",
        real_page(
            "<tr><td>1</td><td>MockSoft Systems</td><td>2027-01-20</td>\
             <td>6,5 LPA</td><td>7.0 CGPA</td><td>B.Tech CSE</td></tr>"
        )
    );
    let data = placement::parse_placement(&html, NOW).expect("real table parses");
    assert_eq!(data.drives.len(), 1);
    assert_eq!(data.drives[0].company, "MockSoft Systems");
}

#[test]
fn real_colspan_header_shifts_column_positions() {
    // A spanned extra header occupies two positions; data rows are
    // mapped by the expanded positions.
    let html = "<table><tr><th colspan=\"2\">Details</th><th>Company Name</th>\
                <th>Scheduled Date</th><th>Salary / Stipend</th><th>Eligibility</th>\
                <th>Degree &amp; Branch</th></tr>\
                <tr><td>a</td><td>b</td><td>MockSoft Systems</td>\
                <td>2027-01-20</td><td>6,5 LPA</td><td>7.0 CGPA</td><td>CSE</td></tr></table>";
    let data = placement::parse_placement(html, NOW).expect("colspan table parses");
    assert_eq!(data.drives.len(), 1);
    assert_eq!(data.drives[0].company, "MockSoft Systems");
    assert_eq!(data.drives[0].salary.as_deref(), Some("6,5 LPA"));
}
