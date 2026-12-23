//! Menu-label navigation: label → this session's encrypted href.
//!
//! Post-login URLs carry session-encrypted path segments
//! (docs/ERP-MECHANICS.md §1.3), so navigation is by visible label
//! only: after login the client reads the served menu, builds a
//! label → href map **for that session only**, and resolves each
//! `PageSpec`'s `NavSpec` label against it. The map lives in
//! memory, is never serialised (no `Serialize` derive — persisting
//! it is a compile error, not a policy), never logged (hrefs are
//! absent from `Debug`), and is discarded on session expiry.
//!
//! Excluded payment labels (`erp_proto::pagespec::
//! is_excluded_menu_label`, fail-closed: `Online Payment`,
//! `Payment History`, `Apply for Exam Fees` and their variants) are
//! never stored, in any section, under any spelling the matcher
//! recognises — so there is no href in this process that leads to a
//! payment page, and resolving one is a typed refusal. Section and
//! subsection heading anchors are likewise never stored or
//! resolved: in the portal a section click jumps straight to its
//! first child (`Academic > Student Related` → `Online Payment`),
//! so a heading href can be a payment href in disguise. Navigation
//! is by full real path — section > subsection > item label —
//! never by heading. Kunal's decision: no payment in the app,
//! ever; fees are read-only display.

use std::collections::{HashMap, HashSet};
use std::fmt;

use erp_proto::error::ErpError;
use erp_proto::pagespec::{MENU_SECTIONS, STUDENT_COMPLETE_DETAIL_TABS, is_excluded_menu_label};

use crate::html::{Event, normalise_label, scan};
use crate::url::Origin;

/// One discovered anchor: visible label + on-pin absolute href.
/// The href is session-scoped; `Debug` redacts it.
#[derive(Clone, PartialEq, Eq)]
pub struct Anchor {
    pub label: String,
    pub href: String,
}

impl fmt::Debug for Anchor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Anchor")
            .field("label", &self.label)
            .field("href", &"<redacted>")
            .finish()
    }
}

/// True when `label` names a menu section/subsection heading
/// (`Academic`, `Student Related`, `FeedBack`, …). Headings are
/// context only: a section click in the portal jumps to its first
/// child (`Student Related` → `Online Payment`), so a heading
/// anchor must never be stored or resolved.
pub fn is_menu_heading(label: &str) -> bool {
    let wanted = normalise_label(label);
    MENU_SECTIONS.iter().any(|(section, subsection, _)| {
        normalise_label(section) == wanted || normalise_label(subsection) == wanted
    })
}

/// Extract navigable anchors from a page: on-pin hrefs only,
/// excluded payment labels and menu heading anchors dropped,
/// empty/`#`/`javascript:` hrefs dropped by the origin pin.
/// Section context is tracked by [`MenuMap::discover`]; this flat
/// list serves tab/row discovery on a parent page.
pub fn discover_anchors(html: &str, page_url: &str, origin: &Origin) -> Vec<Anchor> {
    let mut events = scan(html);
    close_nested_anchors(&mut events);
    let mut anchors = Vec::new();
    let mut current: Option<(String, String)> = None; // (href, label-so-far)
    for event in &events {
        match event {
            Event::StartTag { name, .. } if name == "a" => {
                current = event
                    .attr("href")
                    .and_then(|href| origin.resolve(page_url, href))
                    .map(|href| (href, String::new()));
            }
            Event::EndTag { name } if name == "a" => {
                if let Some((href, raw_label)) = current.take() {
                    let label = raw_label.split_whitespace().collect::<Vec<_>>().join(" ");
                    if !label.is_empty()
                        && !is_excluded_menu_label("", &label)
                        && !is_menu_heading(&label)
                    {
                        anchors.push(Anchor { label, href });
                    }
                }
            }
            Event::Text(text) => {
                if let Some((_, label)) = current.as_mut() {
                    label.push_str(text);
                    label.push(' ');
                }
            }
            _ => {}
        }
    }
    // An anchor left unclosed at EOF is still an anchor in a browser.
    if let Some((href, raw_label)) = current.take() {
        let label = raw_label.split_whitespace().collect::<Vec<_>>().join(" ");
        if !label.is_empty() && !is_excluded_menu_label("", &label) && !is_menu_heading(&label) {
            anchors.push(Anchor { label, href });
        }
    }
    anchors
}

/// A browser closes an open `<a>` when a new one starts; mirror
/// that so the outer anchor is kept, not silently overwritten by
/// the inner one (which could carry a different href).
fn close_nested_anchors(events: &mut Vec<Event>) {
    let mut open = false;
    let mut out: Vec<Event> = Vec::with_capacity(events.len());
    for event in events.drain(..) {
        match &event {
            Event::StartTag { name, .. } if name == "a" => {
                if open {
                    out.push(Event::EndTag {
                        name: "a".to_string(),
                    });
                }
                open = true;
            }
            Event::EndTag { name } if name == "a" => open = false,
            _ => {}
        }
        out.push(event);
    }
    *events = out;
}

