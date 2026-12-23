//! Assignments count parser (dashboard widget). Recon verified a count
//! only; the detail behind it is unverified, so this page carries the
//! count and nothing invented.
//!
//! Real extraction is label-anchored on the dashboard widget: a visible
//! text node that is exactly the widget label (`Assignments`, also
//! `Total Assignments` / `Pending Assignments` / `Assignments Count`
//! and kin) anchors the count, which is read from the same node
//! (`Assignments: 0`, `Assignments (0)`, `0 Assignments`) or from the
//! nearest plain-integer text node inside the same widget container
//! (label heading + badge/count sibling, count above label, table
//! label/value cells). Container distance — not document order alone —
//! decides which number belongs to the widget, so a neighbouring
//! widget's figure (attendance %, notices) is never borrowed: when two
//! different counts are equally near the label, or two widget anchors
//! disagree, the count is unknown, never first-wins. The real dashboard
//! prints `0` for this widget (22 Dec 2026 check): a printed `0` is
//! data, while an absent, blank or conflicting count is unknown
//! (`None`, legitimately empty) — never silently zeroed, so the cache
//! guard decides what renders. A count printed in count position that
//! is not a plain decimal (sign, decimal point, exponent, grouping,
//! overflow) is layout drift, and a body with no Assignments label at
//! all (e.g. a session-expiry login bounce) is a failure, not an
//! empty page. Counts are never read from attributes, comments,
//! scripts/styles, or hidden/template markup — visible text only.
//!
//! Bodies carrying the mock marker still parse through the mock
//! fixture format (fallback for the fixture suite). The mock count
//! is read from the attribute's raw value, strictly: an
//! entity-encoded count (`&#51;`) is not a plain printed count —
//! decoding it would invent a number the page never printed,
//! exactly as the real label path refuses to. The shared mock
//! helper validates typed scalars on the raw value too (decoding
//! is for text/identity fields only), so this agrees with the
//! dashboard widget, which reads the same attribute through it.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{MAX_BODY_BYTES, has_mock_marker, require_mock_marker, short};
use crate::types::AssignmentsData;

pub const PAGE: &str = "assignments";

/// Deepest element nesting scanned; a real dashboard is far shallower,
/// and the cap keeps ancestor walks bounded on hostile markup.
const MAX_DEPTH: usize = 256;
/// Most elements / visible text nodes materialised from one body.
const MAX_ELEMENTS: usize = 1_000_000;
const MAX_TEXT_NODES: usize = 100_000;
/// A widget count sits within a few visible text nodes of its label.
const COUNT_WINDOW: usize = 16;
/// Largest container distance (element steps up from label and count
/// to their common ancestor, summed) at which a number still belongs
/// to the widget: heading+badge inside one card is 2, a header/body
/// split card is 4; the next widget over is further.
const MAX_CONTAINER_DISTANCE: usize = 4;
/// A malformed number only counts as the widget's printed count when
/// it sits this tightly beside the label (the badge position); a
/// decimal further away is some other widget's figure.
const MALFORMED_DISTANCE: usize = 2;
/// More label anchors than this is not a dashboard; read as ambiguous
/// rather than scanning unboundedly.
const MAX_ANCHORS: usize = 128;
/// Bare space-separated label/count in one node (`Assignments 0`,
/// `0 Assignments`) is only trusted for plausible counts, so a
/// heading like `Assignments 2026` is not read as a count. Separated
/// forms (`Assignments: 2026`, `Assignments (2026)`) are unambiguous
/// and carry any `u32`.
const MAX_BARE_COUNT: u32 = 999;

pub fn parse_assignments(html: &str, fetched_at_unix: u64) -> ErpResult<AssignmentsData> {
    if has_mock_marker(html) {
        require_mock_marker(PAGE, html)?;
        return Ok(AssignmentsData {
            count: mock_assignments_count(html)?,
            fetched_at_unix,
        });
    }
    Ok(AssignmentsData {
        count: parse_real_count(html)?,
        fetched_at_unix,
    })
}

