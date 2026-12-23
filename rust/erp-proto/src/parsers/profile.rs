//! Student Information parser (Academic menu). Identity fields are typed;
//! anything else the ERP shows rides in `extra` verbatim until verified —
//! except payment and credential fields, which never reach the cache:
//! payment is permanently out of the app (docs/ERP-DATA-LAYER.md), and a
//! secret printed on a drifted or hostile page must not be stored or
//! logged.
//!
//! Real-layout extraction: the page is a label/value block, so pairs are
//! read generically from table rows (`<td>Label</td><td>Value</td>`,
//! including two pairs per row), `dt`/`dd`, `<label>` + sibling/`for`
//! target (readonly inputs and selects included), two-child form blocks
//! and inline `Label: Value` text. Known labels map to the typed fields;
//! every other pair rides in `extra` under its printed label (the
//! identifier label is unverified — PRN vs roll — so only PRN/enrolment
//! spellings type into `prn` and a printed `Roll No` stays in `extra`
//! verbatim rather than being renamed). The block is recognised by a
//! Student Information heading, or by a name plus at least two other
//! typed fields; anything else is layout drift, never a silent empty
//! profile. Hidden/password inputs and `display:none` subtrees are never
//! read. The mock fixture format remains as a fallback for the invented
//! fixtures: see `parsers::mod` docs.
//!
//! Profile photo: no photo element is verified yet, so the seam at the
//! bottom of this file notes pattern metadata only (`PhotoPattern`),
//! never a src — see its section comment and the §26 photo checklist
//! in `docs/REAL-STRUCTURE-ASSUMPTIONS.md`.
//!
//! Typed identity/contact values carrying control characters are layout
//! drift (the value is never echoed in the error), as in
//! `exam_registration`. An absent, blank or conflicting optional value
//! stays `None` — never invented, never first-wins; a missing, blank or
//! conflicting name is drift, since a profile without a name is not a
//! profile to cache.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{
    MAX_ATTR_VALUE_BYTES, MAX_BODY_BYTES, MAX_FIELDS, PageBudget, has_mock_marker, mock_page_attr,
    parse_fields, require_mock_marker,
};
use crate::types::{LabelValue, PhotoPattern, PhotoSrcShape, StudentProfile};

pub const PAGE: &str = "profile";

pub fn parse_profile(html: &str, fetched_at_unix: u64) -> ErpResult<StudentProfile> {
    if html.len() > MAX_BODY_BYTES {
        return Err(ErpError::layout(
            PAGE,
            format!("body exceeds {MAX_BODY_BYTES} byte parser cap"),
        ));
    }
    if has_mock_marker(html) {
        parse_mock(html, fetched_at_unix)
    } else {
        parse_real(html, fetched_at_unix)
    }
}

fn parse_mock(html: &str, fetched_at_unix: u64) -> ErpResult<StudentProfile> {
    require_mock_marker(PAGE, html)?;
    let name = required_identity(html, "name")?;
    let mut budget = PageBudget::new();
    let mut extra = parse_fields(PAGE, mock_page_attr(html, "fields").as_deref(), &mut budget)?;
    extra.retain(|field| !is_stripped_field(&field.label));
    Ok(StudentProfile {
        name,
        prn: optional_identity(html, "prn")?,
        programme: optional_identity(html, "programme")?,
        branch: optional_identity(html, "branch")?,
        semester: optional_identity(html, "semester")?,
        division: optional_identity(html, "division")?,
        batch: optional_identity(html, "batch")?,
        email: optional_identity(html, "email")?,
        phone: optional_identity(html, "phone")?,
        extra,
        // The invented fixture format has no photo element; absent is
        // `None`, never a guessed pattern.
        photo_pattern: None,
        fetched_at_unix,
    })
}

/// The required identity value (the student's name): present, and free
/// of control characters. The value itself is never echoed in an error.
fn required_identity(html: &str, key: &str) -> ErpResult<String> {
    optional_identity(html, key)?
        .ok_or_else(|| ErpError::layout(PAGE, format!("profile missing data-mock-{key}")))
}

/// An optional identity/contact value: absent, blank or conflicting
/// stays `None` (the shared page-attribute reader withholds ambiguous
/// duplicates rather than picking first), but a printed value carrying
/// control characters is drift — storing it would pour raw controls
/// into the cache and any log that prints it. The value itself is
/// never echoed in the error.
fn optional_identity(html: &str, key: &str) -> ErpResult<Option<String>> {
    match mock_page_attr(html, key) {
        None => Ok(None),
        Some(value) if value.chars().any(char::is_control) => Err(ErpError::layout(
            PAGE,
            format!("data-mock-{key} identity contains control characters"),
        )),
        Some(value) => Ok(Some(value)),
    }
}

// ---------------------------------------------------------------------------
// Real-layout extraction: a small bounded DOM, then label/value pairs.
// ---------------------------------------------------------------------------

/// Most elements materialised from one body. Real ERP pages print a few
/// thousand at most; the body cap alone would allow ~1M tiny tags.
const MAX_ELEMENTS: usize = 100_000;
/// Deepest element nesting accepted; beyond it the page is drift, and
/// the cap also bounds every recursive walk below.
const MAX_DEPTH: usize = 512;
/// Most label/value pairs read from one block before refusing.
const MAX_PAIRS: usize = 2_048;
/// Longest label accepted as a label (chars). Longer first-cell text is
/// prose/layout, not a field name.
const MAX_LABEL_CHARS: usize = 80;
/// Longest value accepted from a two-child form block (chars): a layout
/// column holding the whole form must not pair with its neighbour.
const MAX_BLOCK_VALUE_CHARS: usize = 500;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Name,
    Prn,
    Programme,
    Branch,
    Semester,
    Division,
    Batch,
    Email,
    Phone,
}

impl Field {
    fn key(self) -> &'static str {
        match self {
            Field::Name => "name",
            Field::Prn => "prn",
            Field::Programme => "programme",
            Field::Branch => "branch",
            Field::Semester => "semester",
            Field::Division => "division",
            Field::Batch => "batch",
            Field::Email => "email",
            Field::Phone => "phone",
        }
    }
}

