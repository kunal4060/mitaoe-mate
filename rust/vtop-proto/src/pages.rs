//! The requests for each signed-in VTOP page, byte for byte what the old
//! client sent, and machines for the pages that take more than one request.
//! Each `fn` returns the [`Request`]; [`crate::spec`] pairs it with its parser.

use crate::error::VtopResult;
use crate::http::{Request, Response, url_encode};
use crate::inputs::{BiometricDate, CourseId, CourseType, SemesterId};
use crate::machine::{Machine, Signed, Step, signed_page};
use crate::parser::calendar;
use crate::types::{AcademicCalendarData, CalendarEntry};

/// The calendar's "All Class Group (Combined)" option, which VTOP selects
/// by default.
const CALENDAR_CLASS_GROUP: &str = "COMB";

pub fn semesters(s: &Signed) -> Request {
    menu(s, "/vtop/academics/common/StudentTimeTable")
}

pub fn timetable(s: &Signed, semester: &SemesterId) -> Request {
    semester_post(s, "/vtop/processViewTimeTable", semester)
}

pub fn attendance(s: &Signed, semester: &SemesterId) -> Request {
    semester_post(s, "/vtop/processViewStudentAttendance", semester)
}

fn semester_post(s: &Signed, path: &str, semester: &SemesterId) -> Request {
    Request::post(
        s.url(path),
        format!(
            "_csrf={}&semesterSubId={}&authorizedID={}",
            url_encode(&s.csrf),
            url_encode(semester.as_str()),
            url_encode(&s.registration_number)
        ),
    )
}

pub fn full_attendance(
    s: &Signed,
    semester: &SemesterId,
    course: &CourseId,
    course_type: &CourseType,
) -> Request {
    Request::post(
        s.url("/vtop/processViewAttendanceDetail"),
        format!(
            "_csrf={}&semesterSubId={}&registerNumber={}&courseId={}&courseType={}&authorizedID={}",
            url_encode(&s.csrf),
            url_encode(semester.as_str()),
            url_encode(&s.registration_number),
            url_encode(course.as_str()),
            url_encode(course_type.as_str()),
            url_encode(&s.registration_number)
        ),
    )
}

/// The semester's calendar page: the class groups and one button per month.
pub fn calendar_months(s: &Signed, semester: &SemesterId) -> Request {
    Request::post(
        s.url("/vtop/getDateForSemesterPreview"),
        format!(
            "_csrf={}&paramReturnId=getDateForSemesterPreview&semSubId={}&authorizedID={}",
            url_encode(&s.csrf),
            url_encode(semester.as_str()),
            url_encode(&s.registration_number)
        ),
    )
}

/// One month of the calendar; `cal_date` is a `01-OCT-2026` from
/// [`calendar::parse_calendar_months`].
pub fn calendar_month(s: &Signed, semester: &SemesterId, cal_date: &str) -> Request {
    Request::post(
        s.url("/vtop/processViewCalendar"),
        format!(
            "_csrf={}&calDate={}&semSubId={}&classGroupId={}&authorizedID={}",
            url_encode(&s.csrf),
            url_encode(cal_date),
            url_encode(semester.as_str()),
            CALENDAR_CLASS_GROUP,
            url_encode(&s.registration_number)
        ),
    )
}

/// A menu page (`verifyMenu=true`), as the side menu opens it.
fn menu(s: &Signed, path: &str) -> Request {
    Request::post(
        s.url(path),
        format!(
            "verifyMenu=true&authorizedID={}&_csrf={}&nocache=@(new Date().getTime())",
            url_encode(&s.registration_number),
            url_encode(&s.csrf),
        ),
    )
}

pub fn profile(s: &Signed) -> Request {
    menu(s, "/vtop/studentsRecord/StudentProfileAllView")
}

pub fn mentor_details(s: &Signed) -> Request {
    menu(s, "/vtop/proctor/viewProctorDetails")
}

pub fn mentor_messages(s: &Signed) -> Request {
    menu(s, "/vtop/proctor/viewMessagesSendByProctor")
}

