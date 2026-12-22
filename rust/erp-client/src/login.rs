//! Login form discovery and login-outcome classification.
//!
//! Field names, hidden tokens and the POST shape were not captured
//! in recon (docs/ERP-MECHANICS.md §1.4 [O]), so nothing here
//! hardcodes them: the form is read from the served login page —
//! the form containing a password input, its action, hidden
//! fields, identifier/password/captcha/remember-me field names and
//! the captcha image — exactly as a browser would submit it. A
//! page whose form cannot be read unambiguously is drift
//! (`UnrecognisedLayout`): the client never guesses a field name
//! and submits credentials into the guess.
//!
//! Outcome classification is wording-based with the taxonomy of
//! `erp_proto::auth`: captcha-wrong, invalid credentials, lockout
//! (with printed wait when present), password-expired, success
//! (signed-in menu present), drift (neither form nor menu), and
//! unknown rejection → `AuthenticationFailed`, which the gate
//! counts against the credential budget so an unrecognised
//! rejection can never become a free replay channel (PHASE-F §5).
//! The marker phrases are generic portal English, to be confirmed
//! against captured wording in Phase E; they classify, they never
//! echo page text into errors.

use std::fmt;

use erp_proto::error::ErpError;

use crate::html::{Event, scan, visible_text};
use crate::menu::MenuMap;
use crate::url::Origin;

/// The login form as served. In-memory only: the action URL and
/// hidden token values are session-scoped and never persisted or
/// logged (`Debug` shows field names only).
#[derive(Clone, PartialEq, Eq)]
pub struct LoginForm {
    /// Absolute, on-pin form action URL.
    pub action: String,
    pub identifier_field: String,
    pub password_field: String,
    /// Captcha answer field, when the form carries one. `None`
    /// when this login presents no captcha ([O] frequency,
    /// ERP-MECHANICS §1.5) — then no captcha field is submitted.
    pub captcha_field: Option<String>,
    /// Remember-Me checkbox field, when present. Submitted only
    /// when the student opts in; its effect is unmeasured [O]
    /// (§1.6), so the client never checks it silently.
    pub remember_field: Option<String>,
    /// Named submit button, when the form has one (some portals
    /// require it in the POST body).
    pub submit_field: Option<(String, String)>,
    /// Hidden fields exactly as served (tokens included).
    pub hidden_fields: Vec<(String, String)>,
    /// Absolute, on-pin captcha image URL, when the page shows one.
    pub captcha_image_url: Option<String>,
}

impl fmt::Debug for LoginForm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LoginForm")
            .field("identifier_field", &self.identifier_field)
            .field("password_field", &self.password_field)
            .field("captcha_field", &self.captcha_field)
            .field("remember_field", &self.remember_field)
            .field(
                "hidden_field_names",
                &self
                    .hidden_fields
                    .iter()
                    .map(|(name, _)| name.as_str())
                    .collect::<Vec<_>>(),
            )
            .field("has_captcha_image", &self.captcha_image_url.is_some())
            .finish_non_exhaustive()
    }
}

#[derive(Default)]
struct RawForm {
    action: Option<String>,
    method: Option<String>,
    inputs: Vec<RawInput>,
    images: Vec<RawImage>,
}

#[derive(Clone)]
struct RawInput {
    input_type: String,
    disabled: bool,
    /// `formaction`/`formmethod`/`formenctype` on a submit
    /// control: the browser would send credentials somewhere
    /// other than the discovered action/method. Refused.
    form_override: bool,
    name: Option<String>,
    id: String,
    placeholder: String,
    value: String,
}

impl RawInput {
    fn hint(&self) -> String {
        format!(
            "{} {} {}",
            self.name.as_deref().unwrap_or_default(),
            self.id,
            self.placeholder
        )
        .to_ascii_lowercase()
    }
}

#[derive(Clone)]
struct RawImage {
    src: Option<String>,
    hint: String,
}

/// True when the page carries a password input — the login-page
/// signal used for expiry detection (a fetch bouncing back to the
/// login form means the session is dead; ERP-MECHANICS §6).
pub fn page_has_login_form(html: &str) -> bool {
    scan(html).iter().any(|event| {
        event.is_start("input")
            && event
                .attr("type")
                .is_some_and(|t| t.eq_ignore_ascii_case("password"))
    })
}

