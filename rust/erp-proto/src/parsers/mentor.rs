//! Mentor-Mentee tab parser (last of the 11 Student Complete Detail
//! tabs on the real page, 22 Dec 2026 check; its populated columns
//! are not verified, so fields stay generic label/value sections and
//! the mentor's name is lifted only from a plainly labelled field —
//! never invented when absent).
//!
//! Real extraction anchors on the Mentor-Mentee tab itself, never on
//! class/id layout guesses: the visible tab label (`Mentor-Mentee`,
//! under any hyphen/spacing spelling) names the pane — through its
//! `href="#…"`, `data-target` or `aria-controls` reference when it
//! carries one, or as the pane's own heading when the fetch returns
//! just the tab fragment. Only label/value blocks inside that pane
//! are read, so the other Complete Detail tabs riding in the same
//! body (Personal Details, Fees Details, …) never leak into the
//! mentor cache. A fragment with no tab label at all is accepted
//! only when its label/value blocks plainly name a mentor
//! (`Mentor Name`, or `Mentor` beside `Mentee`); anything else — a
//! login bounce, a tab whose pane is missing, a pane with no
//! recognisable fields and no printed empty state — is layout
//! drift, never a silent empty result. A pane printing its empty
//! state (`No records found`, `Mentor not assigned`, …) parses to
//! no sections, and so does the real empty pane shape: a Session
//! combobox plus the `Counselling Details` and `Attendance Details`
//! headings (and a legend), with no data table and no rows — the
//! combobox is a filter control, not a field, and headings alone
//! are not data.
//!
//! Inside the pane, every printed field is carried verbatim
//! (whitespace collapsed, entities decoded): table label/value rows
//! (including two pairs per row and header grids), `dt`/`dd` pairs,
//! form labels beside readonly inputs/selects/textareas, and
//! `Label: Value` blocks. Payment and credential fields are the one
//! exception — payment is permanently out of the app and a secret
//! printed on a drifted page must never reach the cache — so fields
//! labelled as either are dropped, and hidden/password inputs are
//! never read at all.
//!
//! Bodies carrying the mock marker parse through the MOCK fixture
//! format (`data-mock-row="mentor-section"`, see `parsers::mod`
//! docs) as a fallback for the fixture suite; a body with neither
//! the marker nor the tab anchor fails as an unrecognised layout.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{
    MAX_ATTR_VALUE_BYTES, MAX_BODY_BYTES, MAX_FIELDS, MAX_ROWS, MAX_TOTAL_FIELDS, PageBudget,
};
use crate::parsers::student_detail::parse_detail_sections;
use crate::types::{DetailSection, LabelValue, MentorData};

pub const PAGE: &str = "mentor";

/// The real tab name; also the real sections' title when the pane
/// prints no sub-heading of its own.
const TAB_TITLE: &str = "Mentor-Mentee";

pub fn parse_mentor(html: &str, fetched_at_unix: u64) -> ErpResult<MentorData> {
    if html.len() > MAX_BODY_BYTES {
        return Err(ErpError::layout(
            PAGE,
            format!("body exceeds {MAX_BODY_BYTES} byte parser cap"),
        ));
    }
    let sections = if crate::parsers::mock_html::has_mock_marker(html) {
        // Fixture fallback: the marker never appears on a real ERP
        // body, so its presence names the invented format outright.
        let mut budget = PageBudget::new();
        parse_detail_sections(PAGE, html, "mentor-section", &mut budget)?
    } else {
        match parse_real_sections(html)? {
            Some(sections) => sections,
            None => {
                // No tab anchor and no mentor label/value fragment:
                // the mock scan then fails on the absent marker,
                // which is the drift error a login bounce deserves.
                let mut budget = PageBudget::new();
                parse_detail_sections(PAGE, html, "mentor-section", &mut budget)?
            }
        }
    };
    Ok(MentorData {
        mentor_name: lift_mentor_name(&sections),
        sections,
        fetched_at_unix,
    })
}

/// Explicit name labels, in one tier: a conflict between any two of
/// them is ambiguous identity, exactly like a repeated label.
const EXPLICIT_NAME_LABELS: &[&str] = &[
    "Mentor Name",
    "Name of Mentor",
    "Mentor Faculty Name",
    "Faculty Mentor Name",
];
/// Bare labels, consulted only when no explicit label prints a
/// value: the bare word can name a role/department, so it never
/// beats an explicit name anywhere on the page.
const BARE_NAME_LABELS: &[&str] = &["Mentor", "Faculty Mentor"];
/// Printed placeholders for "nobody assigned yet": absent as a name
/// (the field itself stays verbatim in its section).
const NAME_PLACEHOLDERS: &[&str] = &[
    "-",
    "--",
    "na",
    "n/a",
    "nil",
    "none",
    "null",
    "not assigned",
    "not allotted",
    "yet to be assigned",
];

/// The lifted mentor name. A blank or placeholder value is absent —
/// it must not shadow a real name in a later section with `Some("")`
/// or `Some("-")`. Conflicting duplicates of the winning tier (two
/// different names, in one section or across sections) are ambiguous
/// identity, never first-wins: withhold the lifted name entirely
/// rather than fall through to the bare label, which may name a
/// department. Agreeing duplicates are fine. The sections
/// themselves stay verbatim either way.
fn lift_mentor_name(sections: &[DetailSection]) -> Option<String> {
    for labels in [EXPLICIT_NAME_LABELS, BARE_NAME_LABELS] {
        let mut found: Option<String> = None;
        let mut conflict = false;
        for field in sections.iter().flat_map(|section| &section.fields) {
            if !labels
                .iter()
                .any(|label| normalise_label(&field.label).eq_ignore_ascii_case(label))
            {
                continue;
            }
            let value = field.value.trim();
            if value.is_empty()
                || NAME_PLACEHOLDERS
                    .iter()
                    .any(|placeholder| value.eq_ignore_ascii_case(placeholder))
            {
                continue;
            }
            match &found {
                None => found = Some(value.to_string()),
                Some(existing) if existing == value => {}
                Some(_) => conflict = true,
            }
        }
        if conflict {
            return None;
        }
        if found.is_some() {
            return found;
        }
    }
    None
}

/// A printed label reduced for matching: whitespace collapsed, the
/// trailing colon / required-field star the ERP prints after labels
/// removed (`Mentor Name:` and `Mentor Name *` name the same field).
fn normalise_label(label: &str) -> String {
    let collapsed = label.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed
        .trim_end_matches([':', '*', ' '])
        .trim_start_matches(['*', ' '])
        .to_string()
}

