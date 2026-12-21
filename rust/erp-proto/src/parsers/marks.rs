//! Marks page parser (IA 30 / MSE 20 / ESE 50). Mock stage: see mod docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::{mock_page_attr, mock_rows};
use crate::types::{AssessmentKind, MarksAssessment, MarksData, SubComponent};

pub const PAGE: &str = "marks";

pub fn parse_marks(html: &str, fetched_at_unix: u64) -> ErpResult<MarksData> {
    let mut assessments = Vec::new();
    for row in mock_rows(PAGE, html, "marks")? {
        let label = row.require(PAGE, "label")?.to_string();
        assessments.push(MarksAssessment {
            course_code: row.require(PAGE, "code")?.to_string(),
            course_name: row.opt_string("name"),
            kind: AssessmentKind::parse(&label),
            label,
            obtained: row.opt_f32(PAGE, "obtained")?,
            max: row.opt_f32(PAGE, "max")?,
            sub_components: parse_subs(row.get("subs")),
        });
    }
    Ok(MarksData {
        semester: mock_page_attr(html, "semester"),
        assessments,
        fetched_at_unix,
    })
}

/// Mock IA sub-split encoding: `Test 1:8/10;Assignment:9/10;Attendance:/5`
/// (empty obtained = not posted). Replaced by real-layout parsing post-recon.
fn parse_subs(raw: Option<&str>) -> Vec<SubComponent> {
    let Some(raw) = raw else { return Vec::new() };
    raw.split(';')
        .filter_map(|part| {
            let (label, marks) = part.split_once(':')?;
            let (obtained, max) = marks.split_once('/')?;
            Some(SubComponent {
                label: label.trim().to_string(),
                obtained: obtained.trim().parse::<f32>().ok(),
                max: max.trim().parse::<f32>().ok(),
            })
        })
        .collect()
}
