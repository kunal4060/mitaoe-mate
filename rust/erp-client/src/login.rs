//! Login form discovery and login-outcome classification.
//!
//! The form is read from the served login page — the form
//! containing a password input, its action, hidden fields,
//! identifier/password/captcha/remember-me field names and the
//! captcha image — exactly as a browser would submit it, so no
//! field name is hardcoded. A page whose form cannot be read
//! unambiguously is drift (`UnrecognisedLayout`): the client
//! never guesses a field name and submits credentials into the
//! guess.
//!
//! Captured live 23 Dec 2026, the real page is an ASP.NET
//! WebForms form: the login captcha is an inline
//! `data:image/png;base64,…` image (not a fetchable URL — a
//! second, forgot-password-modal captcha image is a separate
//! `CaptchaImage.axd` and must not be used for login; refresh
//! is the `default.aspx/GetLoginCaptcha` PageMethod returning
//! a fresh data URI in JSON `.d`), and "Sign In" is a
//! `javascript:__doPostBack('btnLogin','')` anchor, not a
//! submit button (the only submit inputs are the forgot
//! modal's Reset/Cancel). Its `encryptData()` RSA-encrypts
//! `nonce|value` for both credentials into hidden fields,
//! with the key/nonce in `window.RSA_*` globals on the page.
//! Discovery therefore carries an inline-captcha variant, a
//! postback event target and the RSA parameters; all are
//! recognised generically from the served markup, never
//! assumed or hardcoded.
//!
//! The forgot-password modal lives inside the same form, so a
//! browser login POST also carries its text fields
//! (`txtName` / `txt_emailid` / `txt_captcha`) empty; discovery
//! models them as [`LoginForm::empty_fields`] (never as the
//! identifier/captcha when a real login field exists, whatever
//! the DOM order) for the send path to post empty. Likewise a
//! signed-in page can carry a change-password modal full of
//! password inputs: only the captured login markers
//! (`txt_password` / `btnLogin` / `txtcaptcha`) count as "this
//! is the login form" ([`page_has_login_form`]), so such a
//! modal never vetoes a dashboard success or reads as expiry.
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
//! echo page text into errors. Every rejection/drift outcome
//! carries a [`LoginRejectionDiagnostic`] — category plus
//! login-marker and menu-label counts, as a sanitised slug the
//! host can log (`login_reject=invalid markers=3 menu=0`). The
//! wording match is whole-page substring, so the counts are what
//! lets a log line distinguish a real bounce-back login page
//! (markers present, no menu) from a phrase that merely appears
//! somewhere on a signed-in page; the slug carries no ERP text,
//! URL or credential material.

use std::fmt;

use erp_proto::error::ErpError;
use erp_proto::http::MAX_CAPTCHA_IMAGE_BYTES;

use crate::html::{Event, scan, visible_text};
use crate::menu::MenuMap;
use crate::url::Origin;

/// Where the captcha image bytes come from. `Url` is fetched
/// through the origin pin; `Inline` was decoded and validated
/// from a `data:` URI in the page itself, so presenting it
/// needs no fetch (and refresh re-reads the login page — there
/// is no image URL to re-fetch).
#[derive(Clone, PartialEq, Eq)]
pub enum CaptchaImageSource {
    /// Absolute, on-pin captcha image URL.
    Url(String),
    /// Decoded inline image. `content_type` is the validated
    /// declared type (`image/png`, `image/jpeg`, `image/gif`
    /// or `image/webp` — never SVG), already checked against
    /// the bytes' magic signature.
    Inline {
        bytes: Vec<u8>,
        content_type: &'static str,
    },
}

/// Per-fetch RSA parameters for the page's `encryptData()`
/// (RSA PKCS#1 v1.5 over `nonce|value` for both credentials,
/// captured 23 Dec 2026), parsed from the `window.RSA_MOD_B64`
/// / `RSA_EXP_B64` / `RSA_NONCE` globals in the served page.
/// Never hardcoded, never logged: `Debug` shows presence only.
/// The encryption itself is wired in the client's send path;
/// discovery only extracts and validates the parameters.
#[derive(Clone, PartialEq, Eq)]
pub struct RsaLoginParams {
    /// RSA modulus as served: 344 chars of standard base64
    /// over 256 bytes (validated at discovery; the crypto
    /// layer re-validates canonically before encrypting).
    pub modulus_b64: String,
    /// RSA public exponent as served, standard base64
    /// (`AQAB` = 65537 as captured).
    pub exponent_b64: String,
    /// Per-fetch nonce prefixed to each credential plaintext.
    pub nonce: String,
    /// Hidden field carrying the base64 RSA ciphertext of
    /// `nonce|username` (`hdnusername` as captured).
    pub username_ciphertext_field: String,
    /// Hidden field carrying the base64 RSA ciphertext of
    /// `nonce|password` (`hdnpassword` as captured).
    pub password_ciphertext_field: String,
}

impl fmt::Debug for RsaLoginParams {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RsaLoginParams")
            .field("modulus_b64", &"<redacted>")
            .field("exponent_b64", &"<redacted>")
            .field("nonce", &"<redacted>")
            .field("username_ciphertext_field", &self.username_ciphertext_field)
            .field("password_ciphertext_field", &self.password_ciphertext_field)
            .finish()
    }
}

impl fmt::Debug for CaptchaImageSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            // The URL carries a session-encrypted segment; the
            // inline bytes are the captcha itself. Neither is
            // ever shown.
            Self::Url(_) => write!(f, "Url(<redacted>)"),
            Self::Inline {
                bytes,
                content_type,
            } => f
                .debug_struct("Inline")
                .field("bytes_len", &bytes.len())
                .field("content_type", content_type)
                .finish(),
        }
    }
}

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
    /// The captcha input carries an uppercase handler
    /// (`onkeyup`/`oninput` calling `toUpperCase()`, as the
    /// real `txtcaptcha` does): a browser posts the answer
    /// uppercased, so the client trims and uppercases it too.
    /// Without the handler the answer is posted as typed —
    /// a case-sensitive captcha must not be mangled.
    pub captcha_uppercase: bool,
    /// Remember-Me checkbox field, when present. Submitted only
    /// when the student opts in; its effect is unmeasured [O]
    /// (§1.6), so the client never checks it silently.
    pub remember_field: Option<String>,
    /// Named submit button to include in the POST body, when
    /// the login action is one. Reset/cancel/forgot-password
    /// submits (the forgot modal's, on the real page) are never
    /// selected: sending one would tell the ERP a different
    /// button was pressed.
    pub submit_field: Option<(String, String)>,
    /// WebForms postback target for the login action, when
    /// "Sign In" is a `__doPostBack('<target>','')` anchor and
    /// the form carries the `__EVENTTARGET` hidden field the
    /// browser script would set. The client submits that hidden
    /// field with this value instead of its served (empty) one,
    /// exactly as `__doPostBack` does. `None` when a submit
    /// button is the login action or no such anchor/hidden
    /// field pair exists — the field is never invented.
    pub event_target: Option<String>,
    /// Hidden fields exactly as served (tokens included).
    pub hidden_fields: Vec<(String, String)>,
    /// Forgot-password modal text fields served inside the
    /// login form (`txtName` / `txt_emailid` / `txt_captcha`,
    /// as captured), in served order, duplicates included.
    /// A browser posts every successful control in the form,
    /// so an untouched modal rides along empty on the login
    /// POST; the send path posts each of these with an empty
    /// value, exactly that shape. Only the captured modal
    /// names are modelled — any other extra text field is not
    /// assumed to be the modal's — and a modal-named field
    /// that had to serve as the identifier/captcha itself
    /// (no real login field on the form) is not listed here.
    /// Disabled modal fields are never submitted by a browser
    /// and are not listed.
    pub empty_fields: Vec<String>,
    /// Captcha image source, when the page shows one.
    pub captcha_image: Option<CaptchaImageSource>,
    /// RSA parameters when the page carries all three
    /// `window.RSA_*` globals; `None` only on a generic page
    /// with neither the globals nor the `hdnusername` /
    /// `hdnpassword` ciphertext carriers. Carriers with absent
    /// or partial globals, and a partial set of globals, are
    /// drift — never a plaintext downgrade or a guess.
    pub rsa: Option<RsaLoginParams>,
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
            .field(
                "submit_field_name",
                &self.submit_field.as_ref().map(|(n, _)| n),
            )
            .field("empty_fields", &self.empty_fields)
            .field("event_target", &self.event_target)
            .field("captcha_uppercase", &self.captcha_uppercase)
            .field("captcha_image", &self.captcha_image)
            .field("rsa", &self.rsa)
            .finish_non_exhaustive()
    }
}

#[derive(Default)]
struct RawForm {
    action: Option<String>,
    method: Option<String>,
    inputs: Vec<RawInput>,
    images: Vec<RawImage>,
    anchors: Vec<RawAnchor>,
}

/// An `<a>` inside the form, with its visible text. Only used
/// to recognise a WebForms `__doPostBack` sign-in anchor.
#[derive(Clone)]
struct RawAnchor {
    href: Option<String>,
    text: String,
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
    /// An inline handler uppercases the value as typed
    /// (`onkeyup="…toUpperCase()…"`).
    uppercase_handler: bool,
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
    /// Lowercased id (the strongest captcha signal: the login
    /// captcha element's exact id `imgCaptcha`, vs a forgot
    /// modal's `imgForgotCaptcha`, whose id also contains
    /// "captcha" but is not the login captcha).
    id: String,
    /// Lowercased id/alt/class/src hint. A `data:` src
    /// contributes only its scheme: its base64 payload is not a
    /// hint (it could contain any substring by chance) and
    /// copying it into a hint string is wasted memory.
    hint: String,
}

/// Captured login-form markers (23 Dec 2026): the password
/// field, the sign-in postback control and the captcha answer
/// field, by `name`/`id`. ASP.NET naming containers can prefix
/// them (`ctl00$…$txt_password` as a name, `ctl00_…_txt_password`
/// as an id), so a `$`/`_`-separated suffix matches too.
const LOGIN_FORM_MARKERS: [&str; 3] = ["txt_password", "btnLogin", "txtcaptcha"];

