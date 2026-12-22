//! The floating nav bar's tabs (feature ids) as the student edits them: the rules
//! [`normalize_nav_tabs`] enforces (at most five, always "more") hold after every edit.

pub use crate::policy::settings_rows::{NAV_TABS_MAX, NAV_TABS_MORE, normalize_nav_tabs};

/// The most tabs the bar holds, "more" included.
#[cfg_attr(feature = "ffi", boltffi::export)]
pub fn nav_tabs_max() -> u32 {
    NAV_TABS_MAX as u32
}

/// `ids` cleaned: trimmed, deduped, blanks dropped, "more" kept (added last if missing), at most five.
#[cfg_attr(feature = "ffi", boltffi::export)]
pub fn nav_tabs_normalize(ids: Vec<String>) -> Vec<String> {
    normalize_nav_tabs(ids)
}

/// Pins `id` before "more" when "more" is last; unchanged when already pinned or full.
#[cfg_attr(feature = "ffi", boltffi::export)]
pub fn nav_tabs_add(tabs: Vec<String>, id: String) -> Vec<String> {
    // Normalise first: the rules hold after every edit, even when the caller
    // hands back a list that was never cleaned (duplicates, blanks, no
    // "more", over the cap) or an id with padding.
    let tabs = normalize_nav_tabs(tabs);
    let id = id.trim();
    if id.is_empty() || tabs.iter().any(|tab| tab == id) || tabs.len() >= NAV_TABS_MAX {
        return tabs;
    }
    let at = match tabs.iter().position(|tab| tab == NAV_TABS_MORE) {
        Some(more) if more + 1 == tabs.len() => more,
        _ => tabs.len(),
    };
    let mut next = tabs;
    next.insert(at, id.to_owned());
    normalize_nav_tabs(next)
}

/// Unpins `id`; "more" can't be removed.
#[cfg_attr(feature = "ffi", boltffi::export)]
pub fn nav_tabs_remove(tabs: Vec<String>, id: String) -> Vec<String> {
    let tabs = normalize_nav_tabs(tabs);
    let id = id.trim();
    if id == NAV_TABS_MORE {
        return tabs;
    }
    normalize_nav_tabs(tabs.into_iter().filter(|tab| tab != id))
}

/// Moves `id` to index `to` (clamped).
#[cfg_attr(feature = "ffi", boltffi::export)]
pub fn nav_tabs_move(tabs: Vec<String>, id: String, to: i32) -> Vec<String> {
    let tabs = normalize_nav_tabs(tabs);
    let id = id.trim();
    if !tabs.iter().any(|tab| tab == id) {
        return tabs;
    }
    let mut rest: Vec<String> = tabs.into_iter().filter(|tab| tab != id).collect();
    let at = usize::try_from(to).unwrap_or(0).min(rest.len());
    rest.insert(at, id.to_owned());
    normalize_nav_tabs(rest)
}

#[cfg(test)]
mod tests;