/// Find one anchor by label on a parent page (tab label, row
/// label): exact first, then normalised. Excluded labels are a
/// typed refusal, a missing label is drift — never a guessed URL.
pub fn resolve_anchor<'a>(
    anchors: &'a [Anchor],
    section: &str,
    label: &str,
) -> Result<&'a Anchor, ErpError> {
    if is_excluded_menu_label(section, label) {
        return Err(ErpError::ConfigurationError(format!(
            "menu label is excluded and never navigated: {label}"
        )));
    }
    if is_menu_heading(label) {
        return Err(ErpError::ConfigurationError(format!(
            "menu heading is never navigated: {label}"
        )));
    }
    // Exact first, then normalised — but the same label served
    // twice with different hrefs is ambiguous (the MenuMap rule):
    // first-one-wins could navigate to the wrong page.
    let wanted = normalise_label(label);
    let exact: Vec<&Anchor> = anchors.iter().filter(|a| a.label == label).collect();
    let matches: Vec<&Anchor> = if exact.is_empty() {
        anchors
            .iter()
            .filter(|a| normalise_label(&a.label) == wanted)
            .collect()
    } else {
        exact
    };
    match matches.as_slice() {
        [only] => Ok(*only),
        [] => Err(ErpError::layout(
            "menu",
            format!("label not found: {label}"),
        )),
        [first, rest @ ..] if rest.iter().all(|a| a.href == first.href) => Ok(*first),
        _ => Err(ErpError::layout(
            "menu",
            format!("label is ambiguous on the page: {label}"),
        )),
    }
}

/// Discover one parent-table row's popup href by its course-code
/// link text — the verified popup entry point (22 Dec 2026 real
/// check: Attendance Details' first cell and Internal Marks'
/// `Show` cell are links whose text is the course code).
///
/// Only a *navigable* href is returned, resolved on-pin against
/// `page_url`. Everything else is an honest refusal, never a
/// guess and never a request:
/// - no anchor labelled with the course code → layout drift
///   (the row is not on this page; the code is not echoed);
/// - the row link is `javascript:__doPostBack(...)`, a bare `#`
///   fragment, empty, or href-less → [`ErpError::ReconPending`]:
///   the popup is script/postback-driven and its mechanics are
///   captured at a sitting, not invented here;
/// - the same code links to two different targets (e.g. Theory
///   and Practical rows sharing a code), or to a navigable href
///   *and* a postback → layout drift: `course_code` alone cannot
///   disambiguate, and first-one-wins could open the wrong popup;
/// - an off-pin href → layout drift, never followed.
///
/// Duplicate anchors to the *same* href (responsive re-render)
/// are one target. A course code that is itself an excluded
/// payment label refuses by type, like every other label here.
///
/// The returned href is session-scoped: in-memory only, never
/// persisted or logged (it is absent from every error above).
pub fn discover_row_href(
    page: &str,
    html: &str,
    page_url: &str,
    origin: &Origin,
    course_code: &str,
) -> Result<String, ErpError> {
    if is_excluded_menu_label("", course_code) || is_menu_heading(course_code) {
        return Err(ErpError::ConfigurationError(
            "row label is excluded and never navigated".to_string(),
        ));
    }
    let wanted = normalise_label(course_code);
    if wanted.is_empty() {
        return Err(ErpError::InvalidArgument(
            "missing required argument: course_code".to_string(),
        ));
    }
    // Raw anchors, hrefs unfiltered: `discover_anchors` drops
    // `javascript:`/`#` hrefs, but here their *presence* is the
    // signal that the popup is postback-driven (ReconPending),
    // which must not read as "row not found" (drift).
    let mut events = scan(html);
    close_nested_anchors(&mut events);
    events.push(Event::EndTag {
        name: "a".to_string(),
    });
    let mut matches: Vec<Option<String>> = Vec::new(); // raw hrefs
    let mut current: Option<(Option<String>, String)> = None;
    for event in &events {
        match event {
            Event::StartTag { name, .. } if name == "a" => {
                current = Some((event.attr("href").map(str::to_string), String::new()));
            }
            Event::EndTag { name } if name == "a" => {
                if let Some((href, raw_label)) = current.take()
                    && normalise_label(&raw_label) == wanted
                {
                    matches.push(href);
                }
            }
            Event::Text(text) => {
                if let Some((_, label)) = current.as_mut() {
                    label.push_str(text);
                    label.push(' ');
                }
            }
            _ => {}
        }
    }
    if matches.is_empty() {
        return Err(ErpError::layout(
            page,
            "course-code row link not found on the parent page",
        ));
    }
    let mut navigable: Option<String> = None;
    let mut script_driven = false;
    for raw in &matches {
        let href = raw.as_deref().map(str::trim).unwrap_or_default();
        if href.is_empty()
            || href.starts_with('#')
            || href
                .get(.."javascript:".len())
                .is_some_and(|head| head.eq_ignore_ascii_case("javascript:"))
        {
            script_driven = true;
            continue;
        }
        let Some(resolved) = origin.resolve(page_url, href) else {
            return Err(ErpError::layout(
                page,
                "course-code row link leaves the ERP origin; not followed",
            ));
        };
        match &navigable {
            None => navigable = Some(resolved),
            Some(existing) if *existing == resolved => {}
            Some(_) => {
                return Err(ErpError::layout(
                    page,
                    "course-code row link is ambiguous on the parent page",
                ));
            }
        }
    }
    match (navigable, script_driven) {
        (Some(href), false) => Ok(href),
        (Some(_), true) => Err(ErpError::layout(
            page,
            "course-code row link is ambiguous on the parent page",
        )),
        (None, _) => Err(ErpError::ReconPending(page.to_string())),
    }
}

