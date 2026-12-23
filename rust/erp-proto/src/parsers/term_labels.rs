//! Displayed / plain-summary term labels (live capture 18:13 IST,
//! 23 Dec 2026): Student Complete Detail is a single page whose
//! tab anchors are in-page fragments (`#tab_5` Course Registered,
//! `#tab_6` Attendance, `#tab_13` Internal Marks) with every pane
//! already in the DOM. Its persistent summary prints Semester as
//! plain text (`III`) and a Session combobox *displaying*
//! `DECEMBER 2026` while its options are only Please Select /
//! MAY 2026 / DECEMBER 2025 — the current value is not in the
//! options and nothing is `selected`. The attendance
//! Semester/Year combobox likewise displays `III` with options
//! Please Select / I / II only. Enumerating options (or waiting
//! for a `selected` one) therefore names no term; the displayed
//! text and the plain summary label/value are the print.
//!
//! This helper reads exactly those, as an optional label only —
//! the term is never a gate, and a conflicting print stays a
//! conflict (never first-wins, never a guess):
//!
//! - a summary label segment (`Semester`, `Current Semester`,
//!   `Semester/Year`, `Session`, …) immediately followed by an
//!   exact canonical value segment, with `<select>` bodies
//!   removed first so option text (past values) can neither
//!   supply nor block the displayed value beside the combobox;
//! - the same label and value in one segment (`Semester III`,
//!   `Session DECEMBER 2026`, colon optional);
//! - a combobox rendered/display element (Select2/Chosen/
//!   bootstrap-select style class or id) beside a `<select>`
//!   whose id/name names the term, or a `data-selected*` /
//!   `data-display*` attribute on that select, or a named
//!   input's exact canonical value.
//!
//! Only exact canonical values count: a roman semester
//! (`III`, `Sem III`) or a month-name + year session
//! (`DECEMBER 2026`). Table headers (`Semester` followed by
//! `Section`), radio labels (`Semester` / `Session`), past
//! options and placeholders supply nothing.

/// One displayed/summary term label: absent, one agreed
/// canonical value, or conflicting prints.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DisplayedTerm {
    Absent,
    Value(String),
    Conflict,
}

impl DisplayedTerm {
    fn merge(&mut self, value: String) {
        match self {
            DisplayedTerm::Absent => *self = DisplayedTerm::Value(value),
            DisplayedTerm::Value(existing) if *existing == value => {}
            DisplayedTerm::Value(_) => *self = DisplayedTerm::Conflict,
            DisplayedTerm::Conflict => {}
        }
    }
}

const ROMAN_SEMESTERS: [&str; 12] = [
    "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII",
];

const MONTHS: [&str; 12] = [
    "JANUARY",
    "FEBRUARY",
    "MARCH",
    "APRIL",
    "MAY",
    "JUNE",
    "JULY",
    "AUGUST",
    "SEPTEMBER",
    "OCTOBER",
    "NOVEMBER",
    "DECEMBER",
];

/// Exact canonical value for `key`, or `None`: the whole text
/// must be the value (`III` / `Sem III` / `DECEMBER 2026`),
/// never a sentence containing one.
fn exact_value(key: &str, text: &str) -> Option<String> {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let words: Vec<&str> = collapsed.split_whitespace().collect();
    if key == "semester" {
        let roman = match words.as_slice() {
            [only] => Some(*only),
            [prefix, value]
                if prefix
                    .trim_end_matches(['.', ':', '-'])
                    .eq_ignore_ascii_case("sem")
                    || prefix
                        .trim_end_matches(['.', ':', '-'])
                        .eq_ignore_ascii_case("semester") =>
            {
                Some(*value)
            }
            _ => None,
        }?;
        ROMAN_SEMESTERS
            .iter()
            .find(|want| roman.eq_ignore_ascii_case(want))
            .map(|want| (*want).to_string())
    } else {
        match words.as_slice() {
            [month, year]
                if MONTHS.iter().any(|want| month.eq_ignore_ascii_case(want))
                    && year.len() == 4
                    && year.bytes().all(|b| b.is_ascii_digit()) =>
            {
                Some(format!("{} {year}", month.to_ascii_uppercase()))
            }
            _ => None,
        }
    }
}

fn is_label(key: &str, segment: &str) -> bool {
    let label = segment
        .trim()
        .trim_end_matches([':', '=', '*'])
        .trim()
        .to_ascii_lowercase();
    let label = label.split_whitespace().collect::<Vec<_>>().join(" ");
    if key == "semester" {
        matches!(
            label.as_str(),
            "semester" | "current semester" | "semester/year" | "semester / year"
        )
    } else {
        matches!(label.as_str(), "session" | "current session")
    }
}