/// Captured forgot-password modal text fields, served inside
/// the login form and posted empty by a browser login POST
/// (see [`LoginForm::empty_fields`]). Exact names: the modal
/// captcha `txt_captcha` must never be confused with the
/// login captcha `txtcaptcha`.
const MODAL_EMPTY_FIELDS: [&str; 3] = ["txtName", "txt_emailid", "txt_captcha"];

fn is_login_marker(value: &str) -> bool {
    let value = value.trim();
    LOGIN_FORM_MARKERS.iter().any(|marker| {
        value.eq_ignore_ascii_case(marker)
            || value
                .get(value.len().saturating_sub(marker.len() + 1)..)
                .is_some_and(|tail| {
                    // `…$txt_password` / `…_txt_password`: the
                    // whole marker after one separator, so
                    // `xtxt_password` and a plain `password`
                    // never match.
                    (tail.starts_with('$') || tail.starts_with('_'))
                        && tail
                            .get(1..)
                            .is_some_and(|name| name.eq_ignore_ascii_case(marker))
                })
    })
}

/// True when the page carries the actual login form — one of
/// the captured markers ([`LOGIN_FORM_MARKERS`]) as an
/// input/button/anchor `name` or `id`, or a
/// `__doPostBack('btnLogin','')` anchor. This is the
/// login-page signal used for expiry detection (a fetch
/// bouncing back to the login form means the session is dead;
/// ERP-MECHANICS §6) and the veto on a signed-in
/// classification.
///
/// Deliberately *not* "any password input": a signed-in
/// dashboard can carry a change-password modal (old/new/confirm
/// password inputs, its own button), and counting that as the
/// login form vetoed a real login success and would read every
/// such page as an expired session. The forgot modal's
/// `txt_captcha` is likewise not a marker — only the login
/// captcha field `txtcaptcha` is. Disabled markers still
/// count: the form is on the page even if a control is off.
pub fn page_has_login_form(html: &str) -> bool {
    login_marker_count(html) > 0
}

/// How many login-marker elements the page carries (one per
/// input/button/anchor whose `name`/`id` is a captured marker,
/// or per `__doPostBack('btnLogin','')` anchor — an element
/// matching by several attributes still counts once). This is
/// the count behind [`page_has_login_form`], exposed for the
/// rejection diagnostic slug: a bounce-back login page carries
/// the form's markers, a stray phrase on a dashboard carries
/// none. Counts only — no attribute value is ever returned.
pub fn login_marker_count(html: &str) -> usize {
    scan(html)
        .iter()
        .filter(|event| {
            if !(event.is_start("input") || event.is_start("button") || event.is_start("a")) {
                return false;
            }
            if ["name", "id"]
                .iter()
                .filter_map(|attr| event.attr(attr))
                .any(is_login_marker)
            {
                return true;
            }
            event.is_start("a")
                && event
                    .attr("href")
                    .and_then(parse_do_postback)
                    .is_some_and(|target| is_login_marker(&target))
        })
        .count()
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
    // The in-form anchor currently open, accumulating its
    // visible text (nested spans etc. still contribute text).
    let mut open_anchor: Option<RawAnchor> = None;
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
                if let (Some(form), Some(anchor)) = (current.as_mut(), open_anchor.take()) {
                    form.anchors.push(anchor);
                }
                if let Some(form) = current.take() {
                    forms.push(form);
                }
            }
            Event::StartTag { name, .. } if name == "a" => {
                if current.is_some() {
                    // An unclosed previous anchor ends here, as
                    // a browser would close it.
                    if let (Some(form), Some(anchor)) = (current.as_mut(), open_anchor.take()) {
                        form.anchors.push(anchor);
                    }
                    open_anchor = Some(RawAnchor {
                        href: event.attr("href").map(str::to_string),
                        text: String::new(),
                    });
                }
            }
            Event::EndTag { name } if name == "a" => {
                if let (Some(form), Some(anchor)) = (current.as_mut(), open_anchor.take()) {
                    form.anchors.push(anchor);
                }
            }
            Event::Text(text) => {
                if let Some(anchor) = open_anchor.as_mut() {
                    // Cap: a sign-in label is a few words; a
                    // pathological anchor must not accumulate
                    // the whole page.
                    if anchor.text.len() < 256 {
                        anchor.text.extend(text.chars().take(256));
                        anchor.text.push(' ');
                    }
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
                        uppercase_handler: ["onkeyup", "oninput", "onchange"]
                            .iter()
                            .filter_map(|attr| event.attr(attr))
                            .any(|handler| handler.to_ascii_lowercase().contains("touppercase")),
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
                            uppercase_handler: false,
                        });
                    }
                }
            }
            Event::StartTag { name, .. } if name == "img" => {
                let src = event.attr("src").unwrap_or_default();
                // A data: src contributes only its scheme to
                // the hint (see RawImage); any other src is
                // truncated so a giant URL cannot bloat it.
                let src_hint: String = if src
                    .trim_start()
                    .get(..5)
                    .is_some_and(|scheme| scheme.eq_ignore_ascii_case("data:"))
                {
                    "data:".to_string()
                } else {
                    src.chars().take(256).collect()
                };
                let image = RawImage {
                    src: event.attr("src").map(str::to_string),
                    id: event.attr("id").unwrap_or_default().to_ascii_lowercase(),
                    hint: format!(
                        "{} {} {} {}",
                        event.attr("id").unwrap_or_default(),
                        event.attr("alt").unwrap_or_default(),
                        event.attr("class").unwrap_or_default(),
                        src_hint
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
    if let (Some(form), Some(anchor)) = (current.as_mut(), open_anchor.take()) {
        form.anchors.push(anchor);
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
    // The forgot modal's text fields share this form and their
    // names match the identifier/captcha hints (`txt_emailid`
    // ~ email, `txt_captcha` ~ captcha), so DOM order alone
    // must not decide: while any non-modal text field exists,
    // modal-named fields are never the identifier or the
    // captcha (they post empty instead, below). Only a form
    // with no non-modal text field at all — a generic form
    // reusing one of those names for its real field — falls
    // back to considering them.
    let is_modal_field = |i: &RawInput| {
        i.name
            .as_deref()
            .is_some_and(|name| MODAL_EMPTY_FIELDS.contains(&name))
    };
    let has_non_modal_text = text_like.iter().any(|i| !is_modal_field(i));
    let login_text: Vec<&RawInput> = text_like
        .iter()
        .copied()
        .filter(|i| !has_non_modal_text || !is_modal_field(i))
        .collect();
    // Captcha field: hinted by name/id/placeholder first.
    let captcha = login_text.iter().copied().find(|i| {
        let hint = i.hint();
        hint.contains("captcha") || hint.contains("verify") || hint.contains("security code")
    });
    // Identifier: hinted, else the first text-like field that is
    // not the captcha field.
    let identifier = login_text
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
            login_text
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
            login_text
                .iter()
                .copied()
                .find(|i| !std::ptr::eq(*i, identifier))
        } else {
            None
        }
    });
    // Modal text fields a browser would post empty (see
    // `LoginForm::empty_fields`): every enabled modal-named
    // text field that did not have to serve as the identifier
    // or captcha itself, in served order.
    let empty_fields: Vec<String> = text_like
        .iter()
        .copied()
        .filter(|i| {
            is_modal_field(i)
                && !std::ptr::eq(*i, identifier)
                && captcha.is_none_or(|c| !std::ptr::eq(*i, c))
        })
        .filter_map(|i| i.name.clone())
        .collect();
    let captcha_field = match captcha {
        Some(input) => Some(named(input, "captcha")?),
        None => None,
    };
    let captcha_uppercase = captcha.is_some_and(|input| input.uppercase_handler);

    let remember_field = form
        .inputs
        .iter()
        .find(|i| i.input_type == "checkbox" && !i.disabled && i.hint().contains("remember"))
        .and_then(|i| i.name.clone())
        .filter(|name| !name.trim().is_empty());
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

    // Which control is the login action? In order:
    // 1. A submit button hinted as login/sign-in.
    // 2. A "Sign In"/"Login" `__doPostBack` anchor, when the
    //    form carries the `__EVENTTARGET` hidden field the
    //    browser script sets (the real page: the only submits
    //    are the forgot modal's Reset/Cancel, which must never
    //    be sent as the login action).
    // 3. The first other named submit that is not a
    //    reset/cancel/forgot action.
    // 4. None: a plain POST (Enter-key form).
    // An explicit sign-in label (1 or 2) outranks an unhinted
    // submit, which on a WebForms page is some other modal's
    // button more often than it is the login.
    let submits: Vec<&RawInput> = form
        .inputs
        .iter()
        .filter(|i| {
            i.input_type == "submit"
                && !i.disabled
                && i.name.as_deref().is_some_and(|n| !n.trim().is_empty())
        })
        .collect();
    let submit_hint = |i: &RawInput| {
        format!(
            "{} {} {}",
            i.name.as_deref().unwrap_or_default(),
            i.id,
            i.value
        )
        .to_ascii_lowercase()
    };
    let is_non_login_submit = |i: &RawInput| {
        let hint = submit_hint(i);
        ["reset", "cancel", "forgot"]
            .iter()
            .any(|needle| hint.contains(needle))
    };
    let login_submit = submits.iter().copied().find(|i| {
        !is_non_login_submit(i) && {
            let hint = submit_hint(i);
            hint.contains("login") || hint.contains("signin") || hint.contains("sign in")
        }
    });
    let (submit_field, event_target) = if let Some(submit) = login_submit {
        (
            Some((
                submit.name.clone().unwrap_or_default(),
                submit.value.clone(),
            )),
            None,
        )
    } else if let Some(target) = sign_in_postback_target(&form.anchors, &hidden_fields)? {
        (None, Some(target))
    } else {
        (
            submits
                .iter()
                .copied()
                .find(|i| !is_non_login_submit(i))
                .map(|i| (i.name.clone().unwrap_or_default(), i.value.clone())),
            None,
        )
    };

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
        // A modal empty field sharing a credential or hidden
        // name would post a second, empty value under it —
        // the same ambiguity. (Modal duplicates among
        // themselves are verbatim browser behaviour and stay.)
        if sorted.windows(2).any(|pair| pair.first() == pair.get(1))
            || hidden_fields
                .iter()
                .any(|(name, _)| credential_names.contains(&name.as_str()))
            || empty_fields.iter().any(|name| {
                credential_names.contains(&name.as_str())
                    || hidden_fields.iter().any(|(hidden, _)| hidden == name)
            })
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

    // Captcha image, strongest signal first:
    // 1. The exact login-captcha id `imgCaptcha`
    //    (case-insensitive exact match; ids are stored
    //    lowercased). On the real page this is the inline
    //    data: URI, and the forgot-password modal carries its
    //    own captcha image (`imgForgotCaptcha`, a
    //    CaptchaImage.axd URL) in the same form — its id also
    //    contains "captcha", so a substring-only match sees
    //    two candidates and wrongly calls the page ambiguous.
    //    The exact id outranks every other captcha-id image.
    // 2. Any other image whose own id contains "captcha".
    // 3. Any captcha-hinted image (alt/class/src).
    // 4. The form's only image, when a captcha field exists.
    // Ambiguity is judged within the winning tier only: with
    // no exact-id image, two captcha-id candidates (or, with
    // no id match at all, two captcha-hinted images) is
    // ambiguous — which answer the login field accepts would
    // be a guess — and two exact-id images are ambiguous for
    // the same reason. An off-pin image URL is drift — the
    // captcha is never fetched from another host. An inline
    // data: image is decoded and validated here; an invalid
    // one is drift too, never a silent fallback to another
    // (modal) captcha whose answer the login field would not
    // accept.
    let images: Vec<&RawImage> = form.images.iter().chain(page_images.iter()).collect();
    let exact_id: Vec<&RawImage> = images
        .iter()
        .copied()
        .filter(|img| img.id.eq_ignore_ascii_case("imgCaptcha"))
        .collect();
    let by_id: Vec<&RawImage> = images
        .iter()
        .copied()
        .filter(|img| img.id.contains("captcha"))
        .collect();
    let by_hint: Vec<&RawImage> = images
        .iter()
        .copied()
        .filter(|img| img.hint.contains("captcha"))
        .collect();
    let winning_tier = if !exact_id.is_empty() {
        &exact_id
    } else if !by_id.is_empty() {
        &by_id
    } else {
        &by_hint
    };
    let captcha_image = if winning_tier.len() > 1 {
        return Err(ErpError::layout(
            "login",
            "several captcha images on the page; which one logs in is ambiguous",
        ));
    } else if let Some(image) = winning_tier.first() {
        Some(*image)
    } else if captcha_field.is_some() && form.images.len() == 1 {
        form.images.first()
    } else {
        None
    };
    let captcha_image = match captcha_image.and_then(|img| img.src.as_deref()) {
        Some(src) if is_data_uri(src) => Some(decode_inline_captcha(src)?),
        Some(src) => Some(CaptchaImageSource::Url(
            origin
                .resolve(page_url, src)
                .ok_or_else(|| ErpError::layout("login", "captcha image is off the ERP origin"))?,
        )),
        None => None,
    };
    if captcha_field.is_some() && captcha_image.is_none() {
        return Err(ErpError::layout(
            "login",
            "captcha field present but no captcha image found",
        ));
    }

    // RSA parameters from the page's `window.RSA_*` globals
    // (script bodies are not in the event scan, so this reads
    // the raw page). When present, the ciphertext carrier
    // hidden fields must each exist exactly once — the send
    // path substitutes their values in place and never falls
    // back to a plaintext password.
    let rsa = parse_rsa_login_params(html, &hidden_fields)?;

    Ok(LoginForm {
        action,
        identifier_field,
        password_field,
        captcha_field,
        captcha_uppercase,
        remember_field,
        submit_field,
        event_target,
        hidden_fields,
        empty_fields,
        captcha_image,
        rsa,
    })
}