/// Printed label (normalised: lowercase alphanumeric tokens) to typed
/// field. Exact matches only, so `Father Name`, `Parent Mobile` and
/// `Personal Email` stay in `extra` under their printed labels instead
/// of being mistaken for the student's own. `Roll No` likewise stays in
/// `extra`: which identifier the ERP prints is unverified, and renaming
/// it to `prn` would invent that fact.
fn field_for_label(normalised: &str) -> Option<Field> {
    Some(match normalised {
        "name"
        | "student name"
        | "full name"
        | "student full name"
        | "candidate name"
        | "name of student"
        | "name of the student" => Field::Name,
        "prn"
        | "prn no"
        | "prn number"
        | "enrollment no"
        | "enrolment no"
        | "enrollment number"
        | "enrolment number"
        | "enrollment id"
        | "registration no"
        | "registration number"
        | "reg no"
        | "student id"
        | "student code" => Field::Prn,
        "programme" | "program" | "programme name" | "program name" | "course" | "course name"
        | "degree" | "degree programme" | "degree program" => Field::Programme,
        "branch" | "branch name" | "department" | "dept" | "specialization" | "specialisation"
        | "stream" => Field::Branch,
        "semester" | "sem" | "current semester" | "semester no" => Field::Semester,
        "division" | "div" | "section" | "class division" => Field::Division,
        "batch" | "batch no" | "batch number" => Field::Batch,
        "email" | "e mail" | "email id" | "e mail id" | "email address" | "mail id"
        | "student email" | "official email" | "college email" | "institute email" => Field::Email,
        "phone" | "phone no" | "phone number" | "mobile" | "mobile no" | "mobile number"
        | "contact" | "contact no" | "contact number" | "student mobile" | "student phone"
        | "cell no" => Field::Phone,
        _ => return None,
    })
}

fn parse_real(html: &str, fetched_at_unix: u64) -> ErpResult<StudentProfile> {
    let root = parse_dom(html)?;
    let pairs = extract_pairs(&root)?;
    if pairs.len() > MAX_PAIRS {
        return Err(ErpError::layout(
            PAGE,
            format!("more than {MAX_PAIRS} label/value pairs — refusing unbounded parse"),
        ));
    }

    let mut typed: Vec<(Field, String)> = Vec::new();
    let mut extra: Vec<LabelValue> = Vec::new();
    for (label, value) in pairs {
        if let Some(field) = field_for_label(&normalise_label(&label)) {
            typed.push((field, value));
        } else if is_stripped_field(&label) {
            // Payment/credential pair: dropped here, value never stored.
            continue;
        } else {
            if label.chars().any(char::is_control) || value.chars().any(char::is_control) {
                return Err(ErpError::layout(
                    PAGE,
                    "generic field contains control characters",
                ));
            }
            if value.len() > MAX_ATTR_VALUE_BYTES {
                return Err(ErpError::layout(
                    PAGE,
                    format!("generic field exceeds {MAX_ATTR_VALUE_BYTES} byte parser cap"),
                ));
            }
            if extra.len() >= MAX_FIELDS {
                return Err(ErpError::layout(
                    PAGE,
                    format!("more than {MAX_FIELDS} generic fields — refusing unbounded parse"),
                ));
            }
            extra.push(LabelValue { label, value });
        }
    }

    let values = |field: Field| -> Vec<String> {
        typed
            .iter()
            .filter(|(candidate, _)| *candidate == field)
            .map(|(_, value)| value.clone())
            .collect()
    };
    let name = resolve_typed(&values(Field::Name), Field::Name, true)?
        .ok_or_else(|| ErpError::layout(PAGE, "student information block missing student name"))?;
    let prn = resolve_typed(&values(Field::Prn), Field::Prn, false)?;
    let programme = resolve_typed(&values(Field::Programme), Field::Programme, false)?;
    let branch = resolve_typed(&values(Field::Branch), Field::Branch, false)?;
    let semester = resolve_typed(&values(Field::Semester), Field::Semester, false)?;
    let division = resolve_typed(&values(Field::Division), Field::Division, false)?;
    let batch = resolve_typed(&values(Field::Batch), Field::Batch, false)?;
    let email = resolve_typed(&values(Field::Email), Field::Email, false)?;
    let phone = resolve_typed(&values(Field::Phone), Field::Phone, false)?;

    // Recognition gate: a Student Information heading, or a name with
    // at least two other typed fields. A stray name pair on some other
    // page (dashboard greeting, menu chrome) is not a profile.
    let typed_present = [
        &prn, &programme, &branch, &semester, &division, &batch, &email, &phone,
    ]
    .iter()
    .filter(|value| value.is_some())
    .count();
    if !has_profile_heading(&root) && typed_present < 2 {
        return Err(ErpError::layout(
            PAGE,
            "no recognised student information block (heading absent)",
        ));
    }

    Ok(StudentProfile {
        name,
        prn,
        programme,
        branch,
        semester,
        division,
        batch,
        email,
        phone,
        extra,
        photo_pattern: photo_candidates(&root).single(),
        fetched_at_unix,
    })
}

/// One typed field from every printed value for its label: blank prints
/// (`-`, `NA`, empty) are absent, agreeing duplicates are the value,
/// conflicting duplicates are withheld (`None`, or drift for the name),
/// an oversized optional value is withheld rather than truncated, and
/// control characters are drift. The value is never echoed.
fn resolve_typed(values: &[String], field: Field, required: bool) -> ErpResult<Option<String>> {
    let mut distinct: Vec<&str> = Vec::new();
    let mut oversized = false;
    for value in values {
        if is_blank_print(value) {
            continue;
        }
        if value.chars().any(char::is_control) {
            return Err(ErpError::layout(
                PAGE,
                format!("{} identity contains control characters", field.key()),
            ));
        }
        if value.len() > MAX_ATTR_VALUE_BYTES {
            oversized = true;
            continue;
        }
        if !distinct.contains(&value.as_str()) {
            distinct.push(value.as_str());
        }
    }
    match distinct.as_slice() {
        [] if oversized && required => Err(ErpError::layout(
            PAGE,
            format!(
                "{} exceeds {MAX_ATTR_VALUE_BYTES} byte parser cap",
                field.key()
            ),
        )),
        [] => Ok(None),
        [only] => Ok(Some((*only).to_string())),
        _ if required => Err(ErpError::layout(
            PAGE,
            format!(
                "conflicting {} values in student information block",
                field.key()
            ),
        )),
        _ => Ok(None),
    }
}

/// How the ERP prints "nothing here": blank, a dash, or an NA marker.
fn is_blank_print(value: &str) -> bool {
    let value = value.trim();
    value.is_empty()
        || matches!(value, "-" | "--")
        || ["na", "n/a", "null", "nil"]
            .iter()
            .any(|marker| value.eq_ignore_ascii_case(marker))
}

/// Lowercase alphanumeric tokens joined by single spaces:
/// `E-Mail ID:` and `Email Id` normalise alike.
fn normalise_label(label: &str) -> String {
    let mut out = String::new();
    for token in label.split(|c: char| !c.is_alphanumeric()) {
        if token.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&token.to_ascii_lowercase());
    }
    out
}

const HEADING_PHRASES: &[&str] = &[
    "student information",
    "student info",
    "student profile",
    "my profile",
];

