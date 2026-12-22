use std::sync::Mutex;

use vtop_client::client::HopResponse;

use super::*;
use crate::transport;

/// A core on a directory no parallel test shares. Bare
/// `std::env::temp_dir()` shares one process-wide `SettingsStore` (cached
/// by directory) and `<temp>/settings.json` across every such core —
/// `three_hops` alone runs under four tests at once.
fn test_core(tag: &str) -> Core {
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "vmate-core-route-{tag}-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Core::for_test(dir)
}

#[test]
fn route_and_proxy_files_keep_their_format() {
    for (route, file) in [
        (Route::Direct, r#"{"route":"direct"}"#),
        (Route::Proxy, r#"{"route":"proxy"}"#),
    ] {
        let stored = Stored { route };
        assert_eq!(serde_json::to_string(&stored).unwrap(), file);
        let read: Stored = serde_json::from_str(file).unwrap();
        assert_eq!(read.route, route);
    }
    let proxy = r#"{"server":"https://","url":"https://proxy.example","fetched":5}"#;
    let read: ProxyUrl = serde_json::from_str(proxy).unwrap();
    assert_eq!(serde_json::to_string(&read).unwrap(), proxy);
}

#[test]
fn only_read_only_pages_are_optimizable() {
    let url = |path: &str| format!("{DEFAULT_BASE_URL}{path}");
    for read in [
        "/vtop/processViewStudentAttendance",
        "/vtop/examinations/doStudentMarkView?x=1",
        "/vtop/hostel/StudentGeneralOuting",
    ] {
        assert!(is_optimizable_vtop_url(&url(read)), "{read}");
    }
    // Mutations and sign-in steps must never be answered from the ETag cache.
    for write in [
        "/vtop/hostel/saveGeneralOutingForm",
        "/vtop/hostel/saveOutingForm",
        "/vtop/hostel/saveVacationForm",
        "/vtop/hostel/deleteBookingInfo",
        "/vtop/hostel/deleteGeneralOutingInfo",
        "/vtop/hostel/deleteVacationInfo",
        "/vtop/validateSecurityOtp",
        "/vtop/resendSecurityOtp",
        "/vtop/login",
        "/vtop/content",
        "/vtop/logout",
        "/vtop/end",
        "/vtop/file",
        "/vtop/processViewStudentAttendance/extra",
        "/vtop/unknownPage",
    ] {
        assert!(!is_optimizable_vtop_url(&url(write)), "{write}");
    }
}

#[test]
fn proxy_url_must_be_https_without_credentials() {
    assert!(valid_proxy_url("https://proxy.example"));
    assert!(valid_proxy_url("https://proxy.example:8443/worker"));
    for bad in [
        "http://proxy.example",
        "https://user:pass@proxy.example",
        "https://proxy.example?x=1",
        "https://proxy.example#frag",
        "https://",
        "https://proxy .example",
        "javascript:alert(1)",
    ] {
        assert!(!valid_proxy_url(bad), "{bad}");
    }
}

#[test]
fn proxy_cache_key_separates_queries_but_not_volatile_params() {
    let hop = |url: &str| Hop {
        method: "GET".into(),
        url: url.into(),
        headers: Vec::new(),
        body: Vec::new(),
        timeout: std::time::Duration::from_secs(1),
        connect_timeout: std::time::Duration::from_secs(1),
        download_to: None,
    };
    let a = proxy_cache_key(&hop(&format!("{DEFAULT_BASE_URL}/vtop/page?sem=AP1")));
    let b = proxy_cache_key(&hop(&format!("{DEFAULT_BASE_URL}/vtop/page?sem=AP2")));
    assert_ne!(a, b, "different queries must not share an ETag entry");
    let volatile = proxy_cache_key(&hop(&format!(
        "{DEFAULT_BASE_URL}/vtop/page?sem=AP1&_csrf=zzz&nocache=9"
    )));
    assert_eq!(a, volatile, "volatile params stay out of the key");
    // One field whose value contains `&` must not collide with two fields,
    // and a body field must not collide with the same query pair.
    let post = |url: &str, body: &str| Hop {
        method: "POST".into(),
        headers: vec![(
            "content-type".into(),
            "multipart/form-data; boundary=x".into(),
        )],
        body: body.as_bytes().to_vec(),
        ..hop(url)
    };
    let page = format!("{DEFAULT_BASE_URL}/vtop/page");
    let field = |name: &str, value: &str| {
        format!("--x\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n--x--")
    };
    assert_ne!(
        proxy_cache_key(&post(&page, &field("a", "b&c=d"))),
        proxy_cache_key(&post(
            &page,
            &format!("{}{}", field("a", "b"), field("c", "d"))
        )),
        "a multipart value containing separators is not two fields"
    );
    assert_ne!(
        proxy_cache_key(&post(&page, "?sem=AP1")),
        proxy_cache_key(&post(&format!("{page}?sem=AP1"), "")),
        "a body field spelled like a query pair is not the query"
    );
    // A multipart value containing the old split bytes is one value, not a
    // truncated one plus invented fields.
    assert_ne!(
        proxy_cache_key(&post(&page, &field("a", "x\r\n--y"))),
        proxy_cache_key(&post(&page, &field("a", "x"))),
        "a value containing CRLF-- is not its truncation"
    );
    // Urlencoded: a value naming the multipart marker does not drop the
    // fields, and repeated-field order is part of the request.
    let form = |body: &str| Hop {
        method: "POST".into(),
        headers: vec![(
            "content-type".into(),
            "application/x-www-form-urlencoded".into(),
        )],
        body: body.as_bytes().to_vec(),
        ..hop(&page)
    };
    assert_ne!(
        proxy_cache_key(&form("a=Content-Disposition: form-data;&sem=AP1")),
        proxy_cache_key(&form("a=Content-Disposition: form-data;&sem=AP2")),
        "the multipart marker in a value must not drop the other fields"
    );
    assert_ne!(
        proxy_cache_key(&form("sem=AP1&sem=AP2")),
        proxy_cache_key(&form("sem=AP2&sem=AP1")),
        "repeated fields in another order are another request"
    );
}

/// Answers every hop with 200, or the proxy's JSON 502 when it is down, and keeps its URL.
#[derive(Debug, Default)]
struct Hops {
    urls: Mutex<Vec<String>>,
    /// The proxy's own failure for hops to it.
    proxy_down: bool,
}

impl Transport for Hops {
    fn send(&self, hop: Hop) -> HopFuture<'_> {
        self.urls.lock().unwrap().push(hop.url.clone());
        let down = self.proxy_down && hop.url.starts_with(PROXY);
        Box::pin(async move {
            Ok(if down {
                let json = vec![("content-type".into(), "application/json".into())];
                HopResponse::whole(502, json, hop.url, b"{}".to_vec())
            } else {
                HopResponse::whole(200, Vec::new(), hop.url, Vec::new())
            })
        })
    }
}

const PROXY: &str = "https://proxy.test";

/// Three VTOP hops in one flow on `route`; the URLs they went to. `proxy` is the URL the server
/// gave; the core is returned for its state.
async fn three_hops(route: Route, proxy: Option<&str>, proxy_down: bool) -> (Vec<String>, Core) {
    let core = test_core("three-hops");
    {
        let mut state = core.shared.routes();
        state.plan.choose(route);
        state.proxy = proxy.map(|url| ProxyUrl {
            server: "https://edge.test".into(),
            url: url.into(),
            fetched: core.shared.unix_now(),
        });
    }
    let hops = Arc::new(Hops {
        proxy_down,
        ..Hops::default()
    });
    let routed = Routed(hops.clone(), core.shared.clone());
    transport::with_flow("f".into(), async {
        for _ in 0..3 {
            let hop = Hop {
                method: "GET".into(),
                url: format!("{DEFAULT_BASE_URL}/vtop/content"),
                headers: Vec::new(),
                body: Vec::new(),
                timeout: std::time::Duration::from_secs(1),
                connect_timeout: std::time::Duration::from_secs(1),
                download_to: None,
            };
            let response = routed.send(hop).await.unwrap();
            assert!(
                response.url.starts_with(DEFAULT_BASE_URL),
                "{}",
                response.url
            );
        }
    })
    .await;
    let urls = hops.urls.lock().unwrap().clone();
    (urls, core)
}

fn skipped(core: &Core) -> Vec<Route> {
    let status = core.shared.routes().plan.status(core.shared.unix_now());
    status.skipped.iter().map(|skip| skip.route).collect()
}

#[tokio::test]
async fn proxy_routes_vtop_hops_through_the_proxy() {
    let (urls, core) = three_hops(Route::Proxy, Some(PROXY), false).await;
    assert!(
        urls.iter()
            .all(|url| url.starts_with(&format!("{PROXY}/vtop/")))
    );
    assert!(skipped(&core).is_empty());
}

#[tokio::test]
async fn direct_route_goes_straight_to_vtop() {
    let (urls, core) = three_hops(Route::Direct, Some(PROXY), false).await;
    assert!(urls.iter().all(|url| url.starts_with(DEFAULT_BASE_URL)));
    assert!(skipped(&core).is_empty());
}

#[tokio::test]
async fn a_failed_proxy_is_skipped_for_direct() {
    let (urls, core) = three_hops(Route::Proxy, Some(PROXY), true).await;
    // One try at the proxy, then every hop straight to VTOP.
    assert_eq!(urls.iter().filter(|url| url.starts_with(PROXY)).count(), 1);
    assert_eq!(urls.len(), 4);
    assert_eq!(skipped(&core), [Route::Proxy]);
}

#[tokio::test]
async fn no_proxy_from_the_server_goes_direct() {
    let (urls, core) = three_hops(Route::Proxy, None, false).await;
    assert!(urls.iter().all(|url| url.starts_with(DEFAULT_BASE_URL)));
    // Not skipped: the proxy may just not have been asked for yet.
    assert!(skipped(&core).is_empty());
}

#[test]
fn origins_swap_only_at_the_start() {
    assert_eq!(
        reorigin(
            "https://vtop.vitap.ac.in/vtop/login",
            DEFAULT_BASE_URL,
            PROXY
        ),
        "https://proxy.test/vtop/login"
    );
    assert_eq!(
        reorigin("/vtop/content", PROXY, DEFAULT_BASE_URL),
        "/vtop/content"
    );
    // A look-alike host sharing the origin as a bare prefix is a different
    // host: swapping it would mint `vtop.vitap.ac.in.evil.example`.
    assert_eq!(
        reorigin(
            "https://proxy.test.evil.example/vtop/login",
            PROXY,
            DEFAULT_BASE_URL
        ),
        "https://proxy.test.evil.example/vtop/login"
    );
    assert_eq!(reorigin(PROXY, PROXY, DEFAULT_BASE_URL), DEFAULT_BASE_URL);
}

#[derive(Debug)]
struct OutageHops {
    proxy_status: u16,
    proxy_content_type: &'static str,
    direct_result: fn() -> Result<HopResponse, vtop_client::client::TransportError>,
    urls: Mutex<Vec<String>>,
}

impl Transport for OutageHops {
    fn send(&self, hop: Hop) -> HopFuture<'_> {
        self.urls.lock().unwrap().push(hop.url.clone());
        let is_proxy = hop.url.starts_with(PROXY);
        let status = self.proxy_status;
        let content_type = self.proxy_content_type;
        let direct = self.direct_result;
        Box::pin(async move {
            if is_proxy {
                let headers = vec![("content-type".into(), content_type.into())];
                Ok(HopResponse::whole(status, headers, hop.url, b"{}".to_vec()))
            } else {
                direct()
            }
        })
    }
}

