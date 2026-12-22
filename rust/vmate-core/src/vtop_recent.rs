//! The VTOP pages the signed-in student opened lately in the in-app VTOP, newest first, in
//! `vtop_recent.json`; another student's list reads as empty.
//!
//! Payment pages are never recorded and never read back: payment is permanently out of the
//! app (fees read-only, no gateway), so the ERP payment menu items
//! (`erp_proto::pagespec::EXCLUDED_MENU_LABELS`) are refused on visit and purged from a list
//! stored before the exclusion, on read as well as on the next visit. The purge does not
//! wait for the list's owner to sign in again: a payment page left by another student (or
//! read while signed out) is removed from the file on first access, keeping that student's
//! other pages under their name. A url held under a payment title is dropped under every
//! title, and a payment visit purges its url from the store likewise.

#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::sync::{Mutex, PoisonError};

use erp_proto::pagespec::is_excluded_menu_label;
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::{Core, traced_sync};
use vmate_domain::dev::VtopRecentPage;

pub(crate) const FILE: &str = "vtop_recent.json";
const KEEP: usize = 6;
/// Six short pages are a few KiB; a restored/tampered file far past this is not
/// read into memory (and never offered) at all.
const MAX_BYTES: usize = 1 << 20;

/// Serializes the read-modify-write of [`FILE`]: without it two visits racing (or a visit
/// racing a read's purge) each write back a list read before the other landed, losing the
/// newer visit. Process-wide like `inspector::history`'s lock; held only around the file
/// access, never across `signed_in_user`.
static LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct StoredRecent {
    /// The student's username, upper case.
    #[serde(default)]
    user: String,
    #[serde(default)]
    pages: Vec<VtopRecentPage>,
}

