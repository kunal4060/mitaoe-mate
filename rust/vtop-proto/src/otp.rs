//! The emailed security OTP after [`crate::login::Login`] ends in
//! `OtpRequired`: [`SubmitOtp`] sends the code and confirms the session,
//! [`ResendOtp`] asks VTOP to mail a new one. Every request is sent once.

use crate::error::{VtopError, VtopResult};
use crate::http::{Request, Response, vtop_outage_error};
use crate::inputs::{OtpCode, RegistrationNumber};
use crate::login::{SignIn, content, read_content};
use crate::machine::{Machine, Step, is_login_url};
use crate::parser::page;

/// VTOP has used both spellings.
const RESEND_PATHS: [&str; 2] = ["/vtop/resendSecurityOtp", "/vtop/resendSecurityOTP"];

/// The JSON VTOP answers OTP requests with, when it does.
#[derive(Debug, Default, PartialEq, Eq)]
struct OtpReply {
    status: Option<String>,
    message: Option<String>,
    redirect_url: Option<String>,
}

impl OtpReply {
    fn parse(body: &str) -> Self {
        let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(body)
        else {
            return Self::default();
        };
        let field = |key: &str| {
            map.get(key)
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        };
        Self {
            status: field("status").map(|status| status.trim().to_uppercase()),
            message: field("message"),
            redirect_url: field("redirectUrl").filter(|url| !url.trim().is_empty()),
        }
    }

    fn is_json(&self) -> bool {
        self.status.is_some() || self.message.is_some() || self.redirect_url.is_some()
    }
}

/// An OTP-page request: multipart, with the headers VTOP's own page sends.
fn otp_post(base_url: &str, path: &str, fields: &[(&str, &str)]) -> Request {
    Request::multipart(format!("{base_url}{path}"), fields)
        .header("Accept", "*/*")
        .header("Origin", base_url)
        .header("Referer", format!("{base_url}/vtop/login/error"))
        .header("Sec-Fetch-Dest", "empty")
        .header("Sec-Fetch-Mode", "cors")
        .header("Sec-Fetch-Site", "same-origin")
        .once()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Submit,
    Redirect,
    CheckAfterRedirect,
    Check,
}

/// What the submit answer said, kept for the steps after it.
#[derive(Default)]
struct Answer {
    reply: OtpReply,
    status: u16,
    url: String,
    text: String,
}

impl Answer {
    fn declares_success(&self) -> bool {
        matches!(
            self.reply.status.as_deref(),
            Some("VALID" | "SUCCESS" | "OK")
        ) || matches!(
            self.text.trim().to_uppercase().as_str(),
            "VALID" | "SUCCESS" | "OK"
        )
    }
}

/// Sends the OTP and confirms the signed-in session. No `Debug`: it holds
/// the code and the token.
pub struct SubmitOtp {
    base_url: String,
    csrf: String,
    code: OtpCode,
    stage: Stage,
    answer: Answer,
}