/// Text reduced to its alphanumeric core, lowercased: `Mentor-Mentee`,
/// `Mentor / Mentee` and `MENTOR  MENTEE` all anchor the same tab.
fn core(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The other 10 real Complete Detail tabs (`core` form), in real
/// tab order — Mentor-Mentee is last. A heading naming one of these
/// inside a sibling block ends the mentor fragment's scope, so a
/// heading-anchored fragment never swallows another tab. Earlier
/// guessed tab names are pruned, not kept as fallbacks.
const OTHER_TABS: &[&str] = &[
    "personaldetails",
    "parentsdetails",
    "feesdetails",
    "courseregistered",
    "attendancedetails",
    "addressdetails",
    "resultdetails",
    "previouseducation",
    "educationalgap",
    "internalmarks",
];

/// Real-layout sections, or `None` when the body carries neither the
/// Mentor-Mentee tab anchor nor a mentor label/value fragment (the
/// caller then falls back to the mock format, which fails loudly on
/// a marker-less body). A recognised tab whose pane is missing,
/// duplicated or field-less without a printed empty state is drift.
fn parse_real_sections(html: &str) -> ErpResult<Option<Vec<DetailSection>>> {
    let root = parse_dom(html)?;
    let candidates = tab_candidates(&root);
    let (roots, anchored) = if candidates.is_empty() {
        if other_tab_printed(&root) {
            // A multi-tab page whose Mentor-Mentee label this
            // parser does not recognise: scraping across the other
            // tabs would cache the wrong tab as the mentor.
            return Err(ErpError::layout(
                PAGE,
                "Mentor-Mentee tab anchor not recognised on a multi-tab page",
            ));
        }
        // No tab label anywhere: possibly the pane fragment alone.
        // Extraction runs over the whole body but is accepted only
        // if the fields plainly name a mentor (checked below), so a
        // login form's Username/Password blocks anchor nothing.
        (vec![&root], false)
    } else {
        (pane_roots(&root, &candidates)?, true)
    };
    let mut extractor = Extractor::new(roots.clone());
    for node in &roots {
        extractor.walk_root(node)?;
    }
    let sections = extractor.sections;
    // The real empty pane (Session combobox + Counselling/Attendance
    // headings, no data table) is a printed empty state in its own
    // right, exactly like a "No records" line.
    let empty_pane = anchored && (prints_empty_state(&roots) || prints_real_empty_shape(&roots));
    if sections.is_empty() {
        if empty_pane {
            return Ok(Some(Vec::new()));
        }
        if anchored {
            return Err(ErpError::layout(
                PAGE,
                "Mentor-Mentee tab present but no label/value fields recognised",
            ));
        }
        return Ok(None);
    }
    if sections
        .iter()
        .all(|section| section.fields.iter().all(|f| f.value.trim().is_empty()))
    {
        // Labels with every value blank are a blank card, not data —
        // unless the pane also prints its empty state, in which case
        // the blank labels are that state's furniture.
        if empty_pane {
            return Ok(Some(Vec::new()));
        }
        if anchored {
            return Err(ErpError::layout(
                PAGE,
                "Mentor-Mentee tab fields are all blank",
            ));
        }
        return Ok(None);
    }
    if anchored && only_session_filter(&sections) {
        // The Session combobox and nothing else: it is a filter
        // control, not a field, so no mentor data was recognised.
        // With a printed empty state — the real headings shape
        // included — this is the empty pane: no sections, and no
        // mentor name to invent. Without one, the shape changed
        // (a heading renamed, a table this parser cannot read):
        // drift, never a Session-only card overwriting good cache.
        // A populated pane keeps its Session field verbatim; only
        // the otherwise-empty pane collapses to empty.
        if empty_pane {
            return Ok(Some(Vec::new()));
        }
        return Err(ErpError::layout(
            PAGE,
            "Mentor-Mentee tab present but only the Session filter recognised",
        ));
    }
    if !anchored && !fragment_names_a_mentor(&sections) {
        return Ok(None);
    }
    Ok(Some(sections))
}

/// A tab-less fragment anchors only on plain mentor labels: an
/// explicit name label, or `Mentor` beside a `Mentee` field.
fn fragment_names_a_mentor(sections: &[DetailSection]) -> bool {
    let labels: Vec<String> = sections
        .iter()
        .flat_map(|section| &section.fields)
        .map(|field| normalise_label(&field.label))
        .collect();
    let has = |wanted: &[&str]| {
        labels.iter().any(|label| {
            wanted
                .iter()
                .any(|candidate| label.eq_ignore_ascii_case(candidate))
        })
    };
    has(EXPLICIT_NAME_LABELS) || (has(BARE_NAME_LABELS) && has(&["Mentee", "Mentee Name"]))
}

/// The pane printing its empty state, in any common spelling.
fn prints_empty_state(roots: &[&Node]) -> bool {
    let text = roots
        .iter()
        .map(|node| core(&text_of(node)))
        .collect::<String>();
    [
        "norecord",
        "recordnotfound",
        "nodatafound",
        "nomentor",
        "mentornotassigned",
        "mentornotallotted",
        "notassignedyet",
        "noinformationavailable",
    ]
    .iter()
    .any(|marker| text.contains(marker))
}

/// The real empty Mentor-Mentee pane shape (22 Dec 2026 check): the
/// `Counselling Details` and `Attendance Details` headings both
/// printed, with a Session combobox and a legend, and no data table
/// or rows under either heading. Both headings must print — one
/// alone is a fragment this parser does not recognise as the empty
/// state. Spelling is the ERP's own (`Counselling`, double L).
fn prints_real_empty_shape(roots: &[&Node]) -> bool {
    let text = roots
        .iter()
        .map(|node| core(&text_of(node)))
        .collect::<String>();
    text.contains("counsellingdetails") && text.contains("attendancedetails")
}

/// Every extracted field is the Session filter combobox (`Session`
/// label, however punctuated): no data field was recognised at all.
fn only_session_filter(sections: &[DetailSection]) -> bool {
    let mut fields = sections.iter().flat_map(|section| &section.fields);
    fields.clone().next().is_some()
        && fields.all(|field| core(&normalise_label(&field.label)) == "session")
}

// ---------------------------------------------------------------------
// A small bounded DOM: enough tree to scope the tab pane and pair
// labels with their values, nothing more. Comments and raw-text
// elements (script/style/title/…) are never nodes, so a commented
// or scripted fake pane invents no mentor. Caps bound hostile
// bodies; exceeding one is layout drift, never a partial parse.
// ---------------------------------------------------------------------

/// Most nodes materialised from one body. A real Complete Detail
/// page (all eleven tabs) is orders of magnitude smaller.
const MAX_NODES: usize = 100_000;
/// Deepest element nesting honoured; past this the markup is hostile
/// or broken, and recursion over it must stay bounded.
const MAX_DEPTH: usize = 256;
/// Most attributes retained on one element (id/href/for/type/value
/// and friends; real tags print a handful).
const MAX_ATTRS: usize = 64;
/// Longest label honoured as a field name. A longer "label" is a
/// paragraph that happens to sit beside a value, not a field.
const MAX_LABEL_BYTES: usize = 512;

#[derive(Debug)]
struct Node {
    /// Lowercased tag name, `#text` for text, `#root` for the root.
    tag: String,
    attrs: Vec<(String, String)>,
    children: Vec<Node>,
    /// Decoded text for `#text` nodes.
    text: String,
}

impl Node {
    fn element(tag: &str, attrs: Vec<(String, String)>) -> Self {
        Self {
            tag: tag.to_string(),
            attrs,
            children: Vec::new(),
            text: String::new(),
        }
    }

    fn text_node(text: String) -> Self {
        Self {
            tag: "#text".to_string(),
            attrs: Vec::new(),
            children: Vec::new(),
            text,
        }
    }

    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    fn is_element(&self) -> bool {
        !self.tag.starts_with('#')
    }

    /// Not printed: `hidden` attribute or inline `display:none` /
    /// `visibility:hidden`. Class-based hiding is deliberately not
    /// honoured — an inactive tab pane is class-hidden yet is
    /// exactly the data this parser is fetched for.
    fn is_hidden(&self) -> bool {
        if self.attr("hidden").is_some() {
            return true;
        }
        self.attr("style").is_some_and(|style| {
            let compact: String = style
                .chars()
                .filter(|c| !c.is_whitespace())
                .flat_map(char::to_lowercase)
                .collect();
            compact.contains("display:none") || compact.contains("visibility:hidden")
        })
    }
}

fn parse_dom(html: &str) -> ErpResult<Node> {
    let bytes = html.as_bytes();
    let lower = html.to_ascii_lowercase();
    let mut stack: Vec<Node> = vec![Node::element("#root", Vec::new())];
    let mut nodes = 0usize;
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes.get(index) != Some(&b'<') {
            let end = find_byte(bytes, index, b'<').unwrap_or(bytes.len());
            if let Some(raw) = html.get(index..end) {
                push_text(&mut stack, &mut nodes, raw)?;
            }
            index = end;
            continue;
        }
        // Comments (including the abrupt `<!-->` / `<!--->` and the
        // incorrectly-closed `--!>` forms) are text, never markup.
        if lower
            .get(index..)
            .is_some_and(|tail| tail.starts_with("<!--"))
        {
            match comment_end(&lower, index) {
                Some(end) => index = end,
                None => break,
            }
            continue;
        }
        let Some(tag_end) = tag_end(bytes, index) else {
            break;
        };
        let inner = html.get(index + 1..tag_end).unwrap_or_default();
        let (closing, name, rest) = tag_parts(inner);
        if name.is_empty() {
            // `<!doctype …>`, `<?…>`, a stray `<` in text: not a tag.
            if inner.starts_with('!') || inner.starts_with('?') {
                index = tag_end + 1;
            } else {
                push_text(&mut stack, &mut nodes, "<")?;
                index += 1;
            }
            continue;
        }
        if closing {
            close_element(&mut stack, &name);
            index = tag_end + 1;
            continue;
        }
        // Raw-text elements: content is text until the closing tag,
        // and none of it is printed mentor data. A textarea is the
        // exception — its content is a field value.
        if matches!(
            name.as_str(),
            "script" | "style" | "title" | "iframe" | "noembed" | "noframes" | "xmp"
        ) {
            match raw_text_end(&lower, tag_end + 1, &name) {
                Some(end) => index = end,
                None => break,
            }
            continue;
        }
        if name == "plaintext" {
            if let Some(raw) = html.get(tag_end + 1..) {
                push_text(&mut stack, &mut nodes, raw)?;
            }
            break;
        }
        let attrs = parse_attrs(rest);
        let self_closing = rest.trim_end().ends_with('/');
        if name == "textarea" && !self_closing {
            let mut node = Node::element(&name, attrs);
            match raw_text_span(&lower, tag_end + 1, &name) {
                Some((content_end, after)) => {
                    if let Some(raw) = html.get(tag_end + 1..content_end)
                        && !raw.is_empty()
                    {
                        node.children.push(Node::text_node(decode_entities(raw)));
                        charge_node(&mut nodes)?;
                    }
                    index = after;
                }
                None => {
                    if let Some(raw) = html.get(tag_end + 1..)
                        && !raw.is_empty()
                    {
                        node.children.push(Node::text_node(decode_entities(raw)));
                        charge_node(&mut nodes)?;
                    }
                    index = bytes.len();
                }
            }
            implied_closes(&mut stack, &name);
            append_node(&mut stack, &mut nodes, node)?;
            continue;
        }
        implied_closes(&mut stack, &name);
        let node = Node::element(&name, attrs);
        if self_closing || is_void(&name) {
            append_node(&mut stack, &mut nodes, node)?;
        } else {
            if stack.len() > MAX_DEPTH {
                return Err(ErpError::layout(
                    PAGE,
                    "markup nesting exceeds parser cap — refusing unbounded parse",
                ));
            }
            charge_node(&mut nodes)?;
            stack.push(node);
        }
        index = tag_end + 1;
    }
    while stack.len() > 1 {
        close_top(&mut stack);
    }
    Ok(stack
        .pop()
        .unwrap_or_else(|| Node::element("#root", Vec::new())))
}

fn charge_node(nodes: &mut usize) -> ErpResult<()> {
    if *nodes >= MAX_NODES {
        return Err(ErpError::layout(
            PAGE,
            format!("more than {MAX_NODES} elements on one page — refusing unbounded parse"),
        ));
    }
    *nodes += 1;
    Ok(())
}

fn append_node(stack: &mut [Node], nodes: &mut usize, node: Node) -> ErpResult<()> {
    charge_node(nodes)?;
    if let Some(parent) = stack.last_mut() {
        parent.children.push(node);
    }
    Ok(())
}

