//! Small extractors for the login and landing pages: CSRF token,
//! registration number, CAPTCHA image and login error banner.

use super::html::{Attrs, Tag, Tags, find_element_end};
use super::{is_hidden_element, without_templates, word_text};

const CAPTCHA_CLASSES: [&str; 4] = ["form-control", "img-fluid", "bg-light", "border-0"];
const ALERT_CLASSES: [&str; 2] = ["text-danger", "text-center"];

/// Reads `var`/`let`/`const <name> = "<value>"` (either quote style) out of inline script,
/// requiring exact identifier boundaries so `id` never matches `identity`.
/// Only a real inline `<script>` block counts: the same spelling in page
/// text, an HTML comment, a `<template>`, a `<textarea>`/`<title>` or a
/// `<script src=...>` block (whose inline body a browser ignores) is not
/// a declaration the page runs, and a stale one parked there must not
/// mask the token the page actually uses.
pub fn extract_javascript_var(page: &str, name: &str) -> Option<String> {
    if name.is_empty() {
        return None;
    }
    let page = without_templates(page);
    for script in script_blocks(&page) {
        if let Some(value) = extract_javascript_var_in_script(script, name) {
            return Some(value);
        }
    }
    None
}

/// The bodies of the page's inline `<script>` blocks, in order.
fn script_blocks(page: &str) -> Vec<&str> {
    fn find_case_insensitive(haystack: &str, needle: &str, from: usize) -> Option<usize> {
        let bytes = haystack.as_bytes();
        let needle = needle.as_bytes();
        if needle.is_empty() || from > bytes.len() {
            return None;
        }
        bytes
            .get(from..)?
            .windows(needle.len())
            .position(|window| window.eq_ignore_ascii_case(needle))
            .map(|rel| from + rel)
    }

    fn tag_boundary(page: &str, at: usize) -> bool {
        page.as_bytes()
            .get(at)
            .is_none_or(|byte| byte.is_ascii_whitespace() || matches!(byte, b'>' | b'/'))
    }

    /// Byte offset just past the `>` closing the tag opened at `start`,
    /// honouring quoted attribute values.
    fn open_tag_end(page: &str, start: usize) -> usize {
        let mut quote = 0u8;
        for (rel, byte) in page.as_bytes().iter().enumerate().skip(start) {
            if quote != 0 {
                if *byte == quote {
                    quote = 0;
                }
            } else if matches!(byte, b'"' | b'\'') {
                quote = *byte;
            } else if *byte == b'>' {
                return rel + 1;
            }
        }
        page.len()
    }

    /// Skips a raw-text/RCDATA block (`<style>`, `<textarea>`, `<title>`)
    /// whose contents are text, not markup or script.
    fn skip_block(page: &str, name: &str, content_start: usize) -> usize {
        let close = format!("</{name}");
        let mut from = content_start;
        while let Some(at) = find_case_insensitive(page, &close, from) {
            if tag_boundary(page, at + close.len()) {
                return open_tag_end(page, at);
            }
            from = at + close.len();
        }
        page.len()
    }

    fn has_src_attribute(attrs: &str) -> bool {
        let bytes = attrs.as_bytes();
        let mut from = 0;
        while let Some(at) = find_case_insensitive(attrs, "src", from) {
            let before_ok = at == 0
                || bytes
                    .get(at - 1)
                    .is_some_and(|byte| byte.is_ascii_whitespace() || *byte == b'/');
            let after = attrs.get(at + 3..).unwrap_or("").trim_start();
            if before_ok && (after.starts_with('=') || after.is_empty() || after.starts_with('>')) {
                return true;
            }
            from = at + 3;
        }
        false
    }

    let mut blocks = Vec::new();
    let mut cursor = 0;
    while let Some(at) = page.get(cursor..).and_then(|rest| rest.find('<')) {
        let at = cursor + at;
        let rest = page.get(at..).unwrap_or("");
        if rest.starts_with("<!--") {
            // An HTML comment: nothing inside it runs.
            let ends = ["-->", "--!>"]
                .iter()
                .filter_map(|end| rest.find(end).map(|rel| at + rel + end.len()))
                .min();
            cursor = ends.unwrap_or(page.len());
            continue;
        }
        let mut handled = false;
        for name in ["script", "style", "textarea", "title"] {
            let open = format!("<{name}");
            if rest
                .get(..open.len())
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case(&open))
                && tag_boundary(page, at + open.len())
            {
                let content_start = open_tag_end(page, at);
                if name == "script" {
                    let attrs = page.get(at + open.len()..content_start).unwrap_or("");
                    let close_at = {
                        let mut from = content_start;
                        loop {
                            match find_case_insensitive(page, "</script", from) {
                                Some(close) if tag_boundary(page, close + 8) => break close,
                                Some(close) => from = close + 8,
                                None => break page.len(),
                            }
                        }
                    };
                    if !has_src_attribute(attrs)
                        && let Some(body) = page.get(content_start..close_at)
                    {
                        blocks.push(body);
                    }
                    cursor = open_tag_end(page, close_at);
                } else {
                    cursor = skip_block(page, name, content_start);
                }
                handled = true;
                break;
            }
        }
        if !handled {
            cursor = at + 1;
        }
    }
    blocks
}