impl SubmitOtp {
    /// `csrf` is the OTP page's token, from [`SignIn::OtpRequired`].
    pub fn new(base_url: &str, csrf: &str, code: OtpCode) -> Self {
        Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            csrf: csrf.to_string(),
            code,
            stage: Stage::Submit,
            answer: Answer::default(),
        }
    }

    fn check(&mut self, stage: Stage) -> Step<SignIn> {
        self.stage = stage;
        Step::Send(content(&self.base_url, None))
    }

    /// After the submit answer (and its redirect, if any) without a session.
    /// `allow_landed` is false once a later step has contradicted the
    /// answer (a bounce to the login page, a dead session check): the
    /// answer's own landing on `/vtop/content` must not then sign in over
    /// that contradiction.
    fn after_answer(&mut self, allow_landed: bool) -> VtopResult<Step<SignIn>> {
        let answer = &self.answer;
        if let Some(status) = answer.reply.status.as_deref()
            && !matches!(status, "VALID" | "SUCCESS" | "OK")
        {
            return Err(failed(
                answer.reply.message.clone(),
                "Verification failed. Please try again.",
            ));
        }
        let landed_on_content = allow_landed
            && (200..300).contains(&answer.status)
            && answer.url.trim_end_matches('/').ends_with("/vtop/content");
        if landed_on_content {
            let (csrf, registration_number) = page::extract_session_fields(&answer.text);
            let registration_number = RegistrationNumber::parse(
                &registration_number.ok_or(VtopError::RegistrationParsingError)?,
            )?;
            let csrf = csrf.unwrap_or_else(|| self.csrf.clone());
            return Ok(Step::Done(Ok(SignIn::SignedIn {
                csrf,
                registration_number,
            })));
        }
        Ok(self.check(Stage::Check))
    }

    fn read(&mut self, response: Response) -> VtopResult<Step<SignIn>> {
        match self.stage {
            // VTOP has dropped the unfinished sign-in: no code can be checked against it.
            Stage::Submit if response.status == 404 => Err(VtopError::SessionExpired),
            // A gateway outage is not a verdict on the code.
            Stage::Submit if vtop_outage_error(response.status).is_some() => {
                Err(vtop_outage_error(response.status).unwrap_or(VtopError::InvalidResponse))
            }
            // Neither is any other failure status: a 500 whose error page
            // happens to carry a SUCCESS/INVALID body (or the words
            // "invalid otp" in a template) has not judged the code, and
            // following its redirect would sign in on an error page's say.
            // 2xx/3xx still read as before (VTOP may answer with a bounce
            // to the content page, which the session check then confirms).
            Stage::Submit if matches!(response.status, 401 | 403) => Err(VtopError::SessionExpired),
            Stage::Submit if response.status >= 500 => Err(VtopError::VtopServerError(
                "VTOP isn't responding right now. Please try again.".into(),
            )),
            Stage::Submit => {
                let text = response.text();
                let reply = OtpReply::parse(&text);
                let status = reply.status.clone();
                // A stated status decides: "invalid otp" in the text of a
                // SUCCESS reply (attempts remaining, a template) does not
                // overturn it, and a stated failure status is reported by
                // `after_answer` with VTOP's message either way.
                if status.as_deref() == Some("INVALID")
                    || (status.is_none() && text.to_lowercase().contains("invalid otp"))
                {
                    return Err(failed(reply.message, "Invalid OTP. Please try again."));
                }
                if status.as_deref() == Some("EXPIRED")
                    || (!reply.is_json() && text.to_lowercase().contains("expired"))
                {
                    return Err(VtopError::OtpExpired(
                        reply
                            .message
                            .filter(|message| !message.trim().is_empty())
                            .unwrap_or_else(|| "OTP has expired. Please resend.".to_string()),
                    ));
                }
                let redirect = reply
                    .redirect_url
                    .clone()
                    .filter(|_| status.as_deref() == Some("SUCCESS"));
                self.answer = Answer {
                    reply,
                    status: response.status,
                    url: response.url.clone(),
                    text,
                };
                // Follow only a same-origin redirect: the answer is
                // server-supplied text, and the transport carries the
                // session cookies. Anything else falls through to the
                // session check instead of being fetched.
                let redirect = redirect.and_then(|redirect| {
                    let redirect = redirect.trim();
                    // A backslash is a slash to WHATWG URL parsers, so
                    // `/\evil.example/…` joined onto the base would be
                    // fetched from evil.example with the session cookies;
                    // controls/spaces have no place in a redirect either.
                    if redirect
                        .chars()
                        .any(|c| c == '\\' || c.is_control() || c == ' ')
                    {
                        return None;
                    }
                    if let Some(path) = redirect.strip_prefix('/')
                        && !path.starts_with('/')
                    {
                        Some(format!("{}/{path}", self.base_url))
                    } else if redirect == self.base_url
                        || redirect
                            .strip_prefix(&self.base_url)
                            .is_some_and(|rest| rest.starts_with(['/', '?', '#']))
                    {
                        Some(redirect.to_string())
                    } else if !redirect.contains("://")
                        && !redirect.starts_with("//")
                        && !redirect.contains('\\')
                    {
                        Some(format!("{}/{redirect}", self.base_url))
                    } else {
                        None
                    }
                });
                match redirect {
                    Some(url) => {
                        self.stage = Stage::Redirect;
                        Ok(Step::Send(Request::get(url).header("Accept", "*/*").once()))
                    }
                    None => self.after_answer(true),
                }
            }
            Stage::Redirect => {
                // A bounce to the login page, or any failure status, is
                // not the verdict either: the session check decides, and
                // the submit answer no longer signs in on its own say-so.
                if is_login_url(&response.url)
                    || response.redirect().is_some_and(is_login_url)
                    || !(200..=299).contains(&response.status)
                {
                    return self.after_answer(false);
                }
                // The redirect target need not carry the session fields
                // itself; the content check right after is authoritative.
                let (csrf, _registration_number) =
                    page::extract_session_fields(&response.text());
                if let Some(csrf) = csrf {
                    self.csrf = csrf;
                }
                Ok(self.check(Stage::CheckAfterRedirect))
            }
            // A server error on the check is VTOP being down, not a dead
            // session or a wrong code: it propagates, so the code (by now
            // consumed) is not resubmitted on a misreading.
            Stage::CheckAfterRedirect => match read_content(&response, true) {
                Ok(Some((csrf, registration_number))) => Ok(Step::Done(Ok(SignIn::SignedIn {
                    csrf,
                    registration_number,
                }))),
                Ok(None) => self.after_answer(false),
                Err(error) => Err(error),
            },
            Stage::Check => match read_content(&response, true) {
                Ok(Some((csrf, registration_number))) => Ok(Step::Done(Ok(SignIn::SignedIn {
                    csrf,
                    registration_number,
                }))),
                Ok(None) if self.answer.declares_success() => {
                    Err(VtopError::AuthenticationFailed(
                        "VTOP accepted the code, but sign-in didn't finish. Please try again."
                            .to_string(),
                    ))
                }
                Ok(None) => Err(VtopError::AuthenticationFailed(
                    "We could not verify that OTP. Please try again.".to_string(),
                )),
                Err(error) => Err(error),
            },
        }
    }
}

