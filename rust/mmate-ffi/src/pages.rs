//! ERP page read, fetch, write, calendar, wrapped and changes exports on
//! [`Core`].

use erp_analytics::calendar_diff::{CalendarDiff, CalendarRow};
use erp_analytics::records::{CourseOutlook, TimetableDay};
use erp_analytics::wrapped::{WrappedReport, WrappedStale};
use mmate_domain::erp_pages::{
    ErpAcademicCalendar, ErpAttendance, ErpAttendanceDetail, ErpExamSchedule, ErpInboxChange,
    ErpInboxKind, ErpInboxNotificationBatch, ErpInternalMarks, ErpProfile, ErpResults,
    ErpTimetable,
};
use mmate_domain::policy::problem::CoreError;

use crate::{Core, catch_async_result};

/// Widest day window a sync export will build. The analytics scan runs
/// `from_day..=last_class_day` and materialises `count` days (each cloning
/// that day's slots), so an absurd window from a caller bug — a corrupted
/// date diff as `count`, an epoch-day underflow as `from_day` — would hang
/// or OOM this synchronous call instead of returning. Legit callers ask for
/// `TimetablePrefetch.WINDOW` (42 days) from today/the week's Monday; a
/// year is generous headroom over any semester. Pre-epoch `from_day` and
/// non-positive `count` are caller bugs, answered empty. So is an absurd
/// far-future `from_day`: near `i32::MAX` the analytics range saturates
/// and silently returns fewer days than asked (a truncated agenda the
/// caller reads as real), so starts past epoch day 100_000 (year 2243,
/// far beyond any semester) are answered empty too.
const MAX_DAY_WINDOW: i32 = 366;
const MAX_FROM_DAY: i32 = 100_000;

fn day_window(from_day: i32, count: i32) -> Option<(i32, i32)> {
    if count <= 0 || !(0..=MAX_FROM_DAY).contains(&from_day) {
        return None;
    }
    Some((from_day, count.min(MAX_DAY_WINDOW)))
}

/// Mutations on the change inbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[boltffi::data]
pub enum ChangesAction {
    MarkNotified { at_ms: i64 },
    MarkAllSeen,
    MarkPageSeen { kind: ErpInboxKind },
    Clear,
}

#[boltffi::export]
impl Core {
    // --- Attendance & Timetable ---

    pub fn cached_attendance(&self, flow: String) -> Option<ErpAttendance> {
        self.0.cached_attendance(flow)
    }

    pub async fn fetch_attendance(&self, flow: String) -> Result<ErpAttendance, CoreError> {
        catch_async_result(self.0.fetch_attendance(flow)).await
    }

    pub fn cached_attendance_detail(
        &self,
        flow: String,
        course_key: String,
    ) -> Option<ErpAttendanceDetail> {
        self.0.cached_attendance_detail(flow, course_key)
    }

    pub async fn fetch_attendance_detail(
        &self,
        flow: String,
        course_key: String,
    ) -> Result<ErpAttendanceDetail, CoreError> {
        catch_async_result(self.0.fetch_attendance_detail(flow, course_key)).await
    }

    pub fn mismatched_attendance_details(&self, flow: String) -> Vec<String> {
        self.0.mismatched_attendance_details(flow)
    }

    pub fn attendance_outlook(&self, flow: String) -> Vec<CourseOutlook> {
        self.0.attendance_outlook(flow)
    }

    pub fn stale_attendance_details(&self, flow: String, from_day: i32, count: i32) -> Vec<String> {
        match day_window(from_day, count) {
            Some((from_day, count)) => self.0.stale_attendance_details(flow, from_day, count),
            None => Vec::new(),
        }
    }

    pub fn cached_timetable(&self, flow: String) -> Option<ErpTimetable> {
        self.0.cached_timetable(flow)
    }

    pub fn timetable_days(&self, flow: String, from_day: i32, count: i32) -> Vec<TimetableDay> {
        match day_window(from_day, count) {
            Some((from_day, count)) => self.0.timetable_days(flow, from_day, count),
            None => Vec::new(),
        }
    }

    pub async fn fetch_timetable(&self, flow: String) -> Result<ErpTimetable, CoreError> {
        catch_async_result(self.0.fetch_timetable(flow)).await
    }