fn push_text(stack: &mut [Node], nodes: &mut usize, raw: &str) -> ErpResult<()> {
    if raw.is_empty() {
        return Ok(());
    }
    // Whitespace-only text still separates inline words when the
    // rendered text is collapsed; keep it as one space.
    let text = if raw.trim().is_empty() {
        " ".to_string()
    } else {
        decode_entities(raw)
    };
    append_node(stack, nodes, Node::text_node(text))
}

fn close_top(stack: &mut Vec<Node>) {
    if stack.len() > 1
        && let Some(node) = stack.pop()
        && let Some(parent) = stack.last_mut()
    {
        parent.children.push(node);
    }
}

/// A closing tag pops up to its matching open element (implicitly
/// closing anything left open inside it); an unmatched close is
/// ignored, as a browser ignores it.
fn close_element(stack: &mut Vec<Node>, name: &str) {
    let Some(position) = stack
        .iter()
        .rposition(|node| node.tag == name)
        .filter(|position| *position > 0)
    else {
        return;
    };
    while stack.len() > position {
        close_top(stack);
    }
}

/// Elements an opening tag implicitly closes when they are the
/// innermost open element (`<tr><td>a<td>b`, `<dt>x<dd>y`, …).
fn implied_closes(stack: &mut Vec<Node>, opening: &str) {
    let closes: &[&str] = match opening {
        "tr" => &["td", "th", "tr"],
        "td" | "th" => &["td", "th"],
        "li" => &["li", "p"],
        "dt" | "dd" => &["dt", "dd", "p"],
        "option" => &["option"],
        "optgroup" => &["option", "optgroup"],
        "thead" | "tbody" | "tfoot" => &["td", "th", "tr", "thead", "tbody", "tfoot"],
        "div" | "table" | "ul" | "ol" | "dl" | "form" | "section" | "article" | "header"
        | "footer" | "blockquote" | "pre" | "fieldset" | "address" | "p" | "h1" | "h2" | "h3"
        | "h4" | "h5" | "h6" => &["p"],
        _ => &[],
    };
    while stack
        .last()
        .is_some_and(|top| closes.contains(&top.tag.as_str()))
    {
        close_top(stack);
    }
}

fn is_void(tag: &str) -> bool {
    matches!(
        tag,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

fn find_byte(bytes: &[u8], from: usize, needle: u8) -> Option<usize> {
    bytes
        .get(from..)?
        .iter()
        .position(|byte| *byte == needle)
        .map(|offset| from + offset)
}

/// Index just past a comment starting at `start` (`<!--`), honouring
/// the abrupt and incorrectly-closed forms; `None` when unterminated
/// (the rest of the body is comment, as in HTML).
fn comment_end(lower: &str, start: usize) -> Option<usize> {
    let tail = lower.get(start + 4..)?;
    if tail.starts_with('>') {
        return Some(start + 5);
    }
    if tail.starts_with("->") {
        return Some(start + 6);
    }
    let plain = tail.find("-->").map(|pos| pos + 3);
    // Search for the bang form only where it could still win, so a
    // body full of comments never rescans the whole tail per comment.
    let bang = match plain {
        Some(end) => tail
            .get(..end)
            .and_then(|head| head.find("--!>"))
            .map(|pos| pos + 4),
        None => tail.find("--!>").map(|pos| pos + 4),
    };
    match (plain, bang) {
        (Some(a), Some(b)) => Some(start + 4 + a.min(b)),
        (Some(a), None) => Some(start + 4 + a),
        (None, Some(b)) => Some(start + 4 + b),
        (None, None) => None,
    }
}

/// Offset of the `>` closing the tag starting at `start`, skipping
/// `>` inside quoted attribute values; `None` when it never closes.
fn tag_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (offset, byte) in bytes.get(start..)?.iter().enumerate() {
        match quote {
            Some(open) if *byte == open => quote = None,
            Some(_) => {}
            None if matches!(*byte, b'"' | b'\'') => quote = Some(*byte),
            None if *byte == b'>' => return Some(start + offset),
            None => {}
        }
    }
    None
}

/// `(is_closing, lowercased name, attribute text)` for a tag's inner
/// text. A stray `<` in text yields an empty name.
fn tag_parts(inner: &str) -> (bool, String, &str) {
    let inner = inner.trim_start();
    let (closing, rest) = match inner.strip_prefix('/') {
        Some(rest) => (true, rest.trim_start()),
        None => (false, inner),
    };
    let name_len = rest
        .char_indices()
        .take_while(|(_, c)| c.is_ascii_alphanumeric() || *c == '-')
        .map(|(index, c)| index + c.len_utf8())
        .last()
        .unwrap_or(0);
    let name = rest
        .get(..name_len)
        .unwrap_or_default()
        .to_ascii_lowercase();
    // `<3` or `< x` is text, not a tag: a tag name starts with a
    // letter and ends at a delimiter.
    let starts_with_letter = name.chars().next().is_some_and(|c| c.is_ascii_alphabetic());
    let delimited = rest
        .get(name_len..)
        .is_none_or(|tail| tail.is_empty() || tail.starts_with([' ', '\t', '\n', '\r', '/', '>']));
    if !starts_with_letter || !delimited {
        return (closing, String::new(), rest);
    }
    (closing, name, rest.get(name_len..).unwrap_or_default())
}

/// Attribute pairs from a tag's attribute text, names lowercased,
/// values entity-decoded and capped (a value past the cap is kept
/// one byte over it so field extraction can refuse it as oversized
/// rather than store a truncation). Duplicate names keep the first,
/// as a browser reads them.
fn parse_attrs(rest: &str) -> Vec<(String, String)> {
    let bytes = rest.as_bytes();
    let mut attrs: Vec<(String, String)> = Vec::new();
    let mut index = 0usize;
    while index < bytes.len() {
        while bytes
            .get(index)
            .is_some_and(|byte| byte.is_ascii_whitespace() || *byte == b'/')
        {
            index += 1;
        }
        if index >= bytes.len() {
            break;
        }
        let name_start = index;
        while bytes
            .get(index)
            .is_some_and(|byte| !byte.is_ascii_whitespace() && *byte != b'=' && *byte != b'/')
        {
            index += 1;
        }
        let name = rest
            .get(name_start..index)
            .unwrap_or_default()
            .to_ascii_lowercase();
        while bytes
            .get(index)
            .is_some_and(|byte| byte.is_ascii_whitespace())
        {
            index += 1;
        }
        let mut value = String::new();
        if bytes.get(index) == Some(&b'=') {
            index += 1;
            while bytes
                .get(index)
                .is_some_and(|byte| byte.is_ascii_whitespace())
            {
                index += 1;
            }
            match bytes.get(index) {
                Some(quote @ (b'"' | b'\'')) => {
                    let value_start = index + 1;
                    let tail = rest.get(value_start..).unwrap_or_default();
                    let end = tail.find(*quote as char).unwrap_or(tail.len());
                    value = decode_entities(tail.get(..end).unwrap_or_default());
                    index = value_start + end + 1;
                }
                Some(_) => {
                    let value_start = index;
                    while bytes
                        .get(index)
                        .is_some_and(|byte| !byte.is_ascii_whitespace())
                    {
                        index += 1;
                    }
                    value = decode_entities(rest.get(value_start..index).unwrap_or_default());
                }
                None => {}
            }
        }
        if name.is_empty() || attrs.iter().any(|(existing, _)| *existing == name) {
            continue;
        }
        // Past the retention cap, security/scope attributes still
        // land: a `type="hidden"`/`hidden`/`style` printed after 64
        // filler attributes must not turn a secret into a field.
        if attrs.len() >= MAX_ATTRS
            && !matches!(
                name.as_str(),
                "type"
                    | "hidden"
                    | "style"
                    | "id"
                    | "href"
                    | "for"
                    | "value"
                    | "checked"
                    | "selected"
            )
        {
            continue;
        }
        if value.len() > MAX_ATTR_VALUE_BYTES + 1 {
            let mut capped = value;
            capped.truncate(MAX_ATTR_VALUE_BYTES + 1);
            while !capped.is_char_boundary(capped.len()) {
                capped.pop();
            }
            value = capped;
        }
        attrs.push((name, value));
    }
    attrs
}

/// `(content end, index past the closing tag)` for a raw-text
/// element whose content starts at `from`.
fn raw_text_span(lower: &str, from: usize, name: &str) -> Option<(usize, usize)> {
    let needle = format!("</{name}");
    let mut search = from;
    loop {
        let offset = lower.get(search..)?.find(&needle)?;
        let close_start = search + offset;
        let after_name = close_start + needle.len();
        // `</scriptx>` is still raw text, not the closing tag.
        let delimited = lower
            .get(after_name..)
            .is_none_or(|tail| tail.starts_with([' ', '\t', '\n', '\r', '/', '>']));
        if delimited {
            let end = tag_end(lower.as_bytes(), close_start)
                .map_or(lower.len(), |tag_close| tag_close + 1);
            return Some((close_start, end));
        }
        search = after_name;
    }
}

fn raw_text_end(lower: &str, from: usize, name: &str) -> Option<usize> {
    raw_text_span(lower, from, name).map(|(_, after)| after)
}

/// Decode the entities rendered text can carry, exactly once
/// (`&amp;lt;` stays the literal text `&lt;`). Unknown entities are
/// kept verbatim rather than dropped.
fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find('&') {
        out.push_str(rest.get(..pos).unwrap_or_default());
        let tail = rest.get(pos..).unwrap_or_default();
        let decoded = tail
            .get(1..)
            .and_then(|after| {
                after
                    .find(';')
                    .filter(|end| *end <= 10)
                    .map(|end| (after, end))
            })
            .and_then(|(after, end)| {
                let entity = after.get(..end)?;
                let ch = match entity {
                    "amp" => '&',
                    "lt" => '<',
                    "gt" => '>',
                    "quot" => '"',
                    "apos" => '\'',
                    "nbsp" => ' ',
                    _ => {
                        let code = entity.strip_prefix('#')?;
                        let value = match code.strip_prefix(['x', 'X']) {
                            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                            None => code.parse().ok()?,
                        };
                        char::from_u32(value)?
                    }
                };
                Some((ch, end + 2))
            });
        match decoded {
            Some((ch, consumed)) => {
                out.push(ch);
                rest = tail.get(consumed..).unwrap_or_default();
            }
            None => {
                out.push('&');
                rest = tail.get(1..).unwrap_or_default();
            }
        }
    }
    out.push_str(rest);
    out
}

