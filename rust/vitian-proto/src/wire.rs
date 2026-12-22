//! The requests VITian takes and the answers it gives, for signing in and the pages the app reads
//! from it. Keys every mapper relies on are required, so a renamed one fails to parse instead of
//! reading as blank.

use std::fmt;
use std::marker::PhantomData;

use serde::de::{DeserializeOwned, Error as _, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::crypto::{aes_decrypt, aes_encrypt, encrypt_credentials};
use crate::{DEFAULT_URL_PATH, VITIAN_ORIGIN, VitianError};

/// A signed-in call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Endpoint {
    SemesterList,
    AttendanceView,
    AttendanceCalculator,
    AllDayTimetable,
    RegisteredCourses,
    ActiveSemMarks,
    ExamSchedule,
    ProctorDetail,
    ProctorMessage,
    LogOut,
}

impl Endpoint {
    pub const fn name(self) -> &'static str {
        match self {
            Self::SemesterList => "getSemesterList",
            Self::AttendanceView => "attendanceView",
            Self::AttendanceCalculator => "acadAttendanceCalculator",
            Self::AllDayTimetable => "allDayTimetable",
            Self::RegisteredCourses => "studentRegisteredCourse",
            Self::ActiveSemMarks => "activeSemMarkView",
            Self::ExamSchedule => "examScheduleView",
            Self::ProctorDetail => "proctorDetail",
            Self::ProctorMessage => "proctorMessage",
            Self::LogOut => "logOut",
        }
    }

    /// Where to post it, under the `url_path` that `submitOtp` gave. The
    /// path is server-supplied and the request carries the session key, so
    /// anything that is not plain path segments (traversal, query, fragment,
    /// empty) falls back to the default instead of being followed.
    pub fn url(self, url_path: &str) -> String {
        let trimmed = url_path.trim().trim_matches('/');
        // A real path is short; a server-supplied one of any length must not
        // become a request URL of any length.
        let plain = trimmed.len() <= 128
            && !trimmed.is_empty()
            && trimmed.split('/').all(|segment| {
                !segment.is_empty()
                    && segment != "."
                    && segment != ".."
                    && segment.bytes().all(|b| {
                        b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~')
                    })
            });
        let base = if plain {
            trimmed
        } else {
            DEFAULT_URL_PATH.trim_matches('/')
        };
        format!("{VITIAN_ORIGIN}{base}/{}", self.name())
    }
}

/// Mode A: `{"encData": ...}`, the payload's JSON encrypted.
pub fn encrypted_body(payload: &impl Serialize) -> Result<String, VitianError> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Encrypted {
        enc_data: String,
    }
    let enc_data = aes_encrypt(&serde_json::to_string(payload)?)?;
    Ok(serde_json::to_string(&Encrypted { enc_data })?)
}

/// Mode C: the payload as plain JSON.
pub fn plain_body(payload: &impl Serialize) -> Result<String, VitianError> {
    Ok(serde_json::to_string(payload)?)
}

/// A request to [`crate::APP_LOGIN_PATH`], sent as [`encrypted_body`]. No `Debug`: it holds the
/// credentials or the OTP.
#[derive(Serialize)]
#[serde(
    tag = "encryption",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum AuthRequest {
    Login {
        user_enc: String,
        #[serde(flatten)]
        device: Device,
    },
    SubmitOtp {
        user_name: String,
        otp_text: String,
        #[serde(flatten)]
        device: Device,
    },
    ResendOtp {
        user_name: String,
        otp_text: String,
        #[serde(flatten)]
        device: Device,
    },
}

/// What each [`AuthRequest`] says about the phone.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    device_type: &'static str,
    fcm_token: String,
    mobile: &'static str,
}

impl Device {
    /// `fcm_token` may be any text that is not empty, the same from sign-in to OTP.
    fn new(fcm_token: &str) -> Self {
        Self {
            device_type: "android",
            fcm_token: fcm_token.into(),
            mobile: "",
        }
    }
}

impl AuthRequest {
    pub fn login(username: &str, password: &str, fcm_token: &str) -> Result<Self, VitianError> {
        Ok(Self::Login {
            user_enc: encrypt_credentials(username, password)?,
            device: Device::new(fcm_token),
        })
    }