pub fn grade_history(s: &Signed) -> Request {
    menu(s, "/vtop/examinations/examGradeView/StudentGradeHistory")
}

/// An examinations page: a multipart form of the semester.
fn semester_form(s: &Signed, path: &str, semester: &SemesterId) -> Request {
    Request::multipart(
        s.url(path),
        &[
            ("authorizedID", &s.registration_number),
            ("semesterSubId", semester.as_str()),
            ("_csrf", &s.csrf),
        ],
    )
}

pub fn marks(s: &Signed, semester: &SemesterId) -> Request {
    semester_form(s, "/vtop/examinations/doStudentMarkView", semester)
}

pub fn exam_schedule(s: &Signed, semester: &SemesterId) -> Request {
    semester_form(
        s,
        "/vtop/examinations/doSearchExamScheduleForStudent",
        semester,
    )
}

pub fn grade_view(s: &Signed, semester: &SemesterId) -> Request {
    semester_form(
        s,
        "/vtop/examinations/examGradeView/doStudentGradeView",
        semester,
    )
}

pub fn grade_view_details(s: &Signed, semester: &SemesterId, course: &CourseId) -> Request {
    Request::form(
        s.url("/vtop/examinations/examGradeView/getGradeViewDetails"),
        &[
            ("authorizedID", &s.registration_number),
            ("x", "codex"),
            ("semesterSubId", semester.as_str()),
            ("courseId", course.as_str()),
            ("_csrf", &s.csrf),
        ],
    )
}

pub fn biometric(s: &Signed, date: &BiometricDate) -> Request {
    Request::form(
        s.url("/vtop/getStudBioHistory"),
        &[
            ("_csrf", &s.csrf),
            ("fromDate", date.as_str()),
            ("authorizedID", &s.registration_number),
        ],
    )
}

/// Every month of the semester's calendar: the month list, then one request
/// per month, sorted by date. With `cached_past` set ([`Self::incremental`]),
/// past months strictly before `current_ym` that already have cached entries are
/// reused without re-fetching from VTOP.
pub struct AcademicCalendar {
    signed: Signed,
    semester: SemesterId,
    now_unix: u64,
    /// Months still to fetch, last first; `None` until the list arrives.
    months: Option<Vec<String>>,
    /// The month the last request asked for.
    asked: String,
    entries: Vec<CalendarEntry>,
    /// Optional `(cached_entries, current_ym)` for incremental past-month reuse.
    incremental: Option<(Vec<CalendarEntry>, (u32, u32))>,
}

/// `(year, month 1-12)` of an ISO `YYYY-MM-DD` calendar entry date.
/// The whole date must be real: a cached `2026-07-99` or `2026-13-01`
/// must not count as July's (or any month's) cached entries and keep
/// that month from being fetched fresh.
fn entry_ym(date: &str) -> Option<(u32, u32)> {
    let days = crate::dates::parse_iso_date(date)?;
    let (year, month, _) = crate::dates::civil_date(days);
    Some((u32::try_from(year).ok()?, u32::try_from(month).ok()?))
}

impl AcademicCalendar {
    pub fn new(signed: Signed, semester: SemesterId, now_unix: u64) -> Self {
        Self {
            signed,
            semester,
            now_unix,
            months: None,
            asked: String::new(),
            entries: Vec::new(),
            incremental: None,
        }
    }

    /// Reuses cached entries for months strictly before `current_ym` (`(year, month)` 1-12)
    /// when VTOP still lists those months and the cache already holds entries for them.
    pub fn incremental(
        signed: Signed,
        semester: SemesterId,
        now_unix: u64,
        cached_entries: Vec<CalendarEntry>,
        current_ym: (u32, u32),
    ) -> Self {
        Self {
            signed,
            semester,
            now_unix,
            months: None,
            asked: String::new(),
            entries: Vec::new(),
            incremental: Some((cached_entries, current_ym)),
        }
    }