/// Read the login form from a served page. `page_url` is the URL
/// the page came from (for resolving the action/image). Errors are
/// drift: no password form, a GET password form (credentials must
/// never travel in a URL), unnamed credential fields, or an
/// off-pin action/image.
pub fn discover_login_form(
    html: &str,
    page_url: &str,
    origin: &Origin,
) -> Result<LoginForm, ErpError> {
    let events = scan(html);
    let mut forms: Vec<RawForm> = Vec::new();
    let mut current: Option<RawForm> = None;
    let mut page_images: Vec<RawImage> = Vec::new();
    for event in &events {
        match event {
            Event::StartTag { name, .. } if name == "form" => {
                if current.is_some() {
                    continue;
                }
                current = Some(RawForm {
                    action: event.attr("action").map(str::to_string),
                    method: event.attr("method").map(str::to_string),
                    ..RawForm::default()
                });
            }
            Event::EndTag { name } if name == "form" => {
                if let Some(form) = current.take() {
                    forms.push(form);
                }
            }
            Event::StartTag { name, .. } if name == "input" => {
                if let Some(form) = current.as_mut() {
                    form.inputs.push(RawInput {
                        input_type: event.attr("type").unwrap_or("text").to_ascii_lowercase(),
                        disabled: event.attr("disabled").is_some(),
                        form_override: ["formaction", "formmethod", "formenctype"]
                            .iter()
                            .any(|attr| event.attr(attr).is_some()),
                        name: event.attr("name").map(str::to_string),
                        id: event.attr("id").unwrap_or_default().to_string(),
                        placeholder: event.attr("placeholder").unwrap_or_default().to_string(),
                        value: event.attr("value").unwrap_or_default().to_string(),
                    });
                }
            }
            Event::StartTag { name, .. } if name == "button" => {
                if let Some(form) = current.as_mut() {
                    // No `type` (or an invalid one) defaults to
                    // submit in a browser.
                    let button_type = event
                        .attr("type")
                        .unwrap_or("submit")
                        .trim()
                        .to_ascii_lowercase();
                    if button_type == "submit" {
                        form.inputs.push(RawInput {
                            input_type: "submit".to_string(),
                            disabled: event.attr("disabled").is_some(),
                            form_override: ["formaction", "formmethod", "formenctype"]
                                .iter()
                                .any(|attr| event.attr(attr).is_some()),
                            name: event.attr("name").map(str::to_string),
                            id: event.attr("id").unwrap_or_default().to_string(),
                            placeholder: String::new(),
                            value: event.attr("value").unwrap_or_default().to_string(),
                        });
                    }
                }
            }
            Event::StartTag { name, .. } if name == "img" => {
                let image = RawImage {
                    src: event.attr("src").map(str::to_string),
                    hint: format!(
                        "{} {} {} {}",
                        event.attr("id").unwrap_or_default(),
                        event.attr("alt").unwrap_or_default(),
                        event.attr("class").unwrap_or_default(),
                        event.attr("src").unwrap_or_default()
                    )
                    .to_ascii_lowercase(),
                };
                match current.as_mut() {
                    Some(form) => form.images.push(image),
                    None => page_images.push(image),
                }
            }
            _ => {}
        }
    }
    if let Some(form) = current.take() {
        forms.push(form);
    }

    // Disabled controls are never submitted by a browser, so they
    // do not count here or anywhere below. More than one password
    // form (login + change-password) is ambiguous: drift, never
    // first-one-wins with credentials.
    let mut password_forms: Vec<RawForm> = forms
        .into_iter()
        .filter(|f| {
            f.inputs
                .iter()
                .any(|i| i.input_type == "password" && !i.disabled)
        })
        .collect();
    if password_forms.len() > 1 {
        return Err(ErpError::layout(
            "login",
            "several password forms on the page; which one logs in is ambiguous",
        ));
    }
    let form = password_forms
        .pop()
        .ok_or_else(|| ErpError::layout("login", "no password form on the page"))?;
    if form
        .inputs
        .iter()
        .filter(|i| i.input_type == "password" && !i.disabled)
        .count()
        > 1
    {
        return Err(ErpError::layout(
            "login",
            "several password fields on the login form; ambiguous",
        ));
    }

    // A password form that submits by GET would put credentials in
    // the URL (logs, history, referrers). Refuse, never adapt.
    if !form
        .method
        .as_deref()
        .is_some_and(|method| method.trim().eq_ignore_ascii_case("post"))
    {
        return Err(ErpError::layout(
            "login",
            "password form does not submit by POST",
        ));
    }

    if form
        .inputs
        .iter()
        .any(|i| i.input_type == "submit" && !i.disabled && i.form_override)
    {
        return Err(ErpError::layout(
            "login",
            "submit control overrides the form action/method; refused",
        ));
    }
    let password = form
        .inputs
        .iter()
        .find(|i| i.input_type == "password" && !i.disabled)
        .ok_or_else(|| ErpError::layout("login", "password field vanished"))?;
    let password_field = named(password, "password")?;

    let text_like: Vec<&RawInput> = form
        .inputs
        .iter()
        .filter(|i| {
            !i.disabled
                && matches!(
                    i.input_type.as_str(),
                    "text" | "email" | "tel" | "number" | ""
                )
        })
        .collect();
    // Captcha field: hinted by name/id/placeholder first.
    let captcha = text_like.iter().copied().find(|i| {
        let hint = i.hint();
        hint.contains("captcha") || hint.contains("verify") || hint.contains("security code")
    });
    // Identifier: hinted, else the first text-like field that is
    // not the captcha field.
    let identifier = text_like
        .iter()
        .copied()
        .filter(|i| captcha.is_none_or(|c| !std::ptr::eq(*i, c)))
        .find(|i| {
            let hint = i.hint();
            [
                "user",
                "login",
                "prn",
                "roll",
                "email",
                "student id",
                "userid",
            ]
            .iter()
            .any(|needle| hint.contains(needle))
        })
        .or_else(|| {
            text_like
                .iter()
                .copied()
                .find(|i| captcha.is_none_or(|c| !std::ptr::eq(*i, c)))
        })
        .ok_or_else(|| ErpError::layout("login", "no identifier field on the form"))?;
    let identifier_field = named(identifier, "identifier")?;
    // Unhinted captcha: a remaining text-like field, but only when
    // the page also shows a captcha-ish image — otherwise the
    // extra field is something else (a search box) and this login
    // simply presents no captcha.
    let has_captcha_image = form
        .images
        .iter()
        .chain(page_images.iter())
        .any(|img| img.hint.contains("captcha"));
    let captcha = captcha.or_else(|| {
        if has_captcha_image {
            text_like
                .iter()
                .copied()
                .find(|i| !std::ptr::eq(*i, identifier))
        } else {
            None
        }
    });
    let captcha_field = match captcha {
        Some(input) => Some(named(input, "captcha")?),
        None => None,
    };

    let remember_field = form
        .inputs
        .iter()
        .find(|i| i.input_type == "checkbox" && !i.disabled && i.hint().contains("remember"))
        .and_then(|i| i.name.clone())
        .filter(|name| !name.trim().is_empty());
    let submit_field = form
        .inputs
        .iter()
        .find(|i| {
            i.input_type == "submit"
                && !i.disabled
                && i.name.as_deref().is_some_and(|n| !n.trim().is_empty())
        })
        .map(|i| (i.name.clone().unwrap_or_default(), i.value.clone()));
    let hidden_fields: Vec<(String, String)> = form
        .inputs
        .iter()
        .filter(|i| i.input_type == "hidden" && !i.disabled)
        .filter_map(|i| {
            i.name
                .clone()
                .filter(|name| !name.trim().is_empty())
                .map(|name| (name, i.value.clone()))
        })
        .collect();

    // Every credential-bearing name must be distinct: a hidden
    // token, the identifier, the captcha or the submit button
    // sharing the password field's name (or each other's) makes
    // the POST body ambiguous — which value the ERP reads as the
    // password is a guess, and credentials are never guessed
    // with. (Duplicate hidden names alone are verbatim browser
    // behaviour and stay.)
    {
        let mut credential_names: Vec<&str> =
            vec![identifier_field.as_str(), password_field.as_str()];
        if let Some(captcha) = &captcha_field {
            credential_names.push(captcha.as_str());
        }
        if let Some(remember) = &remember_field {
            credential_names.push(remember.as_str());
        }
        if let Some((submit, _)) = &submit_field {
            credential_names.push(submit.as_str());
        }
        let mut sorted = credential_names.clone();
        sorted.sort_unstable();
        if sorted.windows(2).any(|pair| pair.first() == pair.get(1))
            || hidden_fields
                .iter()
                .any(|(name, _)| credential_names.contains(&name.as_str()))
        {
            return Err(ErpError::layout(
                "login",
                "login form reuses a field name for two submitted values; ambiguous",
            ));
        }
    }

    let action = match &form.action {
        Some(action) if !action.trim().is_empty() && !action.trim().starts_with('#') => origin
            .resolve(page_url, action)
            .ok_or_else(|| ErpError::layout("login", "form action is off the ERP origin"))?,
        // Missing/fragment action submits to the page itself — but
        // only after the pin check: page_url is never trusted raw
        // with credentials.
        _ => origin
            .resolve(page_url, page_url)
            .ok_or_else(|| ErpError::layout("login", "login page is off the ERP origin"))?,
    };

    // Captcha image: hinted image in the form, else hinted image
    // on the page, else the form's only image when a captcha field
    // exists. An off-pin image is drift — the captcha is never
    // fetched from another host.
    let images: Vec<&RawImage> = form.images.iter().chain(page_images.iter()).collect();
    let captcha_image = images
        .iter()
        .copied()
        .find(|img| img.hint.contains("captcha"))
        .or_else(|| {
            if captcha_field.is_some() && form.images.len() == 1 {
                form.images.first()
            } else {
                None
            }
        });
    let captcha_image_url = match captcha_image.and_then(|img| img.src.as_deref()) {
        Some(src) => Some(
            origin
                .resolve(page_url, src)
                .ok_or_else(|| ErpError::layout("login", "captcha image is off the ERP origin"))?,
        ),
        None => None,
    };
    if captcha_field.is_some() && captcha_image_url.is_none() {
        return Err(ErpError::layout(
            "login",
            "captcha field present but no captcha image found",
        ));
    }

    Ok(LoginForm {
        action,
        identifier_field,
        password_field,
        captcha_field,
        remember_field,
        submit_field,
        hidden_fields,
        captcha_image_url,
    })
}