// ---------------------------------------------------------------------
// Rendered text and the tab anchor.
// ---------------------------------------------------------------------

/// The text a reader sees in a subtree: descendant text plus form
/// control values (a readonly input prints its `value`, a select its
/// chosen option), whitespace collapsed. Hidden/password inputs,
/// buttons (actions, not data) and hidden subtrees contribute
/// nothing. The node passed in is always read, even when it is
/// itself hidden — an inactive tab pane is exactly that.
fn text_of(node: &Node) -> String {
    let mut out = String::new();
    render(node, &mut out, false, true);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A label element's own text: descendant controls are its value,
/// never part of its name.
fn label_text_of(node: &Node) -> String {
    let mut out = String::new();
    render(node, &mut out, true, true);
    normalise_label(&out.split_whitespace().collect::<Vec<_>>().join(" "))
}

fn render(node: &Node, out: &mut String, exclude_controls: bool, is_root: bool) {
    if node.tag == "#text" {
        out.push_str(&node.text);
        return;
    }
    if !is_root && node.is_hidden() {
        return;
    }
    match node.tag.as_str() {
        "input" => {
            if !exclude_controls && let Some(value) = input_value(node) {
                out.push(' ');
                out.push_str(&value);
                out.push(' ');
            }
        }
        "select" => {
            if !exclude_controls {
                out.push(' ');
                out.push_str(&select_value(node));
                out.push(' ');
            }
        }
        "button" => {}
        "br" => out.push(' '),
        tag => {
            let block = is_block(tag);
            if block {
                out.push(' ');
            }
            for child in &node.children {
                render(child, out, exclude_controls, false);
            }
            if block {
                out.push(' ');
            }
        }
    }
}

fn is_block(tag: &str) -> bool {
    matches!(
        tag,
        "address"
            | "article"
            | "blockquote"
            | "dd"
            | "div"
            | "dl"
            | "dt"
            | "fieldset"
            | "figcaption"
            | "figure"
            | "footer"
            | "form"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "header"
            | "hr"
            | "legend"
            | "li"
            | "ol"
            | "p"
            | "pre"
            | "section"
            | "table"
            | "td"
            | "th"
            | "tr"
            | "ul"
    )
}

/// A control's printed value. Hidden and password inputs are never
/// read (session tokens, secrets); submit/button/file/image/reset
/// controls print actions, not data; a checkbox/radio prints only
/// through its label pairing (see `control_value`).
fn input_value(node: &Node) -> Option<String> {
    let kind = node
        .attr("type")
        .unwrap_or("text")
        .trim()
        .to_ascii_lowercase();
    match kind.as_str() {
        "hidden" | "password" | "submit" | "button" | "reset" | "file" | "image" | "checkbox"
        | "radio" => None,
        _ => Some(node.attr("value").unwrap_or_default().to_string()),
    }
}

fn select_value(node: &Node) -> String {
    let mut options: Vec<&Node> = Vec::new();
    collect_descendants(node, "option", &mut options);
    let chosen: Vec<&&Node> = options
        .iter()
        .filter(|option| option.attr("selected").is_some())
        .collect();
    let chosen = if chosen.is_empty() {
        options.first().into_iter().collect()
    } else {
        chosen
    };
    chosen
        .iter()
        .map(|option| {
            let printed = text_of(option);
            if printed.is_empty() {
                option.attr("value").unwrap_or_default().to_string()
            } else {
                printed
            }
        })
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

/// The value a labelled control prints, checkbox/radio included: a
/// checked box prints its `value` (or `Yes`), an unchecked checkbox
/// prints `No`, an unchecked radio prints nothing chosen yet.
fn control_value(node: &Node) -> Option<String> {
    match node.tag.as_str() {
        "input" => {
            let kind = node
                .attr("type")
                .unwrap_or("text")
                .trim()
                .to_ascii_lowercase();
            match kind.as_str() {
                "checkbox" => Some(if node.attr("checked").is_some() {
                    node.attr("value")
                        .filter(|value| !value.is_empty())
                        .unwrap_or("Yes")
                        .to_string()
                } else {
                    "No".to_string()
                }),
                "radio" => Some(if node.attr("checked").is_some() {
                    node.attr("value").unwrap_or("Yes").to_string()
                } else {
                    String::new()
                }),
                _ => input_value(node),
            }
        }
        "select" => Some(select_value(node)),
        "textarea" => Some(text_of(node)),
        _ => None,
    }
}

fn collect_descendants<'a>(node: &'a Node, tag: &str, out: &mut Vec<&'a Node>) {
    for child in &node.children {
        if child.tag == tag {
            out.push(child);
        }
        collect_descendants(child, tag, out);
    }
}

fn has_descendant(node: &Node, tags: &[&str]) -> bool {
    node.children
        .iter()
        .any(|child| tags.contains(&child.tag.as_str()) || has_descendant(child, tags))
}

/// A child-index path from the root, so anchor candidates keep their
/// parent/sibling context without parent pointers.
type Path = Vec<usize>;

fn node_at<'a>(root: &'a Node, path: &[usize]) -> Option<&'a Node> {
    let mut node = root;
    for index in path {
        node = node.children.get(*index)?;
    }
    Some(node)
}

/// Smallest elements whose whole printed text is the tab name: the
/// tab link/button, the pane heading, or both. Ancestors that merely
/// contain the label beside other text never match (the text must be
/// exactly the tab name), and an ancestor wrapping only the label
/// loses to the innermost element carrying it.
fn tab_candidates(root: &Node) -> Vec<Path> {
    let mut candidates = Vec::new();
    collect_candidates(root, &mut Vec::new(), &mut candidates);
    candidates
}

/// The tab label itself, optionally carrying a badge count
/// (`Mentor-Mentee 3`). The alphanumeric count is capped first, so
/// checking every element on a large page never copies each
/// ancestor's whole subtree text.
fn is_tab_label(node: &Node) -> bool {
    if rendered_alnum_capped(node, 16, true) > 16 {
        return false;
    }
    let text = core(&text_of(node));
    match text.strip_prefix("mentormentee") {
        Some(rest) => rest.chars().all(|c| c.is_ascii_digit()),
        None => false,
    }
}

/// Alphanumeric characters in a subtree's rendered text, counting
/// no further than `cap + 1`.
fn rendered_alnum_capped(node: &Node, cap: usize, is_root: bool) -> usize {
    let mut count = 0usize;
    count_alnum(node, cap, is_root, &mut count);
    count
}

fn count_alnum(node: &Node, cap: usize, is_root: bool, count: &mut usize) {
    if *count > cap {
        return;
    }
    if node.tag == "#text" {
        *count += node.text.chars().filter(|c| c.is_alphanumeric()).count();
        return;
    }
    if !is_root && node.is_hidden() {
        return;
    }
    match node.tag.as_str() {
        "input" => {
            if let Some(value) = input_value(node) {
                *count += value.chars().filter(|c| c.is_alphanumeric()).count();
            }
        }
        "select" => {
            *count += select_value(node)
                .chars()
                .filter(|c| c.is_alphanumeric())
                .count();
        }
        "button" => {}
        _ => {
            for child in &node.children {
                count_alnum(child, cap, false, count);
                if *count > cap {
                    return;
                }
            }
        }
    }
}

/// Rendered text length of a subtree, counting no further than
/// `cap + 1` (whitespace-only text nodes are already one space).
fn rendered_text_len_capped(node: &Node, cap: usize) -> usize {
    fn walk(node: &Node, cap: usize, is_root: bool, total: &mut usize) {
        if *total > cap {
            return;
        }
        if node.tag == "#text" {
            *total += node.text.len();
            return;
        }
        if !is_root && node.is_hidden() {
            return;
        }
        match node.tag.as_str() {
            "input" => {
                if let Some(value) = input_value(node) {
                    *total += value.len();
                }
            }
            "select" => *total += select_value(node).len(),
            "button" => {}
            _ => {
                for child in &node.children {
                    walk(child, cap, false, total);
                    if *total > cap {
                        return;
                    }
                }
            }
        }
    }
    let mut total = 0usize;
    walk(node, cap, true, &mut total);
    total
}

/// Another Complete Detail tab's label printed anywhere as a tab,
/// heading or title: the body is a whole multi-tab page, so a
/// tab-less weak fragment must not scrape across it.
fn other_tab_printed(root: &Node) -> bool {
    fn walk(node: &Node) -> bool {
        node.children.iter().any(|child| {
            child.is_element()
                && !child.is_hidden()
                && ((rendered_alnum_capped(child, 24, true) <= 24
                    && OTHER_TABS.contains(&core(&text_of(child)).as_str())
                    && !matches!(
                        child.tag.as_str(),
                        "html" | "body" | "head" | "form" | "table" | "ul" | "ol" | "dl" | "select"
                    ))
                    || walk(child))
        })
    }
    walk(root)
}

