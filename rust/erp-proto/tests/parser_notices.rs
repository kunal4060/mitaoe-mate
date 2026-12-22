//! Notice/News parser contract: real structure captured 22 Dec 2026
//! (docs/REAL-STRUCTURE-ANALYSIS-22DEC.md) — NOT a table, 2 article
//! blocks (printed date, title link, "View Attachment" link), no
//! separate notices menu; modal iframe grid shape uncaptured and
//! not guessed. Attachment URL is NEVER stored: label survives,
//! `url: None` always, whatever href was printed. Mock fixtures
//! are the fallback for marked bodies. `Option` = "ERP didn't
//! show it", never an empty string.

use erp_proto::error::ErpError;
use erp_proto::parsers::notices::parse_notices;
use erp_proto::types::{Notice, NoticeAttachment};

/// Drift must be the typed layout error naming this page: a bare
/// `is_err()` would also pass a wrong-page/helper error.
fn assert_layout<T: std::fmt::Debug>(result: Result<T, ErpError>) {
    match result {
        Err(ErpError::UnrecognisedLayout { page, detail }) => {
            assert_eq!(page, "notices", "layout error must name the page");
            assert!(!detail.is_empty(), "layout error must say what drifted");
        }
        other => panic!("expected UnrecognisedLayout for notices, got {other:?}"),
    }
}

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

