//! A small, forgiving HTML scanner: tags, attributes and text.
//!
//! The login form and the menu are discovered from the served page
//! (field names and session-encrypted hrefs are not captured
//! mechanics — docs/ERP-MECHANICS.md §1.4, §2), so the client needs
//! just enough HTML to find forms/inputs/images/anchors and their
//! visible labels. This is deliberately not a DOM: a single linear
//! scan, script/style bodies skipped, entities decoded, malformed
//! markup tolerated by treating it as text. It never executes,
//! never fetches, and caps the event count so a pathological page
//! cannot make the scan unbounded (body size is already capped by
//! the transport).

/// Most events one scan yields. Real ERP pages are far below this.
const MAX_EVENTS: usize = 200_000;

/// Most attributes stored per tag. Real ERP tags carry a handful.
const MAX_ATTRS_PER_TAG: usize = 128;

#[derive(Clone, PartialEq, Eq)]
pub enum Event {
    /// `<name attr="value" ...>`; names lowercased, attribute names
    /// lowercased, values entity-decoded.
    StartTag {
        name: String,
        attrs: Vec<(String, String)>,
        self_closing: bool,
    },
    EndTag {
        name: String,
    },
    /// Entity-decoded text between tags.
    Text(String),
}

/// Attribute values are never shown: a hidden input's value is a
/// session token, and an event list in a log line or panic must
/// not carry it. Names only, as everywhere else in this crate.
impl std::fmt::Debug for Event {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Event::StartTag {
                name,
                attrs,
                self_closing,
            } => f
                .debug_struct("StartTag")
                .field("name", name)
                .field(
                    "attr_names",
                    &attrs.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
                )
                .field("self_closing", self_closing)
                .finish(),
            Event::EndTag { name } => f.debug_tuple("EndTag").field(name).finish(),
            Event::Text(text) => write!(f, "Text({} chars)", text.chars().count()),
        }
    }
}

impl Event {
    pub fn attr<'a>(&'a self, key: &str) -> Option<&'a str> {
        match self {
            Event::StartTag { attrs, .. } => attrs
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value.as_str()),
            _ => None,
        }
    }

    pub fn is_start(&self, tag: &str) -> bool {
        matches!(self, Event::StartTag { name, .. } if name == tag)
    }
}

/// Scan `html` into events. Total: any input yields some events.
pub fn scan(html: &str) -> Vec<Event> {
    let bytes = html.as_bytes();
    let mut events = Vec::new();
    let mut i = 0usize;
    let mut text_start = 0usize;
    while i < bytes.len() && events.len() < MAX_EVENTS {
        if bytes.get(i) != Some(&b'<') {
            i += 1;
            continue;
        }
        // Comments and declarations carry no form/menu meaning.
        if html.get(i..).is_some_and(|rest| rest.starts_with("<!--")) {
            push_text(&mut events, html.get(text_start..i).unwrap_or_default());
            // `<!-->` and `<!--->` are complete (abruptly closed)
            // comments in HTML; without this they swallow the page.
            let rest = html.get(i + 4..).unwrap_or_default();
            i = if rest.starts_with('>') {
                i + 5
            } else if rest.starts_with("->") {
                i + 6
            } else {
                rest.find("-->").map_or(bytes.len(), |end| i + 4 + end + 3)
            };
            text_start = i;
            continue;
        }
        let Some(tag) = parse_tag(html, i) else {
            // A stray '<' is text.
            i += 1;
            continue;
        };
        push_text(&mut events, html.get(text_start..i).unwrap_or_default());
        i = tag.end;
        text_start = i;
        // Raw-text / RCDATA elements: their bodies are text, never
        // markup. A self-closing slash does not close them in HTML
        // (`<script/>` still runs to `</script>`), so `self_closing`
        // is deliberately ignored here. Script/style bodies are
        // dropped; textarea/title bodies are emitted as one text
        // event so a default value survives without any tag inside
        // it being read as a control.
        let raw_body = match &tag.event {
            Event::StartTag { name, .. }
                if matches!(name.as_str(), "script" | "style" | "textarea" | "title") =>
            {
                Some(name.clone())
            }
            _ => None,
        };
        events.push(tag.event);
        if let Some(tag_name) = raw_body {
            let closer = format!("</{tag_name}");
            let end = find_raw_text_close(html, i, &closer).unwrap_or(bytes.len());
            if matches!(tag_name.as_str(), "textarea" | "title") && events.len() < MAX_EVENTS {
                push_text(&mut events, html.get(i..end).unwrap_or_default());
            }
            i = end;
            text_start = i;
        }
    }
    if events.len() < MAX_EVENTS {
        push_text(&mut events, html.get(text_start..).unwrap_or_default());
    }
    events
}

fn push_text(events: &mut Vec<Event>, raw: &str) {
    if !raw.is_empty() {
        events.push(Event::Text(decode_entities(raw)));
    }
}

