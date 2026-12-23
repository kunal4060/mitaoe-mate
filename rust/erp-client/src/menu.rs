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
//!
//! Labels are matched after stripping menu decoration (icon
//! elements and their ligature text, badge counts, bullets and
//! arrows) — the same cleaning signed-in classification uses —
//! so a decorated `Student Complete Detail` or tab label still
//! resolves, while a decorated payment label is still dropped.
//! Student Complete Detail tab anchors are the one postback
//! exception: [`discover_tab_navigation`] turns a tab's
//! `javascript:__doPostBack(…)` anchor into the one read-only
//! WebForms POST the browser click would send (the served
//! form's fields, `__EVENTTARGET`/`__EVENTARGUMENT` set from
//! the anchor, viewstate carried verbatim), or falls back to
//! the parent body when the tabs are all-panes toggles. That
//! form is one-shot and in-memory only, like every href here;
//! menu postback anchors are still never stored or resolved.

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
    let wanted = normalise_label(&clean_display_label(label));
    MENU_SECTIONS.iter().any(|(section, subsection, _)| {
        normalise_label(section) == wanted || normalise_label(subsection) == wanted
    })
}

/// Extract navigable anchors from a page: on-pin hrefs only,
/// excluded payment labels and menu heading anchors dropped,
/// empty/`#`/`javascript:` hrefs dropped by the origin pin.
/// Labels carry no icon/badge decoration (see
/// [`clean_display_label`]). Section context is tracked by
/// [`MenuMap::discover`]; this flat list serves tab/row
/// discovery on a parent page.
pub fn discover_anchors(html: &str, page_url: &str, origin: &Origin) -> Vec<Anchor> {
    raw_anchors(html)
        .into_iter()
        .filter_map(|raw| {
            let href = raw
                .href
                .as_deref()
                .and_then(|href| origin.resolve(page_url, href))?;
            (!raw.label.is_empty()
                && !is_excluded_menu_label("", &raw.label)
                && !is_menu_heading(&raw.label))
            .then_some(Anchor {
                label: raw.label,
                href,
            })
        })
        .collect()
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
    // The guard runs on the cleaned label too: decoration must
    // not smuggle a payment/heading label past it, and a
    // decorated wanted label still matches its cleaned anchor.
    let cleaned = clean_display_label(label);
    if is_excluded_menu_label(section, label) || is_excluded_menu_label(section, &cleaned) {
        return Err(ErpError::ConfigurationError(format!(
            "menu label is excluded and never navigated: {label}"
        )));
    }
    if is_menu_heading(label) || is_menu_heading(&cleaned) {
        return Err(ErpError::ConfigurationError(format!(
            "menu heading is never navigated: {label}"
        )));
    }
    // Exact first, then normalised — but the same label served
    // twice with different hrefs is ambiguous (the MenuMap rule):
    // first-one-wins could navigate to the wrong page.
    let wanted = normalise_label(&cleaned);
    let exact: Vec<&Anchor> = anchors.iter().filter(|a| a.label == label).collect();
    let matches: Vec<&Anchor> = if exact.is_empty() {
        anchors
            .iter()
            .filter(|a| normalise_label(&clean_display_label(&a.label)) == wanted)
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
    // which must not read as "row not found" (drift). Labels are
    // decoration-cleaned like every other anchor label.
    let matches: Vec<Option<String>> = raw_anchors(html)
        .into_iter()
        .filter(|raw| normalise_label(&raw.label) == wanted)
        .map(|raw| raw.href)
        .collect();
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
    /// `Online Payment`). Labels are decoration-cleaned (icon
    /// elements, badge counts, arrows) before matching, exactly
    /// as signed-in classification cleans them, so a decorated
    /// item resolves and a decorated payment item still drops;
    /// a heading anchor moves the context whatever its href
    /// (a `javascript:void(0)` section toggle included), but
    /// only an on-pin href is ever stored.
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
        let mut anchors = AnchorScanner::default();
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
            // Plain text outside an anchor can name a heading;
            // text inside one is its label (the scanner owns it).
            if let Event::Text(text) = event
                && !anchors.is_open()
            {
                let display = clean_display_label(text);
                apply_heading(
                    &display,
                    &sections,
                    &subsections,
                    &mut current_section,
                    &mut current_subsection,
                );
                continue;
            }
            let Some(raw) = anchors.feed(event, None) else {
                continue;
            };
            let label = raw.label;
            if label.is_empty() {
                continue;
            }
            if apply_heading(
                &label,
                &sections,
                &subsections,
                &mut current_section,
                &mut current_subsection,
            ) {
                // Heading anchor: context only, href dropped (it
                // can point at Online Payment — the section's
                // first child).
                continue;
            }
            if is_excluded_menu_label(&current_section.1, &label) {
                continue;
            }
            // Only an on-pin href is stored: postback, fragment
            // and off-pin menu anchors are never navigable here.
            let Some(href) = raw
                .href
                .as_deref()
                .and_then(|href| origin.resolve(page_url, href))
            else {
                continue;
            };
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
                    // Label removal is deferred to one pass
                    // below: retaining per duplicate is quadratic
                    // on a pathological menu page.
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
        let cleaned = clean_display_label(label);
        if is_excluded_menu_label(section, label) || is_excluded_menu_label(section, &cleaned) {
            return Err(ErpError::ConfigurationError(format!(
                "menu label is excluded and never navigated: {label}"
            )));
        }
        if is_menu_heading(label) || is_menu_heading(&cleaned) {
            return Err(ErpError::ConfigurationError(format!(
                "menu heading is never navigated: {label}"
            )));
        }
        let label_key = normalise_label(&cleaned);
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
        let cleaned = clean_display_label(label);
        if is_excluded_menu_label(section, label)
            || is_excluded_menu_label(section, &cleaned)
            || is_menu_heading(label)
            || is_menu_heading(&cleaned)
        {
            return false;
        }
        let label_key = normalise_label(&cleaned);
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
    /// Neither makes a menu anchor navigable: [`MenuMap::discover`]
    /// and [`discover_anchors`] still drop postback hrefs, so
    /// no menu postback target is ever stored or resolved (tab
    /// postbacks are [`discover_tab_navigation`]'s one-shot
    /// read navigation, never stored). Other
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
/// ([`clean_display_label`]), payment and heading labels
/// dropped. Hrefs are not returned — nothing here is
/// navigable or stored.
fn classification_anchor_labels(html: &str, page_url: &str, origin: &Origin) -> Vec<String> {
    raw_anchors(html)
        .into_iter()
        .filter(|raw| {
            raw.href.as_deref().is_some_and(|href| {
                origin.resolve(page_url, href).is_some() || is_do_postback_href(href)
            }) && !raw.label.is_empty()
                && !is_excluded_menu_label("", &raw.label)
                && !is_menu_heading(&raw.label)
        })
        .map(|raw| normalise_label(&raw.label))
        .collect()
}

/// One anchor as served: raw href (unfiltered — `javascript:`,
/// fragment, off-pin and missing hrefs all survive, because
/// their presence is itself a signal for tab/row discovery)
/// and its decoration-cleaned visible label. `form` is the
/// index of the enclosing `<form>` in the same scan, when the
/// caller tracked forms ([`discover_tab_navigation`]).
struct RawAnchor {
    href: Option<String>,
    label: String,
    form: Option<usize>,
}

/// Every anchor on the page, labels decoration-cleaned, hrefs
/// raw. Nested anchors close like a browser's, an anchor left
/// unclosed at EOF still counts, and icon elements' text
/// never enters a label.
fn raw_anchors(html: &str) -> Vec<RawAnchor> {
    let mut events = scan(html);
    close_nested_anchors(&mut events);
    events.push(Event::EndTag {
        name: "a".to_string(),
    });
    let mut scanner = AnchorScanner::default();
    events
        .iter()
        .filter_map(|event| scanner.feed(event, None))
        .collect()
}

/// Stateful anchor extraction over an event stream, shared by
/// menu discovery, classification and tab discovery so every
/// path cleans labels identically. Feed events in order; a
/// completed anchor comes back from the `</a>` that closes it.
#[derive(Default)]
struct AnchorScanner {
    /// (raw href, label-so-far, enclosing form index).
    current: Option<(Option<String>, String, Option<usize>)>,
    /// Open elements inside the anchor whose text is icon
    /// decoration, not label text
    /// (`<span class="material-icons">schedule</span>`).
    ignored: Vec<String>,
}

impl AnchorScanner {
    fn is_open(&self) -> bool {
        self.current.is_some()
    }

    fn feed(&mut self, event: &Event, form: Option<usize>) -> Option<RawAnchor> {
        match event {
            Event::StartTag { name, .. } if name == "a" && self.ignored.is_empty() => {
                self.current = Some((event.attr("href").map(str::to_string), String::new(), form));
                None
            }
            Event::StartTag {
                name, self_closing, ..
            } => {
                // Void/self-closing icon elements have no end
                // tag and no text; tracking them would swallow
                // the rest of the label.
                if self.current.is_some()
                    && !self_closing
                    && !is_void_element(name)
                    && (!self.ignored.is_empty() || has_icon_class(event))
                {
                    self.ignored.push(name.clone());
                }
                None
            }
            Event::EndTag { name } if name == "a" => {
                self.ignored.clear();
                self.current
                    .take()
                    .map(|(href, raw_label, form)| RawAnchor {
                        href,
                        label: clean_display_label(&raw_label),
                        form,
                    })
            }
            Event::EndTag { name } => {
                // Close through the matching open element, as a
                // browser does for misnested markup.
                if let Some(pos) = self.ignored.iter().rposition(|open| open == name) {
                    self.ignored.truncate(pos);
                }
                None
            }
            Event::Text(text) => {
                if self.ignored.is_empty()
                    && let Some((_, label, _)) = self.current.as_mut()
                    && label.len() < 1024
                {
                    // Cap: a menu label is a few words; a
                    // pathological anchor must not accumulate
                    // the whole page.
                    label.extend(text.chars().take(1024));
                    label.push(' ');
                }
                None
            }
        }
    }
}

fn is_void_element(name: &str) -> bool {
    matches!(
        name,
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

/// Display label with menu decoration stripped, case kept:
/// icon elements' text is already excluded by the scan, so
/// what remains is token decoration — bullets/arrows and
/// other punctuation (trimmed from token edges, dropped when
/// a token is all punctuation), icon-ligature tokens
/// (`calendar_month`, `chevron_right`: underscore-bearing,
/// which no known label token is), badge counts (`2`, `(2)`)
/// and single-character glyphs at either end. Alphabetic
/// words are never stripped: an icon word that is also a
/// label word (`Assignment`) must not eat the label. This is
/// the one cleaning every label path uses — discovery,
/// resolution and signed-in classification alike — so a
/// decorated label means the same thing everywhere.
fn clean_display_label(raw: &str) -> String {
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
    tokens.join(" ")
}

/// True for `javascript:__doPostBack('<target>',…)` hrefs
/// (either quote style, whitespace tolerated, non-empty
/// target). Any other script href is not a postback menu
/// item and never counts toward signed-in classification.
/// Classification only — navigation parses strictly with
/// [`parse_do_postback_args`].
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

/// Strictly parse `javascript:__doPostBack('<target>',
/// '<argument>')` for navigation: both arguments are plain
/// quoted strings with no escapes (a target/argument needing
/// one is a guess), the target is the ASP.NET control-id
/// alphabet, and nothing but an optional `;` / `return false`
/// tail may follow. Anything else is not a postback this
/// client will submit.
fn parse_do_postback_args(href: &str) -> Option<(String, String)> {
    let script = href.trim();
    let script = script
        .get(..11)
        .filter(|scheme| scheme.eq_ignore_ascii_case("javascript:"))
        .and_then(|_| script.get(11..))?;
    let args = script
        .trim()
        .strip_prefix("__doPostBack")?
        .trim_start()
        .strip_prefix('(')?;
    let (target, rest) = parse_js_string(args.trim_start())?;
    let rest = rest.trim_start().strip_prefix(',')?.trim_start();
    let (argument, rest) = parse_js_string(rest)?;
    let rest = rest.trim().strip_prefix(')')?.trim();
    if !matches!(rest, "" | ";" | "return false" | "return false;") {
        return None;
    }
    if target.is_empty()
        || target.len() > 128
        || !target
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '$' | '.' | '-' | ':'))
        || argument.len() > 256
        || argument
            .chars()
            .any(|c| c.is_control() || c == '\\' || c == '\'' || c == '"')
    {
        return None;
    }
    Some((target, argument))
}

/// One single- or double-quoted JS string literal with no
/// escapes. Returns the value and the remainder after the
/// closing quote.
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

/// How a Student Complete Detail tab is reached from its
/// parent page, as served. One-shot and in-memory only: the
/// href/form carry session-scoped values and are absent from
/// `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub enum TabNavigation {
    /// A plain on-pin tab href: GET it, as a browser click does.
    Href(String),
    /// A `javascript:__doPostBack(…)` tab anchor: POST the
    /// served form exactly as the browser click would.
    Postback(PostbackForm),
    /// An all-panes tab toggle (fragment/`void(0)`/script
    /// anchor, or a postback whose form mechanics are not
    /// served): the pane is already in the parent body, so
    /// the parent page itself is the tab page. The page
    /// parser stays header-anchored — a parent body without
    /// the pane is drift, never invented data.
    ParentBody,
}

impl fmt::Debug for TabNavigation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Href(_) => f.write_str("TabNavigation::Href(<redacted>)"),
            Self::Postback(form) => f
                .debug_tuple("TabNavigation::Postback")
                .field(form)
                .finish(),
            Self::ParentBody => f.write_str("TabNavigation::ParentBody"),
        }
    }
}

