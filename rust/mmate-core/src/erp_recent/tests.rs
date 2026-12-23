use super::*;

fn page(url: &str) -> ErpRecentPage {
    ErpRecentPage {
        url: url.into(),
        title: url.to_uppercase(),
        section: String::new(),
    }
}

#[test]
fn bare_payment_urls_are_payment_like_for_other_retained_links() {
    // The Discord invite cache reuses this test: a pay link pushed by the
    // server must not persist under an innocent name.
    for url in [
        "https://pay.razorpay.com/plink",
        "https://discord.gg/checkout",
        "https://example.invalid/fees/payonline",
    ] {
        assert!(is_payment_like_url(url), "{url}");
    }
    for url in ["https://discord.gg/ENKbGUjZuT", "https://discord.gg/live"] {
        assert!(!is_payment_like_url(url), "{url}");
    }
}

#[test]
fn reads_the_flutter_json_for_its_student_only() {
    let stored: StoredRecent = serde_json::from_str(
        r#"{"user":"23BCE1234","pages":[{"url":"a","title":"A","section":"S"},{"url":"","title":"x"}]}"#,
    )
    .unwrap();
    assert_eq!(
        stored.of("23bce1234"),
        vec![ErpRecentPage {
            url: "a".into(),
            title: "A".into(),
            section: "S".into()
        }]
    );
    assert!(StoredRecent::default().of("23BCE9999").is_empty());
    // A blank username is nobody: it does not inherit a blank-owner list.
    for blank in ["", "  "] {
        let unowned = StoredRecent {
            user: String::new(),
            pages: vec![page("a")],
        };
        assert!(unowned.of(blank).is_empty());
    }
}

fn titled(url: &str, title: &str, section: &str) -> ErpRecentPage {
    ErpRecentPage {
        url: url.into(),
        title: title.into(),
        section: section.into(),
    }
}

#[test]
fn payment_pages_are_purged_from_a_stored_list() {
    // Recorded before the exclusion, however the portal printed the labels, and in whatever
    // section they drifted into: none of them reads back, and the store needs its purge.
    let stored = StoredRecent {
        user: "23BCE1234".into(),
        pages: vec![
            titled("pay", "Online Payment", "Academic"),
            titled("hostel", "online-payment-hostel.", "Academic"),
            titled("drifted", "ONLINE  PAYMENT", "Administration"),
            titled("plural", "Online Payments", "Academic"),
            titled("payfees", "Pay Fees Online", "Academic"),
            titled("section", "Hostel", "Online Payment"),
            titled("https://erp/payment/hostel", "Hostel Fees", "Academic"),
            // Pay-action titles and gateway URLs under innocent titles: the
            // Kotlin/JS guards refuse these, so they must not read back here.
            titled("opaque1", "Pay Now", "Academic"),
            titled("opaque2", "Proceed to Pay Fees", "Academic"),
            titled("https://securepg.hdfcbank.com/x", "Receipt", "Academic"),
            titled("https://erp/checkout/session", "Receipt", "Academic"),
            titled("payroll", "Payroll", "Academic"),
            titled("fees", "Fees Details", "Academic"),
        ],
    };
    // Owner-independent: another student signing in (or nobody) still purges it.
    assert!(stored.needs_purge());
    let pages = stored.of("23bce1234");
    let urls: Vec<&str> = pages.iter().map(|page| page.url.as_str()).collect();
    assert_eq!(urls, ["payroll", "fees"]);
}

#[test]
fn a_payment_visit_is_refused_and_purges_the_store() {
    let stored = StoredRecent {
        user: "23BCE1234".into(),
        pages: vec![
            titled("pay", "Online Payment", "Academic"),
            titled("fees", "Fees Details", "Academic"),
        ],
    };
    let next = stored.visited(
        "23bce1234",
        titled("hostel", "Online Payment Hostel", "Academic"),
    );
    let urls: Vec<&str> = next.pages.iter().map(|page| page.url.as_str()).collect();
    assert_eq!(urls, ["fees"]);
    assert!(!next.needs_purge());
}

