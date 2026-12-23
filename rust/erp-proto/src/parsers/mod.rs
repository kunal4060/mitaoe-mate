//! One parser per page, pure functions from response body to typed data.
//!
//! **Structure recon-verified; extraction is header-anchored real
//! HTML with a mock fixture fallback.** Recon (21-22 Dec 2026)
//! verified the ERP's menu, dashboard widgets, Student Complete
//! Detail tabs and the columns named in `types.rs`, and later
//! checks captured real page shapes (see each parser's module
//! docs). Parsers anchor on printed header/label text — never on
//! class/id layout guesses — and bodies opening with the invented
//! fixture marker comment (`<!-- MOCK FIXTURE … -->`, after an
//! optional doctype) parse through the fixture format in
//! `fixtures/` instead; the phrase as page text never selects it,
//! and the mock fallback is flagged for removal before ship so mock
//! data can never be served as real. A body matching neither
//! (e.g. the login page a session expiry returns) fails with
//! [`ErpError::UnrecognisedLayout`](crate::ErpError::UnrecognisedLayout),
//! never a silent empty result. Pages whose columns recon did not
//! verify parse into generic label/value rows
//! ([`crate::types::RecordRow`]) rather than invented fields.
//! Payment is never parsed or stored; fee figures are read-only.
//!
//! Parser rules (carried over from `page-proto`):
//! - No I/O, no logging, no panics on hostile input.
//! - Missing optional fields become `None`; a missing required field is a
//!   layout error naming the field, so layout drift is loud.
//! - Numbers are parsed strictly; ERP-printed values (percent, balance)
//!   are kept alongside computed ones.
//! - Legitimately empty pages parse to empty lists, not errors — but
//!   only when the layout marker is recognised (e.g. Holiday Details
//!   printing "No records to display", Mentor-Mentee headings-only
//!   with 0 rows). Disabled pages (Marks Details, Hostel Fees) stay
//!   disabled in `pagespec`; their parsers existing enables nothing.

pub mod admit_card;
pub mod assignments;
pub mod attendance;
pub mod attendance_history;
pub mod course_registered;
pub mod dashboard;
pub mod disciplinary;
pub mod exam_registration;
pub mod exam_schedule;
pub mod feedback;
pub mod fees;
pub mod grievance_history;
pub mod holidays;
pub mod hostel_fees;
pub mod internal_marks;
pub mod internal_marks_detail;
pub mod marks_details;
pub mod mentor;
pub mod notices;
pub mod od_records;
pub mod placement;
pub mod profile;
pub mod results;
pub mod revaluation_details;
pub mod student_detail;
pub mod timetable;

pub(crate) mod mock_html;
pub(crate) mod term_labels;