/// The WebForms POST a tab click sends: the enclosing form's
/// action (resolved on-pin) and its successful controls as
/// served — hidden viewstate/event-validation fields
/// verbatim, current text/select/textarea values, and
/// `__EVENTTARGET`/`__EVENTARGUMENT` set from the anchor.
/// Submit/button/file/password controls are never included:
/// the tab anchor is the action, and no credential ever
/// rides a read navigation. Values are session-scoped and
/// absent from `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct PostbackForm {
    pub action: String,
    pub fields: Vec<(String, String)>,
}

impl fmt::Debug for PostbackForm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PostbackForm")
            .field("action", &"<redacted>")
            .field("field_count", &self.fields.len())
            .finish()
    }
}

/// One `<form>` as served, for postback discovery.
struct RawForm {
    action: Option<String>,
    method: Option<String>,
    fields: Vec<(String, String)>,
    /// More controls/value bytes than a tab postback may
    /// carry: the form is not submitted, parent body instead.
    oversized: bool,
}

/// Caps on a tab postback form. Real WebForms pages carry a
/// handful of controls and a viewstate of at most a few
/// hundred KiB; past these bounds the page is not the shape
/// modelled and the parent-body fallback decides instead.
const MAX_POSTBACK_FIELDS: usize = 512;
const MAX_POSTBACK_VALUE_BYTES: usize = 4 * 1024 * 1024;

