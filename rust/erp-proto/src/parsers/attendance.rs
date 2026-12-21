//! Attendance Details tab parser. Recon-verified columns: Code, Name,
//! Type (Theory/Lab), Total, Present, Absent, OD, %; summary boxes
//! Total/Present/Absent/OD/%; semester/session toggle. Mock extraction:
//! see `parsers::mod` docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::{mock_page_attr, mock_page_f32, mock_page_u32, mock_rows};
use crate::types::{AttendanceCourse, AttendanceData, AttendanceSummary, CourseType};

pub const PAGE: &str = "attendance";

pub fn parse_attendance(html: &str, fetched_at_unix: u64) -> ErpResult<AttendanceData> {
    let mut courses = Vec::new();
    for row in mock_rows(PAGE, html, "attendance")? {
        courses.push(AttendanceCourse {
            course_code: row.require(PAGE, "code")?.to_string(),
            course_name: row.require(PAGE, "name")?.to_string(),
            course_type: CourseType::parse(row.require(PAGE, "type")?),
            classes_total: row.u32_field(PAGE, "total")?,
            classes_present: row.u32_field(PAGE, "present")?,
            classes_absent: row.u32_field(PAGE, "absent")?,
            classes_od: row.u32_field(PAGE, "od")?,
            erp_percent: row.opt_f32(PAGE, "percent")?,
            // Date-wise history is the course-code popup's grain
            // (`attendance_history` page), not this table's.
            history: Vec::new(),
        });
    }
    Ok(AttendanceData {
        semester: mock_page_attr(html, "semester"),
        session: mock_page_attr(html, "session"),
        summary: AttendanceSummary {
            total: mock_page_u32(PAGE, html, "summary-total")?.unwrap_or(0),
            present: mock_page_u32(PAGE, html, "summary-present")?.unwrap_or(0),
            absent: mock_page_u32(PAGE, html, "summary-absent")?.unwrap_or(0),
            od: mock_page_u32(PAGE, html, "summary-od")?.unwrap_or(0),
            percent: mock_page_f32(PAGE, html, "summary-percent")?,
        },
        courses,
        fetched_at_unix,
    })
}