/// True when `page` is an ERP payment page, which is never recorded or offered again.
/// The excluded-label check catches the menu items verbatim; the wider net catches the
/// same page stored under a drifted title ("Online Payments", "Pay Fees Online", a
/// payment section with a plain title) or a payment URL under a renamed title. Erring
/// wide only ever costs a recent-page shortcut, never a read-only fees page, whose
/// labels ("Fees Details", the amount-due heading "Fees Payable") name no payment action.
fn is_payment_page(page: &VtopRecentPage) -> bool {
    fn norm(text: &str) -> String {
        text.chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_ascii_lowercase()
    }
    if is_excluded_menu_label(&page.section, &page.title) {
        return true;
    }
    // One label test for title and section alike: a payment section with a
    // plain title ("Hostel" under "PayOnline") is the same page, and judging
    // the section by a shorter word list let exactly that read back.
    fn is_payment_label(text: &str) -> bool {
        fn norm(text: &str) -> String {
            text.chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .collect::<String>()
                .to_ascii_lowercase()
        }
        let label = norm(text);
        // Pay-action labels with no "payment" in them ("Pay Now", "Proceed to
        // Pay", and the checkout/epay/mpay/quickpay/instapay names) are the
        // same route under a shorter name — the Kotlin/JS guards refuse them
        // exact, as a prefix ("checkoutpage", "quickpayfees") and as a
        // standalone word, so a stored one must not read back here either.
        // The flat concatenated spellings ("hostelpay", "billpay", "gpay")
        // carry no camel-case boundary for the standalone-word check below
        // to split on, and no "online"/"fee" for the substring check after
        // it, so they need their own entries, as in the Kotlin/JS lists.
        // "Payroll"/"Payable" stay: information, not an action. So does an
        // amount-due heading ending exactly in "...payable" after a
        // fee/bill/hostel/online prefix ("Fees Payable", "Bill Payable"),
        // mirroring the Kotlin guard's PAYABLE_PREFIXES: only that exact
        // ending is exempt from the prefix rule below ("feespay" itself,
        // and "feespaynow", still block), and the standalone-word and
        // payment/checkout checks still apply ("Pay Fees Payable" blocks).
        const PAYABLE_PREFIXES: &[&str] =
            &["feepay", "feespay", "onlinepay", "hostelpay", "billpay"];
        const PAY_LABELS: &[&str] = &[
            "pay",
            "paynow",
            "payonline",
            "payfees",
            "feepayment",
            "makepayment",
            "proceedtopay",
            "checkout",
            "epay",
            "mpay",
            "quickpay",
            "instapay",
            "payingfee",
            "payfee",
            "feepay",
            "feespay",
            "onlinepay",
            "hostelpay",
            "payhostel",
            "billpay",
            "paybill",
            "paylink",
            "gpay",
            "googlepay",
        ];
        // The exact amount-due headings above ("feespayable" and friends):
        // exempt from the prefix rule, and from the pay+fee/online
        // substring net at the end, which the Kotlin guard does not have
        // and which would otherwise re-block exactly those headings.
        let payable_heading = PAYABLE_PREFIXES
            .iter()
            .any(|prefix| label.strip_prefix(prefix) == Some("able"));
        if PAY_LABELS.contains(&label.as_str())
            || PAY_LABELS
                .get(1..)
                .unwrap_or_default()
                .iter()
                .any(|prefix| {
                    label.starts_with(prefix)
                        && !(PAYABLE_PREFIXES.contains(prefix)
                            && label.strip_prefix(prefix) == Some("able"))
                })
        {
            return true;
        }
        // A standalone (or camel-case) "pay" word is the same route with words
        // added ("Pay Hostel", "Pay via UPI", "PayHostel") — the Kotlin/JS
        // title guards refuse it, so it must not read back here either.
        // "Payroll" and "Payable" are single words of their own and stay.
        fn words(text: &str) -> Vec<String> {
            let mut out = Vec::new();
            let mut word = String::new();
            for ch in text.chars() {
                if !ch.is_ascii_alphanumeric() {
                    if !word.is_empty() {
                        out.push(std::mem::take(&mut word));
                    }
                } else {
                    // `word` holds ASCII only, so its last byte is its last char.
                    if ch.is_ascii_uppercase()
                        && word.as_bytes().last().is_some_and(u8::is_ascii_lowercase)
                    {
                        out.push(std::mem::take(&mut word));
                    }
                    word.push(ch.to_ascii_lowercase());
                }
            }
            if !word.is_empty() {
                out.push(word);
            }
            out
        }
        if words(text).iter().any(|word| {
            matches!(
                word.as_str(),
                "pay"
                    | "payment"
                    | "payments"
                    | "checkout"
                    | "epay"
                    | "mpay"
                    | "quickpay"
                    | "instapay"
                    | "billpay"
                    | "paybill"
                    | "paylink"
                    | "gpay"
                    | "googlepay"
            )
        }) {
            return true;
        }
        // "checkout" anywhere, like "payment": "feecheckout" has no word
        // boundary to split on and no "pay" for the check after it.
        label.contains("payment")
            || label.contains("checkout")
            || (!payable_heading
                && label.contains("pay")
                && (label.contains("online") || label.contains("fee")))
    }
    if is_payment_label(&page.title) || is_payment_label(&page.section) {
        return true;
    }
    // A gateway/checkout URL under an innocent title is still a payment page.
    // Judged like the shared Kotlin test (`isPaymentLikeHostAndPath`): percent
    // decoding first (bounded, so `/%70ayment` and `/%2570ayment` cannot slip
    // past), whole segments for the short names, and long gateway names
    // anywhere in the squashed URL while short ones must start or end a
    // segment, so "display/company" stays an ordinary page.
    fn percent_decoded(text: &str) -> String {
        fn once(text: &str) -> String {
            let bytes = text.as_bytes();
            let mut out = String::with_capacity(text.len());
            let mut i = 0;
            while i < bytes.len() {
                // Byte-wise, never slicing `text`: "%aé" would split a char.
                let hex = (bytes.get(i) == Some(&b'%') && i + 2 < bytes.len())
                    .then(|| {
                        let digit = |byte: u8| (byte as char).to_digit(16);
                        match (
                            bytes.get(i + 1).copied().and_then(digit),
                            bytes.get(i + 2).copied().and_then(digit),
                        ) {
                            (Some(hi), Some(lo)) => u8::try_from(hi * 16 + lo).ok(),
                            _ => None,
                        }
                    })
                    .flatten()
                    .filter(|byte| (0x20..=0x7e).contains(byte));
                match hex {
                    Some(byte) => {
                        out.push(byte as char);
                        i += 3;
                    }
                    None => {
                        let ch = text
                            .get(i..)
                            .and_then(|tail| tail.chars().next())
                            .unwrap_or_default();
                        out.push(ch);
                        i += ch.len_utf8().max(1);
                    }
                }
            }
            out
        }
        let mut current = text.to_owned();
        for _ in 0..3 {
            let next = once(&current);
            if next == current {
                break;
            }
            current = next;
        }
        current
    }
    let decoded = percent_decoded(&page.url).to_ascii_lowercase();
    let segments: Vec<&str> = decoded
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|segment| !segment.is_empty())
        .collect();
    const SEGMENTS: &[&str] = &[
        "pay", "payment", "payments", "checkout", "gateway", "upi", "gpay", "stripe", "paypal",
        "adyen", "bharatpe", "mobikwik",
    ];
    // A compound segment ending in "pay" ("amazonpay", "autopay", "epay")
    // is the pay-brand/route shape no token list can enumerate, as in the
    // Kotlin/JS segment test; no ordinary word ends that way ("display"/
    // "gateway" end in "lay"/"way", "company" in "pany").
    if segments.iter().any(|segment| {
        SEGMENTS.contains(segment) || (segment.len() > 3 && segment.ends_with("pay"))
    }) {
        return true;
    }
    let squashed = norm(&decoded);
    const TOKENS: &[&str] = &[
        "onlinepayment",
        "paynow",
        "hdfc",
        "billdesk",
        "razorpay",
        "payu",
        "ccavenue",
        "easebuzz",
        "sabpaisa",
        "eazypay",
        "cashfree",
        "juspay",
        "paytm",
        "phonepe",
        "instamojo",
        "worldline",
        "pinelabs",
        "payment",
        "checkout",
        "googlepay",
        "billpay",
        "paybill",
        "paylink",
        "feepay",
        "payfee",
        "payonline",
        "payfees",
        "proceedtopay",
        "freecharge",
        "sbiepay",
    ];
    TOKENS.iter().any(|token| {
        if token.len() >= 6 {
            squashed.contains(token)
        } else {
            segments
                .iter()
                .any(|segment| segment.starts_with(token) || segment.ends_with(token))
        }
    })
}