/// A heading element (or card-title block) naming the page. Menu links
/// do not count: the ERP sidebar names Student Information on every
/// page, so an `<a>`/`<li>` with that text proves nothing.
fn has_profile_heading(root: &Element) -> bool {
    fn walk(element: &Element) -> bool {
        if element.is_hidden() || matches!(element.tag.as_str(), "template" | "noscript") {
            return false;
        }
        let heading_tag = matches!(
            element.tag.as_str(),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "title"
        );
        let title_class = ["class", "id"].iter().any(|attr| {
            element.attr(attr).is_some_and(|value| {
                let value = value.to_ascii_lowercase();
                value.contains("title") || value.contains("heading") || value.contains("breadcrumb")
            })
        });
        // Text is only read for plausible heading elements, never for
        // every container (that would be quadratic on a deep page).
        if heading_tag || title_class {
            let text = normalise_label(&text_of(element));
            // A heading is short. A page-sized container that merely
            // carries a `title`-ish class and contains the phrase
            // somewhere in the sidebar chrome proves nothing.
            if text.chars().count() <= 200
                && HEADING_PHRASES.iter().any(|phrase| text.contains(phrase))
            {
                return true;
            }
        }
        // A card header is often a plain div/span/strong whose whole
        // text is the phrase.
        if matches!(
            element.tag.as_str(),
            "div" | "span" | "strong" | "b" | "p" | "td" | "th" | "legend"
        ) && descendant_elements(element) <= 2
            && HEADING_PHRASES.contains(&normalise_label(&text_of(element)).as_str())
        {
            return true;
        }
        element.children.iter().any(|child| match child {
            Node::Element(child) => walk(child),
            Node::Text(_) => false,
        })
    }
    walk(root)
}

// ---------------------------------------------------------------------------
// Label/value pair extraction over the DOM.
// ---------------------------------------------------------------------------

fn extract_pairs(root: &Element) -> ErpResult<Vec<(String, String)>> {
    // `for`-target lookup table, built once: searching the tree per
    // label would be quadratic on a label-stuffed hostile page.
    let mut by_id: std::collections::HashMap<&str, &Element> = std::collections::HashMap::new();
    collect_ids(root, &mut by_id);
    let mut pairs: Vec<(String, String)> = Vec::new();
    walk_pairs(root, &by_id, &mut pairs);
    // Nested markup reports the same pair through several strategies
    // (a table cell holding a label+span, a form block inside a row);
    // exact duplicates are one printed field. Distinct values under
    // one label are kept — conflict handling decides what they mean.
    let mut deduped: Vec<(String, String)> = Vec::new();
    for pair in pairs {
        if !deduped.contains(&pair) {
            deduped.push(pair);
        }
    }
    Ok(deduped)
}

fn collect_ids<'a>(
    element: &'a Element,
    by_id: &mut std::collections::HashMap<&'a str, &'a Element>,
) {
    // A `for` target inside a hidden/inert subtree is not printed
    // data, even though the target element itself carries no
    // `hidden` marker: indexing it would let a visible label read
    // a hidden control's value.
    if element.is_hidden() || matches!(element.tag.as_str(), "template" | "noscript") {
        return;
    }
    if let Some(id) = element.attr("id") {
        by_id.entry(id).or_insert(element);
    }
    for child in element.element_children() {
        collect_ids(child, by_id);
    }
}

fn walk_pairs(
    element: &Element,
    by_id: &std::collections::HashMap<&str, &Element>,
    pairs: &mut Vec<(String, String)>,
) {
    if element.is_hidden()
        || matches!(element.tag.as_str(), "template" | "noscript")
        || pairs.len() > MAX_PAIRS
    {
        return;
    }
    match element.tag.as_str() {
        "tr" => table_row_pairs(element, pairs),
        "dl" => definition_pairs(element, pairs),
        _ => {}
    }
    block_pair(element, pairs);
    inline_pair(element, pairs);

    // `<label>` pairs with its `for` target, an input it wraps, or the
    // next element sibling (the form-group shape).
    let children: Vec<&Element> = element.element_children().collect();
    for (index, child) in children.iter().enumerate() {
        if child.tag == "label" && !child.is_hidden() {
            label_pair(child, children.get(index + 1).copied(), by_id, pairs);
        }
    }
    for child in children {
        walk_pairs(child, by_id, pairs);
    }
}

fn push_pair(pairs: &mut Vec<(String, String)>, raw_label: &str, raw_value: &str) {
    if pairs.len() > MAX_PAIRS {
        return;
    }
    let Some(label) = clean_label(raw_label) else {
        return;
    };
    let value = clean_value(raw_value);
    // Table header furniture (`Field | Value`) is not a field.
    let normalised_label = normalise_label(&label);
    let normalised_value = normalise_label(&value);
    if matches!(
        normalised_label.as_str(),
        "field" | "label" | "particulars" | "parameter"
    ) && matches!(
        normalised_value.as_str(),
        "value" | "details" | "detail" | "information"
    ) {
        return;
    }
    if HEADING_PHRASES.contains(&normalised_label.as_str()) {
        return;
    }
    pairs.push((label, value));
}

/// A printed label, cleaned: whitespace collapsed, trailing colon /
/// required-marker stripped. `None` when the text cannot be a label
/// (prose, a number, a sentence) — layout text must not become a field.
fn clean_label(raw: &str) -> Option<String> {
    let text = collapse_ws(raw);
    let label = text
        .trim_end_matches([':', '*'])
        .trim()
        .trim_start_matches('*')
        .trim();
    if label.is_empty()
        || label.chars().count() > MAX_LABEL_CHARS
        || label.split_whitespace().count() > 8
        || !label.chars().any(char::is_alphabetic)
        || label.contains(['?', '!', ';', '='])
    {
        return None;
    }
    Some(label.to_string())
}

/// A printed value, cleaned: whitespace collapsed and the separator
/// colon some layouts print in the value cell (`: B.Tech`) stripped.
/// Colons inside the value (times, ratios) are untouched.
fn clean_value(raw: &str) -> String {
    let text = collapse_ws(raw);
    text.strip_prefix(':')
        .map_or(text.clone(), |rest| rest.trim().to_string())
}