/// Remove comments and raw-text element bodies (script/style/…)
/// so lookalike text there supplies nothing. Tag structure is
/// kept for the combobox scans.
fn strip_raw_text(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let mut out = String::with_capacity(html.len());
    let mut i = 0;
    while i < html.len() {
        if lower.get(i..).is_some_and(|tail| tail.starts_with("<!--")) {
            match lower.get(i + 4..).and_then(|tail| tail.find("-->")) {
                Some(end) => i += 4 + end + 3,
                None => break,
            }
            continue;
        }
        let raw = [
            "script", "style", "template", "noscript", "textarea", "title",
        ]
        .iter()
        .find(|tag| {
            lower
                .get(i..)
                .is_some_and(|tail| tail.starts_with(&format!("<{tag}")))
                && lower
                    .as_bytes()
                    .get(i + 1 + tag.len())
                    .is_some_and(|b| !b.is_ascii_alphanumeric() && *b != b'-')
        });
        if let Some(tag) = raw {
            let close = format!("</{tag}");
            match lower.get(i..).and_then(|tail| tail.find(&close)) {
                Some(end) => {
                    let after = i + end;
                    i = lower
                        .get(after..)
                        .and_then(|tail| tail.find('>'))
                        .map_or(html.len(), |gt| after + gt + 1);
                }
                None => break,
            }
            out.push('|');
            continue;
        }
        match html.get(i..).and_then(|tail| tail.chars().next()) {
            Some(ch) => {
                out.push(ch);
                i += ch.len_utf8();
            }
            None => break,
        }
    }
    out
}

