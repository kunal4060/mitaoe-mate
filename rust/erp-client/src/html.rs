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

#[derive(Debug, Clone, PartialEq, Eq)]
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
            i = html
                .get(i + 4..)
                .and_then(|rest| rest.find("-->"))
                .map_or(bytes.len(), |end| i + 4 + end + 3);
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
        let skip_body = matches!(tag.event, Event::StartTag { ref name, self_closing: false, .. }
            if name == "script" || name == "style");
        let tag_name = match &tag.event {
            Event::StartTag { name, .. } | Event::EndTag { name } => name.clone(),
            Event::Text(_) => String::new(),
        };
        events.push(tag.event);
        if skip_body {
            // Script/style bodies may contain '<' that is not markup
            // (and must never be read as a form or menu label).
            let closer = format!("</{tag_name}");
            i = find_case_insensitive(html, i, &closer).unwrap_or(bytes.len());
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
                            if html.get(value_start..i).is_some_and(|v| v.ends_with('/'))
                                && bytes.get(i) == Some(&b'>')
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
                // First occurrence wins, as in browsers.
                if !attrs.iter().any(|(n, _)| *n == attr_name) {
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

fn find_case_insensitive(haystack: &str, from: usize, needle: &str) -> Option<usize> {
    let hay = haystack.get(from..)?;
    let needle_lower = needle.to_ascii_lowercase();
    hay.as_bytes()
        .windows(needle.len())
        .position(|w| w.eq_ignore_ascii_case(needle_lower.as_bytes()))
        .map(|pos| from + pos)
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
                .and_then(char::from_u32),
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
    fn stray_markup_is_text_not_tags() {
        let events = scan("a < b and <3 hearts <input name=x/>");
        assert_eq!(events.iter().filter(|e| e.is_start("input")).count(), 1);
        assert!(visible_text(&events).contains("a < b"));
    }
}
