//! Notice/News parser (dashboard widget; Announcement and
//! Notifications widgets reuse the row shape via
//! `parse_notice_rows`). Real structure captured 22 Dec 2026
//! (`docs/REAL-STRUCTURE-ANALYSIS-22DEC.md`): Notice/News is NOT a
//! table — 2 article blocks, each a printed date, a title link and
//! a "View Attachment" link. There is no separate notices menu.
//! A modal also auto-opens (iframe grid, no headers, 2 entries,
//! 1 per page); its inner shape was not captured, so this parser
//! reads the dashboard widget, not the modal. Announcement showed
//! 0 and Notifications printed "No records to display".
//!
//! Extraction anchors on the exact visible widget heading
//! (`Notice/News`, `Announcement`, `Notifications` — no synonym
//! labels), scopes to the next widget heading, and reads article
//! blocks in that scope: `<article>` blocks when printed, otherwise
//! each non-attachment title link starts a block (its date prints
//! before it, its "View Attachment" link after it). No table/list
//! header mapping is guessed. A scoped "No records to display" is
//! a legitimately empty widget; a heading with neither blocks nor
//! that text is unrecognised layout, never a silent empty list.
//!
//! Attachment URL is NEVER stored: the "View Attachment" label
//! survives (`url: None` always) and the host re-discovers the
//! target through the live session. Session hrefs are
//! session-scoped secrets-in-effect, and no href — public-looking
//! or not — is persisted from this parser.
//!
//! Mock fixture format remains the fallback for marked bodies.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{MAX_BODY_BYTES, MAX_ROWS, MockRow, PageBudget, mock_rows};
use crate::types::{Notice, NoticeAttachment, NoticesData};

pub const PAGE: &str = "notices";

pub fn parse_notices(html: &str, fetched_at_unix: u64) -> ErpResult<NoticesData> {
    let mut budget = PageBudget::new();
    Ok(NoticesData {
        notices: parse_notice_rows(PAGE, html, "notice", &mut budget)?,
        fetched_at_unix,
    })
}

/// Notice rows of one widget kind (`notice`, `announcement`,
/// `notification`): real HTML by exact heading anchor, mock rows as
/// fallback when the body carries the mock marker.
pub(crate) fn parse_notice_rows(
    page: &str,
    html: &str,
    kind: &str,
    budget: &mut PageBudget,
) -> ErpResult<Vec<Notice>> {
    if !crate::parsers::mock_html::has_mock_marker(html) {
        return real_notice_rows(page, html, kind);
    }
    let mut notices = Vec::new();
    for row in mock_rows(page, html, kind, budget)? {
        notices.push(parse_notice_row(page, &row)?);
    }
    Ok(notices)
}

/// Attachment from its printed label only. The URL is never stored
/// (see module docs): a mock `data-attachment-url` or a real href
/// alike is dropped, and a URL with no label leaves no attachment.
fn make_attachment(label: Option<String>) -> Option<NoticeAttachment> {
    label
        .filter(|label| !label.trim().is_empty())
        // A label that is itself a URL (session href printed as its
        // own text) is the attachment URL, never stored/surfaced.
        .filter(|label| {
            let lower = label.trim().to_ascii_lowercase();
            !lower.contains("://")
                && !lower.starts_with("www.")
                && !(lower.contains('?') && lower.contains('='))
        })
        .map(|label| NoticeAttachment {
            label: Some(label),
            url: None,
        })
}

fn parse_notice_row(page: &str, row: &MockRow) -> ErpResult<Notice> {
    Ok(Notice {
        id: row.opt_string("id"),
        title: row.require(page, "title")?.to_string(),
        date: row.opt_string("date"),
        category: row.opt_string("category"),
        body: row.opt_string("body"),
        attachment: make_attachment(row.opt_string("attachment-label")),
        source: row.opt_string("source"),
        expires_on: row.opt_string("expires"),
    })
}

// ---------------------------------------------------------------------------
// Real HTML extraction: exact heading anchor -> widget scope -> article
// blocks. Plain string scanning (no HTML parser dependency), bounded by
// the same body/row caps as the mock path. All searches run on an
// ASCII-lowercased copy whose byte offsets match the original, so slices
// come from the original body with its casing intact.
// ---------------------------------------------------------------------------