fn named(input: &RawInput, what: &str) -> Result<String, ErpError> {
    input
        .name
        .clone()
        .filter(|name| !name.trim().is_empty())
        .ok_or_else(|| ErpError::layout("login", format!("{what} field has no name")))
}

/// The WebForms postback target of the form's sign-in anchor,
/// when there is exactly one such target and the form carries
/// the `__EVENTTARGET` hidden field `__doPostBack` sets.
/// Several distinct sign-in targets is ambiguous drift (which
/// one logs in would be a guess with credentials); the same
/// target repeated (desktop + mobile anchors) is one target.
/// No anchor, or no `__EVENTTARGET` field to set, is `None` —
/// the hidden field is never invented, because a page whose
/// script could not set it is not the page this models.
fn sign_in_postback_target(
    anchors: &[RawAnchor],
    hidden_fields: &[(String, String)],
) -> Result<Option<String>, ErpError> {
    let mut target: Option<String> = None;
    for anchor in anchors {
        let label = anchor
            .text
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_lowercase();
        let label = label.trim_matches(|c: char| !c.is_ascii_alphanumeric());
        if !matches!(label, "sign in" | "signin" | "log in" | "login") {
            continue;
        }
        let Some(found) = anchor.href.as_deref().and_then(parse_do_postback) else {
            continue;
        };
        match &target {
            None => target = Some(found),
            Some(existing) if *existing == found => {}
            Some(_) => {
                return Err(ErpError::layout(
                    "login",
                    "several sign-in postback targets on the form; ambiguous",
                ));
            }
        }
    }
    if target.is_some() {
        // The browser script sets the one `__EVENTTARGET`
        // element; zero means this page is not the shape
        // modelled (never invent the field), several means
        // which value the ERP reads is a guess.
        match hidden_fields
            .iter()
            .filter(|(name, _)| name == "__EVENTTARGET")
            .count()
        {
            0 => return Ok(None),
            1 => {}
            _ => {
                return Err(ErpError::layout(
                    "login",
                    "several __EVENTTARGET fields on the form; ambiguous",
                ));
            }
        }
    }
    Ok(target)
}

/// Parse `javascript:__doPostBack('<target>','')` (either quote
/// style, whitespace tolerated) into its target. Only an empty
/// event argument is modelled: a non-empty one would also set
/// `__EVENTARGUMENT`, which this login does not guess at, so
/// such an anchor is not a recognised sign-in action. The
/// target charset is the ASP.NET control-id alphabet
/// (letters, digits, `_`, `$`, `.`, `-`, `:`); anything else
/// is not a target this client will submit.
fn parse_do_postback(href: &str) -> Option<String> {
    let script = href.trim();
    let script = script
        .get(..11)
        .filter(|scheme| scheme.eq_ignore_ascii_case("javascript:"))
        .map(|_| script.get(11..).unwrap_or_default())?;
    let args = script
        .trim()
        .strip_prefix("__doPostBack")?
        .trim_start()
        .strip_prefix('(')?;
    let (target, rest) = parse_js_string(args.trim_start())?;
    let rest = rest.trim_start().strip_prefix(',')?.trim_start();
    let (argument, rest) = parse_js_string(rest)?;
    if !argument.is_empty() {
        return None;
    }
    // After the arguments only the closing paren (and an
    // optional trailing semicolon) may follow.
    let rest = rest.trim().strip_prefix(')')?.trim();
    if !rest.is_empty() && rest != ";" {
        return None;
    }
    if target.is_empty()
        || target.len() > 128
        || !target
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '$' | '.' | '-' | ':'))
    {
        return None;
    }
    Some(target)
}

/// One single- or double-quoted JS string literal with no
/// escapes (a postback target never needs one; an escaped
/// quote would make the value a guess). Returns the value and
/// the remainder after the closing quote.
fn parse_js_string(input: &str) -> Option<(String, &str)> {
    let quote = input.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
    let rest = input.get(quote.len_utf8()..)?;
    let end = rest.find(quote)?;
    let value = rest.get(..end)?;
    if value.contains('\\') {
        return None;
    }
    Some((value.to_string(), rest.get(end + quote.len_utf8()..)?))
}

fn is_data_uri(src: &str) -> bool {
    src.trim_start()
        .get(..5)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("data:"))
}

/// Decode and validate an inline captcha `data:` URI. Only
/// `data:image/{png,jpeg,gif,webp};base64,…` is accepted — no
/// SVG (script-bearing), no percent-encoded payload, no other
/// parameters — the encoded length is rejected before decoding
/// when it cannot fit [`MAX_CAPTCHA_IMAGE_BYTES`], and the
/// bytes must carry the declared format's magic signature, so
/// a mislabelled or truncated payload is drift rather than an
/// image the student is asked to read. The payload never
/// appears in errors.
fn decode_inline_captcha(src: &str) -> Result<CaptchaImageSource, ErpError> {
    let invalid = || ErpError::layout("login", "inline captcha image is not a valid image");
    let rest = src.trim().get(5..).ok_or_else(invalid)?;
    let (metadata, payload) = rest.split_once(',').ok_or_else(invalid)?;
    let mut parts = metadata.split(';');
    let content_type = match parts.next().map(str::trim) {
        Some(mime) if mime.eq_ignore_ascii_case("image/png") => "image/png",
        Some(mime) if mime.eq_ignore_ascii_case("image/jpeg") => "image/jpeg",
        Some(mime) if mime.eq_ignore_ascii_case("image/gif") => "image/gif",
        Some(mime) if mime.eq_ignore_ascii_case("image/webp") => "image/webp",
        _ => return Err(invalid()),
    };
    // Exactly one further parameter, and it must be `base64`.
    match (parts.next(), parts.next()) {
        (Some(flag), None) if flag.trim().eq_ignore_ascii_case("base64") => {}
        _ => return Err(invalid()),
    }
    let bytes = decode_base64_capped(payload, MAX_CAPTCHA_IMAGE_BYTES).ok_or_else(invalid)?;
    let magic_ok = match content_type {
        "image/png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "image/jpeg" => bytes.starts_with(&[0xFF, 0xD8, 0xFF]),
        "image/gif" => bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"),
        _ => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP".as_slice()),
    };
    if !magic_ok {
        return Err(invalid());
    }
    Ok(CaptchaImageSource::Inline {
        bytes,
        content_type,
    })
}