fn extract_javascript_var_in_script(page: &str, name: &str) -> Option<String> {
    if name.is_empty() {
        return None;
    }
    let is_ident = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'$';
    let bytes = page.as_bytes();
    // The earliest declaration in the page, whichever keyword it uses:
    // searching keyword by keyword would let a later `var` beat an
    // earlier `let`/`const` for the same name.
    let mut best: Option<(usize, String)> = None;
    for keyword in ["var", "let", "const"] {
        let mut offset = 0;
        while let Some(rel) = page.get(offset..).and_then(|s| s.find(keyword)) {
            let kw_start = offset + rel;
            let kw_end = kw_start + keyword.len();
            offset = kw_end;
            if kw_start > 0 && bytes.get(kw_start - 1).copied().is_some_and(is_ident) {
                continue;
            }
            let Some(after_kw) = page.get(kw_end..) else {
                break;
            };
            if !after_kw.starts_with(char::is_whitespace) {
                continue;
            }
            let Some(after_name) = after_kw.trim_start().strip_prefix(name) else {
                continue;
            };
            if after_name.as_bytes().first().copied().is_some_and(is_ident) {
                continue;
            }
            let Some(after_eq) = after_name.trim_start().strip_prefix('=') else {
                continue;
            };
            let after_eq = after_eq.trim_start();
            let Some(quote) = after_eq.chars().next() else {
                continue;
            };
            if quote != '"' && quote != '\'' {
                continue;
            }
            // The quoted value, honouring backslash escapes so an escaped
            // quote inside it does not end it early. `\xHH` / `\uHHHH` /
            // `\u{...}` decode to the character they name; a malformed
            // escape is not a string literal this can read, so the whole
            // declaration is skipped rather than returned mangled.
            let mut value = String::new();
            let mut chars = after_eq.chars().skip(1).peekable();
            let mut closed = false;
            let mut malformed = false;
            while let Some(ch) = chars.next() {
                if ch == quote {
                    closed = true;
                    break;
                }
                if ch != '\\' {
                    value.push(ch);
                    continue;
                }
                let Some(esc) = chars.next() else {
                    malformed = true;
                    break;
                };
                match esc {
                    'n' => value.push('\n'),
                    't' => value.push('\t'),
                    'r' => value.push('\r'),
                    'b' => value.push('\u{8}'),
                    'f' => value.push('\u{c}'),
                    'v' => value.push('\u{b}'),
                    '0' => value.push('\0'),
                    // A line continuation contributes nothing.
                    '\n' => {}
                    '\r' => {
                        if chars.peek() == Some(&'\n') {
                            chars.next();
                        }
                    }
                    'x' | 'u' => {
                        let digits: String = if esc == 'u' && chars.peek() == Some(&'{') {
                            chars.next();
                            let mut digits = String::new();
                            let mut terminated = false;
                            for digit in chars.by_ref() {
                                if digit == '}' {
                                    terminated = true;
                                    break;
                                }
                                digits.push(digit);
                            }
                            if !terminated {
                                malformed = true;
                                break;
                            }
                            digits
                        } else {
                            let count = if esc == 'x' { 2 } else { 4 };
                            let digits: String = chars.by_ref().take(count).collect();
                            if digits.len() != count {
                                malformed = true;
                                break;
                            }
                            digits
                        };
                        match u32::from_str_radix(&digits, 16)
                            .ok()
                            .and_then(char::from_u32)
                        {
                            Some(decoded) => value.push(decoded),
                            None => {
                                malformed = true;
                                break;
                            }
                        }
                    }
                    other => value.push(other),
                }
            }
            // Only a plain literal counts: `"a" + "b"`, `"a".trim()` and
            // friends are expressions whose value is not the first string,
            // so returning it would hand back a truncated token. What may
            // follow the closing quote is a statement/declaration end (or
            // the `</script>` the page ends the statement with).
            let literal_end = match chars.by_ref().find(|c| !c.is_whitespace()) {
                None | Some(';' | ',' | ')' | '}' | ']') => true,
                // A comment, or the `</script>` ending the statement —
                // not division or a comparison.
                Some('/') => matches!(chars.next(), Some('/' | '*')),
                Some('<') => chars.next() == Some('/'),
                Some(_) => false,
            };
            let value = value.trim();
            if closed && !malformed && literal_end && !value.is_empty() {
                if best.as_ref().is_none_or(|(at, _)| kw_start < *at) {
                    best = Some((kw_start, value.to_string()));
                }
                // First valid declaration for this keyword is its earliest.
                break;
            }
        }
    }
    best.map(|(_, value)| value)
}