fn collect_candidates(node: &Node, path: &mut Path, out: &mut Vec<Path>) {
    for (index, child) in node.children.iter().enumerate() {
        if !child.is_element() || child.is_hidden() {
            continue;
        }
        path.push(index);
        if is_tab_label(child)
            && !matches!(
                child.tag.as_str(),
                "html" | "body" | "head" | "form" | "table" | "ul" | "ol" | "dl" | "select"
            )
        {
            // Innermost carrier wins: only descend to check whether
            // a descendant carries the label alone.
            let before = out.len();
            collect_candidates(child, path, out);
            if out.len() == before {
                out.push(path.clone());
            }
        } else {
            collect_candidates(child, path, out);
        }
        path.pop();
    }
}

/// The pane reference a tab candidate carries: on the candidate, a
/// near ancestor (the `li` wrapping the link), or a descendant link.
/// `href="#…"` fragments, `data-target` / `data-bs-target` and
/// `aria-controls` are the spellings tab widgets use.
fn pane_reference(root: &Node, candidate: &[usize]) -> Option<String> {
    let mut scopes: Vec<&Node> = Vec::new();
    if let Some(node) = node_at(root, candidate) {
        scopes.push(node);
        let mut links = Vec::new();
        collect_descendants(node, "a", &mut links);
        collect_descendants(node, "button", &mut links);
        scopes.extend(links);
    }
    for depth in 1..=3 {
        if candidate.len() > depth
            && let Some(ancestor) = node_at(
                root,
                candidate.get(..candidate.len() - depth).unwrap_or_default(),
            )
        {
            scopes.push(ancestor);
        }
    }
    for scope in scopes {
        for attr in ["aria-controls", "data-target", "data-bs-target"] {
            if let Some(raw) = scope.attr(attr)
                && let Some(id) = fragment_id(raw)
            {
                return Some(id);
            }
        }
        // An `href` names a pane only as a pure fragment (`#pane`,
        // the tab-widget spelling). A page URL carrying a fragment
        // is navigation to another page, and its fragment must
        // never scope this parse to some wrapper element.
        if let Some(raw) = scope.attr("href")
            && raw.trim_start().starts_with('#')
            && let Some(id) = fragment_id(raw)
        {
            return Some(id);
        }
    }
    None
}

/// The element id a tab reference names: `#pane` and a bare `pane`
/// (aria-controls) both name `pane`. An id carrying whitespace
/// names nothing here.
fn fragment_id(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let id = raw.strip_prefix('#').unwrap_or(raw);
    let id = id.trim();
    if id.is_empty() || id.len() > 256 || id.chars().any(char::is_whitespace) {
        None
    } else {
        Some(id.to_string())
    }
}

/// The subtrees to extract from, given the tab candidates. A pane
/// reference resolves to exactly one element with that id; without
/// one, the pane's own heading scopes its siblings. A tab label
/// that resolves to neither is drift — the tab is printed, its data
/// is not where the label says, and scraping the other tabs instead
/// would cache the wrong tab as the mentor.
fn pane_roots<'a>(root: &'a Node, candidates: &[Path]) -> ErpResult<Vec<&'a Node>> {
    let mut references: Vec<String> = Vec::new();
    for candidate in candidates {
        if let Some(id) = pane_reference(root, candidate)
            && !references.contains(&id)
        {
            references.push(id);
        }
    }
    if references.len() > 1 {
        return Err(ErpError::layout(
            PAGE,
            "Mentor-Mentee tab references more than one pane — refusing to guess",
        ));
    }
    if let Some(id) = references.first() {
        let mut panes = Vec::new();
        collect_by_id(root, id, &mut panes);
        return match panes.len() {
            1 => Ok(panes),
            0 => Err(ErpError::layout(
                PAGE,
                "Mentor-Mentee tab pane is missing from the page",
            )),
            _ => Err(ErpError::layout(
                PAGE,
                "Mentor-Mentee tab pane id is duplicated — refusing to guess",
            )),
        };
    }
    // No reference: the heading/title candidate scopes its siblings.
    // A bare tab link/button with no reference and no heading names
    // a pane this body does not identify.
    let heading = candidates.iter().find(|candidate| {
        node_at(root, candidate).is_some_and(|node| {
            matches!(
                node.tag.as_str(),
                "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "legend" | "caption"
            )
        })
    });
    let title = heading.or_else(|| {
        candidates.iter().find(|candidate| {
            node_at(root, candidate)
                .is_some_and(|node| !matches!(node.tag.as_str(), "a" | "button" | "li"))
        })
    });
    let Some(title) = title else {
        return Err(ErpError::layout(
            PAGE,
            "Mentor-Mentee tab has no identifiable pane",
        ));
    };
    Ok(heading_scope(root, title))
}

fn collect_by_id<'a>(node: &'a Node, id: &str, out: &mut Vec<&'a Node>) {
    for child in &node.children {
        if child.attr("id") == Some(id) {
            out.push(child);
        }
        collect_by_id(child, id, out);
    }
}

/// Sibling subtrees around a pane heading: everything in the
/// heading's container except the heading itself, stopping after it
/// at the next heading or at a block headed by another tab's name,
/// so a fragment container holding several tabs yields only this
/// tab's fields.
fn heading_scope<'a>(root: &'a Node, title: &[usize]) -> Vec<&'a Node> {
    let Some((&own_index, parent_path)) = title.split_last() else {
        return Vec::new();
    };
    let Some(parent) = node_at(root, parent_path) else {
        return Vec::new();
    };
    let title_level = node_at(root, title).and_then(|node| heading_level(&node.tag));
    let mut roots = Vec::new();
    for (index, sibling) in parent.children.iter().enumerate() {
        if index == own_index {
            continue;
        }
        if index > own_index && starts_another_tab(sibling, title_level) {
            break;
        }
        if index < own_index && starts_another_tab(sibling, title_level) {
            continue;
        }
        roots.push(sibling);
    }
    roots
}

fn heading_level(tag: &str) -> Option<usize> {
    match tag {
        "h1" => Some(1),
        "h2" => Some(2),
        "h3" => Some(3),
        "h4" => Some(4),
        "h5" => Some(5),
        "h6" => Some(6),
        _ => None,
    }
}

/// A sibling block that begins a different tab: a heading naming
/// another Complete Detail tab, a heading at or above the pane
/// title's own level (a deeper heading is a sub-section of this
/// tab, not the next one), or a block headed by another tab's name.
fn starts_another_tab(node: &Node, title_level: Option<usize>) -> bool {
    if let Some(level) = heading_level(&node.tag) {
        let text = core(&text_of(node));
        return OTHER_TABS.contains(&text.as_str())
            || (title_level.is_some_and(|title| level <= title) && text != "mentormentee");
    }
    if node.tag == "legend" {
        return OTHER_TABS.contains(&core(&text_of(node)).as_str());
    }
    let mut headings = Vec::new();
    for tag in ["h1", "h2", "h3", "h4", "h5", "h6", "legend"] {
        collect_descendants(node, tag, &mut headings);
    }
    headings
        .iter()
        .any(|heading| OTHER_TABS.contains(&core(&text_of(heading)).as_str()))
}

// ---------------------------------------------------------------------
// Label/value extraction inside the pane.
// ---------------------------------------------------------------------

struct Extractor<'a> {
    /// Elements by id inside the pane, for resolving a label's
    /// `for` reference without ever reaching outside it (built
    /// once, so many labels never rescan the pane).
    by_id: std::collections::HashMap<String, &'a Node>,
    sections: Vec<DetailSection>,
    /// Title the next field lands under (tab name until a printed
    /// sub-heading replaces it).
    pending_title: String,
    /// The next field opens a fresh section even under the same
    /// title (one section per header-grid row).
    force_new_section: bool,
    total_fields: usize,
}

