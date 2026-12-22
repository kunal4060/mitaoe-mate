//! Which of ERP's static files the web view answers from its saved copies, and when a copy is
//! checked again. ERP sends them all `no-store`, so the web view would download them on every
//! open; `ErpAssets.kt` keeps the files and makes the requests.

const MINUTE_MS: i64 = 60_000;
const DAY_MS: i64 = 24 * 60 * MINUTE_MS;

/// What to do with one GET for a ERP subresource.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum ErpAssetPlan {
    /// Not a static file kept here: the web view loads it itself.
    Pass,
    /// Nothing saved yet: fetch it, then serve it.
    Fetch,
    /// A script: check it first (old JS on a new page can break it); the saved copy when the
    /// check fails.
    CheckFirst,
    /// Serve the saved copy; `recheck`: check it in the background too (a change shows next open).
    Serve { recheck: bool },
}

/// The plan for `path`, whose saved copy (if any) was last checked at `checked_ms`. Files under
/// `/erp/webjars/` have the version in their path, so they are checked at most daily.
#[cfg_attr(feature = "ffi", boltffi::export)]
pub fn erp_asset_plan(path: String, checked_ms: Option<i64>, now_ms: i64) -> ErpAssetPlan {
    // The query/fragment is not part of the file: `a.js?v=2` is still a
    // script (check-first), and a `..` in the query is not a traversal.
    let path = path.split(['?', '#']).next().unwrap_or(&path);
    let lower = path.to_ascii_lowercase();
    // Encoded separators/dots (`%2e%2e%2f`, `%5c`) and backslashes can name a
    // file outside the prefix once the server or the saved-copy store decodes
    // them, exactly like a literal `..`: never answer those from a saved copy.
    if path.contains("..")
        || path.contains('\\')
        || path.chars().any(|c| c.is_control() || c.is_whitespace())
        || lower.contains("%2e")
        || lower.contains("%2f")
        || lower.contains("%5c")
        || has_encoded_control(&lower)
    {
        return ErpAssetPlan::Pass;
    }
    let recheck_ms = if path.starts_with("/erp/webjars/") {
        DAY_MS
    } else if path.starts_with("/erp/assets/") {
        // A script is still a script with a path parameter (`a.js;jsessionid=…`,
        // which servlet containers strip) or a trailing slash/dot: serving
        // those from the saved copy unchecked is the stale-JS breakage
        // CheckFirst exists to prevent.
        let stem = lower
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or(&lower)
            .split(';')
            .next()
            .unwrap_or(&lower)
            .trim_end_matches('.');
        if stem.ends_with(".js") || stem.ends_with(".mjs") {
            return match checked_ms {
                None => ErpAssetPlan::Fetch,
                Some(_) => ErpAssetPlan::CheckFirst,
            };
        }
        MINUTE_MS
    } else {
        return ErpAssetPlan::Pass;
    };
    match checked_ms {
        None => ErpAssetPlan::Fetch,
        Some(at) => ErpAssetPlan::Serve {
            // A check time in the future (clock skew, a corrupt stamp) is no
            // evidence of freshness: recheck instead of serving stale forever.
            recheck: at > now_ms || now_ms.saturating_sub(at) >= recheck_ms,
        },
    }
}

/// An encoded control/space (`%00`–`%20`, `%7f`): decoded by the server or
/// the saved-copy store it can truncate or rename the file (`a.js%00.png`
/// is not a PNG), so it is never answered from a saved copy either.
fn has_encoded_control(lower: &str) -> bool {
    let bytes = lower.as_bytes();
    bytes.windows(3).any(|w| {
        w.first() == Some(&b'%')
            && u8::from_str_radix(
                std::str::from_utf8(w.get(1..).unwrap_or_default()).unwrap_or(""),
                16,
            )
            .is_ok_and(|byte| byte <= 0x20 || byte == 0x7f)
    })
}

#[cfg(test)]
mod tests;