/// Exact visible widget heading per kind (22 Dec 2026 capture).
fn widget_label(kind: &str) -> &'static str {
    match kind {
        "announcement" => "announcement",
        "notification" => "notifications",
        _ => "notice/news",
    }
}

/// Other dashboard widget headings (22 Dec 2026 order): one of these
/// after the widget heading ends its scope, so another widget's
/// blocks/empty-state are never read as this widget's.
const OTHER_WIDGET_HEADINGS: &[&str] = &[
    "institute details",
    "announcement",
    "notifications",
    "today's time table",
    "class time table",
    "attendance",
    "exam time table",
    "placement details",
    "holiday details",
    "notice/news",
];

/// Longest single printed field worth retaining (a notice body).
const MAX_FIELD_BYTES: usize = 64 * 1024;

fn real_notice_rows(page: &str, html: &str, kind: &str) -> ErpResult<Vec<Notice>> {
    if html.len() > MAX_BODY_BYTES {
        return Err(ErpError::layout(
            page,
            format!("body exceeds {MAX_BODY_BYTES} byte parser cap"),
        ));
    }
    let lower = html.to_ascii_lowercase();
    let label = widget_label(kind);
    // Candidate heading occurrences printed as visible text (a menu
    // link can also print the label): earliest first; the first
    // candidate whose scope actually holds blocks or the empty
    // state wins.
    let mut from = 0;
    while let Some(hit) = lower.get(from..).and_then(|tail| tail.find(label)) {
        let pos = from + hit;
        from = pos + label.len();
        if !is_visible_label(html, pos, label.len()) {
            continue;
        }
        let scope = widget_scope(html, &lower, pos + label.len(), label);
        if let Some(notices) = parse_scope(page, scope)? {
            return Ok(notices);
        }
    }
    Err(ErpError::layout(
        page,
        format!("no recognised layout ({kind} widget heading/blocks not found)"),
    ))
}

/// True when the match is printed text, not an attribute value or a
/// substring of a longer word: a tag closes before it and a tag (or
/// a heading colon) follows it.
fn is_visible_label(html: &str, pos: usize, len: usize) -> bool {
    let before_ok = html
        .get(..pos)
        .is_some_and(|head| head.trim_end().ends_with('>'));
    let after_ok = html.get(pos + len..).is_some_and(|tail| {
        let tail = tail.trim_start();
        tail.starts_with('<') || tail.starts_with(':')
    });
    before_ok && after_ok
}

/// The widget's scope: from its heading to the next other-widget
/// heading (visible text), or the end of the body.
fn widget_scope<'a>(html: &'a str, lower: &str, start: usize, own_label: &str) -> &'a str {
    let mut end = html.len();
    for heading in OTHER_WIDGET_HEADINGS {
        if *heading == own_label {
            continue;
        }
        let mut from = start;
        while let Some(hit) = lower.get(from..).and_then(|tail| tail.find(heading)) {
            let pos = from + hit;
            if pos >= end {
                break;
            }
            if is_visible_label(html, pos, heading.len()) {
                end = pos;
                break;
            }
            from = pos + heading.len();
        }
    }
    html.get(start..end).unwrap_or_default()
}