fn non_empty_value(attrs: Attrs<'_>) -> Option<String> {
    let value = attrs.get("value")?;
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_string())
}

fn is_hidden_input(attrs: Attrs<'_>) -> bool {
    attrs
        .get("type")
        .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("hidden"))
}

/// Void elements never get an end tag, so they must not stay on an
/// open-element stack.
fn is_void_element(name: &str) -> bool {
    [
        "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param",
        "source", "track", "wbr",
    ]
    .iter()
    .any(|void| name.eq_ignore_ascii_case(void))
}

pub fn extract_csrf_token(page: &str) -> Option<String> {
    // A form parked in a `<template>` is never submitted.
    let page = without_templates(page);
    let page = &*page;
    // The token VTOP posts back rides in a hidden input; a visible
    // `_csrf` field earlier in the page (a search box, a stale form)
    // must not mask it. A non-hidden one still counts when it is all
    // the page has, before the script fallback.
    let mut fallback = None;
    for tok in Tags::new(page) {
        if let Tag::Start { name, attrs, .. } = tok
            && name.eq_ignore_ascii_case("input")
            && attrs.eq_attr("name", "_csrf")
            && let Some(value) = non_empty_value(attrs)
        {
            if is_hidden_input(attrs) {
                return Some(value);
            }
            if fallback.is_none() {
                fallback = Some(value);
            }
        }
    }
    fallback.or_else(|| extract_javascript_var(page, "csrfValue"))
}

pub fn extract_registration_number(page: &str) -> Option<String> {
    let page = without_templates(page);
    let page = &*page;
    for tok in Tags::new(page) {
        if let Tag::Start { name, attrs, .. } = tok
            && name.eq_ignore_ascii_case("input")
            && is_hidden_input(attrs)
            && attrs.eq_attr("name", "authorizedIDX")
            && let Some(value) = non_empty_value(attrs)
        {
            return Some(value);
        }
    }
    extract_javascript_var(page, "id")
}

/// The CSRF token and registration number from one parse of a signed-in page.
pub fn extract_session_fields(page: &str) -> (Option<String>, Option<String>) {
    let page = without_templates(page);
    let page = &*page;
    let mut csrf: Option<String> = None;
    let mut csrf_fallback: Option<String> = None;
    let mut registration: Option<String> = None;

    for tok in Tags::new(page) {
        if let Tag::Start { name, attrs, .. } = tok
            && name.eq_ignore_ascii_case("input")
        {
            if attrs.eq_attr("name", "_csrf") {
                if csrf.is_none() && is_hidden_input(attrs) {
                    csrf = non_empty_value(attrs);
                } else if csrf_fallback.is_none() {
                    csrf_fallback = non_empty_value(attrs);
                }
            }
            if registration.is_none()
                && is_hidden_input(attrs)
                && attrs.eq_attr("name", "authorizedIDX")
            {
                registration = non_empty_value(attrs);
            }
            if csrf.is_some() && registration.is_some() {
                break;
            }
        }
    }

    let csrf = csrf
        .or(csrf_fallback)
        .or_else(|| extract_javascript_var(page, "csrfValue"));
    let registration = registration.or_else(|| extract_javascript_var(page, "id"));
    (csrf, registration)
}