fn collapse_ws(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `<tr><td>Label</td><td>Value</td>…</tr>`, two pairs per row included.
/// An all-`<th>` row is a header, not fields. A lone cell falls back to
/// inline `Label: Value` when the label is a known typed field.
fn table_row_pairs(row: &Element, pairs: &mut Vec<(String, String)>) {
    let cells: Vec<&Element> = row
        .element_children()
        .filter(|cell| matches!(cell.tag.as_str(), "td" | "th") && !cell.is_hidden())
        .collect();
    if cells.len() >= 2 && cells.iter().all(|cell| cell.tag == "th") {
        return;
    }
    let (chunks, remainder) = cells.as_chunks::<2>();
    for [label_cell, value_cell] in chunks {
        push_pair(pairs, &text_of(label_cell), &text_of(value_cell));
    }
    if let [only] = remainder {
        inline_known_pair(&text_of(only), pairs);
    }
}

fn definition_pairs(list: &Element, pairs: &mut Vec<(String, String)>) {
    let children: Vec<&Element> = list.element_children().collect();
    for (index, child) in children.iter().enumerate() {
        if child.tag == "dt"
            && !child.is_hidden()
            && let Some(value) = children
                .get(index + 1)
                .filter(|next| next.tag == "dd" && !next.is_hidden())
        {
            push_pair(pairs, &text_of(child), &text_of(value));
        }
    }
}

fn label_pair(
    label: &Element,
    next_sibling: Option<&Element>,
    by_id: &std::collections::HashMap<&str, &Element>,
    pairs: &mut Vec<(String, String)>,
) {
    // The label's own text, minus any wrapped control's value.
    let label_text = text_without_controls(label);
    let value = if let Some(target) = label
        .attr("for")
        .and_then(|id| by_id.get(id).copied())
        .filter(|target| !target.is_hidden())
    {
        text_of(target)
    } else if let Some(control) = first_control(label) {
        text_of(control)
    } else if let Some(sibling) = next_sibling.filter(|sibling| !sibling.is_hidden()) {
        text_of(sibling)
    } else {
        return;
    };
    push_pair(pairs, &label_text, &value);
}

/// Two-child form block: `<div class="row"><div>Label</div><div>Value
/// </div></div>` and its span/strong cousins. Guarded so layout columns
/// and menu chrome do not pair up: the label side must be leaf-like and
/// label-shaped, the value short, and the block must look like a form
/// row (label ends with a colon, a label-ish first child, or a
/// form/row/label class).
fn block_pair(element: &Element, pairs: &mut Vec<(String, String)>) {
    if !matches!(
        element.tag.as_str(),
        "div" | "li" | "p" | "section" | "article" | "fieldset"
    ) {
        return;
    }
    if element
        .children
        .iter()
        .any(|child| matches!(child, Node::Text(text) if !text.trim().is_empty()))
    {
        return;
    }
    let children: Vec<&Element> = element
        .element_children()
        .filter(|child| !child.is_hidden())
        .collect();
    let [label_side, value_side] = children.as_slice() else {
        return;
    };
    if descendant_elements(label_side) > 3 || descendant_elements(value_side) > 10 {
        return;
    }
    if first_control(label_side).is_some() {
        return;
    }
    let label_text = text_of(label_side);
    let value_text = text_of(value_side);
    if value_text.chars().count() > MAX_BLOCK_VALUE_CHARS {
        return;
    }
    let form_shaped = label_text.trim_end().ends_with(':')
        || matches!(
            label_side.tag.as_str(),
            "label" | "strong" | "b" | "span" | "dt" | "th"
        )
        || [element, label_side].iter().any(|node| {
            ["class", "id"].iter().any(|attr| {
                node.attr(attr).is_some_and(|value| {
                    let value = value.to_ascii_lowercase();
                    ["label", "form", "row", "field", "info"]
                        .iter()
                        .any(|marker| value.contains(marker))
                })
            })
        });
    if form_shaped {
        push_pair(pairs, &label_text, &value_text);
    }
}

/// Inline shapes: `<p><strong>Label:</strong> Value</p>` and a leaf
/// element printing `Label: Value` for a known typed field.
fn inline_pair(element: &Element, pairs: &mut Vec<(String, String)>) {
    if !matches!(element.tag.as_str(), "p" | "li" | "div" | "td" | "span") {
        return;
    }
    let children: Vec<&Element> = element.element_children().collect();
    if let [only] = children.as_slice()
        && matches!(only.tag.as_str(), "strong" | "b" | "label" | "span")
    {
        let label_text = text_of(only);
        let rest: String = element
            .children
            .iter()
            .filter_map(|child| match child {
                Node::Text(text) => Some(text.as_str()),
                Node::Element(_) => None,
            })
            .collect::<Vec<_>>()
            .join(" ");
        if !rest.trim().is_empty() {
            push_pair(pairs, &label_text, &rest);
            return;
        }
    }
    if children.is_empty() {
        inline_known_pair(&text_of(element), pairs);
    }
}

/// `Known Label: value` in one text run. Unknown labels are not split
/// here: prose with a colon is not a field.
fn inline_known_pair(text: &str, pairs: &mut Vec<(String, String)>) {
    let Some((label, value)) = text.split_once(':') else {
        return;
    };
    if field_for_label(&normalise_label(label)).is_some() {
        push_pair(pairs, label, value);
    }
}

fn descendant_elements(element: &Element) -> usize {
    element
        .element_children()
        .map(|child| 1 + descendant_elements(child))
        .sum()
}

fn first_control(element: &Element) -> Option<&Element> {
    for child in element.element_children() {
        if child.is_hidden() || matches!(child.tag.as_str(), "template" | "noscript") {
            continue;
        }
        if matches!(child.tag.as_str(), "input" | "select" | "textarea") {
            return Some(child);
        }
        if let Some(found) = first_control(child) {
            return Some(found);
        }
    }
    None
}

/// Visible text of a subtree: text nodes verbatim (inline spans join
/// without inventing spaces), a space at block boundaries, readonly
/// input/select/textarea values as printed. Hidden subtrees, password
/// and non-text inputs, buttons and SVG never contribute.
fn text_of(element: &Element) -> String {
    let mut out = String::new();
    collect_text(element, &mut out, true);
    out
}

fn text_without_controls(element: &Element) -> String {
    let mut out = String::new();
    collect_text(element, &mut out, false);
    out
}

fn collect_text(element: &Element, out: &mut String, controls: bool) {
    if element.is_hidden() {
        return;
    }
    match element.tag.as_str() {
        "script" | "style" | "svg" | "button" | "noscript" | "template" => return,
        "input" => {
            if controls
                && is_text_input(element)
                && let Some(value) = element.attr("value")
            {
                out.push(' ');
                out.push_str(value);
                out.push(' ');
            }
            return;
        }
        "select" => {
            if controls {
                let options: Vec<&Element> = element
                    .element_children()
                    .filter(|child| child.tag == "option")
                    .collect();
                let chosen = options
                    .iter()
                    .find(|option| option.attr("selected").is_some())
                    .or_else(|| options.first());
                if let Some(option) = chosen {
                    out.push(' ');
                    collect_children(option, out, controls);
                    out.push(' ');
                }
            }
            return;
        }
        "br" => {
            out.push(' ');
            return;
        }
        "img" => return,
        _ => {}
    }
    let block = matches!(
        element.tag.as_str(),
        "div"
            | "p"
            | "li"
            | "tr"
            | "td"
            | "th"
            | "dt"
            | "dd"
            | "section"
            | "article"
            | "table"
            | "ul"
            | "ol"
            | "dl"
            | "form"
            | "fieldset"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
    );
    if block {
        out.push(' ');
    }
    collect_children(element, out, controls);
    if block {
        out.push(' ');
    }
}

fn collect_children(element: &Element, out: &mut String, controls: bool) {
    for child in &element.children {
        match child {
            Node::Text(text) => out.push_str(text),
            Node::Element(child) => collect_text(child, out, controls),
        }
    }
}

/// Inputs whose printed value is profile data. Password/hidden values
/// are never read; checkbox/radio/submit values are not printed text.
fn is_text_input(element: &Element) -> bool {
    match element.attr("type") {
        None => true,
        Some(kind) => matches!(
            kind.to_ascii_lowercase().as_str(),
            "text" | "email" | "tel" | "number" | "date" | "search" | "url" | "readonly"
        ),
    }
}

// ---------------------------------------------------------------------------
// Bounded DOM for one page. No HTML-parser dependency (see mock_html):
// a tolerant tag scanner with implied closes for the unclosed
// td/tr/li shapes older ERP pages print. Hostile input degrades to
// layout drift, never a panic.
// ---------------------------------------------------------------------------

enum Node {
    Element(Element),
    Text(String),
}

struct Element {
    tag: String,
    attrs: Vec<(String, String)>,
    children: Vec<Node>,
}

impl Element {
    fn new(tag: &str) -> Self {
        Element {
            tag: tag.to_string(),
            attrs: Vec::new(),
            children: Vec::new(),
        }
    }

    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    fn element_children(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|child| match child {
            Node::Element(element) => Some(element),
            Node::Text(_) => None,
        })
    }

    fn is_hidden(&self) -> bool {
        if self.attr("hidden").is_some() {
            return true;
        }
        if self.tag == "input"
            && self
                .attr("type")
                .is_some_and(|kind| kind.eq_ignore_ascii_case("hidden"))
        {
            return true;
        }
        self.attr("style").is_some_and(|style| {
            // Attribute values are capped in the DOM builder, so an
            // over-cap style may have had its `display:none` cut off
            // the end: fail closed and treat it as hidden.
            if style.len() > MAX_ATTR_VALUE_BYTES {
                return true;
            }
            let style: String = style
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect::<String>()
                .to_ascii_lowercase();
            style.contains("display:none") || style.contains("visibility:hidden")
        })
    }
}

