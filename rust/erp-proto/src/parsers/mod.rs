//! One parser per page, pure functions from response body to typed data.
//!
//! **Mock stage:** each parser currently understands only the invented
//! fixture format in `fixtures/` (rows tagged `data-mock-row="<page>"` with
//! `data-*` attributes). A body without that marker — i.e. anything the real
//! ERP might return today — fails with
//! [`ErpError::UnrecognisedLayout`](crate::ErpError::UnrecognisedLayout),
//! never a silent empty result. After ERP recon, each parser's extraction
//! is rewritten against the real layout and re-verified against a captured
//! (redacted) page; the typed output and error contract do not change.
//!
//! Parser rules (carried over from `vtop-proto`):
//! - No I/O, no logging, no panics on hostile input.
//! - Missing optional fields become `None`; a missing required field is a
//!   layout error naming the field, so layout drift is loud.
//! - Numbers are parsed strictly; ERP-printed values (percent, balance)
//!   are kept alongside computed ones.

pub mod academic_calendar;
pub mod admit_card;
pub mod attendance;
pub mod exam_schedule;
pub mod fees;
pub mod marks;
pub mod notices;
pub mod profile;
pub mod results;
pub mod timetable;

pub(crate) mod mock_html;