fn named(input: &RawInput, what: &str) -> Result<String, ErpError> {
    input
        .name
        .clone()
        .filter(|name| !name.trim().is_empty())
        .ok_or_else(|| ErpError::layout("login", format!("{what} field has no name")))
}

/// What a login POST's final page means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoginOutcome {
    /// Signed-in menu present; the map is this session's.
    Success(MenuMap),
    /// Rejected; the error classifies through `erp_proto::auth`.
    Rejected(ErpError),
    /// Neither menu nor login form: ERP changed/maintenance.
    Drift,
}

/// Classify the final page after a login POST (redirects already
/// followed by the client, same-host only).
pub fn classify_login_response(
    status: u16,
    html: &str,
    page_url: &str,
    origin: &Origin,
) -> LoginOutcome {
    if (500..600).contains(&status) {
        return LoginOutcome::Rejected(ErpError::ErpServerError(format!(
            "ERP answered HTTP {status} to the login attempt"
        )));
    }
    if status == 401 || status == 403 {
        // An auth rejection with no wording: budget-counted via
        // AuthenticationFailed, never a free replay.
        return LoginOutcome::Rejected(ErpError::AuthenticationFailed(
            "login rejected by the ERP".to_string(),
        ));
    }
    if !(200..300).contains(&status) {
        // A redirect/4xx final page is not a signed-in page even
        // if its body carries menu labels.
        return LoginOutcome::Drift;
    }
    if !page_has_login_form(html) && MenuMap::page_looks_signed_in(html, page_url, origin) {
        return LoginOutcome::Success(MenuMap::discover(html, page_url, origin));
    }
    if !page_has_login_form(html) {
        return LoginOutcome::Drift;
    }
    let text = visible_text(&scan(html)).to_ascii_lowercase();
    LoginOutcome::Rejected(classify_rejection_text(&text))
}