/// Strict base64 decode with a decoded-size cap. ASCII
/// whitespace in the payload is tolerated (encoders wrap
/// lines); padding may be present or omitted, but only at the
/// end and never more than two `=`. The encoded length is
/// rejected before decoding when it cannot fit the cap, so a
/// hostile page cannot make this allocate past it.
fn decode_base64_capped(payload: &str, cap: usize) -> Option<Vec<u8>> {
    let cleaned: Vec<u8> = payload
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    // 4 encoded chars decode to at most 3 bytes.
    if cleaned.len() > cap.div_ceil(3) * 4 {
        return None;
    }
    let padding = cleaned.iter().rev().take_while(|b| **b == b'=').count();
    if padding > 2 {
        return None;
    }
    let body = cleaned.get(..cleaned.len() - padding)?;
    if body.contains(&b'=') || body.len() % 4 == 1 {
        return None;
    }
    let value = |b: u8| -> Option<u32> {
        match b {
            b'A'..=b'Z' => Some(u32::from(b - b'A')),
            b'a'..=b'z' => Some(u32::from(b - b'a') + 26),
            b'0'..=b'9' => Some(u32::from(b - b'0') + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity(body.len() / 4 * 3 + 3);
    for chunk in body.chunks(4) {
        let mut acc: u32 = 0;
        for (idx, byte) in chunk.iter().enumerate() {
            acc |= value(*byte)? << (18 - 6 * idx);
        }
        // A full chunk yields 3 bytes; a final 2- or 3-char
        // chunk yields 1 or 2. Padding, when present, must
        // agree with the final chunk size.
        let take = match chunk.len() {
            4 => 3,
            3 => 2,
            2 => 1,
            _ => return None,
        };
        if chunk.len() < 4 && padding != 0 && padding != 4 - chunk.len() {
            return None;
        }
        let bytes = acc.to_be_bytes();
        out.extend_from_slice(bytes.get(1..=take).unwrap_or_default());
        if out.len() > cap {
            return None;
        }
    }
    if out.is_empty() {
        return None;
    }
    Some(out)
}

/// Parse the RSA globals exactly as captured (23 Dec 2026):
/// `window.RSA_MOD_B64='<344-char base64>';window.RSA_EXP_B64=
/// '<base64>';window.RSA_NONCE='<32-char uppercase hex>';`
/// concatenated with no spaces, each assigned exactly once.
/// A generic page with none of the three names and neither
/// ciphertext carrier (`hdnusername` / `hdnpassword`) has no
/// RSA login (`None`). Either carrier present without the
/// complete globals is drift: the carriers prove this login
/// is meant to carry RSA ciphertexts, so treating missing
/// globals as a plain form would silently downgrade the
/// password to plaintext. A page that mentions any of the
/// globals but does not carry exactly that shape is likewise
/// drift — submitting credentials into a half-understood
/// encryption scheme, or falling back to plaintext, is never
/// an option. Values are validated
/// (modulus decodes to 256 bytes, exponent to a small odd
/// integer > 1, nonce is 32 uppercase hex chars) and never
/// appear in errors or `Debug`.
fn parse_rsa_login_params(
    html: &str,
    hidden_fields: &[(String, String)],
) -> Result<Option<RsaLoginParams>, ErpError> {
    const MOD: &str = "window.RSA_MOD_B64='";
    const EXP: &str = "';window.RSA_EXP_B64='";
    const NONCE: &str = "';window.RSA_NONCE='";
    const USERNAME_CARRIER: &str = "hdnusername";
    const PASSWORD_CARRIER: &str = "hdnpassword";
    const CARRIERS: [&str; 2] = [USERNAME_CARRIER, PASSWORD_CARRIER];
    if !html.contains("RSA_MOD_B64") && !html.contains("RSA_EXP_B64") && !html.contains("RSA_NONCE")
    {
        // No globals at all. That is a generic plain form only
        // when the page also carries no RSA ciphertext field.
        // A carrier without its globals means the encryption
        // half of the login is missing (stripped script, ERP
        // change): drift, never `None`, because `None` is what
        // the send path reads as "post the password as typed".
        if hidden_fields
            .iter()
            .any(|(name, _)| CARRIERS.contains(&name.as_str()))
        {
            return Err(ErpError::layout(
                "login",
                "RSA ciphertext fields present but RSA login parameters are missing; \
                 refusing to submit plaintext credentials",
            ));
        }
        return Ok(None);
    }
    let invalid = || {
        ErpError::layout(
            "login",
            "RSA login parameters on the page are not in the recognised shape",
        )
    };
    // Each assignment exactly once.
    for needle in [MOD, "window.RSA_EXP_B64='", "window.RSA_NONCE='"] {
        if html.matches(needle).count() != 1 {
            return Err(invalid());
        }
    }
    let start = html.find(MOD).ok_or_else(invalid)? + MOD.len();
    let rest = html.get(start..).ok_or_else(invalid)?;
    let (modulus_b64, rest) = rest.split_once(EXP).ok_or_else(invalid)?;
    let (exponent_b64, rest) = rest.split_once(NONCE).ok_or_else(invalid)?;
    let (nonce, _) = rest.split_once("';").ok_or_else(invalid)?;

    if modulus_b64.len() != 344 || !modulus_b64.ends_with("==") {
        return Err(invalid());
    }
    let modulus = decode_base64_capped(modulus_b64, 256).ok_or_else(invalid)?;
    if modulus.len() != 256
        || modulus.first() == Some(&0)
        || modulus.last().is_none_or(|last| last % 2 == 0)
    {
        return Err(invalid());
    }
    if exponent_b64.len() != 4 && exponent_b64.len() != 8 {
        return Err(invalid());
    }
    let exponent = decode_base64_capped(exponent_b64, 4).ok_or_else(invalid)?;
    if exponent.is_empty()
        || exponent.first() == Some(&0)
        || exponent.last().is_none_or(|last| last % 2 == 0)
        || (exponent.len() == 1 && exponent.first().is_some_and(|byte| *byte < 3))
    {
        return Err(invalid());
    }
    if nonce.len() != 32
        || !nonce
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b))
    {
        return Err(invalid());
    }
    // The ciphertext carriers must each exist exactly once:
    // the send path substitutes their served values in place.
    for carrier in CARRIERS {
        if hidden_fields
            .iter()
            .filter(|(name, _)| name == carrier)
            .count()
            != 1
        {
            return Err(ErpError::layout(
                "login",
                "RSA login page does not carry exactly one ciphertext field per credential",
            ));
        }
    }
    Ok(Some(RsaLoginParams {
        modulus_b64: modulus_b64.to_string(),
        exponent_b64: exponent_b64.to_string(),
        nonce: nonce.to_string(),
        username_ciphertext_field: USERNAME_CARRIER.to_string(),
        password_ciphertext_field: PASSWORD_CARRIER.to_string(),
    }))
}

/// Parse a `GetLoginCaptcha` PageMethod response: exactly
/// `{"d":"<data URI>"}` (whitespace tolerated, standard JSON
/// string escapes decoded), and validate the data URI through
/// the same strict inline-captcha rules as page discovery.
/// Anything else — extra members, a non-string `d`, a URL
/// instead of a data URI, an SVG — is drift. The caller does
/// not keep the previous captcha image on such a failure:
/// the refresh was sent and may have rotated the server-side
/// captcha, so it clears the pending challenge and forces a
/// fresh fetch. The previous challenge is restored only when
/// the refresh provably never sent.
pub fn parse_captcha_refresh_response(body: &[u8]) -> Result<CaptchaImageSource, ErpError> {
    let invalid = || {
        ErpError::layout(
            "login",
            "captcha refresh response is not in the recognised shape",
        )
    };
    let text = std::str::from_utf8(body).map_err(|_| invalid())?;
    let rest = text.trim().strip_prefix('{').ok_or_else(invalid)?;
    let (key, rest) = parse_json_string(rest.trim_start()).ok_or_else(invalid)?;
    if key != "d" {
        return Err(invalid());
    }
    let rest = rest.trim_start().strip_prefix(':').ok_or_else(invalid)?;
    let (data_uri, rest) = parse_json_string(rest.trim_start()).ok_or_else(invalid)?;
    if rest.trim() != "}" {
        return Err(invalid());
    }
    if !is_data_uri(&data_uri) {
        return Err(invalid());
    }
    decode_inline_captcha(&data_uri)
}

/// One JSON string literal at the start of `input`, with
/// standard escapes decoded. Returns the value and the
/// remainder. Control characters must be escaped, as JSON
/// requires; `\u` escapes decode BMP code points and
/// surrogate pairs.
fn parse_json_string(input: &str) -> Option<(String, &str)> {
    let mut chars = input.char_indices();
    if chars.next()?.1 != '"' {
        return None;
    }
    let mut out = String::new();
    let mut pending_high_surrogate: Option<u32> = None;
    while let Some((idx, c)) = chars.next() {
        if let Some(high) = pending_high_surrogate.take() {
            // Only a `\uDC00`–`\uDFFF` escape may follow.
            if c != '\\' {
                return None;
            }
            let (next_idx, next) = chars.next()?;
            if next != 'u' {
                return None;
            }
            let hex_start = next_idx + 1;
            let hex = input.get(hex_start..hex_start + 4)?;
            let low = u32::from_str_radix(hex, 16).ok()?;
            if !(0xDC00..0xE000).contains(&low) {
                return None;
            }
            let code = 0x1_0000 + ((high - 0xD800) << 10) + (low - 0xDC00);
            out.push(char::from_u32(code)?);
            // Skip the four hex digits.
            for _ in 0..4 {
                chars.next()?;
            }
            continue;
        }
        match c {
            '"' => return Some((out, input.get(idx + 1..)?)),
            '\\' => {
                let (_, escaped) = chars.next()?;
                match escaped {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'b' => out.push('\u{0008}'),
                    'f' => out.push('\u{000C}'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'u' => {
                        let hex_start = idx + 2;
                        let hex = input.get(hex_start..hex_start + 4)?;
                        let code = u32::from_str_radix(hex, 16).ok()?;
                        for _ in 0..4 {
                            chars.next()?;
                        }
                        if (0xD800..0xDC00).contains(&code) {
                            pending_high_surrogate = Some(code);
                        } else {
                            out.push(char::from_u32(code)?);
                        }
                    }
                    _ => return None,
                }
            }
            c if (c as u32) < 0x20 => return None,
            c => out.push(c),
        }
    }
    None
}

/// Which rejection wording matched, for diagnostics only. The
/// typed [`ErpError`] stays the behaviour; this is the category
/// a log line can carry. `None` means no rejection wording
/// matched — an unrecognised rejection, a bare 401/403/5xx, or
/// drift — never that the attempt succeeded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginRejectionCategory {
    Lockout,
    Expired,
    Captcha,
    Invalid,
    None,
}

impl LoginRejectionCategory {
    /// Stable slug for logs/diagnostics.
    pub fn slug(self) -> &'static str {
        match self {
            Self::Lockout => "lockout",
            Self::Expired => "expired",
            Self::Captcha => "captcha",
            Self::Invalid => "invalid",
            Self::None => "none",
        }
    }
}