    /// `reg_no` is [`LoginResponse::reg_no`]: what the student typed is refused.
    pub fn submit_otp(reg_no: &str, otp: &str, fcm_token: &str) -> Self {
        Self::SubmitOtp {
            user_name: reg_no.into(),
            otp_text: otp.trim().into(),
            device: Device::new(fcm_token),
        }
    }

    pub fn resend_otp(reg_no: &str, fcm_token: &str) -> Self {
        Self::ResendOtp {
            user_name: reg_no.into(),
            otp_text: " ".into(),
            device: Device::new(fcm_token),
        }
    }

    pub fn body(&self) -> Result<String, VitianError> {
        encrypted_body(self)
    }
}

/// The body of every signed-in call but the attendance calculator, sent as [`plain_body`].
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StudentRequest<'a> {
    pub appl_no: &'a str,
}

/// The body of [`Endpoint::AttendanceCalculator`], from [`VitianAttendanceMeta::request`].
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttendanceCalculatorRequest<'a> {
    appl_no: &'a str,
    semester_sub_id: &'a str,
    class_id: &'a str,
    attendance_slot: &'a str,
    pattern_id: i64,
    course_id: &'a str,
    course_type: &'a str,
    class_grp_id: &'a str,
}

/// The ids a course's class-by-class attendance is asked for with, which VTOP's attendance page
/// has no room for: kept beside it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VitianAttendanceMeta {
    pub course_id: String,
    pub course_type: String,
    pub semester_sub_id: String,
    pub class_id: String,
    pub attendance_slot: String,
    pub pattern_id: i64,
    pub class_group_id: String,
}

impl VitianAttendanceMeta {
    pub fn request<'a>(&'a self, appl_no: &'a str) -> AttendanceCalculatorRequest<'a> {
        AttendanceCalculatorRequest {
            appl_no,
            semester_sub_id: &self.semester_sub_id,
            class_id: &self.class_id,
            attendance_slot: &self.attendance_slot,
            pattern_id: self.pattern_id,
            course_id: &self.course_id,
            course_type: &self.course_type,
            class_grp_id: &self.class_group_id,
        }
    }
}

/// A value VITian sends as text, a number, a flag or null (blank), spaces tidied as VTOP's
/// parsers do.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Text(pub String);

impl std::ops::Deref for Text {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self)
    }
}

impl<'de> Deserialize<'de> for Text {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Self(match Value::deserialize(d)? {
            Value::String(s) => s.split_whitespace().collect::<Vec<_>>().join(" "),
            Value::Number(n) => n.to_string(),
            Value::Bool(b) => b.to_string(),
            Value::Null => String::new(),
            Value::Array(_) | Value::Object(_) => return Err(D::Error::custom("not a scalar")),
        }))
    }
}

/// Lists under names VITian makes up (a semester, an exam, a weekday), in its order. Anything
/// beside them that is no list, such as status fields, is left out.
#[derive(Debug, Clone)]
pub struct Groups<T>(pub Vec<(String, Vec<T>)>);

impl<T> Default for Groups<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<'de, T: DeserializeOwned> Deserialize<'de> for Groups<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Entries<T>(PhantomData<T>);
        impl<'de, T: DeserializeOwned> Visitor<'de> for Entries<T> {
            type Value = Groups<T>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("lists by name")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Groups<T>, A::Error> {
                let mut groups: Vec<(String, Vec<T>)> = Vec::new();
                while let Some((name, value)) = map.next_entry::<String, Value>()? {
                    if value.is_array() {
                        let rows: Vec<T> =
                            serde_json::from_value(value).map_err(A::Error::custom)?;
                        // A repeated key ("FAT" twice) is one group split
                        // in two, not two groups: keeping both would
                        // publish the exam/semester/weekday twice.
                        if let Some((_, existing)) =
                            groups.iter_mut().find(|(known, _)| *known == name)
                        {
                            existing.extend(rows);
                        } else {
                            groups.push((name, rows));
                        }
                    }
                }
                Ok(Groups(groups))
            }
        }
        d.deserialize_map(Entries(PhantomData))
    }
}

/// Null as empty.
fn or_empty<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::deserialize(d)?.unwrap_or_default())
}