/// Notices in one widget scope. `Ok(None)` when the scope holds
/// neither article blocks nor the empty state (the heading
/// candidate was a menu link, not the widget); `Ok(Some(vec![]))`
/// for the scoped "No records to display".
fn parse_scope(page: &str, scope: &str) -> ErpResult<Option<Vec<Notice>>> {
    let cleaned = strip_raw_and_comments(scope);
    let scope = cleaned.as_str();
    let lower = scope.to_ascii_lowercase();
    let article_starts: Vec<usize> = tag_starts(&lower, "article")
        .into_iter()
        .filter(|start| !opening_tag_hidden(scope, *start))
        .collect();
    if article_starts.len() > MAX_ROWS {
        return Err(ErpError::layout(
            page,
            format!("more than {MAX_ROWS} notices in one widget — refusing unbounded parse"),
        ));
    }
    let notices = if article_starts.is_empty() {
        parse_title_link_blocks(page, scope)?
    } else {
        let mut notices = Vec::new();
        for (index, &start) in article_starts.iter().enumerate() {
            let end = article_starts
                .get(index + 1)
                .copied()
                .unwrap_or(scope.len());
            let block = scope.get(start..end).unwrap_or_default();
            if let Some(notice) = parse_article_block(page, block)? {
                notices.push(notice);
            }
        }
        notices
    };
    if !notices.is_empty() {
        if notices.len() > MAX_ROWS {
            return Err(ErpError::layout(
                page,
                format!("more than {MAX_ROWS} notices in one widget — refusing unbounded parse"),
            ));
        }
        return Ok(Some(notices));
    }
    // Scoped empty state, exact wording, printed as visible text.
    let mut from = 0;
    while let Some(hit) = lower
        .get(from..)
        .and_then(|tail| tail.find("no records to display"))
    {
        let pos = from + hit;
        if is_visible_label(scope, pos, "no records to display".len()) {
            return Ok(Some(Vec::new()));
        }
        from = pos + 1;
    }
    Ok(None)
}

/// One `<article>` block: printed date, title link, "View
/// Attachment" link. `Ok(None)` for an empty-state block; a block
/// with an attachment but no title is drift.
fn parse_article_block(page: &str, block: &str) -> ErpResult<Option<Notice>> {
    let attachment_label = attachment_label(block);
    let title = title_anchors(block)
        .into_iter()
        .next()
        .map(|anchor| anchor.label);
    let text = text_lines(&strip_attachment_anchors(block));
    let lines: Vec<String> = text
        .lines()
        .map(clean_line)
        .filter(|line| !line.is_empty())
        .collect();
    let date = lines.iter().find_map(|line| find_date(line));
    let title = match title {
        Some(title) => strip_date_and_serial(&title, date.as_deref()),
        None => lines
            .iter()
            .find(|line| find_date(line).is_none() && !is_empty_state(line))
            .map(|line| strip_date_and_serial(line, date.as_deref()))
            .unwrap_or_default(),
    };
    if title.is_empty() || is_empty_state(&title) {
        if attachment_label.is_none() {
            return Ok(None);
        }
        return Err(ErpError::layout(
            page,
            "notice block has no title (layout drift)",
        ));
    }
    let body = lines
        .iter()
        .filter(|line| {
            let cleaned = strip_date_and_serial(line, date.as_deref());
            !cleaned.is_empty() && cleaned != title && !is_empty_state(&cleaned)
        })
        .cloned()
        .collect::<Vec<_>>()
        .join("\n");
    notice(page, title, date, body, attachment_label).map(Some)
}

/// Article blocks without `<article>` tags: each title link starts
/// a block; its date prints before it, its attachment link after
/// it (before the next title link).
fn parse_title_link_blocks(page: &str, scope: &str) -> ErpResult<Vec<Notice>> {
    let titles = title_anchors(scope);
    // Cap before materialising a notice per anchor: checking after
    // the loop let a hostile widget force unbounded joins first.
    if titles.len() > MAX_ROWS {
        return Err(ErpError::layout(
            page,
            format!("more than {MAX_ROWS} notices in one widget — refusing unbounded parse"),
        ));
    }
    let mut notices = Vec::new();
    for (index, anchor) in titles.iter().enumerate() {
        let pre_start = if index == 0 {
            0
        } else {
            titles.get(index - 1).map_or(0, |prev| prev.end)
        };
        let post_end = titles.get(index + 1).map_or(scope.len(), |next| next.start);
        let pre = scope.get(pre_start..anchor.start).unwrap_or_default();
        let post = scope.get(anchor.end..post_end).unwrap_or_default();
        // Date prints before the title; fall back to after it, then
        // to a date embedded in the title text itself.
        let pre_text = text_lines(&strip_attachment_anchors(pre));
        let post_text = text_lines(&strip_attachment_anchors(post));
        let date = find_date(&pre_text)
            .or_else(|| find_date(&post_text))
            .or_else(|| find_date(&anchor.label));
        let title = strip_date_and_serial(&anchor.label, date.as_deref());
        if title.is_empty() || is_empty_state(&title) {
            continue;
        }
        let body = post_text
            .lines()
            .map(clean_line)
            .filter(|line| {
                let cleaned = strip_date_and_serial(line, date.as_deref());
                !cleaned.is_empty() && cleaned != title && !is_empty_state(&cleaned)
            })
            .collect::<Vec<_>>()
            .join("\n");
        notices.push(notice(page, title, date, body, attachment_label(post))?);
    }
    Ok(notices)
}