impl Machine for SubmitOtp {
    type Output = SignIn;

    fn start(&mut self) -> Step<SignIn> {
        self.stage = Stage::Submit;
        let request = otp_post(
            &self.base_url,
            "/vtop/validateSecurityOtp",
            &[("otpCode", self.code.as_str()), ("_csrf", &self.csrf)],
        );
        Step::Send(request)
    }

    fn feed(&mut self, response: Response) -> Step<SignIn> {
        self.read(response)
            .unwrap_or_else(|error| Step::Done(Err(error)))
    }
}

/// Asks VTOP to mail a new OTP, trying both resend paths.
pub struct ResendOtp {
    base_url: String,
    csrf: String,
    now_unix: u64,
    path: usize,
}

impl ResendOtp {
    pub fn new(base_url: &str, csrf: &str, now_unix: u64) -> Self {
        Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            csrf: csrf.to_string(),
            now_unix,
            path: 0,
        }
    }

    fn send(&self) -> Step<u64> {
        Step::Send(otp_post(
            &self.base_url,
            RESEND_PATHS.get(self.path).copied().unwrap_or_default(),
            &[("_csrf", &self.csrf)],
        ))
    }
}

impl Machine for ResendOtp {
    /// When VTOP mailed the new code, by its clock.
    type Output = u64;

    fn start(&mut self) -> Step<u64> {
        self.path = 0;
        self.send()
    }

    fn feed(&mut self, response: Response) -> Step<u64> {
        const FAILED: &str = "Failed to resend OTP. Please try again.";
        if response.status == 404 {
            self.path += 1;
            if self.path < RESEND_PATHS.len() {
                return self.send();
            }
            // Neither spelling exists for this session: VTOP dropped the unfinished sign-in.
            return Step::Done(Err(VtopError::SessionExpired));
        }
        if let Some(error) = vtop_outage_error(response.status) {
            return Step::Done(Err(error));
        }
        // As on submit: rate-limited, a dropped sign-in and a server
        // error are not a verdict that no code was mailed.
        if response.status == 429 {
            return Step::Done(Err(VtopError::VtopUnavailable(
                "VTOP is busy right now. Please try again in a bit.".into(),
            )));
        }
        if matches!(response.status, 401 | 403) {
            return Step::Done(Err(VtopError::SessionExpired));
        }
        if response.status >= 500 {
            return Step::Done(Err(VtopError::VtopServerError(
                "VTOP isn't responding right now. Please try again.".into(),
            )));
        }
        let text = response.text();
        let reply = OtpReply::parse(&text);
        // A stated status decides, but only on a non-error answer: a 500
        // carrying `{"status":"SUCCESS"}` has not mailed anything. A reply
        // with no status (message only) falls through to the text check.
        if reply.status.is_some() {
            if (200..400).contains(&response.status)
                && matches!(
                    reply.status.as_deref(),
                    Some("SUCCESS" | "SENT" | "VALID" | "OK")
                )
            {
                return Step::Done(Ok(response.server_time(self.now_unix)));
            }
            return Step::Done(Err(failed(reply.message, FAILED)));
        }
        let lower = text.to_lowercase();
        // "OTP could not be sent" contains both words; a negated send is a
        // failure, not a new code on its way.
        let negated = [
            "not sent",
            "not be sent",
            "not been sent",
            "n't sent",
            "n't be sent",
            "n't been sent",
            "never sent",
            "no otp sent",
            "sent failed",
            "failed to send",
            "failed to deliver",
            "delivery failed",
        ]
        .iter()
        .any(|phrase| lower.contains(phrase));
        let sent = lower.contains("otp") && lower.contains("sent") && !negated;
        if (200..300).contains(&response.status) && sent {
            return Step::Done(Ok(response.server_time(self.now_unix)));
        }
        Step::Done(Err(failed(None, FAILED)))
    }
}