/// True when a bare `url` is payment-like, judged by the same URL test as
/// a stored page's. For other retained server-supplied links (the Discord
/// invite in `remote::access`): payment is permanently out, so a pay link
/// must not persist in a cache or shell state under an innocent name.
#[cfg(any(test, feature = "remote-server"))]
pub(crate) fn is_payment_like_url(url: &str) -> bool {
    is_payment_page(&VtopRecentPage {
        url: url.to_owned(),
        title: String::new(),
        section: String::new(),
    })
}

/// `page` with its fields trimmed: a padded url is the same page as its
/// trimmed spelling, never a second entry beside it.
/// The identity of a url for dedupe/purge matching: spellings a server
/// treats as the same page (a trailing slash, a fragment, host case,
/// percent-encoded unreserved characters) are one page here too, so a
/// payment page stored as `…/x/` cannot leave its `…/x` twin offered
/// under an innocent title. Path/query case stays: those can differ.
fn url_key(url: &str) -> String {
    let url = url.trim().split('#').next().unwrap_or_default();
    let url = url.trim_end_matches('/');
    let decoded = {
        let bytes = url.as_bytes();
        let mut out = String::with_capacity(url.len());
        let mut i = 0;
        while i < bytes.len() {
            let unreserved = (bytes.get(i) == Some(&b'%') && i + 2 < bytes.len())
                .then(|| {
                    let digit = |byte: u8| (byte as char).to_digit(16);
                    match (
                        bytes.get(i + 1).copied().and_then(digit),
                        bytes.get(i + 2).copied().and_then(digit),
                    ) {
                        (Some(hi), Some(lo)) => u8::try_from(hi * 16 + lo).ok(),
                        _ => None,
                    }
                })
                .flatten()
                .filter(|byte| {
                    byte.is_ascii_alphanumeric() || matches!(*byte, b'-' | b'.' | b'_' | b'~')
                });
            match unreserved {
                Some(byte) => {
                    out.push(byte as char);
                    i += 3;
                }
                None => {
                    let ch = url
                        .get(i..)
                        .and_then(|tail| tail.chars().next())
                        .unwrap_or_default();
                    out.push(ch);
                    i += ch.len_utf8().max(1);
                }
            }
        }
        out
    };
    match decoded.split_once("://") {
        Some((scheme, rest)) => {
            let (host, tail) = match rest.find('/') {
                Some(at) => rest.split_at(at),
                None => (rest, ""),
            };
            format!(
                "{}://{}{}",
                scheme.to_ascii_lowercase(),
                host.to_ascii_lowercase(),
                tail
            )
        }
        None => decoded,
    }
}