/// The mock fixture count: `data-mock-assignments-count="…"` in its
/// exact `name="value"` form, read raw — never entity-decoded (see
/// module docs). Semantics otherwise mirror the shared mock page
/// attribute the dashboard reads: the attribute may sit on any
/// element, its name is case-insensitive, blank values are absent,
/// agreeing duplicates are one count, conflicting duplicates read
/// unknown, and an over-cap or unterminated value reads unknown
/// rather than partial truth. A non-blank value that is not a plain
/// decimal count is layout drift, however count-shaped an entity
/// decoding of it would look. The needle as text — comment, script,
/// another attribute's quoted value, closing-tag junk — is not an
/// attribute and neither supplies nor vetoes a count.
fn mock_assignments_count(html: &str) -> ErpResult<Option<u32>> {
    /// Mirror of the shared mock helper's attribute-value cap.
    const MAX_VALUE_BYTES: usize = 64 * 1024;

    let bytes = html.as_bytes();
    let mut values: Vec<&str> = Vec::new();
    let mut pos = 0usize;
    while pos < bytes.len() {
        if bytes.get(pos) != Some(&b'<') || !starts_markup(bytes, pos) {
            pos += 1;
            continue;
        }
        if starts_with_ci(bytes, pos, "<!--") {
            pos = comment_end(bytes, pos);
            continue;
        }
        if starts_with_ci(bytes, pos, "<![CDATA[") {
            pos = find_subslice(bytes, pos + 9, b"]]>").map_or(bytes.len(), |end| end + 3);
            continue;
        }
        // Declarations, processing instructions and closing tags
        // carry no attributes.
        if matches!(bytes.get(pos + 1), Some(b'!' | b'?' | b'/')) {
            pos = tag_end(bytes, pos).map_or(bytes.len(), |end| end + 1);
            continue;
        }
        let end = tag_end(bytes, pos).map_or(bytes.len(), |end| end + 1);
        let inner_end = end.saturating_sub(usize::from(bytes.get(end - 1) == Some(&b'>')));
        let inner = html.get(pos + 1..inner_end).unwrap_or("");
        let name = tag_name(inner);
        if !collect_mock_count_values(inner, name.len(), MAX_VALUE_BYTES, &mut values) {
            // Over-cap or unterminated exact-form value: unknown,
            // exactly as the shared helper reads it.
            return Ok(None);
        }
        if name.eq_ignore_ascii_case("plaintext") {
            break;
        }
        pos = if is_mock_raw_text_element(name) {
            raw_text_end(bytes, end, name)
        } else {
            end
        };
    }

    let mut agreed: Option<u32> = None;
    let mut conflict = false;
    for raw in values {
        let text = raw.trim();
        if text.is_empty() {
            continue;
        }
        // The value itself is never echoed: layout errors are
        // displayed/logged, and a drifted cell may be huge or carry
        // raw control characters.
        let value = parse_plain_count(text)
            .ok_or_else(|| layout("data-mock-assignments-count is not a count"))?;
        match agreed {
            None => agreed = Some(value),
            Some(previous) if previous != value => conflict = true,
            Some(_) => {}
        }
    }
    Ok(if conflict { None } else { agreed })
}

/// Raw-text elements for the mock scan: the shared mock helper's
/// list, so the two payloads see the same attributes. (The real
/// scan additionally hides `template`/`noscript` content, which is
/// not visible widget text; the mock format has no such notion.)
fn is_mock_raw_text_element(name: &str) -> bool {
    [
        "script", "style", "textarea", "title", "xmp", "iframe", "noembed", "noframes",
    ]
    .iter()
    .any(|raw| name.eq_ignore_ascii_case(raw))
}

/// Collect the raw values of exact-form
/// `data-mock-assignments-count="…"` attributes in one opening tag's
/// inner text (starting after the tag name at `index`). Attributes
/// are tokenised, never substring-searched, so the needle inside
/// another attribute's value is text; non-exact forms of the
/// attribute itself (single-quoted, unquoted, spaces around `=`)
/// are not the mock format and are ignored, as the shared helper
/// ignores them. Returns `false` when an exact-form value is
/// over-cap or unterminated — the caller reads the count unknown.
fn collect_mock_count_values<'a>(
    inner: &'a str,
    mut index: usize,
    max_value_bytes: usize,
    values: &mut Vec<&'a str>,
) -> bool {
    const ATTR: &str = "data-mock-assignments-count";
    let bytes = inner.as_bytes();
    let is_ws = |byte: u8| matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0c);
    while index < bytes.len() {
        while bytes
            .get(index)
            .is_some_and(|byte| is_ws(*byte) || *byte == b'/')
        {
            index += 1;
        }
        if index >= bytes.len() {
            break;
        }
        if bytes.get(index) == Some(&b'=') {
            // Stray '=' with no attribute name: skip it, keep scanning.
            index += 1;
            continue;
        }
        let name_start = index;
        while bytes
            .get(index)
            .is_some_and(|byte| !is_ws(*byte) && *byte != b'=' && *byte != b'/')
        {
            index += 1;
        }
        let name = inner.get(name_start..index).unwrap_or_default();
        let name_end = index;
        while bytes.get(index).is_some_and(|byte| is_ws(*byte)) {
            index += 1;
        }
        if bytes.get(index) != Some(&b'=') {
            continue; // valueless attribute: absent, like a blank one
        }
        let eq_pos = index;
        index += 1;
        while bytes.get(index).is_some_and(|byte| is_ws(*byte)) {
            index += 1;
        }
        match bytes.get(index).copied() {
            Some(quote @ (b'"' | b'\'')) => {
                let value_start = index + 1;
                let tail = inner.get(value_start..).unwrap_or_default();
                let Some(value_len) = tail.find(quote as char) else {
                    // Unterminated quote swallows the rest of the
                    // tag. In exact form that is the shared
                    // helper's unknown; otherwise it is just junk
                    // after which no attribute can follow.
                    return !(name.eq_ignore_ascii_case(ATTR)
                        && eq_pos == name_end
                        && quote == b'"'
                        && value_start == eq_pos + 2);
                };
                let value = tail.get(..value_len).unwrap_or_default();
                index = value_start + value_len + 1;
                let exact = name.eq_ignore_ascii_case(ATTR)
                    && eq_pos == name_end
                    && quote == b'"'
                    && value_start == eq_pos + 2;
                if exact {
                    if value.len() > max_value_bytes {
                        return false;
                    }
                    values.push(value);
                }
            }
            Some(_) => {
                // Unquoted value runs to whitespace; the needle
                // inside one is this attribute's value, not an
                // attribute of its own.
                while bytes.get(index).is_some_and(|byte| !is_ws(*byte)) {
                    index += 1;
                }
            }
            None => {}
        }
    }
    true
}

