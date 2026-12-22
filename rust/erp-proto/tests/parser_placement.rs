//! Placement parser contract (`parsers::placement`), line-by-line
//! against docs/ERP-DATA-LAYER.md: Placement Scheduled widget,
//! recon-verified columns Company, Date, Salary, Eligibility,
//! Degree&Branch; salary verbatim text (never paise/number);
//! `Option` = "ERP didn't show it", never invented.
//!
//! Fixtures are MOCK (invented companies/values encoding the
//! verified columns). No payment, no credentials, no real data.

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