/// This session's label → href map. In-memory only; see module
/// docs. Keys are `(normalised section, normalised subsection,
/// normalised label)` — the full real menu path; a section-less
/// fallback entry exists only when the label is unique across the
/// whole menu.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct MenuMap {
    by_path: HashMap<(String, String, String), String>,
    /// Display `(section, subsection, label)` paths discovered, for
    /// diagnostics/UI. No hrefs, no payment items, no headings.
    labels: Vec<(String, String, String)>,
}

impl fmt::Debug for MenuMap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MenuMap")
            .field("labels", &self.labels)
            .finish_non_exhaustive()
    }
}

impl MenuMap {
    pub fn is_empty(&self) -> bool {
        self.by_path.is_empty()
    }

    pub fn len(&self) -> usize {
        self.labels.len()
    }

    /// `(section, subsection, label)` paths discovered, display form.
    pub fn labels(&self) -> &[(String, String, String)] {
        &self.labels
    }

    /// Build the map from a served page (dashboard/menu HTML).
    /// Path context: the most recent visible text (or heading
    /// anchor) naming a known menu section, then subsection;
    /// anchors before any heading are stored section-less. Payment
    /// labels, heading anchors and off-pin hrefs never enter — a
    /// heading anchor is context only, because a section click in
    /// the portal jumps to its first child (`Student Related` →
    /// `Online Payment`).
    pub fn discover(html: &str, page_url: &str, origin: &Origin) -> Self {
        let mut events = scan(html);
        close_nested_anchors(&mut events);
        // A browser closes an unclosed anchor at EOF; do the same.
        events.push(Event::EndTag {
            name: "a".to_string(),
        });
        let sections: Vec<String> = MENU_SECTIONS
            .iter()
            .map(|(section, _, _)| normalise_label(section))
            .collect();
        let subsections: Vec<String> = MENU_SECTIONS
            .iter()
            .map(|(_, subsection, _)| normalise_label(subsection))
            .collect();
        let mut map = Self::default();
        // (normalised, display) context for the current path.
        let mut current_section = (String::new(), String::new());
        let mut current_subsection = (String::new(), String::new());
        let mut current: Option<(String, String)> = None;
        // Label-only fallback candidates: normalised label -> href,
        // poisoned (None) when two different hrefs share the label.
        let mut fallback: HashMap<String, Option<String>> = HashMap::new();
        // Exact paths served twice with different hrefs are
        // ambiguous: poisoned, never last-one-wins.
        let mut ambiguous: HashSet<(String, String, String)> = HashSet::new();

        // A heading (plain text or anchor label) moves the path
        // context; it is never stored as a navigable item.
        fn apply_heading(
            display: &str,
            sections: &[String],
            subsections: &[String],
            current_section: &mut (String, String),
            current_subsection: &mut (String, String),
        ) -> bool {
            let normalised = normalise_label(display);
            if sections.contains(&normalised) {
                *current_section = (normalised, display.to_string());
                *current_subsection = (String::new(), String::new());
                true
            } else if subsections.contains(&normalised) {
                *current_subsection = (normalised, display.to_string());
                true
            } else {
                false
            }
        }

        for event in &events {
            match event {
                Event::StartTag { name, .. } if name == "a" => {
                    current = event
                        .attr("href")
                        .and_then(|href| origin.resolve(page_url, href))
                        .map(|href| (href, String::new()));
                }
                Event::EndTag { name } if name == "a" => {
                    if let Some((href, raw_label)) = current.take() {
                        let label = raw_label.split_whitespace().collect::<Vec<_>>().join(" ");
                        if label.is_empty() || is_excluded_menu_label(&current_section.1, &label) {
                            continue;
                        }
                        if apply_heading(
                            &label,
                            &sections,
                            &subsections,
                            &mut current_section,
                            &mut current_subsection,
                        ) {
                            // Heading anchor: context only, href
                            // dropped (it can point at Online
                            // Payment — the section's first child).
                            continue;
                        }
                        let key = (
                            current_section.0.clone(),
                            current_subsection.0.clone(),
                            normalise_label(&label),
                        );
                        if ambiguous.contains(&key) {
                            // Already poisoned; stays unresolvable.
                        } else if let Some(existing) = map.by_path.get(&key) {
                            if *existing != href {
                                map.by_path.remove(&key);
                                // Label removal is deferred to one
                                // pass below: retaining per
                                // duplicate is quadratic on a
                                // pathological menu page.
                                ambiguous.insert(key.clone());
                            }
                        } else {
                            map.labels.push((
                                current_section.1.clone(),
                                current_subsection.1.clone(),
                                label.clone(),
                            ));
                            map.by_path.insert(key, href.clone());
                        }
                        let label_key = normalise_label(&label);
                        match fallback.get(&label_key) {
                            None => {
                                fallback.insert(label_key, Some(href));
                            }
                            Some(Some(existing)) if *existing != href => {
                                fallback.insert(label_key, None);
                            }
                            _ => {}
                        }
                    }
                }
                Event::Text(text) => {
                    if let Some((_, label)) = current.as_mut() {
                        label.push_str(text);
                        label.push(' ');
                    } else {
                        let display = text.split_whitespace().collect::<Vec<_>>().join(" ");
                        apply_heading(
                            &display,
                            &sections,
                            &subsections,
                            &mut current_section,
                            &mut current_subsection,
                        );
                    }
                }
                _ => {}
            }
        }
        if !ambiguous.is_empty() {
            map.labels.retain(|(s, ss, l)| {
                !ambiguous.contains(&(normalise_label(s), normalise_label(ss), normalise_label(l)))
            });
        }
        for (label, href) in fallback {
            if let Some(href) = href {
                map.by_path
                    .entry((String::new(), String::new(), label))
                    .or_insert(href);
            }
        }
        map
    }