/// What one visible text node can be, for widget purposes.
#[derive(Debug, Clone, PartialEq, Eq)]
enum NodeKind {
    /// Exactly the widget label; the count is a neighbouring node.
    Label,
    /// Label and count printed in one node.
    SameNodeCount(u32),
    /// A plain printed count on its own (`0`, `(0)`, `0 pending`).
    PlainCount(u32),
    /// Numeric-shaped but not a plain count (`-1`, `3.0`, overflow).
    /// Carries a bounded excerpt for the drift message.
    MalformedNumeric(String),
    /// Malformed count printed with the label in one node
    /// (`Assignments: -1`): unambiguously this widget's count gone
    /// wrong, so it is drift even beside a valid widget.
    MalformedLabelCount(String),
    /// Anything else: prose, other widgets' labels, dates, …
    Other,
}

#[derive(Debug)]
struct TextNode {
    kind: NodeKind,
    /// Innermost enclosing element, if any.
    parent: Option<u32>,
}

#[derive(Debug)]
struct Element<'a> {
    parent: Option<u32>,
    name: &'a str,
}

fn layout(detail: impl Into<String>) -> ErpError {
    ErpError::layout(PAGE, detail)
}

fn parse_real_count(html: &str) -> ErpResult<Option<u32>> {
    if html.len() > MAX_BODY_BYTES {
        return Err(layout(format!(
            "body exceeds {MAX_BODY_BYTES} byte parser cap"
        )));
    }
    let (elements, nodes) = scan_visible_text(html)?;

    let anchors: Vec<usize> = nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| {
            matches!(
                node.kind,
                NodeKind::Label | NodeKind::SameNodeCount(_) | NodeKind::MalformedLabelCount(_)
            )
        })
        .map(|(index, _)| index)
        .collect();
    if anchors.is_empty() {
        return Err(layout(
            "no Assignments widget label in body (layout drift or login bounce)",
        ));
    }
    if anchors.len() > MAX_ANCHORS {
        return Ok(None);
    }

    let mut agreed: Option<u32> = None;
    let mut conflict = false;
    for &anchor in &anchors {
        match anchor_outcome(&elements, &nodes, anchor)? {
            AnchorOutcome::Count(value) => match agreed {
                None => agreed = Some(value),
                Some(previous) if previous != value => conflict = true,
                Some(_) => {}
            },
            AnchorOutcome::Conflict => conflict = true,
            AnchorOutcome::Unknown => {}
        }
    }
    Ok(if conflict { None } else { agreed })
}

enum AnchorOutcome {
    Count(u32),
    /// Equally near counts disagree; never first-wins.
    Conflict,
    /// Label present, no count printed beside it.
    Unknown,
}

