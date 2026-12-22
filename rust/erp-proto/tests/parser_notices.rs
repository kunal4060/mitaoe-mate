//! Notice/News parser contract (docs/ERP-DATA-LAYER.md): typed rows from
//! the dashboard widget, `Option` = "ERP didn't show it" (never an empty
//! string), and the attachment rule — the "View Attachment" label always
//! survives, but a session-discovered href is never cached: only a plain
//! public https URL is retained, everything else drops to `url: None`
//! for the host to re-discover through the live session. Payment links
//! never persist either (payment is permanently out).

use erp_proto::parsers::notices::parse_notices;
use erp_proto::types::{Notice, NoticeAttachment};

const NOW: u64 = 1_767_225_600;

fn page(rows: &str) -> String {
    format!("<!-- MOCK FIXTURE --><ul>{rows}</ul>")
}

fn one(row_attrs: &str) -> Notice {
    let html = page(&format!("<li data-mock-row=\"notice\" {row_attrs}></li>"));
    let data = parse_notices(&html, NOW).expect("notice row parses");
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.notices.len(), 1);
    data.notices.into_iter().next().expect("one notice")
}

/// Attachment of a notice whose only extras are the given label/URL.
fn attachment(label: Option<&str>, url: Option<&str>) -> Option<NoticeAttachment> {
    let mut attrs = String::from("data-title=\"T\"");
    if let Some(label) = label {
        attrs.push_str(&format!(" data-attachment-label=\"{label}\""));
    }
    if let Some(url) = url {
        attrs.push_str(&format!(" data-attachment-url=\"{url}\""));
    }
    one(&attrs).attachment
}

fn retained(url: &str) -> Option<String> {
    attachment(Some("View Attachment"), Some(url))
        .expect("label survives every URL outcome")
        .url
}

#[test]
fn full_row_carries_every_field_in_order() {
    let html = page(
        "<li data-mock-row=\"announcement\" data-title=\"Other widget\"></li>\
         <li data-mock-row=\"notice\" data-id=\"n1\" data-title=\"Exam form\" \
          data-date=\"2026-12-10\" data-category=\"Exam\" data-body=\"Fill it.\" \
          data-source=\"Exam Cell\" data-expires=\"2026-12-20\" \
          data-attachment-label=\"View Attachment\" \
          data-attachment-url=\"https://cdn.example.edu/notices/exam.pdf\"></li>\
         <li data-mock-row=\"notice\" data-title=\"Second\"></li>",
    );
    let data = parse_notices(&html, NOW).expect("parses");
    assert_eq!(data.fetched_at_unix, NOW);
    // Announcement rows belong to the dashboard widget, not this page.
    assert_eq!(data.notices.len(), 2);
    let first = &data.notices[0];
    assert_eq!(first.id.as_deref(), Some("n1"));
    assert_eq!(first.title, "Exam form");
    assert_eq!(first.date.as_deref(), Some("2026-12-10"));
    assert_eq!(first.category.as_deref(), Some("Exam"));
    assert_eq!(first.body.as_deref(), Some("Fill it."));
    assert_eq!(first.source.as_deref(), Some("Exam Cell"));
    assert_eq!(first.expires_on.as_deref(), Some("2026-12-20"));
    assert_eq!(
        first.attachment,
        Some(NoticeAttachment {
            label: Some("View Attachment".to_string()),
            url: Some("https://cdn.example.edu/notices/exam.pdf".to_string()),
        })
    );
    assert_eq!(data.notices[1].title, "Second");
}