    /// Resolve a menu item by its full real path
    /// (`section > subsection > label`) to this session's href.
    /// Exact path first, then the same label under the section with
    /// no subsection context (flat menu HTML), then the unique-label
    /// fallback. Excluded payment labels and heading labels refuse
    /// by type; a missing label is drift (`UnrecognisedLayout`),
    /// never a guessed URL and never a heading/payment href.
    pub fn resolve(&self, section: &str, subsection: &str, label: &str) -> Result<&str, ErpError> {
        if is_excluded_menu_label(section, label) {
            return Err(ErpError::ConfigurationError(format!(
                "menu label is excluded and never navigated: {label}"
            )));
        }
        if is_menu_heading(label) {
            return Err(ErpError::ConfigurationError(format!(
                "menu heading is never navigated: {label}"
            )));
        }
        let label_key = normalise_label(label);
        self.by_path
            .get(&(
                normalise_label(section),
                normalise_label(subsection),
                label_key.clone(),
            ))
            .or_else(|| {
                self.by_path
                    .get(&(normalise_label(section), String::new(), label_key.clone()))
            })
            .or_else(|| self.by_path.get(&(String::new(), String::new(), label_key)))
            .map(String::as_str)
            .ok_or_else(|| {
                ErpError::layout(
                    "menu",
                    format!("label not found: {section} > {subsection} > {label}"),
                )
            })
    }

    /// True when this account's discovered menu actually carries
    /// the item at `section > subsection > label` — the
    /// menu-visibility gate for features (docs/
    /// WRITE-FORM-CAPTURE-22DEC.md: the menu varies by
    /// account/role, so a feature whose menu item is absent is
    /// hidden, never an assumed form). Same path matching as
    /// [`MenuMap::resolve`] (exact path, section-only, then
    /// unique-label fallback) but exposes no href. Payment and
    /// heading labels are never present, by construction.
    pub fn contains(&self, section: &str, subsection: &str, label: &str) -> bool {
        if is_excluded_menu_label(section, label) || is_menu_heading(label) {
            return false;
        }
        let label_key = normalise_label(label);
        self.by_path.contains_key(&(
            normalise_label(section),
            normalise_label(subsection),
            label_key.clone(),
        )) || self.by_path.contains_key(&(
            normalise_label(section),
            String::new(),
            label_key.clone(),
        )) || self
            .by_path
            .contains_key(&(String::new(), String::new(), label_key))
    }

    /// Distinct discovered labels that are known menu *items*
    /// ([`MENU_SECTIONS`], tabs excluded). The session layer
    /// refreshes its menu map from a fetched page only when this
    /// is at least 2: a tab page's course-code row links (or a
    /// receipt link) are anchors too, and counting raw anchors
    /// would let the first tab fetch replace the real menu with
    /// course codes, killing every later label resolution.
    pub fn menu_item_label_count(&self) -> usize {
        let known: HashSet<String> = MENU_SECTIONS
            .iter()
            .flat_map(|(_, _, items)| items.iter().map(|item| normalise_label(item)))
            .collect();
        self.labels
            .iter()
            .map(|(_, _, label)| normalise_label(label))
            .filter(|label| known.contains(label))
            .collect::<HashSet<_>>()
            .len()
    }