fn anchor_outcome(
    elements: &[Element<'_>],
    nodes: &[TextNode],
    anchor: usize,
) -> ErpResult<AnchorOutcome> {
    let Some(anchor_node) = nodes.get(anchor) else {
        return Ok(AnchorOutcome::Unknown);
    };
    if let NodeKind::SameNodeCount(value) = anchor_node.kind {
        return Ok(AnchorOutcome::Count(value));
    }
    if let NodeKind::MalformedLabelCount(excerpt) = &anchor_node.kind {
        return Err(layout(format!(
            "Assignments count is not a plain count: {excerpt:?}"
        )));
    }
    let label_ancestors = ancestors(elements, anchor_node.parent);
    let start = anchor.saturating_sub(COUNT_WINDOW);
    let end = (anchor + COUNT_WINDOW + 1).min(nodes.len());

    // Nearest plain count by container distance; distinct values tied
    // at that distance are a conflict, not a coin flip.
    let mut best: Option<(usize, u32)> = None;
    let mut tied_conflict = false;
    let mut malformed_near: Option<(usize, &str)> = None;
    for (index, node) in nodes.iter().enumerate().take(end).skip(start) {
        if index == anchor {
            continue;
        }
        let distance = container_distance(&label_ancestors, &ancestors(elements, node.parent));
        match &node.kind {
            NodeKind::PlainCount(value) if distance <= MAX_CONTAINER_DISTANCE => match best {
                None => {
                    best = Some((distance, *value));
                    tied_conflict = false;
                }
                Some((best_distance, _)) if distance < best_distance => {
                    best = Some((distance, *value));
                    tied_conflict = false;
                }
                Some((best_distance, best_value))
                    if distance == best_distance && *value != best_value =>
                {
                    tied_conflict = true;
                }
                Some(_) => {}
            },
            NodeKind::MalformedNumeric(excerpt)
                if distance <= MALFORMED_DISTANCE
                    && malformed_near.is_none_or(|(near, _)| distance < near) =>
            {
                malformed_near = Some((distance, excerpt));
            }
            _ => {}
        }
    }

    // A malformed number in the badge position is the printed count
    // gone wrong — drift, unless a plain count sits strictly nearer
    // (then the malformed figure belongs to something else).
    if let Some((malformed_distance, excerpt)) = malformed_near
        && best.is_none_or(|(best_distance, _)| malformed_distance <= best_distance)
    {
        return Err(layout(format!(
            "Assignments count is not a plain count: {excerpt:?}"
        )));
    }
    Ok(match best {
        None => AnchorOutcome::Unknown,
        Some(_) if tied_conflict => AnchorOutcome::Conflict,
        Some((_, value)) => AnchorOutcome::Count(value),
    })
}

/// Element ids enclosing a node, outermost first.
fn ancestors(elements: &[Element<'_>], mut current: Option<u32>) -> Vec<u32> {
    let mut chain = Vec::new();
    while let Some(id) = current {
        chain.push(id);
        current = elements.get(id as usize).and_then(|element| element.parent);
    }
    chain.reverse();
    chain
}

/// Element steps from label and candidate up to their common ancestor.
fn container_distance(label: &[u32], candidate: &[u32]) -> usize {
    let common = label
        .iter()
        .zip(candidate.iter())
        .take_while(|(left, right)| left == right)
        .count();
    (label.len() - common) + (candidate.len() - common)
}

// ---------------------------------------------------------------------
// Visible-text scanning: a small tag scanner, not a DOM. It records
// each visible text node's classification and enclosing element so
// container distance can be measured; attributes are never read for
// values (only for hidden-ness), and comment/script/style/template/
// hidden text never becomes a node.
// ---------------------------------------------------------------------

fn scan_visible_text(html: &str) -> ErpResult<(Vec<Element<'_>>, Vec<TextNode>)> {
    let bytes = html.as_bytes();
    let mut elements: Vec<Element<'_>> = Vec::new();
    let mut nodes: Vec<TextNode> = Vec::new();
    let mut stack: Vec<u32> = Vec::new();
    let mut hidden_depth: usize = 0;
    let mut hidden_stack: Vec<bool> = Vec::new();
    let mut pos = 0usize;
    let mut text_start = 0usize;

    while pos < bytes.len() {
        if bytes.get(pos) != Some(&b'<') || !starts_markup(bytes, pos) {
            pos += 1;
            continue;
        }
        // Flush the text before this markup.
        push_text_node(
            html.get(text_start..pos).unwrap_or(""),
            stack.last().copied(),
            hidden_depth,
            &mut nodes,
        )?;

        if starts_with_ci(bytes, pos, "<!--") {
            pos = comment_end(bytes, pos);
        } else if starts_with_ci(bytes, pos, "<![CDATA[") {
            pos = find_subslice(bytes, pos + 9, b"]]>").map_or(bytes.len(), |end| end + 3);
        } else if bytes.get(pos + 1) == Some(&b'!') || bytes.get(pos + 1) == Some(&b'?') {
            pos = tag_end(bytes, pos).map_or(bytes.len(), |end| end + 1);
        } else if bytes.get(pos + 1) == Some(&b'/') {
            let end = tag_end(bytes, pos).map_or(bytes.len(), |end| end + 1);
            let name = tag_name(html.get(pos + 2..end).unwrap_or(""));
            close_element(
                name,
                &elements,
                &mut stack,
                &mut hidden_stack,
                &mut hidden_depth,
            );
            pos = end;
        } else {
            let end = tag_end(bytes, pos).map_or(bytes.len(), |end| end + 1);
            let inner_end =
                end.saturating_sub(usize::from(bytes.get(end.wrapping_sub(1)) == Some(&b'>')));
            let inner = html.get(pos + 1..inner_end).unwrap_or("");
            let name = tag_name(inner);
            if is_raw_text_element(name) {
                pos = raw_text_end(bytes, end, name);
            } else {
                if !is_void_element(name) {
                    if stack.len() >= MAX_DEPTH {
                        return Err(layout("element nesting exceeds parser cap"));
                    }
                    if elements.len() >= MAX_ELEMENTS {
                        return Err(layout("element count exceeds parser cap"));
                    }
                    pop_implied(
                        name,
                        &elements,
                        &mut stack,
                        &mut hidden_stack,
                        &mut hidden_depth,
                    );
                    let id = elements.len() as u32;
                    elements.push(Element {
                        parent: stack.last().copied(),
                        name,
                    });
                    let hidden = tag_is_hidden(inner);
                    if hidden {
                        hidden_depth += 1;
                    }
                    stack.push(id);
                    hidden_stack.push(hidden);
                }
                pos = end;
            }
        }
        text_start = pos;
    }
    push_text_node(
        html.get(text_start..).unwrap_or(""),
        stack.last().copied(),
        hidden_depth,
        &mut nodes,
    )?;
    Ok((elements, nodes))
}

fn push_text_node(
    raw: &str,
    parent: Option<u32>,
    hidden_depth: usize,
    nodes: &mut Vec<TextNode>,
) -> ErpResult<()> {
    if hidden_depth > 0 {
        return Ok(());
    }
    let normalized = normalize_text(raw);
    if normalized.is_empty() {
        return Ok(());
    }
    if nodes.len() >= MAX_TEXT_NODES {
        return Err(layout("text node count exceeds parser cap"));
    }
    nodes.push(TextNode {
        kind: classify(&normalized),
        parent,
    });
    Ok(())
}

/// `<` opens markup only before a letter, `/`, `!` or `?`; otherwise
/// it is literal text (`a < b`).
fn starts_markup(bytes: &[u8], pos: usize) -> bool {
    matches!(bytes.get(pos + 1), Some(byte) if byte.is_ascii_alphabetic() || matches!(byte, b'/' | b'!' | b'?'))
}

fn starts_with_ci(bytes: &[u8], pos: usize, needle: &str) -> bool {
    bytes
        .get(pos..pos + needle.len())
        .is_some_and(|slice| slice.eq_ignore_ascii_case(needle.as_bytes()))
}

fn find_subslice(bytes: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || from >= bytes.len() {
        return None;
    }
    bytes
        .get(from..)?
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|offset| from + offset)
}

/// Offset just past a comment starting at `pos` (`<!--`). Handles the
/// abrupt closings `<!-->`, `<!--->` and `--!>` as HTML does.
fn comment_end(bytes: &[u8], pos: usize) -> usize {
    let rest = bytes.get(pos..).unwrap_or(&[]);
    if rest.starts_with(b"<!-->") {
        return pos + 5;
    }
    if rest.starts_with(b"<!--->") {
        return pos + 6;
    }
    let normal = find_subslice(bytes, pos + 4, b"-->").map(|end| end + 3);
    let bang = find_subslice(bytes, pos + 4, b"--!>").map(|end| end + 4);
    match (normal, bang) {
        (Some(a), Some(b)) => a.min(b),
        (Some(a), None) => a,
        (None, Some(b)) => b,
        (None, None) => bytes.len(),
    }
}

/// Index of the `>` closing the tag at `pos`, skipping quoted values.
fn tag_end(bytes: &[u8], pos: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    let mut index = pos + 1;
    while index < bytes.len() {
        match (quote, bytes.get(index).copied()) {
            (Some(open), Some(byte)) if byte == open => quote = None,
            (None, Some(byte @ (b'"' | b'\''))) => quote = Some(byte),
            (None, Some(b'>')) => return Some(index),
            _ => {}
        }
        index += 1;
    }
    None
}

/// The tag name at the start of a tag's inner text (no `<`/`>`).
fn tag_name(inner: &str) -> &str {
    let inner = inner.trim_start();
    let end = inner
        .find(|ch: char| ch.is_whitespace() || ch == '/' || ch == '>')
        .unwrap_or(inner.len());
    inner.get(..end).unwrap_or(inner)
}

fn is_void_element(name: &str) -> bool {
    [
        "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param",
        "source", "track", "wbr",
    ]
    .iter()
    .any(|void| name.eq_ignore_ascii_case(void))
}

/// Elements whose content is not visible widget text.
fn is_raw_text_element(name: &str) -> bool {
    [
        "script", "style", "textarea", "title", "template", "noscript", "xmp", "iframe", "noembed",
        "noframes",
    ]
    .iter()
    .any(|raw| name.eq_ignore_ascii_case(raw))
}

/// Offset just past `</name …>` for a raw-text element opened before
/// `from`; the rest of the body when it never closes.
fn raw_text_end(bytes: &[u8], from: usize, name: &str) -> usize {
    let mut search = from;
    while let Some(found) = find_subslice(bytes, search, b"</") {
        let name_start = found + 2;
        if starts_with_ci(bytes, name_start, name)
            && bytes.get(name_start + name.len()).is_none_or(|byte| {
                matches!(byte, b'>' | b'/' | b' ' | b'\t' | b'\n' | b'\r' | 0x0c)
            })
        {
            return tag_end(bytes, found).map_or(bytes.len(), |end| end + 1);
        }
        search = found + 2;
    }
    bytes.len()
}

fn close_element(
    name: &str,
    elements: &[Element<'_>],
    stack: &mut Vec<u32>,
    hidden_stack: &mut Vec<bool>,
    hidden_depth: &mut usize,
) {
    if name.is_empty() || is_void_element(name) {
        return;
    }
    if let Some(position) = stack.iter().rposition(|id| {
        elements
            .get(*id as usize)
            .is_some_and(|element| element.name.eq_ignore_ascii_case(name))
    }) {
        while stack.len() > position {
            stack.pop();
            if hidden_stack.pop() == Some(true) {
                *hidden_depth = hidden_depth.saturating_sub(1);
            }
        }
    }
}

/// Pop elements the new tag implicitly closes (`<td>` after `<td>`,
/// `<li>` after `<li>`, …) so sibling cells/items measure as siblings
/// even when the ERP omits end tags.
fn pop_implied(
    name: &str,
    elements: &[Element<'_>],
    stack: &mut Vec<u32>,
    hidden_stack: &mut Vec<bool>,
    hidden_depth: &mut usize,
) {
    let closes: &[&str] = if name.eq_ignore_ascii_case("td") || name.eq_ignore_ascii_case("th") {
        &["td", "th"]
    } else if name.eq_ignore_ascii_case("tr") {
        &["td", "th", "tr"]
    } else if name.eq_ignore_ascii_case("li") {
        &["p", "li"]
    } else if name.eq_ignore_ascii_case("p") {
        &["p"]
    } else if name.eq_ignore_ascii_case("option") {
        &["option"]
    } else if name.eq_ignore_ascii_case("dt") || name.eq_ignore_ascii_case("dd") {
        &["dt", "dd"]
    } else if name.eq_ignore_ascii_case("body") {
        &["head"]
    } else {
        &[]
    };
    while let Some(top) = stack.last() {
        let Some(top_name) = elements.get(*top as usize).map(|element| element.name) else {
            break;
        };
        if !closes
            .iter()
            .any(|closed| top_name.eq_ignore_ascii_case(closed))
        {
            break;
        }
        stack.pop();
        if hidden_stack.pop() == Some(true) {
            *hidden_depth = hidden_depth.saturating_sub(1);
        }
    }
}

/// `hidden` attribute/class token, `aria-hidden="true"`, or inline
/// `display:none` / `visibility:hidden`. Attribute values are only
/// inspected for hidden-ness, never read as data.
fn tag_is_hidden(inner: &str) -> bool {
    // Proper attribute parse: `hidden`/`display:none` spelled
    // inside another attribute's value (`title="hidden"`) is not
    // hiding, and must not suppress a visible widget.
    let bytes = inner.as_bytes();
    let mut index = 0;
    // Skip the tag name.
    while bytes
        .get(index)
        .is_some_and(|b| !b.is_ascii_whitespace() && *b != b'/')
    {
        index += 1;
    }
    while index < bytes.len() {
        while bytes
            .get(index)
            .is_some_and(|b| b.is_ascii_whitespace() || *b == b'/')
        {
            index += 1;
        }
        if index >= bytes.len() {
            break;
        }
        let name_start = index;
        while bytes
            .get(index)
            .is_some_and(|b| !b.is_ascii_whitespace() && *b != b'=' && *b != b'/')
        {
            index += 1;
        }
        let name = inner.get(name_start..index).unwrap_or_default();
        while bytes.get(index).is_some_and(|b| b.is_ascii_whitespace()) {
            index += 1;
        }
        let mut value = "";
        if bytes.get(index) == Some(&b'=') {
            index += 1;
            while bytes.get(index).is_some_and(|b| b.is_ascii_whitespace()) {
                index += 1;
            }
            match bytes.get(index) {
                Some(quote @ (b'"' | b'\'')) => {
                    let start = index + 1;
                    let tail = inner.get(start..).unwrap_or_default();
                    let end = tail.find(*quote as char).unwrap_or(tail.len());
                    value = tail.get(..end).unwrap_or_default();
                    index = start + end + 1;
                }
                Some(_) => {
                    let start = index;
                    while bytes.get(index).is_some_and(|b| !b.is_ascii_whitespace()) {
                        index += 1;
                    }
                    value = inner.get(start..index).unwrap_or_default();
                }
                None => {}
            }
        }
        if name.eq_ignore_ascii_case("hidden") {
            return true;
        }
        if name.eq_ignore_ascii_case("aria-hidden") && value.trim().eq_ignore_ascii_case("true") {
            return true;
        }
        if name.eq_ignore_ascii_case("style") {
            let squashed: String = value
                .chars()
                .filter(|c| !c.is_whitespace())
                .map(|c| c.to_ascii_lowercase())
                .collect();
            if squashed.contains("display:none") || squashed.contains("visibility:hidden") {
                return true;
            }
        }
        if name.eq_ignore_ascii_case("class")
            && value.split_whitespace().any(|token| {
                matches!(
                    token.to_ascii_lowercase().as_str(),
                    "hidden" | "d-none" | "sr-only" | "visually-hidden"
                )
            })
        {
            return true;
        }
    }
    false
}

// ---------------------------------------------------------------------
// Text classification
// ---------------------------------------------------------------------

/// Collapse whitespace (including `&nbsp;` prints) to single spaces
/// and trim. Other entities are left as printed: an entity-encoded
/// digit is not a plain printed count.
fn normalize_text(raw: &str) -> String {
    let mut normalized = String::with_capacity(raw.len().min(1024));
    let mut rest = raw;
    let mut pending_space = false;
    while !rest.is_empty() {
        if let Some(stripped) = strip_nbsp_entity(rest) {
            pending_space = !normalized.is_empty();
            rest = stripped;
            continue;
        }
        let mut chars = rest.chars();
        let Some(ch) = chars.next() else {
            break;
        };
        rest = chars.as_str();
        if ch.is_whitespace() {
            pending_space = !normalized.is_empty();
        } else {
            if pending_space {
                normalized.push(' ');
                pending_space = false;
            }
            normalized.push(ch);
        }
    }
    normalized
}

fn strip_nbsp_entity(text: &str) -> Option<&str> {
    for entity in ["&nbsp;", "&#160;", "&#xa0;", "&#xA0;"] {
        if text
            .get(..entity.len())
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(entity))
        {
            return text.get(entity.len()..);
        }
    }
    None
}

/// Widget label phrases, longest first so `Assignments Count` wins
/// over its `Assignments` prefix.
const LABELS: [&str; 9] = [
    "assignments pending",
    "pending assignments",
    "assignments count",
    "assignment count",
    "total assignments",
    "assignments due",
    "due assignments",
    "assignments",
    "assignment",
];

fn classify(normalized: &str) -> NodeKind {
    // Icon/bullet decoration around the printed text is not part of
    // it; parentheses and a leading sign are (count shapes).
    let text = normalized
        .trim_start_matches(|ch: char| !ch.is_alphanumeric() && !matches!(ch, '(' | '-' | '+'))
        .trim_end_matches(|ch: char| !ch.is_alphanumeric() && ch != ')');
    if text.is_empty() || text.len() > 128 {
        // A huge all-digit node in count position is still a printed
        // count gone wrong (overflow), not prose.
        return if is_malformed_numeric(text) {
            NodeKind::MalformedNumeric(short(text))
        } else {
            NodeKind::Other
        };
    }

    for label in LABELS {
        if text.eq_ignore_ascii_case(label) {
            return NodeKind::Label;
        }
        if let Some(rest) = strip_label_prefix(text, label) {
            return classify_label_rest(rest);
        }
    }
    // Count-first in one node: `0 Assignments`.
    if let Some((token, rest)) = text.split_once(' ')
        && LABELS.iter().any(|label| rest.eq_ignore_ascii_case(label))
    {
        return match parse_plain_count(token) {
            Some(value) if value <= MAX_BARE_COUNT => NodeKind::SameNodeCount(value),
            Some(_) => NodeKind::Other,
            None if is_malformed_numeric(token) => NodeKind::MalformedLabelCount(short(text)),
            None => NodeKind::Other,
        };
    }
    classify_count_node(text)
}

/// `text` after a leading label phrase, when the label ends at a word
/// boundary; `None` when the label is not a prefix.
fn strip_label_prefix<'a>(text: &'a str, label: &str) -> Option<&'a str> {
    let prefix = text.get(..label.len())?;
    if !prefix.eq_ignore_ascii_case(label) {
        return None;
    }
    let rest = text.get(label.len()..).unwrap_or("");
    if rest.chars().next().is_some_and(|ch| ch.is_alphanumeric()) {
        return None;
    }
    Some(rest)
}