fn failed(message: Option<String>, otherwise: &str) -> VtopError {
    // A blank message from VTOP is no message; the user still needs one.
    let message = message.filter(|message| !message.trim().is_empty());
    VtopError::AuthenticationFailed(message.unwrap_or_else(|| otherwise.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONTENT: &str = r#"<html><input name="_csrf" value="csrf-2">
<input type="hidden" name="authorizedIDX" value="22BCE0001"></html>"#;

    fn answer(status: u16, url: &str, body: &str) -> Response {
        Response {
            status,
            headers: Vec::new(),
            url: url.into(),
            body: body.as_bytes().to_vec(),
        }
    }

    fn submit() -> SubmitOtp {
        SubmitOtp::new(
            "https://vtop.example",
            "csrf-1",
            OtpCode::parse("123456").unwrap(),
        )
    }

    fn url(step: &Step<SignIn>) -> String {
        match step {
            Step::Send(request) => request.url.clone(),
            Step::Done(done) => panic!("expected a request, got {done:?}"),
        }
    }

    #[test]
    fn otp_reply_reads_json_and_ignores_html() {
        let reply = OtpReply::parse(
            r#"{"status":"success","message":"o\"k!","redirectUrl":"/vtop/content"}"#,
        );
        assert_eq!(reply.status.as_deref(), Some("SUCCESS"));
        assert_eq!(reply.message.as_deref(), Some("o\"k!"));
        assert_eq!(reply.redirect_url.as_deref(), Some("/vtop/content"));
        assert!(!OtpReply::parse("<html>\"status\":\"x\"</html>").is_json());
        assert_eq!(
            OtpReply::parse(r#"{"redirectUrl" : "  "}"#).redirect_url,
            None
        );

        // Escaped quotes, backslashes, unicode, arbitrary whitespace and a key name inside a value.
        let reply = OtpReply::parse(
            " \n\t { \n \"message\" \t : \n \"quoted \\\"status\\\":\\\"INVALID\\\" \\\\ \\u0041\" , \n \"status\" : \"ok\" , \"redirectUrl\" : \"/vtop/content\" , \"extra\" : 123 } \n ",
        );
        assert_eq!(reply.status.as_deref(), Some("OK"));
        assert_eq!(
            reply.message.as_deref(),
            Some("quoted \"status\":\"INVALID\" \\ A")
        );
        assert_eq!(reply.redirect_url.as_deref(), Some("/vtop/content"));

        // Non-string fields are ignored without breaking the rest of the reply.
        let reply = OtpReply::parse(r#"{"status":"SUCCESS","message":null,"redirectUrl":42}"#);
        assert_eq!(reply.status.as_deref(), Some("SUCCESS"));
        assert_eq!(reply.message, None);
        assert_eq!(reply.redirect_url, None);
    }

    #[test]
    fn submit_sends_the_code_once_with_the_page_headers() {
        let Step::Send(request) = submit().start() else {
            panic!()
        };
        assert!(!request.retry);
        assert_eq!(request.url, "https://vtop.example/vtop/validateSecurityOtp");
        let body = String::from_utf8(request.body.clone()).unwrap();
        assert!(
            body.contains("name=\"otpCode\"\r\n\r\n123456\r\n")
                && body.contains("name=\"_csrf\"\r\n\r\ncsrf-1\r\n")
        );
        assert!(request.headers.contains(&(
            "Referer".into(),
            "https://vtop.example/vtop/login/error".into()
        )));
    }

    #[test]
    fn success_follows_the_redirect_then_checks_the_session() {
        let mut machine = submit();
        machine.start();
        let step = machine.feed(answer(
            200,
            "https://vtop.example/vtop/validateSecurityOtp",
            r#"{"status":"SUCCESS","redirectUrl":"/vtop/content"}"#,
        ));
        assert_eq!(url(&step), "https://vtop.example/vtop/content");
        let step = machine.feed(answer(200, "https://vtop.example/vtop/content", CONTENT));
        assert_eq!(url(&step), "https://vtop.example/vtop/content");
        let done = machine.feed(answer(200, "https://vtop.example/vtop/content", CONTENT));
        assert!(
            matches!(done, Step::Done(Ok(SignIn::SignedIn { ref csrf, .. })) if csrf == "csrf-2")
        );
    }

    #[test]
    fn a_foreign_redirect_is_not_followed_and_an_outage_is_not_a_verdict() {
        let mut machine = submit();
        machine.start();
        let step = machine.feed(answer(
            200,
            "https://vtop.example/vtop/validateSecurityOtp",
            r#"{"status":"SUCCESS","redirectUrl":"https://evil.example/steal"}"#,
        ));
        // Straight to the session check on VTOP itself.
        assert_eq!(url(&step), "https://vtop.example/vtop/content");

        // `/\evil…` is `//evil…` to a WHATWG URL parser once joined.
        let mut machine = submit();
        machine.start();
        let step = machine.feed(answer(
            200,
            "https://vtop.example/vtop/validateSecurityOtp",
            r#"{"status":"SUCCESS","redirectUrl":"/\\evil.example/steal"}"#,
        ));
        assert_eq!(url(&step), "https://vtop.example/vtop/content");

        let mut machine = submit();
        machine.start();
        let done = machine.feed(answer(
            503,
            "https://vtop.example/vtop/validateSecurityOtp",
            "<html>down</html>",
        ));
        assert!(matches!(
            done,
            Step::Done(Err(VtopError::VtopUnavailable(_)))
        ));

        // A 500 carrying a SUCCESS body is an error page, not a verdict:
        // its redirect is not followed.
        let mut machine = submit();
        machine.start();
        let done = machine.feed(answer(
            500,
            "https://vtop.example/vtop/validateSecurityOtp",
            r#"{"status":"SUCCESS","redirectUrl":"/vtop/content"}"#,
        ));
        assert!(matches!(
            done,
            Step::Done(Err(VtopError::VtopServerError(_)))
        ));
    }

    #[test]
    fn wrong_and_expired_codes_say_so() {
        for (body, message) in [
            (
                r#"{"status":"INVALID","message":"Wrong code"}"#,
                "Wrong code",
            ),
            ("Invalid OTP", "Invalid OTP. Please try again."),
            (
                r#"{"status":"LOCKED"}"#,
                "Verification failed. Please try again.",
            ),
        ] {
            let mut machine = submit();
            machine.start();
            let done = machine.feed(answer(
                200,
                "https://vtop.example/vtop/validateSecurityOtp",
                body,
            ));
            assert!(
                matches!(done, Step::Done(Err(VtopError::AuthenticationFailed(ref m))) if m == message),
                "{body}"
            );
        }
        for (body, message) in [
            (r#"{"status":"EXPIRED"}"#, "OTP has expired. Please resend."),
            (
                r#"{"status":"EXPIRED","message":"Code timed out"}"#,
                "Code timed out",
            ),
            ("Your OTP has expired.", "OTP has expired. Please resend."),
        ] {
            let mut machine = submit();
            machine.start();
            let done = machine.feed(answer(
                200,
                "https://vtop.example/vtop/validateSecurityOtp",
                body,
            ));
            assert!(
                matches!(done, Step::Done(Err(VtopError::OtpExpired(ref m))) if m == message),
                "{body}"
            );
        }
    }

    #[test]
    fn an_unconfirmed_success_is_an_error() {
        let mut machine = submit();
        machine.start();
        let step = machine.feed(answer(
            200,
            "https://vtop.example/vtop/validateSecurityOtp",
            "OK",
        ));
        assert_eq!(url(&step), "https://vtop.example/vtop/content");
        let done = machine.feed(answer(200, "https://vtop.example/vtop/login", ""));
        assert!(
            matches!(done, Step::Done(Err(VtopError::AuthenticationFailed(ref m))) if m.starts_with("VTOP accepted"))
        );
    }

    #[test]
    fn a_stated_success_is_not_overturned_by_the_words_invalid_otp() {
        let mut machine = submit();
        machine.start();
        let step = machine.feed(answer(
            200,
            "https://vtop.example/vtop/validateSecurityOtp",
            r#"{"status":"SUCCESS","message":"Invalid OTP attempts reset","redirectUrl":"/vtop/content"}"#,
        ));
        assert_eq!(url(&step), "https://vtop.example/vtop/content");
        // The redirect target carries no session fields; the content
        // check after it is what confirms the session.
        let step = machine.feed(answer(200, "https://vtop.example/vtop/content", "<html>shell</html>"));
        assert_eq!(url(&step), "https://vtop.example/vtop/content");
        let done = machine.feed(answer(200, "https://vtop.example/vtop/content", CONTENT));
        assert!(matches!(done, Step::Done(Ok(SignIn::SignedIn { .. }))));
    }

    #[test]
    fn an_outage_on_the_session_check_is_not_a_wrong_code() {
        let mut machine = submit();
        machine.start();
        machine.feed(answer(
            200,
            "https://vtop.example/vtop/validateSecurityOtp",
            "OK",
        ));
        let done = machine.feed(answer(503, "https://vtop.example/vtop/content", "down"));
        assert!(matches!(
            done,
            Step::Done(Err(VtopError::VtopUnavailable(_)))
        ));
    }

    #[test]
    fn landing_on_content_signs_in_without_another_request() {
        let mut machine = submit();
        machine.start();
        let done = machine.feed(answer(200, "https://vtop.example/vtop/content/", CONTENT));
        assert!(matches!(done, Step::Done(Ok(SignIn::SignedIn { .. }))));
    }

    /// VTOP drops an unfinished sign-in after a while; its OTP endpoints then answer 404.
    #[test]
    fn a_dropped_sign_in_is_an_expired_session() {
        let mut machine = submit();
        machine.start();
        let done = machine.feed(answer(
            404,
            "https://vtop.example/vtop/validateSecurityOtp",
            "<html>Not Found</html>",
        ));
        assert!(matches!(done, Step::Done(Err(VtopError::SessionExpired))));

        let mut machine = ResendOtp::new("https://vtop.example", "c", 1_700_000_000);
        let Step::Send(first) = machine.start() else {
            panic!()
        };
        let Step::Send(second) = machine.feed(answer(404, &first.url, "")) else {
            panic!()
        };
        assert!(matches!(
            machine.feed(answer(404, &second.url, "")),
            Step::Done(Err(VtopError::SessionExpired))
        ));
    }

    #[test]
    fn resend_tries_the_other_spelling_on_404() {
        let mut machine = ResendOtp::new("https://vtop.example", "c", 1_700_000_000);
        let Step::Send(first) = machine.start() else {
            panic!()
        };
        assert!(first.url.ends_with("/vtop/resendSecurityOtp"));
        let Step::Send(second) = machine.feed(answer(404, &first.url, "")) else {
            panic!()
        };
        assert!(second.url.ends_with("/vtop/resendSecurityOTP"));
        // When VTOP mailed it, by VTOP's clock.
        let mut sent = answer(200, &second.url, r#"{"status":"sent"}"#);
        sent.headers
            .push(("Date".into(), "Sat, 14 Nov 2026 15:24:48 GMT".into()));
        assert!(matches!(machine.feed(sent), Step::Done(Ok(1_794_669_888))));
        let mut machine = ResendOtp::new("https://vtop.example", "c", 1_700_000_000);
        machine.start();
        assert!(matches!(
            machine.feed(answer(200, "u", "<html>error</html>")),
            Step::Done(Err(_))
        ));
        // A negated send is not a sent code, though it holds both words.
        let mut machine = ResendOtp::new("https://vtop.example", "c", 1_700_000_000);
        machine.start();
        assert!(matches!(
            machine.feed(answer(200, "u", "OTP not sent. Please try again.")),
            Step::Done(Err(_))
        ));
        let mut machine = ResendOtp::new("https://vtop.example", "c", 1_700_000_000);
        machine.start();
        assert!(matches!(
            machine.feed(answer(200, "u", "OTP could not be sent.")),
            Step::Done(Err(_))
        ));
        // A failure status carrying a SUCCESS body mailed nothing.
        let mut machine = ResendOtp::new("https://vtop.example", "c", 1_700_000_000);
        machine.start();
        assert!(matches!(
            machine.feed(answer(500, "u", r#"{"status":"SUCCESS"}"#)),
            Step::Done(Err(_))
        ));
        // A message-only JSON reply still reads by its text.
        let mut machine = ResendOtp::new("https://vtop.example", "c", 1_700_000_000);
        machine.start();
        assert!(matches!(
            machine.feed(answer(200, "u", r#"{"message":"OTP sent"}"#)),
            Step::Done(Ok(1_700_000_000))
        ));
    }
}