const VOID_TAGS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

fn parse_dom(html: &str) -> ErpResult<Element> {
    let bytes = html.as_bytes();
    let mut stack: Vec<Element> = vec![Element::new("#root")];
    let mut elements = 0usize;
    let mut index = 0usize;
    while index < bytes.len() {
        let Some(&byte) = bytes.get(index) else { break };
        if byte != b'<' {
            let end = find_byte(bytes, index, b'<').unwrap_or(bytes.len());
            push_text(&mut stack, &decode_entities(slice(html, index, end)));
            index = end;
            continue;
        }
        let rest = slice(html, index, bytes.len());
        if rest.starts_with("<!--") {
            index = match rest.get(4..).and_then(|tail| tail.find("-->")) {
                Some(end) => index + 4 + end + 3,
                None => bytes.len(),
            };
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") {
            index = match rest.find('>') {
                Some(end) => index + end + 1,
                None => bytes.len(),
            };
            continue;
        }
        if rest.starts_with("</") {
            let name_end = scan_tag_name(bytes, index + 2);
            let name = slice(html, index + 2, name_end).to_ascii_lowercase();
            close_element(&mut stack, &name);
            index = match rest.find('>') {
                Some(end) => index + end + 1,
                None => bytes.len(),
            };
            continue;
        }
        if !bytes
            .get(index + 1)
            .is_some_and(|next| next.is_ascii_alphabetic())
        {
            // A stray `<` in text is text.
            push_text(&mut stack, "<");
            index += 1;
            continue;
        }
        let name_end = scan_tag_name(bytes, index + 1);
        let tag = slice(html, index + 1, name_end).to_ascii_lowercase();
        let (attrs, self_closing, after) = parse_tag_attrs(html, name_end);
        index = after;
        elements += 1;
        if elements > MAX_ELEMENTS {
            return Err(ErpError::layout(
                PAGE,
                format!("more than {MAX_ELEMENTS} elements — refusing unbounded parse"),
            ));
        }
        if matches!(tag.as_str(), "script" | "style") {
            // Raw-text content is never profile data; skip it whole so
            // markup inside a script string cannot invent fields.
            index = skip_raw_text(html, index, &tag);
            continue;
        }
        apply_implied_closes(&mut stack, &tag);
        let mut element = Element::new(&tag);
        element.attrs = attrs;
        if matches!(tag.as_str(), "textarea" | "title") && !self_closing {
            let close = find_raw_close(html, index, &tag);
            let text_end = close.unwrap_or(bytes.len());
            element
                .children
                .push(Node::Text(decode_entities(slice(html, index, text_end))));
            index = close.map_or(bytes.len(), |at| skip_tag(html, at));
            push_element(&mut stack, element);
            continue;
        }
        if self_closing || VOID_TAGS.contains(&tag.as_str()) {
            push_element(&mut stack, element);
        } else {
            if stack.len() > MAX_DEPTH {
                return Err(ErpError::layout(
                    PAGE,
                    format!("element nesting deeper than {MAX_DEPTH} — refusing unbounded parse"),
                ));
            }
            stack.push(element);
        }
    }
    while stack.len() > 1 {
        if let Some(element) = stack.pop() {
            push_element(&mut stack, element);
        }
    }
    Ok(stack.pop().unwrap_or_else(|| Element::new("#root")))
}

fn slice(text: &str, start: usize, end: usize) -> &str {
    text.get(start..end).unwrap_or_default()
}

fn find_byte(bytes: &[u8], from: usize, needle: u8) -> Option<usize> {
    bytes
        .get(from..)?
        .iter()
        .position(|byte| *byte == needle)
        .map(|offset| from + offset)
}

fn scan_tag_name(bytes: &[u8], from: usize) -> usize {
    let mut index = from;
    while bytes
        .get(index)
        .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
    {
        index += 1;
    }
    index
}

fn push_text(stack: &mut [Element], text: &str) {
    if text.is_empty() {
        return;
    }
    if let Some(parent) = stack.last_mut() {
        // Coalesce adjacent text: a body of stray `<` bytes would
        // otherwise materialise one heap String per byte (millions
        // of nodes from a body under the byte cap).
        if let Some(Node::Text(existing)) = parent.children.last_mut() {
            existing.push_str(text);
        } else {
            parent.children.push(Node::Text(text.to_string()));
        }
    }
}

fn push_element(stack: &mut [Element], element: Element) {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(Node::Element(element));
    }
}

fn close_element(stack: &mut Vec<Element>, name: &str) {
    if name.is_empty() {
        return;
    }
    // Pop to the matching open element; unmatched closes are ignored,
    // exactly the tolerance old ERP markup needs.
    if let Some(position) = stack.iter().rposition(|element| element.tag == name) {
        while stack.len() > position {
            if let Some(element) = stack.pop() {
                push_element(stack, element);
            }
        }
    }
}

/// Unclosed-cell/list shapes: `<td>a<td>b`, `<li>a<li>b` and friends
/// imply the previous sibling's close.
fn apply_implied_closes(stack: &mut Vec<Element>, tag: &str) {
    let closes: &[&str] = match tag {
        "td" | "th" => &["td", "th"],
        "tr" => &["td", "th", "tr"],
        "thead" | "tbody" | "tfoot" => &["td", "th", "tr", "thead", "tbody", "tfoot"],
        "li" => &["li"],
        "dt" | "dd" => &["dt", "dd"],
        "option" => &["option"],
        "p" => &["p"],
        _ => &[],
    };
    while stack
        .last()
        .is_some_and(|top| closes.contains(&top.tag.as_str()))
    {
        if let Some(element) = stack.pop() {
            push_element(stack, element);
        } else {
            break;
        }
    }
}