fn stored_url(url: &str) -> Option<String> {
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
    // URL never stored, even a plain public https one.
    assert_eq!(
        first.attachment,
        Some(NoticeAttachment {
            label: Some("View Attachment".to_string()),
            url: None,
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
fn attachment_label_survives_url_never_stored() {
    // Label only: host re-discovers the target through the live session.
    assert_eq!(
        attachment(Some("View Attachment"), None),
        Some(NoticeAttachment {
            label: Some("View Attachment".to_string()),
            url: None,
        })
    );
    // URL only, no label printed: nothing stored at all — the URL
    // is never persisted on its own.
    assert_eq!(attachment(None, Some("https://example.edu/a.pdf")), None);
    // Blank label is absent; the URL beside it still drops.
    assert_eq!(
        attachment(Some("  "), Some("https://example.edu/a.pdf")),
        None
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
fn attachment_url_never_stored_whatever_its_shape() {
    // Public https, session hrefs, credential/payment/private
    // shapes alike: the URL is never stored; only the label is.
    for url in [
        "https://example.edu/notices/exam.pdf",
        "https://cdn.example.edu/notices/exam.pdf?file=notice-1&id=42",
        "https://example.invalid/mock-notice-attachment",
        "https://example.edu/exam.pdf?session=abc123",
        "https://pay.razorpay.com/plink",
        "https://127.0.0.1/exam.pdf",
        "javascript:alert(1)",
        "/x9f2/enc-notice-attachment",
    ] {
        assert_eq!(stored_url(url), None, "{url} must never persist");
        assert_eq!(
            attachment(None, Some(url)),
            None,
            "{url} alone stores nothing"
        );
    }
}

#[test]
fn missing_or_blank_title_is_layout_drift() {
    for row in [
        "<li data-mock-row=\"notice\" data-date=\"2026-12-10\"></li>",
        "<li data-mock-row=\"notice\" data-title=\"  \"></li>",
    ] {
        assert_layout(parse_notices(&page(row), NOW));
    }
}

#[test]
fn unrecognised_layout_errors_and_empty_widget_is_empty() {
    // A label with no row container is unrecognised layout: it must
    // fail loudly, never parse as "no notices" and overwrite a cache.
    assert_layout(parse_notices("<html><body>Notice/News</body></html>", NOW));
    let data = parse_notices(&page(""), NOW).expect("empty widget parses");
    assert!(data.notices.is_empty());
    assert_eq!(data.fetched_at_unix, NOW);
}

// ---------------------------------------------------------------------------
// Real HTML shape (22 Dec 2026 capture): Notice/News article blocks —
// printed date, title link, "View Attachment" link; no table, no
// separate menu. Session hrefs in fixtures are invented shapes.
// ---------------------------------------------------------------------------

#[test]
fn real_article_blocks_date_title_link_view_attachment() {
    // Menu link and Announcement widget first: the exact Notice/News
    // heading anchor must land on its own widget scope. Two article
    // blocks, as captured; attachment URL never stored.
    let html = r#"<html><body>
      <ul class="menu"><li><a href="/enc-menu">Notice/News</a></li></ul>
      <div class="widget"><h3>Announcement</h3><p>0</p></div>
      <div class="widget"><h3>Holiday Details</h3><p>No records to display</p></div>
      <div class="widget"><div class="widget-title">Notice/News</div>
        <article>
          <span>10/12/2026</span>
          <a href="/x9f2/enc-notice-title">Exam form filling &amp; fee submission</a>
          <a href="/x9f2/enc-notice-attachment">View Attachment</a>
        </article>
        <article>
          <span>08 Dec 2026</span>
          <a href="/x9f2/enc-notice-title-2">Library timing revised for winter</a>
        </article>
      </div>
    </body></html>"#;
    let data = parse_notices(html, NOW).expect("real article blocks parse");
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.notices.len(), 2);
    let first = &data.notices[0];
    assert_eq!(first.title, "Exam form filling & fee submission");
    assert_eq!(first.date.as_deref(), Some("10/12/2026"));
    assert_eq!(
        first.attachment,
        Some(NoticeAttachment {
            label: Some("View Attachment".to_string()),
            url: None,
        })
    );
    let second = &data.notices[1];
    assert_eq!(second.title, "Library timing revised for winter");
    assert_eq!(second.date.as_deref(), Some("08 Dec 2026"));
    assert_eq!(second.attachment, None);
}

#[test]
fn real_blocks_without_article_tags_title_links_start_blocks() {
    // Same captured block shape in plain divs: date before the
    // title link, View Attachment after it, next title starts the
    // next block — attachment/date never bleed across blocks.
    let html = r#"<div><h3>Notice/News</h3>
      <div class="notice"><small>09 Dec 2026</small>
        <a href="/enc-1">Scholarship forms open</a>
        <a href="https://cdn.example.edu/notices/scholarship.pdf">View Attachment</a></div>
      <div class="notice"><small>11 Dec 2026</small>
        <a href="/enc-2">Workshop on Rust</a></div>
    </div>"#;
    let data = parse_notices(html, NOW).expect("title-link blocks parse");
    assert_eq!(data.notices.len(), 2);
    assert_eq!(data.notices[0].title, "Scholarship forms open");
    assert_eq!(data.notices[0].date.as_deref(), Some("09 Dec 2026"));
    // Even a plain public https attachment URL is never stored.
    assert_eq!(
        data.notices[0].attachment,
        Some(NoticeAttachment {
            label: Some("View Attachment".to_string()),
            url: None,
        })
    );
    assert_eq!(data.notices[1].title, "Workshop on Rust");
    assert_eq!(data.notices[1].date.as_deref(), Some("11 Dec 2026"));
    assert_eq!(data.notices[1].attachment, None);
}

#[test]
fn real_scoped_no_records_is_empty_other_widgets_is_not() {
    // Notifications' captured empty state, heading-scoped.
    let html = "<div><h3>Notifications</h3><p>No records to display</p></div>\
                <div><h3>Notice/News</h3><p>No records to display</p></div>";
    let data = parse_notices(html, NOW).expect("scoped empty parses");
    assert!(data.notices.is_empty());
    assert_eq!(data.fetched_at_unix, NOW);

    // Another widget's empty text after the next heading is not
    // Notice/News' empty state: drift, never silent empty.
    let html = "<div><h3>Notice/News</h3></div>\
                <div><h3>Holiday Details</h3><p>No records to display</p></div>";
    assert_layout(parse_notices(html, NOW));
}

#[test]
fn real_attachment_without_href_keeps_label_and_body_lines_survive() {
    let html = r#"<div><h3>Notice/News</h3>
      <article><span>12 Dec 2026</span>
        <a href="/enc-1">Guest lecture on compilers</a>
        <div>Venue: Seminar Hall, bring your ID card.</div>
        <a onclick="openAttachment()">View Attachment</a></article>
    </div>"#;
    let data = parse_notices(html, NOW).expect("parses");
    assert_eq!(data.notices.len(), 1);
    assert_eq!(data.notices[0].title, "Guest lecture on compilers");
    assert_eq!(data.notices[0].date.as_deref(), Some("12 Dec 2026"));
    assert_eq!(
        data.notices[0].body.as_deref(),
        Some("Venue: Seminar Hall, bring your ID card.")
    );
    assert_eq!(
        data.notices[0].attachment,
        Some(NoticeAttachment {
            label: Some("View Attachment".to_string()),
            url: None,
        })
    );
}

#[test]
fn real_unrecognised_layout_errors_never_silent_empty() {
    // No widget heading, a heading with no blocks/empty state, and
    // a synonym heading are all drift — none may overwrite a good
    // cache as empty. (A notices table is not the captured shape.)
    assert_layout(parse_notices("<html><body>Welcome</body></html>", NOW));
    assert_layout(parse_notices("<html><body>Notice/News</body></html>", NOW));
    assert_layout(parse_notices(
        "<div><h3>Notice/News</h3><p>Something changed</p></div>",
        NOW,
    ));
    assert_layout(parse_notices(
        "<div><h3>Notices</h3><article><a href=\"/enc\">Mock title</a></article></div>",
        NOW,
    ));
}