impl<'a> Extractor<'a> {
    fn new(roots: Vec<&'a Node>) -> Self {
        fn collect<'a>(node: &'a Node, by_id: &mut std::collections::HashMap<String, &'a Node>) {
            if let Some(id) = node.attr("id") {
                by_id.entry(id.to_string()).or_insert(node);
            }
            for child in &node.children {
                collect(child, by_id);
            }
        }
        let mut by_id = std::collections::HashMap::new();
        for root in &roots {
            collect(root, &mut by_id);
        }
        Self {
            by_id,
            sections: Vec::new(),
            pending_title: TAB_TITLE.to_string(),
            force_new_section: false,
            total_fields: 0,
        }
    }

    fn walk_root(&mut self, node: &Node) -> ErpResult<()> {
        // The root is read even when hidden (inactive tab pane);
        // hidden descendants are not printed fields.
        self.walk(node, true)
    }

    fn walk(&mut self, node: &Node, is_root: bool) -> ErpResult<()> {
        if node.tag == "#text" || (!is_root && node.is_hidden()) {
            return Ok(());
        }
        match node.tag.as_str() {
            "table" => self.extract_table(node),
            "dl" => self.extract_dl(node),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "legend" | "caption" => {
                let title = text_of(node);
                if core(&title) != "mentormentee" && !title.is_empty() {
                    self.heading(&title);
                }
                Ok(())
            }
            // Unlabelled controls and links are actions/navigation,
            // not fields; a labelled control is read through its
            // label pairing in `walk_children`.
            "input" | "select" | "textarea" | "button" | "a" | "img" | "hr" => Ok(()),
            "label" => {
                // A label reached outside sibling context (its
                // container was the extraction root): pair it with
                // a wrapped/referenced control, else a blank value.
                let label = label_text_of(node);
                let value = self.label_control_value(node).unwrap_or_default();
                self.add_field(&label, &value)
            }
            _ => {
                if let Some((label, value)) = colon_block(node) {
                    return self.add_field(&label, &value);
                }
                self.walk_children(node)
            }
        }
    }

    fn walk_children(&mut self, parent: &Node) -> ErpResult<()> {
        let children = &parent.children;
        let mut index = 0usize;
        while index < children.len() {
            let Some(child) = children.get(index) else {
                break;
            };
            if child.tag == "label" || label_container(child).is_some() {
                index += self.extract_label_at(children, index)?;
                continue;
            }
            if child.tag == "dt" {
                index += self.extract_dt_at(children, index)?;
                continue;
            }
            self.walk(child, false)?;
            index += 1;
        }
        Ok(())
    }

    /// A `label` (or a wrapper holding only a label, the two-column
    /// row shape) at `children[index]`, paired with its value: a
    /// wrapped or `for`-referenced control first, else the next
    /// sibling block/text. Returns siblings consumed, value sibling
    /// included, so the value is never re-read as its own field. A
    /// next sibling that itself carries a label is the next field,
    /// never this field's value.
    fn extract_label_at(&mut self, children: &[Node], index: usize) -> ErpResult<usize> {
        let Some(child) = children.get(index) else {
            return Ok(1);
        };
        let label_node = if child.tag == "label" {
            child
        } else {
            label_container(child).unwrap_or(child)
        };
        let label = label_text_of(label_node);
        if label.is_empty() || label.len() > MAX_LABEL_BYTES {
            // Not a field name; whatever it wraps may still hold
            // fields of its own.
            self.walk_children(child)?;
            return Ok(1);
        }
        if let Some(value) = self.label_control_value(label_node) {
            self.add_field(&label, &value)?;
            return Ok(1);
        }
        // Pretty-printed markup puts whitespace text (and the odd
        // hidden input) between a label and its value; neither is
        // the value, and neither ends the pairing.
        let mut next = index + 1;
        while children.get(next).is_some_and(|node| {
            node.tag == "br"
                || (node.tag == "#text" && node.text.trim().is_empty())
                || node.is_hidden()
                || (node.tag == "input"
                    && node
                        .attr("type")
                        .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("hidden")))
        }) {
            next += 1;
        }
        match children.get(next) {
            Some(sibling) if sibling.tag == "#text" && !sibling.text.trim().is_empty() => {
                let value = text_of(sibling);
                self.add_field(&label, &value)?;
                Ok(next - index + 1)
            }
            Some(sibling)
                if sibling.is_element()
                    && !sibling.is_hidden()
                    && sibling.tag != "label"
                    && label_container(sibling).is_none()
                    && !has_descendant(sibling, &["label", "table", "dl"])
                    && !matches!(
                        sibling.tag.as_str(),
                        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "legend"
                    ) =>
            {
                let value = match control_value(sibling) {
                    Some(value) => collapse(&value),
                    None => text_of(sibling),
                };
                self.add_field(&label, &value)?;
                Ok(next - index + 1)
            }
            _ => {
                self.add_field(&label, "")?;
                Ok(1)
            }
        }
    }

    /// The control a label names: one it wraps, or the element its
    /// `for` references inside the pane.
    fn label_control_value(&self, label: &Node) -> Option<String> {
        // Wrapped controls in document order, skipping hidden /
        // password ones (a hidden token input beside the real
        // control must neither leak nor shadow its value).
        fn collect_controls<'a>(node: &'a Node, out: &mut Vec<&'a Node>) {
            for child in &node.children {
                if matches!(child.tag.as_str(), "input" | "select" | "textarea") {
                    out.push(child);
                }
                collect_controls(child, out);
            }
        }
        let mut controls = Vec::new();
        collect_controls(label, &mut controls);
        for control in controls {
            if control.is_hidden() {
                continue;
            }
            if let Some(value) = control_value(control) {
                return Some(collapse(&value));
            }
        }
        let node = self.by_id.get(label.attr("for")?)?;
        // A hidden referenced element is not printed: its text is
        // never the field value (`text_of` reads its root even when
        // hidden, for the inactive-pane case).
        if node.is_hidden() {
            return Some(String::new());
        }
        Some(match control_value(node) {
            Some(value) => collapse(&value),
            None => text_of(node),
        })
    }

    /// A `dt` outside a `dl`, paired with the `dd` after it.
    fn extract_dt_at(&mut self, children: &[Node], index: usize) -> ErpResult<usize> {
        let Some(term) = children.get(index) else {
            return Ok(1);
        };
        let label = label_text_of(term);
        let mut values = Vec::new();
        let mut next = index + 1;
        while let Some(sibling) = children.get(next) {
            if sibling.tag == "#text" && sibling.text.trim().is_empty() {
                next += 1;
                continue;
            }
            if sibling.tag != "dd" {
                break;
            }
            values.push(text_of(sibling));
            next += 1;
        }
        self.add_field(&label, &values.join(", "))?;
        Ok(next - index)
    }

    fn extract_dl(&mut self, node: &Node) -> ErpResult<()> {
        // `dt`/`dd` in document order, through the wrapper `div`s
        // HTML allows inside a `dl`.
        let mut items: Vec<&Node> = Vec::new();
        collect_dl_items(node, &mut items);
        let mut index = 0usize;
        while index < items.len() {
            let Some(item) = items.get(index) else {
                break;
            };
            if item.tag != "dt" {
                index += 1;
                continue;
            }
            let label = label_text_of(item);
            let mut values = Vec::new();
            let mut next = index + 1;
            while let Some(sibling) = items.get(next) {
                if sibling.tag != "dd" {
                    break;
                }
                values.push(text_of(sibling));
                next += 1;
            }
            self.add_field(&label, &values.join(", "))?;
            index = next;
        }
        Ok(())
    }

    fn heading(&mut self, title: &str) {
        let title = collapse(title);
        if title.is_empty() || title.len() > MAX_LABEL_BYTES {
            return;
        }
        self.pending_title = title;
        self.force_new_section = true;
    }

    /// One printed field, verbatim. Payment/credential labels are
    /// dropped (module docs); an oversized or control-carrying
    /// label/value is drift, never a truncated or raw-control value
    /// in the cache — and the value is never echoed in the error.
    fn add_field(&mut self, label: &str, value: &str) -> ErpResult<()> {
        let label = normalise_label(label);
        let value = collapse(value);
        if label.is_empty() {
            return Ok(());
        }
        if is_stripped_field(&label) {
            return Ok(());
        }
        if label.len() > MAX_LABEL_BYTES || value.len() > MAX_ATTR_VALUE_BYTES {
            return Err(ErpError::layout(
                PAGE,
                "Mentor-Mentee field exceeds parser size cap",
            ));
        }
        if label.chars().any(char::is_control) || value.chars().any(char::is_control) {
            return Err(ErpError::layout(
                PAGE,
                "Mentor-Mentee field contains control characters",
            ));
        }
        if self.total_fields >= MAX_TOTAL_FIELDS {
            return Err(ErpError::layout(
                PAGE,
                format!(
                    "more than {MAX_TOTAL_FIELDS} fields on one page — refusing unbounded parse"
                ),
            ));
        }
        let need_section = self.force_new_section
            || self
                .sections
                .last()
                .is_none_or(|section| section.title != self.pending_title)
            || self
                .sections
                .last()
                .is_some_and(|section| section.fields.len() >= MAX_FIELDS);
        if need_section {
            if self.sections.len() >= MAX_ROWS {
                return Err(ErpError::layout(
                    PAGE,
                    format!("more than {MAX_ROWS} sections on one page — refusing unbounded parse"),
                ));
            }
            self.sections.push(DetailSection {
                title: self.pending_title.clone(),
                fields: Vec::new(),
            });
            self.force_new_section = false;
        }
        self.total_fields += 1;
        if let Some(section) = self.sections.last_mut() {
            section.fields.push(LabelValue { label, value });
        }
        Ok(())
    }
}

fn collect_dl_items<'a>(node: &'a Node, out: &mut Vec<&'a Node>) {
    for child in &node.children {
        if matches!(child.tag.as_str(), "dt" | "dd") {
            out.push(child);
        } else if child.is_element() {
            collect_dl_items(child, out);
        }
    }
}