#[test]
fn absent_and_blank_optionals_are_none_never_empty() {
    let bare = one("data-title=\"Only title\"");
    assert_eq!(bare.id, None);
    assert_eq!(bare.date, None);
    assert_eq!(bare.category, None);
    assert_eq!(bare.body, None);
    assert_eq!(bare.source, None);
    assert_eq!(bare.expires_on, None);
    assert_eq!(bare.attachment, None);

    let blank = one(
        "data-title=\"T\" data-id=\"  \" data-date=\"\" data-category=\" \" \
         data-body=\"\" data-source=\"  \" data-expires=\"\" \
         data-attachment-label=\" \" data-attachment-url=\"\"",
    );
    assert_eq!(blank.id, None);
    assert_eq!(blank.date, None);
    assert_eq!(blank.category, None);
    assert_eq!(blank.body, None);
    assert_eq!(blank.source, None);
    assert_eq!(blank.expires_on, None);
    assert_eq!(blank.attachment, None);
}

#[test]
fn label_and_url_survive_independently() {
    // Label only: host re-discovers the target through the live session.
    assert_eq!(
        attachment(Some("View Attachment"), None),
        Some(NoticeAttachment {
            label: Some("View Attachment".to_string()),
            url: None,
        })
    );
    // Public URL only, no label printed.
    assert_eq!(
        attachment(None, Some("https://example.edu/a.pdf")),
        Some(NoticeAttachment {
            label: None,
            url: Some("https://example.edu/a.pdf".to_string()),
        })
    );
    // Blank label is absent, not an empty label beside a kept URL.
    assert_eq!(
        attachment(Some("  "), Some("https://example.edu/a.pdf")),
        Some(NoticeAttachment {
            label: None,
            url: Some("https://example.edu/a.pdf".to_string()),
        })
    );
    // Neither: no attachment at all.
    assert_eq!(attachment(None, None), None);
}

#[test]
fn session_attachment_hrefs_are_never_cached_but_label_survives() {
    for session_href in [
        // Relative session-encrypted path, as discovered per login.
        "/x9f2/enc-notice-attachment",
        "enc-notice-attachment",
        // The same href made absolute is still session-scoped.
        "https://mitaoe.mastersofterp.in/x9f2/enc-notice-attachment",
        // Any other institution's MasterSoft instance alike.
        "https://other.mastersofterp.in/x9f2/enc",
        "https://mastersofterp.in/x9f2/enc",
        "https://MITAOE.MasterSoftERP.in./x9f2/enc",
    ] {
        assert_eq!(
            attachment(Some("View Attachment"), Some(session_href)),
            Some(NoticeAttachment {
                label: Some("View Attachment".to_string()),
                url: None,
            }),
            "{session_href} must not persist"
        );
        // With no label either, nothing attachment-shaped remains.
        assert_eq!(attachment(None, Some(session_href)), None);
    }
}

#[test]
fn plain_public_https_urls_are_retained_verbatim() {
    for public in [
        "https://example.edu/notices/exam.pdf",
        "https://cdn.example.edu/notices/exam.pdf?file=notice-1&id=42",
        "Https://EXAMPLE.EDU:443/notices/exam.pdf",
        "https://example.edu./notices/exam.pdf",
        // The mock fixtures' reserved host stays retainable by design.
        "https://example.invalid/mock-notice-attachment",
        // Read-only fee information is not a payment link.
        "https://example.edu/notices/fees-details.pdf",
        // Innocent credential-substring words are not markers.
        "https://example.edu/author/hash-table.pdf?monkey=1&keyboard=2",
        "https://example.edu/redir?next=/notices/exam.pdf",
    ] {
        assert_eq!(retained(public).as_deref(), Some(public), "{public}");
    }
}