#[test]
fn a_visit_goes_first_once_and_six_stay() {
    let mut stored = StoredRecent::default();
    for url in ["a", "b", "c", "d", "e", "f", "g", "c"] {
        stored = stored.visited("23bce1234", page(url));
    }
    assert_eq!(stored.user, "23BCE1234");
    let urls: Vec<&str> = stored.pages.iter().map(|page| page.url.as_str()).collect();
    assert_eq!(urls, ["c", "g", "f", "e", "d", "b"]);
}

#[test]
fn blank_duplicate_and_overlong_stored_pages_are_cleaned() {
    let mut pages = vec![
        titled("  ", "Blank url", "Academic"),
        titled("a", "   ", "Academic"),
        titled("a", "A", "Academic"),
        titled("a", "A again", "Academic"),
    ];
    pages.extend((0..8).map(|n| titled(&format!("p{n}"), "Page", "Academic")));
    let stored = StoredRecent {
        user: "23BCE1234".into(),
        pages,
    };
    assert!(stored.needs_purge());
    let cleaned = stored.cleaned();
    assert_eq!(cleaned.user, "23BCE1234");
    assert_eq!(cleaned.pages.len(), KEEP);
    assert_eq!(cleaned.pages[0].title, "A");
    assert!(!cleaned.needs_purge());
}