/// The status fields any answer may carry.
#[derive(Deserialize)]
struct Envelope {
    #[serde(default, rename = "expireFlag")]
    expired: Value,
    #[serde(default, rename = "service_issue")]
    service_issue: Value,
    #[serde(default, rename = "serviceIssue")]
    service_issue_camel: Value,
    #[serde(default)]
    result: Value,
    #[serde(default)]
    message: Value,
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => {
            let s = s.trim().to_ascii_lowercase();
            // "0.0"/"00"/"0e0" are the numeric zero a flag can arrive as,
            // not a set flag: expireFlag "0.0" must not read as expired.
            !matches!(s.as_str(), "" | "false" | "n" | "no" | "null" | "off" | "f")
                && s.parse::<f64>() != Ok(0.0)
        }
        Value::Array(list) => !list.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

/// The result as text; blank when there is none.
fn scalar(value: &Value) -> String {
    match value {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

/// The server's words for a refusal, bounded and without control or
/// bidi-format characters: they reach logs and the screen verbatim, and
/// a broken or hostile answer must not flood or reorder either. Empty
/// stays empty (a wrong OTP).
/// Format characters that can visually reorder or hide text on
/// screen or in a log: bidi controls/isolates, zero-width and
/// word-joiner marks, and the BOM.
fn is_format_char(c: char) -> bool {
    matches!(
        c,
        '\u{061c}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{2069}'
            | '\u{feff}'
    )
}

fn refusal(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() && !is_format_char(*c))
        .take(500)
        .collect::<String>()
        .trim()
        .to_string()
}

/// Decrypts an answer and checks its status; what it decrypted to, and whether it says success.
fn open(status: u16, body: &str) -> Result<(String, bool), VitianError> {
    if status != 200 {
        return Err(VitianError::Status(status));
    }
    let json = aes_decrypt(body)?;
    let envelope: Envelope = serde_json::from_str(&json)?;
    if truthy(&envelope.expired) {
        return Err(VitianError::SessionExpired);
    }
    // A boolean false is a refusal, not a missing result.
    let result = if envelope.result == Value::Bool(false) {
        "0".to_string()
    } else {
        scalar(&envelope.result)
    };
    if truthy(&envelope.service_issue)
        || truthy(&envelope.service_issue_camel)
        || result.to_ascii_lowercase().contains("service unavailable")
        // The same words in the message beside a bare failure code
        // (or no result at all) are the same outage, not a refusal
        // to show the student or an empty page to publish.
        || (result != "1"
            && !result.eq_ignore_ascii_case("success")
            && envelope.result != Value::Bool(true)
            && result.parse::<f64>() != Ok(1.0)
            && scalar(&envelope.message)
                .to_ascii_lowercase()
                .contains("service unavailable"))
    {
        return Err(VitianError::ServiceUnavailable);
    }
    // VITian spells success as "1", 1, 1.0 or "success" depending on the
    // endpoint; a boolean true is the same statement.
    let success = result == "1"
        || result.eq_ignore_ascii_case("success")
        || envelope.result == Value::Bool(true)
        || result.parse::<f64>() == Ok(1.0);
    if !success && !result.is_empty() {
        let message = scalar(&envelope.message);
        // A bare code says less than the message beside it.
        let coded = result.parse::<f64>().is_ok() && !message.is_empty();
        return Err(VitianError::Rejected(refusal(if coded {
            &message
        } else {
            &result
        })));
    }
    Ok((json, success))
}

/// Reads a signed-in page's answer.
pub fn decode<T: DeserializeOwned>(status: u16, body: &str) -> Result<T, VitianError> {
    let (json, _) = open(status, body)?;
    Ok(serde_json::from_str(&json)?)
}

/// Reads an answer that must say it succeeded, as signing in and out do.
fn decode_success<T: DeserializeOwned>(status: u16, body: &str) -> Result<T, VitianError> {
    let (json, success) = open(status, body)?;
    if !success {
        let message = serde_json::from_str::<Envelope>(&json)?.message;
        return Err(VitianError::Rejected(refusal(&scalar(&message))));
    }
    Ok(serde_json::from_str(&json)?)
}

/// `resendOtp` and [`Endpoint::LogOut`], which only say whether they worked.
pub fn decode_ack(status: u16, body: &str) -> Result<(), VitianError> {
    decode_success::<Envelope>(status, body).map(drop)
}

/// `login`: the password was right and an OTP is on its way.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginResponse {
    pub reg_no: Text,
    /// The `applNo` of every signed-in call.
    pub student_application_number: Text,
    /// "OTP has been sent successfully to ...".
    #[serde(default)]
    pub otp_msg: Text,
}

/// A server-supplied sign-in field worth using: present, short enough
/// for the header/request it lands in, and free of control characters.
/// The body cap alone would let a broken/hostile answer hand back a
/// megabyte `S-API-KEY` to be sent on every later request.
fn usable(value: &Text, max_len: usize) -> bool {
    // No whitespace or format characters either: the key lands in a
    // header and the reg-no in a signed header payload, and neither
    // is a token a space or a bidi override can legitimately be in.
    !value.is_empty()
        && value.len() <= max_len
        && !value
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || is_format_char(c))
}