/// Discover how the tab labelled `label` is reached from the
/// Student Complete Detail parent page: on-pin href,
/// WebForms postback, or all-panes parent body (see
/// [`TabNavigation`]). Labels are decoration-cleaned like
/// menu labels. Excluded payment labels and menu headings
/// refuse by type before anything is read; a postback target
/// naming a payment action refuses too. The same label
/// served twice with different targets is ambiguous drift —
/// never first-one-wins, never a guessed URL. A missing
/// label is drift (`label not found: …`), which the client
/// answers with one menu refresh + retry.
pub fn discover_tab_navigation(
    html: &str,
    page_url: &str,
    origin: &Origin,
    section: &str,
    label: &str,
) -> Result<TabNavigation, ErpError> {
    let cleaned = clean_display_label(label);
    if is_excluded_menu_label(section, label) || is_excluded_menu_label(section, &cleaned) {
        return Err(ErpError::ConfigurationError(format!(
            "menu label is excluded and never navigated: {label}"
        )));
    }
    if is_menu_heading(label) || is_menu_heading(&cleaned) {
        return Err(ErpError::ConfigurationError(format!(
            "menu heading is never navigated: {label}"
        )));
    }
    let wanted = normalise_label(&cleaned);
    let (anchors, forms) = scan_anchors_and_forms(html);
    let mut candidates: Vec<TabNavigation> = Vec::new();
    for raw in anchors
        .iter()
        .filter(|raw| normalise_label(&raw.label) == wanted)
    {
        let candidate = tab_candidate(raw, &forms, page_url, origin, label)?;
        if !candidates.contains(&candidate) {
            candidates.push(candidate);
        }
    }
    match candidates.as_slice() {
        [only] => Ok(only.clone()),
        [] => Err(ErpError::layout(
            "menu",
            format!("label not found: {label}"),
        )),
        _ => Err(ErpError::layout(
            "menu",
            format!("label is ambiguous on the page: {label}"),
        )),
    }
}

