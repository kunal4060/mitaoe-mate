//! The ERP pages the signed-in student opened lately in the in-app ERP, newest first, in
//! `erp_recent.json`; another student's list reads as empty.
//!
//! Payment pages are never recorded and never read back: payment is permanently out of the
//! app (fees read-only, no gateway), so the ERP payment menu items
//! (`erp_proto::pagespec::EXCLUDED_MENU_LABELS`) are refused on visit and purged from a list
//! stored before the exclusion, on read as well as on the next visit. The purge does not
//! wait for the list's owner to sign in again: a payment page left by another student (or
//! read while signed out) is removed from the file on first access, keeping that student's
//! other pages under their name. A url held under a payment title is dropped under every
//! title, and a payment visit purges its url from the store likewise.
//!
//! Only a url's scheme, host and safe route are ever stored: its query,
//! fragment and userinfo are stripped on record and on load (an entry stored
//! before that stripping is rewritten sanitized on first access, whoever owns
//! it), so a session-encrypted query a menu `data-url` might one day carry
//! cannot persist in the plaintext JSON. The path gets the same treatment: a
//! MasterSoft `data-url` may carry the session-encrypted material as a path
//! segment (`/<enc>/my-time-table`), so an enc-shaped segment is stripped on
//! record, keeping label + safe route only, and a stored entry still carrying
//! one is dropped outright on first access rather than offered or rewritten
//! redacted. Payment detection still judges the original url first — a pay
//! token hiding in the query must refuse the page, not be stripped into an
//! innocent-looking shortcut.

#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::sync::{Mutex, PoisonError};

use erp_proto::pagespec::is_excluded_menu_label;
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::{Core, traced_sync};
use mmate_domain::dev::ErpRecentPage;

pub(crate) const FILE: &str = "erp_recent.json";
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
    pages: Vec<ErpRecentPage>,
}