/// Attributes from just past the tag name to the closing `>`: returns
/// the pairs (names lowercased, first occurrence wins, values
/// entity-decoded and capped), whether the tag self-closed, and the
/// index just past `>` (body end when unterminated).
fn parse_tag_attrs(html: &str, from: usize) -> (Vec<(String, String)>, bool, usize) {
    let bytes = html.as_bytes();
    let mut attrs: Vec<(String, String)> = Vec::new();
    let mut index = from;
    while index < bytes.len() {
        while bytes.get(index).is_some_and(|byte| is_html_ws(*byte)) {
            index += 1;
        }
        match bytes.get(index) {
            None => break,
            Some(b'>') => return (attrs, false, index + 1),
            Some(b'/') => {
                if bytes.get(index + 1) == Some(&b'>') {
                    return (attrs, true, index + 2);
                }
                index += 1;
            }
            Some(_) => {
                let name_start = index;
                while bytes
                    .get(index)
                    .is_some_and(|byte| !is_html_ws(*byte) && !matches!(byte, b'=' | b'>' | b'/'))
                {
                    index += 1;
                }
                let name = slice(html, name_start, index).to_ascii_lowercase();
                while bytes.get(index).is_some_and(|byte| is_html_ws(*byte)) {
                    index += 1;
                }
                let mut value = String::new();
                if bytes.get(index) == Some(&b'=') {
                    index += 1;
                    while bytes.get(index).is_some_and(|byte| is_html_ws(*byte)) {
                        index += 1;
                    }
                    match bytes.get(index) {
                        Some(quote @ (b'"' | b'\'')) => {
                            let value_start = index + 1;
                            let end = find_byte(bytes, value_start, *quote).unwrap_or(bytes.len());
                            value = decode_entities(slice(html, value_start, end));
                            index = (end + 1).min(bytes.len());
                        }
                        Some(_) => {
                            let value_start = index;
                            while bytes
                                .get(index)
                                .is_some_and(|byte| !is_html_ws(*byte) && *byte != b'>')
                            {
                                index += 1;
                            }
                            value = decode_entities(slice(html, value_start, index));
                        }
                        None => {}
                    }
                }
                // Cap stored values just past the field cap: a data-URI
                // image must not bloat the DOM, and an oversized input
                // value stays detectably oversized.
                if value.len() > MAX_ATTR_VALUE_BYTES + 1 {
                    let mut cut = MAX_ATTR_VALUE_BYTES + 1;
                    while cut > 0 && !value.is_char_boundary(cut) {
                        cut -= 1;
                    }
                    value.truncate(cut);
                }
                // The cap bounds retained attributes, but the ones
                // that decide visibility/secrecy/identity must
                // survive padding: 128 dummy attributes in front of
                // `type=password` (or `style=display:none`) must not
                // make a secret/hidden control read as printed text.
                const CRITICAL_ATTRS: &[&str] = &[
                    "type", "hidden", "style", "id", "for", "value", "selected", "src", "alt",
                    "title", "class", "role",
                ];
                if !name.is_empty()
                    && (attrs.len() < 128 || CRITICAL_ATTRS.contains(&name.as_str()))
                    && !attrs.iter().any(|(key, _)| *key == name)
                {
                    attrs.push((name, value));
                }
            }
        }
    }
    (attrs, false, bytes.len())
}

fn is_html_ws(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | 0x0c | b'\r')
}

/// Index of `</tag` at a tag delimiter, ASCII-case-insensitive.
fn find_raw_close(html: &str, from: usize, tag: &str) -> Option<usize> {
    let bytes = html.as_bytes();
    let mut index = from;
    while let Some(at) = find_byte(bytes, index, b'<') {
        let name_start = at + 2;
        let name_end = name_start + tag.len();
        if bytes.get(at + 1) == Some(&b'/')
            && slice(html, name_start, name_end).eq_ignore_ascii_case(tag)
            && bytes
                .get(name_end)
                .is_none_or(|byte| is_html_ws(*byte) || matches!(byte, b'/' | b'>'))
        {
            return Some(at);
        }
        index = at + 1;
    }
    None
}

fn skip_tag(html: &str, from: usize) -> usize {
    match find_byte(html.as_bytes(), from, b'>') {
        Some(end) => end + 1,
        None => html.len(),
    }
}

fn skip_raw_text(html: &str, from: usize, tag: &str) -> usize {
    match find_raw_close(html, from, tag) {
        Some(at) => skip_tag(html, at),
        None => html.len(),
    }
}

/// Entity decoding for text and attribute values: the named set ERP
/// pages print (`&nbsp;` above all) plus numeric references. Unknown
/// or malformed entities ride verbatim; each entity decodes once, so
/// `&amp;lt;` stays the literal text `&lt;`.
fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    const NAMED: &[(&str, char)] = &[
        ("&nbsp;", '\u{a0}'),
        ("&lt;", '<'),
        ("&gt;", '>'),
        ("&quot;", '"'),
        ("&apos;", '\''),
        ("&amp;", '&'),
    ];
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find('&') {
        out.push_str(slice(rest, 0, pos));
        let tail = slice(rest, pos, rest.len());
        if let Some((entity, decoded)) = NAMED.iter().find(|(entity, _)| tail.starts_with(entity)) {
            out.push(*decoded);
            rest = slice(tail, entity.len(), tail.len());
            continue;
        }
        if let Some((decoded, consumed)) = decode_numeric_entity(tail) {
            out.push(decoded);
            rest = slice(tail, consumed, tail.len());
            continue;
        }
        out.push('&');
        rest = slice(tail, 1, tail.len());
    }
    out.push_str(rest);
    out
}

fn decode_numeric_entity(tail: &str) -> Option<(char, usize)> {
    let body = tail.strip_prefix("&#")?;
    let (digits, radix) = match body.strip_prefix(['x', 'X']) {
        Some(hex) => (hex, 16),
        None => (body, 10),
    };
    let end = digits.find(';')?;
    if end == 0 || end > 8 {
        return None;
    }
    let code = u32::from_str_radix(slice(digits, 0, end), radix).ok()?;
    let decoded = char::from_u32(code)?;
    Some((decoded, tail.len() - digits.len() + end + 1))
}

// ---------------------------------------------------------------------------
// Profile-photo pattern seam (UNVERIFIED element — see PhotoPattern).
//
// Kunal's order (22 Dec 2026): the app shows the student's own ERP photo
// after login. No photo element was captured in the 22 Dec structure
// analysis, so this seam invents no structure and constructs no URL: it
// only notes pattern metadata for the next real analysis to confirm
// (docs/REAL-STRUCTURE-ASSUMPTIONS.md §26 photo checklist), and it
// fires only for exactly one non-chrome <img> carrying a photo label
// signal in alt/title/id/class. Zero or several candidates => `None`
// and the app keeps its initials placeholder: displaying an institute
// logo or a banner as the student's photo is the failure this gate
// exists to prevent. The raw src is never stored, logged or returned
// by the pattern path; `photo_src_live` hands it to the live session
// for one immediate origin-pinned fetch, exactly like a notice
// attachment href is re-discovered live and never persisted.
// ---------------------------------------------------------------------------

