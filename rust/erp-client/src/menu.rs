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
        [] => Err(ErpError::layout("menu", format!("label not found: {label}"))),
        [first, rest @ ..] if rest.iter().all(|a| a.href == first.href) => Ok(*first),
        _ => Err(ErpError::layout(
            "menu",
            format!("label is ambiguous on the page: {label}"),
        )),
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
                !ambiguous.contains(&(
                    normalise_label(s),
                    normalise_label(ss),
                    normalise_label(l),
                ))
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

    /// True when this page carries the signed-in menu: at least two
    /// known menu/tab labels among its anchors. One stray label
    /// (a footer link, a help page mentioning "ADMIT CARD") is not
    /// a session. Heading and payment anchors never count (they are
    /// dropped by [`discover_anchors`]).
    pub fn page_looks_signed_in(html: &str, page_url: &str, origin: &Origin) -> bool {
        let known: Vec<String> = MENU_SECTIONS
            .iter()
            .flat_map(|(_, _, items)| items.iter().map(|item| normalise_label(item)))
            .chain(
                STUDENT_COMPLETE_DETAIL_TABS
                    .iter()
                    .map(|tab| normalise_label(tab)),
            )
            .collect();
        let anchors = discover_anchors(html, page_url, origin);
        // Distinct labels: the same known label twice (a repeated
        // footer/tab link) is one signal, not a session.
        let hits: HashSet<String> = anchors
            .iter()
            .map(|a| normalise_label(&a.label))
            .filter(|label| known.contains(label))
            .collect();
        hits.len() >= 2
    }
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
}
