//! Each ERP page a screen shows: its feature's `impl Core` block
//! (`cached_x`, `fetch_x`) and ready-to-draw records. The change
//! inbox is not a page: it lives with the clean bridge
//! (`erp_bridge::inbox`), fed by the sync sweep.

pub(crate) mod wrapped;

/// Legacy exam-schedule cache file name, still read by dev rollback.
/// The exams page itself reads the bridge envelope
/// (`erp_bridge::cache_io`).
pub(crate) const EXAMS: &str = page_client::spec::EXAM_SCHEDULE.file;

/// Legacy marks cache file name, still read by dev rollback. The
/// marks page itself reads the bridge envelope
/// (`erp_bridge::cache_io`).
pub(crate) const MARKS: &str = page_client::spec::MARKS.file;
