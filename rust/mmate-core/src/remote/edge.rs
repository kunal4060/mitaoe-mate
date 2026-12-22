//! Which server the app talks to, and the ERP session's cookies for the calls that send it.

use page_client::{ErpError, PageClient};

use crate::Core;
use crate::remote::consent;
use mmate_domain::policy::handover_board::{HandoverAsk, HandoverStatus};
use mmate_domain::policy::problem::CoreError;

/// Optional one-line server URL (e.g. `https://mmate.example.com` or `http://127.0.0.1:3210`
/// for a local Convex behind `adb reverse`), read when the server's client is made; an address
/// keeps the server it was made on.
pub(crate) const SERVER_FILE: &str = "forwarding_server";
/// Compile-time default server URL (`MMATE_SERVER_URL`). Unset when compiled without one
/// (sideloaded / local-only build without a server).
const COMPILED_SERVER: Option<&str> = option_env!("MMATE_SERVER_URL");

/// One server URL as written (the file's first non-empty line, or the compile-time
/// value), trailing slashes stripped. `None` for a value naming no server: empty, a
/// bare scheme (`https://` — stripping its slashes collapsed it to the literal
/// `https:`, which then rode along as a "server" no consent scope could name), one
/// carrying whitespace/control characters inside the line, or one the Developer
/// setter would refuse (`?`/`#`/`\`, which swallow or move the paths appended to
/// this base, and credentials in the authority, which would be stored with every
/// mailbox/refresh record and could ride into a transport error) — a file written
/// by an older build, or a compile-time value, gets the same gate as a typed one.
fn server_url(text: &str) -> Option<String> {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty())?;
    if line.len() > 2048 || line.contains(['?', '#', '\\']) {
        return None;
    }
    let authority = line
        .split_once("://")
        .map_or(line, |(_, rest)| rest)
        .split('/')
        .next()
        .unwrap_or_default();
    if authority.contains('@') {
        return None;
    }
    if line.chars().any(|c| {
        c.is_whitespace()
            || c.is_control()
            || matches!(
                c,
                '\u{061c}'
                    | '\u{180e}'
                    | '\u{200b}'..='\u{200f}'
                    | '\u{202a}'..='\u{202e}'
                    | '\u{2060}'..='\u{206f}'
                    | '\u{feff}'
            )
    }) {
        return None;
    }
    let mut url = line;
    while !url.ends_with("://") {
        let Some(stripped) = url.strip_suffix('/') else {
            break;
        };
        url = stripped;
    }
    (!url.is_empty() && !url.ends_with("://") && !url.ends_with(':')).then(|| url.to_owned())
}

/// Normalized compile-time server URL, or `None` when built without `MMATE_SERVER_URL`.
pub(crate) fn compiled_server() -> Option<String> {
    COMPILED_SERVER.and_then(server_url)
}

/// Compile-time default server URL (empty when compiled without `MMATE_SERVER_URL`).
pub fn default_server() -> String {
    compiled_server().unwrap_or_default()
}

impl Core {
    /// Active server URL (user override in [`SERVER_FILE`], else compile-time `MMATE_SERVER_URL`),
    /// or `None` when no server is configured.
    pub(crate) fn configured_server(&self) -> Option<String> {
        // A present but unusable override names no server: it must not silently
        // fall back to the compile-time one the override was meant to replace.
        // Only a missing/empty file (no override) uses the compiled default.
        // Capped: this is read on server checks throughout the app, so a huge
        // override file (a pasted log, a corrupt write) must not be read whole
        // into memory every time; over the cap it names no usable server.
        match self
            .shared
            .fs
            .read_capped_with_stamp(&self.at(SERVER_FILE), 4096)
        {
            Ok((bytes, _stamp)) => match String::from_utf8(bytes) {
                Ok(text) if !text.trim().is_empty() => server_url(&text),
                Ok(_) => compiled_server(),
                // A present override that is not even UTF-8 names no usable
                // server; falling back would silently talk to the compiled
                // server the override was meant to replace.
                Err(_) => None,
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => compiled_server(),
            // Present but unreadable (permissions, a directory): same rule.
            Err(_) => None,
        }
    }

    pub(crate) fn forwarding_server(&self) -> String {
        self.configured_server().unwrap_or_default()
    }

    /// The signed-in ERP session's cookies for a connected app's request, after ERP confirmed
    /// it (signing in again when it had expired). Only once the student approved it on the sheet
    /// ([`consent::allowed_handover`], before any ERP hit; else `ConsentDenied`); then the app
    /// hears [`HandoverStatus::Fetching`].
    pub(crate) async fn handover_cookies(
        &self,
        flow: &str,
        ask: HandoverAsk,
    ) -> Result<Option<String>, CoreError> {
        self.current()?;
        let (request_id, asker) = (ask.request_id.clone(), ask.asker.clone());
        consent::allowed_handover(&self.shared, flow, ask)
            .await
            .ok_or(CoreError::ConsentDenied)?;
        consent::handover_status(
            &self.shared,
            flow,
            &request_id,
            HandoverStatus::Fetching { asker },
        );
        self.checked_cookies().await
    }

    /// The session's cookies after ERP confirmed it; only after a consent check said yes.
    async fn checked_cookies(&self) -> Result<Option<String>, CoreError> {
        #[expect(
            clippy::disallowed_methods,
            reason = "the callers' consent check said yes"
        )]
        let cookies = |client: &PageClient| client.export_persisted_session(0).cookies;
        signed_in!(self, |client| async {
            client.verify_session().await.map(|_| cookies(client))
        })
    }
}