fn content_hop() -> Hop {
    Hop {
        method: "GET".into(),
        url: format!("{DEFAULT_BASE_URL}/vtop/content"),
        headers: Vec::new(),
        body: Vec::new(),
        timeout: std::time::Duration::from_secs(1),
        connect_timeout: std::time::Duration::from_secs(1),
        download_to: None,
    }
}

#[tokio::test]
async fn proxy_outage_is_preserved_when_direct_cannot_connect() {
    let core = test_core("outage-connect");
    core.shared
        .set_proxy_for_test(PROXY, core.shared.unix_now());
    let hops = Arc::new(OutageHops {
        proxy_status: 502,
        proxy_content_type: "application/json",
        direct_result: || {
            Err(vtop_client::client::TransportError::Connect(
                "connection refused".into(),
            ))
        },
        urls: Mutex::default(),
    });
    let routed = Routed(hops.clone(), core.shared.clone());
    let response = transport::with_flow("f".into(), routed.send(content_hop()))
        .await
        .expect("proxy 502 should be preserved instead of Direct Connect error");
    assert_eq!(response.status, 502);
    assert_eq!(response.url, format!("{DEFAULT_BASE_URL}/vtop/content"));
    // Both routes were tried, and Data saver isn't falsely skipped when Direct failed too.
    assert_eq!(hops.urls.lock().unwrap().len(), 2);
    assert!(skipped(&core).is_empty());
}