/// What follows the label inside the same text node.
fn classify_label_rest(rest: &str) -> NodeKind {
    let rest = rest.trim();
    if rest.is_empty() {
        return NodeKind::Label;
    }
    // Parenthesised count: `Assignments (0)`.
    if let Some(inner) = rest.strip_prefix('(').and_then(|r| r.strip_suffix(')')) {
        return count_token_outcome(inner.trim());
    }
    // Separated count: `Assignments: 0`, `Assignments - 0`, … A dash
    // separator must be spaced (`- 0`): `Assignments -1` prints a
    // negative count, not a separator glued to `1`.
    if let Some(separated) = rest.strip_prefix([':', '=', '|', ',']).map(str::trim) {
        return count_token_outcome(separated);
    }
    if let Some(separated) = rest
        .strip_prefix(['-', '–', '—'])
        .filter(|after_dash| after_dash.starts_with(char::is_whitespace))
        .map(str::trim)
    {
        return count_token_outcome(separated);
    }
    if rest.starts_with(['-', '+']) {
        return count_token_outcome(rest);
    }
    // Bare count: `Assignments 0` (plausible counts only, see
    // MAX_BARE_COUNT); anything else after the label is prose or a
    // status heading, not an anchor.
    match parse_plain_count(rest) {
        Some(value) if value <= MAX_BARE_COUNT => NodeKind::SameNodeCount(value),
        _ => NodeKind::Other,
    }
}