    fn next(&mut self) -> Step<AcademicCalendarData> {
        let Some(cal_date) = self.months.as_mut().and_then(Vec::pop) else {
            let mut entries = std::mem::take(&mut self.entries);
            entries.sort_by(|a, b| a.date.cmp(&b.date));
            return Step::Done(Ok(AcademicCalendarData {
                entries,
                semester_id: self.semester.as_str().to_string(),
                update_time: self.now_unix,
            }));
        };
        let request = calendar_month(&self.signed, &self.semester, &cal_date);
        self.asked = cal_date;
        Step::Send(request)
    }

    fn read(&mut self, response: &Response) -> VtopResult<()> {
        let page = signed_page(response)?;
        match &self.months {
            None => {
                // A month listed twice would be fetched twice (or its
                // cached entries pushed twice). Key on (year, month), not
                // the raw `calDate` spelling (`1-oct-2026` == `01-OCT-2026`).
                let mut listed = calendar::parse_calendar_months(&page);
                let mut seen = std::collections::HashSet::new();
                listed.retain(|month| match calendar::month_of(month) {
                    Some(ym) => seen.insert(ym),
                    None => true,
                });
                let mut months = if let Some((cached, current_ym)) = self.incremental.take() {
                    let mut to_fetch = Vec::with_capacity(listed.len());
                    for cal_date in listed {
                        let reused = calendar::month_of(&cal_date).is_some_and(|ym| {
                            if ym >= current_ym {
                                return false;
                            }
                            let mut kept = false;
                            for entry in &cached {
                                if entry_ym(&entry.date) == Some(ym) {
                                    self.entries.push(entry.clone());
                                    kept = true;
                                }
                            }
                            kept
                        });
                        if !reused {
                            to_fetch.push(cal_date);
                        }
                    }
                    to_fetch
                } else {
                    listed
                };
                months.reverse();
                self.months = Some(months);
            }
            Some(_) => self
                .entries
                .extend(calendar::parse_calendar_month(&page, &self.asked)),
        }
        Ok(())
    }
}

impl Machine for AcademicCalendar {
    type Output = AcademicCalendarData;

    fn start(&mut self) -> Step<AcademicCalendarData> {
        Step::Send(calendar_months(&self.signed, &self.semester))
    }

    fn feed(&mut self, response: Response) -> Step<AcademicCalendarData> {
        match self.read(&response) {
            Ok(()) => self.next(),
            Err(error) => Step::Done(Err(error)),
        }
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "page machine tests read HTML fixtures from tests/fixtures"
)]
mod tests {
    use super::*;
    use crate::error::VtopError;

    fn signed() -> Signed {
        Signed {
            base_url: "https://vtop.example".into(),
            csrf: "c".into(),
            registration_number: "22BCE0001".into(),
        }
    }

    fn page(html: &str) -> Response {
        Response {
            status: 200,
            headers: Vec::new(),
            url: "https://vtop.example/vtop/x".into(),
            body: html.as_bytes().to_vec(),
        }
    }

    fn body(request: &Request) -> &str {
        std::str::from_utf8(&request.body).unwrap()
    }

    #[test]
    fn bodies_match_the_old_client() {
        let s = signed();
        let sem = SemesterId::parse("AP2026").unwrap();
        assert_eq!(
            body(&timetable(&s, &sem)),
            "_csrf=c&semesterSubId=AP2026&authorizedID=22BCE0001"
        );
        assert_eq!(
            timetable(&s, &sem).url,
            "https://vtop.example/vtop/processViewTimeTable"
        );
        assert_eq!(
            body(&semesters(&s)),
            "verifyMenu=true&authorizedID=22BCE0001&_csrf=c&nocache=@(new Date().getTime())"
        );
        assert_eq!(
            body(&calendar_month(&s, &sem, "01-OCT-2026")),
            "_csrf=c&calDate=01-OCT-2026&semSubId=AP2026&classGroupId=COMB&authorizedID=22BCE0001"
        );
    }