fn notice(
    page: &str,
    title: String,
    date: Option<String>,
    body: String,
    attachment_label: Option<String>,
) -> ErpResult<Notice> {
    let body = (!body.is_empty() && body != title).then_some(body);
    for field in [
        title.as_str(),
        body.as_deref().unwrap_or_default(),
        date.as_deref().unwrap_or_default(),
        attachment_label.as_deref().unwrap_or_default(),
    ] {
        if field.len() > MAX_FIELD_BYTES {
            return Err(ErpError::layout(page, "notice field exceeds parser cap"));
        }
        if field.chars().any(char::is_control) {
            return Err(ErpError::layout(
                page,
                "notice field contains control characters",
            ));
        }
    }
    Ok(Notice {
        id: None,
        title,
        date,
        category: None,
        body,
        attachment: make_attachment(attachment_label),
        source: None,
        expires_on: None,
    })
}

/// A title-link anchor: byte span in its fragment and printed label.
struct TitleAnchor {
    start: usize,
    end: usize,
    label: String,
}

/// Anchors that can be notice titles: printed label present, not an
/// attachment/download affordance, not pagination/serial chrome.
fn title_anchors(fragment: &str) -> Vec<TitleAnchor> {
    anchors_with_spans(fragment)
        .into_iter()
        .filter_map(|(start, end, inner)| {
            let label = clean_line(&text_lines(&inner));
            let lowered = label.to_ascii_lowercase();
            let chrome = label.is_empty()
                || lowered.contains("attachment")
                || lowered.contains("download")
                || is_serial(&label)
                || matches!(
                    lowered.as_str(),
                    "next" | "previous" | "prev" | "first" | "last" | "view" | "view all"
                );
            (!chrome).then_some(TitleAnchor { start, end, label })
        })
        .collect()
}

/// The fragment's attachment label: an `<a>` whose printed label
/// names an attachment/download. The href is never read, let alone
/// stored.
fn attachment_label(fragment: &str) -> Option<String> {
    anchors(fragment).into_iter().find_map(|(_attrs, inner)| {
        let label = clean_line(&text_lines(&inner));
        let lowered = label.to_ascii_lowercase();
        (lowered.contains("attachment") || lowered.contains("download"))
            .then_some(label)
            .filter(|label| !label.is_empty())
    })
}

/// Offset of the `>` closing the tag at `start`, skipping `>` inside
/// quoted attribute values — an href like `?a="x>y"` must not leak
/// attribute text (a session URL fragment) into a title/body.
fn tag_close_at(fragment: &str, start: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (offset, byte) in fragment.get(start..)?.bytes().enumerate() {
        match quote {
            Some(open) if byte == open => quote = None,
            Some(_) => {}
            None if byte == b'"' || byte == b'\'' => quote = Some(byte),
            None if byte == b'>' => return Some(start + offset),
            None => {}
        }
    }
    None
}

/// True when an opening tag is not printed: `hidden` attribute,
/// inline `display:none` / `visibility:hidden`, or a padded
/// `type=" hidden "` — a hidden anchor/article invents no notice.
fn opening_tag_hidden(fragment: &str, start: usize) -> bool {
    let Some(close) = tag_close_at(fragment, start) else {
        return false;
    };
    let tag = fragment.get(start..close).unwrap_or_default();
    let lower = tag.to_ascii_lowercase();
    let compact: String = lower.chars().filter(|c| !c.is_whitespace()).collect();
    compact.contains("display:none")
        || compact.contains("visibility:hidden")
        || compact.contains("type=\"hidden\"")
        || compact.contains("type='hidden'")
        || lower
            .split(|c: char| c.is_whitespace() || c == '/')
            .any(|token| token == "hidden" || token.starts_with("hidden="))
}