/// A wrapper whose only element child is a label (the label column
/// of a two-column row): the label it carries.
fn label_container(node: &Node) -> Option<&Node> {
    if !node.is_element() || node.tag == "label" {
        return None;
    }
    let mut elements = node.children.iter().filter(|child| child.is_element());
    match (elements.next(), elements.next()) {
        (Some(only), None) if only.tag == "label" => Some(only),
        _ => None,
    }
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A leaf-ish block printing `Label: Value` (`<p><b>Mentor Name:</b>
/// Prof. X</p>`, `<li>Department: Mock</li>`). Leaf-ish means no
/// descendant block/control/label of its own, so an ancestor holding
/// several such blocks is never read as one field and a block is
/// never read twice. The label must look like a field name — short,
/// letter-led, no sentence punctuation — so a printed time or a
/// sentence with a colon anchors nothing.
fn colon_block(node: &Node) -> Option<(String, String)> {
    if !matches!(
        node.tag.as_str(),
        "div" | "p" | "li" | "span" | "td" | "th" | "strong" | "b" | "em" | "section" | "article"
    ) {
        return None;
    }
    if has_descendant(
        node,
        &[
            "div", "p", "li", "ul", "ol", "table", "dl", "form", "fieldset", "section", "article",
            "header", "footer", "h1", "h2", "h3", "h4", "h5", "h6", "label", "input", "select",
            "textarea", "button", "dt", "dd", "tr", "td", "th", "a",
        ],
    ) {
        return None;
    }
    // A field value past the size cap is refused in `add_field`;
    // a block far past it is a container to descend into, and
    // copying its whole text here would be quadratic on nested
    // markup.
    if rendered_text_len_capped(node, MAX_ATTR_VALUE_BYTES + 1024) > MAX_ATTR_VALUE_BYTES + 1024 {
        return None;
    }
    let text = text_of(node);
    let (label, value) = text.split_once(':')?;
    let label = normalise_label(label);
    let value = value.trim();
    if value.is_empty() || !plausible_label(&label) {
        return None;
    }
    // A time/ratio (`Meeting at 10:30`) is not a field: a label
    // ending in a digit beside a value starting with one.
    if label.chars().last().is_some_and(|c| c.is_ascii_digit())
        && value.chars().next().is_some_and(|c| c.is_ascii_digit())
    {
        return None;
    }
    Some((label, value.to_string()))
}

/// A printed field name: short, letter-led, a handful of words, no
/// sentence punctuation, and not another tab's name.
fn plausible_label(label: &str) -> bool {
    !label.is_empty()
        && label.len() <= 64
        && label.split_whitespace().count() <= 6
        && label.chars().next().is_some_and(|c| c.is_alphabetic())
        && label.chars().any(|c| c.is_alphabetic())
        // Abbreviation dots (`Sr. No.`, `Prof.`) are field-name
        // furniture; sentence punctuation is not.
        && !label.contains(['?', '!', ';', '(', ')', '[', ']'])
        && core(label) != "mentormentee"
        && !OTHER_TABS.contains(&core(label).as_str())
}

/// Label tokens naming a payment or credential field, dropped
/// before the cache (module docs). Token matching keeps innocent
/// labels intact: `Feedback` is not a fee, `Secretary` is not a
/// secret. Mirrors the profile parser's strip list.
const STRIPPED_LABEL_TOKENS: &[&str] = &[
    "fee",
    "fees",
    "payment",
    "payments",
    "pay",
    "payable",
    "paid",
    "unpaid",
    "receipt",
    "receipts",
    "transaction",
    "transactions",
    "gateway",
    "checkout",
    "upi",
    "hdfc",
    "password",
    "passwd",
    "passphrase",
    "passcode",
    "otp",
    "totp",
    "secret",
    "token",
    "credential",
    "credentials",
    "cvv",
    "ifsc",
    "iban",
    "auth",
    "bearer",
    "jwt",
    "cookie",
    "pwd",
    "pin",
];

/// Glued spellings with no token boundary (`UserPassword`, `apiKey`
/// after lowercasing); only long, unambiguous markers.
const STRIPPED_LABEL_MARKERS: &[&str] = &[
    "password",
    "passphrase",
    "passcode",
    "credential",
    "apikey",
    "privatekey",
    "accesskey",
    "secretkey",
    "cardnumber",
    "bankaccount",
    "sessionid",
];

fn is_stripped_field(label: &str) -> bool {
    let tokens: Vec<String> = label
        .split(|c: char| !c.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    if tokens
        .iter()
        .any(|token| STRIPPED_LABEL_TOKENS.contains(&token.as_str()))
    {
        return true;
    }
    if tokens.windows(2).any(|pair| {
        matches!(pair, [first, second]
        if matches!(
            (first.as_str(), second.as_str()),
            ("api", "key")
                | ("private", "key")
                | ("access", "key")
                | ("auth", "key")
                | ("amount", "due")
                | ("net", "banking")
                | ("account", "number")
                | ("account", "no")
                | ("card", "number")
                | ("card", "no")
        ))
    }) {
        return true;
    }
    let glued = tokens.concat();
    STRIPPED_LABEL_MARKERS
        .iter()
        .any(|marker| glued.contains(marker))
}

// ---------------------------------------------------------------------
// Tables inside the pane: label/value rows, two pairs per row, and
// header grids (a mentee list) mapped header → cell per row.
// ---------------------------------------------------------------------

/// Most cells read from one row; a wider row is some other widget's
/// markup and its extra cells are not mentor fields.
const MAX_CELLS_PER_ROW: usize = 64;

impl Extractor<'_> {
    fn extract_table(&mut self, table: &Node) -> ErpResult<()> {
        let rows = table_rows(table);
        if rows.is_empty() {
            // Orphan cells with no `tr` (broken markup a browser
            // still renders as a row), or a layout table wrapping
            // the real one.
            let cells = orphan_cells(table);
            if cells.len() > MAX_CELLS_PER_ROW {
                return Err(ErpError::layout(
                    PAGE,
                    "Mentor-Mentee table row exceeds parser size cap",
                ));
            }
            if !cells.is_empty() {
                let texts: Vec<String> = cells.iter().map(|cell| text_of(cell)).collect();
                return self.extract_pair_row(&cells, &texts);
            }
            let mut nested = Vec::new();
            collect_nested_tables(table, &mut nested);
            for inner in nested {
                self.extract_table(inner)?;
            }
            return Ok(());
        }
        let mut grid_header: Option<Vec<String>> = None;
        let mut first_row = true;
        for row in rows {
            let cells: Vec<&Node> = row
                .children
                .iter()
                .filter(|child| matches!(child.tag.as_str(), "td" | "th"))
                .collect();
            if cells.len() > MAX_CELLS_PER_ROW {
                // Never silently drop columns of a mentor grid.
                return Err(ErpError::layout(
                    PAGE,
                    "Mentor-Mentee table row exceeds parser size cap",
                ));
            }
            if cells.is_empty() {
                continue;
            }
            // A layout row wrapping a nested table: read the inner
            // table, not the wrapper cell's merged text.
            if cells.len() == 1
                && let Some(cell) = cells.first()
                && has_descendant(cell, &["table"])
            {
                let mut nested = Vec::new();
                collect_nested_tables(cell, &mut nested);
                for inner in nested {
                    self.extract_table(inner)?;
                }
                first_row = false;
                continue;
            }
            let texts: Vec<String> = cells.iter().map(|cell| text_of(cell)).collect();
            if texts.iter().all(|text| text.is_empty()) {
                continue;
            }
            // The empty-grid row spanning the table is the printed
            // empty state, handled by the caller; it is not a field
            // named "No records found".
            if cells.len() == 1
                && texts
                    .first()
                    .is_some_and(|text| prints_empty_state_text(text))
            {
                continue;
            }
            if first_row && grid_header.is_none() {
                first_row = false;
                if let Some(header) = grid_header_labels(&cells, &texts) {
                    grid_header = Some(header);
                    continue;
                }
                if is_field_value_header(&texts) {
                    continue;
                }
            }
            if let Some(header) = &grid_header {
                if is_header_row(&cells) && grid_header_labels(&cells, &texts).is_some() {
                    // Another grid begins inside the same table.
                    grid_header = grid_header_labels(&cells, &texts);
                    continue;
                }
                self.force_new_section = true;
                for (index, label) in header.iter().enumerate() {
                    let value = texts.get(index).map_or("", String::as_str);
                    self.add_field(label, value)?;
                }
                continue;
            }
            self.extract_pair_row(&cells, &texts)?;
        }
        Ok(())
    }

    /// One non-grid row: `label | value`, `label | : | value`, two
    /// pairs side by side, or a label beside a value printed across
    /// the remaining cells. A row whose cells carry form labels is
    /// read through those labels instead of merged cell text.
    fn extract_pair_row(&mut self, cells: &[&Node], texts: &[String]) -> ErpResult<()> {
        if cells.iter().any(|cell| has_descendant(cell, &["label"])) {
            for cell in cells {
                self.walk_children(cell)?;
            }
            return Ok(());
        }
        match texts.len() {
            0 => Ok(()),
            1 => {
                let text = texts.first().map_or("", String::as_str);
                if let Some((label, value)) = text.split_once(':')
                    && plausible_label(&normalise_label(label))
                    && !value.trim().is_empty()
                {
                    return self.add_field(label, value);
                }
                if core(text) == "mentormentee" {
                    return Ok(());
                }
                if text.len() <= 80 && !text.contains(['.', '?', '!']) {
                    // A spanning sub-heading row.
                    self.heading(text);
                    return Ok(());
                }
                // A printed note row: carried under the section's own
                // title rather than dropped or given an invented
                // label.
                let title = self.pending_title.clone();
                self.add_field(&title, text)
            }
            2 => {
                let label = texts.first().map_or("", String::as_str);
                let value = texts.get(1).map_or("", String::as_str);
                self.add_field(label, value)
            }
            3 if texts
                .get(1)
                .is_some_and(|middle| matches!(middle.trim(), ":" | "-" | "=")) =>
            {
                let label = texts.first().map_or("", String::as_str);
                let value = texts.get(2).map_or("", String::as_str);
                self.add_field(label, value)
            }
            count if count % 2 == 0 && pair_labels_plausible(texts) => {
                let mut index = 0usize;
                while index + 1 < count {
                    let label = texts.get(index).map_or("", String::as_str);
                    let value = texts.get(index + 1).map_or("", String::as_str);
                    self.add_field(label, value)?;
                    index += 2;
                }
                Ok(())
            }
            _ => {
                let label = texts.first().map_or("", String::as_str);
                let value = texts
                    .get(1..)
                    .unwrap_or_default()
                    .iter()
                    .filter(|text| !text.is_empty())
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" ");
                self.add_field(label, &value)
            }
        }
    }
}

/// Rows of one table, not descending into nested tables.
fn table_rows(table: &Node) -> Vec<&Node> {
    let mut rows = Vec::new();
    collect_rows(table, &mut rows);
    rows
}

/// Cells of a table with no rows at all, not descending into
/// nested tables.
fn orphan_cells(table: &Node) -> Vec<&Node> {
    let mut cells = Vec::new();
    collect_orphan_cells(table, &mut cells);
    cells
}

fn collect_orphan_cells<'a>(node: &'a Node, out: &mut Vec<&'a Node>) {
    for child in &node.children {
        match child.tag.as_str() {
            "td" | "th" => out.push(child),
            "table" | "tr" => {}
            _ if child.is_element() => collect_orphan_cells(child, out),
            _ => {}
        }
    }
}

/// Tables directly nested inside a layout table/cell — not tables
/// nested inside those, which their own extraction reaches, so no
/// inner table is ever read twice.
fn collect_nested_tables<'a>(node: &'a Node, out: &mut Vec<&'a Node>) {
    for child in &node.children {
        if child.tag == "table" {
            out.push(child);
        } else if child.is_element() {
            collect_nested_tables(child, out);
        }
    }
}