/// Wording → error. Order matters: lockout and password-expired
/// outrank the generic phrases they may be printed alongside.
fn classify_rejection_text(text: &str) -> ErpError {
    let has = |needles: &[&str]| needles.iter().any(|needle| text.contains(needle));
    if has(&[
        "account is locked",
        "account locked",
        "locked out",
        "too many attempts",
        "too many failed",
        "maximum attempts",
    ]) {
        return ErpError::LockedOut {
            retry_after_secs: parse_retry_after_secs(text),
        };
    }
    if has(&[
        "password has expired",
        "password expired",
        "password is expired",
        "change your password",
        "must change your password",
    ]) {
        return ErpError::PasswordExpired;
    }
    if text.contains("captcha")
        && has(&[
            "incorrect",
            "invalid",
            "wrong",
            "mismatch",
            "does not match",
            "not match",
            "failed",
        ])
    {
        return ErpError::CaptchaWrong;
    }
    if has(&[
        "invalid username",
        "invalid user",
        "invalid credentials",
        "invalid login",
        "incorrect password",
        "wrong password",
        "username or password",
        "user name or password",
        "login failed",
        "authentication failed",
        "invalid password",
    ]) {
        return ErpError::InvalidCredentials;
    }
    // Unknown rejection wording: budget-counted, wording not echoed.
    ErpError::AuthenticationFailed("login rejected by the ERP".to_string())
}