/// Scope with comments and raw-text elements removed: a scripted or
/// commented-out anchor is text, never a notice.
fn strip_raw_and_comments(scope: &str) -> String {
    let lower = scope.to_ascii_lowercase();
    let mut out = String::with_capacity(scope.len());
    let mut index = 0;
    while index < scope.len() {
        let tail = lower.get(index..).unwrap_or_default();
        let opens = |tag: &str| {
            tail.starts_with(tag)
                && tail
                    .get(tag.len()..)
                    .is_none_or(|rest| rest.starts_with([' ', '\t', '\n', '\r', '/', '>']))
        };
        let raw = if tail.starts_with("<!-->") || tail.starts_with("<!--->") {
            // Abrupt comment closings end the comment at once.
            index += if tail.starts_with("<!-->") { 5 } else { 6 };
            out.push(' ');
            continue;
        } else if tail.starts_with("<!--") {
            Some("-->")
        } else if opens("<script") {
            Some("</script")
        } else if opens("<style") {
            Some("</style")
        } else if opens("<textarea") {
            Some("</textarea")
        } else if opens("<title") {
            Some("</title")
        } else {
            None
        };
        match raw {
            Some(close) => {
                // A raw-text close must be delimited (`</scriptx>`
                // is still script text — ending there would invent
                // notices from the script body); a comment also ends
                // at the incorrectly-closed `--!>`.
                let found = if close == "-->" {
                    let plain = tail.find("-->").map(|pos| pos + 3);
                    let bang = tail.find("--!>").map(|pos| pos + 4);
                    match (plain, bang) {
                        (Some(a), Some(b)) => Some(a.min(b)),
                        (Some(a), None) => Some(a),
                        (None, Some(b)) => Some(b),
                        (None, None) => None,
                    }
                    .map(|end| index + end)
                } else {
                    let mut search = index + 1;
                    loop {
                        let Some(offset) = lower.get(search..).and_then(|rest| rest.find(close))
                        else {
                            break None;
                        };
                        let at = search + offset;
                        let after = at + close.len();
                        if lower
                            .get(after..)
                            .is_none_or(|rest| rest.starts_with([' ', '\t', '\n', '\r', '/', '>']))
                        {
                            break Some(
                                lower
                                    .get(after..)
                                    .unwrap_or_default()
                                    .find('>')
                                    .map_or(scope.len(), |gt| after + gt + 1),
                            );
                        }
                        search = after;
                    }
                };
                match found {
                    Some(end) => index = end,
                    None => break,
                }
                out.push(' ');
            }
            None => {
                let ch_len = scope
                    .get(index..)
                    .unwrap_or_default()
                    .chars()
                    .next()
                    .map_or(1, char::len_utf8);
                out.push_str(scope.get(index..index + ch_len).unwrap_or_default());
                index += ch_len;
            }
        }
    }
    out
}

/// Byte offsets of every `<tag` start with a proper tag-name boundary.
fn tag_starts(lower: &str, tag: &str) -> Vec<usize> {
    let needle = format!("<{tag}");
    let mut starts = Vec::new();
    let mut from = 0;
    while let Some(hit) = lower.get(from..).and_then(|tail| tail.find(&needle)) {
        let at = from + hit;
        let boundary = lower
            .get(at + needle.len()..)
            .and_then(|tail| tail.chars().next())
            .is_some_and(|c| c.is_whitespace() || c == '>' || c == '/');
        if boundary {
            starts.push(at);
        }
        from = at + needle.len();
    }
    starts
}

/// Every `<a ...>inner</a>` in a fragment, as (start, end, inner HTML).
fn anchors_with_spans(fragment: &str) -> Vec<(usize, usize, String)> {
    let lower = fragment.to_ascii_lowercase();
    let mut found: Vec<(usize, usize, String)> = Vec::new();
    for start in tag_starts(&lower, "a") {
        // An anchor nested inside the previous anchor's span is the
        // same printed link, not a second notice; a hidden anchor
        // is not printed at all.
        if found.last().is_some_and(|(_, end, _)| start < *end)
            || opening_tag_hidden(fragment, start)
        {
            continue;
        }
        let Some(tag_close) = tag_close_at(fragment, start).map(|end| end - start) else {
            continue;
        };
        let inner_start = start + tag_close + 1;
        let inner_end = lower
            .get(inner_start..)
            .and_then(|tail| tail.find("</a>"))
            .map(|hit| inner_start + hit)
            .unwrap_or(fragment.len());
        let inner = fragment
            .get(inner_start..inner_end)
            .unwrap_or_default()
            .to_string();
        found.push((start, (inner_end + 4).min(fragment.len()), inner));
    }
    found
}