/// Sanitised diagnostic for a rejected/drift login outcome:
/// the rejection category plus how many login-marker elements
/// and how many distinct discovered menu-item labels the final
/// page carried. The wording classifier matches substrings
/// over the whole page, so these counts are the evidence that
/// separates a bounce-back login page (markers present, menu
/// absent) from rejection wording that merely appears on a
/// page carrying a menu. Counts and a fixed category only —
/// the slug carries no ERP text, URL, field name or credential
/// material, so it is safe to log verbatim. This crate has no
/// log sink of its own; the client keeps the last diagnostic
/// for the host to log (see
/// `ErpClient::last_login_rejection_diagnostic`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoginRejectionDiagnostic {
    pub category: LoginRejectionCategory,
    /// Login-marker elements on the final page
    /// ([`login_marker_count`]).
    pub login_marker_count: usize,
    /// Distinct known menu-item labels discovered on the final
    /// page ([`MenuMap::menu_item_label_count`]; navigable
    /// anchors only, so a postback-only menu counts 0 here
    /// even though it can still read as signed-in).
    pub menu_label_count: usize,
}

impl LoginRejectionDiagnostic {
    /// Stable one-line slug for logs, e.g.
    /// `login_reject=invalid markers=3 menu=0`.
    pub fn slug(&self) -> String {
        format!(
            "login_reject={} markers={} menu={}",
            self.category.slug(),
            self.login_marker_count,
            self.menu_label_count
        )
    }

    fn of_page(
        category: LoginRejectionCategory,
        html: &str,
        page_url: &str,
        origin: &Origin,
    ) -> Self {
        Self {
            category,
            login_marker_count: login_marker_count(html),
            menu_label_count: MenuMap::discover(html, page_url, origin).menu_item_label_count(),
        }
    }
}

impl fmt::Display for LoginRejectionDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.slug())
    }
}

/// What a login POST's final page means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoginOutcome {
    /// Signed-in menu present; the map is this session's.
    Success(MenuMap),
    /// Rejected; the error classifies through `erp_proto::auth`
    /// and the diagnostic is the sanitised slug for logs.
    Rejected {
        error: ErpError,
        diagnostic: LoginRejectionDiagnostic,
    },
    /// Neither menu nor login form: ERP changed/maintenance.
    /// The diagnostic's counts say what the page did carry.
    Drift {
        diagnostic: LoginRejectionDiagnostic,
    },
}

/// Classify the final page after a login POST (redirects already
/// followed by the client, same-host only).
pub fn classify_login_response(
    status: u16,
    html: &str,
    page_url: &str,
    origin: &Origin,
) -> LoginOutcome {
    let diagnostic = |category| LoginRejectionDiagnostic::of_page(category, html, page_url, origin);
    if (500..600).contains(&status) {
        return LoginOutcome::Rejected {
            error: ErpError::ErpServerError(format!(
                "ERP answered HTTP {status} to the login attempt"
            )),
            diagnostic: diagnostic(LoginRejectionCategory::None),
        };
    }
    if status == 429 {
        // Rate-limited: the HTTP form of the "too many attempts"
        // lockout wording below, so it takes the same existing
        // kind — budget-counted with a cooldown, never Drift
        // (which the gate lets retry immediately). No
        // `Retry-After` reaches this classifier, so the duration
        // is unknown and the gate's bounded unknown-lockout cap
        // applies instead of an indefinite block.
        return LoginOutcome::Rejected {
            error: ErpError::LockedOut {
                retry_after_secs: None,
            },
            diagnostic: diagnostic(LoginRejectionCategory::Lockout),
        };
    }
    if status == 401 || status == 403 {
        // An auth rejection with no wording: budget-counted via
        // AuthenticationFailed, never a free replay.
        return LoginOutcome::Rejected {
            error: ErpError::AuthenticationFailed("login rejected by the ERP".to_string()),
            diagnostic: diagnostic(LoginRejectionCategory::None),
        };
    }
    if !(200..300).contains(&status) {
        // A redirect/4xx final page is not a signed-in page even
        // if its body carries menu labels.
        return LoginOutcome::Drift {
            diagnostic: diagnostic(LoginRejectionCategory::None),
        };
    }
    // The veto is the actual login form (captured markers),
    // not any password input: a change-password modal on the
    // signed-in dashboard must not veto success, while a
    // bounced-back login page still does even if it carries
    // stray menu labels.
    if !page_has_login_form(html) {
        return if MenuMap::page_looks_signed_in(html, page_url, origin) {
            LoginOutcome::Success(MenuMap::discover(html, page_url, origin))
        } else {
            LoginOutcome::Drift {
                diagnostic: diagnostic(LoginRejectionCategory::None),
            }
        };
    }
    let text = visible_text(&scan(html)).to_ascii_lowercase();
    let (error, category) = classify_rejection_text(&text);
    LoginOutcome::Rejected {
        error,
        diagnostic: diagnostic(category),
    }
}