/// "try again after 15 minutes" / "locked for 30 min" / "after
/// 2 hours" → seconds. Only a number directly tied to a time unit
/// near a wait/lock phrase counts; anything else is unknown
/// duration, which the gate handles without guessing.
fn parse_retry_after_secs(text: &str) -> Option<u64> {
    let words: Vec<&str> = text.split_whitespace().collect();
    for (idx, word) in words.iter().enumerate() {
        let Ok(value) = word
            .trim_matches(|c: char| !c.is_ascii_digit())
            .parse::<u64>()
        else {
            continue;
        };
        if value == 0 || value > 100_000 {
            continue;
        }
        let unit = words.get(idx + 1).copied().unwrap_or_default();
        let multiplier = if unit.starts_with("second") || unit == "sec" || unit == "secs" {
            1
        } else if unit.starts_with("minute") || unit == "min" || unit == "mins" {
            60
        } else if unit.starts_with("hour") {
            3600
        } else {
            continue;
        };
        // The wait phrase must be in the neighbourhood, so a stray
        // "attempt 3 of 5 minutes" style line cannot invent a wait.
        let window_start = idx.saturating_sub(6);
        let window = words
            .get(window_start..=(idx + 1).min(words.len().saturating_sub(1)))
            .unwrap_or_default()
            .join(" ");
        let window_words: Vec<&str> = window.split_whitespace().collect();
        let wait_phrase = window_words.iter().any(|w| {
            matches!(
                w.trim_matches(|c: char| !c.is_ascii_alphabetic()),
                "after" | "for" | "wait" | "locked"
            )
        }) || window_words.windows(2).any(|pair| pair == ["try", "again"]);
        if wait_phrase {
            let secs = value.saturating_mul(multiplier);
            // A lockout longer than a week is a misparse, not a wait.
            if secs <= 7 * 24 * 3600 {
                return Some(secs);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "https://mitaoe.mastersofterp.in/login";

    #[test]
    fn discovers_form_as_served() {
        let html = r#"<form action="/enc/auth" method="POST">
            <input type="hidden" name="_token" value="tok123">
            <input type="text" name="txtUser" placeholder="User ID">
            <input type="password" name="txtPass">
            <img src="/captcha/refresh" alt="Captcha">
            <input type="text" name="txtCaptcha" placeholder="Enter captcha">
            <label><input type="checkbox" name="chkRemember"> Remember Me</label>
            <input type="submit" name="btnLogin" value="Login">
        </form>"#;
        let form = discover_login_form(html, PAGE, &Origin::erp()).expect("form");
        assert_eq!(form.action, "https://mitaoe.mastersofterp.in/enc/auth");
        assert_eq!(form.identifier_field, "txtUser");
        assert_eq!(form.password_field, "txtPass");
        assert_eq!(form.captcha_field.as_deref(), Some("txtCaptcha"));
        assert_eq!(form.remember_field.as_deref(), Some("chkRemember"));
        assert_eq!(
            form.submit_field,
            Some(("btnLogin".to_string(), "Login".to_string()))
        );
        assert_eq!(
            form.hidden_fields,
            vec![("_token".to_string(), "tok123".to_string())]
        );
        assert_eq!(
            form.captcha_image_url.as_deref(),
            Some("https://mitaoe.mastersofterp.in/captcha/refresh")
        );
        let shown = format!("{form:?}");
        assert!(!shown.contains("tok123"), "{shown}");
        assert!(!shown.contains("enc/auth"), "{shown}");
    }

    #[test]
    fn refuses_get_forms_and_off_pin_actions() {
        let get_form = r#"<form action="/login" method="get">
            <input name="u"><input type="password" name="p"></form>"#;
        assert!(discover_login_form(get_form, PAGE, &Origin::erp()).is_err());
        let off_pin = r#"<form action="https://evil.example/login" method="post">
            <input name="u"><input type="password" name="p"></form>"#;
        assert!(discover_login_form(off_pin, PAGE, &Origin::erp()).is_err());
        let missing_method = r#"<form action="/login">
            <input name="u"><input type="password" name="p"></form>"#;
        assert!(discover_login_form(missing_method, PAGE, &Origin::erp()).is_err());
        let empty_action = r#"<form method="post">
            <input name="u"><input type="password" name="p"></form>"#;
        assert!(
            discover_login_form(empty_action, "https://evil.example/login", &Origin::erp())
                .is_err()
        );
        let no_form = "<p>maintenance</p>";
        assert!(discover_login_form(no_form, PAGE, &Origin::erp()).is_err());
    }

    #[test]
    fn refuses_duplicate_credential_names_and_formaction_override() {
        // Hidden token sharing the password field's name: which
        // value the ERP reads as the password would be a guess.
        let dup = r#"<form action="/login" method="post">
            <input type="hidden" name="p" value="tok">
            <input name="u"><input type="password" name="p"></form>"#;
        assert!(discover_login_form(dup, PAGE, &Origin::erp()).is_err());
        let same = r#"<form action="/login" method="post">
            <input name="x"><input type="password" name="x"></form>"#;
        assert!(discover_login_form(same, PAGE, &Origin::erp()).is_err());
        let override_form = r#"<form action="/login" method="post">
            <input name="u"><input type="password" name="p">
            <input type="submit" name="go" formaction="https://evil.example/x"></form>"#;
        assert!(discover_login_form(override_form, PAGE, &Origin::erp()).is_err());
        // A <button type="submit"> is captured as the submit field.
        let button = r#"<form action="/login" method="post">
            <input name="u"><input type="password" name="p">
            <button name="go" value="1">Login</button></form>"#;
        let form = discover_login_form(button, PAGE, &Origin::erp()).expect("form");
        assert_eq!(form.submit_field, Some(("go".to_string(), "1".to_string())));
    }

    #[test]
    fn rejection_wording_classifies_exactly() {
        let origin = Origin::erp();
        let page = |msg: &str| {
            format!(
                "<p>{msg}</p><form method='post'><input name='u'>\
                 <input type='password' name='p'></form>"
            )
        };
        let cases: [(&str, ErpError); 6] = [
            ("Invalid username or password", ErpError::InvalidCredentials),
            ("Captcha entered is incorrect", ErpError::CaptchaWrong),
            (
                "Your account is locked. Try again after 15 minutes.",
                ErpError::LockedOut {
                    retry_after_secs: Some(900),
                },
            ),
            (
                "Account locked due to too many attempts",
                ErpError::LockedOut {
                    retry_after_secs: None,
                },
            ),
            ("Your password has expired", ErpError::PasswordExpired),
            (
                "Something unexpected happened",
                ErpError::AuthenticationFailed("login rejected by the ERP".to_string()),
            ),
        ];
        for (msg, expected) in cases {
            assert_eq!(
                classify_login_response(200, &page(msg), PAGE, &origin),
                LoginOutcome::Rejected(expected),
                "{msg}"
            );
        }
        assert_eq!(
            classify_login_response(200, "<p>maintenance</p>", PAGE, &origin),
            LoginOutcome::Drift
        );
        assert!(matches!(
            classify_login_response(503, "", PAGE, &origin),
            LoginOutcome::Rejected(ErpError::ErpServerError(_))
        ));
    }
}