/// Every `<a ...>inner</a>` in a fragment, as (attribute text, inner HTML).
fn anchors(fragment: &str) -> Vec<(String, String)> {
    let lower = fragment.to_ascii_lowercase();
    let mut found = Vec::new();
    for start in tag_starts(&lower, "a") {
        if opening_tag_hidden(fragment, start) {
            continue;
        }
        let Some(tag_close) = tag_close_at(fragment, start).map(|end| end - start) else {
            continue;
        };
        let attrs = fragment
            .get(start + 2..start + tag_close)
            .unwrap_or_default()
            .to_string();
        let inner_start = start + tag_close + 1;
        let inner_end = lower
            .get(inner_start..)
            .and_then(|tail| tail.find("</a>"))
            .map(|hit| inner_start + hit)
            .unwrap_or(fragment.len());
        let inner = fragment
            .get(inner_start..inner_end)
            .unwrap_or_default()
            .to_string();
        found.push((attrs, inner));
    }
    found
}

/// Row HTML with attachment/download anchors removed, so their label
/// never leaks into the title or body.
fn strip_attachment_anchors(row: &str) -> String {
    let lower = row.to_ascii_lowercase();
    let mut out = String::with_capacity(row.len());
    let mut cursor = 0;
    for start in tag_starts(&lower, "a") {
        let Some(tag_close) = tag_close_at(row, start).map(|end| end - start) else {
            continue;
        };
        let inner_start = start + tag_close + 1;
        let inner_end = lower
            .get(inner_start..)
            .and_then(|tail| tail.find("</a>"))
            .map(|hit| inner_start + hit)
            .unwrap_or(row.len());
        let label = clean_line(&text_lines(
            row.get(inner_start..inner_end).unwrap_or_default(),
        ))
        .to_ascii_lowercase();
        if label.contains("attachment") || label.contains("download") {
            out.push_str(row.get(cursor..start).unwrap_or_default());
            cursor = (inner_end + 4).min(row.len());
        }
    }
    out.push_str(row.get(cursor..).unwrap_or_default());
    out
}

/// Visible text of a fragment: tags dropped (block tags become line
/// breaks), script/style content dropped, entities decoded.
fn text_lines(fragment: &str) -> String {
    let lower = fragment.to_ascii_lowercase();
    let mut out = String::with_capacity(fragment.len());
    let mut cursor = 0;
    while let Some(hit) = fragment.get(cursor..).and_then(|tail| tail.find('<')) {
        let at = cursor + hit;
        out.push_str(fragment.get(cursor..at).unwrap_or_default());
        let Some(close) = tag_close_at(fragment, at).map(|end| end - at) else {
            cursor = fragment.len();
            break;
        };
        let tag = lower.get(at + 1..at + close).unwrap_or_default();
        let name: String = tag
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        if (name == "script" || name == "style") && !tag.starts_with('/') {
            let end_tag = format!("</{name}>");
            cursor = lower
                .get(at..)
                .and_then(|tail| tail.find(&end_tag))
                .map(|hit| at + hit + end_tag.len())
                .unwrap_or(fragment.len());
            continue;
        }
        if matches!(
            name.as_str(),
            "br" | "p"
                | "div"
                | "li"
                | "article"
                | "tr"
                | "td"
                | "th"
                | "small"
                | "h1"
                | "h2"
                | "h3"
                | "h4"
        ) {
            out.push('\n');
        } else {
            out.push(' ');
        }
        cursor = at + close + 1;
    }
    out.push_str(fragment.get(cursor..).unwrap_or_default());
    decode_entities(&out)
}