struct ParsedTag {
    event: Event,
    end: usize,
}

/// Parse one tag starting at `start` (which indexes '<'), or `None`
/// when it is not a tag at all.
fn parse_tag(html: &str, start: usize) -> Option<ParsedTag> {
    let bytes = html.as_bytes();
    let mut i = start + 1;
    let end_tag = bytes.get(i) == Some(&b'/');
    if end_tag {
        i += 1;
    }
    // Declarations (<!DOCTYPE ...>) and processing instructions
    // (<?...>) are skipped as a unit.
    if matches!(bytes.get(i), Some(b'!') | Some(b'?')) {
        let close = html.get(i..)?.find('>')?;
        return Some(ParsedTag {
            event: Event::Text(String::new()),
            end: i + close + 1,
        });
    }
    let name_start = i;
    // A tag name starts with a letter: "<3 hearts <input ...>" is
    // text plus a tag, not one bogus "3" element swallowing both.
    if !bytes.get(i).is_some_and(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    while bytes
        .get(i)
        .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'-')
    {
        i += 1;
    }
    let name = html
        .get(name_start..i)
        .unwrap_or_default()
        .to_ascii_lowercase();
    if end_tag {
        let close = html.get(i..)?.find('>')?;
        return Some(ParsedTag {
            event: Event::EndTag { name },
            end: i + close + 1,
        });
    }
    let mut attrs: Vec<(String, String)> = Vec::new();
    let mut self_closing = false;
    loop {
        i = skip_ws(bytes, i);
        match bytes.get(i) {
            None => return None,
            Some(b'>') => {
                i += 1;
                break;
            }
            Some(b'/') if bytes.get(i + 1) == Some(&b'>') => {
                self_closing = true;
                i += 2;
                break;
            }
            Some(b'/') => {
                i += 1;
            }
            Some(_) => {
                let attr_start = i;
                while bytes
                    .get(i)
                    .is_some_and(|b| !b.is_ascii_whitespace() && !matches!(b, b'=' | b'>' | b'/'))
                {
                    i += 1;
                }
                if i == attr_start {
                    i += 1;
                    continue;
                }
                let attr_name = html
                    .get(attr_start..i)
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                i = skip_ws(bytes, i);
                let mut value = String::new();
                if bytes.get(i) == Some(&b'=') {
                    i = skip_ws(bytes, i + 1);
                    match bytes.get(i) {
                        Some(&quote @ (b'"' | b'\'')) => {
                            i += 1;
                            let value_start = i;
                            while bytes.get(i).is_some_and(|b| *b != quote) {
                                i += 1;
                            }
                            value = decode_entities(html.get(value_start..i).unwrap_or_default());
                            i = (i + 1).min(bytes.len());
                        }
                        _ => {
                            let value_start = i;
                            while bytes
                                .get(i)
                                .is_some_and(|b| !b.is_ascii_whitespace() && *b != b'>')
                            {
                                i += 1;
                            }
                            // `<input type=text/>`: the slash is the
                            // self-closing marker, not value text.
                            let mut value_end = i;
                            if html.get(value_start..i).is_some_and(|v| {
                                v.len() > 1 && v.ends_with('/') && !v.starts_with('/')
                            }) && bytes.get(i) == Some(&b'>')
                            {
                                value_end = i - 1;
                                self_closing = true;
                            }
                            value = decode_entities(
                                html.get(value_start..value_end).unwrap_or_default(),
                            );
                        }
                    }
                }
                // First occurrence wins, as in browsers. The
                // stored list is capped: a tag with tens of
                // thousands of attributes would otherwise make
                // the duplicate check quadratic (parser DoS on a
                // hostile/broken page). Attributes past the cap
                // are still scanned past, just not stored — a
                // control whose name/type/action sits that deep
                // is drift and discovery refuses it, fail-closed.
                if attrs.len() < MAX_ATTRS_PER_TAG && !attrs.iter().any(|(n, _)| *n == attr_name) {
                    attrs.push((attr_name, value));
                }
            }
        }
    }
    Some(ParsedTag {
        event: Event::StartTag {
            name,
            attrs,
            self_closing,
        },
        end: i,
    })
}

fn skip_ws(bytes: &[u8], mut i: usize) -> usize {
    while bytes.get(i).is_some_and(|b| b.is_ascii_whitespace()) {
        i += 1;
    }
    i
}