fn trimmed(page: VtopRecentPage) -> VtopRecentPage {
    VtopRecentPage {
        url: page.url.trim().to_owned(),
        title: page.title.trim().to_owned(),
        section: page.section.trim().to_owned(),
    }
}

/// `pages` as they may be offered or stored: trimmed, no blank url/title, no
/// payment page, first of each url only, at most [`KEEP`]. A url that appears
/// under a payment title anywhere in the list is dropped under every title:
/// the menu's data-url is opaque, so an innocent label on the same url cannot
/// prove it is a different page (the Kotlin recent filter drops both too, but
/// only if both reach it — deduping here first would hide the payment copy).
fn clean_pages(pages: Vec<VtopRecentPage>) -> Vec<VtopRecentPage> {
    let pages: Vec<VtopRecentPage> = pages.into_iter().map(trimmed).collect();
    // Owned urls: a borrowed set would still hold `pages` when the
    // `into_iter` below moves it.
    let blocked: HashSet<String> = pages
        .iter()
        .filter(|page| is_payment_page(page))
        .map(|page| url_key(&page.url))
        .collect();
    let mut seen = HashSet::new();
    let mut clean: Vec<VtopRecentPage> = pages
        .into_iter()
        .filter(|page| {
            !page.url.is_empty()
                && !page.title.is_empty()
                && !blocked.contains(&url_key(&page.url))
                && seen.insert(url_key(&page.url))
        })
        .collect();
    clean.truncate(KEEP);
    clean
}

impl StoredRecent {
    /// The pages, when they are `user`'s, cleaned (see [`clean_pages`]).
    fn of(self, user: &str) -> Vec<VtopRecentPage> {
        // A blank username (a tampered account file) is nobody: it must not
        // match a stored list whose owner is likewise blank and be offered
        // that list as its own.
        if user.trim().is_empty() || !self.user.trim().eq_ignore_ascii_case(user.trim()) {
            return Vec::new();
        }
        clean_pages(self.pages)
    }

    /// This list with its pages cleaned, owner kept as stored: what a purge writes back,
    /// whoever is signed in now.
    fn cleaned(self) -> Self {
        Self {
            user: self.user.trim().to_owned(),
            pages: clean_pages(self.pages),
        }
    }

    /// True when `page` must not be recorded against this list: blank, a
    /// payment page itself, or an innocent title on a url this list already
    /// holds under a payment title (the same opaque page, relabelled).
    fn refuses(&self, page: &VtopRecentPage) -> bool {
        let page = trimmed(page.clone());
        page.url.is_empty()
            || page.title.is_empty()
            || is_payment_page(&page)
            || self
                .pages
                .iter()
                .any(|old| url_key(&old.url) == url_key(&page.url) && is_payment_page(old))
    }

    /// True when the stored list holds a page cleaning would drop (payment, blank,
    /// duplicate, or beyond [`KEEP`]), so an access rewrites it clean. Owner-independent:
    /// another student's payment page is purged too, not left until they return.
    fn needs_purge(&self) -> bool {
        clean_pages(self.pages.clone()) != self.pages
    }

    /// `pages` with `page` first, for `user`. A payment page (or an empty one) is never
    /// added; the result is the cleaned list either way, so writing it purges the store.
    fn visited(self, user: &str, page: VtopRecentPage) -> Self {
        let page = trimmed(page);
        // Against another student's list `of` is empty, so a refused visit
        // there is the caller's purge-only path, never this overwrite; the
        // same-url payment check still applies to this student's own list,
        // whose cleaned form has already dropped that url under every title.
        let refused = self.refuses(&page);
        // A payment visit also purges the same url stored under an innocent
        // title: the visit just proved what that opaque url opens.
        let purge_url = is_payment_page(&page).then(|| url_key(&page.url));
        let existing: Vec<VtopRecentPage> = self
            .of(user)
            .into_iter()
            .filter(|old| {
                purge_url
                    .as_ref()
                    .is_none_or(|purge| *purge != url_key(&old.url))
            })
            .collect();
        let mut pages = if refused {
            existing
        } else {
            let mut pages = vec![page.clone()];
            pages.extend(
                existing
                    .into_iter()
                    .filter(|old| url_key(&old.url) != url_key(&page.url)),
            );
            pages
        };
        pages.truncate(KEEP);
        Self {
            user: user.trim().to_uppercase(),
            pages,
        }
    }
}