    // --- Calendar, Marks, Exams, Grades & Profile ---

    pub fn cached_calendar(&self, flow: String) -> Option<ErpAcademicCalendar> {
        self.0.cached_calendar(flow)
    }

    pub async fn fetch_calendar(&self, flow: String) -> Result<ErpAcademicCalendar, CoreError> {
        catch_async_result(self.0.fetch_calendar(flow)).await
    }

    pub fn calendar_plan(&self, flow: String, at_ms: i64, rows: Vec<CalendarRow>) -> CalendarDiff {
        self.0.calendar_plan(flow, at_ms, rows)
    }

    pub fn cached_marks(&self, flow: String) -> Option<ErpInternalMarks> {
        self.0.cached_marks(flow)
    }

    pub async fn fetch_marks(&self, flow: String) -> Result<ErpInternalMarks, CoreError> {
        catch_async_result(self.0.fetch_marks(flow)).await
    }

    pub fn cached_exams(&self, flow: String) -> Option<ErpExamSchedule> {
        self.0.cached_exams(flow)
    }

    pub async fn fetch_exams(&self, flow: String) -> Result<ErpExamSchedule, CoreError> {
        catch_async_result(self.0.fetch_exams(flow)).await
    }

    pub fn cached_results(&self, flow: String) -> Option<ErpResults> {
        self.0.cached_results(flow)
    }

    pub async fn fetch_results(&self, flow: String) -> Result<ErpResults, CoreError> {
        catch_async_result(self.0.fetch_results(flow)).await
    }

    pub fn cached_profile(&self, flow: String) -> Option<ErpProfile> {
        self.0.cached_profile(flow)
    }

    // --- Wrapped ---

    pub fn cached_wrapped(&self, flow: String) -> Option<WrappedReport> {
        self.0.cached_wrapped(flow)
    }

    pub fn wrapped_stale(&self, flow: String, semester_id: String) -> WrappedStale {
        self.0.wrapped_stale(flow, semester_id)
    }

    pub async fn fetch_wrapped_previous(&self, flow: String) -> Result<(), CoreError> {
        catch_async_result(self.0.fetch_wrapped_previous(flow)).await
    }

    // --- Changes ---

    pub fn changes(&self, flow: String) -> Vec<ErpInboxChange> {
        self.0.changes(flow)
    }

    pub fn changes_to_notify(&self, flow: String) -> ErpInboxNotificationBatch {
        self.0.changes_to_notify(flow)
    }

    pub fn unseen_changes(&self, flow: String) -> u32 {
        self.0.unseen_changes(flow)
    }

    pub fn unseen_change_ids(&self, flow: String) -> Vec<String> {
        self.0.unseen_change_ids(flow)
    }

    pub fn changes_action(&self, flow: String, action: ChangesAction) {
        match action {
            ChangesAction::MarkNotified { at_ms } => self.0.mark_changes_notified(flow, at_ms),
            ChangesAction::MarkAllSeen => self.0.mark_changes_seen(flow),
            ChangesAction::MarkPageSeen { kind } => self.0.mark_page_seen(flow, kind),
            ChangesAction::Clear => self.0.clear_changes(flow),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::day_window;

    #[test]
    fn day_window_bounds_absurd_windows() {
        // The legit prefetch window passes through untouched.
        assert_eq!(day_window(20_454, 42), Some((20_454, 42)));
        // A corrupted count is capped, not materialised.
        assert_eq!(day_window(20_454, i32::MAX), Some((20_454, 366)));
        // Non-positive counts and pre-epoch starts are refused empty:
        // the analytics scan from i32::MIN would run ~2.1e9 iterations.
        assert_eq!(day_window(20_454, 0), None);
        assert_eq!(day_window(20_454, -7), None);
        assert_eq!(day_window(i32::MIN, 42), None);
        assert_eq!(day_window(-1, 42), None);
        assert_eq!(day_window(0, 1), Some((0, 1)));
        // An absurd far-future start is refused empty instead of handing
        // back a saturating-range-truncated agenda.
        assert_eq!(day_window(100_000, 42), Some((100_000, 42)));
        assert_eq!(day_window(100_001, 42), None);
        assert_eq!(day_window(i32::MAX, 42), None);
    }
}