#[test]
fn a_signed_out_read_purges_another_students_payment_page() {
    use std::fs;
    let dir = std::env::temp_dir().join(format!("mmate-core-recent-purge-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let stored = r#"{"user":"23BCE1234","pages":[{"url":"pay","title":"Online Payment","section":"Academic"},{"url":"fees","title":"Fees Details","section":"Academic"}]}"#;
    fs::write(dir.join(FILE), stored).unwrap();

    // Nobody signed in: nothing is offered, the payment page leaves the file, and the
    // owner's other page stays under their name.
    let core = Core::for_test(&dir);
    assert!(core.erp_recent("f".into()).is_empty());
    let after: StoredRecent =
        serde_json::from_str(&fs::read_to_string(dir.join(FILE)).unwrap()).unwrap();
    assert_eq!(after.user, "23BCE1234");
    assert_eq!(
        after
            .pages
            .iter()
            .map(|page| page.url.as_str())
            .collect::<Vec<_>>(),
        ["fees"]
    );

    // A signed-out payment visit records nothing and purges a re-stored payment page.
    fs::write(dir.join(FILE), stored).unwrap();
    assert!(
        core.erp_visited("f".into(), titled("pay", "Online Payment", "Academic"))
            .is_empty()
    );
    let after: StoredRecent =
        serde_json::from_str(&fs::read_to_string(dir.join(FILE)).unwrap()).unwrap();
    assert_eq!(after.pages.len(), 1);
    assert_eq!(after.pages[0].url, "fees");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_url_under_both_a_payment_and_an_innocent_title_is_dropped_entirely() {
    // The opaque url cannot be proven innocent by its second label: keeping
    // the innocent copy (dedupe-first) offered the payment page, and the
    // Kotlin filter never saw the payment copy to drop both.
    let stored = StoredRecent {
        user: "23BCE1234".into(),
        pages: vec![
            titled("opaque", "Fees Details", "Academic"),
            titled("opaque", "Online Payment", "Academic"),
            titled("fees", "Fees Details", "Academic"),
        ],
    };
    assert!(stored.needs_purge());
    let shown = stored.of("23bce1234");
    let urls: Vec<&str> = shown.iter().map(|page| page.url.as_str()).collect();
    assert_eq!(urls, ["fees"]);

    // A payment visit purges the same url stored under an innocent title,
    // and an innocent visit is refused on a url stored as payment.
    let stored = StoredRecent {
        user: "23BCE1234".into(),
        pages: vec![titled("opaque", "Fees Details", "Academic")],
    };
    let next = stored.visited("23bce1234", titled("opaque", "Online Payment", "Academic"));
    assert!(next.pages.is_empty());
    let stored = StoredRecent {
        user: "23BCE1234".into(),
        pages: vec![titled("opaque", "Online Payment", "Academic")],
    };
    let next = stored.visited("23bce1234", titled("opaque", "Fees Details", "Academic"));
    assert!(next.pages.is_empty());
}

#[test]
fn pay_word_and_gateway_url_variants_are_payment_pages() {
    // The Kotlin/JS title guards refuse a standalone "pay" word and the
    // shared URL test percent-decodes and knows the gateway segments/tokens;
    // a stored page in any of these spellings must not read back here either.
    for page in [
        titled("a", "Pay Hostel", "Academic"),
        titled("b", "Pay via UPI", "Academic"),
        titled("c", "PayHostel", "Academic"),
        titled("d", "Hostel Pay", "Academic"),
        titled("e", "Proceed to Checkout", "Academic"),
        titled("https://erp/%70ayment/hostel", "Hostel", "Academic"),
        titled("https://erp/%2570ayment/hostel", "Hostel", "Academic"),
        titled("https://erp/gateway/session", "Receipt", "Academic"),
        titled("https://erp/upi/collect", "Receipt", "Academic"),
        titled("https://secure.payu.in/x", "Receipt", "Academic"),
        titled("https://erp/sabpaisa/x", "Receipt", "Academic"),
        titled("https://erp/feepay", "Receipt", "Academic"),
        // The Kotlin/JS guards' other pay-action names, exact, prefixed and
        // as a section: concatenated lowercase/all-caps spellings carry no
        // camel-case boundary for the standalone-word check to split on.
        titled("f", "epay", "Academic"),
        titled("g", "MPAY", "Academic"),
        titled("h", "quickpay", "Academic"),
        titled("i", "instapayfees", "Academic"),
        titled("j", "checkoutpage", "Academic"),
        titled("k", "Hostel", "PayOnline"),
        titled("l", "Hostel", "checkoutpage"),
        // The flat concatenated spellings the Kotlin/JS lists refuse exact
        // and as prefixes: no camel-case boundary to split on and no
        // "online"/"fee" substring, so they read back here before.
        titled("m", "hostelpay", "Academic"),
        titled("n", "payhostel", "Academic"),
        titled("o", "billpay", "Academic"),
        titled("p", "paybill", "Academic"),
        titled("q", "paylink", "Academic"),
        titled("r", "GPAY", "Academic"),
        titled("s", "googlepay", "Academic"),
        titled("t", "Hostel", "billpay"),
        // "checkout" as a suffix, not only a prefix or a whole word.
        titled("u", "feecheckout", "Academic"),
        // A payment method/gateway named on its own, as the Kotlin guard
        // refuses it exact, as a prefix and as a standalone word; and the
        // same pay action printed full-width or accented, which the Kotlin
        // guard folds to ASCII before judging.
        titled("gw1", "UPI", "Academic"),
        titled("gw2", "Paytm", "Academic"),
        titled("gw3", "PhonePe", "Academic"),
        titled("gw4", "Razorpay", "Academic"),
        titled("gw5", "Hostel", "BillDesk"),
        titled("gw6", "CCAvenue", "Academic"),
        titled("gw7", "easebuzzfees", "Academic"),
        titled("gw8", "Cashfree", "Academic"),
        titled("gw9", "Juspay", "Academic"),
        titled("gw10", "Ｐａｙ Ｎｏｗ", "Academic"),
        titled("gw11", "Páy Now", "Academic"),
        // Compound URL segments ending in "pay" (the Kotlin/JS segment
        // test), in the path and in the query tail alike.
        titled("https://erp/amazonpay", "Receipt", "Academic"),
        titled("https://erp/autopay", "Receipt", "Academic"),
        titled("https://erp/login?next=/applepay", "Receipt", "Academic"),
        // The "...payable" exemption is only the exact amount-due heading:
        // the bare prefix, any other suffix, and a standalone "pay" word
        // in front of it all still block (mirrors the Kotlin guard).
        titled("v", "FeesPayNow", "Academic"),
        titled("w", "feespay", "Academic"),
        titled("x", "Pay Fees Payable", "Academic"),
    ] {
        assert!(is_payment_page(&page), "{page:?}");
    }
    // Information, not an action: these stay offered.
    for page in [
        titled("payroll", "Payroll", "Academic"),
        titled("payable", "Payable Amount", "Academic"),
        titled("paying-guest", "Paying Guest", "Academic"),
        titled("fees", "Fees Details", "Academic"),
        titled("https://erp/display/company", "Display", "Academic"),
        // Amount-due headings: read-only information, not a pay action.
        // The "feespay" prefix (and the pay+fee substring net) used to
        // purge "Fees Payable" from recents; the Kotlin guard allows it.
        titled("due1", "Fees Payable", "Academic"),
        titled("due4", "Hostel Payable", "Academic"),
        titled("due5", "Bill Payable", "Academic"),
    ] {
        assert!(!is_payment_page(&page), "{page:?}");
    }
}

#[test]
fn padded_fields_are_trimmed_before_dedupe() {
    let stored = StoredRecent {
        user: " 23BCE1234 ".into(),
        pages: vec![
            titled(" a ", " A ", " Academic "),
            titled("a", "A again", "Academic"),
        ],
    };
    assert!(stored.needs_purge());
    let pages = stored.of("23bce1234");
    assert_eq!(pages.len(), 1);
    assert_eq!(pages[0].url, "a");
    assert_eq!(pages[0].title, "A");
}

#[test]
fn payment_url_spelling_variants_do_not_leave_an_innocent_twin() {
    // Same page, spellings a server treats alike: the innocent copy must
    // not survive the payment copy's purge.
    for (payment, innocent) in [
        ("https://erp.example/opaque/", "https://erp.example/opaque"),
        (
            "https://erp.example/opaque#top",
            "https://erp.example/opaque",
        ),
        ("https://ERP.example/opaque", "https://erp.example/opaque"),
        ("https://erp.example/%6fpaque", "https://erp.example/opaque"),
    ] {
        let stored = StoredRecent {
            user: "23BCE1234".into(),
            pages: vec![
                titled(innocent, "Fees Details", "Academic"),
                titled(payment, "Online Payment", "Academic"),
            ],
        };
        assert!(stored.of("23bce1234").is_empty(), "{payment} vs {innocent}");
    }
}

#[test]
fn folded_and_gateway_label_variants_are_payment_pages() {
    for page in [
        // Macron/Cyrillic/math-font spellings of the pay action: the
        // letters used to be filtered away, leaving "py" or nothing.
        titled("a", "P\u{101}y Now", "Academic"),
        titled("b", "P\u{430}y Now", "Academic"),
        titled("c", "\u{1d40f}\u{1d41a}\u{1d432} Now", "Academic"),
        titled("d", "\u{24df}\u{24d0}\u{24e8} Now", "Academic"),
        // Gateway names the URL test already knew, as bare titles.
        titled("e", "PayU", "Academic"),
        titled("f", "Stripe", "Academic"),
        titled("g", "Hostel", "SabPaisa"),
        // Compound pay-brand words, as in the URL segment test.
        titled("h", "AutoPay", "Academic"),
        titled("i", "SamsungPay", "Academic"),
        // Percent-encoded separator inside the payment word.
        titled("https://erp/pa%09yment", "Receipt", "Academic"),
        titled("https://erp/p\u{101}yment", "Receipt", "Academic"),
        // A literal tab/newline is stripped by the browser's URL parser,
        // gluing the segment-exact name back together.
        titled("https://erp/gate\tway", "Receipt", "Academic"),
        titled("https://erp/u\npi/collect", "Receipt", "Academic"),
    ] {
        assert!(is_payment_page(&page), "{page:?}");
    }
    for page in [
        titled("payroll", "Payroll", "Academic"),
        titled("fees", "Fees Payable", "Academic"),
        titled("display", "Display", "Academic"),
    ] {
        assert!(!is_payment_page(&page), "{page:?}");
    }
}

#[test]
fn more_url_spelling_variants_do_not_leave_an_innocent_twin() {
    for (payment, innocent) in [
        (
            "https://erp.example:443/opaque",
            "https://erp.example/opaque",
        ),
        ("https://erp.example./opaque", "https://erp.example/opaque"),
        (
            "https://user@erp.example/opaque",
            "https://erp.example/opaque",
        ),
        (
            "https://erp.example/x/../opaque",
            "https://erp.example/opaque",
        ),
        ("https://erp.example/./opaque", "https://erp.example/opaque"),
        ("https://erp.example/opaque?", "https://erp.example/opaque"),
        ("//erp.example/opaque", "https://erp.example/opaque"),
        ("http://erp.example/opaque", "https://erp.example/opaque"),
        (
            "https://erp.example/%2e%2e/opaque",
            "https://erp.example/opaque",
        ),
        // Browsers strip tab/newline anywhere in the URL.
        (
            "https://erp.example/opaque",
            "https://erp.exam\tple/opa\nque",
        ),
    ] {
        let stored = StoredRecent {
            user: "23BCE1234".into(),
            pages: vec![
                titled(innocent, "Fees Details", "Academic"),
                titled(payment, "Online Payment", "Academic"),
            ],
        };
        assert!(stored.of("23bce1234").is_empty(), "{payment} vs {innocent}");
    }
}

#[test]
fn a_visit_is_recorded_without_query_fragment_or_userinfo() {
    // The menu data-url's query can carry session-encrypted material and
    // erp_recent.json is plaintext: only scheme/host/path is recorded, the
    // path (and a non-default port) preserved verbatim.
    for (visited, stored) in [
        (
            "https://user:secret@erp.example.edu:8443/student/attendance/view?enc=SESSION#top",
            "https://erp.example.edu:8443/student/attendance/view",
        ),
        (
            "https://erp.example.edu/student/Attendance/View?enc=SESSION",
            "https://erp.example.edu/student/Attendance/View",
        ),
        (
            "//user:secret@erp.example.edu/fees/details?enc=SESSION#due",
            "//erp.example.edu/fees/details",
        ),
        // Backslash spellings the browser reads as slashes, userinfo and all.
        (
            r"https:\\user:secret@erp.example.edu\attendance?enc=SESSION",
            r"https:\\erp.example.edu\attendance",
        ),
        // A special scheme with no slashes still has an authority.
        (
            "https:user:secret@erp.example.edu/attendance?enc=SESSION",
            "https:erp.example.edu/attendance",
        ),
        // A leading C0 control the URL parser strips must not hide the
        // scheme (and with it the userinfo) from the stripper.
        (
            "\u{1}https://user:secret@erp.example.edu/attendance?enc=SESSION",
            "https://erp.example.edu/attendance",
        ),
        // Relative/opaque urls keep their path; only query/fragment go, and
        // an `@` in a path segment is not userinfo.
        ("attendance/view?enc=SESSION#top", "attendance/view"),
        (
            "/student/@me/attendance?enc=SESSION",
            "/student/@me/attendance",
        ),
        (
            "https://erp.example.edu/student/@me?enc=SESSION",
            "https://erp.example.edu/student/@me",
        ),
    ] {
        let next =
            StoredRecent::default().visited("23bce1234", titled(visited, "Attendance", "Academic"));
        assert_eq!(next.pages.len(), 1, "{visited}");
        assert_eq!(next.pages[0].url, stored, "{visited}");
        assert!(!next.needs_purge(), "{visited}");
    }
    // A url that is nothing but query/fragment has no page to record.
    for visited in ["?enc=SESSION", "#top", "  ?enc=SESSION  "] {
        let next =
            StoredRecent::default().visited("23bce1234", titled(visited, "Attendance", "Academic"));
        assert!(next.pages.is_empty(), "{visited}");
    }
}

#[test]
fn stored_query_fragment_and_userinfo_are_sanitized_on_load() {
    // Entries stored before the stripping: offered sanitized, the store
    // flagged for its rewrite, and the cleaned form stable under it.
    let stored = || -> StoredRecent {
        serde_json::from_str(
            r#"{"user":"23BCE1234","pages":[
            {"url":"https://user:secret@erp.example.edu/attendance/view?enc=SESSION#top","title":"Attendance","section":"Academic"},
            {"url":"fees/details?enc=SESSION","title":"Fees Details","section":"Academic"}
        ]}"#,
        )
        .unwrap()
    };
    assert!(stored().needs_purge());
    let urls: Vec<String> = stored()
        .of("23bce1234")
        .iter()
        .map(|page| page.url.clone())
        .collect();
    assert_eq!(
        urls,
        ["https://erp.example.edu/attendance/view", "fees/details"]
    );
    let cleaned = stored().cleaned();
    assert_eq!(cleaned.user, "23BCE1234");
    assert!(!cleaned.needs_purge());
    assert!(
        cleaned
            .pages
            .iter()
            .all(|page| !page.url.contains(['?', '#', '@'])),
        "{cleaned:?}"
    );
}

#[test]
fn a_signed_out_read_rewrites_a_stored_query_sanitized() {
    use std::fs;
    let dir =
        std::env::temp_dir().join(format!("mmate-core-recent-sanitize-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join(FILE),
        r#"{"user":"23BCE1234","pages":[{"url":"https://user:secret@erp.example.edu/attendance?enc=SESSION#top","title":"Attendance","section":"Academic"}]}"#,
    )
    .unwrap();

    // Nobody signed in: nothing is offered, but the plaintext file no
    // longer holds the query/userinfo, and the owner's page stays theirs.
    let core = Core::for_test(&dir);
    assert!(core.erp_recent("f".into()).is_empty());
    let raw = fs::read_to_string(dir.join(FILE)).unwrap();
    assert!(!raw.contains("SESSION") && !raw.contains("secret"), "{raw}");
    let after: StoredRecent = serde_json::from_str(&raw).unwrap();
    assert_eq!(after.user, "23BCE1234");
    assert_eq!(after.pages.len(), 1);
    assert_eq!(after.pages[0].url, "https://erp.example.edu/attendance");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn differing_queries_are_one_recent_page() {
    // Dedupe keys on the stripped form: a stored list holding the same
    // path under two session queries (and a userinfo spelling) is one
    // entry, and revisiting it under a third query moves that entry
    // first instead of adding a twin.
    let stored = || StoredRecent {
        user: "23BCE1234".into(),
        pages: vec![
            titled(
                "https://erp.example.edu/attendance?enc=ONE",
                "Attendance",
                "Academic",
            ),
            titled("fees/details", "Fees Details", "Academic"),
            titled(
                "https://user:secret@erp.example.edu/attendance?enc=TWO#top",
                "Attendance again",
                "Academic",
            ),
        ],
    };
    assert!(stored().needs_purge());
    let shown = stored().of("23bce1234");
    let urls: Vec<&str> = shown.iter().map(|page| page.url.as_str()).collect();
    assert_eq!(urls, ["https://erp.example.edu/attendance", "fees/details"]);

    let next = stored().visited(
        "23bce1234",
        titled("fees/details?enc=THREE", "Fees Details", "Academic"),
    );
    let urls: Vec<&str> = next.pages.iter().map(|page| page.url.as_str()).collect();
    assert_eq!(urls, ["fees/details", "https://erp.example.edu/attendance"]);
    assert!(!next.needs_purge());
}

#[test]
fn a_payment_token_in_the_query_still_refuses_and_purges() {
    // Sanitizing must not launder a payment page into an innocent
    // shortcut: detection judges the original url, so the pay token in
    // the query refuses the visit, drops the stored entry, and a payment
    // visit purges its path under every query variant.
    let next = StoredRecent::default().visited(
        "23bce1234",
        titled(
            "https://erp.example.edu/login?next=/applepay",
            "Receipt",
            "Academic",
        ),
    );
    assert!(next.pages.is_empty());

    let stored = StoredRecent {
        user: "23BCE1234".into(),
        pages: vec![
            titled(
                "https://erp.example.edu/login?next=/applepay",
                "Receipt",
                "Academic",
            ),
            titled("fees/details", "Fees Details", "Academic"),
        ],
    };
    assert!(stored.needs_purge());
    let urls: Vec<String> = stored
        .of("23bce1234")
        .iter()
        .map(|page| page.url.clone())
        .collect();
    assert_eq!(urls, ["fees/details"]);

    let stored = StoredRecent {
        user: "23BCE1234".into(),
        pages: vec![titled(
            "https://erp.example.edu/opaque?enc=ONE",
            "Fees Details",
            "Academic",
        )],
    };
    let next = stored.visited(
        "23bce1234",
        titled(
            "https://erp.example.edu/opaque?enc=TWO",
            "Online Payment",
            "Academic",
        ),
    );
    assert!(next.pages.is_empty());
}

/// A session-encrypted-looking path segment: long, mixed case, digits.
const ENC_BLOB: &str = "Ab3dEf6hIjKlMnOpQrStUvWxYz012345";
const ENC_BLOB_2: &str = "Zy9xWv8uTs7rQp6oNm5lKj4iHg3fEd2c";

#[test]
fn a_visit_is_recorded_without_the_encrypted_path_segment() {
    // MasterSoft may carry the session-encrypted material as the first
    // path segment (`/<enc>/my-time-table`): only label + safe route is
    // stored, never the blob verbatim in the plaintext JSON.
    for (visited, stored) in [
        (
            format!("https://mitaoe.mastersofterp.in/{ENC_BLOB}/my-time-table?enc=SESSION#top"),
            "https://mitaoe.mastersofterp.in/my-time-table",
        ),
        (
            format!("{ENC_BLOB}/student/attendance"),
            "student/attendance",
        ),
        (
            format!("/{ENC_BLOB}/student-complete-detail/"),
            "/student-complete-detail/",
        ),
        // A matrix parameter is session material too; the route stays.
        (
            "https://erp.example.edu/attendance;jsessionid=ABC123DEF456".to_owned(),
            "https://erp.example.edu/attendance",
        ),
        // Long route slugs are not token-shaped and stay verbatim.
        (
            "https://erp.example.edu/student-complete-detail".to_owned(),
            "https://erp.example.edu/student-complete-detail",
        ),
        (
            "https://erp.example.edu/student_complete_detail_2026".to_owned(),
            "https://erp.example.edu/student_complete_detail_2026",
        ),
        (
            "https://erp.example.edu/studentCompleteDetail".to_owned(),
            "https://erp.example.edu/studentCompleteDetail",
        ),
    ] {
        let next =
            StoredRecent::default().visited("23bce1234", titled(&visited, "Page", "Academic"));
        assert_eq!(next.pages.len(), 1, "{visited}");
        assert_eq!(next.pages[0].url, stored, "{visited}");
        assert!(!next.pages[0].url.contains(ENC_BLOB), "{visited}");
        assert!(!next.needs_purge(), "{visited}");
    }
    // Nothing but enc material has no safe route to record.
    for visited in [
        format!("https://mitaoe.mastersofterp.in/{ENC_BLOB}"),
        format!("https://mitaoe.mastersofterp.in/{ENC_BLOB}/"),
        ENC_BLOB.to_owned(),
    ] {
        let next =
            StoredRecent::default().visited("23bce1234", titled(&visited, "Page", "Academic"));
        assert!(next.pages.is_empty(), "{visited}");
    }
    // The same route under a fresh session segment is the same recent
    // page, not a twin: identity keys on the safe route.
    let stored = StoredRecent::default().visited(
        "23bce1234",
        titled(
            &format!("https://mitaoe.mastersofterp.in/{ENC_BLOB}/my-time-table"),
            "Time Table",
            "Academic",
        ),
    );
    let next = stored.visited(
        "23bce1234",
        titled(
            &format!("https://mitaoe.mastersofterp.in/{ENC_BLOB_2}/my-time-table"),
            "Time Table",
            "Academic",
        ),
    );
    assert_eq!(next.pages.len(), 1);
    assert_eq!(
        next.pages[0].url,
        "https://mitaoe.mastersofterp.in/my-time-table"
    );
}

#[test]
fn stored_encrypted_path_entries_are_dropped_on_load() {
    // Migration: an entry stored before the stripping, blob and all, is
    // dropped outright on load — not offered, not rewritten redacted —
    // while a safe entry beside it stays.
    let stored = || -> StoredRecent {
        serde_json::from_str(&format!(
            r#"{{"user":"23BCE1234","pages":[
            {{"url":"https://mitaoe.mastersofterp.in/{ENC_BLOB}/my-time-table","title":"Time Table","section":"Academic"}},
            {{"url":"https://erp.example.edu/attendance;jsessionid=ABC123DEF456","title":"Attendance","section":"Academic"}},
            {{"url":"fees/details","title":"Fees Details","section":"Academic"}}
        ]}}"#
        ))
        .unwrap()
    };
    assert!(stored().needs_purge());
    let urls: Vec<String> = stored()
        .of("23bce1234")
        .iter()
        .map(|page| page.url.clone())
        .collect();
    assert_eq!(urls, ["fees/details"]);
    let cleaned = stored().cleaned();
    assert!(!cleaned.needs_purge());
    let raw = serde_json::to_string(&cleaned).unwrap();
    assert!(
        !raw.contains(ENC_BLOB) && !raw.contains("jsessionid"),
        "{raw}"
    );
}