impl LoginResponse {
    pub fn decode(status: u16, body: &str) -> Result<Self, VitianError> {
        let login: Self = decode_success(status, body)?;
        if !usable(&login.reg_no, 128) || !usable(&login.student_application_number, 128) {
            return Err(VitianError::Parse("sign-in without a student".into()));
        }
        Ok(login)
    }
}

/// `submitOtp`: signed in.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubmitOtpResponse {
    /// The `S-API-KEY` from now on.
    #[serde(rename = "data")]
    pub api_key: Text,
    pub reg_no: Text,
    /// Where signed-in calls go, for [`Endpoint::url`].
    #[serde(default)]
    pub url_path: Text,
}

impl SubmitOtpResponse {
    pub fn decode(status: u16, body: &str) -> Result<Self, VitianError> {
        let mut signed_in: Self = decode_success(status, body)?;
        if !usable(&signed_in.api_key, 4096) || !usable(&signed_in.reg_no, 128) {
            return Err(VitianError::Parse("sign-in without a key".into()));
        }
        if signed_in.url_path.is_empty() {
            signed_in.url_path = Text(DEFAULT_URL_PATH.into());
        }
        Ok(signed_in)
    }
}

// Neither shows what it holds.
impl fmt::Debug for LoginResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LoginResponse").finish_non_exhaustive()
    }
}

