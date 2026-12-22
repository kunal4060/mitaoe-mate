#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]
#![expect(
    clippy::print_stderr,
    reason = "a start-up failure's last line, on stderr before the exit code"
)]

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use vtop_verifier::config::Config;
use vtop_verifier::convex::HttpConvex;
use vtop_verifier::{AppState, router};

#[tokio::main]
async fn main() {
    vmate_server::init_tracing();

    let mut config = match Config::from_env() {
        Ok(config) => config,
        Err(error) => {
            eprintln!("vtop-verifier: {error}");
            std::process::exit(2);
        }
    };
    // No redirects and no proxy: the Convex routes take the bearer token,
    // tickets and regnos, so a 3xx must fail the call (see
    // `convex::succeeded`) instead of re-posting that body to wherever the
    // redirect points, and a proxy inherited from the environment
    // (`HTTP_PROXY` and friends, reqwest's default) must not become the
    // egress path for those calls either — least of all for a loopback
    // `http://` Convex, where it would see the token in cleartext.
    let http = match vtop_client::client::https_client(&[])
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .connect_timeout(Duration::from_secs(10))
        .build()
    {
        Ok(http) => http,
        Err(error) => {
            eprintln!("vtop-verifier: no HTTP client: {error}");
            std::process::exit(1);
        }
    };
    // Move the token and URL into the client instead of cloning them:
    // one copy of the bearer token in memory, not two for the process's
    // whole life.
    let convex = Arc::new(HttpConvex {
        http,
        base_url: std::mem::take(&mut config.convex_url),
        token: std::mem::take(&mut config.token),
    });
    let state = Arc::new(AppState::new(&config, convex));
    let listen = config.listen;
    tracing::info!(
        max_proofs = config.max_proofs,
        max_queue = config.max_queue,
        queue_wait_secs = config.queue_wait.as_secs(),
        "starting vtop-verifier on {listen}"
    );
    drop(config);

    let listener = match vmate_server::bind_dual_stack(listen).await {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("vtop-verifier: cannot bind {listen}: {error}");
            std::process::exit(1);
        }
    };
    if let Err(error) = axum::serve(
        listener,
        router(state).into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(vmate_server::shutdown_signal())
    .await
    {
        eprintln!("vtop-verifier: {error}");
        std::process::exit(1);
    }
}