impl Core {
    /// The stored list, capped (see [`MAX_BYTES`]); `None` when absent,
    /// unreadable or over the cap — an over-cap file is never offered, and the
    /// next visit overwrites it clean.
    fn read_recent(&self) -> Option<StoredRecent> {
        let (bytes, _stamp) = match self
            .shared
            .fs
            .read_capped_with_stamp(&self.at(FILE), MAX_BYTES)
        {
            Ok(read) => read,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
            Err(error) => {
                warn!(file = FILE, %error, "recent pages unreadable");
                return None;
            }
        };
        serde_json::from_slice(&bytes)
            .inspect_err(|error| warn!(file = FILE, %error, "recent pages unreadable"))
            .ok()
    }

    /// The signed-in student's recent VTOP pages. A stored payment page is purged from the
    /// file itself, not just hidden, so it can never be offered or reopened again.
    pub fn vtop_recent(&self, flow: String) -> Vec<VtopRecentPage> {
        // Demo preview is pure RAM: the real student's list is neither shown
        // nor purged on disk from inside it.
        if self.is_demo_preview() {
            return Vec::new();
        }
        let user = self.signed_in_user(flow.clone());
        traced_sync("vtop_recent", &flow, || {
            let _lock = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(stored) = self.read_recent() else {
                return Ok(Vec::new());
            };
            // Purge first, whoever owns the list and whoever is signed in (or not): the
            // owner's other pages stay under their name for their next sign-in.
            let stored = if stored.needs_purge() {
                let cleaned = stored.cleaned();
                self.write_plain(FILE, &cleaned);
                cleaned
            } else {
                stored
            };
            Ok(match &user {
                Some(user) => stored.of(user),
                None => Vec::new(),
            })
        })
        .unwrap_or_default()
    }

    /// Puts `page` first in the signed-in student's list; returns the new list. A payment
    /// page is refused and any stored one purged, so the returned list never holds one.
    pub fn vtop_visited(&self, flow: String, page: VtopRecentPage) -> Vec<VtopRecentPage> {
        // Demo preview records nothing: signed in there as the demo account,
        // a visit would otherwise overwrite the real student's list under the
        // demo name (the read side already hides it from the preview).
        if self.is_demo_preview() {
            return Vec::new();
        }
        // A blank username is nobody (see `StoredRecent::of`): purge-only,
        // like signed out, never a list recorded under no name.
        let user = self
            .signed_in_user(flow.clone())
            .filter(|user| !user.trim().is_empty());
        traced_sync("vtop_visited", &flow, || {
            let _lock = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
            let stored = self.read_recent().unwrap_or_default();
            // A payment visit purges its url from the store under every title,
            // whoever owns the list; cleaning alone only drops urls the store
            // itself holds under a payment title.
            let purge_visit_url = is_payment_page(&page)
                && stored
                    .pages
                    .iter()
                    .any(|old| url_key(&old.url) == url_key(&page.url));
            let purge = |stored: StoredRecent| {
                let mut cleaned = stored.cleaned();
                if purge_visit_url {
                    cleaned
                        .pages
                        .retain(|old| url_key(&old.url) != url_key(&page.url));
                }
                self.write_plain(FILE, &cleaned);
            };
            let Some(user) = &user else {
                // Signed out nothing is recorded, but a stored payment page still goes.
                if stored.needs_purge() || purge_visit_url {
                    purge(stored);
                }
                return Ok(Vec::new());
            };
            // An empty visit changes nothing, unless the store needs its payment purge.
            if page.url.trim().is_empty() && !stored.needs_purge() {
                return Ok(stored.of(user));
            }
            // A refused visit (blank, payment, or a relabelled payment url)
            // records nothing; against another student's list it must only
            // purge, not overwrite their pages with an empty list under this
            // student's name.
            if stored.refuses(&page) && !stored.user.trim().eq_ignore_ascii_case(user.trim()) {
                if stored.needs_purge() || purge_visit_url {
                    purge(stored);
                }
                return Ok(Vec::new());
            }
            let next = stored.visited(user, page);
            self.write_plain(FILE, &next);
            Ok(next.pages)
        })
        .unwrap_or_default()
    }
}