#[test]
fn a_signed_out_read_drops_a_stored_encrypted_path_entry() {
    use std::fs;
    let dir = std::env::temp_dir().join(format!("mmate-core-recent-enc-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join(FILE),
        format!(
            r#"{{"user":"23BCE1234","pages":[{{"url":"https://mitaoe.mastersofterp.in/{ENC_BLOB}/my-time-table","title":"Time Table","section":"Academic"}},{{"url":"fees/details","title":"Fees Details","section":"Academic"}}]}}"#
        ),
    )
    .unwrap();

    // Nobody signed in: nothing is offered, but the plaintext file no
    // longer holds the blob, and the owner's safe page stays theirs.
    let core = Core::for_test(&dir);
    assert!(core.erp_recent("f".into()).is_empty());
    let raw = fs::read_to_string(dir.join(FILE)).unwrap();
    assert!(!raw.contains(ENC_BLOB), "{raw}");
    let after: StoredRecent = serde_json::from_str(&raw).unwrap();
    assert_eq!(after.user, "23BCE1234");
    assert_eq!(after.pages.len(), 1);
    assert_eq!(after.pages[0].url, "fees/details");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_payment_page_behind_an_encrypted_segment_still_refuses_and_purges() {
    // Stripping the enc segment must not launder a payment route, and a
    // payment visit under a fresh session segment purges the stored
    // safe-route twin under every title.
    let next = StoredRecent::default().visited(
        "23bce1234",
        titled(
            &format!("https://mitaoe.mastersofterp.in/{ENC_BLOB}/online-payment"),
            "Receipt",
            "Academic",
        ),
    );
    assert!(next.pages.is_empty());

    let next = StoredRecent::default().visited(
        "23bce1234",
        titled(
            &format!("https://mitaoe.mastersofterp.in/{ENC_BLOB}/attendance"),
            "Online Payment",
            "Academic",
        ),
    );
    assert!(next.pages.is_empty());

    let stored = StoredRecent {
        user: "23BCE1234".into(),
        pages: vec![titled(
            "https://mitaoe.mastersofterp.in/my-time-table",
            "Time Table",
            "Academic",
        )],
    };
    let next = stored.visited(
        "23bce1234",
        titled(
            &format!("https://mitaoe.mastersofterp.in/{ENC_BLOB_2}/my-time-table"),
            "Online Payment",
            "Academic",
        ),
    );
    assert!(next.pages.is_empty());
}