impl fmt::Debug for SubmitOtpResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SubmitOtpResponse").finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SemesterListResponse {
    #[serde(default, deserialize_with = "or_empty")]
    pub semester_list: Vec<SemesterRow>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SemesterRow {
    pub semester_sub_id: Text,
    /// VTOP's name for it; every semester's `statusDescription` says "Open".
    pub semester_description: Text,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttendanceViewResponse {
    #[serde(default, deserialize_with = "or_empty")]
    pub view_attendance_cal: Vec<AttendanceRow>,
}

/// One course; a list can hold two semesters.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttendanceRow {
    pub semester_sub_id: Text,
    pub class_group_id: Text,
    pub course_id: Text,
    pub course_code: Text,
    pub course_title: Text,
    pub course_type: Text,
    pub class_id: Text,
    pub slot_name: Text,
    pub attendance_slot: Text,
    pub pattern_id: i64,
    /// Attended; a lab session counts twice, as on VTOP.
    pub total_student_units: Text,
    pub total_units: Text,
    pub attendance_percentage: Text,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttendanceCalculatorResponse {
    #[serde(default, deserialize_with = "or_empty")]
    pub attendance_detail: Vec<AttendanceDetailRow>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttendanceDetailRow {
    /// "13-11-2026", as VTOP writes it.
    pub attendance_date: Text,
    #[serde(default)]
    pub attendance_day: Text,
    pub attendance_slot: Text,
    /// "04:00 PM - 04:50 PM".
    pub class_time: Text,
    /// "P", "A" or "O".
    pub attendance_status: Text,
    #[serde(default)]
    pub attendance_status_description: Text,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisteredCoursesResponse {
    #[serde(default, deserialize_with = "or_empty")]
    pub course_page: Vec<RegisteredCourse>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisteredCourse {
    pub semester_sub_id: Text,
    pub class_id: Text,
    pub course_code: Text,
    pub course_title: Text,
    pub course_type: Text,
    #[serde(default)]
    pub emp_name: Text,
    /// "CB - 423".
    #[serde(default)]
    pub room_number: Text,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AllDayTimetableResponse {
    /// By weekday: "MON".
    #[serde(default, deserialize_with = "or_empty")]
    pub time_table: Groups<TimetableRow>,
}

/// One class; a lab's two periods are one row.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimetableRow {
    pub semester_sub_id: Text,
    pub class_id: Text,
    /// Null in practice: [`RegisteredCourse`] has it.
    #[serde(default)]
    pub course_code: Text,
    pub course_title: Text,
    pub course_type: Text,
    /// "02:00 PM".
    pub class_start_time: Text,
    pub class_end_time: Text,
    #[serde(default)]
    pub room_number: Text,
    /// All of the course's slots ("A1+TA1"), not this class's.
    pub slot_name: Text,
}

/// Courses by semester name.
pub type MarksResponse = Groups<MarksCourse>;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarksCourse {
    pub semester_sub_id: Text,
    pub course_code: Text,
    pub course_title: Text,
    pub course_type: Text,
    pub slot_name: Text,
    #[serde(default, deserialize_with = "or_empty")]
    pub student_mark_list: Vec<MarkRow>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarkRow {
    pub mark_title: Text,
    pub marks_given: Text,
    pub max_mark: Text,
    pub weightage_percent: Text,
    pub weightage_mark_view: Text,
    /// "P" or "A".
    #[serde(default)]
    pub student_status: Text,
    #[serde(default)]
    pub remark: Text,
}

/// Papers by exam: "CAT1", "CAT2", "FAT".
pub type ExamScheduleResponse = Groups<ExamPaperRow>;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExamPaperRow {
    pub course_code: Text,
    pub course_title: Text,
    pub course_type: Text,
    /// Begins with the semester's id, the only thing that says which semester a paper is in.
    pub class_id: Text,
    pub slot: Text,
    pub exam_date: Text,
    pub exam_session: Text,
    pub exam_time: Text,
    pub venue: Text,
    /// "30/R1C6/09:30 AM": seat, place in the room, reporting time.
    pub seat_no: Text,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProctorDetailResponse {
    pub employee_id: Text,
    pub first_name: Text,
    #[serde(default)]
    pub designation: Text,
    #[serde(default)]
    pub school: Text,
    #[serde(default)]
    pub cabin: Text,
    #[serde(default)]
    pub vit_email_id: Text,
    #[serde(default)]
    pub mobile_number: Text,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProctorMessageResponse {
    #[serde(default, deserialize_with = "or_empty")]
    pub proctor_message: Vec<ProctorMessageRow>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProctorMessageRow {
    pub message: Text,
    #[serde(default)]
    pub posted_date: Text,
    #[serde(default)]
    pub expiry_date: Text,
    #[serde(default)]
    pub first_name: Text,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn sealed(answer: Value) -> String {
        aes_encrypt(&answer.to_string()).unwrap()
    }

    /// What an encrypted body holds.
    fn opened(body: &str) -> Value {
        let body: Value = serde_json::from_str(body).unwrap();
        let payload = aes_decrypt(body["encData"].as_str().unwrap()).unwrap();
        serde_json::from_str(&payload).unwrap()
    }

    #[test]
    fn auth_requests() {
        let login = opened(&AuthRequest::login("a", "b", "fcm").unwrap().body().unwrap());
        assert_eq!(login["encryption"], "login");
        assert_eq!(login["userEnc"].as_str().unwrap().len(), 172);
        assert_eq!(login.as_object().unwrap().len(), 5);
        assert_eq!(
            opened(
                &AuthRequest::submit_otp("23BCE0000", " 123456 ", "fcm")
                    .body()
                    .unwrap()
            ),
            json!({"encryption": "submitOtp", "userName": "23BCE0000", "otpText": "123456",
                   "deviceType": "android", "fcmToken": "fcm", "mobile": ""})
        );
        assert_eq!(
            opened(&AuthRequest::resend_otp("23BCE0000", "fcm").body().unwrap()),
            json!({"encryption": "resendOtp", "userName": "23BCE0000", "otpText": " ",
                   "deviceType": "android", "fcmToken": "fcm", "mobile": ""})
        );
    }

    #[test]
    fn signed_in_requests() {
        for path in [
            DEFAULT_URL_PATH,
            "/api/vitian",
            "",
            "../login/vitian",
            "api/vitian?x=1",
            "api//vitian",
            "api/vitian#frag",
        ] {
            assert_eq!(
                Endpoint::LogOut.url(path),
                "https://mobileapp.vitap.ac.in/api/vitian/logOut",
                "{path}"
            );
        }
        // An over-long server-supplied path falls back too.
        assert_eq!(
            Endpoint::LogOut.url(&"a/".repeat(100)),
            "https://mobileapp.vitap.ac.in/api/vitian/logOut"
        );
        assert_eq!(
            plain_body(&StudentRequest { appl_no: "77" }).as_deref(),
            Ok(r#"{"applNo":"77"}"#)
        );
        let meta = VitianAttendanceMeta {
            course_id: "AM_CSE4007_00100".into(),
            course_type: "ETH".into(),
            semester_sub_id: "AP2026272".into(),
            class_id: "AP2026272000055".into(),
            attendance_slot: "B2+TB2".into(),
            pattern_id: 12,
            class_group_id: "G".into(),
        };
        let body = plain_body(&meta.request("77")).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&body).unwrap(),
            json!({"applNo": "77", "semesterSubId": "AP2026272", "classId": "AP2026272000055",
                   "attendanceSlot": "B2+TB2", "patternId": 12, "courseId": "AM_CSE4007_00100",
                   "courseType": "ETH", "classGrpId": "G"})
        );
    }

    #[test]
    fn status_fields() {
        let read = |answer: Value| {
            decode::<SemesterListResponse>(200, &sealed(answer)).map(|r| r.semester_list.len())
        };
        for fine in [
            json!({}),
            json!({"semesterList": null, "expireFlag": null, "result": null}),
            json!({"expireFlag": false, "serviceIssue": "", "service_issue": 0, "result": 1}),
            json!({"expireFlag": "N", "result": "success"}),
            json!({"expireFlag": "0.0", "serviceIssue": "off", "result": "1"}),
        ] {
            assert_eq!(read(fine), Ok(0));
        }
        for expired in [json!(true), json!(1), json!("Y"), json!("true")] {
            assert_eq!(
                read(json!({"expireFlag": expired, "serviceIssue": true})),
                Err(VitianError::SessionExpired)
            );
        }
        for down in [
            json!({"service_issue": "Try later"}),
            json!({"serviceIssue": true}),
            json!({"result": "Service unavailable. Please try later"}),
            json!({"result": "0", "message": "Service unavailable"}),
            json!({"message": "service unavailable, try later"}),
        ] {
            assert_eq!(read(down), Err(VitianError::ServiceUnavailable));
        }
        assert_eq!(
            read(json!({"result": "Invalid Parameter"})),
            Err(VitianError::Rejected("Invalid Parameter".into()))
        );
        assert_eq!(
            read(json!({"result": false, "message": "Nope"})),
            Err(VitianError::Rejected("Nope".into()))
        );
        // A refusal's words are capped and stripped of control and
        // bidi-format characters.
        assert_eq!(
            read(json!({"result": "no\u{202e}pe"})),
            Err(VitianError::Rejected("nope".into()))
        );
        // The rest of the format-character set is stripped too, not
        // only the bidi overrides.
        for hidden in ['\u{061c}', '\u{180e}', '\u{200b}', '\u{2060}', '\u{feff}'] {
            assert_eq!(
                read(json!({"result": format!("no{hidden}pe")})),
                Err(VitianError::Rejected("nope".into())),
                "{hidden:?}"
            );
        }
        let long = format!("no\u{7}{}", "x".repeat(600));
        match read(json!({"result": long})) {
            Err(VitianError::Rejected(words)) => {
                assert_eq!(words.chars().count(), 500);
                assert!(!words.contains('\u{7}'));
            }
            other => panic!("expected a capped refusal, got {other:?}"),
        }
        assert_eq!(
            decode::<SemesterListResponse>(502, "").unwrap_err(),
            VitianError::Status(502)
        );
        assert_eq!(
            decode::<SemesterListResponse>(200, "<html>").unwrap_err(),
            VitianError::Decrypt
        );
    }

    /// Errors reach the log, so they name a missing key but never a value.
    #[test]
    fn parse_errors_hold_no_values() {
        let read = |row: Value| {
            decode::<SemesterListResponse>(200, &sealed(json!({"semesterList": row})))
                .unwrap_err()
                .to_string()
        };
        assert!(read(json!([{"semesterSubId": "S"}])).contains("`semesterDescription`"));
        assert!(!read(json!("private")).contains("private"));
    }

    #[test]
    fn signing_in() {
        let login = LoginResponse::decode(
            200,
            &sealed(json!({"result": "1", "regNo": "23BCE0000", "message": null,
                           "studentApplicationNumber": 2023000001, "otpMsg": "Sent"})),
        )
        .unwrap();
        assert_eq!(&*login.reg_no, "23BCE0000");
        assert_eq!(&*login.student_application_number, "2023000001");
        assert_eq!(
            LoginResponse::decode(200, &sealed(json!({"result": "Invalid credentials"})))
                .unwrap_err(),
            VitianError::Rejected("Invalid credentials".into())
        );

        let signed_in = SubmitOtpResponse::decode(
            200,
            &sealed(json!({"result": "1", "regNo": "23BCE0000", "data": "key", "urlPath": null})),
        )
        .unwrap();
        assert_eq!(&*signed_in.api_key, "key");
        assert_eq!(&*signed_in.url_path, DEFAULT_URL_PATH);
        assert!(!format!("{signed_in:?}{login:?}").contains("key"));
        // An oversized or control-carrying key/reg-no is not a sign-in.
        assert!(
            SubmitOtpResponse::decode(
                200,
                &sealed(json!({"result": "1", "regNo": "23BCE0000",
                               "data": "k".repeat(4097)})),
            )
            .is_err()
        );
        assert!(
            LoginResponse::decode(
                200,
                &sealed(json!({"result": "1", "regNo": "23BCE\u{7}0000",
                               "studentApplicationNumber": "1"})),
            )
            .is_err()
        );
        // A key/reg-no carrying a space or a format character is not
        // a sign-in either: it would ride into a header as-is.
        for data in ["ke y", "ke\u{202e}y", "ke\u{2060}y"] {
            assert!(
                SubmitOtpResponse::decode(
                    200,
                    &sealed(json!({"result": "1", "regNo": "23BCE0000", "data": data})),
                )
                .is_err(),
                "{data:?}"
            );
        }
        assert!(
            LoginResponse::decode(
                200,
                &sealed(json!({"result": "1", "regNo": "23BCE 0000",
                               "studentApplicationNumber": "1"})),
            )
            .is_err()
        );
        // A wrong OTP.
        assert_eq!(
            SubmitOtpResponse::decode(200, &sealed(json!({"result": ""}))).unwrap_err(),
            VitianError::Rejected(String::new())
        );
        assert_eq!(
            decode_ack(200, &sealed(json!({"result": "0", "message": "Too many"}))),
            Err(VitianError::Rejected("Too many".into()))
        );
        assert_eq!(decode_ack(200, &sealed(json!({"result": "1"}))), Ok(()));
        assert_eq!(decode_ack(200, &sealed(json!({"result": 1.0}))), Ok(()));
        assert_eq!(decode_ack(200, &sealed(json!({"result": true}))), Ok(()));
        assert_eq!(
            decode_ack(200, &sealed(json!({"result": 0.0, "message": "Too many"}))),
            Err(VitianError::Rejected("Too many".into()))
        );
    }

    #[test]
    fn groups_keep_order_and_skip_status_fields() {
        let exams: Groups<Text> =
            serde_json::from_str(r#"{"FAT": ["a"], "result": "1", "CAT1": [1, null]}"#).unwrap();
        assert_eq!(
            exams.0,
            [
                ("FAT".into(), vec![Text("a".into())]),
                ("CAT1".into(), vec![Text("1".into()), Text::default()])
            ]
        );
        // A repeated key merges into its first group, in place.
        let split: Groups<Text> =
            serde_json::from_str(r#"{"FAT": ["a"], "CAT1": ["b"], "FAT": ["c"]}"#).unwrap();
        assert_eq!(
            split.0,
            [
                ("FAT".into(), vec![Text("a".into()), Text("c".into())]),
                ("CAT1".into(), vec![Text("b".into())])
            ]
        );
    }
}