/// `text` with full-width ASCII and accented Latin letters folded to plain
/// ASCII, mirroring the Kotlin guard's `foldErpLabel`: "Ｐａｙ Ｎｏｗ" and
/// "Páy Now" are the pay action they read as, not a label with its letters
/// filtered away before the checks below ever see them.
fn fold_label(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        // Mathematical/circled letter blocks are the same letters in a
        // display font (math-bold or circled letters):
        // filtering them away left "py"/"" and the pay action read back.
        let code = ch as u32;
        let math = [
            (0x1d400, 0x1d419, b'A'),
            (0x1d41a, 0x1d433, b'a'),
            (0x1d434, 0x1d44d, b'A'),
            (0x1d44e, 0x1d467, b'a'),
            (0x1d468, 0x1d481, b'A'),
            (0x1d482, 0x1d49b, b'a'),
            (0x1d5a0, 0x1d5b9, b'A'),
            (0x1d5ba, 0x1d5d3, b'a'),
            (0x1d5d4, 0x1d5ed, b'A'),
            (0x1d5ee, 0x1d607, b'a'),
            (0x1d608, 0x1d621, b'A'),
            (0x1d622, 0x1d63b, b'a'),
            (0x1d63c, 0x1d655, b'A'),
            (0x1d656, 0x1d66f, b'a'),
            (0x1d670, 0x1d689, b'A'),
            (0x1d68a, 0x1d6a3, b'a'),
            (0x24b6, 0x24cf, b'A'),
            (0x24d0, 0x24e9, b'a'),
            (0xff21, 0xff3a, b'A'),
            (0xff41, 0xff5a, b'a'),
        ]
        .iter()
        .find_map(|&(lo, hi, base)| {
            (lo..=hi)
                .contains(&code)
                .then(|| (base + (code - lo) as u8) as char)
        });
        if let Some(ascii) = math {
            out.push(ascii);
            continue;
        }
        match ch {
            'Ａ'..='Ｚ' => out.push((b'A' + (ch as u32 - 'Ａ' as u32) as u8) as char),
            'ａ'..='ｚ' => out.push((b'a' + (ch as u32 - 'ａ' as u32) as u8) as char),
            '０'..='９' => out.push((b'0' + (ch as u32 - '０' as u32) as u8) as char),
            'À'..='Å' | 'à'..='å' => out.push('a'),
            'Æ' | 'æ' => out.push_str("ae"),
            'Ç' | 'ç' | 'Č' | 'č' => out.push('c'),
            'È'..='Ë' | 'è'..='ë' => out.push('e'),
            'Ð' | 'ð' => out.push('d'),
            'Ğ' | 'ğ' => out.push('g'),
            'Ì'..='Ï' | 'ì'..='ï' | 'İ' | 'ı' => out.push('i'),
            'Ñ' | 'ñ' => out.push('n'),
            'Ò'..='Ö' | 'ò'..='ö' | 'Ø' | 'ø' => out.push('o'),
            'Œ' | 'œ' => out.push_str("oe"),
            'Š' | 'š' | 'Ş' | 'ş' => out.push('s'),
            'Ù'..='Ü' | 'ù'..='ü' => out.push('u'),
            'Ý' | 'ý' | 'ÿ' => out.push('y'),
            'Þ' | 'þ' => out.push_str("th"),
            'ß' => out.push_str("ss"),
            'Ž' | 'ž' => out.push('z'),
            // Latin Extended-A diacritics the first table missed: a macron-a
            // (macron) filtered to "py" and slipped every check below.
            'Ā' | 'ā' | 'Ă' | 'ă' | 'Ą' | 'ą' => out.push('a'),
            'Ć' | 'ć' | 'Ĉ' | 'ĉ' | 'Ċ' | 'ċ' => out.push('c'),
            'Ď' | 'ď' | 'Đ' | 'đ' => out.push('d'),
            'Ē' | 'ē' | 'Ĕ' | 'ĕ' | 'Ė' | 'ė' | 'Ę' | 'ę' | 'Ě' | 'ě' => out.push('e'),
            'Ĝ' | 'ĝ' | 'Ġ' | 'ġ' | 'Ģ' | 'ģ' => out.push('g'),
            'Ĥ' | 'ĥ' | 'Ħ' | 'ħ' => out.push('h'),
            'Ĩ' | 'ĩ' | 'Ī' | 'ī' | 'Ĭ' | 'ĭ' | 'Į' | 'į' => out.push('i'),
            'Ĵ' | 'ĵ' => out.push('j'),
            'Ķ' | 'ķ' => out.push('k'),
            'Ĺ' | 'ĺ' | 'Ļ' | 'ļ' | 'Ľ' | 'ľ' | 'Ŀ' | 'ŀ' | 'Ł' | 'ł' => out.push('l'),
            'Ń' | 'ń' | 'Ņ' | 'ņ' | 'Ň' | 'ň' | 'Ŋ' | 'ŋ' => out.push('n'),
            'Ō' | 'ō' | 'Ŏ' | 'ŏ' | 'Ő' | 'ő' => out.push('o'),
            'Ŕ' | 'ŕ' | 'Ŗ' | 'ŗ' | 'Ř' | 'ř' => out.push('r'),
            'Ś' | 'ś' | 'Ŝ' | 'ŝ' => out.push('s'),
            'Ť' | 'ť' | 'Ŧ' | 'ŧ' => out.push('t'),
            'Ũ' | 'ũ' | 'Ū' | 'ū' | 'Ŭ' | 'ŭ' | 'Ů' | 'ů' | 'Ű' | 'ű' | 'Ų' | 'ų' => {
                out.push('u')
            }
            'Ŵ' | 'ŵ' => out.push('w'),
            'Ŷ' | 'ŷ' => out.push('y'),
            'Ź' | 'ź' | 'Ż' | 'ż' => out.push('z'),
            // Cyrillic/Greek homoglyphs of Latin letters (a Cyrillic a in
            // Cyrillic a): visually the pay action, filtered to "py" before.
            'А' | 'а' | 'α' | 'Α' => out.push('a'),
            'В' | 'в' | 'Β' => out.push('b'),
            'С' | 'с' | 'ϲ' => out.push('c'),
            'Е' | 'е' | 'ε' | 'Ε' => out.push('e'),
            'Н' | 'н' | 'Η' => out.push('h'),
            'І' | 'і' | 'ι' | 'Ι' | 'ї' | 'Ї' => out.push('i'),
            'Ј' | 'ј' => out.push('j'),
            'К' | 'к' | 'κ' | 'Κ' => out.push('k'),
            'М' | 'м' | 'Μ' => out.push('m'),
            'Ν' | 'ν' => out.push('n'),
            'О' | 'о' | 'ο' | 'Ο' => out.push('o'),
            'Р' | 'р' | 'ρ' | 'Ρ' => out.push('p'),
            'Ѕ' | 'ѕ' => out.push('s'),
            'Т' | 'т' | 'τ' | 'Τ' => out.push('t'),
            'υ' | 'Υ' => out.push('u'),
            'Х' | 'х' | 'χ' | 'Χ' => out.push('x'),
            'У' | 'у' => out.push('y'),
            'Ζ' | 'ζ' => out.push('z'),
            _ => out.push(ch),
        }
    }
    out
}