#[test]
fn non_public_or_unsafe_attachment_urls_drop() {
    let overlong = format!("https://example.edu/{}", "a".repeat(2_048));
    let mut hostile: Vec<&str> = vec![
        // Not plain https.
        "http://example.edu/exam.pdf",
        "//example.edu/exam.pdf",
        "javascript:alert(1)",
        "data:application/pdf;base64,AAAA",
        "file:///etc/passwd",
        // Embedded credentials / non-default port / fragment / junk chars.
        "https://user:pass@example.edu/exam.pdf",
        "https://example.edu:8443/exam.pdf",
        "https://example.edu/exam.pdf#page=2",
        "https://example.edu/exam file.pdf",
        "https://example.edu\\@127.0.0.1/exam.pdf",
        // IP literals in every spelling, public ones included.
        "https://127.0.0.1/exam.pdf",
        "https://8.8.8.8/exam.pdf",
        "https://127.1/exam.pdf",
        "https://2130706433/exam.pdf",
        "https://0x7f000001/exam.pdf",
        "https://0177.0.0.1/exam.pdf",
        "https://[::1]/exam.pdf",
        "https://169.254.169.254/latest/meta-data",
        // Localhost / private / special-use names.
        "https://localhost/exam.pdf",
        "https://LOCALHOST./exam.pdf",
        "https://localhost.example.edu/exam.pdf",
        "https://printer.local/exam.pdf",
        "https://erp.internal/exam.pdf",
        "https://nas.home.arpa/exam.pdf",
        "https://host.example.arpa/exam.pdf",
        "https://127.0.0.1.nip.io/exam.pdf",
        "https://127-0-0-1.sslip.io/exam.pdf",
        // Loopback wildcard-DNS names and the cloud metadata name:
        // public-looking hosts that resolve to this device / link-local.
        "https://vcap.me/exam.pdf",
        "https://app.vcap.me/exam.pdf",
        "https://lacolhost.com/exam.pdf",
        "https://metadata.google.com/computeMetadata/v1/",
        "https://metadata.google.internal/computeMetadata/v1/",
        // Reserved TLDs that resolve nowhere public.
        "https://notices.example.test/exam.pdf",
        "https://notices.example.example/exam.pdf",
    ];
    hostile.push(&overlong);
    for url in hostile {
        assert_eq!(retained(url), None, "{url} must not persist");
    }
}

#[test]
fn credential_bearing_urls_drop_in_every_position() {
    for url in [
        "https://example.edu/exam.pdf?session=abc123",
        "https://example.edu/exam.pdf?sid=abc123",
        "https://example.edu/exam.pdf?a=1&auth=abc123",
        "https://example.edu/exam.pdf;jsessionid=abc123",
        "https://example.edu/exam.pdf?access_token=abc123",
        "https://example.edu/exam.pdf?X-Amz-Signature=abc123",
        "https://example.edu/jwt/abc123/exam.pdf",
        "https://example.edu/auth/abc123",
        "https://example.edu/redir?next=/jwt/abc123",
        "https://example.edu/exam.pdf?%73ession=abc123",
        // Nested absolute / protocol-relative redirect targets.
        "https://example.edu/redir?next=https://127.0.0.1/admin",
        "https://example.edu/redir?next=//127.0.0.1/admin",
        "https://example.edu/redir?next=%2f%2f127.0.0.1/admin",
    ] {
        assert_eq!(retained(url), None, "{url} must not persist");
    }
}

#[test]
fn payment_links_never_persist() {
    for url in [
        "https://pay.razorpay.com/plink",
        "https://example.edu/fees/payonline",
        "https://example.edu/checkout",
        "https://example.edu/upi/collect",
        "https://securepg.hdfcbank.com/x",
        "https://example.edu/redir?next=/paynow",
    ] {
        assert_eq!(retained(url), None, "{url} must not persist");
    }
}

#[test]
fn missing_or_blank_title_is_layout_drift() {
    for row in [
        "<li data-mock-row=\"notice\" data-date=\"2026-12-10\"></li>",
        "<li data-mock-row=\"notice\" data-title=\"  \"></li>",
    ] {
        assert!(parse_notices(&page(row), NOW).is_err(), "{row}");
    }
}

#[test]
fn unrecognised_layout_errors_and_empty_widget_is_empty() {
    // No mock marker: a real/unrecognised layout must fail loudly,
    // never parse as "no notices" and overwrite a good cache.
    assert!(parse_notices("<html><body>Notice/News</body></html>", NOW).is_err());
    let data = parse_notices(&page(""), NOW).expect("empty widget parses");
    assert!(data.notices.is_empty());
    assert_eq!(data.fetched_at_unix, NOW);
}