fn collect_rows<'a>(node: &'a Node, out: &mut Vec<&'a Node>) {
    for child in &node.children {
        match child.tag.as_str() {
            "tr" => out.push(child),
            "table" => {}
            _ if child.is_element() => collect_rows(child, out),
            _ => {}
        }
    }
}

/// The header labels of a grid row: at least three cells, every
/// cell a header cell (`th`) or wholly bold, every label a plausible
/// field name. Two-column tables are label/value, never grids.
fn grid_header_labels(cells: &[&Node], texts: &[String]) -> Option<Vec<String>> {
    if cells.len() < 3 || !is_header_row(cells) {
        return None;
    }
    let labels: Vec<String> = texts.iter().map(|text| normalise_label(text)).collect();
    if labels.iter().any(|label| !plausible_label(label)) {
        return None;
    }
    Some(labels)
}

fn is_header_row(cells: &[&Node]) -> bool {
    cells.iter().all(|cell| {
        cell.tag == "th"
            || ["strong", "b"].iter().any(|tag| {
                let mut bold = Vec::new();
                collect_descendants(cell, tag, &mut bold);
                bold.iter().any(|node| text_of(node) == text_of(cell))
            })
    })
}

/// A two-column `Field | Value` header above label/value rows: the
/// header itself is not a field.
fn is_field_value_header(texts: &[String]) -> bool {
    if texts.len() != 2 {
        return false;
    }
    let first = texts.first().map(|text| core(text)).unwrap_or_default();
    let second = texts.get(1).map(|text| core(text)).unwrap_or_default();
    matches!(
        first.as_str(),
        "field" | "label" | "name" | "particular" | "particulars" | "detail" | "details"
    ) && matches!(
        second.as_str(),
        "value" | "detail" | "details" | "description" | "information"
    )
}

/// Even-position cells all read as field names, so an even-width
/// row is label/value pairs rather than one label with a wide value.
fn pair_labels_plausible(texts: &[String]) -> bool {
    texts
        .iter()
        .step_by(2)
        .all(|label| plausible_label(&normalise_label(label)))
}

fn prints_empty_state_text(text: &str) -> bool {
    let text = core(text);
    [
        "norecord",
        "recordnotfound",
        "nodatafound",
        "nomentor",
        "mentornotassigned",
        "mentornotallotted",
        "notassignedyet",
        "noinformationavailable",
    ]
    .iter()
    .any(|marker| text.contains(marker))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_or_bare_mentor_field_never_shadows_the_name() {
        // Blank "Mentor Name" in the first section, real name later.
        let html = "<!-- MOCK FIXTURE -->\
            <div data-mock-row=\"mentor-section\" data-title=\"A\" \
                 data-fields=\"Mentor Name=;Department=Mock\"></div>\
            <div data-mock-row=\"mentor-section\" data-title=\"B\" \
                 data-fields=\"Mentor Name=Prof. Mock\"></div>";
        let data = parse_mentor(html, 0).expect("mentor parses");
        assert_eq!(data.mentor_name.as_deref(), Some("Prof. Mock"));

        // Bare "Mentor" (a role/department) earlier must not beat an
        // explicit "Mentor Name" later.
        let html = "<!-- MOCK FIXTURE -->\
            <div data-mock-row=\"mentor-section\" data-title=\"A\" \
                 data-fields=\"Mentor=Mock Department\"></div>\
            <div data-mock-row=\"mentor-section\" data-title=\"B\" \
                 data-fields=\"Mentor Name=Prof. Mock\"></div>";
        let data = parse_mentor(html, 0).expect("mentor parses");
        assert_eq!(data.mentor_name.as_deref(), Some("Prof. Mock"));

        // No name field at all stays `None`, never `Some("")`.
        let html = "<!-- MOCK FIXTURE -->\
            <div data-mock-row=\"mentor-section\" data-title=\"A\" \
                 data-fields=\"Mentor=;Department=Mock\"></div>";
        let data = parse_mentor(html, 0).expect("mentor parses");
        assert_eq!(data.mentor_name, None);
    }

    #[test]
    fn conflicting_mentor_names_are_withheld_never_first_wins() {
        // Two different "Mentor Name" values (across sections, and
        // within one section): ambiguous identity, so no lifted name
        // — and no fall-through to a bare "Mentor" department label.
        for html in [
            "<!-- MOCK FIXTURE -->\
             <div data-mock-row=\"mentor-section\" data-title=\"A\" \
                  data-fields=\"Mentor Name=Prof. One;Mentor=Mock Department\"></div>\
             <div data-mock-row=\"mentor-section\" data-title=\"B\" \
                  data-fields=\"Mentor Name=Prof. Two\"></div>",
            "<!-- MOCK FIXTURE -->\
             <div data-mock-row=\"mentor-section\" data-title=\"A\" \
                  data-fields=\"Mentor Name=Prof. One;Mentor Name=Prof. Two\"></div>",
        ] {
            let data = parse_mentor(html, 0).expect("mentor parses");
            assert_eq!(data.mentor_name, None, "{html}");
            assert!(!data.sections.is_empty(), "sections stay verbatim");
        }
        // The same name repeated agrees and still lifts.
        let html = "<!-- MOCK FIXTURE -->\
            <div data-mock-row=\"mentor-section\" data-title=\"A\" \
                 data-fields=\"Mentor Name=Prof. Mock\"></div>\
            <div data-mock-row=\"mentor-section\" data-title=\"B\" \
                 data-fields=\"Mentor Name=Prof. Mock\"></div>";
        let data = parse_mentor(html, 0).expect("mentor parses");
        assert_eq!(data.mentor_name.as_deref(), Some("Prof. Mock"));
    }

    #[test]
    fn real_tab_pane_scopes_out_the_other_tabs() {
        // Invented names/values throughout. The Personal Details
        // and Fees Details panes ride in the same body; only the
        // Mentor-Mentee pane's label/value blocks may parse.
        let html = "<ul class=\"nav nav-tabs\">\
            <li><a href=\"#personal\" data-toggle=\"tab\">Personal Details</a></li>\
            <li><a href=\"#fees\" data-toggle=\"tab\">Fees Details</a></li>\
            <li class=\"active\"><a href=\"#mentor\" data-toggle=\"tab\">Mentor-Mentee</a></li></ul>\
            <div class=\"tab-content\">\
            <div id=\"personal\" class=\"tab-pane\"><label>Student Name</label><span>Invented Student</span></div>\
            <div id=\"fees\" class=\"tab-pane\"><label>Fees Paid</label><span>Invented Amount</span></div>\
            <div id=\"mentor\" class=\"tab-pane active\">\
            <div class=\"form-group\"><label>Mentor Name:</label>\
            <input type=\"text\" value=\"Prof. Invented Mentor\" readonly></div>\
            <div class=\"form-group\"><label>Department</label><span>Invented Department</span></div>\
            <input type=\"hidden\" name=\"token\" value=\"invented-secret\">\
            </div></div>";
        let data = parse_mentor(html, 0).expect("real mentor pane parses");
        assert_eq!(data.mentor_name.as_deref(), Some("Prof. Invented Mentor"));
        assert_eq!(data.sections.len(), 1);
        assert_eq!(data.sections[0].title, "Mentor-Mentee");
        let fields: Vec<(&str, &str)> = data.sections[0]
            .fields
            .iter()
            .map(|f| (f.label.as_str(), f.value.as_str()))
            .collect();
        assert_eq!(
            fields,
            [
                ("Mentor Name", "Prof. Invented Mentor"),
                ("Department", "Invented Department")
            ]
        );
        assert!(!format!("{data:?}").contains("invented-secret"));
    }

    #[test]
    fn real_fragment_and_empty_state() {
        // Heading-scoped fragment with dt/dd and a colon block.
        let html = "<div><h3>Mentor-Mentee</h3><dl>\
            <dt>Mentor Name</dt><dd>Prof. Invented Mentor</dd>\
            <dt>Mentee</dt><dd>Invented Student</dd></dl>\
            <p><b>Cabin:</b> Invented Cabin</p></div>";
        let data = parse_mentor(html, 0).expect("fragment parses");
        assert_eq!(data.mentor_name.as_deref(), Some("Prof. Invented Mentor"));
        assert_eq!(data.sections[0].fields.len(), 3);

        // Printed empty state: no sections, not drift.
        let html = "<a href=\"#m\">Mentor-Mentee</a>\
            <div id=\"m\"><table><tr><td colspan=\"2\">No records found</td></tr></table></div>";
        let data = parse_mentor(html, 0).expect("empty pane parses");
        assert_eq!(data.mentor_name, None);
        assert!(data.sections.is_empty());

        // The real empty pane: Session combobox, Counselling and
        // Attendance headings, a legend, no data table, no rows.
        // Empty sections and no invented mentor name.
        let html = "<a href=\"#m\">Mentor-Mentee</a>\
            <div id=\"m\"><label>Session</label>\
            <select><option selected>Invented Session</option></select>\
            <fieldset><legend>Invented Legend</legend>\
            <h4>Counselling Details</h4><h4>Attendance Details</h4>\
            </fieldset></div>";
        let data = parse_mentor(html, 0).expect("real empty pane parses");
        assert_eq!(data.mentor_name, None);
        assert!(data.sections.is_empty());

        // Tab printed, pane missing: drift, never the other tabs.
        let html = "<a href=\"#m\">Mentor-Mentee</a>\
            <div id=\"info\"><label>Mentor Name</label><span>Wrong Tab</span></div>";
        assert!(parse_mentor(html, 0).is_err());
    }
}