/// Classify one matching tab anchor. Off-pin hrefs/actions
/// are drift, never followed and never masked by the
/// parent-body fallback.
fn tab_candidate(
    raw: &RawAnchor,
    forms: &[RawForm],
    page_url: &str,
    origin: &Origin,
    label: &str,
) -> Result<TabNavigation, ErpError> {
    let href = raw.href.as_deref().map(str::trim).unwrap_or_default();
    // All-panes toggles: fragment, empty/href-less and script
    // anchors that are not a strict WebForms postback switch
    // panes client-side; the pane rides in the parent body.
    if href.is_empty() || href.starts_with('#') {
        return Ok(TabNavigation::ParentBody);
    }
    if href
        .get(.."javascript:".len())
        .is_some_and(|head| head.eq_ignore_ascii_case("javascript:"))
    {
        let Some((target, argument)) = parse_do_postback_args(href) else {
            return Ok(TabNavigation::ParentBody);
        };
        // Defence in depth: the label guard already ran, but a
        // tab anchor whose postback target names a payment
        // action is never submitted, whatever its label says.
        if is_excluded_menu_label("", &target) {
            return Err(ErpError::ConfigurationError(format!(
                "menu label is excluded and never navigated: {label}"
            )));
        }
        return build_postback_form(raw, forms, page_url, origin, &target, &argument);
    }
    match origin.resolve(page_url, href) {
        Some(resolved) => Ok(TabNavigation::Href(resolved)),
        None => Err(ErpError::layout(
            "menu",
            format!("tab link leaves the ERP origin; not followed: {label}"),
        )),
    }
}

/// Build the postback POST for one tab anchor, or fall back
/// to the parent body when the served page does not carry
/// the mechanics a browser click would need (no enclosing
/// POST form, no `__EVENTTARGET` field to set, a non-empty
/// argument with no `__EVENTARGUMENT` field, an oversized
/// form): fields are never invented. Ambiguous mechanics
/// (duplicate event fields) and an off-pin action are drift.
fn build_postback_form(
    raw: &RawAnchor,
    forms: &[RawForm],
    page_url: &str,
    origin: &Origin,
    target: &str,
    argument: &str,
) -> Result<TabNavigation, ErpError> {
    // The enclosing form is the one `__doPostBack` submits.
    // An anchor outside any form submits the page's WebForms
    // form — identifiable only when exactly one form carries
    // the `__EVENTTARGET` field the script sets.
    let form = match raw.form.and_then(|index| forms.get(index)) {
        Some(form) => Some(form),
        None => {
            let webforms: Vec<&RawForm> = forms
                .iter()
                .filter(|form| form.fields.iter().any(|(name, _)| name == "__EVENTTARGET"))
                .collect();
            match webforms.as_slice() {
                [only] => Some(*only),
                _ => None,
            }
        }
    };
    let Some(form) = form else {
        return Ok(TabNavigation::ParentBody);
    };
    if form.oversized
        || !form
            .method
            .as_deref()
            .is_some_and(|method| method.trim().eq_ignore_ascii_case("post"))
    {
        return Ok(TabNavigation::ParentBody);
    }
    // A missing/empty action submits to the page's own URL —
    // the served parent URL, never a guessed path.
    let action = match form.action.as_deref().map(str::trim) {
        None | Some("") => page_url.to_string(),
        Some(action) => origin.resolve(page_url, action).ok_or_else(|| {
            ErpError::layout(
                "menu",
                "tab postback form action leaves the ERP origin; not submitted",
            )
        })?,
    };
    let mut fields = form.fields.clone();
    let mut set_event_field = |name: &str, value: &str| -> Result<bool, ErpError> {
        let mut found = false;
        for (field_name, field_value) in &mut fields {
            if field_name == name {
                if found {
                    return Err(ErpError::layout(
                        "menu",
                        format!("several {name} fields on the tab form; ambiguous"),
                    ));
                }
                found = true;
                *field_value = value.to_string();
            }
        }
        Ok(found)
    };
    if !set_event_field("__EVENTTARGET", target)? {
        // No field for the script to set: this page is not
        // the shape modelled, and the field is never invented
        // (the login postback rule). Parent body decides.
        return Ok(TabNavigation::ParentBody);
    }
    if !set_event_field("__EVENTARGUMENT", argument)? && !argument.is_empty() {
        return Ok(TabNavigation::ParentBody);
    }
    Ok(TabNavigation::Postback(PostbackForm { action, fields }))
}

