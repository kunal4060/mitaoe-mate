//! Profile-photo fetch against a scripted transport. Invented page,
//! invented session-shaped src, invented image bytes; no network and
//! no real student's photo is ever contacted or recorded. The seam is
//! fail-soft: anything but one unambiguous on-origin raster image is
//! `Ok(None)` and the app keeps its initials placeholder.

use std::sync::Arc;

use erp_client::mock::ScriptedTransport;
use erp_client::{ClientError, CookieJar, ErpClient, ErpClientConfig};
use erp_proto::error::ErpError;
use erp_proto::login_flow::LoginFlow;

const NOW: u64 = 1_800_000_000;
const PAGE_URL: &str = "https://mitaoe.mastersofterp.in/enc-mock/student-information";

fn profile_page(img: &str) -> String {
    format!(
        "<html><body><div class=\"card\"><div class=\"card-header\">Student Information</div>\
         {img}<table>\
         <tr><td>Student Name</td><td>Mock Student</td><td>PRN No</td><td>MOCK0000001</td></tr>\
         <tr><td>Branch</td><td>Mock Branch</td><td>Semester</td><td>Sem 5</td></tr>\
         </table></div></body></html>"
    )
}

/// A client with a restored (non-empty) jar: state `Unknown`, the
/// first fetch decides — the shape a post-login photo fetch runs in.
fn signed_in_client(transport: Arc<ScriptedTransport>) -> ErpClient<Arc<ScriptedTransport>> {
    let config = ErpClientConfig::default();
    let mut jar = CookieJar::new(config.origin.host());
    jar.store_from_response(
        config.origin.host(),
        "/",
        &["mock-session=mock-value; Path=/; HttpOnly".to_string()],
        NOW,
    );
    assert!(!jar.is_empty());
    ErpClient::restore(transport, config, LoginFlow::new(), jar)
}

#[tokio::test]
async fn photo_fetches_bytes_through_origin_pin() {
    let transport = Arc::new(ScriptedTransport::new());
    let jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3, 4];
    transport.push_response(
        200,
        vec![("Content-Type".to_string(), "image/jpeg".to_string())],
        Vec::new(),
        jpeg.clone(),
    );
    let mut client = signed_in_client(Arc::clone(&transport));
    let html = profile_page(
        "<img id=\"imgStudentPhoto\" alt=\"Student Photo\" src=\"/enc-mock/photo?id=MOCK-TOKEN\">",
    );
    let photo = client
        .fetch_profile_photo(&html, PAGE_URL, NOW)
        .await
        .expect("fetch ok")
        .expect("photo present");
    assert_eq!(photo.bytes, jpeg);
    assert_eq!(photo.content_type.as_deref(), Some("image/jpeg"));
    // Debug carries the count, never the bytes or the src.
    let shown = format!("{photo:?}");
    assert!(!shown.contains("MOCK-TOKEN"), "{shown}");
    let requests = transport.requests();
    assert_eq!(requests.len(), 1);
    assert!(
        requests[0]
            .url
            .starts_with("https://mitaoe.mastersofterp.in/")
    );
}

#[tokio::test]
async fn photo_off_origin_or_absent_never_fetches() {
    for img in [
        // Absolute src on another host: refused before any request.
        "<img alt=\"Student Photo\" src=\"https://example.invalid/p.jpg\">",
        // No photo element at all.
        "",
        // Ambiguous: two candidates.
        "<img alt=\"Student Photo\" src=\"/a.jpg\"><img alt=\"Profile Photo\" src=\"/b.jpg\">",
        // Data URI: inline handling unconfirmed, never fetched.
        "<img alt=\"Student Photo\" src=\"data:image/png;base64,AAAA\">",
    ] {
        let transport = Arc::new(ScriptedTransport::new());
        let mut client = signed_in_client(Arc::clone(&transport));
        let photo = client
            .fetch_profile_photo(&profile_page(img), PAGE_URL, NOW)
            .await
            .expect("fail-soft ok");
        assert!(photo.is_none(), "img: {img}");
        assert!(transport.requests().is_empty(), "no request for: {img}");
    }
}