    /// True when this page carries the signed-in menu: at least two
    /// known menu/tab labels among its anchors. One stray label
    /// (a footer link, a help page mentioning "ADMIT CARD") is not
    /// a session. Heading and payment anchors never count.
    ///
    /// Classification only, wider than navigation: an anchor
    /// whose href is a WebForms `javascript:__doPostBack(…)`
    /// counts as a label signal (a postback menu is still a
    /// signed-in menu), and decoration around the label —
    /// nested span/icon text, icon-ligature tokens, badge
    /// counts, bullets/arrows — is stripped before matching.
    /// Neither makes the anchor navigable: [`MenuMap::discover`]
    /// and [`discover_anchors`] still drop postback hrefs, so
    /// no postback target is ever stored or resolved. Other
    /// `javascript:` hrefs (`void(0)` toggles), bare `#`
    /// fragments and off-pin hrefs do not count.
    pub fn page_looks_signed_in(html: &str, page_url: &str, origin: &Origin) -> bool {
        let known: HashSet<String> = MENU_SECTIONS
            .iter()
            .flat_map(|(_, _, items)| items.iter().map(|item| normalise_label(item)))
            .chain(
                STUDENT_COMPLETE_DETAIL_TABS
                    .iter()
                    .map(|tab| normalise_label(tab)),
            )
            .collect();
        // Distinct labels: the same known label twice (a repeated
        // footer/tab link) is one signal, not a session.
        let hits: HashSet<String> = classification_anchor_labels(html, page_url, origin)
            .into_iter()
            .filter(|label| known.contains(label))
            .collect();
        hits.len() >= 2
    }
}

/// Cleaned labels of anchors that may signal a signed-in menu
/// for classification: on-pin hrefs and WebForms
/// `__doPostBack` hrefs, decoration stripped
/// ([`clean_classification_label`]), payment and heading
/// labels dropped. Hrefs are not returned — nothing here is
/// navigable or stored.
fn classification_anchor_labels(html: &str, page_url: &str, origin: &Origin) -> Vec<String> {
    let mut events = scan(html);
    close_nested_anchors(&mut events);
    events.push(Event::EndTag {
        name: "a".to_string(),
    });
    let mut labels = Vec::new();
    let mut current: Option<String> = None; // label-so-far, eligible anchors only
    // Elements whose text is icon decoration, not label text
    // (`<span class="material-icons">schedule</span>`): a stack
    // of open tag names inside such an element.
    let mut ignored: Vec<String> = Vec::new();
    for event in &events {
        match event {
            Event::StartTag { name, .. } if name == "a" && ignored.is_empty() => {
                current = event.attr("href").and_then(|href| {
                    (origin.resolve(page_url, href).is_some() || is_do_postback_href(href))
                        .then(String::new)
                });
            }
            Event::StartTag { name, .. } => {
                if current.is_some() && (!ignored.is_empty() || has_icon_class(event)) {
                    ignored.push(name.clone());
                }
            }
            Event::EndTag { name } if ignored.last().is_some_and(|open| open == name) => {
                ignored.pop();
            }
            Event::EndTag { name } if name == "a" => {
                if let Some(raw_label) = current.take() {
                    let label = clean_classification_label(&raw_label);
                    if !label.is_empty()
                        && !is_excluded_menu_label("", &label)
                        && !is_menu_heading(&label)
                    {
                        labels.push(label);
                    }
                }
            }
            Event::Text(text) => {
                if ignored.is_empty()
                    && let Some(label) = current.as_mut()
                {
                    // Cap: a menu label is a few words; a
                    // pathological anchor must not accumulate
                    // the whole page.
                    if label.len() < 1024 {
                        label.extend(text.chars().take(1024));
                        label.push(' ');
                    }
                }
            }
            _ => {}
        }
    }
    labels
}

/// True when an element's class marks it as an icon
/// (Material Icons/Symbols ligature spans, Font Awesome
/// `<i>`s, `*-icon`/`icon-*` classes): its text is a glyph
/// name, never label text. A class that also says `label`
/// is a label element, not an icon.
fn has_icon_class(event: &Event) -> bool {
    let Some(class) = event.attr("class") else {
        return false;
    };
    let tokens: Vec<String> = class
        .split_whitespace()
        .map(str::to_ascii_lowercase)
        .collect();
    if tokens.iter().any(|token| token.contains("label")) {
        return false;
    }
    tokens.iter().any(|token| {
        token.starts_with("material-")
            || token.starts_with("fa-")
            || matches!(token.as_str(), "fa" | "fas" | "far" | "fab" | "icon")
            || token.starts_with("icon-")
            || token.ends_with("-icon")
    })
}

/// True for `javascript:__doPostBack('<target>',…)` hrefs
/// (either quote style, whitespace tolerated, non-empty
/// target). Any other script href is not a postback menu
/// item and never counts toward signed-in classification.
fn is_do_postback_href(href: &str) -> bool {
    let href = href.trim();
    let Some(script) = href
        .get(..11)
        .filter(|scheme| scheme.eq_ignore_ascii_case("javascript:"))
        .and_then(|_| href.get(11..))
    else {
        return false;
    };
    let Some(args) = script
        .trim()
        .strip_prefix("__doPostBack")
        .map(str::trim_start)
        .and_then(|rest| rest.strip_prefix('('))
        .map(str::trim_start)
    else {
        return false;
    };
    let Some(quote) = args.chars().next().filter(|c| matches!(c, '\'' | '"')) else {
        return false;
    };
    let Some(rest) = args.get(quote.len_utf8()..) else {
        return false;
    };
    // A non-empty quoted target, then the argument separator
    // or the closing paren.
    match rest.split_once(quote) {
        Some((target, after)) => {
            !target.is_empty()
                && !target.contains('\\')
                && matches!(after.trim_start().chars().next(), Some(',' | ')'))
        }
        None => false,
    }
}