/// A token printed in count position after the label. A word there
/// (`Assignments: Pending`) is a status, not a count claim, and does
/// not anchor.
fn count_token_outcome(token: &str) -> NodeKind {
    if token.is_empty() {
        return NodeKind::Other;
    }
    // `Assignments: 0 pending` — the same count-plus-word shape
    // `classify_count_node` accepts standalone; rejecting it here
    // left a printed count unanchored (layout error) purely
    // because the label shared its node.
    if let Some((head, word)) = token.split_once(' ') {
        if word.eq_ignore_ascii_case("pending") || word.eq_ignore_ascii_case("due") {
            return count_token_outcome(head);
        }
        return NodeKind::Other;
    }
    if is_absent_token(token) {
        // `Assignments: -` / `Assignments: None` prints no count;
        // unknown, never invented as zero.
        return NodeKind::Label;
    }
    match parse_plain_count(token) {
        Some(value) => NodeKind::SameNodeCount(value),
        None if is_malformed_numeric(token) => NodeKind::MalformedLabelCount(short(token)),
        None => NodeKind::Other,
    }
}

/// A standalone count node: `0`, `(0)`, `0 pending`, `0 due`.
fn classify_count_node(text: &str) -> NodeKind {
    if let Some(inner) = text.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
        return match parse_plain_count(inner.trim()) {
            Some(value) => NodeKind::PlainCount(value),
            None if is_malformed_numeric(inner.trim()) => NodeKind::MalformedNumeric(short(text)),
            None => NodeKind::Other,
        };
    }
    if let Some(value) = parse_plain_count(text) {
        return NodeKind::PlainCount(value);
    }
    if let Some((token, word)) = text.split_once(' ')
        && (word.eq_ignore_ascii_case("pending") || word.eq_ignore_ascii_case("due"))
    {
        return match parse_plain_count(token) {
            Some(value) => NodeKind::PlainCount(value),
            None if is_malformed_numeric(token) => NodeKind::MalformedNumeric(short(text)),
            None => NodeKind::Other,
        };
    }
    if is_malformed_numeric(text) {
        return NodeKind::MalformedNumeric(short(text));
    }
    NodeKind::Other
}

