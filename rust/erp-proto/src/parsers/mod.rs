//! One parser per page, pure functions from response body to typed data.
//!
//! **Structure recon-verified, HTML extraction still mock.** Recon
//! (21 Dec 2026) verified the ERP's menu, dashboard widgets, Student
//! Complete Detail tabs and the columns named in `types.rs`; it did not
//! capture page HTML into this repo. So each parser currently understands
//! only the invented fixture format in `fixtures/` (rows tagged
//! `data-mock-row="<kind>"` with `data-*` attributes encoding the verified
//! columns, invented values). A body without that marker — i.e. anything
//! the real ERP returns today — fails with
//! [`ErpError::UnrecognisedLayout`](crate::ErpError::UnrecognisedLayout),
//! never a silent empty result. When redacted real captures land, each
//! parser's extraction is rewritten against the real layout; the typed
//! output and error contract do not change. Pages whose columns recon did
//! not verify parse into generic label/value rows
//! ([`crate::types::RecordRow`]) rather than invented fields.
//!
//! Parser rules (carried over from `vtop-proto`):
//! - No I/O, no logging, no panics on hostile input.
//! - Missing optional fields become `None`; a missing required field is a
//!   layout error naming the field, so layout drift is loud.
//! - Numbers are parsed strictly; ERP-printed values (percent, balance)
//!   are kept alongside computed ones.
//! - Legitimately empty pages (Result/Marks Details and Admit Card were
//!   empty in the recon session) parse to empty lists, not errors — but
//!   only when the layout marker is recognised.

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