/// Find a raw-text close tag (`</script`, …). The name must be
/// followed by whitespace, `/`, `>` or end of input: `</scriptx>`
/// inside a script is script text, not a close tag, and must not
/// let the rest of the script be scanned as markup.
fn find_raw_text_close(haystack: &str, from: usize, needle: &str) -> Option<usize> {
    let hay = haystack.get(from..)?.as_bytes();
    let needle = needle.as_bytes();
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    hay.windows(needle.len())
        .enumerate()
        .find(|(pos, window)| {
            window.eq_ignore_ascii_case(needle)
                && hay
                    .get(pos + needle.len())
                    .is_none_or(|b| b.is_ascii_whitespace() || matches!(b, b'/' | b'>'))
        })
        .map(|(pos, _)| from + pos)
}

/// Decode the entities ERP pages actually use. Unknown entities are
/// left as written rather than guessed.
pub fn decode_entities(raw: &str) -> String {
    if !raw.contains('&') {
        return raw.to_string();
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(idx) = rest.find('&') {
        out.push_str(rest.get(..idx).unwrap_or_default());
        let after = rest.get(idx..).unwrap_or_default();
        let Some(semi) = after.find(';').filter(|s| *s <= 12) else {
            out.push('&');
            rest = after.get(1..).unwrap_or_default();
            continue;
        };
        let entity = after.get(1..semi).unwrap_or_default();
        let decoded: Option<char> = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "nbsp" => Some(' '),
            _ => entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| {
                    entity
                        .strip_prefix('#')
                        .and_then(|dec| dec.parse::<u32>().ok())
                })
                .and_then(|code| {
                    if code == 0 {
                        Some('\u{fffd}')
                    } else {
                        char::from_u32(code)
                    }
                }),
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = after.get(semi + 1..).unwrap_or_default();
            }
            None => {
                out.push('&');
                rest = after.get(1..).unwrap_or_default();
            }
        }
    }
    out.push_str(rest);
    out
}

/// Visible text of the page: text events joined, whitespace
/// collapsed. Used for login-outcome wording classification; the
/// result is never logged or echoed into errors wholesale.
pub fn visible_text(events: &[Event]) -> String {
    let mut out = String::new();
    for event in events {
        if let Event::Text(text) = event {
            if !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
            }
            out.push_str(text);
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Normalise a visible label for matching: trim, collapse internal
/// whitespace, lowercase. Exact-match-first matching lives in
/// `menu`; this is the normalised form.
pub fn normalise_label(label: &str) -> String {
    label
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_forms_inputs_and_anchors() {
        let html = r#"<!DOCTYPE html><html><body>
            <script>if (a<b) { document.write("<form>"); }</script>
            <form action="/login?next=/home&amp;x=1" method="post">
              <input type="hidden" name="tok" value="v1">
              <input name=user id="uid" placeholder="User ID">
              <input type='password' name='pwd'>
              <img src="/captcha.png" alt="captcha">
              <input type="text" name="cap">
            </form>
            <a href="/enc/abc">OD&nbsp;Apply</a>
        </body></html>"#;
        let events = scan(html);
        let forms: Vec<&Event> = events.iter().filter(|e| e.is_start("form")).collect();
        assert_eq!(forms.len(), 1, "script body must not yield a form");
        assert_eq!(forms[0].attr("action"), Some("/login?next=/home&x=1"));
        assert_eq!(forms[0].attr("method"), Some("post"));
        let inputs: Vec<&Event> = events.iter().filter(|e| e.is_start("input")).collect();
        assert_eq!(inputs.len(), 4);
        assert_eq!(inputs[1].attr("name"), Some("user"));
        assert_eq!(inputs[2].attr("type"), Some("password"));
        assert!(visible_text(&events).contains("OD Apply"));
    }

    #[test]
    fn raw_text_bodies_are_never_markup() {
        // Self-closing slash does not close a script in HTML, and
        // `</scriptx>` is script text: neither may expose the fake
        // form inside the script.
        for html in [
            r#"<script/><form action="/pay"></form></script><input name=real>"#,
            r#"<script>var s = "</scriptx><form action='/pay'>";</script><input name=real>"#,
        ] {
            let events = scan(html);
            assert_eq!(
                events.iter().filter(|e| e.is_start("form")).count(),
                0,
                "{html}"
            );
            assert_eq!(events.iter().filter(|e| e.is_start("input")).count(), 1);
        }
        // A textarea default that looks like markup stays text.
        let events = scan("<form><textarea name=remarks><input name=fake></textarea></form>");
        assert_eq!(events.iter().filter(|e| e.is_start("input")).count(), 0);
        assert!(visible_text(&events).contains("<input name=fake>"));
        // Abruptly closed comments do not swallow the page.
        let events = scan("<!--><input name=real><!---><input name=also>");
        assert_eq!(events.iter().filter(|e| e.is_start("input")).count(), 2);
    }

    #[test]
    fn stray_markup_is_text_not_tags() {
        let events = scan("a < b and <3 hearts <input name=x/>");
        assert_eq!(events.iter().filter(|e| e.is_start("input")).count(), 1);
        assert!(visible_text(&events).contains("a < b"));
    }
}