#[tokio::test]
async fn proxy_outage_keeps_direct_timeout_error() {
    let core = test_core("outage-timeout");
    core.shared
        .set_proxy_for_test(PROXY, core.shared.unix_now());
    let hops = Arc::new(OutageHops {
        proxy_status: 502,
        proxy_content_type: "application/json",
        direct_result: || {
            Err(vtop_client::client::TransportError::Timeout(
                "timed out".into(),
            ))
        },
        urls: Mutex::default(),
    });
    let routed = Routed(hops, core.shared.clone());
    let err = transport::with_flow("f".into(), routed.send(content_hop()))
        .await
        .unwrap_err();
    assert!(err.is_timeout());
    assert!(skipped(&core).is_empty());
}

#[tokio::test]
async fn an_html_proxy_outage_also_falls_back_to_direct() {
    // The proxy platform's own error page is HTML, not the Worker's JSON:
    // it must not be handed to the VTOP parser as VTOP's answer.
    let core = test_core("outage-html");
    core.shared
        .set_proxy_for_test(PROXY, core.shared.unix_now());
    let hops = Arc::new(OutageHops {
        proxy_status: 522,
        proxy_content_type: "text/html",
        direct_result: || {
            Ok(HopResponse::whole(
                200,
                Vec::new(),
                format!("{DEFAULT_BASE_URL}/vtop/content"),
                Vec::new(),
            ))
        },
        urls: Mutex::default(),
    });
    let routed = Routed(hops.clone(), core.shared.clone());
    let response = transport::with_flow("f".into(), routed.send(content_hop()))
        .await
        .unwrap();
    assert_eq!(response.status, 200);
    assert_eq!(hops.urls.lock().unwrap().len(), 2);
    assert_eq!(skipped(&core), [Route::Proxy]);
}