fn norm_label(text: &str) -> String {
    fold_label(text)
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase()
}

/// True when `page` is an ERP payment page, which is never recorded or offered again.
/// The excluded-label check catches the menu items verbatim; the wider net catches the
/// same page stored under a drifted title ("Online Payments", "Pay Fees Online", a
/// payment section with a plain title) or a payment URL under a renamed title. Erring
/// wide only ever costs a recent-page shortcut, never a read-only fees page, whose
/// labels ("Fees Details", the amount-due heading "Fees Payable") name no payment action.
fn is_payment_page(page: &ErpRecentPage) -> bool {
    if is_excluded_menu_label(&page.section, &page.title) {
        return true;
    }
    // One label test for title and section alike: a payment section with a
    // plain title ("Hostel" under "PayOnline") is the same page, and judging
    // the section by a shorter word list let exactly that read back.
    fn is_payment_label(text: &str) -> bool {
        let label = norm_label(text);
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
            // A payment method or gateway named on its own ("Paytm",
            // "PhonePe") is the pay action with the verb left off; the
            // Kotlin guard's exact/prefix lists carry these, so a stored
            // one must not read back here either. ("upi" is exact/word
            // only there, never a prefix, so it lives in the word list.)
            "paytm",
            "phonepe",
            "razorpay",
            "billdesk",
            "ccavenue",
            "easebuzz",
            "cashfree",
            "juspay",
            // The URL token list below already names these gateways; as a
            // bare title/section ("PayU", "Stripe", "SabPaisa") they read
            // back before, since no "pay" word or fee/online substring
            // fires for them.
            "payu",
            "stripe",
            "paypal",
            "adyen",
            "bharatpe",
            "mobikwik",
            "sabpaisa",
            "instamojo",
            "worldline",
            "pinelabs",
            "freecharge",
            "sbiepay",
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
            // The previous char as printed, not as stored: `word` is
            // lower-cased, so judging the split on its last byte split
            // before every capital of an all-caps word too — "UPI"
            // became u/p/i and matched nothing.
            let mut prev: Option<char> = None;
            for ch in fold_label(text).chars() {
                if !ch.is_ascii_alphanumeric() {
                    if !word.is_empty() {
                        out.push(std::mem::take(&mut word));
                    }
                    prev = None;
                } else {
                    if ch.is_ascii_uppercase() && prev.is_some_and(|p| p.is_ascii_lowercase()) {
                        out.push(std::mem::take(&mut word));
                    }
                    word.push(ch.to_ascii_lowercase());
                    prev = Some(ch);
                }
            }
            if !word.is_empty() {
                out.push(word);
            }
            out
        }
        if words(text).iter().any(|word| {
            // A compound word ending in "pay" ("AutoPay", "SamsungPay",
            // "EazyPay") is the pay-brand shape, as in the URL segment
            // test below; "payable"/"payroll" do not end in "pay".
            (word.len() > 3 && word.ends_with("pay"))
                || matches!(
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
                        | "upi"
                        | "paytm"
                        | "phonepe"
                        | "razorpay"
                        | "billdesk"
                        | "ccavenue"
                        | "easebuzz"
                        | "cashfree"
                        | "juspay"
                        | "payu"
                        | "stripe"
                        | "paypal"
                        | "adyen"
                        | "bharatpe"
                        | "mobikwik"
                        | "sabpaisa"
                        | "instamojo"
                        | "worldline"
                        | "pinelabs"
                        | "freecharge"
                        | "sbiepay"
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
                    .filter(|byte| (0x20..=0x7e).contains(byte) || matches!(byte, 0 | 9 | 10 | 13));
                match hex {
                    Some(byte) => {
                        // A percent-encoded tab/newline/NUL is a separator
                        // to the URL parser/server, not glue: "pa%09yment"
                        // must not squish past the segment/token checks.
                        out.push(if (0x20..=0x7e).contains(&byte) {
                            byte as char
                        } else {
                            ' '
                        });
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
    // Browsers strip ASCII tab/newline anywhere in a URL before parsing
    // it, so a literal tab glues, it does not separate: `gate<TAB>way`
    // and `u<TAB>pi` open the gateway/UPI route they spell. (The
    // percent-encoded form above separates instead, and the squashed
    // token scan still catches `pa%09yment`.) Strip them before judging,
    // or the segment-exact names slip past split into halves.
    let url: String = page
        .url
        .chars()
        .filter(|c| !matches!(c, '\t' | '\r' | '\n'))
        .collect();
    let decoded = fold_label(&percent_decoded(&url)).to_ascii_lowercase();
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
    let squashed = norm_label(&decoded);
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
    is_payment_page(&ErpRecentPage {
        url: url.to_owned(),
        title: String::new(),
        section: String::new(),
    })
}

/// The identity of a url for dedupe/purge matching: spellings a server
/// treats as the same page (a trailing slash, host case, percent-encoded
/// unreserved characters) are one page here too, so a payment page stored
/// as `…/x/` cannot leave its `…/x` twin offered under an innocent title.
/// Query, fragment and userinfo are no part of the identity — they are
/// stripped before storage (see [`sanitized_url`]), so two visits differing
/// only in a session query are the same recent page. Neither is an
/// enc-shaped path segment or a matrix parameter: the stored form is the
/// safe route, so a visit under a fresh session segment keys as the same
/// page (and a payment visit purges its stored safe-route twin). Path case
/// stays: it can select a different page.
fn url_key(url: &str) -> String {
    // Browsers strip ASCII tab/newline anywhere in a URL, so the tabbed
    // spelling is the same page as the plain one (see `is_payment_page`).
    let stripped: String = url
        .chars()
        .filter(|c| !matches!(c, '\t' | '\r' | '\n'))
        .collect();
    // Everything from the first `?`/`#` is query/fragment: never stored,
    // never part of the key. Leading/trailing C0 controls go too, as the
    // URL parser strips them: `\x01https://…` is the plain page.
    let trimmed = stripped.trim_matches(|c: char| c <= ' ');
    let main = trimmed.split(['?', '#']).next().unwrap_or_default();
    // Browsers treat backslashes as slashes in special-scheme URLs, so
    // `https:\\erp\opaque` is the same page as its slash spelling.
    let main = main.replace('\\', "/");
    let decoded = {
        let bytes = main.as_bytes();
        let mut out = String::with_capacity(main.len());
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
                    byte.is_ascii_alphanumeric()
                        || matches!(*byte, b'-' | b'.' | b'_' | b'~' | b'/' | b'\\')
                });
            match unreserved {
                Some(byte) => {
                    out.push(if byte == b'\\' { '/' } else { byte as char });
                    i += 3;
                }
                None => {
                    let ch = main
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
    // Dot segments resolve the way the server/browser resolves them, so
    // `/x/../opaque` and `/./opaque` cannot leave an innocent twin of a
    // payment page behind. Empty segments collapse likewise.
    fn normalise_path(path: &str) -> String {
        let absolute = path.starts_with('/');
        let mut segments: Vec<&str> = Vec::new();
        for segment in path.split('/') {
            // Matrix parameters are session material, not route identity.
            let segment = segment.split(';').next().unwrap_or_default();
            match segment {
                "" | "." => {}
                ".." => {
                    if segments.last().is_some_and(|last| *last != "..") {
                        segments.pop();
                    } else if !absolute {
                        segments.push(segment);
                    }
                }
                _ if enc_shaped_segment(segment) => {}
                _ => segments.push(segment),
            }
        }
        let joined = segments.join("/");
        if absolute && !joined.is_empty() {
            format!("/{joined}")
        } else if absolute {
            String::new()
        } else {
            joined
        }
    }
    // Scheme-relative and http spellings open the same page in the web
    // view; userinfo, a default port and a trailing-dot host do not make
    // a different page either. A special scheme with its slashes missing
    // or multiplied (`https:host/x`, `https:///host/x`) is the same page
    // to the browser too, so its authority is read the same way here —
    // otherwise the userinfo `sanitized_url` strips from that spelling
    // would still key it apart from its plain twin.
    let decoded = match decoded.split_once(':') {
        Some((scheme, rest))
            if matches!(
                scheme.to_ascii_lowercase().as_str(),
                "http" | "https" | "ws" | "wss" | "ftp"
            ) =>
        {
            format!("{scheme}://{}", rest.trim_start_matches('/'))
        }
        _ => decoded,
    };
    let (scheme, rest) = match decoded.split_once("://") {
        Some((scheme, rest)) => (scheme.to_ascii_lowercase(), rest.to_owned()),
        None => match decoded.strip_prefix("//") {
            Some(rest) => ("https".to_owned(), rest.to_owned()),
            None => (String::new(), decoded.clone()),
        },
    };
    if scheme.is_empty() {
        normalise_path(&rest)
    } else {
        let scheme = if scheme == "http" { "https" } else { &scheme };
        let (authority, path) = match rest.find('/') {
            Some(at) => rest.split_at(at),
            None => (rest.as_str(), ""),
        };
        let authority = authority.rsplit('@').next().unwrap_or_default();
        let host = if let Some(close) = authority.find(']') {
            let (host, port) = authority.split_at(close + 1);
            match port {
                "" | ":80" | ":443" => host,
                _ => authority,
            }
        } else {
            match authority.rsplit_once(':') {
                Some((host, "80" | "443")) => host,
                _ => authority,
            }
        };
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        format!("{scheme}://{host}{}", normalise_path(path))
    }
}

/// `page` with its fields trimmed: a padded url is the same page as its
/// trimmed spelling, never a second entry beside it. The url itself is
/// otherwise untouched here — payment detection must judge the original,
/// query included, before [`sanitized`] strips it for storage.
fn trimmed(page: ErpRecentPage) -> ErpRecentPage {
    ErpRecentPage {
        url: page.url.trim().to_owned(),
        title: page.title.trim().to_owned(),
        section: page.section.trim().to_owned(),
    }
}

/// `segment` percent-decoded (bounded, printable ASCII only), so an
/// enc-shaped segment spelled `%41%42…` is judged as the token it opens.
fn percent_decoded_segment(segment: &str) -> String {
    fn once(text: &str) -> String {
        let bytes = text.as_bytes();
        let mut out = String::with_capacity(text.len());
        let mut i = 0;
        while i < bytes.len() {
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
    let mut current = segment.to_owned();
    for _ in 0..3 {
        let next = once(&current);
        if next == current {
            break;
        }
        current = next;
    }
    current
}

/// True when a path `segment` is shaped like session-encrypted material
/// rather than a route slug: a long opaque token (base64/base64url/hex,
/// mixed case with digits, a UUID, a long single-case blob). MasterSoft
/// menu urls put that material in the path (`/<enc>/my-time-table`), and
/// `erp_recent.json` is plaintext offered again across sessions, so such a
/// segment must never persist verbatim. Route slugs survive: hyphen/
/// underscore words (`student-complete-detail`, `student_complete_detail_2026`),
/// camel-case without digits, and short segments are not token-shaped. A
/// long camel-case segment carrying digits is sacrificed — erring wide
/// only costs a shortcut segment, never a page.
fn enc_shaped_segment(segment: &str) -> bool {
    // A matrix parameter (`attendance;jsessionid=…`) is judged by the
    // route before it; the parameter itself is stripped by the caller.
    let core = segment.split(';').next().unwrap_or_default();
    let decoded = percent_decoded_segment(core);
    let token = decoded.trim_end_matches('=');
    if token.len() < 20 {
        return false;
    }
    let bytes = token.as_bytes();
    let uuid = token.len() == 36
        && bytes.iter().enumerate().all(|(n, b)| {
            if matches!(n, 8 | 13 | 18 | 23) {
                *b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        });
    if uuid {
        return true;
    }
    // Token charset only: a slug's `@`, `:` or other punctuation, and any
    // non-ASCII, means this is not an opaque ASCII blob.
    if !bytes
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'-' | b'_' | b'.' | b'='))
    {
        return false;
    }
    let upper = bytes.iter().any(u8::is_ascii_uppercase);
    let lower = bytes.iter().any(u8::is_ascii_lowercase);
    let digit = bytes.iter().any(u8::is_ascii_digit);
    if upper && lower && digit {
        return true;
    }
    if token.len() >= 32 && bytes.iter().all(u8::is_ascii_hexdigit) {
        return true;
    }
    // A long single-case blob with digits and no word separators
    // (lowercase hex/base32-style): the separator-free shape is what a
    // slug never has at this length.
    token.len() >= 32
        && digit
        && (upper || lower)
        && bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/'))
}

/// `path` with every enc-shaped segment removed and every matrix
/// parameter (`;jsessionid=…`) stripped, keeping the safe route. Returns
/// the path unchanged when nothing was removed (spelling, backslashes and
/// trailing slash preserved verbatim), else the rebuilt route and whether
/// any route segment remains.
fn safe_route_path(path: &str) -> (String, bool, bool) {
    let mut kept: Vec<&str> = Vec::new();
    let mut changed = false;
    for segment in path.split(['/', '\\']) {
        if segment.is_empty() || segment == "." || segment == ".." {
            kept.push(segment);
            continue;
        }
        let core = segment.split(';').next().unwrap_or_default();
        if core.len() != segment.len() {
            changed = true;
        }
        if core.is_empty() || enc_shaped_segment(core) {
            changed = true;
            continue;
        }
        kept.push(core);
    }
    if !changed {
        return (path.to_owned(), false, true);
    }
    let leading = match path.chars().next() {
        Some('/') => "/",
        Some('\\') => "\\",
        _ => "",
    };
    let segments: Vec<&str> = kept.into_iter().filter(|s| !s.is_empty()).collect();
    let remains = segments.iter().any(|s| !matches!(*s, "." | ".."));
    let mut route = format!("{leading}{}", segments.join("/"));
    if path.ends_with(['/', '\\']) && remains && !route.ends_with('/') {
        route.push('/');
    }
    (route, true, remains)
}

/// Where the authority starts in `main` (a url already cut at its query/
/// fragment), if it has one: after `scheme://` (backslashes count, as the
/// browser reads them; a special scheme needs no slashes at all), or after
/// a scheme-relative `//`.
fn authority_start(main: &str) -> Option<usize> {
    let scheme_end = main.find(':').filter(|&colon| {
        let scheme = main.get(..colon).unwrap_or_default();
        scheme
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    });
    match scheme_end {
        Some(colon) => {
            let after = main.get(colon + 1..).unwrap_or_default();
            let slashes = after
                .bytes()
                .take_while(|byte| matches!(byte, b'/' | b'\\'))
                .count();
            let special = matches!(
                main.get(..colon)
                    .unwrap_or_default()
                    .to_ascii_lowercase()
                    .as_str(),
                "http" | "https" | "ws" | "wss" | "ftp"
            );
            (special || slashes >= 2).then_some(colon + 1 + slashes)
        }
        None => {
            let slashes = main
                .bytes()
                .take_while(|byte| matches!(byte, b'/' | b'\\'))
                .count();
            (slashes >= 2).then_some(slashes)
        }
    }
}

/// The path portion of `main` (query/fragment already cut), and the byte
/// offset it starts at. No authority means the whole url is the path
/// (relative/opaque); an authority with no slash after it has no path.
fn path_of(main: &str) -> Option<(usize, &str)> {
    match authority_start(main) {
        Some(start) => {
            let rest = main.get(start..).unwrap_or_default();
            rest.find(['/', '\\'])
                .map(|at| (start + at, rest.get(at..).unwrap_or_default()))
        }
        None => Some((0, main)),
    }
}

/// True when `authority`'s host is enc-shaped: the blob parked in host
/// position. Userinfo is stripped separately and the port is not
/// material; a dotted host is a name, not a blob, however long and
/// mixed-case its spelling.
fn enc_shaped_host(authority: &str) -> bool {
    let host = authority.rsplit('@').next().unwrap_or_default();
    let host = host.split(':').next().unwrap_or_default();
    !host.contains('.') && enc_shaped_segment(host)
}

/// True when `url`'s path (or its authority, where a slash-starved
/// spelling parks the blob in host position) still carries enc-shaped
/// material or a matrix parameter: a stored entry like that predates the
/// stripping and is dropped on load, never offered or rewritten redacted.
fn has_enc_segment(url: &str) -> bool {
    let stripped: String = url
        .chars()
        .filter(|c| !matches!(c, '\t' | '\r' | '\n'))
        .collect();
    let trimmed = stripped.trim_matches(|c: char| c <= ' ');
    let main = trimmed.split(['?', '#']).next().unwrap_or_default();
    if let Some(start) = authority_start(main) {
        let rest = main.get(start..).unwrap_or_default();
        let authority = rest.split(['/', '\\']).next().unwrap_or_default();
        if enc_shaped_host(authority) {
            return true;
        }
    }
    let Some((_, path)) = path_of(main) else {
        return false;
    };
    path.split(['/', '\\']).any(|segment| {
        segment.contains(';') && segment.split(';').nth(1).is_some_and(|p| p.contains('='))
            || enc_shaped_segment(segment)
    })
}

/// `url` as it may be stored or offered: scheme, host and safe route only.
/// The query and fragment go (a menu `data-url` query can carry
/// session-encrypted material, and `erp_recent.json` is plaintext), and so
/// does any userinfo (`https://user:secret@host/…` keeps only the host it
/// really opens). Enc-shaped path segments and matrix parameters go too
/// (see [`enc_shaped_segment`]): `/<enc>/my-time-table` is stored as the
/// label's safe route `/my-time-table`, never with the session material
/// verbatim. Relative/opaque urls and their `@` segments otherwise stay —
/// only an authority's userinfo is credentials. Existing logic accepts
/// relative urls and any host (the web view's own guard judges where a
/// shortcut may go); a url that is nothing but query/fragment, or nothing
/// but enc material with no safe route left, sanitizes to empty and is
/// dropped as blank by the callers.
fn sanitized_url(url: &str) -> String {
    // Browsers strip ASCII tab/newline anywhere in a URL (see
    // `is_payment_page`): the stored spelling must not keep them either,
    // or the offered shortcut opens a page its printed url does not spell.
    // Leading/trailing C0 controls and space go likewise, as the URL
    // parser strips them — left in, `\x01https://user:secret@host/…`
    // hides its scheme and the userinfo would persist.
    let stripped: String = url
        .chars()
        .filter(|c| !matches!(c, '\t' | '\r' | '\n'))
        .collect();
    let trimmed = stripped.trim_matches(|c: char| c <= ' ');
    let main = trimmed.split(['?', '#']).next().unwrap_or_default();
    // An enc-shaped authority is the blob parked in host position
    // (`https:///<enc>/route`): there is no safe host to keep.
    if authority_start(main).is_some_and(|start| {
        let rest = main.get(start..).unwrap_or_default();
        let authority = rest.split(['/', '\\']).next().unwrap_or_default();
        enc_shaped_host(authority)
    }) {
        return String::new();
    }
    let no_userinfo = match authority_start(main) {
        Some(start) => {
            let rest = main.get(start..).unwrap_or_default();
            let authority = rest.split(['/', '\\']).next().unwrap_or_default();
            // The last `@` in the authority ends the userinfo; an `@` in
            // the path beyond it is an ordinary path character and stays.
            match authority.rfind('@') {
                Some(at) => format!(
                    "{}{}",
                    main.get(..start).unwrap_or_default(),
                    rest.get(at + 1..).unwrap_or_default()
                ),
                None => main.to_owned(),
            }
        }
        None => main.to_owned(),
    };
    let Some((path_start, path)) = path_of(&no_userinfo) else {
        return no_userinfo;
    };
    let (route, changed, remains) = safe_route_path(path);
    if changed && !remains {
        // Nothing but enc material: no safe route to offer.
        return String::new();
    }
    format!(
        "{}{route}",
        no_userinfo.get(..path_start).unwrap_or_default()
    )
}

/// `page` trimmed, with its url sanitized for storage (see
/// [`sanitized_url`]). Only ever applied after payment detection has
/// judged the original url.
fn sanitized(page: ErpRecentPage) -> ErpRecentPage {
    let page = trimmed(page);
    ErpRecentPage {
        url: sanitized_url(&page.url),
        ..page
    }
}

/// `pages` as they may be offered or stored: trimmed, url sanitized to
/// scheme/host/safe route (see [`sanitized_url`]), no blank url/title, no
/// payment page, first of each url only, at most [`KEEP`]. A stored page
/// still carrying an enc-shaped path segment predates the stripping and is
/// dropped outright, not redacted and kept: its route was never proven
/// safe, and the next visit re-records it clean. A url that appears under
/// a payment title anywhere in the list is dropped under every title: the
/// menu's data-url is opaque, so an innocent label on the same url cannot
/// prove it is a different page (the Kotlin recent filter drops both too, but
/// only if both reach it — deduping here first would hide the payment copy).
/// Payment detection runs on the original urls, before sanitizing: a pay
/// token in a query the sanitizer would strip still blocks its page (and,
/// the key being the stripped form, every query variant of it).
fn clean_pages(pages: Vec<ErpRecentPage>) -> Vec<ErpRecentPage> {
    let pages: Vec<ErpRecentPage> = pages.into_iter().map(trimmed).collect();
    // Owned urls: a borrowed set would still hold `pages` when the
    // `into_iter` below moves it.
    let blocked: HashSet<String> = pages
        .iter()
        .filter(|page| is_payment_page(page))
        .map(|page| url_key(&page.url))
        .collect();
    let mut seen = HashSet::new();
    let mut clean: Vec<ErpRecentPage> = pages
        .into_iter()
        .filter(|page| !has_enc_segment(&page.url))
        .map(sanitized)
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
    fn of(self, user: &str) -> Vec<ErpRecentPage> {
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
    fn refuses(&self, page: &ErpRecentPage) -> bool {
        let page = trimmed(page.clone());
        // A url that is nothing but query/fragment, or nothing but an
        // enc-shaped segment with no safe route, sanitizes to blank:
        // there is no page to record, only the material being stripped.
        sanitized_url(&page.url).is_empty()
            || page.title.is_empty()
            || is_payment_page(&page)
            || self
                .pages
                .iter()
                .any(|old| url_key(&old.url) == url_key(&page.url) && is_payment_page(old))
    }

    /// True when the stored list holds a page cleaning would drop or rewrite
    /// (payment, blank, duplicate, beyond [`KEEP`], a url still carrying the
    /// query/fragment/userinfo sanitizing strips, or an enc-shaped path
    /// segment cleaning drops), so an access rewrites it clean.
    /// Owner-independent: another student's payment page is purged too, and
    /// their stored query sanitized and enc entry dropped, not left until
    /// they return.
    fn needs_purge(&self) -> bool {
        clean_pages(self.pages.clone()) != self.pages
    }

    /// `pages` with `page` first, for `user`. A payment page (or an empty one) is never
    /// added; the result is the cleaned list either way, so writing it purges the store.
    fn visited(self, user: &str, page: ErpRecentPage) -> Self {
        let page = trimmed(page);
        // Against another student's list `of` is empty, so a refused visit
        // there is the caller's purge-only path, never this overwrite; the
        // same-url payment check still applies to this student's own list,
        // whose cleaned form has already dropped that url under every title.
        let refused = self.refuses(&page);
        // A payment visit also purges the same url stored under an innocent
        // title: the visit just proved what that opaque url opens.
        let purge_url = is_payment_page(&page).then(|| url_key(&page.url));
        let existing: Vec<ErpRecentPage> = self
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
            // Recorded sanitized: the refusal/payment checks above judged
            // the original url, query included; only scheme/host/path is
            // ever written (or returned) from here.
            let page = sanitized(page);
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

    /// The signed-in student's recent ERP pages. A stored payment page is purged from the
    /// file itself, not just hidden, so it can never be offered or reopened again; a
    /// stored url still carrying query/fragment/userinfo is likewise rewritten
    /// sanitized on this first access, whoever owns the list, and a stored
    /// entry still carrying an enc-shaped path segment is dropped from the
    /// file outright.
    pub fn erp_recent(&self, flow: String) -> Vec<ErpRecentPage> {
        // Demo preview is pure RAM: the real student's list is neither shown
        // nor purged on disk from inside it.
        if self.is_demo_preview() {
            return Vec::new();
        }
        let user = self.signed_in_user(flow.clone());
        traced_sync("erp_recent", &flow, || {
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
    pub fn erp_visited(&self, flow: String, page: ErpRecentPage) -> Vec<ErpRecentPage> {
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
        traced_sync("erp_visited", &flow, || {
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