#[tokio::test]
async fn photo_non_image_answers_stay_placeholder() {
    for (content_type, body) in [
        // HTML error page wearing a 200.
        ("text/html", b"<html>login</html>".to_vec()),
        // SVG is script-bearing, never an avatar.
        ("image/svg+xml", b"<svg onload=\"x()\"></svg>".to_vec()),
        // Image type claimed, bytes are not an image.
        ("image/png", b"not a png".to_vec()),
    ] {
        let transport = Arc::new(ScriptedTransport::new());
        transport.push_response(
            200,
            vec![("Content-Type".to_string(), content_type.to_string())],
            Vec::new(),
            body,
        );
        let mut client = signed_in_client(Arc::clone(&transport));
        let html = profile_page("<img alt=\"Student Photo\" src=\"/enc-mock/photo\">");
        let photo = client
            .fetch_profile_photo(&html, PAGE_URL, NOW)
            .await
            .expect("fail-soft ok");
        assert!(photo.is_none(), "content type: {content_type}");
    }
}

#[tokio::test]
async fn photo_oversized_or_svg_bytes_mislabeled_stay_placeholder() {
    // Over the 16 MiB download cap, even with a JPEG magic prefix
    // and an image content type: refused, never buffered as avatar.
    let transport = Arc::new(ScriptedTransport::new());
    let mut oversized = vec![0xFFu8; 16 * 1024 * 1024 + 1];
    oversized[1] = 0xD8;
    oversized[2] = 0xFF;
    transport.push_response(
        200,
        vec![("Content-Type".to_string(), "image/jpeg".to_string())],
        Vec::new(),
        oversized,
    );
    let mut client = signed_in_client(Arc::clone(&transport));
    let html = profile_page("<img alt=\"Student Photo\" src=\"/enc-mock/photo\">");
    let photo = client
        .fetch_profile_photo(&html, PAGE_URL, NOW)
        .await
        .expect("fail-soft ok");
    assert!(photo.is_none(), "over-cap photo must stay placeholder");

    // SVG bytes wearing an image/png content type: the magic sniff,
    // not the header, decides — script-bearing SVG is never avatar.
    let transport = Arc::new(ScriptedTransport::new());
    transport.push_response(
        200,
        vec![("Content-Type".to_string(), "image/png".to_string())],
        Vec::new(),
        b"<svg onload=\"x()\"></svg>".to_vec(),
    );
    let mut client = signed_in_client(Arc::clone(&transport));
    let photo = client
        .fetch_profile_photo(&html, PAGE_URL, NOW)
        .await
        .expect("fail-soft ok");
    assert!(photo.is_none(), "mislabeled SVG must stay placeholder");
}

#[tokio::test]
async fn photo_protocol_relative_downgrade_and_off_origin_redirect_never_fetch() {
    for img in [
        // Protocol-relative src on another host.
        "<img alt=\"Student Photo\" src=\"//example.invalid/p.jpg\">",
        // Scheme downgrade on the ERP host itself: the origin pin is
        // scheme+host, and the session cookie must not ride http.
        "<img alt=\"Student Photo\" src=\"http://mitaoe.mastersofterp.in/enc-mock/photo\">",
    ] {
        let transport = Arc::new(ScriptedTransport::new());
        let mut client = signed_in_client(Arc::clone(&transport));
        let photo = client
            .fetch_profile_photo(&profile_page(img), PAGE_URL, NOW)
            .await
            .expect("fail-soft ok");
        assert!(photo.is_none(), "img: {img}");
        assert!(transport.requests().is_empty(), "no request for: {img}");
    }

    // On-origin src that redirects off-origin: the hop is never
    // requested and the result is the placeholder.
    let transport = Arc::new(ScriptedTransport::new());
    transport.push_redirect("https://example.invalid/p.jpg", Vec::new());
    let mut client = signed_in_client(Arc::clone(&transport));
    let html = profile_page("<img alt=\"Student Photo\" src=\"/enc-mock/photo\">");
    let photo = client
        .fetch_profile_photo(&html, PAGE_URL, NOW)
        .await
        .expect("fail-soft ok");
    assert!(photo.is_none());
    let requests = transport.requests();
    assert_eq!(requests.len(), 1, "off-origin redirect never followed");
    assert!(
        requests[0]
            .url
            .starts_with("https://mitaoe.mastersofterp.in/")
    );
}

#[tokio::test]
async fn photo_signed_out_is_session_expired_without_request() {
    let transport = Arc::new(ScriptedTransport::new());
    let mut client = ErpClient::new(Arc::clone(&transport), ErpClientConfig::default());
    let html = profile_page("<img alt=\"Student Photo\" src=\"/enc-mock/photo\">");
    let error = client
        .fetch_profile_photo(&html, PAGE_URL, NOW)
        .await
        .expect_err("signed out refuses");
    assert!(matches!(error, ClientError::Erp(ErpError::SessionExpired)));
    assert!(transport.requests().is_empty());
}