/// Most photo candidates materialised in one report.
const MAX_PHOTO_CANDIDATES: usize = 16;

/// Glued label markers naming a person's photo (`imgStudentPhoto`,
/// `profile-pic`, alt "Student Photograph"). Substring-matched on the
/// alphanumeric-only label text, like the credential markers below.
const PHOTO_LABEL_MARKERS: &[&str] = &[
    "photo",
    "photograph",
    "avatar",
    "profilepic",
    "profilepicture",
    "studentimage",
    "passportsize",
];

/// Chrome markers: nav/menu/logo furniture is never the student's
/// photo, whatever its alt text says. `header`/`footer` are chrome by
/// tag only, not by class: a Bootstrap `card-header` is exactly where
/// a profile photo would sit.
const CHROME_MARKERS: &[&str] = &["logo", "banner", "navbar", "sidebar", "menu", "icon"];

/// Pattern report for the next real structure analysis: candidate
/// metadata plus counts, so a capture can confirm which element (if
/// any) is the photo without recording any src or personal text.
/// Never cached as-is; `StudentProfile::photo_pattern` carries only
/// the single unambiguous candidate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhotoPatternReport {
    pub candidates: Vec<PhotoPattern>,
    pub total_imgs: usize,
    pub chrome_imgs: usize,
    pub unlabelled_imgs: usize,
    pub heading_present: bool,
}

impl PhotoPatternReport {
    /// The one unambiguous candidate, or `None` when zero/several.
    fn single(&self) -> Option<PhotoPattern> {
        match self.candidates.as_slice() {
            [only] => Some(only.clone()),
            _ => None,
        }
    }
}

/// Photo pattern metadata for one page body (analysis seam; the mock
/// fixture format has no photo element and reports empty).
pub fn photo_pattern_report(html: &str) -> ErpResult<PhotoPatternReport> {
    if html.len() > MAX_BODY_BYTES {
        return Err(ErpError::layout(
            PAGE,
            format!("body exceeds {MAX_BODY_BYTES} byte parser cap"),
        ));
    }
    if has_mock_marker(html) {
        return Ok(PhotoPatternReport {
            candidates: Vec::new(),
            total_imgs: 0,
            chrome_imgs: 0,
            unlabelled_imgs: 0,
            heading_present: false,
        });
    }
    let root = parse_dom(html)?;
    Ok(photo_candidates(&root))
}

/// The live src of the one unambiguous photo candidate, for one
/// immediate origin-pinned fetch by the signed-in session. `None`
/// unless the page parses as a recognised profile, exactly one
/// candidate exists, and its shape is fetchable (same-origin path or
/// absolute/protocol-relative URL — the client's origin pin refuses
/// anything off-origin before sending). A `data:` URI returns `None`:
/// inline-bytes handling stays unconfirmed until the real element is
/// captured. The returned value may be session-shaped: never cache,
/// log or persist it.
pub fn photo_src_live(html: &str) -> ErpResult<Option<String>> {
    if parse_profile(html, 0).is_err() {
        return Ok(None);
    }
    let root = parse_dom(html)?;
    // One entry per candidate (`None` = un-fetchable shape): two
    // candidates, one of them a `data:` URI, are still ambiguous —
    // returning the fetchable one would guess which img is the photo.
    let mut found: Vec<Option<String>> = Vec::new();
    collect_photo_srcs(&root, false, &mut found);
    match found.as_slice() {
        [Some(only)] => Ok(Some(only.clone())),
        _ => Ok(None),
    }
}

fn photo_candidates(root: &Element) -> PhotoPatternReport {
    let mut report = PhotoPatternReport {
        candidates: Vec::new(),
        total_imgs: 0,
        chrome_imgs: 0,
        unlabelled_imgs: 0,
        heading_present: has_profile_heading(root),
    };
    walk_imgs(root, false, &mut |img, chrome| {
        report.total_imgs += 1;
        if chrome {
            report.chrome_imgs += 1;
        } else if is_photo_labelled(img) {
            if report.candidates.len() < MAX_PHOTO_CANDIDATES {
                report.candidates.push(pattern_of(img));
            }
        } else {
            report.unlabelled_imgs += 1;
        }
    });
    report
}

fn collect_photo_srcs(element: &Element, chrome: bool, found: &mut Vec<Option<String>>) {
    walk_imgs(element, chrome, &mut |img, chrome| {
        if chrome || !is_photo_labelled(img) {
            return;
        }
        // Cap the candidate list: past one candidate the answer is
        // already `None`, so a page of labelled imgs must not
        // materialise every src.
        if found.len() > 1 {
            return;
        }
        let src = img
            .attr("src")
            .map(str::trim)
            .filter(|src| !src.is_empty())
            // A backslash path (`/\host/…`) is re-read as
            // protocol-relative by URL parsers, whitespace/control
            // can smuggle a scheme past a string origin pin, and an
            // over-cap src was truncated by the DOM builder — none
            // of those is a src to hand to the live fetch.
            .filter(|src| {
                src.len() <= MAX_ATTR_VALUE_BYTES
                    && !src
                        .chars()
                        .any(|c| c == '\\' || c.is_whitespace() || c.is_control())
            })
            .filter(|src| {
                matches!(
                    classify_src(src),
                    PhotoSrcShape::SameOriginPath
                        | PhotoSrcShape::AbsoluteUrl
                        | PhotoSrcShape::ProtocolRelative
                )
            })
            .map(str::to_string);
        found.push(src);
    });
}

/// Every visible `<img>` with whether it sits in page chrome (a
/// header/nav/footer ancestor, or a chrome marker on itself or an
/// ancestor's class/id). Hidden subtrees never contribute.
fn walk_imgs(element: &Element, chrome: bool, visit: &mut impl FnMut(&Element, bool)) {
    if element.is_hidden() || matches!(element.tag.as_str(), "template" | "noscript") {
        return;
    }
    let chrome = chrome
        || matches!(element.tag.as_str(), "header" | "nav" | "footer")
        || ["class", "id"].iter().any(|attr| {
            element
                .attr(attr)
                .is_some_and(|value| glued_contains_any(value, CHROME_MARKERS))
        });
    if element.tag == "img" {
        visit(element, chrome);
    }
    for child in element.element_children() {
        walk_imgs(child, chrome, visit);
    }
}

fn is_photo_labelled(img: &Element) -> bool {
    // A logo is chrome even when its alt mentions a photo.
    if ["alt", "title", "id", "class"].iter().any(|attr| {
        img.attr(attr)
            .is_some_and(|value| glued_contains_any(value, &["logo"]))
    }) {
        return false;
    }
    ["alt", "title", "id", "class"].iter().any(|attr| {
        img.attr(attr)
            .is_some_and(|value| glued_contains_any(value, PHOTO_LABEL_MARKERS))
    })
}