/// The `data:image/...;base64,...` CAPTCHA source on the prelogin page.
/// Prefers the Bootstrap CAPTCHA classes and falls back to any inline `data:image/` base64 `<img>`.
pub fn extract_captcha_data(page: &str) -> Option<String> {
    let page = without_templates(page);
    let page = &*page;
    let mut fallback = None;
    // An inline image that names itself the CAPTCHA beats an earlier
    // anonymous one (a logo), even without the Bootstrap classes.
    let mut named = None;
    for tok in Tags::new(page) {
        if let Tag::Start { name, attrs, .. } = tok
            && name.eq_ignore_ascii_case("img")
            && let Some(src) = attrs.get("src")
            // The scheme and the `base64` marker are case-insensitive,
            // and a padded attribute value is still the same URL.
            && let src = src.trim()
            && src
                .get(..11)
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case("data:image/"))
            && src.split_once(',').is_some_and(|(header, data)| {
                header
                    .split(';')
                    .any(|part| part.trim().eq_ignore_ascii_case("base64"))
                    && !data.trim().is_empty()
            })
        {
            if attrs.has_all_classes(&CAPTCHA_CLASSES) {
                return Some(src.to_owned());
            }
            if named.is_none()
                && ["id", "alt", "name", "class"].iter().any(|attr| {
                    attrs
                        .get(attr)
                        .is_some_and(|value| contains_ascii_case_insensitive(&value, "captcha"))
                })
            {
                named = Some(src.to_owned());
            }
            if fallback.is_none() {
                fallback = Some(src.to_owned());
            }
        }
    }
    named.or(fallback)
}

/// Text of the red alert banner on the login page, whitespace-collapsed.
pub fn login_alert_message(page: &str) -> Option<String> {
    // A banner inside a `<template>`, or under a hidden ancestor, is not
    // shown to the student: the exact-span preference and the danger
    // fallback both only count rendered banners.
    let page = without_templates(page);
    let page = &*page;
    let mut exact: Option<String> = None;
    let mut fallback: Option<String> = None;
    let mut open: Vec<(&str, bool)> = Vec::new();
    let mut skip_until = 0usize;

    for tok in Tags::new(page) {
        match tok {
            Tag::Start {
                name,
                attrs,
                start,
                after,
            } => {
                if start < skip_until {
                    continue;
                }
                let hidden = is_hidden_element(attrs) || open.iter().any(|(_, hidden)| *hidden);
                let is_exact = name.eq_ignore_ascii_case("span")
                    && attrs.has_all_classes(&ALERT_CLASSES)
                    && attrs.eq_attr("role", "alert");
                let is_fallback = (name.eq_ignore_ascii_case("span")
                    || name.eq_ignore_ascii_case("div"))
                    && attrs.eq_attr("role", "alert")
                    && (attrs.has_class("text-danger") || attrs.has_class("alert-danger"));
                if !hidden && (is_exact || is_fallback) {
                    let (inner_end, elem_end) = find_element_end(page, name, after);
                    let text = word_text(page.get(after..inner_end).unwrap_or(""));
                    if is_exact && exact.is_none() {
                        if !text.is_empty() {
                            return Some(text);
                        }
                        exact = Some(text.clone());
                    }
                    if is_fallback
                        && fallback.as_deref().is_none_or(str::is_empty)
                        && (!text.is_empty() || fallback.is_none())
                    {
                        fallback = Some(text);
                    }
                    // A banner nested inside this one is part of it, not
                    // a second banner.
                    skip_until = elem_end;
                    continue;
                }
                if !is_void_element(name) {
                    if open
                        .last()
                        .is_some_and(|(open_name, _)| open_name.eq_ignore_ascii_case(name))
                        && ["p", "li", "option", "td", "th", "tr"]
                            .iter()
                            .any(|tag| name.eq_ignore_ascii_case(tag))
                    {
                        open.pop();
                    }
                    open.push((name, is_hidden_element(attrs)));
                }
            }
            Tag::End { name, start, .. } => {
                if start < skip_until {
                    continue;
                }
                if let Some(at) = open
                    .iter()
                    .rposition(|(open_name, _)| open_name.eq_ignore_ascii_case(name))
                {
                    open.truncate(at);
                }
            }
        }
    }
    exact.filter(|text| !text.is_empty()).or(fallback)
}