/// Plain decimal count: ASCII digits only, leading zeros fine,
/// overflow past `u32` is not a count.
fn parse_plain_count(token: &str) -> Option<u32> {
    if token.is_empty() || !token.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let mut value: u64 = 0;
    for byte in token.bytes() {
        value = value.checked_mul(10)?.checked_add(u64::from(byte - b'0'))?;
        if value > u64::from(u32::MAX) {
            return None;
        }
    }
    u32::try_from(value).ok()
}

fn is_absent_token(token: &str) -> bool {
    ["-", "–", "—", "nil", "none", "no", "n/a", "na"]
        .iter()
        .any(|absent| token.eq_ignore_ascii_case(absent))
}

/// Numeric-shaped but not a plain count: sign, decimal point,
/// grouping, exponent, hex, internal space, or non-ASCII digits.
/// Dates/times/percents (`22/12/2026`, `09:00`, `81.11%`) and
/// ordinals (`3rd`) are not this shape.
fn is_malformed_numeric(text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    if text.contains(' ') {
        // `3 0`: digit groups with nothing else.
        let mut parts = text.split(' ');
        return parts.clone().count() > 1
            && parts.all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()));
    }
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    if unsigned.len() > 2
        && (unsigned.starts_with("0x") || unsigned.starts_with("0X"))
        && unsigned
            .get(2..)
            .is_some_and(|rest| rest.bytes().all(|byte| byte.is_ascii_hexdigit()))
    {
        return true;
    }
    if unsigned.bytes().any(|byte| byte.is_ascii_digit())
        && unsigned
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'.' | b',' | b'e' | b'E' | b'_'))
        && !unsigned.bytes().all(|byte| byte.is_ascii_digit())
    {
        return true;
    }
    if text.starts_with(['+', '-'])
        && unsigned.bytes().all(|byte| byte.is_ascii_digit())
        && !unsigned.is_empty()
    {
        return true;
    }
    // Overflow: plain digits past u32.
    if text.bytes().all(|byte| byte.is_ascii_digit()) {
        return parse_plain_count(text).is_none();
    }
    // Non-ASCII digits only (fullwidth, Arabic-Indic, …).
    text.chars().all(|ch| ch.is_numeric())
}