    #[test]
    fn calendar_asks_for_each_month_in_order() {
        let months = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/calendar_months.html"
        ))
        .unwrap();
        let listed = calendar::parse_calendar_months(&months);
        assert!(listed.len() > 1, "fixture lists months");
        let mut machine = AcademicCalendar::new(
            signed(),
            SemesterId::parse("AP2026").unwrap(),
            1_700_000_000,
        );
        assert!(
            matches!(machine.start(), Step::Send(ref r) if r.url.ends_with("/getDateForSemesterPreview"))
        );
        let mut step = machine.feed(page(&months));
        let mut asked = Vec::new();
        while let Step::Send(request) = step {
            asked.push(
                body(&request)
                    .split('&')
                    .nth(1)
                    .unwrap()
                    .trim_start_matches("calDate=")
                    .to_string(),
            );
            step = machine.feed(page("<table></table>"));
        }
        assert_eq!(
            asked,
            listed.iter().map(|m| url_encode(m)).collect::<Vec<_>>()
        );
        assert!(matches!(step, Step::Done(Ok(_))));
    }

    #[test]
    fn entry_ym_needs_a_real_date() {
        assert_eq!(entry_ym("2026-07-15"), Some((2026, 7)));
        assert_eq!(entry_ym("2026-07-99"), None);
        assert_eq!(entry_ym("2026-13-01"), None);
        assert_eq!(entry_ym("2026-02-29"), None);
    }

    #[test]
    fn calendar_stops_on_an_expired_session() {
        let mut machine = AcademicCalendar::new(
            signed(),
            SemesterId::parse("AP2026").unwrap(),
            1_700_000_000,
        );
        machine.start();
        let expired = Response {
            status: 302,
            headers: vec![("Location".into(), "/vtop/login".into())],
            url: "https://vtop.example/vtop/x".into(),
            body: Vec::new(),
        };
        assert!(matches!(
            machine.feed(expired),
            Step::Done(Err(VtopError::SessionExpired))
        ));
    }

    #[test]
    fn incremental_calendar_skips_cached_past_months() {
        let months = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/calendar_months.html"
        ))
        .unwrap();
        // Fixture lists JUL, AUG, SEP, OCT, NOV, DEC 2026.
        // Cache already holds JUL, AUG, SEP, OCT; current month is NOV 2026.
        let cached = vec![
            CalendarEntry {
                date: "2026-07-15".into(),
                kind: "Instructional Day".into(),
                group: "ALL".into(),
                note: String::new(),
            },
            CalendarEntry {
                date: "2026-08-15".into(),
                kind: "Holiday".into(),
                group: "ALL".into(),
                note: "Independence Day".into(),
            },
            CalendarEntry {
                date: "2026-09-10".into(),
                kind: "Instructional Day".into(),
                group: "ALL".into(),
                note: String::new(),
            },
            CalendarEntry {
                date: "2026-10-02".into(),
                kind: "Holiday".into(),
                group: "ALL".into(),
                note: String::new(),
            },
        ];
        let mut machine = AcademicCalendar::incremental(
            signed(),
            SemesterId::parse("AP2026").unwrap(),
            1_700_000_000,
            cached,
            (2026, 11),
        );
        assert!(
            matches!(machine.start(), Step::Send(ref r) if r.url.ends_with("/getDateForSemesterPreview"))
        );
        let mut step = machine.feed(page(&months));
        let mut asked = Vec::new();
        while let Step::Send(request) = step {
            asked.push(
                body(&request)
                    .split('&')
                    .nth(1)
                    .unwrap()
                    .trim_start_matches("calDate=")
                    .to_string(),
            );
            step = machine.feed(page("<table></table>"));
        }
        assert_eq!(asked, vec!["01-NOV-2026", "01-DEC-2026"]);
        let Step::Done(Ok(data)) = step else {
            panic!("expected Done(Ok)");
        };
        assert_eq!(data.entries.len(), 4);
        assert_eq!(data.entries[0].date, "2026-07-15");
        assert_eq!(data.entries[3].date, "2026-10-02");
    }
}
