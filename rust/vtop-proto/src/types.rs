use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClassKind {
    Theory,
    Lab,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FullAttendanceRecord {
    pub serial: String,
    pub date: String,
    pub slot: String,
    pub day_time: String,
    pub status: String,
    pub remark: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FullAttendanceData {
    pub records: Vec<FullAttendanceRecord>,
    pub semester_id: String,
    pub update_time: u64,
    pub course_id: String,
    pub course_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttendanceRecord {
    pub serial: String,
    pub category: String,
    pub course_name: String,
    pub course_code: String,
    pub course_type: String,
    pub faculty_detail: String,
    pub classes_attended: String,
    pub total_classes: String,
    pub attendance_percentage: String,
    pub attendence_fat_cat: String,
    pub debar_status: String,
    pub course_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttendanceData {
    pub records: Vec<AttendanceRecord>,
    pub semester_id: String,
    pub update_time: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BiometricRecord {
    pub serial: String,
    pub punch_date: String,
    pub punch_time: String,
    pub venue: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BiometricData {
    pub records: Vec<BiometricRecord>,
    pub requested_date: String,
    pub update_time: u64,
}

/// One row of the student profile: VTOP's label and its value, as shown.
/// `Debug` hides the value: a profile row can be an Aadhaar, PAN,
/// passport or bank-account number, and a mentor row a private message.
#[derive(Clone, Serialize, Deserialize)]
pub struct ProfileField {
    pub label: String,
    pub value: String,
}

impl std::fmt::Debug for ProfileField {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ProfileField")
            .field("label", &self.label)
            .field("value", &"<redacted>")
            .finish()
    }
}

/// A run of fields under one sub-heading ("CURRENT ADDRESS", "FATHER
/// DETAILS"); the first group of a section has an empty title.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileGroup {
    pub title: String,
    pub fields: Vec<ProfileField>,
}

/// One of the profile's sections ("PERSONAL INFORMATION", "PROCTOR
/// INFORMATION", ...), kept in VTOP's order and wording so a field VTOP
/// adds shows up without a change here.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileSection {
    pub title: String,
    pub groups: Vec<ProfileGroup>,
}

/// `Debug` shows presence and counts only: the sections hold identity
/// numbers and addresses, and the photo is the student's face as base64.
#[derive(Clone, Serialize, Deserialize)]
pub struct StudentProfile {
    pub name: String,
    pub registration_number: String,
    pub vit_email: String,
    pub program: String,
    pub school: String,
    /// The photo as base64 (JPEG), without the `data:` prefix; empty when
    /// VTOP has none.
    #[serde(default)]
    pub photo: String,
    pub sections: Vec<ProfileSection>,
    pub update_time: u64,
}

impl std::fmt::Debug for StudentProfile {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("StudentProfile")
            .field("name", &!self.name.is_empty())
            .field("registration_number", &!self.registration_number.is_empty())
            .field("vit_email", &!self.vit_email.is_empty())
            .field("program", &self.program)
            .field("school", &self.school)
            .field("photo_len", &self.photo.len())
            .field("sections", &self.sections.len())
            .field("update_time", &self.update_time)
            .finish()
    }
}

/// One message from the mentor: the message table's headings and this
/// row's cells, in order.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MentorMessage {
    pub fields: Vec<ProfileField>,
}

/// The mentor (proctor) and the messages they sent, which VTOP drops after
/// a week.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MentorData {
    pub details: Vec<ProfileField>,
    pub messages: Vec<MentorMessage>,
    pub update_time: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimetableSlot {
    pub serial: String,
    pub day: String,
    pub slot: String,
    pub course_code: String,
    pub course_type: String,
    pub room_no: String,
    pub block: String,
    pub start_time: String,
    pub end_time: String,
    pub name: String,
    pub kind: ClassKind,
    pub faculty: String,
    #[serde(default)]
    pub credits: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimetableCourse {
    pub course_code: String,
    pub name: String,
    pub course_type: String,
    /// Defaulted so a cache written before credits were kept still reads.
    #[serde(default)]
    pub credits: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimetableData {
    pub slots: Vec<TimetableSlot>,
    #[serde(default)]
    pub courses: Vec<TimetableCourse>,
    pub semester_id: String,
    pub update_time: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarksRecord {
    pub serial: String,
    pub coursecode: String,
    pub coursetitle: String,
    pub coursetype: String,
    pub faculity: String,
    pub slot: String,
    pub marks: Vec<MarksRecordEach>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarksRecordEach {
    pub serial: String,
    pub markstitle: String,
    pub maxmarks: String,
    pub weightage: String,
    pub status: String,
    pub scoredmark: String,
    pub weightagemark: String,
    pub remark: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarksData {
    pub records: Vec<MarksRecord>,
    pub semester_id: String,
    pub update_time: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExamScheduleRecord {
    pub serial: String,
    pub slot: String,
    pub course_name: String,
    pub course_code: String,
    pub course_type: String,
    pub course_id: String,
    pub exam_date: String,
    pub exam_session: String,
    pub reporting_time: String,
    pub exam_time: String,
    pub venue: String,
    pub seat_location: String,
    pub seat_no: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PerExamScheduleRecord {
    pub records: Vec<ExamScheduleRecord>,
    pub exam_type: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExamScheduleData {
    pub exams: Vec<PerExamScheduleRecord>,
    pub semester_id: String,
    pub update_time: u64,
}

/// One event on one day of the academic calendar, e.g. "Holiday" for
/// "General (Semester)" with the note "Deepavali". A day can carry several.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalendarEntry {
    /// `YYYY-MM-DD`.
    pub date: String,
    /// "Instructional Day", "Holiday", "No Instructional Day", "CAT - I", ...
    pub kind: String,
    /// The class group the event applies to, e.g. "General (Semester)".
    pub group: String,
    /// The bracketed note without brackets: "WorkingDay", "LAB FAT", ...
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AcademicCalendarData {
    /// Every dated entry of every month of the semester, in date order.
    pub entries: Vec<CalendarEntry>,
    pub semester_id: String,
    pub update_time: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SemesterInfo {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SemesterData {
    pub semesters: Vec<SemesterInfo>,
    pub update_time: u64,
}

/// `Debug` hides the value: a persisted header can be a cookie or CSRF header.
#[derive(Clone, Serialize, Deserialize)]
pub struct PersistedHeader {
    pub name: String,
    pub value: String,
}

impl std::fmt::Debug for PersistedHeader {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PersistedHeader")
            .field("name", &self.name)
            .field("value", &"<redacted>")
            .finish()
    }
}

/// `Debug` hides the cookie value.
#[derive(Clone, Serialize, Deserialize)]
pub struct PersistedCookie {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub path: String,
    pub expires_at_epoch_ms: Option<u64>,
    pub secure: bool,
    pub http_only: bool,
    pub same_site: Option<String>,
    pub host_only: bool,
    pub persistent: bool,
}

impl std::fmt::Debug for PersistedCookie {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PersistedCookie")
            .field("name", &self.name)
            .field("value", &"<redacted>")
            .field("domain", &self.domain)
            .field("path", &self.path)
            .field("expires_at_epoch_ms", &self.expires_at_epoch_ms)
            .field("secure", &self.secure)
            .field("http_only", &self.http_only)
            .field("same_site", &self.same_site)
            .field("host_only", &self.host_only)
            .field("persistent", &self.persistent)
            .finish()
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct PersistedVtopSession {
    pub username: String,
    pub saved_at_epoch_ms: u64,
    pub cookies: Option<String>,
    /// Saved with the cookies so a restore can skip validating them.
    #[serde(default)]
    pub csrf_token: Option<String>,
    #[serde(default)]
    pub registration_number: Option<String>,
    /// Unix seconds of the last real login (not of the save).
    #[serde(default)]
    pub logged_in_at: Option<u64>,
}

impl std::fmt::Debug for PersistedVtopSession {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never the cookie values or the CSRF token.
        formatter
            .debug_struct("PersistedVtopSession")
            .field("username_len", &self.username.len())
            .field("saved_at_epoch_ms", &self.saved_at_epoch_ms)
            .field("cookies", &self.cookies.as_deref().map(CookieNames))
            .field("csrf_token", &self.csrf_token.is_some())
            .field("registration_number", &self.registration_number.is_some())
            .field("logged_in_at", &self.logged_in_at)
            .finish()
    }
}

/// A `Cookie` header as its cookie names and value lengths, for `Debug`: never the values.
pub struct CookieNames<'a>(pub &'a str);

impl std::fmt::Debug for CookieNames<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let cookies = self
            .0
            .split(';')
            .map(str::trim)
            .filter(|pair| !pair.is_empty());
        formatter
            .debug_list()
            .entries(cookies.map(|pair| match pair.split_once('=') {
                // Only a plausible cookie name (an RFC 6265 token) is
                // printed: anything else before the `=` might itself be
                // a bare secret value that happens to contain one.
                Some((name, value))
                    if !name.is_empty()
                        && name.len() <= 64
                        && name.bytes().all(|byte| {
                            byte.is_ascii_alphanumeric()
                                || matches!(
                                    byte,
                                    b'!' | b'#'
                                        | b'$'
                                        | b'%'
                                        | b'&'
                                        | b'\''
                                        | b'*'
                                        | b'+'
                                        | b'-'
                                        | b'.'
                                        | b'^'
                                        | b'_'
                                        | b'`'
                                        | b'|'
                                        | b'~'
                                )
                        }) =>
                {
                    format!("{name}({}B)", value.len())
                }
                _ => format!("?({}B)", pair.len()),
            }))
            .finish()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GradeCourseRecord {
    pub serial: String,
    pub course_code: String,
    pub course_title: String,
    pub course_type: String,
    pub grading_type: String,
    pub grand_total: String,
    pub grade: String,
    pub course_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GradeViewData {
    pub courses: Vec<GradeCourseRecord>,
    pub semesters: Vec<SemesterInfo>,
    pub semester_id: String,
    pub update_time: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GradeDetailMark {
    pub serial: String,
    pub mark_title: String,
    pub max_mark: String,
    pub weightage: String,
    pub status: String,
    pub scored_mark: String,
    pub weightage_mark: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GradeRange {
    pub grade: String,
    pub range: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GradeDetailsData {
    pub semester_id: String,
    pub course_id: String,
    pub class_number: String,
    pub class_course_type: String,
    pub grand_total: String,
    pub marks: Vec<GradeDetailMark>,
    pub grade_ranges: Vec<GradeRange>,
    pub update_time: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GradeHistoryStudentInfo {
    pub reg_no: String,
    pub name: String,
    pub programme_branch: String,
    pub programme_mode: String,
    pub study_system: String,
    pub gender: String,
    pub year_joined: String,
    pub edu_status: String,
    pub school: String,
    pub campus: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GradeHistoryAttempt {
    pub course_code: String,
    pub course_title: String,
    pub course_type: String,
    pub credits: String,
    pub grade: String,
    pub exam_month: String,
    pub result_declared: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GradeHistoryRecord {
    pub serial: String,
    pub course_code: String,
    pub course_title: String,
    pub course_type: String,
    pub credits: String,
    pub grade: String,
    pub exam_month: String,
    pub result_declared: String,
    pub course_distribution: String,
    #[serde(default)]
    pub attempts: Vec<GradeHistoryAttempt>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GradeHistoryCgpa {
    pub credits_registered: String,
    pub credits_earned: String,
    pub cgpa: String,
    pub s_grades: String,
    pub a_grades: String,
    pub b_grades: String,
    pub c_grades: String,
    pub d_grades: String,
    pub e_grades: String,
    pub f_grades: String,
    pub n_grades: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GradeHistoryData {
    pub student: GradeHistoryStudentInfo,
    pub records: Vec<GradeHistoryRecord>,
    pub cgpa: GradeHistoryCgpa,
    pub update_time: u64,
}

/// The student details VTOP pre-fills on an outing form and expects back
/// when it is submitted. Only present while VTOP is taking applications.
/// `Debug` hides the name, register number and parent contact number.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutingStudent {
    pub registration_number: String,
    pub name: String,
    pub application_no: String,
    pub gender: String,
    pub hostel_block: String,
    pub room_number: String,
    pub parent_contact_number: String,
}

impl std::fmt::Debug for OutingStudent {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("OutingStudent")
            .field("registration_number", &!self.registration_number.is_empty())
            .field("name", &!self.name.is_empty())
            .field("application_no", &!self.application_no.is_empty())
            .field("hostel_block", &self.hostel_block)
            .field("room_number", &self.room_number)
            .field(
                "parent_contact_number",
                &!self.parent_contact_number.is_empty(),
            )
            .finish()
    }
}

/// A `<select>` option: what VTOP expects back and what it shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutingOption {
    pub value: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneralOutingRecord {
    pub serial: String,
    pub place: String,
    pub purpose: String,
    /// `YYYY-MM-DD`.
    pub from_date: String,
    /// `hh:mm AM`, as VTOP shows it.
    pub from_time: String,
    pub to_date: String,
    /// Empty on some older requests.
    pub to_time: String,
    pub status: String,
    /// The leave pass id, set once the request is accepted.
    pub pass_id: String,
    /// The id VTOP's delete button carries, set only while VTOP lets the
    /// request be cancelled (before the mentor approves it).
    #[serde(default)]
    pub cancel_id: String,
}

/// The general outing page: the form's limits and the student's requests.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneralOutingData {
    /// `None` when VTOP is not taking applications.
    pub student: Option<OutingStudent>,
    /// VTOP's own message for why the form is shut, if it gave one.
    pub notice: String,
    pub records: Vec<GeneralOutingRecord>,
    /// The hours (24 h) offered for leaving and for coming back. The last
    /// hour of each only allows minute 00.
    pub out_hours: Vec<u8>,
    pub in_hours: Vec<u8>,
    pub place_max_length: u32,
    pub purpose_max_length: u32,
    /// How many days ahead the leaving date may be.
    pub max_days_ahead: u32,
    /// How many days after leaving the return date may be.
    pub max_days_away: u32,
    pub update_time: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeekendOutingRecord {
    pub serial: String,
    pub hostel_block: String,
    pub room_number: String,
    pub place: String,
    pub purpose: String,
    pub time_slot: String,
    /// `YYYY-MM-DD`.
    pub date: String,
    pub status: String,
    /// The outing form id, set once the request is accepted.
    pub pass_id: String,
    /// The id VTOP's delete button carries, set only while VTOP lets the
    /// request be cancelled.
    #[serde(default)]
    pub cancel_id: String,
}

/// The weekend outing page: the form's choices and the student's requests.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeekendOutingData {
    /// `None` when VTOP is not taking applications.
    pub student: Option<OutingStudent>,
    pub notice: String,
    pub records: Vec<WeekendOutingRecord>,
    pub places: Vec<OutingOption>,
    pub time_slots: Vec<OutingOption>,
    pub purpose_max_length: u32,
    /// How many days ahead the outing date may be.
    pub max_days_ahead: u32,
    /// Days an outing may fall on, `0` = Sunday … `6` = Saturday.
    pub weekdays: Vec<u8>,
    pub update_time: u64,
}

/// What came of cancelling an outing request.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutingCancelResult {
    /// The request is gone from the list.
    pub cancelled: bool,
    pub message: String,
}

/// What came of an outing application.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutingApplyResult {
    /// The request now shows in the list.
    pub applied: bool,
    /// VTOP's message, or ours when it gave none.
    pub message: String,
}

/// A course the student is registered for, as the course page lists it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoursePageCourse {
    /// What the course page posts to list the course's classes.
    pub id: String,
    pub code: String,
    pub title: String,
    /// Short type: `ETH`, `ELA`, `TH`, `EPJ`...
    pub course_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoursePageCourses {
    pub semester_id: String,
    pub courses: Vec<CoursePageCourse>,
    pub update_time: u64,
}

/// One class (section) of a course: its slot and faculty.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoursePageClass {
    pub class_id: String,
    /// The faculty's employee id, which opens the class's lecture plan.
    pub erp_id: String,
    pub class_group: String,
    pub course_code: String,
    pub course_title: String,
    /// Long type, e.g. "Embedded Theory".
    pub course_type: String,
    pub slot: String,
    pub faculty: String,
    pub faculty_school: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoursePageClasses {
    pub semester_id: String,
    pub course_id: String,
    pub classes: Vec<CoursePageClass>,
    pub update_time: u64,
}

/// A file link on the course page; `path` is what to download.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CourseMaterial {
    pub label: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CourseLecture {
    pub serial: String,
    /// `YYYY-MM-DD`.
    pub date: String,
    /// `TUE`.
    pub day: String,
    pub topic: String,
    pub materials: Vec<CourseMaterial>,
}

/// A class's lecture plan and its downloads.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoursePageDetail {
    pub semester_id: String,
    pub class: CoursePageClass,
    /// Course id used by the syllabus, e.g. `AM_CSE4007_00100`.
    pub course_id: String,
    pub all_materials_path: String,
    pub general_materials_path: String,
    pub syllabus_path: String,
    pub has_course_plan: bool,
    pub lectures: Vec<CourseLecture>,
    pub update_time: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookie_debug_never_prints_a_value() {
        let shown = format!("{:?}", CookieNames("JSESSIONID=secret; theme=dark"));
        assert_eq!(shown, r#"["JSESSIONID(6B)", "theme(4B)"]"#);
        // A bare secret containing `=` is not a name to print.
        let shown = format!("{:?}", CookieNames("s3cr3t value=with-equals"));
        assert!(!shown.contains("s3cr3t"), "{shown}");
        let shown = format!("{:?}", CookieNames("bare-secret"));
        assert!(!shown.contains("bare-secret"), "{shown}");
    }

    #[test]
    fn profile_debug_never_prints_identity_values_or_photo() {
        let profile = StudentProfile {
            name: "Jane Doe".into(),
            registration_number: "24ABC0001".into(),
            vit_email: "jane@example.test".into(),
            program: "BTECH".into(),
            school: "SCOPE".into(),
            photo: "base64-face".into(),
            sections: vec![ProfileSection {
                title: "PERSONAL".into(),
                groups: vec![ProfileGroup {
                    title: String::new(),
                    fields: vec![ProfileField {
                        label: "AADHAAR NUMBER".into(),
                        value: "1234 5678 9012".into(),
                    }],
                }],
            }],
            update_time: 0,
        };
        let shown = format!("{profile:?} {:?}", profile.sections[0].groups[0].fields[0]);
        for secret in [
            "Jane Doe",
            "24ABC0001",
            "jane@example.test",
            "base64-face",
            "1234",
        ] {
            assert!(!shown.contains(secret), "{shown}");
        }
        let outing = OutingStudent {
            parent_contact_number: "9876543210".into(),
            ..OutingStudent::default()
        };
        assert!(!format!("{outing:?}").contains("9876543210"));
    }

    #[test]
    fn timetable_course_without_credits_still_reads() {
        let course: TimetableCourse = serde_json::from_str(
            r#"{"course_code":"CSE1001","name":"Programming","course_type":"ETH"}"#,
        )
        .expect("old cache shape");
        assert_eq!(course.credits, "");
    }
}