/// Normalised label with menu decoration stripped: icon
/// elements' text is already excluded by the scan, so what
/// remains is token decoration — bullets/arrows and other punctuation
/// (trimmed from token edges, dropped when a token is all
/// punctuation), icon-ligature tokens (`calendar_month`,
/// `chevron_right`: underscore-bearing, which no known label
/// token is), badge counts (`2`, `(2)`) and single-character
/// glyphs at either end. Alphabetic words are never stripped:
/// an icon word that is also a label word (`Assignment`)
/// must not eat the label.
fn clean_classification_label(raw: &str) -> String {
    let mut tokens: Vec<&str> = raw
        .split_whitespace()
        .map(|token| token.trim_matches(|c: char| !c.is_ascii_alphanumeric()))
        .filter(|token| !token.is_empty())
        .collect();
    let is_decoration = |token: &str| {
        token.contains('_')
            || token.chars().count() == 1
            || token.chars().all(|c| c.is_ascii_digit())
    };
    while tokens.first().is_some_and(|token| is_decoration(token)) {
        tokens.remove(0);
    }
    while tokens.last().is_some_and(|token| is_decoration(token)) {
        tokens.pop();
    }
    normalise_label(&tokens.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "https://mitaoe.mastersofterp.in/enc-session/home";

    /// Real menu shape (22 Dec 2026): section/subsection headings
    /// (one as an anchor, as the portal renders the section click
    /// that jumps to Online Payment), the three payment items in
    /// their real positions, then navigable items by full path.
    fn menu_html() -> &'static str {
        r#"<html><body>
        <div>Academic</div>
        <a href="/enc-a/online-payment">Student Related</a>
        <a href="/enc-a/online-payment">Online Payment</a>
        <a href="/enc-a/payment-history">Payment History</a>
        <a href="/enc-a/my-time-table">My Time Table</a>
        <a href="/enc-a/student-complete-detail">Student Complete Detail</a>
        <a href="/enc-a/apply-exam-fees">Apply for Exam Fees</a>
        <a href="/enc-a/assignment-marks">Assignment Marks</a>
        <div>FeedBack</div>
        <a href="/enc-a/feedback-submission">Feedback Submission</a>
        <div>Attendance Management</div>
        <a href="/enc-a/od-apply">OD Apply by Student</a>
        <div>Examination</div>
        <div>Student Related</div>
        <a href="/enc-a/exam-registration">EXAM REGISTRATION</a>
        <a href="/enc-a/admit-card">ADMIT CARD</a>
        <div>Administration</div>
        <div>Grievance Redressal</div>
        <a href="/enc-a/transaction">Transaction</a>
        <a href="https://other.mastersofterp.in/enc">Student Elective Registration</a>
        <a href="javascript:void(0)">Student Course Registration</a>
        </body></html>"#
    }

    #[test]
    fn discovery_resolves_by_full_real_path_never_payment_never_heading() {
        let origin = Origin::erp();
        let map = MenuMap::discover(menu_html(), PAGE, &origin);
        // Exact paths resolve to this session's hrefs.
        for (section, subsection, label, href) in [
            (
                "Academic",
                "Student Related",
                "My Time Table",
                "https://mitaoe.mastersofterp.in/enc-a/my-time-table",
            ),
            (
                "Academic",
                "Student Related",
                "Student Complete Detail",
                "https://mitaoe.mastersofterp.in/enc-a/student-complete-detail",
            ),
            (
                "Academic",
                "Student Related",
                "Assignment Marks",
                "https://mitaoe.mastersofterp.in/enc-a/assignment-marks",
            ),
            (
                "Academic",
                "FeedBack",
                "Feedback Submission",
                "https://mitaoe.mastersofterp.in/enc-a/feedback-submission",
            ),
            (
                "Academic",
                "Attendance Management",
                "OD Apply by Student",
                "https://mitaoe.mastersofterp.in/enc-a/od-apply",
            ),
            (
                "Examination",
                "Student Related",
                "EXAM REGISTRATION",
                "https://mitaoe.mastersofterp.in/enc-a/exam-registration",
            ),
            (
                "Examination",
                "Student Related",
                "admit  card",
                "https://mitaoe.mastersofterp.in/enc-a/admit-card",
            ),
            (
                "Administration",
                "Grievance Redressal",
                "Transaction",
                "https://mitaoe.mastersofterp.in/enc-a/transaction",
            ),
        ] {
            assert_eq!(
                map.resolve(section, subsection, label).expect(label),
                href,
                "{section} > {subsection} > {label}"
            );
        }
        // Exactly the 8 navigable items entered; payment items and
        // headings did not.
        assert_eq!(map.len(), 8, "{:?}", map.labels());
        assert_eq!(map.menu_item_label_count(), 8);
        // A tab page's course-code row links are anchors, not a
        // menu: the refresh guard must read them as zero.
        let tab = MenuMap::discover(
            "<a href='/enc/a'>2310212T</a><a href='/enc/b'>2310218T</a>\
             <a href='/enc/c'>Attendance Details</a>",
            PAGE,
            &origin,
        );
        assert_eq!(tab.menu_item_label_count(), 0);
        assert!(
            map.labels()
                .iter()
                .all(|(_, _, label)| !is_excluded_menu_label("", label) && !is_menu_heading(label)),
            "{:?}",
            map.labels()
        );
        // The three real payment labels (and variants) refuse by
        // type, in any section — never resolve.
        for label in [
            "Online Payment",
            "Payment History",
            "Apply for Exam Fees",
            "Online Payment Hostel",
            "Pay Now",
        ] {
            for section in ["Academic", "Examination", "Renamed"] {
                assert!(
                    matches!(
                        map.resolve(section, "Student Related", label),
                        Err(ErpError::ConfigurationError(_))
                    ),
                    "{section}/{label} must refuse"
                );
            }
        }
        // Headings refuse too: the Student Related heading anchor
        // pointed at Online Payment and was dropped, not stored.
        for heading in [
            "Academic",
            "Student Related",
            "FeedBack",
            "Attendance Management",
            "Examination",
            "Administration",
            "Grievance Redressal",
        ] {
            assert!(
                matches!(
                    map.resolve("Academic", "Student Related", heading),
                    Err(ErpError::ConfigurationError(_))
                ),
                "{heading} must refuse"
            );
        }
        // Off-pin and javascript: anchors never entered the map.
        assert!(
            map.resolve(
                "Academic",
                "Student Related",
                "Student Elective Registration"
            )
            .is_err()
        );
        assert!(
            map.resolve("Academic", "Student Related", "Student Course Registration")
                .is_err()
        );
        // Hrefs never appear in Debug.
        let shown = format!("{map:?}");
        assert!(!shown.contains("enc-a"), "{shown}");
        assert!(shown.contains("OD Apply by Student"), "{shown}");
    }

    #[test]
    fn duplicate_path_with_different_hrefs_is_ambiguous() {
        let origin = Origin::erp();
        let html = "<div>Academic</div><div>Student Related</div>            <a href='/enc-a/one'>My Time Table</a>            <a href='/enc-a/two'>My Time Table</a>";
        let map = MenuMap::discover(html, PAGE, &origin);
        assert!(
            map.resolve("Academic", "Student Related", "My Time Table")
                .is_err()
        );
        assert!(!MenuMap::page_looks_signed_in(
            "<a href='/x'>ADMIT CARD</a><a href='/y'>ADMIT CARD</a>",
            PAGE,
            &origin
        ));
    }

    #[test]
    fn resolve_anchor_refuses_ambiguous_duplicate_labels() {
        let origin = Origin::erp();
        let anchors = discover_anchors(
            "<a href='/enc/one'>ADMIT CARD</a><a href='/enc/two'>ADMIT CARD</a>",
            PAGE,
            &origin,
        );
        assert!(resolve_anchor(&anchors, "Examination", "ADMIT CARD").is_err());
        let same = discover_anchors(
            "<a href='/enc/one'>ADMIT CARD</a><a href='/enc/one'>ADMIT CARD</a>",
            PAGE,
            &origin,
        );
        assert!(resolve_anchor(&same, "Examination", "ADMIT CARD").is_ok());
    }

    #[test]
    fn row_href_discovery_navigable_only_honest_refusals() {
        let origin = Origin::erp();
        let page = "attendance_history";
        // Verified shape: course-code link cell among other rows.
        let html = "<table><tr><td><a href='/enc-session/hist-a'>2310212T</a></td></tr>\
                    <tr><td><a href='/enc-session/hist-b'>2310218T</a></td></tr></table>";
        assert_eq!(
            discover_row_href(page, html, PAGE, &origin, "2310212T").expect("row href"),
            "https://mitaoe.mastersofterp.in/enc-session/hist-a"
        );
        // Duplicate anchors to the same target are one target.
        let dup = format!("{html}<a href='/enc-session/hist-a'>2310212T</a>");
        assert!(discover_row_href(page, &dup, PAGE, &origin, "2310212T").is_ok());
        // Row absent: drift, and the code is not echoed.
        let error =
            discover_row_href(page, html, PAGE, &origin, "9999999T").expect_err("missing row");
        assert!(matches!(error, ErpError::UnrecognisedLayout { .. }));
        assert!(!format!("{error}").contains("9999999T"), "{error}");
        // ASP.NET postback / fragment / href-less row links:
        // honest ReconPending, never a guessed POST.
        for row in [
            "<a href=\"javascript:__doPostBack('ctl00$lnkccode','')\">2310212T</a>",
            "<a href=\"#\">2310212T</a>",
            "<a>2310212T</a>",
            "<a href=\"\">2310212T</a>",
        ] {
            assert!(
                matches!(
                    discover_row_href(page, row, PAGE, &origin, "2310212T"),
                    Err(ErpError::ReconPending(_))
                ),
                "{row} must refuse as ReconPending"
            );
        }
        // Same code, two targets (Theory/Practical rows) or a
        // navigable + postback mix: ambiguous, never first-wins.
        for rows in [
            "<a href='/enc/a'>2310212T</a><a href='/enc/b'>2310212T</a>",
            "<a href='/enc/a'>2310212T</a><a href=\"javascript:__doPostBack('x','')\">2310212T</a>",
        ] {
            assert!(
                matches!(
                    discover_row_href(page, rows, PAGE, &origin, "2310212T"),
                    Err(ErpError::UnrecognisedLayout { .. })
                ),
                "{rows} must refuse as ambiguous"
            );
        }
        // Off-pin row href: never followed, href not echoed.
        let error = discover_row_href(
            page,
            "<a href='https://evil.example/enc-secret'>2310212T</a>",
            PAGE,
            &origin,
            "2310212T",
        )
        .expect_err("off-pin row");
        assert!(matches!(error, ErpError::UnrecognisedLayout { .. }));
        assert!(!format!("{error}").contains("enc-secret"), "{error}");
        // Payment labels refuse by type even as a "course code".
        for label in ["Online Payment", "Pay Now", "Apply for Exam Fees"] {
            assert!(
                matches!(
                    discover_row_href(page, html, PAGE, &origin, label),
                    Err(ErpError::ConfigurationError(_))
                ),
                "{label} must refuse"
            );
        }
    }

    #[test]
    fn signed_in_detection_needs_two_known_labels() {
        let origin = Origin::erp();
        assert!(MenuMap::page_looks_signed_in(menu_html(), PAGE, &origin));
        assert!(!MenuMap::page_looks_signed_in(
            "<a href='/x'>ADMIT CARD</a><p>help</p>",
            PAGE,
            &origin
        ));
        // Payment/heading anchors alone are not a session.
        assert!(!MenuMap::page_looks_signed_in(
            "<a href='/x'>Online Payment</a><a href='/y'>Student Related</a>",
            PAGE,
            &origin
        ));
        assert!(!MenuMap::page_looks_signed_in(
            "<form><input type='password' name='p'></form>",
            PAGE,
            &origin
        ));
    }

    #[test]
    fn signed_in_detection_counts_postback_anchors_with_decoration() {
        let origin = Origin::erp();
        // A postback menu: known labels only in
        // `__doPostBack` anchors, wrapped in nested span/icon
        // markup with icon-ligature text, a badge count and
        // arrow decoration. Classification counts them…
        let postback_menu = r#"<html><body>
            <a href="javascript:__doPostBack('ctl00$lnkTimeTable','')">
              <i class="fa fa-calendar"></i>
              <span class="material-icons">calendar_month</span>
              <span>My Time Table</span><span>›</span>
            </a>
            <a href="javascript:__doPostBack(&quot;ctl00$lnkAdmitCard&quot;,&quot;&quot;)">
              <span>• ADMIT CARD</span><span class="badge">(2)</span>
            </a>
            <a href="javascript:__doPostBack('ctl00$lnkPayment','')">
              <span>Online Payment</span>
            </a>
            <a href="javascript:__doPostBack('ctl00$lnkSection','')">
              <span>Student Related</span><span>chevron_right</span>
            </a>
            </body></html>"#;
        assert!(MenuMap::page_looks_signed_in(postback_menu, PAGE, &origin));
        // …but they are never navigable: discovery stores no
        // postback anchor, payment/heading included, and
        // resolving a postback-only label is drift.
        let map = MenuMap::discover(postback_menu, PAGE, &origin);
        assert!(map.is_empty(), "{:?}", map.labels());
        assert_eq!(map.menu_item_label_count(), 0);
        assert!(
            map.resolve("Academic", "Student Related", "My Time Table")
                .is_err()
        );
        assert!(discover_anchors(postback_menu, PAGE, &origin).is_empty());
        // Decoration also strips on ordinary on-pin anchors.
        assert!(MenuMap::page_looks_signed_in(
            "<a href='/enc/a'><span class='material-icons'>schedule</span> \
             <span>Assignment Marks</span></a>\
             <a href='/enc/b'>» EXAM REGISTRATION 3</a>",
            PAGE,
            &origin
        ));
        // One distinct postback label, however decorated or
        // repeated, is not a session; neither are payment /
        // heading postbacks, `void(0)` toggles, bare fragments
        // or off-pin hrefs carrying known labels.
        for page in [
            "<a href=\"javascript:__doPostBack('a','')\">calendar_month My Time Table</a>\
             <a href=\"javascript:__doPostBack('b','')\">My Time Table ›</a>",
            "<a href=\"javascript:__doPostBack('a','')\">Online Payment</a>\
             <a href=\"javascript:__doPostBack('b','')\">Student Related chevron_right</a>",
            "<a href=\"javascript:void(0)\">My Time Table</a>\
             <a href=\"javascript:void(0)\">ADMIT CARD</a>",
            "<a href=\"#\">My Time Table</a><a href=\"#menu\">ADMIT CARD</a>",
            "<a href=\"https://evil.example/x\">My Time Table</a>\
             <a href=\"https://evil.example/y\">ADMIT CARD</a>",
            "<a href=\"javascript:__doPostBack('','')\">My Time Table</a>\
             <a href=\"javascript:__doPostBack('b','')\">ADMIT CARD</a>",
        ] {
            assert!(
                !MenuMap::page_looks_signed_in(page, PAGE, &origin),
                "{page} must not look signed in"
            );
        }
    }
}