pub fn login_page_error(page: &str) -> String {
    match login_alert_message(page) {
        Some(message) if message.is_empty() => "We could not sign you in. Please try again.".into(),
        Some(message) => message,
        None => "We could not sign you in because VTOP returned an unexpected response.".into(),
    }
}

pub fn is_invalid_credentials_response(page: &str) -> bool {
    let Some(message) = login_alert_message(page) else {
        return false;
    };
    let message = message.to_lowercase();
    message.contains("invalid username/password") || message.contains("invalid loginid/password")
}

fn contains_ascii_case_insensitive(haystack: &str, needle: &str) -> bool {
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    if n.is_empty() {
        return true;
    }
    h.windows(n.len()).any(|w| w.eq_ignore_ascii_case(n))
}

fn is_otp_text(text: &str) -> bool {
    contains_ascii_case_insensitive(text, "otp sent to your registered")
        || contains_ascii_case_insensitive(text, "security otp")
}

/// True only when VTOP's security OTP prompt is actually rendered in the DOM (an active OTP
/// container/input or visible text outside HTML comments, `<script>`, and `<style>`). VTOP's
/// login template includes commented-out/JS "SECURITY OTP" markers on every `/vtop/login/error`
/// page even when credentials are wrong, so raw substring checks false-positive.
pub fn is_security_otp_required_response(page: &str) -> bool {
    // An OTP block parked in a `<template>` is inert, not a prompt.
    let page = without_templates(page);
    let page = &*page;
    let mut cursor = 0;
    let mut raw_tag: Option<&str> = None;
    // Open elements and whether each is hidden: an OTP block kept in
    // the DOM under `display:none` (or a hidden ancestor) until VTOP
    // decides to show it is no more a prompt than the commented-out
    // one. Text and inputs only count while nothing open is hidden.
    let mut open: Vec<(&str, bool)> = Vec::new();
    let visible = |open: &[(&str, bool)]| open.iter().all(|(_, hidden)| !hidden);

    for tok in Tags::new(page) {
        let (start, after) = match tok {
            Tag::Start { start, after, .. } | Tag::End { start, after, .. } => (start, after),
        };
        if raw_tag.is_none()
            && visible(&open)
            && let Some(between) = page.get(cursor..start)
            && is_otp_text(&word_text(between))
        {
            return true;
        }
        match tok {
            Tag::Start { name, attrs, .. } if raw_tag.is_none() => {
                let hidden = is_hidden_element(attrs);
                // A `type="hidden"` OTP field is state the form carries,
                // not a prompt the student can answer.
                if visible(&open)
                    && !hidden
                    && !is_hidden_input(attrs)
                    && (attrs.eq_attr("id", "securityOtpCode")
                        || attrs.eq_attr("id", "otpContent")
                        || (name.eq_ignore_ascii_case("input") && attrs.eq_attr("name", "otpCode")))
                {
                    return true;
                }
                if name.eq_ignore_ascii_case("script") || name.eq_ignore_ascii_case("style") {
                    raw_tag = Some(name);
                }
                if !is_void_element(name) {
                    // Implicitly closed siblings (`<p>…<p>`, `<li>…<li>`)
                    // do not nest, so a hidden one's scope ends here.
                    if open
                        .last()
                        .is_some_and(|(open_name, _)| open_name.eq_ignore_ascii_case(name))
                        && ["p", "li", "option", "td", "th", "tr"]
                            .iter()
                            .any(|tag| name.eq_ignore_ascii_case(tag))
                    {
                        open.pop();
                    }
                    open.push((name, hidden));
                }
            }
            Tag::End { name, .. } => {
                if raw_tag.is_some_and(|open_tag| open_tag.eq_ignore_ascii_case(name)) {
                    raw_tag = None;
                }
                if let Some(at) = open
                    .iter()
                    .rposition(|(open_name, _)| open_name.eq_ignore_ascii_case(name))
                {
                    open.truncate(at);
                }
            }
            _ => {}
        }
        cursor = after;
    }

    raw_tag.is_none()
        && visible(&open)
        && page
            .get(cursor..)
            .is_some_and(|tail| is_otp_text(&word_text(tail)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csrf_comes_from_input_or_script() {
        assert_eq!(
            extract_csrf_token(r#"<input name="_csrf" value="abc">"#).as_deref(),
            Some("abc")
        );
        assert_eq!(
            extract_csrf_token(r#"<script>var csrfValue = 'xyz';</script>"#).as_deref(),
            Some("xyz")
        );
        assert_eq!(extract_csrf_token("<p>nothing</p>"), None);
        // An empty script value is no token, and a later one still counts.
        assert_eq!(
            extract_csrf_token(r#"<script>var csrfValue = ""; var csrfValue = "tok";</script>"#)
                .as_deref(),
            Some("tok")
        );
        assert_eq!(
            extract_csrf_token(r#"<input name="_csrf" value="  abc  ">"#).as_deref(),
            Some("abc")
        );
        // Document order wins across keywords, and an escaped quote does
        // not end the value.
        assert_eq!(
            extract_javascript_var(
                r#"<script>let csrfValue = 'first'; var csrfValue = "second";</script>"#,
                "csrfValue"
            )
            .as_deref(),
            Some("first")
        );
        assert_eq!(
            extract_javascript_var(r"<script>var id = 'a\'b';</script>", "id").as_deref(),
            Some("a'b")
        );
        assert_eq!(extract_javascript_var("var = 'x';", ""), None);
    }

    #[test]
    fn registration_number_comes_from_hidden_input_or_script() {
        assert_eq!(
            extract_registration_number(
                r#"<input type="hidden" name="authorizedIDX" value="22BCE0001">"#
            )
            .as_deref(),
            Some("22BCE0001")
        );
        assert_eq!(
            extract_registration_number(r#"<script>var id = "22BCE0002";</script>"#).as_deref(),
            Some("22BCE0002")
        );
        assert_eq!(
            extract_javascript_var(
                r#"<script>let identity = "wrong"; const id = '22BCE0003';</script>"#,
                "id"
            )
            .as_deref(),
            Some("22BCE0003")
        );
    }

    #[test]
    fn session_fields_come_from_one_parse() {
        let page = r#"<input name="_csrf" value="abc"><input type="hidden" name="authorizedIDX" value="22BCE0001">"#;
        assert_eq!(
            extract_session_fields(page),
            (Some("abc".into()), Some("22BCE0001".into()))
        );
    }

    #[test]
    fn captcha_must_be_inline_base64() {
        let page = r#"<img class="form-control img-fluid bg-light border-0" src="data:image/jpeg;base64,AAAA">"#;
        assert_eq!(
            extract_captcha_data(page).as_deref(),
            Some("data:image/jpeg;base64,AAAA")
        );
        let remote = r#"<img class="form-control img-fluid bg-light border-0" src="/captcha.jpg">"#;
        assert_eq!(extract_captcha_data(remote), None);
        let fallback = r#"<form><img class="captcha" src="data:image/png;base64,BBBB"></form>"#;
        assert_eq!(
            extract_captcha_data(fallback).as_deref(),
            Some("data:image/png;base64,BBBB")
        );
        let upper = r#"<img src=" DATA:IMAGE/JPEG;BASE64,AAAA ">"#;
        assert_eq!(
            extract_captcha_data(upper).as_deref(),
            Some("DATA:IMAGE/JPEG;BASE64,AAAA")
        );
    }

    #[test]
    fn login_errors_are_classified() {
        let invalid = r#"<span class="text-danger text-center" role="alert">
            Invalid  LoginId/Password </span>"#;
        assert!(is_invalid_credentials_response(invalid));
        assert_eq!(login_page_error(invalid), "Invalid LoginId/Password");
        assert!(!is_invalid_credentials_response("<p></p>"));
        assert!(is_security_otp_required_response(
            "<p>OTP sent to your registered email.</p>"
        ));
        assert!(is_security_otp_required_response(
            "<p>OTP sent to your registered email</p>"
        ));
        assert_eq!(
            login_page_error("<p></p>"),
            "We could not sign you in because VTOP returned an unexpected response."
        );
    }

    #[test]
    fn skips_empty_and_valueless_inputs_before_js_fallback() {
        let csrf_later = r#"<input name="_csrf"><input name="_csrf" value=""><input name="_csrf" value="   "><input name="_csrf" value="tok-2">"#;
        assert_eq!(extract_csrf_token(csrf_later).as_deref(), Some("tok-2"));

        let csrf_js = r#"<input name="_csrf" value=""><script>var csrfValue = "js-tok";</script>"#;
        assert_eq!(extract_csrf_token(csrf_js).as_deref(), Some("js-tok"));

        let reg_later = r#"<input type="hidden" name="authorizedIDX"><input type="hidden" name="authorizedIDX" value=""><input type="hidden" name="authorizedIDX" value="24BCE9999">"#;
        assert_eq!(
            extract_registration_number(reg_later).as_deref(),
            Some("24BCE9999")
        );

        let reg_js = r#"<input type="hidden" name="authorizedIDX" value=""><script>const id = '24BCE8888';</script>"#;
        assert_eq!(
            extract_registration_number(reg_js).as_deref(),
            Some("24BCE8888")
        );

        let session_mixed = r#"
            <input name="_csrf">
            <input type="hidden" name="authorizedIDX" value="">
            <input name="_csrf" value="real-csrf">
            <input type="hidden" name="authorizedIDX" value="24BCE7777">
        "#;
        assert_eq!(
            extract_session_fields(session_mixed),
            (Some("real-csrf".into()), Some("24BCE7777".into()))
        );

        let session_js_fallback = r#"
            <input name="_csrf" value="">
            <input type="hidden" name="authorizedIDX">
            <script>var csrfValue = "c1"; var id = "24BCE6666";</script>
        "#;
        assert_eq!(
            extract_session_fields(session_js_fallback),
            (Some("c1".into()), Some("24BCE6666".into()))
        );
    }

    #[test]
    fn login_alert_prefers_exact_span_and_falls_back_to_danger_alert() {
        let both = r#"
            <div class="alert alert-danger" role="alert">Generic banner</div>
            <span class="text-danger text-center" role="alert">Invalid Captcha</span>
        "#;
        assert_eq!(
            login_alert_message(both).as_deref(),
            Some("Invalid Captcha")
        );

        let div_fallback =
            r#"<div class="alert alert-danger" role="alert"> Invalid  Username/Password </div>"#;
        assert_eq!(
            login_alert_message(div_fallback).as_deref(),
            Some("Invalid Username/Password")
        );
        assert!(is_invalid_credentials_response(div_fallback));

        let span_fallback = r#"<span class="text-danger" role="alert">Account locked</span>"#;
        assert_eq!(
            login_alert_message(span_fallback).as_deref(),
            Some("Account locked")
        );

        let non_danger = r#"<div class="alert alert-info" role="alert">Maintenance notice</div>"#;
        assert_eq!(login_alert_message(non_danger), None);
    }

    #[test]
    fn security_otp_detection_matches_case_insensitively() {
        assert!(is_security_otp_required_response(
            "<div>OTP Sent To Your Registered Mobile</div>"
        ));
        assert!(is_security_otp_required_response(
            "<h4>Enter SECURITY OTP to continue</h4>"
        ));
        assert!(is_security_otp_required_response(
            r#"<div id="otpContent"><input id="securityOtpCode" name="otpCode"></div>"#
        ));
        assert!(!is_security_otp_required_response("<div>Sign in</div>"));
        assert!(!is_security_otp_required_response(""));
    }

    #[test]
    fn security_otp_ignores_html_comments_scripts_and_styles_on_login_error() {
        let vtop_error_page = r#"
            <style>#securityOtpCode { letter-spacing: 2px; }</style>
            <div class="card-body">
                <!-- ===== SECURITY OTP BLOCK — shown when inactivity or new IP detected ===== -->
                <span class="text-danger text-center" role="alert">Invalid Username/Password</span>
            </div>
            <script>
                var securityOtpPending = null;
                /* ===== SECURITY OTP FUNCTIONS ===== */
                function submitSecurityOtp() { console.log("security otp"); }
            </script>
        "#;
        assert!(!is_security_otp_required_response(vtop_error_page));
        assert!(is_invalid_credentials_response(vtop_error_page));
    }

    #[test]
    fn js_var_is_a_plain_literal_with_decoded_escapes() {
        // An expression's first string is not its value.
        assert_eq!(
            extract_javascript_var(
                r#"<script>var csrfValue = "ab" + "cd";</script>"#,
                "csrfValue"
            ),
            None
        );
        assert_eq!(
            extract_javascript_var(
                r#"<script>var csrfValue = "ab".trim(); var csrfValue = "real";</script>"#,
                "csrfValue"
            )
            .as_deref(),
            Some("real")
        );
        // Hex/unicode escapes name the character, not themselves.
        assert_eq!(
            extract_javascript_var(r"<script>var id = '24\x42CE\u0030001';</script>", "id")
                .as_deref(),
            Some("24BCE0001")
        );
        assert_eq!(
            extract_javascript_var(r"<script>var id = '\u{32}4BCE0002';</script>", "id").as_deref(),
            Some("24BCE0002")
        );
        // A malformed escape skips the declaration instead of mangling it.
        assert_eq!(
            extract_javascript_var(
                r#"<script>var id = "\xZZ"; var id = "24BCE0003";</script>"#,
                "id"
            )
            .as_deref(),
            Some("24BCE0003")
        );
    }

    #[test]
    fn hidden_csrf_input_beats_a_visible_one() {
        let page = r#"<input type="text" name="_csrf" value="visible">
            <input type="hidden" name="_csrf" value="real">"#;
        assert_eq!(extract_csrf_token(page).as_deref(), Some("real"));
        assert_eq!(extract_session_fields(page).0.as_deref(), Some("real"));
        // A visible one alone still counts.
        let page = r#"<input name="_csrf" value="only">"#;
        assert_eq!(extract_csrf_token(page).as_deref(), Some("only"));
    }

    #[test]
    fn hidden_otp_block_and_alert_are_not_shown_to_the_student() {
        assert!(!is_security_otp_required_response(
            r#"<div id="otpContent" style="display: none"><input name="otpCode">
               <p>Enter SECURITY OTP</p></div><p>Invalid Username/Password</p>"#
        ));
        assert!(!is_security_otp_required_response(
            r#"<div class="d-none"><p>OTP sent to your registered email</p></div>"#
        ));
        assert!(is_security_otp_required_response(
            r#"<div class="d-none"><p>old</p></div><div id="otpContent">
               <input name="otpCode"></div>"#
        ));
        let hidden_alert = r#"<span class="text-danger text-center" role="alert" hidden>
            Invalid Username/Password</span>"#;
        assert_eq!(login_alert_message(hidden_alert), None);
        assert!(!is_invalid_credentials_response(hidden_alert));
    }

    #[test]
    fn js_var_only_counts_inside_a_real_inline_script() {
        // The same spelling in text, a comment, a template, a textarea
        // or an external script's ignored body is not a declaration.
        for stale in [
            r#"<p>var csrfValue = "stale";</p>"#,
            r#"<!-- <script>var csrfValue = "stale";</script> -->"#,
            r#"<template><script>var csrfValue = "stale";</script></template>"#,
            r#"<textarea><script>var csrfValue = "stale";</script></textarea>"#,
            r#"<script src="/app.js">var csrfValue = "stale";</script>"#,
        ] {
            let page = format!(r#"{stale}<script>var csrfValue = "real";</script>"#);
            assert_eq!(
                extract_javascript_var(&page, "csrfValue").as_deref(),
                Some("real"),
                "{stale}"
            );
            assert_eq!(extract_javascript_var(stale, "csrfValue"), None, "{stale}");
        }
    }

    #[test]
    fn hidden_ancestor_and_template_alerts_and_otp_do_not_count() {
        let page = r#"<div class="d-none"><span class="text-danger text-center" role="alert">
            Invalid Username/Password</span></div>
            <template><span class="text-danger text-center" role="alert">Stale</span></template>
            <div class="alert alert-danger" role="alert">Invalid Captcha</div>"#;
        assert_eq!(
            login_alert_message(page).as_deref(),
            Some("Invalid Captcha")
        );
        assert!(!is_invalid_credentials_response(page));

        assert!(!is_security_otp_required_response(
            r#"<input type="hidden" name="otpCode" value="">"#
        ));
        assert!(!is_security_otp_required_response(
            r#"<template><div id="otpContent"><p>Enter SECURITY OTP</p></div></template>"#
        ));
        // A template form's token is never submitted either.
        assert_eq!(
            extract_csrf_token(
                r#"<template><input type="hidden" name="_csrf" value="stale"></template>
                   <input type="hidden" name="_csrf" value="real">"#
            )
            .as_deref(),
            Some("real")
        );
    }

    #[test]
    fn named_captcha_beats_an_earlier_anonymous_image() {
        let page = r#"<img src="data:image/png;base64,LOGO">
            <img id="captchaImg" src="data:image/jpeg;base64,REAL">"#;
        assert_eq!(
            extract_captcha_data(page).as_deref(),
            Some("data:image/jpeg;base64,REAL")
        );
    }
}