/// Anchors (with enclosing form index) and forms with their
/// successful controls, from one scan. Control collection
/// mirrors a browser submit: named, enabled text-like/hidden
/// inputs with their served values, checked checkboxes/
/// radios, selected options, textarea text. Submit, button,
/// image, reset, file and password controls never enter —
/// the tab anchor is the action and no credential rides a
/// read navigation.
/// In-progress `<select>` during form scanning.
struct SelectState {
    name: String,
    multiple: bool,
    disabled: bool,
    options: Vec<OptionState>,
}

/// One `<option>`: served value (`None` = its text),
/// selected/disabled as served.
struct OptionState {
    value: Option<String>,
    selected: bool,
    disabled: bool,
    text: String,
}

fn scan_anchors_and_forms(html: &str) -> (Vec<RawAnchor>, Vec<RawForm>) {
    let mut events = scan(html);
    close_nested_anchors(&mut events);
    events.push(Event::EndTag {
        name: "a".to_string(),
    });
    let mut anchors = Vec::new();
    let mut scanner = AnchorScanner::default();
    let mut forms: Vec<RawForm> = Vec::new();
    let mut current_form: Option<usize> = None;
    let mut select: Option<SelectState> = None;
    let mut option: Option<OptionState> = None;
    let mut optgroup_disabled = 0usize;
    // In-progress <textarea>: (name, disabled, text).
    let mut textarea: Option<(String, bool, String)> = None;

    fn push_field(form: &mut RawForm, name: String, value: String) {
        if form.fields.len() >= MAX_POSTBACK_FIELDS
            || form
                .fields
                .iter()
                .map(|(_, value)| value.len())
                .sum::<usize>()
                + value.len()
                > MAX_POSTBACK_VALUE_BYTES
        {
            form.oversized = true;
            return;
        }
        form.fields.push((name, value));
    }

    fn finish_option(select: &mut Option<SelectState>, option: &mut Option<OptionState>) {
        if let (Some(select), Some(mut option)) = (select.as_mut(), option.take()) {
            if option.value.is_none() {
                option.value = Some(option.text.split_whitespace().collect::<Vec<_>>().join(" "));
            }
            select.options.push(option);
        }
    }

    fn finish_select(
        forms: &mut [RawForm],
        current_form: Option<usize>,
        select: &mut Option<SelectState>,
        option: &mut Option<OptionState>,
    ) {
        finish_option(select, option);
        let Some(select) = select.take() else {
            return;
        };
        if select.disabled || select.name.trim().is_empty() {
            return;
        }
        let Some(form) = current_form.and_then(|index| forms.get_mut(index)) else {
            return;
        };
        if select.multiple {
            for option in select.options {
                if option.selected && !option.disabled {
                    push_field(form, select.name.clone(), option.value.unwrap_or_default());
                }
            }
        } else if let Some(option) = select
            .options
            .iter()
            .find(|option| option.selected && !option.disabled)
            .or_else(|| select.options.iter().find(|option| !option.disabled))
        {
            let value = option.value.clone().unwrap_or_default();
            push_field(form, select.name, value);
        }
    }

    for event in &events {
        if let Some(anchor) = scanner.feed(event, current_form) {
            anchors.push(anchor);
        }
        match event {
            Event::StartTag { name, .. } if name == "form" => {
                // A nested <form> start is ignored by browsers;
                // its controls belong to the outer form.
                if current_form.is_none() {
                    forms.push(RawForm {
                        action: event.attr("action").map(str::to_string),
                        method: event.attr("method").map(str::to_string),
                        fields: Vec::new(),
                        oversized: false,
                    });
                    current_form = Some(forms.len() - 1);
                }
            }
            Event::EndTag { name } if name == "form" => {
                finish_select(&mut forms, current_form, &mut select, &mut option);
                if let Some((name, disabled, text)) = textarea.take()
                    && !disabled
                    && !name.trim().is_empty()
                    && let Some(form) = current_form.and_then(|index| forms.get_mut(index))
                {
                    let value = text
                        .strip_prefix("\r\n")
                        .or_else(|| text.strip_prefix('\n'))
                        .unwrap_or(&text)
                        .to_string();
                    push_field(form, name, value);
                }
                current_form = None;
                optgroup_disabled = 0;
            }
            Event::StartTag { name, .. } if name == "input" => {
                let Some(form) = current_form.and_then(|index| forms.get_mut(index)) else {
                    continue;
                };
                if event.attr("disabled").is_some() {
                    continue;
                }
                let Some(field_name) = event
                    .attr("name")
                    .map(str::to_string)
                    .filter(|name| !name.trim().is_empty())
                else {
                    continue;
                };
                let kind = event
                    .attr("type")
                    .unwrap_or("text")
                    .trim()
                    .to_ascii_lowercase();
                match kind.as_str() {
                    // Never submitted by a tab click; a password
                    // never rides a read navigation at all.
                    "submit" | "button" | "image" | "reset" | "file" | "password" => {}
                    "checkbox" | "radio" => {
                        if event.attr("checked").is_some() {
                            let value = event.attr("value").unwrap_or("on").to_string();
                            push_field(form, field_name, value);
                        }
                    }
                    _ => {
                        let value = event.attr("value").unwrap_or_default().to_string();
                        push_field(form, field_name, value);
                    }
                }
            }
            Event::StartTag { name, .. } if name == "select" => {
                finish_select(&mut forms, current_form, &mut select, &mut option);
                select = Some(SelectState {
                    name: event.attr("name").unwrap_or_default().to_string(),
                    multiple: event.attr("multiple").is_some(),
                    disabled: event.attr("disabled").is_some(),
                    options: Vec::new(),
                });
            }
            Event::EndTag { name } if name == "select" => {
                finish_select(&mut forms, current_form, &mut select, &mut option);
                optgroup_disabled = 0;
            }
            Event::StartTag { name, .. } if name == "optgroup" => {
                if event.attr("disabled").is_some() {
                    optgroup_disabled += 1;
                }
            }
            Event::EndTag { name } if name == "optgroup" => {
                optgroup_disabled = optgroup_disabled.saturating_sub(1);
            }
            Event::StartTag { name, .. } if name == "option" => {
                finish_option(&mut select, &mut option);
                option = Some(OptionState {
                    value: event.attr("value").map(str::to_string),
                    selected: event.attr("selected").is_some(),
                    disabled: event.attr("disabled").is_some() || optgroup_disabled > 0,
                    text: String::new(),
                });
            }
            Event::EndTag { name } if name == "option" => {
                finish_option(&mut select, &mut option);
            }
            Event::StartTag { name, .. } if name == "textarea" => {
                textarea = Some((
                    event.attr("name").unwrap_or_default().to_string(),
                    event.attr("disabled").is_some(),
                    String::new(),
                ));
            }
            Event::EndTag { name } if name == "textarea" => {
                if let Some((name, disabled, text)) = textarea.take()
                    && !disabled
                    && !name.trim().is_empty()
                    && let Some(form) = current_form.and_then(|index| forms.get_mut(index))
                {
                    let value = text
                        .strip_prefix("\r\n")
                        .or_else(|| text.strip_prefix('\n'))
                        .unwrap_or(&text)
                        .to_string();
                    push_field(form, name, value);
                }
            }
            Event::Text(text) => {
                if let Some(option) = option.as_mut()
                    && option.text.len() < 1024
                {
                    option.text.extend(text.chars().take(1024));
                }
                if let Some((_, _, area_text)) = textarea.as_mut()
                    && area_text.len() < MAX_POSTBACK_VALUE_BYTES
                {
                    area_text.push_str(text);
                }
            }
            _ => {}
        }
    }
    finish_select(&mut forms, current_form, &mut select, &mut option);
    (anchors, forms)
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

    #[test]
    fn discovery_strips_icon_decoration_like_classification() {
        let origin = Origin::erp();
        // Decorated menu: icon elements with ligature text,
        // ligature tokens, badge counts, bullets/arrows, and a
        // `javascript:void(0)` section toggle as heading context.
        let html = r#"<html><body>
            <div><span class="material-icons">school</span> Academic</div>
            <a href="javascript:void(0)"><i class="fa fa-users"></i>
              <span>Student Related</span><span>chevron_right</span></a>
            <a href="/enc-a/online-payment">
              <span class="material-icons">payments</span>
              <span>Online Payment</span><span class="badge">(2)</span></a>
            <a href="/enc-a/student-complete-detail">
              <span class="material-icons">person</span>
              <span>Student Complete Detail</span><span>›</span></a>
            <a href="/enc-a/my-time-table">calendar_month My Time Table</a>
            <a href="/enc-a/assignment-marks">• Assignment Marks 3</a>
            </body></html>"#;
        let map = MenuMap::discover(html, PAGE, &origin);
        // Decorated items resolve by their clean full path,
        // under the void-toggle heading's context.
        assert_eq!(
            map.resolve("Academic", "Student Related", "Student Complete Detail")
                .expect("decorated SCD resolves"),
            "https://mitaoe.mastersofterp.in/enc-a/student-complete-detail"
        );
        assert_eq!(
            map.resolve("Academic", "Student Related", "My Time Table")
                .expect("ligature-token label resolves"),
            "https://mitaoe.mastersofterp.in/enc-a/my-time-table"
        );
        assert_eq!(
            map.resolve("Academic", "Student Related", "Assignment Marks")
                .expect("badge label resolves"),
            "https://mitaoe.mastersofterp.in/enc-a/assignment-marks"
        );
        // The decorated payment item never entered, and its
        // label refuses by type however decorated.
        assert_eq!(map.len(), 3, "{:?}", map.labels());
        assert!(
            map.labels()
                .iter()
                .all(|(_, _, label)| !is_excluded_menu_label("", label)),
            "{:?}",
            map.labels()
        );
        for label in ["Online Payment", "payments Online Payment (2)"] {
            assert!(
                matches!(
                    map.resolve("Academic", "Student Related", label),
                    Err(ErpError::ConfigurationError(_))
                ),
                "{label} must refuse"
            );
        }
        // Display labels are stored cleaned, case kept.
        assert!(
            map.labels()
                .iter()
                .any(|(_, _, label)| label == "Student Complete Detail"),
            "{:?}",
            map.labels()
        );
        // Flat anchor discovery cleans identically: tab labels
        // resolve, payment/heading anchors are dropped.
        let anchors = discover_anchors(html, PAGE, &origin);
        assert_eq!(anchors.len(), 3, "{anchors:?}");
        assert_eq!(
            resolve_anchor(&anchors, "Academic", "Student Complete Detail")
                .expect("decorated anchor resolves")
                .href,
            "https://mitaoe.mastersofterp.in/enc-a/student-complete-detail"
        );
        assert!(resolve_anchor(&anchors, "Academic", "Online Payment").is_err());
        assert!(resolve_anchor(&anchors, "Academic", "Student Related").is_err());
    }

    /// Student Complete Detail parent whose tabs are WebForms
    /// postback anchors inside the page form, decorated, with
    /// the search controls a browser submit would carry.
    fn postback_parent_html() -> &'static str {
        r#"<html><body>
        <form method="post" action="/enc-session/student-complete-detail">
          <input type="hidden" name="__EVENTTARGET" value="">
          <input type="hidden" name="__EVENTARGUMENT" value="">
          <input type="hidden" name="__VIEWSTATE" value="mock-viewstate">
          <input type="hidden" name="__VIEWSTATEGENERATOR" value="mock-gen">
          <input type="hidden" name="__EVENTVALIDATION" value="mock-validation">
          <input type="text" name="txtSearch" value="mock-student">
          <select name="ddlSemester">
            <option value="I">I</option>
            <option value="III" selected>III</option>
          </select>
          <input type="checkbox" name="chkActive" value="yes" checked>
          <input type="checkbox" name="chkArchived" value="yes">
          <input type="password" name="txtPassword" value="never-sent">
          <input type="submit" name="btnSearch" value="Search">
          <input type="submit" name="btnPayNow" value="Pay Now">
          <a href="javascript:__doPostBack('ctl00$tabAttendance','')">
            <span class="material-icons">fact_check</span>
            <span>Attendance Details</span></a>
          <a href="javascript:__doPostBack('ctl00$tabMarks','show')">
            Internal Marks</a>
          <a href="javascript:__doPostBack('ctl00$tabFees','')">
            Fees Details</a>
          <a href="javascript:__doPostBack('ctl00$lnkPayment','')">
            Online Payment</a>
        </form>
        </body></html>"#
    }

    #[test]
    fn tab_postback_builds_the_browser_form_post() {
        let origin = Origin::erp();
        let navigation = discover_tab_navigation(
            postback_parent_html(),
            PAGE,
            &origin,
            "Academic",
            "Attendance Details",
        )
        .expect("postback tab");
        let TabNavigation::Postback(form) = navigation else {
            panic!("expected postback, got {navigation:?}");
        };
        assert_eq!(
            form.action,
            "https://mitaoe.mastersofterp.in/enc-session/student-complete-detail"
        );
        // Served fields verbatim, event fields set from the
        // anchor; unchecked/submit/password controls absent.
        for pair in [
            ("__EVENTTARGET", "ctl00$tabAttendance"),
            ("__EVENTARGUMENT", ""),
            ("__VIEWSTATE", "mock-viewstate"),
            ("__VIEWSTATEGENERATOR", "mock-gen"),
            ("__EVENTVALIDATION", "mock-validation"),
            ("txtSearch", "mock-student"),
            ("ddlSemester", "III"),
            ("chkActive", "yes"),
        ] {
            assert!(
                form.fields
                    .contains(&(pair.0.to_string(), pair.1.to_string())),
                "missing {pair:?} in {:?}",
                form.fields.iter().map(|(name, _)| name).collect::<Vec<_>>()
            );
        }
        for absent in ["chkArchived", "txtPassword", "btnSearch", "btnPayNow"] {
            assert!(
                form.fields.iter().all(|(name, _)| name != absent),
                "{absent} must never ride a tab postback"
            );
        }
        // Debug carries neither action nor field values.
        let shown = format!("{form:?}");
        assert!(!shown.contains("mock-viewstate"), "{shown}");
        assert!(!shown.contains("enc-session"), "{shown}");
        // A non-empty event argument lands in __EVENTARGUMENT.
        let TabNavigation::Postback(marks) = discover_tab_navigation(
            postback_parent_html(),
            PAGE,
            &origin,
            "Academic",
            "Internal Marks",
        )
        .expect("marks postback") else {
            panic!("expected postback");
        };
        assert!(
            marks
                .fields
                .contains(&("__EVENTTARGET".to_string(), "ctl00$tabMarks".to_string()))
        );
        assert!(
            marks
                .fields
                .contains(&("__EVENTARGUMENT".to_string(), "show".to_string()))
        );
        // Fees Details is the read-only ledger tab: navigable.
        assert!(matches!(
            discover_tab_navigation(
                postback_parent_html(),
                PAGE,
                &origin,
                "Academic",
                "Fees Details"
            ),
            Ok(TabNavigation::Postback(_))
        ));
        // The payment tab label refuses by type, postback or not.
        assert!(matches!(
            discover_tab_navigation(
                postback_parent_html(),
                PAGE,
                &origin,
                "Academic",
                "Online Payment"
            ),
            Err(ErpError::ConfigurationError(_))
        ));
        // A payment-named postback target under an innocent
        // label refuses too.
        let disguised =
            postback_parent_html().replace("ctl00$tabAttendance", "ctl00$lnkOnlinePayment");
        assert!(matches!(
            discover_tab_navigation(&disguised, PAGE, &origin, "Academic", "Attendance Details"),
            Err(ErpError::ConfigurationError(_))
        ));
    }

    #[test]
    fn tab_navigation_href_all_panes_and_honest_refusals() {
        let origin = Origin::erp();
        let discover = |html: &str, label: &str| {
            discover_tab_navigation(html, PAGE, &origin, "Academic", label)
        };
        // Plain href tab (decorated) is a GET.
        assert_eq!(
            discover(
                "<a href='/enc/tab-attendance'><span class='material-icons'>fact_check</span> \
                 Attendance Details ›</a>",
                "Attendance Details"
            )
            .expect("href tab"),
            TabNavigation::Href("https://mitaoe.mastersofterp.in/enc/tab-attendance".to_string())
        );
        // All-panes toggles fall back to the parent body.
        for html in [
            "<a href='#pane-attendance'>Attendance Details</a>",
            "<a href='javascript:void(0)'>Attendance Details</a>",
            "<a>Attendance Details</a>",
            // Postback anchor but no served form mechanics:
            // fields are never invented, parent body decides.
            "<a href=\"javascript:__doPostBack('ctl00$tab','')\">Attendance Details</a>",
            "<form method='post' action='/enc/parent'>\
             <input type='hidden' name='__VIEWSTATE' value='v'>\
             <a href=\"javascript:__doPostBack('ctl00$tab','')\">Attendance Details</a></form>",
            // Non-empty argument with no __EVENTARGUMENT field.
            "<form method='post' action='/enc/parent'>\
             <input type='hidden' name='__EVENTTARGET' value=''>\
             <a href=\"javascript:__doPostBack('ctl00$tab','show')\">Attendance Details</a></form>",
        ] {
            assert_eq!(
                discover(html, "Attendance Details").expect("all-panes fallback"),
                TabNavigation::ParentBody,
                "{html}"
            );
        }
        // Duplicate anchors to the same target are one route.
        assert!(matches!(
            discover(
                "<a href='/enc/tab'>Attendance Details</a>\
                 <a href='/enc/tab'>Attendance Details</a>",
                "Attendance Details"
            ),
            Ok(TabNavigation::Href(_))
        ));
        // Different targets for one label are ambiguous.
        for html in [
            "<a href='/enc/one'>Attendance Details</a>\
             <a href='/enc/two'>Attendance Details</a>",
            "<a href='/enc/one'>Attendance Details</a>\
             <a href='#pane'>Attendance Details</a>",
        ] {
            assert!(
                matches!(
                    discover(html, "Attendance Details"),
                    Err(ErpError::UnrecognisedLayout { .. })
                ),
                "{html} must refuse as ambiguous"
            );
        }
        // Missing label is the refresh-retryable drift shape.
        let error = discover("<p>search</p>", "Attendance Details").expect_err("missing tab label");
        assert!(
            matches!(&error, ErpError::UnrecognisedLayout { detail, .. }
                if detail.starts_with("label not found:")),
            "{error}"
        );
        // Off-pin tab href / postback action: never followed,
        // never masked by the parent-body fallback, href not
        // echoed.
        for html in [
            "<a href='https://evil.example/enc-secret'>Attendance Details</a>",
            "<form method='post' action='https://evil.example/enc-secret'>\
             <input type='hidden' name='__EVENTTARGET' value=''>\
             <a href=\"javascript:__doPostBack('ctl00$tab','')\">Attendance Details</a></form>",
        ] {
            let error = discover(html, "Attendance Details").expect_err("off-pin tab");
            assert!(
                matches!(error, ErpError::UnrecognisedLayout { .. }),
                "{error}"
            );
            assert!(!format!("{error}").contains("enc-secret"), "{error}");
        }
        // Heading labels refuse by type.
        assert!(matches!(
            discover("<a href='/enc/x'>Student Related</a>", "Student Related"),
            Err(ErpError::ConfigurationError(_))
        ));
    }
}