/// Printed text segments: tags become `|` boundaries, `<select>`
/// bodies are dropped whole (their options are past/placeholder
/// values, never the displayed current one), entities for
/// spacing/ampersand decoded.
fn segments(html: &str) -> Vec<String> {
    let lower = html.to_ascii_lowercase();
    let mut text = String::with_capacity(html.len());
    let mut i = 0;
    while i < html.len() {
        if lower
            .get(i..)
            .is_some_and(|tail| tail.starts_with("<select"))
            && lower
                .as_bytes()
                .get(i + "<select".len())
                .is_some_and(|b| !b.is_ascii_alphanumeric() && *b != b'-')
        {
            // Skip to just past </select>; the displayed element
            // beside the combobox stays as its own segment.
            match lower.get(i..).and_then(|tail| tail.find("</select")) {
                Some(end) => {
                    let after = i + end;
                    i = lower
                        .get(after..)
                        .and_then(|tail| tail.find('>'))
                        .map_or(html.len(), |gt| after + gt + 1);
                }
                None => break,
            }
            text.push('|');
            continue;
        }
        if html.as_bytes().get(i) == Some(&b'<') {
            // One tag: quote-aware skip to its close.
            let mut quote: Option<u8> = None;
            let mut j = i + 1;
            while j < html.len() {
                match (quote, html.as_bytes().get(j)) {
                    (Some(q), Some(b)) if *b == q => quote = None,
                    (None, Some(b @ (b'"' | b'\''))) => quote = Some(*b),
                    (None, Some(b'>')) => break,
                    _ => {}
                }
                j += 1;
            }
            i = (j + 1).min(html.len());
            text.push('|');
            continue;
        }
        match html.get(i..).and_then(|tail| tail.chars().next()) {
            Some(ch) => {
                text.push(ch);
                i += ch.len_utf8();
            }
            None => break,
        }
    }
    text.replace("&nbsp;", " ")
        .replace("&#160;", " ")
        .replace("&amp;", "&")
        .split('|')
        .map(|segment| segment.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect()
}

/// Attribute value inside one tag's attribute text (quoted or
/// bare), entity-light: only exact canonical values are ever
/// accepted from it, so no decoding beyond spacing is needed.
fn attr_value(attrs: &str, name: &str) -> Option<String> {
    let lower = attrs.to_ascii_lowercase();
    let mut i = 0;
    while let Some(rel) = lower.get(i..).and_then(|tail| tail.find(name)) {
        let start = i + rel;
        let before_ok = start == 0
            || lower
                .as_bytes()
                .get(start - 1)
                .is_some_and(|b| b.is_ascii_whitespace() || *b == b'/');
        let rest = attrs.get(start + name.len()..).unwrap_or_default();
        let rest_trimmed = rest.trim_start();
        if before_ok && rest_trimmed.starts_with('=') {
            let value = rest_trimmed.get(1..).unwrap_or_default().trim_start();
            if let Some(quote) = value.chars().next().filter(|c| *c == '"' || *c == '\'') {
                let inner = value.get(quote.len_utf8()..).unwrap_or_default();
                return inner
                    .find(quote)
                    .map(|end| inner.get(..end).unwrap_or_default().to_string());
            }
            let end = value
                .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
                .unwrap_or(value.len());
            return Some(value.get(..end).unwrap_or_default().to_string());
        }
        i = start + name.len();
    }
    None
}

/// End of the tag starting at `start` (quote-aware), as the
/// index just past `>`.
fn tag_past(html: &str, start: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    let mut j = start + 1;
    while j < html.len() {
        match (quote, html.as_bytes().get(j)) {
            (Some(q), Some(b)) if *b == q => quote = None,
            (None, Some(b @ (b'"' | b'\''))) => quote = Some(*b),
            (None, Some(b'>')) => return Some(j + 1),
            _ => {}
        }
        j += 1;
    }
    None
}

/// Rendered/display elements in `window` whose class/id marks
/// them as a combobox's displayed text and whose whole text is
/// an exact canonical value.
fn rendered_values(window: &str, key: &str, found: &mut DisplayedTerm) {
    let lower = window.to_ascii_lowercase();
    let mut i = 0;
    while let Some(rel) = lower.get(i..).and_then(|tail| tail.find('<')) {
        let start = i + rel;
        let Some(past) = tag_past(window, start) else {
            break;
        };
        let tag = lower.get(start..past).unwrap_or_default();
        let marked = [
            "rendered",
            "selected",
            "display",
            "chosen-single",
            "filter-option",
            "combobox-value",
            "current-value",
        ]
        .iter()
        .any(|mark| tag.contains(mark));
        if marked && !tag.starts_with("</") {
            // The element's own text: up to the next tag.
            let rest = window.get(past..).unwrap_or_default();
            let end = rest.find('<').unwrap_or(rest.len());
            if let Some(value) = exact_value(key, rest.get(..end).unwrap_or_default()) {
                found.merge(value);
            }
        }
        i = past;
    }
}

/// The displayed/plain-summary term label for `key`
/// (`"semester"` or `"session"`) on this page, if it prints
/// one. See the module docs for the exact sources.
pub(crate) fn displayed_term(html: &str, key: &str) -> DisplayedTerm {
    let cleaned = strip_raw_text(html);
    let mut found = DisplayedTerm::Absent;

    // Summary label/value segments (select bodies removed, so
    // the displayed text beside a combobox is the segment right
    // after its label) and one-segment label+value prints.
    let segs = segments(&cleaned);
    for (index, segment) in segs.iter().enumerate() {
        if segment.is_empty() {
            continue;
        }
        // One segment: `Semester III`, `Session: DECEMBER 2026`.
        let words: Vec<&str> = segment.split_whitespace().collect();
        for split in 1..words.len().min(3) {
            let (label, value) = words.split_at(split);
            if is_label(key, &label.join(" "))
                && let Some(value) = exact_value(key, &value.join(" "))
            {
                found.merge(value);
            }
        }
        // Label segment, then the value segment (skipping only
        // blank/punctuation furniture between them).
        if is_label(key, segment) {
            for next in segs.iter().skip(index + 1).take(4) {
                if next.is_empty() || next.chars().all(|c| !c.is_alphanumeric()) {
                    continue;
                }
                if let Some(value) = exact_value(key, next) {
                    found.merge(value);
                }
                break;
            }
        }
    }

    // Combobox mechanics: a select naming the term, its
    // data-selected/display attributes, and rendered/display
    // elements in the window beside it (before or after, up to
    // the neighbouring select).
    let lower = cleaned.to_ascii_lowercase();
    let mut i = 0;
    while let Some(rel) = lower.get(i..).and_then(|tail| tail.find("<select")) {
        let start = i + rel;
        if lower
            .as_bytes()
            .get(start + "<select".len())
            .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'-')
        {
            i = start + "<select".len();
            continue;
        }
        let Some(open_past) = tag_past(&cleaned, start) else {
            break;
        };
        let close_start = lower
            .get(open_past..)
            .and_then(|tail| tail.find("</select"))
            .map_or(cleaned.len(), |end| open_past + end);
        let close_past = tag_past(&cleaned, close_start).unwrap_or(cleaned.len());
        let attrs = cleaned.get(start..open_past).unwrap_or_default();
        let identity = format!(
            "{} {}",
            attr_value(attrs, "id").unwrap_or_default(),
            attr_value(attrs, "name").unwrap_or_default()
        )
        .to_ascii_lowercase();
        if identity.contains(key) {
            for name in [
                "data-selected-text",
                "data-selected",
                "data-display-text",
                "data-display",
                "data-current",
                "data-value",
            ] {
                if let Some(raw) = attr_value(attrs, name)
                    && let Some(value) = exact_value(key, &raw)
                {
                    found.merge(value);
                }
            }
            // Windows beside the combobox, bounded by the
            // neighbouring selects so another control's display
            // cannot leak in.
            let before_from = lower
                .get(..start)
                .and_then(|head| head.rfind("</select"))
                .map_or(start.saturating_sub(1500), |prev| {
                    tag_past(&cleaned, prev).unwrap_or(prev)
                })
                .max(start.saturating_sub(1500));
            if let Some(window) = cleaned.get(before_from..start) {
                rendered_values(window, key, &mut found);
            }
            let after_to = lower
                .get(close_past..)
                .and_then(|tail| tail.find("<select"))
                .map_or(cleaned.len(), |next| close_past + next)
                .min(close_past + 1500);
            if let Some(window) = cleaned.get(close_past..after_to) {
                rendered_values(window, key, &mut found);
            }
        }
        i = close_past.max(start + 1);
    }

    // A named input carrying the displayed value (readonly
    // display fields): id/name names the term and the value is
    // exact canonical. Password inputs never count.
    let mut i = 0;
    while let Some(rel) = lower.get(i..).and_then(|tail| tail.find("<input")) {
        let start = i + rel;
        let Some(past) = tag_past(&cleaned, start) else {
            break;
        };
        let attrs = cleaned.get(start..past).unwrap_or_default();
        let identity = format!(
            "{} {}",
            attr_value(attrs, "id").unwrap_or_default(),
            attr_value(attrs, "name").unwrap_or_default()
        )
        .to_ascii_lowercase();
        let kind = attr_value(attrs, "type")
            .unwrap_or_default()
            .to_ascii_lowercase();
        // Text-like display fields only: radio/checkbox choices
        // (the Results pane's I/II radios name the semester too)
        // are options, never the displayed current value.
        if identity.contains(key)
            && matches!(kind.as_str(), "" | "text" | "search")
            && let Some(raw) = attr_value(attrs, "value")
            && let Some(value) = exact_value(key, &raw)
        {
            found.merge(value);
        }
        i = past;
    }

    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displayed_not_in_options_and_plain_summary() {
        // Live shape: summary Semester plain text, Session
        // combobox displaying DECEMBER 2026 with only past
        // options; attendance Semester/Year displaying III.
        let html = r#"<div><span>Semester</span><span>III</span></div>
        <div><span>Session</span>
        <select name="session"><option>Please Select</option>
        <option>MAY 2026</option><option>DECEMBER 2025</option></select>
        <span class="select2-selection__rendered">DECEMBER 2026</span></div>
        <span>Semester/Year</span>
        <select name="semesterYear"><option>Please Select</option>
        <option>I</option><option>II</option></select>
        <span class="select2-selection__rendered">III</span>"#;
        assert_eq!(
            displayed_term(html, "semester"),
            DisplayedTerm::Value("III".into())
        );
        assert_eq!(
            displayed_term(html, "session"),
            DisplayedTerm::Value("DECEMBER 2026".into())
        );
    }

    #[test]
    fn headers_radios_and_options_supply_nothing() {
        let html = r#"<table><tr><th>Semester</th><th>Section</th></tr>
        <tr><td>III</td><td>A</td></tr></table>
        <input type="radio" checked>Semester
        <input type="radio">Session
        <select name="session"><option>Please Select</option>
        <option>MAY 2026</option></select>"#;
        assert_eq!(displayed_term(html, "semester"), DisplayedTerm::Absent);
        assert_eq!(displayed_term(html, "session"), DisplayedTerm::Absent);
    }

    #[test]
    fn conflicting_displays_stay_a_conflict() {
        let html = "<div><span>Session</span><span>DECEMBER 2026</span></div>\
                    <div><span>Session</span><span>MAY 2026</span></div>";
        assert_eq!(displayed_term(html, "session"), DisplayedTerm::Conflict);
    }
}