/// One printed line: whitespace collapsed, trimmed, surrounding
/// separators a date/serial left behind removed by the caller.
fn clean_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// True for a bare serial cell (`1`, `2.`, `3)`).
fn is_serial(text: &str) -> bool {
    let trimmed = text.trim().trim_end_matches(['.', ')']);
    !trimmed.is_empty() && trimmed.bytes().all(|b| b.is_ascii_digit())
}

/// True for the ERP's exact empty-state wording (22 Dec 2026
/// capture: Notifications and Holiday Details print it verbatim).
fn is_empty_state(title: &str) -> bool {
    title.eq_ignore_ascii_case("no records to display")
}

/// Removes the extracted date (and a leading serial / `Date:` label)
/// from a title or body line, so each fact prints once.
fn strip_date_and_serial(text: &str, date: Option<&str>) -> String {
    let mut cleaned = text.to_string();
    if let Some(date) = date
        && let Some(at) = cleaned.find(date)
    {
        cleaned.replace_range(at..at + date.len(), " ");
    }
    let mut cleaned = clean_line(&cleaned);
    for prefix in ["Date:", "date:", "Dated:", "dated:"] {
        if let Some(rest) = cleaned.strip_prefix(prefix) {
            cleaned = rest.trim().to_string();
        }
    }
    // Leading serial: `1. Title`, `2) Title`.
    let digits: usize = cleaned.bytes().take_while(|b| b.is_ascii_digit()).count();
    // A serial is 1-2 digits; "2026. …" / "3.14 …" is title text.
    if (1..=2).contains(&digits)
        && cleaned
            .get(digits..)
            .is_some_and(|rest| rest.starts_with(['.', ')']))
    {
        cleaned = cleaned
            .get(digits + 1..)
            .unwrap_or_default()
            .trim()
            .to_string();
    }
    cleaned
        .trim_matches(|c: char| matches!(c, '-' | '–' | '|' | ':' | ' '))
        .to_string()
}

/// First printed date in a text, verbatim: `YYYY-MM-DD`,
/// `DD/MM/YYYY` (also `-`/`.`), `DD Mon YYYY`, `Mon DD, YYYY`.
/// Day/month ranges are sanity-checked so a course code or a serial
/// is not mistaken for a date.
fn find_date(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let digit_run = |from: usize| -> usize {
        let mut end = from;
        while bytes.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
        end
    };
    let number = |from: usize, to: usize| -> Option<u32> { text.get(from..to)?.parse().ok() };
    let mut index = 0;
    while index < bytes.len() {
        if !bytes.get(index).is_some_and(u8::is_ascii_digit) {
            index += 1;
            continue;
        }
        let first_end = digit_run(index);
        let first_len = first_end - index;
        // Numeric date: N sep N sep N.
        if let Some(sep) = bytes
            .get(first_end)
            .copied()
            .filter(|b| matches!(b, b'-' | b'/' | b'.'))
        {
            let second_start = first_end + 1;
            let second_end = digit_run(second_start);
            if second_end > second_start && bytes.get(second_end) == Some(&sep) {
                let third_start = second_end + 1;
                let third_end = digit_run(third_start);
                let (a, b, c) = (
                    number(index, first_end),
                    number(second_start, second_end),
                    number(third_start, third_end),
                );
                if let (Some(a), Some(b), Some(c)) = (a, b, c) {
                    // Real calendar dates only: 31/02/2026 is not a
                    // printed date to store.
                    let valid = if first_len == 4 {
                        a >= 1970 && c >= 1 && c <= days_in_month(a, b)
                    } else {
                        (third_end - third_start == 4 || third_end - third_start == 2)
                            && a >= 1
                            && a <= days_in_month(if c < 100 { 2000 + c } else { c }, b)
                    };
                    if valid {
                        return text.get(index..third_end).map(str::to_string);
                    }
                }
            }
        }
        // `DD Mon YYYY` / `DD-Mon-YYYY`.
        if (1..=2).contains(&first_len) {
            let rest = text.get(first_end..).unwrap_or_default();
            let rest = rest.strip_prefix(['-', ' ']).unwrap_or(rest);
            if let Some((month_len, month)) = month_name(rest) {
                let after = rest.get(month_len..).unwrap_or_default();
                let after = after
                    .strip_prefix(['-', ' ', ','])
                    .unwrap_or(after)
                    .trim_start();
                let year_end = after.bytes().take_while(|b| b.is_ascii_digit()).count();
                if year_end == 4
                    && number(index, first_end).is_some_and(|day| {
                        day >= 1
                            && after
                                .get(..year_end)
                                .and_then(|y| y.parse::<u32>().ok())
                                .is_some_and(|year| day <= days_in_month(year, month))
                    })
                {
                    let total = text.len() - after.len() + year_end;
                    return text.get(index..total).map(str::to_string);
                }
            }
        }
        index = first_end.max(index + 1);
    }
    // `Mon DD, YYYY`.
    let lower = text.to_ascii_lowercase();
    for month in MONTHS {
        let mut from = 0;
        while let Some(hit) = lower.get(from..).and_then(|tail| tail.find(month)) {
            let at = from + hit;
            // Word boundary: "xmay 5, 2026" is not May.
            if at > 0
                && text
                    .get(..at)
                    .and_then(|head| head.chars().last())
                    .is_some_and(|c| c.is_ascii_alphabetic())
            {
                from = at + month.len();
                continue;
            }
            let rest = text
                .get(at + month.len()..)
                .unwrap_or_default()
                .trim_start();
            let day_len = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
            if (1..=2).contains(&day_len) {
                let after = rest.get(day_len..).unwrap_or_default();
                let after = after.strip_prefix(',').unwrap_or(after).trim_start();
                let year_len = after.bytes().take_while(|b| b.is_ascii_digit()).count();
                let day_ok = rest
                    .get(..day_len)
                    .and_then(|d| d.parse::<u32>().ok())
                    .is_some_and(|day| {
                        day >= 1
                            && after
                                .get(..year_len)
                                .and_then(|y| y.parse::<u32>().ok())
                                .is_some_and(|year| day <= days_in_month(year, month_number(month)))
                    });
                if year_len == 4 && day_ok {
                    let total = text.len() - after.len() + year_len;
                    return text.get(at..total).map(str::to_string);
                }
            }
            from = at + month.len();
        }
    }
    None
}