/// Wording → (error, diagnostic category). Order matters:
/// lockout and password-expired outrank the generic phrases
/// they may be printed alongside. The category is the same
/// decision, named for the log slug; it never feeds back into
/// behaviour.
fn classify_rejection_text(text: &str) -> (ErpError, LoginRejectionCategory) {
    let has = |needles: &[&str]| needles.iter().any(|needle| text.contains(needle));
    if has(&[
        "account is locked",
        "account locked",
        "locked out",
        "too many attempts",
        "too many failed",
        "maximum attempts",
    ]) {
        return (
            ErpError::LockedOut {
                retry_after_secs: parse_retry_after_secs(text),
            },
            LoginRejectionCategory::Lockout,
        );
    }
    if has(&[
        "password has expired",
        "password expired",
        "password is expired",
        "change your password",
        "must change your password",
    ]) {
        return (ErpError::PasswordExpired, LoginRejectionCategory::Expired);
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
        return (ErpError::CaptchaWrong, LoginRejectionCategory::Captcha);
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
        return (
            ErpError::InvalidCredentials,
            LoginRejectionCategory::Invalid,
        );
    }
    // Unknown rejection wording: budget-counted, wording not echoed.
    (
        ErpError::AuthenticationFailed("login rejected by the ERP".to_string()),
        LoginRejectionCategory::None,
    )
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
            form.captcha_image,
            Some(CaptchaImageSource::Url(
                "https://mitaoe.mastersofterp.in/captcha/refresh".to_string()
            ))
        );
        assert_eq!(form.event_target, None);
        assert!(form.empty_fields.is_empty());
        assert_eq!(form.rsa, None);
        assert!(!form.captcha_uppercase);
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
                "<p>{msg}</p><form method='post'><input name='txt_username'>\
                 <input type='password' name='txt_password'>\
                 <input name='txtcaptcha'>\
                 <a href=\"javascript:__doPostBack('btnLogin','')\">Sign In</a></form>"
            )
        };
        let cases: [(&str, ErpError, LoginRejectionCategory); 6] = [
            (
                "Invalid username or password",
                ErpError::InvalidCredentials,
                LoginRejectionCategory::Invalid,
            ),
            (
                "Captcha entered is incorrect",
                ErpError::CaptchaWrong,
                LoginRejectionCategory::Captcha,
            ),
            (
                "Your account is locked. Try again after 15 minutes.",
                ErpError::LockedOut {
                    retry_after_secs: Some(900),
                },
                LoginRejectionCategory::Lockout,
            ),
            (
                "Account locked due to too many attempts",
                ErpError::LockedOut {
                    retry_after_secs: None,
                },
                LoginRejectionCategory::Lockout,
            ),
            (
                "Your password has expired",
                ErpError::PasswordExpired,
                LoginRejectionCategory::Expired,
            ),
            (
                "Something unexpected happened",
                ErpError::AuthenticationFailed("login rejected by the ERP".to_string()),
                LoginRejectionCategory::None,
            ),
        ];
        for (msg, expected, category) in cases {
            // The diagnostic rides along: this page carries the
            // three login markers and no menu labels.
            assert_eq!(
                classify_login_response(200, &page(msg), PAGE, &origin),
                LoginOutcome::Rejected {
                    error: expected,
                    diagnostic: LoginRejectionDiagnostic {
                        category,
                        login_marker_count: 3,
                        menu_label_count: 0,
                    },
                },
                "{msg}"
            );
        }
        assert_eq!(
            classify_login_response(200, "<p>maintenance</p>", PAGE, &origin),
            LoginOutcome::Drift {
                diagnostic: LoginRejectionDiagnostic {
                    category: LoginRejectionCategory::None,
                    login_marker_count: 0,
                    menu_label_count: 0,
                },
            }
        );
        assert!(matches!(
            classify_login_response(503, "", PAGE, &origin),
            LoginOutcome::Rejected {
                error: ErpError::ErpServerError(_),
                diagnostic: LoginRejectionDiagnostic {
                    category: LoginRejectionCategory::None,
                    login_marker_count: 0,
                    menu_label_count: 0,
                },
            }
        ));
        // A 429 is rate-limiting, not drift: lockout-class, so
        // the gate counts it against the budget and cools down
        // (bounded by the unknown-lockout cap) instead of
        // allowing an immediate replay.
        assert_eq!(
            classify_login_response(429, "<p>Too Many Requests</p>", PAGE, &origin),
            LoginOutcome::Rejected {
                error: ErpError::LockedOut {
                    retry_after_secs: None,
                },
                diagnostic: LoginRejectionDiagnostic {
                    category: LoginRejectionCategory::Lockout,
                    login_marker_count: 0,
                    menu_label_count: 0,
                },
            }
        );
        // A bare 401/403 is a rejection with no wording matched.
        assert!(matches!(
            classify_login_response(403, &page("blocked"), PAGE, &origin),
            LoginOutcome::Rejected {
                error: ErpError::AuthenticationFailed(_),
                diagnostic: LoginRejectionDiagnostic {
                    category: LoginRejectionCategory::None,
                    login_marker_count: 3,
                    menu_label_count: 0,
                },
            }
        ));
    }

    #[test]
    fn rejection_diagnostic_slug_is_sanitised_and_counted() {
        // Every category has a stable slug word.
        for (category, word) in [
            (LoginRejectionCategory::Lockout, "lockout"),
            (LoginRejectionCategory::Expired, "expired"),
            (LoginRejectionCategory::Captcha, "captcha"),
            (LoginRejectionCategory::Invalid, "invalid"),
            (LoginRejectionCategory::None, "none"),
        ] {
            let diagnostic = LoginRejectionDiagnostic {
                category,
                login_marker_count: 3,
                menu_label_count: 1,
            };
            assert_eq!(
                diagnostic.slug(),
                format!("login_reject={word} markers=3 menu=1")
            );
            assert_eq!(diagnostic.to_string(), diagnostic.slug());
        }
        // Marker counting is per element: name+id on one input
        // is one marker, and a btnLogin anchor matching by id
        // and postback target is one marker.
        let page = r#"<p>Invalid username or password for MOCK0000001</p>
            <form method="post">
            <input type="password" name="txt_password" id="txt_password">
            <input name="txtcaptcha" id="txtcaptcha">
            <a id="btnLogin" href="javascript:__doPostBack('btnLogin','')">Sign In</a>
            </form>"#;
        assert_eq!(login_marker_count(page), 3);
        let LoginOutcome::Rejected { diagnostic, .. } =
            classify_login_response(200, page, PAGE, &Origin::erp())
        else {
            panic!("rejected");
        };
        assert_eq!(diagnostic.slug(), "login_reject=invalid markers=3 menu=0");
        // Nothing from the page rides along: no ERP wording, no
        // identifier-shaped text, no field names.
        for leaked in ["Invalid", "MOCK0000001", "txt_password", "btnLogin"] {
            assert!(!diagnostic.slug().contains(leaked), "{leaked}");
        }
    }

    #[test]
    fn change_password_modal_never_vetoes_dashboard_success() {
        let origin = Origin::erp();
        // Signed-in dashboard (two known menu labels) carrying
        // a change-password modal: three password inputs and
        // its own button, none of them a login marker.
        let dashboard = r#"<html><body>
            <a href="/enc/my-time-table">My Time Table</a>
            <a href="/enc/admit-card">ADMIT CARD</a>
            <div id="changePasswordModal">
              <input type="password" name="txtOldPassword" id="txtOldPassword">
              <input type="password" name="txtNewPassword" id="txtNewPassword">
              <input type="password" name="txtConfirmPassword" id="txtConfirmPassword">
              <input type="submit" name="btnChangePassword" value="Change">
              <input type="text" name="txt_captcha" id="txt_captcha">
            </div>
            </body></html>"#;
        assert!(!page_has_login_form(dashboard));
        assert!(matches!(
            classify_login_response(200, dashboard, PAGE, &origin),
            LoginOutcome::Success(_)
        ));
        // Each captured marker alone is the login form, by
        // name, by id, naming-container-prefixed, or as the
        // sign-in postback target.
        for marker_page in [
            r#"<input type="password" name="txt_password">"#,
            r#"<input type="password" id="txt_password">"#,
            r#"<input type="password" name="ctl00$Main$txt_password">"#,
            r#"<input type="password" id="ctl00_Main_txt_password">"#,
            r#"<input type="submit" name="btnLogin" value="Login">"#,
            r#"<a id="btnLogin" href='#'>Sign In</a>"#,
            r#"<a href="javascript:__doPostBack('btnLogin','')">Sign In</a>"#,
            r#"<input type="text" name="txtcaptcha">"#,
            r#"<input type="text" id="txtcaptcha">"#,
        ] {
            assert!(page_has_login_form(marker_page), "{marker_page}");
        }
        // Near-misses are not markers: a generic password
        // field, the modal captcha, a change-password button.
        for non_marker in [
            r#"<input type="password" name="p">"#,
            r#"<input type="password" name="txtPassword">"#,
            r#"<input type="password" name="xtxt_password">"#,
            r#"<input type="text" name="txt_captcha">"#,
            r#"<input type="submit" name="btnChangePassword" value="Change">"#,
            r#"<a href="javascript:__doPostBack('btnForgot','')">Forgot</a>"#,
        ] {
            assert!(!page_has_login_form(non_marker), "{non_marker}");
        }
        // A bounced-back login page still vetoes success even
        // with stray menu labels, and its wording classifies.
        let bounced = r#"<p>Invalid username or password</p>
            <a href="/enc/my-time-table">My Time Table</a>
            <a href="/enc/admit-card">ADMIT CARD</a>
            <form method="post"><input name="txt_username">
            <input type="password" name="txt_password">
            <input name="txtcaptcha"></form>"#;
        // The diagnostic shows both signals at once: login
        // markers vetoing, menu labels present — exactly the
        // whole-page-substring ambiguity the slug exists for.
        assert_eq!(
            classify_login_response(200, bounced, PAGE, &origin),
            LoginOutcome::Rejected {
                error: ErpError::InvalidCredentials,
                diagnostic: LoginRejectionDiagnostic {
                    category: LoginRejectionCategory::Invalid,
                    login_marker_count: 2,
                    menu_label_count: 2,
                },
            }
        );
    }

    #[test]
    fn modal_text_fields_modelled_empty_never_login_fields() {
        // Modal first in the DOM: its fields match the
        // identifier/captcha hints, yet the real login fields
        // win and the modal trio is modelled to post empty,
        // in served order. A disabled modal field and an
        // unrelated extra text field are not modelled.
        let html = format!(
            r#"<form method="post" action="/login">
              <div id="forgotModal">
                <input type="text" name="txtName" id="txtName">
                <input type="text" name="txt_emailid" id="txt_emailid">
                <img id="imgForgotCaptcha" src="CaptchaImage.axd?guid=invented" alt="Captcha">
                <input type="text" name="txt_captcha" id="txt_captcha">
                <input type="submit" name="btn_Reset" value="Reset">
              </div>
              <input type="text" name="txt_username" id="txt_username">
              <input type="password" name="txt_password" id="txt_password">
              <img id="imgCaptcha" alt="captcha image" src="data:image/png;base64,{TINY_PNG_B64}">
              <input type="text" name="txtcaptcha" id="txtcaptcha">
              <input type="text" name="txtSearch">
            </form>"#
        );
        let form = discover_login_form(&html, PAGE, &Origin::erp()).expect("form");
        assert_eq!(form.identifier_field, "txt_username");
        assert_eq!(form.captcha_field.as_deref(), Some("txtcaptcha"));
        assert_eq!(
            form.empty_fields,
            vec![
                "txtName".to_string(),
                "txt_emailid".to_string(),
                "txt_captcha".to_string()
            ]
        );
        // No modal on the form: nothing modelled.
        let plain = r#"<form method="post" action="/login">
            <input name="u"><input type="password" name="p"></form>"#;
        let form = discover_login_form(plain, PAGE, &Origin::erp()).expect("form");
        assert!(form.empty_fields.is_empty());
        // Disabled modal fields are never submitted, so they
        // are not modelled either.
        let disabled = r#"<form method="post" action="/login">
            <input name="txt_username">
            <input type="password" name="txt_password">
            <input type="text" name="txtName" disabled>
            <input type="text" name="txt_emailid">
            </form>"#;
        let form = discover_login_form(disabled, PAGE, &Origin::erp()).expect("form");
        assert_eq!(form.empty_fields, vec!["txt_emailid".to_string()]);
        // A modal empty field colliding with a hidden field
        // name would post a second empty value under it: drift.
        let colliding = r#"<form method="post" action="/login">
            <input type="hidden" name="txtName" value="tok">
            <input name="txt_username">
            <input type="password" name="txt_password">
            <input type="text" name="txtName">
            </form>"#;
        assert!(discover_login_form(colliding, PAGE, &Origin::erp()).is_err());
    }

    /// 1×1 transparent PNG, base64 (67 bytes decoded).
    const TINY_PNG_B64: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAACklEQVR4nGNgAAAAAgAB4iG8MwAAAABJRU5ErkJggg==";
    /// Invented 256-byte modulus, standard base64 (344 chars).
    const INVENTED_MOD_B64: &str = "wwswVXqfxOkOM1h9osfsETZbgKXK7xQ5XoOozfIXPGGGq9D1Gj9kia7T+B1CZ4yx1vsgRWqPtNn+I0htkrfcASZLcJW63wQpTnOYveIHLFF2m8DlCi9UeZ7D6A0yV3yhxusQNVp/pMnuEzhdgqfM8RY7YIWqz/QZPmOIrdL3HEFmi7DV+h9EaY6z2P0iR2yRttsAJUpvlLneAyhNcpe84QYrUHWav+QJLlN4ncLnDDFWe6DF6g80WX6jyO0SN1yBpsvwFTpfhKnO8xg9Yoes0fYbQGWKr9T5HkNojbLX/CFGa5C12v8kSW6TuN0CJ0xxlrvgBSpPdJm+4wgtUnecjw==";
    const INVENTED_NONCE: &str = "0123456789ABCDEF0123456789ABCDEF";

    /// Sanitized real-structure page (captured 23 Dec 2026):
    /// WebForms Form1, inline data-URI captcha, Sign In
    /// postback anchor, forgot modal with its own captcha
    /// image and Reset/Cancel submits, RSA globals. Every
    /// value is invented.
    fn real_structure_page() -> String {
        format!(
            r#"<!DOCTYPE html><html><body>
            <form id="Form1" method="post" action="/enc-invented-123/default.aspx">
              <input type="hidden" name="__EVENTTARGET" value="">
              <input type="hidden" name="__EVENTARGUMENT" value="">
              <input type="hidden" name="__VIEWSTATE" value="invented-viewstate">
              <input type="hidden" name="hdnusername" value="">
              <input type="hidden" name="hdnpassword" value="">
              <input type="hidden" name="hdnSystemCaptcha" value="1">
              <input type="text" name="txt_username" id="txt_username">
              <input type="password" name="txt_password" id="txt_password">
              <img id="imgCaptcha" alt="captcha image" src="data:image/png;base64,{TINY_PNG_B64}">
              <input type="text" name="txtcaptcha" id="txtcaptcha" maxlength="4"
                     onkeyup="this.value=this.value.toUpperCase()">
              <label><input type="checkbox" name="chkRemember"> Remember Me</label>
              <a id="btnLogin" href="javascript:__doPostBack('btnLogin','')"
                 onclick="encryptData();">Sign In</a>
              <div id="forgotModal">
                <img id="imgForgotCaptcha" src="CaptchaImage.axd?guid=invented" alt="Captcha">
                <input type="submit" name="btn_Reset" value="Reset">
                <input type="submit" name="btnCancel" value="Cancel">
              </div>
              <script>window.RSA_MOD_B64='{INVENTED_MOD_B64}';window.RSA_EXP_B64='AQAB';window.RSA_NONCE='{INVENTED_NONCE}';</script>
            </form>
            </body></html>"#
        )
    }

    #[test]
    fn real_structure_inline_captcha_postback_and_rsa() {
        let page = "https://mitaoe.mastersofterp.in/enc-invented-123/default.aspx";
        let form = discover_login_form(&real_structure_page(), page, &Origin::erp())
            .expect("real-structure form discovers");
        assert_eq!(form.action, page);
        assert_eq!(form.identifier_field, "txt_username");
        assert_eq!(form.password_field, "txt_password");
        assert_eq!(form.captcha_field.as_deref(), Some("txtcaptcha"));
        assert!(form.captcha_uppercase, "onkeyup uppercase handler captured");
        assert_eq!(form.remember_field.as_deref(), Some("chkRemember"));
        // Sign In is the postback anchor; the modal's
        // Reset/Cancel submits are never the login action.
        assert_eq!(form.submit_field, None);
        assert_eq!(form.event_target.as_deref(), Some("btnLogin"));
        // Inline captcha decoded, not the modal's axd image.
        match &form.captcha_image {
            Some(CaptchaImageSource::Inline {
                bytes,
                content_type,
            }) => {
                assert_eq!(*content_type, "image/png");
                assert_eq!(bytes.len(), 67);
                assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
            }
            other => panic!("expected inline captcha, got {other:?}"),
        }
        // Hidden fields verbatim, hdnSystemCaptcha included.
        assert!(
            form.hidden_fields
                .contains(&("hdnSystemCaptcha".to_string(), "1".to_string()))
        );
        assert!(
            form.hidden_fields
                .contains(&("__EVENTTARGET".to_string(), String::new()))
        );
        // RSA globals extracted exactly.
        let rsa = form.rsa.as_ref().expect("rsa params");
        assert_eq!(rsa.modulus_b64, INVENTED_MOD_B64);
        assert_eq!(rsa.exponent_b64, "AQAB");
        assert_eq!(rsa.nonce, INVENTED_NONCE);
        assert_eq!(rsa.username_ciphertext_field, "hdnusername");
        assert_eq!(rsa.password_ciphertext_field, "hdnpassword");
        // Nothing secret in Debug: no key, nonce, tokens, image.
        let shown = format!("{form:?}");
        for secret in [
            INVENTED_MOD_B64,
            INVENTED_NONCE,
            "invented-viewstate",
            TINY_PNG_B64,
            "enc-invented-123",
        ] {
            assert!(!shown.contains(secret), "{secret} leaked in {shown}");
        }
    }

    #[test]
    fn modal_captcha_never_wins_and_invalid_inline_never_falls_back() {
        // Modal image first in the DOM, carrying its own
        // captcha id (`imgForgotCaptcha`, as in the captured
        // fixture): the exact-id login captcha still wins and
        // the pair is not ambiguous.
        let html = format!(
            r#"<form method="post" action="/login">
              <img id="imgForgotCaptcha" src="CaptchaImage.axd?guid=invented" alt="Captcha">
              <input name="txt_username"><input type="password" name="txt_password">
              <img id="imgCaptcha" alt="captcha image" src="data:image/png;base64,{TINY_PNG_B64}">
              <input name="txtcaptcha">
            </form>"#
        );
        let form = discover_login_form(&html, PAGE, &Origin::erp()).expect("form");
        assert!(matches!(
            form.captcha_image,
            Some(CaptchaImageSource::Inline { .. })
        ));
        // An invalid inline captcha is drift, not a silent
        // switch to the modal's captcha.
        let broken = html.replace("image/png", "image/svg+xml");
        assert!(discover_login_form(&broken, PAGE, &Origin::erp()).is_err());
    }

    #[test]
    fn inline_captcha_validation_is_strict() {
        let page_with_src = |src: &str| {
            format!(
                r#"<form method="post" action="/login">
                  <input name="u"><input type="password" name="p">
                  <img id="imgCaptcha" alt="captcha image" src="{src}">
                  <input name="txtcaptcha">
                </form>"#
            )
        };
        // Accepted raster types with matching magic.
        for (src, content_type) in [
            (
                "data:image/jpeg;base64,/9j/4EpGSUYAAAAAAAAAAAAAAP/Z".to_string(),
                "image/jpeg",
            ),
            (
                "data:image/gif;base64,R0lGODlhAAAAAAAAAAAAAAAAAAAAAAAAAAA=".to_string(),
                "image/gif",
            ),
            (
                "data:image/webp;base64,UklGRhAAAABXRUJQAAAAAAAAAAA=".to_string(),
                "image/webp",
            ),
        ] {
            let form = discover_login_form(&page_with_src(&src), PAGE, &Origin::erp())
                .expect("valid inline captcha");
            assert!(matches!(
                &form.captcha_image,
                Some(CaptchaImageSource::Inline { content_type: found, .. })
                    if *found == content_type
            ));
        }
        // Refused: SVG, percent-encoded, extra parameter,
        // bad base64, mime/magic mismatch, off-pin URL.
        for src in [
            "data:image/svg+xml;base64,PHN2Zz48L3N2Zz4=".to_string(),
            format!("data:image/png,{TINY_PNG_B64}"),
            format!("data:image/png;charset=utf-8;base64,{TINY_PNG_B64}"),
            "data:image/png;base64,not!base64!".to_string(),
            "data:image/png;base64,/9j/4EpGSUYAAAAAAAAAAAAAAP/Z".to_string(),
            "https://evil.example/captcha.png".to_string(),
        ] {
            assert!(
                discover_login_form(&page_with_src(&src), PAGE, &Origin::erp()).is_err(),
                "{src} must be refused"
            );
        }
        // Oversized payload refused before decoding past the cap.
        let oversized = format!(
            "data:image/png;base64,{}",
            "A".repeat(MAX_CAPTCHA_IMAGE_BYTES / 3 * 4 + 8)
        );
        assert!(discover_login_form(&page_with_src(&oversized), PAGE, &Origin::erp()).is_err());
    }

    #[test]
    fn exactly_one_captcha_candidate() {
        // Fixture shape: exact login id plus the forgot
        // modal's captcha id. The exact id wins; the modal
        // image does not make the page ambiguous. The exact
        // match is case-insensitive.
        for login_id in ["imgCaptcha", "IMGCAPTCHA", "ImgCaptcha"] {
            let fixture_shape = format!(
                r#"<form method="post" action="/login">
                  <input name="u"><input type="password" name="p">
                  <img id="{login_id}" src="data:image/png;base64,{TINY_PNG_B64}" alt="Captcha">
                  <input name="txtcaptcha">
                  <div id="forgotPasswordModal">
                    <img id="imgForgotCaptcha" src="CaptchaImage.axd?guid=invented" alt="Captcha">
                    <input name="txt_captcha">
                  </div>
                </form>"#
            );
            let form = discover_login_form(&fixture_shape, PAGE, &Origin::erp())
                .expect("exact imgCaptcha wins over imgForgotCaptcha");
            assert!(
                matches!(form.captcha_image, Some(CaptchaImageSource::Inline { .. })),
                "{login_id}: inline login captcha selected, not the modal axd image"
            );
        }
        // Exact id also outranks any other captcha-id image.
        let exact_plus_other = format!(
            r#"<form method="post" action="/login">
              <input name="u"><input type="password" name="p">
              <img id="imgCaptcha2" src="CaptchaImage.axd?a=2">
              <img id="imgCaptcha" src="data:image/png;base64,{TINY_PNG_B64}">
              <input name="txtcaptcha">
            </form>"#
        );
        let form = discover_login_form(&exact_plus_other, PAGE, &Origin::erp())
            .expect("exact imgCaptcha wins over imgCaptcha2");
        assert!(matches!(
            form.captcha_image,
            Some(CaptchaImageSource::Inline { .. })
        ));
        // No exact id and two captcha-id candidates:
        // ambiguous, still drift.
        let two_ids_no_exact = format!(
            r#"<form method="post" action="/login">
              <input name="u"><input type="password" name="p">
              <img id="imgForgotCaptcha" src="CaptchaImage.axd?a=1">
              <img id="imgCaptcha2" src="data:image/png;base64,{TINY_PNG_B64}">
              <input name="txtcaptcha">
            </form>"#
        );
        assert!(discover_login_form(&two_ids_no_exact, PAGE, &Origin::erp()).is_err());
        // Two exact-id images: ambiguous within the winning
        // tier, still drift.
        let two_exact = format!(
            r#"<form method="post" action="/login">
              <input name="u"><input type="password" name="p">
              <img id="imgCaptcha" src="data:image/png;base64,{TINY_PNG_B64}">
              <img id="IMGCAPTCHA" src="CaptchaImage.axd?a=2">
              <input name="txtcaptcha">
            </form>"#
        );
        assert!(discover_login_form(&two_exact, PAGE, &Origin::erp()).is_err());
        // No id match and two captcha-hinted images:
        // ambiguous, still drift.
        let two_hinted = r#"<form method="post" action="/login">
              <input name="u"><input type="password" name="p">
              <img src="CaptchaImage.axd?a=1">
              <img src="CaptchaImage.axd?a=2">
              <input name="txtcaptcha">
            </form>"#;
        assert!(discover_login_form(two_hinted, PAGE, &Origin::erp()).is_err());
    }

    #[test]
    fn submit_selection_never_sends_modal_buttons() {
        let page_with = |inner: &str| {
            format!(
                r#"<form method="post" action="/login">
                  <input name="u"><input type="password" name="p">{inner}
                </form>"#
            )
        };
        // Only Reset/Cancel submits, no anchor: no submit pair.
        let form = discover_login_form(
            &page_with(
                r#"<input type="submit" name="btn_Reset" value="Reset">
                   <input type="submit" name="btnCancel" value="Cancel">"#,
            ),
            PAGE,
            &Origin::erp(),
        )
        .expect("form");
        assert_eq!(form.submit_field, None);
        assert_eq!(form.event_target, None);
        // A login-hinted submit outranks the anchor.
        let form = discover_login_form(
            &page_with(
                r#"<input type="hidden" name="__EVENTTARGET" value="">
                   <input type="submit" name="btnLogin" value="Login">
                   <a href="javascript:__doPostBack('btnOther','')">Sign In</a>"#,
            ),
            PAGE,
            &Origin::erp(),
        )
        .expect("form");
        assert_eq!(
            form.submit_field,
            Some(("btnLogin".to_string(), "Login".to_string()))
        );
        assert_eq!(form.event_target, None);
        // An unhinted submit loses to the sign-in anchor.
        let form = discover_login_form(
            &page_with(
                r#"<input type="hidden" name="__EVENTTARGET" value="">
                   <input type="submit" name="btnSearch" value="Search">
                   <a href="javascript:__doPostBack('btnLogin','')">Sign In</a>"#,
            ),
            PAGE,
            &Origin::erp(),
        )
        .expect("form");
        assert_eq!(form.submit_field, None);
        assert_eq!(form.event_target.as_deref(), Some("btnLogin"));
        // A forgot-password postback anchor is not sign-in.
        let form = discover_login_form(
            &page_with(
                r#"<input type="hidden" name="__EVENTTARGET" value="">
                   <a href="javascript:__doPostBack('btnForgot','')">Forgot Password</a>
                   <input type="submit" name="btnGo" value="Go">"#,
            ),
            PAGE,
            &Origin::erp(),
        )
        .expect("form");
        assert_eq!(form.event_target, None);
        assert_eq!(
            form.submit_field,
            Some(("btnGo".to_string(), "Go".to_string()))
        );
        // No __EVENTTARGET field: never invented; the plain
        // submit fallback applies.
        let form = discover_login_form(
            &page_with(
                r#"<a href="javascript:__doPostBack('btnLogin','')">Sign In</a>
                   <input type="submit" name="btnGo" value="Go">"#,
            ),
            PAGE,
            &Origin::erp(),
        )
        .expect("form");
        assert_eq!(form.event_target, None);
        assert_eq!(
            form.submit_field,
            Some(("btnGo".to_string(), "Go".to_string()))
        );
        // Duplicate __EVENTTARGET with a sign-in anchor: drift.
        let duplicate = page_with(
            r#"<input type="hidden" name="__EVENTTARGET" value="">
               <input type="hidden" name="__EVENTTARGET" value="">
               <a href="javascript:__doPostBack('btnLogin','')">Sign In</a>"#,
        );
        assert!(discover_login_form(&duplicate, PAGE, &Origin::erp()).is_err());
        // Two distinct sign-in targets: drift. Same target
        // repeated: one target.
        let ambiguous = page_with(
            r#"<input type="hidden" name="__EVENTTARGET" value="">
               <a href="javascript:__doPostBack('btnLogin','')">Sign In</a>
               <a href="javascript:__doPostBack('btnLoginMobile','')">Login</a>"#,
        );
        assert!(discover_login_form(&ambiguous, PAGE, &Origin::erp()).is_err());
        let repeated = page_with(
            r#"<input type="hidden" name="__EVENTTARGET" value="">
               <a href="javascript:__doPostBack('btnLogin','')">Sign In</a>
               <a href="javascript:__doPostBack(&quot;btnLogin&quot;,&quot;&quot;)">Login</a>"#,
        );
        let form = discover_login_form(&repeated, PAGE, &Origin::erp()).expect("form");
        assert_eq!(form.event_target.as_deref(), Some("btnLogin"));
        // Non-empty event argument is not modelled.
        let with_argument = page_with(
            r#"<input type="hidden" name="__EVENTTARGET" value="">
               <a href="javascript:__doPostBack('btnLogin','extra')">Sign In</a>"#,
        );
        let form = discover_login_form(&with_argument, PAGE, &Origin::erp()).expect("form");
        assert_eq!(form.event_target, None);
    }

    #[test]
    fn rsa_globals_must_match_captured_shape_exactly() {
        let good = real_structure_page();
        // Lowercase nonce, short modulus, partial set,
        // duplicated assignment, missing carrier: all drift.
        for broken in [
            good.replace(INVENTED_NONCE, "0123456789abcdef0123456789abcdef"),
            good.replace(INVENTED_MOD_B64, "AQAB"),
            good.replace(&format!("window.RSA_NONCE='{INVENTED_NONCE}';"), ""),
            format!("{good}<script>window.RSA_NONCE='{INVENTED_NONCE}';</script>"),
            good.replace(r#"name="hdnpassword""#, r#"name="hdnpassword2""#),
            good.replace("window.RSA_EXP_B64='AQAB'", "window.RSA_EXP_B64 = 'AQAB'"),
        ] {
            assert!(
                discover_login_form(&broken, PAGE, &Origin::erp()).is_err(),
                "broken RSA shape must be drift"
            );
        }
        // No RSA names at all: plain form, no RSA params.
        let plain = r#"<form method="post" action="/login">
            <input name="u"><input type="password" name="p"></form>"#;
        let form = discover_login_form(plain, PAGE, &Origin::erp()).expect("form");
        assert_eq!(form.rsa, None);
    }

    #[test]
    fn rsa_carriers_without_complete_globals_are_drift_never_plaintext() {
        let page_with = |hidden: &str, script: &str| {
            format!(
                r#"<form method="post" action="/login">{hidden}
                  <input name="txt_username">
                  <input type="password" name="txt_password">
                  <input type="submit" name="btnLogin" value="Login">
                  {script}
                </form>"#
            )
        };
        let both_carriers = r#"<input type="hidden" name="hdnusername" value="">
            <input type="hidden" name="hdnpassword" value="">"#;
        let assert_drift = |html: &str, case: &str| {
            assert!(
                matches!(
                    discover_login_form(html, PAGE, &Origin::erp()),
                    Err(ErpError::UnrecognisedLayout { .. })
                ),
                "{case}: carriers without complete RSA globals must be drift, \
                 never a plaintext (rsa: None) form"
            );
        };

        // No globals at all: both carriers, either carrier
        // alone, and a duplicated carrier are all drift. A
        // single carrier still proves the RSA scheme was
        // meant to carry that credential.
        for (hidden, case) in [
            (both_carriers, "both carriers, no globals"),
            (
                r#"<input type="hidden" name="hdnusername" value="">"#,
                "hdnusername only, no globals",
            ),
            (
                r#"<input type="hidden" name="hdnpassword" value="">"#,
                "hdnpassword only, no globals",
            ),
            (
                r#"<input type="hidden" name="hdnpassword" value="">
                   <input type="hidden" name="hdnpassword" value="">"#,
                "duplicated hdnpassword, no globals",
            ),
        ] {
            assert_drift(&page_with(hidden, ""), case);
        }

        // Partial globals with both carriers: every proper
        // subset of the three assignments is drift.
        for script in [
            format!("<script>window.RSA_MOD_B64='{INVENTED_MOD_B64}';</script>"),
            "<script>window.RSA_EXP_B64='AQAB';</script>".to_string(),
            format!("<script>window.RSA_NONCE='{INVENTED_NONCE}';</script>"),
            format!(
                "<script>window.RSA_MOD_B64='{INVENTED_MOD_B64}';\
                 window.RSA_EXP_B64='AQAB';</script>"
            ),
            format!(
                "<script>window.RSA_MOD_B64='{INVENTED_MOD_B64}';\
                 window.RSA_NONCE='{INVENTED_NONCE}';</script>"
            ),
            format!(
                "<script>window.RSA_EXP_B64='AQAB';\
                 window.RSA_NONCE='{INVENTED_NONCE}';</script>"
            ),
        ] {
            assert_drift(&page_with(both_carriers, &script), "partial RSA globals");
        }

        // The real-structure page with its RSA script stripped
        // (carriers, captcha and postback anchor intact) is
        // the downgrade this guards: drift, not plaintext.
        let stripped = real_structure_page().replace(
            &format!(
                "<script>window.RSA_MOD_B64='{INVENTED_MOD_B64}';\
                 window.RSA_EXP_B64='AQAB';\
                 window.RSA_NONCE='{INVENTED_NONCE}';</script>"
            ),
            "",
        );
        assert!(
            !stripped.contains("RSA_"),
            "script strip must actually remove the globals"
        );
        assert_drift(&stripped, "real structure, RSA script stripped");

        // Generic form: neither carriers nor globals (an
        // unrelated hidden token does not count) stays a plain
        // form with `rsa: None`.
        let generic = page_with(r#"<input type="hidden" name="_token" value="tok123">"#, "");
        let form = discover_login_form(&generic, PAGE, &Origin::erp()).expect("generic form");
        assert_eq!(form.rsa, None);
        assert_eq!(
            form.hidden_fields,
            vec![("_token".to_string(), "tok123".to_string())]
        );
    }

    #[test]
    fn captcha_refresh_response_parses_strictly() {
        let ok = format!(r#"{{"d":"data:image/png;base64,{TINY_PNG_B64}"}}"#);
        assert!(matches!(
            parse_captcha_refresh_response(ok.as_bytes()),
            Ok(CaptchaImageSource::Inline {
                content_type: "image/png",
                ..
            })
        ));
        // JSON-escaped slashes in the payload decode first.
        let escaped = ok.replace('/', "\\/");
        assert!(parse_captcha_refresh_response(escaped.as_bytes()).is_ok());
        for broken in [
            format!(r#"{{"d":"data:image/png;base64,{TINY_PNG_B64}","x":1}}"#),
            r#"{"d":"https://mitaoe.mastersofterp.in/captcha.png"}"#.to_string(),
            r#"{"d":"data:image/svg+xml;base64,PHN2Zz48L3N2Zz4="}"#.to_string(),
            r#"{"d":123}"#.to_string(),
            r#"{"e":"data:image/png;base64,AAAA"}"#.to_string(),
            "not json".to_string(),
        ] {
            assert!(
                parse_captcha_refresh_response(broken.as_bytes()).is_err(),
                "{broken} must be refused"
            );
        }
    }
}