fn glued_contains_any(value: &str, markers: &[&str]) -> bool {
    let glued: String = value
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase();
    markers.iter().any(|marker| glued.contains(marker))
}

fn pattern_of(img: &Element) -> PhotoPattern {
    let src = img.attr("src").map(str::trim).unwrap_or_default();
    PhotoPattern {
        src_shape: classify_src(src),
        src_has_query: src.contains('?'),
        alt_present: img.attr("alt").is_some_and(|alt| !alt.trim().is_empty()),
        title_present: img
            .attr("title")
            .is_some_and(|title| !title.trim().is_empty()),
        width: printed_dimension(img.attr("width")),
        height: printed_dimension(img.attr("height")),
    }
}

fn classify_src(src: &str) -> PhotoSrcShape {
    let lower = src.to_ascii_lowercase();
    if src.is_empty() {
        PhotoSrcShape::Missing
    } else if lower.starts_with("data:") {
        PhotoSrcShape::DataUri
    } else if src.starts_with("//") {
        PhotoSrcShape::ProtocolRelative
    } else if lower.starts_with("http://") || lower.starts_with("https://") {
        PhotoSrcShape::AbsoluteUrl
    } else if src.contains(':') && !src.starts_with(['/', '.', '#', '?']) {
        // A scheme we do not fetch (javascript:, blob:, file:, …).
        // A colon later in a path segment stays a path.
        let scheme_end = src.find(':').unwrap_or(0);
        let first_slash = src.find('/').unwrap_or(usize::MAX);
        if scheme_end < first_slash {
            PhotoSrcShape::Other
        } else {
            PhotoSrcShape::SameOriginPath
        }
    } else {
        PhotoSrcShape::SameOriginPath
    }
}

/// A printed pixel dimension: plain digits only (`120`, not `120px`
/// or `50%`), bounded so a hostile attribute cannot claim absurdity
/// into the cache.
fn printed_dimension(value: Option<&str>) -> Option<u32> {
    let value = value?.trim();
    if value.is_empty() || !value.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    value.parse::<u32>().ok().filter(|n| *n <= 100_000)
}

// ---------------------------------------------------------------------------
// Payment / credential stripping (mock and real paths alike).
// ---------------------------------------------------------------------------

/// Label tokens that name a payment or credential column. Token
/// matching (not substring) keeps innocent labels intact: `Feedback`
/// is not a fee, `Secretary` is not a secret, and a postal `PIN` is
/// not a credential. Payment tokens mirror `exam_registration`, whose
/// generic `extra` strips the same columns.
const STRIPPED_LABEL_TOKENS: &[&str] = &[
    // Payment: permanently out of the app, never cached. Bank details
    // ride with it — an account number is not profile data to cache.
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
    "amount",
    "balance",
    "upi",
    "hdfc",
    "bank",
    "ifsc",
    "account",
    "invoice",
    "billing",
    "refund",
    "cvv",
    // Credentials/secrets: never stored, never logged.
    "password",
    "passwd",
    "passphrase",
    "passcode",
    "passkey",
    "otp",
    "totp",
    "pwd",
    "auth",
    "cookie",
    "csrf",
    "bearer",
    "secret",
    "token",
    "credential",
    "credentials",
    "username",
    "userid",
    "login",
];

/// Adjacent label-token pairs that name a credential (`API Key`,
/// `User Name`, …). A bare `Key` label is not stripped on its own.
const STRIPPED_LABEL_PAIRS: &[(&str, &str)] = &[
    ("pass", "word"),
    ("login", "pin"),
    ("atm", "pin"),
    ("security", "answer"),
    ("api", "key"),
    ("private", "key"),
    ("access", "key"),
    ("secret", "key"),
    ("auth", "key"),
    ("user", "name"),
    ("user", "id"),
    ("session", "id"),
    ("session", "token"),
    ("login", "id"),
    ("credit", "card"),
    ("debit", "card"),
    ("card", "number"),
    ("amount", "due"),
    ("amount", "paid"),
    ("amount", "payable"),
    ("amount", "outstanding"),
    ("amount", "balance"),
];

/// Glued spellings with no token boundary (`UserPassword`, `apiKey`).
/// Only long, unambiguous markers are substring-matched on the
/// alphanumeric-only label, so short markers cannot false-positive
/// inside innocent words (`Footpath` contains `otp`).
const STRIPPED_LABEL_MARKERS: &[&str] = &[
    "password",
    "passphrase",
    "passcode",
    "passkey",
    "credential",
    "apikey",
    "privatekey",
    "accesskey",
    "secretkey",
    // Glued payment/bank/credential spellings (`PaymentStatus`,
    // `BankAccount`, `AccountNumber`, `FeeAmount`, `UserName`):
    // token matching alone let these ride into `extra` verbatim.
    // Only long markers, so innocent words (`Feedback`) survive.
    "payment",
    "transaction",
    "receipt",
    "checkout",
    "gateway",
    "bankaccount",
    "accountnumber",
    "accountno",
    "ifsccode",
    "feeamount",
    "feespaid",
    "feepaid",
    "amountpaid",
    "amountdue",
    "payable",
    "unpaid",
    "upiid",
    "creditcard",
    "debitcard",
    "cardnumber",
    "username",
    "userid",
    "loginid",
    "otpcode",
    "sessionid",
    "accesstoken",
    "authtoken",
    "sessiontoken",
    "clientsecret",
    "appsecret",
    "sharedsecret",
    "csrftoken",
    "sessionkey",
    "userpasswd",
    "loginpassword",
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
            if STRIPPED_LABEL_PAIRS.contains(&(first.as_str(), second.as_str())))
    }) {
        return true;
    }
    let glued: String = tokens.concat();
    STRIPPED_LABEL_MARKERS
        .iter()
        .any(|marker| glued.contains(marker))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credential_and_payment_labels_are_stripped() {
        for label in [
            "Session ID",
            "Session Token",
            "API Key",
            "User Name",
            "Amount",
            "Balance",
            "Auth",
            "Cookie",
            "Password",
            "Pass Word",
            "Login PIN",
            "ClientSecret",
            "CsrfToken",
        ] {
            assert!(is_stripped_field(label), "{label} must be stripped");
        }
        // The academic session label itself is profile data.
        assert!(!is_stripped_field("Session"));
        assert!(!is_stripped_field("Feedback"));
    }

    #[test]
    fn critical_attrs_survive_padding() {
        let padding: String = (0..140).map(|i| format!(" data-x{i}=\"1\"")).collect();
        let tag = format!("<input{padding} type=\"password\" value=\"secret\">");
        let (attrs, _, _) = parse_tag_attrs(&tag, "<input".len());
        assert!(
            attrs
                .iter()
                .any(|(name, value)| name == "type" && value == "password"),
            "type=password must not be dropped by the attribute cap"
        );
    }
}