const MONTHS: &[&str] = &[
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
    "jan",
    "feb",
    "mar",
    "apr",
    "jun",
    "jul",
    "aug",
    "sep",
    "sept",
    "oct",
    "nov",
    "dec",
];

/// Days in a month (0 for a non-month), leap years honoured.
fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => 0,
    }
}

fn month_number(name: &str) -> u32 {
    match name.get(..3).unwrap_or_default() {
        "jan" => 1,
        "feb" => 2,
        "mar" => 3,
        "apr" => 4,
        "may" => 5,
        "jun" => 6,
        "jul" => 7,
        "aug" => 8,
        "sep" => 9,
        "oct" => 10,
        "nov" => 11,
        "dec" => 12,
        _ => 0,
    }
}

/// `(length, month number)` of the month name starting `text`
/// (case-insensitive), when a non-letter follows it so `Marching`
/// is not March.
fn month_name(text: &str) -> Option<(usize, u32)> {
    let lower = text.to_ascii_lowercase();
    MONTHS
        .iter()
        .filter(|month| {
            lower.starts_with(**month)
                && lower
                    .get(month.len()..)
                    .and_then(|tail| tail.chars().next())
                    .is_none_or(|c| !c.is_ascii_alphabetic())
        })
        .max_by_key(|month| month.len())
        .map(|month| (month.len(), month_number(month)))
}

/// Decodes the entities ERP pages print (`&amp;`, `&nbsp;`, numeric);
/// unknown entities pass through verbatim.
fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(rest.get(..at).unwrap_or_default());
        let tail = rest.get(at..).unwrap_or_default();
        let Some(end) = tail.find(';').filter(|end| *end <= 10) else {
            out.push('&');
            rest = tail.get(1..).unwrap_or_default();
            continue;
        };
        let entity = tail.get(1..end).unwrap_or_default();
        let decoded = match entity {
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
            Some(ch) => {
                out.push(ch);
                rest = tail.get(end + 1..).unwrap_or_default();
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
