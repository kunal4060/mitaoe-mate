//! Local-only stand-ins for the frozen server modules (RED-TEAM-2 P0-2).
//!
//! Compiled instead of `remote/{access,backend,config,consent,edge,forwarding,
//! handover,keys,plugins,regno,route,server,backup}.rs` unless the
//! `remote-server` Cargo feature is on. The real modules stay on disk,
//! untouched, for Kunal's D1 delete-vs-freeze decision; nothing here opens a
//! socket, reads a server URL, or sends a credential, cookie, regno or token
//! anywhere. Every server-backed call answers "unavailable" (or the local
//! default), feature flags are always off, the route is always Direct, and
//! consent to send anything to a server is always denied. The public and
//! crate-internal signatures match the real modules so `mmate-ffi` and the
//! rest of the core compile unchanged.

use mmate_domain::policy::problem::CoreError;

/// The one answer every server-backed call gives in a local-only build.
pub(crate) fn unavailable() -> CoreError {
    CoreError::Other {
        reason: "This feature isn't available in this build. Your ERP login stays on this phone."
            .into(),
    }
}

pub(crate) mod access {
    use std::sync::{Arc, Mutex, PoisonError};

    use crate::Core;
    use mmate_domain::shell::FeatureFlags;

    #[allow(
        dead_code,
        reason = "stub mirrors the frozen remote-server API; no local-only caller"
    )]
    pub(crate) const FILE: &str = "access.json";

    #[derive(Default)]
    pub(crate) struct State;

    /// Lock-free in the real module; a mutex is fine for a constant.
    #[derive(Default)]
    pub(crate) struct FeatureFlagsCell(Mutex<FeatureFlags>);

    impl FeatureFlagsCell {
        #[expect(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) fn load(&self) -> FeatureFlags {
            // Always off, whatever a caller stored: no server, no server features.
            drop(self.0.lock().unwrap_or_else(PoisonError::into_inner));
            FeatureFlags::default()
        }

        pub(crate) fn store(&self, _flags: FeatureFlags) -> FeatureFlags {
            let mut held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            let prev = *held;
            *held = FeatureFlags::default();
            prev
        }
    }

    pub(crate) fn init(core: &Core) {
        core.shared.features.store(FeatureFlags::default());
        core.shared.events.shell.set_discord_url(None);
        core.shared.events.shell.set_invite_message(None);
        core.shared
            .events
            .shell
            .set_features(FeatureFlags::default());
    }

    pub(crate) fn forget(core: &Core) {
        core.shared.events.shell.set_discord_url(None);
        core.shared.events.shell.set_invite_message(None);
        core.apply_feature_flags(FeatureFlags::default());
    }

    impl Core {
        pub(crate) fn apply_feature_flags(&self, _next: FeatureFlags) {
            self.shared.features.store(FeatureFlags::default());
            self.shared
                .events
                .shell
                .set_features(FeatureFlags::default());
        }

        pub(crate) fn stop_access_watch(&self) {}

        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) fn on_access_app_shown(&self, _on_screen: bool) {}

        pub(crate) fn on_access_regno_updated(&self, _regno: &str) {}

        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) fn on_access_server_changed(&self) {}

        /// No invite gate without a server: admit straight away, no proof.
        pub(crate) async fn run_access_gate(self: Arc<Self>, _student: String) {
            self.apply_feature_flags(FeatureFlags::default());
            self.admit_account(false);
        }

        pub async fn retry_access_check(self: Arc<Self>, _flow: String) {}
    }
}

pub(crate) mod account_proof {
    use std::sync::Arc;
    use std::time::Duration;

    use crate::Core;
    use crate::transport::{Header, TransportError};
    pub use mmate_domain::host::{ProofFrame, ProofOpened};
    use mmate_domain::policy::problem::CoreError;

    #[allow(
        dead_code,
        reason = "stub mirrors the frozen remote-server API; no local-only caller"
    )]
    pub enum ProofSocketOpened {
        Open { socket: Arc<dyn ProofSocket> },
        Refused { status: u16, body: Vec<u8> },
    }

    #[async_trait::async_trait]
    #[allow(
        dead_code,
        reason = "stub mirrors the frozen remote-server API; no local-only caller"
    )]
    pub trait ProofNetwork: Send + Sync {
        async fn open(
            &self,
            url: String,
            headers: Vec<Header>,
            timeout_ms: u32,
        ) -> Result<ProofSocketOpened, TransportError>;
    }

    #[async_trait::async_trait]
    #[allow(
        dead_code,
        reason = "stub mirrors the frozen remote-server API; no local-only caller"
    )]
    pub trait ProofSocket: Send + Sync {
        async fn send(&self, frame: ProofFrame) -> Result<(), TransportError>;
        async fn receive(&self) -> Result<Option<ProofFrame>, TransportError>;
        fn shutdown(&self);
    }

    impl Core {
        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) async fn prove_account(
            &self,
            _flow: &str,
            _budget: Duration,
        ) -> Result<String, CoreError> {
            Err(super::unavailable())
        }
    }
}

pub(crate) mod backend {
    use std::sync::Arc;
    use std::time::Duration;

    use futures::future::BoxFuture;
    use serde_json::Value;

    use crate::device::EdgeError;
    use crate::{Core, Shared};
    use mmate_domain::policy::problem::CoreError;
    use mmate_domain::server::{LiveError, LiveTopic, ProofConnectivity};

    pub(crate) mod auth {
        use mmate_domain::foundations::secret::SecretString;
        use serde::{Deserialize, Serialize};

        #[derive(Clone, PartialEq, Eq)]
        pub(crate) struct Jwt {
            pub(crate) server: String,
            pub(crate) regno: String,
            pub(crate) token: SecretString,
            pub(crate) expires_at_ms: i64,
        }

        #[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
        pub(crate) struct StoredJwt {
            pub(crate) server: String,
            pub(crate) regno: String,
            pub(crate) token: String,
            pub(crate) expires_at_ms: i64,
        }

        impl From<StoredJwt> for Jwt {
            fn from(stored: StoredJwt) -> Self {
                Self {
                    server: stored.server,
                    regno: stored.regno,
                    token: SecretString::from(stored.token),
                    expires_at_ms: stored.expires_at_ms,
                }
            }
        }

        impl From<&Jwt> for StoredJwt {
            fn from(jwt: &Jwt) -> Self {
                Self {
                    server: jwt.server.clone(),
                    regno: jwt.regno.clone(),
                    token: jwt.token.expose().to_owned(),
                    expires_at_ms: jwt.expires_at_ms,
                }
            }
        }
    }

    pub(crate) use auth::Jwt;

    pub(crate) mod identity {
        use std::time::Duration;

        use mmate_domain::foundations::secret::SecretString;
        use serde::{Deserialize, Serialize};

        use crate::Core;

        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) const PROOF_BUDGET: Duration = Duration::from_secs(150);
        pub(crate) const KEPT_SIGN_OUT: &str = "server_last_student.json";

        #[derive(Clone, PartialEq, Eq)]
        pub(crate) struct Refresh {
            pub(crate) server: String,
            pub(crate) token: SecretString,
            pub(crate) regno: String,
        }

        #[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
        pub(crate) struct StoredRefresh {
            pub(crate) server: String,
            pub(crate) token: String,
            pub(crate) regno: String,
        }

        impl From<StoredRefresh> for Refresh {
            fn from(stored: StoredRefresh) -> Self {
                Self {
                    server: stored.server,
                    token: SecretString::from(stored.token),
                    regno: stored.regno,
                }
            }
        }

        impl From<&Refresh> for StoredRefresh {
            fn from(refresh: &Refresh) -> Self {
                Self {
                    server: refresh.server.clone(),
                    token: refresh.token.expose().to_owned(),
                    regno: refresh.regno.clone(),
                }
            }
        }

        #[derive(Debug, PartialEq, Eq)]
        pub(crate) enum KeptAfter {
            Nothing,
            #[expect(
                dead_code,
                reason = "stub mirrors the frozen remote-server API; no local-only caller"
            )]
            Kept {
                regno: String,
                offline: bool,
            },
        }

        impl Core {
            #[expect(
                dead_code,
                reason = "stub mirrors the frozen remote-server API; no local-only caller"
            )]
            pub(crate) async fn signed_in_regno(&self) -> Option<String> {
                None
            }

            #[expect(
                dead_code,
                reason = "stub mirrors the frozen remote-server API; no local-only caller"
            )]
            pub(crate) fn on_jwt_rejected(&self, _jwt_epoch: Option<u64>) {}

            #[expect(
                dead_code,
                reason = "stub mirrors the frozen remote-server API; no local-only caller"
            )]
            pub(crate) fn on_device_removed(&self, _generation: u64) -> bool {
                false
            }

            /// No server to change to; the local identity artifacts go.
            #[expect(
                dead_code,
                reason = "stub mirrors the frozen remote-server API; no local-only caller"
            )]
            pub(crate) fn on_server_changed(&self) {
                self.keep_refresh_and_jwt(None, None);
                self.remove_file(KEPT_SIGN_OUT);
            }

            pub(crate) fn set_aside_identity(&self) {
                self.keep_refresh_and_jwt(None, None);
                self.remove_file(KEPT_SIGN_OUT);
            }

            #[expect(
                dead_code,
                reason = "stub mirrors the frozen remote-server API; no local-only caller"
            )]
            pub(crate) fn set_aside_sign_out(&self, _everywhere: bool) {
                self.keep_refresh_and_jwt(None, None);
                self.remove_file(KEPT_SIGN_OUT);
            }

            /// A kept sign-out token is dropped, never sent.
            pub(crate) async fn send_kept_sign_out(&self, _flow: &str) -> KeptAfter {
                self.remove_file(KEPT_SIGN_OUT);
                KeptAfter::Nothing
            }

            pub(crate) fn forget_identity(&self) {
                self.keep_refresh_and_jwt(None, None);
                self.remove_file(KEPT_SIGN_OUT);
            }
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) enum Kind {
        #[cfg_attr(
            not(test),
            allow(
                dead_code,
                reason = "stub mirrors the frozen remote-server API; no local-only caller (demo bundle is embedded)"
            )
        )]
        Query,
        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        Mutation,
        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        Action,
    }

    /// The real module's `convex_client::CallError`, mirrored so test fakes
    /// compile without the Convex client in the build.
    #[derive(Debug)]
    #[allow(
        dead_code,
        reason = "stub mirrors the frozen remote-server API; no local-only caller"
    )]
    pub(crate) enum CallError {
        Closed,
        Convex { message: String, data: Value },
        Message(String),
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; only test fakes construct it"
        )
    )]
    pub(crate) enum Served {
        Server,
    }

    #[allow(
        dead_code,
        reason = "stub mirrors the frozen remote-server API; no local-only caller"
    )]
    pub(crate) trait Backend: Send + Sync {
        fn run<'a>(
            &'a self,
            kind: Kind,
            path: &'a str,
            args: Value,
        ) -> BoxFuture<'a, (Result<Value, CallError>, Served)>;
        fn set_auth(&self, jwt: Option<String>);
        fn watch(&self, path: &str, args: Value, on_update: OnUpdate) -> u64;
        fn unwatch(&self, id: u64);
        fn close(&self) {}
    }

    #[allow(
        dead_code,
        reason = "stub mirrors the frozen remote-server API; no local-only caller"
    )]
    pub(crate) type OnUpdate = Box<dyn Fn(Result<Value, CallError>) + Send + Sync>;

    pub trait LiveListener: Send + Sync {
        fn on_change(&self);
        fn on_error(&self, error: LiveError);
    }

    /// One live watch; in a local-only build it never subscribes to anything.
    pub struct LiveWatch;

    impl LiveWatch {
        pub fn stop(&self) {}
    }

    #[derive(Default)]
    pub(crate) struct State {
        #[cfg(test)]
        #[expect(
            dead_code,
            reason = "stub mirrors the frozen remote-server test API; no local-only caller"
        )]
        backend: Option<Arc<dyn Backend>>,
    }

    #[cfg(test)]
    impl State {
        #[expect(
            dead_code,
            reason = "stub mirrors the frozen remote-server test API; no local-only caller"
        )]
        pub(crate) fn set_backend_for_sim(&mut self, backend: Arc<dyn Backend>) {
            self.backend = Some(backend);
        }
    }

    impl Shared {
        pub(crate) fn identity_may_have_changed(&self) {}

        pub(crate) fn stop_renewal(&self) {}
    }

    impl Core {
        pub async fn has_server_identity(&self, _flow: String) -> bool {
            false
        }

        pub async fn wait_server_identity(&self, _flow: String) {}

        pub async fn live_watch(
            self: Arc<Self>,
            _flow: String,
            _topic: LiveTopic,
            _listener: Arc<dyn LiveListener>,
        ) -> Result<Arc<LiveWatch>, CoreError> {
            Err(super::unavailable())
        }

        pub fn live_changes(&self, _flow: String, _topic: LiveTopic) -> u32 {
            0
        }

        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) fn has_convex_backend(&self) -> bool {
            false
        }

        pub(crate) fn on_live_app_shown(&self, _on_screen: bool) {}

        pub(crate) fn stop_live_watches(&self) {}

        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) async fn prove_in_background_within(
            self: Arc<Self>,
            _flow: String,
            _network: ProofConnectivity,
            _budget: Duration,
        ) -> Result<bool, CoreError> {
            Ok(false)
        }

        pub async fn prove_in_background(
            self: Arc<Self>,
            _flow: String,
            _network: ProofConnectivity,
        ) -> Result<bool, CoreError> {
            Ok(false)
        }

        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) fn backend(&self) -> Result<Arc<dyn Backend>, EdgeError> {
            Err(EdgeError::Offline)
        }

        #[expect(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller (demo bundle is embedded)"
        )]
        pub(crate) async fn public_call(
            &self,
            _flow: &str,
            _kind: Kind,
            _path: &str,
            _args: Value,
        ) -> Result<Value, EdgeError> {
            Err(EdgeError::Offline)
        }

        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) async fn jwt_call(
            &self,
            _flow: &str,
            _kind: Kind,
            _path: &str,
            _args: Value,
        ) -> Result<Value, EdgeError> {
            Err(EdgeError::Offline)
        }

        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) async fn signed_call(
            &self,
            _flow: &str,
            _kind: Kind,
            _path: &str,
            _payload: &Value,
        ) -> Result<Value, EdgeError> {
            Err(EdgeError::Offline)
        }

        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) async fn account_call(
            &self,
            _flow: &str,
            _kind: Kind,
            _path: &str,
            _action: &str,
            _ask: bool,
            _args: Value,
        ) -> Result<Result<Value, EdgeError>, CoreError> {
            Err(super::unavailable())
        }

        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) async fn device_call(
            &self,
            _flow: &str,
            _kind: Kind,
            _path: &str,
            _args: Value,
        ) -> Result<Value, EdgeError> {
            Err(EdgeError::Offline)
        }
    }
}

pub(crate) mod config {
    use std::sync::Arc;

    use crate::Core;
    #[cfg(test)]
    use mmate_domain::client_config::WireClientConfig;
    use mmate_domain::client_config::{ClientConfigView, ConfigPreviewKind, PausedScope};
    use mmate_domain::policy::problem::CoreError;

    #[allow(
        dead_code,
        reason = "stub mirrors the frozen remote-server API; no local-only caller"
    )]
    pub(crate) const FILE: &str = "client_config.json";

    #[derive(Default)]
    pub(crate) struct State;

    /// No remote rules are loaded or enforced; the shell shows the defaults.
    pub(crate) fn init(core: &Core) {
        core.shared
            .events
            .shell
            .set_client_config(ClientConfigView::default());
    }

    pub(crate) fn start(_core: &Arc<Core>) {}

    impl Core {
        pub(crate) fn paused_for(&self, _scope: &str) -> Option<PausedScope> {
            None
        }

        pub(crate) fn check_scope(&self, _scope: &str) -> Result<(), CoreError> {
            Ok(())
        }

        pub(crate) fn require_scope(&self, _scope: &str) -> Result<(), CoreError> {
            Ok(())
        }

        pub async fn sync_client_config_if_stale(&self, _flow: String) {}

        pub async fn refresh_client_config(self: Arc<Self>, _flow: String) {}

        pub fn dismiss_notice(&self, _flow: String, _notice_id: String, _revision: u32) {}

        pub fn set_config_preview(&self, _flow: String, _preview: ConfigPreviewKind) {}

        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) fn on_config_app_shown(&self, _on_screen: bool) {}

        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) fn on_config_server_changed(&self) {}

        #[cfg(test)]
        #[expect(
            dead_code,
            reason = "stub mirrors the frozen remote-server test API; no local-only caller"
        )]
        pub(crate) fn set_client_config_for_test(&self, _wire: WireClientConfig) {}
    }
}

pub(crate) mod consent {
    use std::sync::{MutexGuard, PoisonError};

    pub use mmate_domain::policy::consent::{ConsentAnswer, ConsentAsk};
    use mmate_domain::policy::consent::{ConsentMachine, CookieKind, CookiePayload, RegnoAnswer};
    use mmate_domain::policy::handover_board::{HandoverAsk, HandoverStatus};
    use mmate_domain::policy::problem::CoreError;

    use crate::{Core, Shared};

    pub(crate) const FILE: &str = "consent.json";

    /// Only the unattended-flow bookkeeping the OTP prompt needs; no prompt
    /// is ever opened and no remembered "yes" is ever loaded or honoured.
    #[derive(Default)]
    pub(crate) struct State {
        pub(crate) machine: ConsentMachine,
    }

    impl Shared {
        pub(crate) fn consent(&self) -> MutexGuard<'_, State> {
            self.consent.lock().unwrap_or_else(PoisonError::into_inner)
        }
    }

    pub(crate) fn load(_core: &Core) {}

    pub(crate) fn forget(shared: &Shared) {
        shared.consent().machine.forget_all();
    }

    /// Whether `flow` has the student on screen (the consent prompt's gate).
    #[expect(
        dead_code,
        reason = "stub mirrors the frozen remote-server API; no local-only caller"
    )]
    pub(crate) fn attended(shared: &Shared, flow: &str) -> bool {
        !flow.is_empty()
            && shared.events.shell.watching()
            && shared.events.on_screen()
            && !shared.consent().machine.is_unattended(flow)
            && !shared.events.is_flow_unattended(flow)
    }

    pub(crate) fn on_app_left(_shared: &Shared) {}

    #[allow(
        dead_code,
        reason = "stub mirrors the frozen remote-server API; no local-only caller"
    )]
    pub(crate) fn answer_shared(_shared: &Shared, _id: u64, _answer: ConsentAnswer) {}

    #[allow(
        dead_code,
        reason = "stub mirrors the frozen remote-server API; no local-only caller"
    )]
    pub(crate) async fn ask_regno(_shared: &Shared, _flow: &str) -> RegnoAnswer {
        RegnoAnswer::Dismissed
    }

    /// Nothing is ever sent to a server, so consent is always denied.
    #[allow(
        dead_code,
        reason = "stub mirrors the frozen remote-server API; no local-only caller"
    )]
    pub(crate) async fn allowed(
        _shared: &Shared,
        _flow: &str,
        _kind: CookieKind,
        _payload: CookiePayload,
        _action: &str,
        _server: &str,
        _ask: bool,
    ) -> bool {
        false
    }

    #[allow(
        dead_code,
        reason = "stub mirrors the frozen remote-server API; no local-only caller"
    )]
    pub(crate) async fn allowed_handover(_shared: &Shared, _flow: &str, _ask: HandoverAsk) -> bool {
        false
    }

    #[allow(
        dead_code,
        reason = "stub mirrors the frozen remote-server API; no local-only caller"
    )]
    pub(crate) fn handover_status(
        _shared: &Shared,
        _flow: &str,
        _request_id: &str,
        _status: HandoverStatus,
    ) {
    }

    impl Core {
        pub fn consent_answer(&self, _flow: String, _id: u64, _answer: ConsentAnswer) {}

        pub fn cookie_consent_remembered(&self, _flow: String) -> Vec<CookieKind> {
            Vec::new()
        }

        pub fn remember_cookie_consent(
            &self,
            _flow: String,
            _kind: CookieKind,
        ) -> Result<(), CoreError> {
            Err(super::unavailable())
        }

        pub fn forget_cookie_consent(
            &self,
            _flow: String,
            kind: CookieKind,
        ) -> Result<(), CoreError> {
            // Nothing is honoured in this build, but a `consent.json` written by a
            // remote-server build may still sit on disk: answering Ok while leaving
            // it would let the grant the student just revoked revive in that build.
            // The stub does not parse scopes, so the whole file goes (revoking the
            // other kind too — broader, never narrower, and its tick already reads
            // off here).
            self.remove_file(FILE);
            self.shared.consent().machine.forget_kind(kind);
            Ok(())
        }

        pub fn reset_cookie_consent(&self, _flow: String) -> Result<(), CoreError> {
            self.remove_file(FILE);
            forget(&self.shared);
            Ok(())
        }
    }

    #[cfg(test)]
    pub(crate) mod tests {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::{Arc, Mutex};

        use crate::events::AppEvents;
        use crate::shell::{ShellListener, ShellView};
        use crate::{Account, Core, Session};
        use mmate_domain::policy::consent::CookieKind;
        use mmate_domain::policy::handover_board::HandoverStatus;
        use mmate_domain::policy::problem::Problem;

        /// Whether flows are attended; answers nothing (no prompt ever opens).
        #[allow(dead_code, reason = "mirrors the real gate shape for shared tests")]
        pub(crate) struct TestGate {
            pub(crate) attended: AtomicBool,
            pub(crate) deny: bool,
            asks: Mutex<u32>,
        }

        impl TestGate {
            #[expect(
                dead_code,
                reason = "stub mirrors the frozen remote-server test API; no local-only caller"
            )]
            pub(crate) fn asks(&self) -> u32 {
                *self.asks.lock().unwrap()
            }
        }

        impl ShellListener for TestGate {
            fn on_shell(&self, _view: ShellView) {}
        }

        impl AppEvents for TestGate {
            fn on_background_problem(&self, _problem: Problem) {}

            fn on_handover_status(
                &self,
                _flow: String,
                _request_id: String,
                _status: HandoverStatus,
            ) {
            }

            fn is_flow_unattended(&self, _flow: String) -> bool {
                !self.attended.load(Ordering::SeqCst)
            }
        }

        pub(crate) fn install(core: &Core, attended: bool, deny: bool) -> Arc<TestGate> {
            let gate = Arc::new(TestGate {
                attended: AtomicBool::new(attended),
                deny,
                asks: Mutex::new(0),
            });
            *core.shared.consent() = super::State::default();
            core.events.set_shown_for_test(attended);
            core.set_events(gate.clone());
            core.watch_shell_for_test(gate.clone());
            gate
        }

        #[expect(
            dead_code,
            reason = "stub mirrors the frozen remote-server test API; no local-only caller"
        )]
        pub(crate) fn yes(core: &Core) -> Arc<TestGate> {
            install(core, true, false)
        }

        #[expect(
            dead_code,
            reason = "stub mirrors the frozen remote-server test API; no local-only caller"
        )]
        pub(crate) fn no(core: &Core) -> Arc<TestGate> {
            install(core, true, true)
        }

        #[expect(
            dead_code,
            reason = "stub mirrors the frozen remote-server test API; no local-only caller"
        )]
        pub(crate) fn signed_in(core: &Core) {
            let account = Account {
                username: "22BCE0001".into(),
                password: "pw".into(),
                registration_number: Some("22BCE0001".into()),
            };
            let session = Session::new(account, &core.shared).unwrap();
            core.install(session);
        }

        #[expect(
            dead_code,
            reason = "stub mirrors the frozen remote-server test API; no local-only caller"
        )]
        pub(crate) fn remember(_core: &Core, _kind: CookieKind) {}

        #[test]
        fn forget_cookie_consent_removes_a_saved_grant_file() {
            let dir = std::env::temp_dir()
                .join(format!("mmate-core-stub-consent-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let core = Core::for_test(dir.clone());
            std::fs::write(dir.join(super::FILE), "{}").unwrap();
            core.forget_cookie_consent("f".into(), CookieKind::Account)
                .unwrap();
            assert!(!dir.join(super::FILE).exists());
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}

pub(crate) mod edge {
    use crate::Core;
    use mmate_domain::policy::handover_board::HandoverAsk;
    use mmate_domain::policy::problem::CoreError;

    pub(crate) const SERVER_FILE: &str = "forwarding_server";

    #[allow(
        dead_code,
        reason = "stub mirrors the frozen remote-server API; no local-only caller"
    )]
    pub(crate) fn compiled_server() -> Option<&'static str> {
        None
    }

    /// No build-time server in a local-only build, whatever the build env said.
    pub fn default_server() -> String {
        String::new()
    }

    impl Core {
        /// Never configured: a saved override file is ignored, not read.
        pub(crate) fn configured_server(&self) -> Option<String> {
            None
        }

        pub(crate) fn forwarding_server(&self) -> String {
            String::new()
        }

        /// Session cookies never leave the phone.
        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) async fn handover_cookies(
            &self,
            _flow: &str,
            _ask: HandoverAsk,
        ) -> Result<Option<String>, CoreError> {
            Err(CoreError::ConsentDenied)
        }
    }
}

pub(crate) mod forwarding {
    use serde_json::{Value, json};

    use crate::Core;
    use mmate_domain::forwarding::Forwarding;
    use mmate_domain::policy::problem::{CoreError, ForwardingOffKind};

    pub(crate) const FILE: &str = "forwarding.json";
    pub(crate) const LEAVE_FILE: &str = "forwarding_leave.json";
    pub(crate) const PROGRESS_FILE: &str = "forwarding_progress.json";

    fn off() -> CoreError {
        CoreError::ForwardingOff {
            kind: ForwardingOffKind::NotSetUp,
            reason: "Mail forwarding isn't available in this build.".into(),
        }
    }

    impl Core {
        pub fn forwarding_status(&self, _flow: String) -> Forwarding {
            Forwarding::default()
        }

        pub async fn set_up_forwarding(&self, _flow: String) -> Result<Forwarding, CoreError> {
            Err(off())
        }

        pub async fn check_forwarding(&self, _flow: String) -> Result<Forwarding, CoreError> {
            Err(off())
        }

        pub fn mark_forwarding_done(&self, _flow: String) -> Forwarding {
            Forwarding::default()
        }

        pub fn opened_forwarding_confirm(&self, _flow: String) -> Forwarding {
            Forwarding::default()
        }

        pub fn ignore_forwarding_confirm(&self, _flow: String) -> Forwarding {
            Forwarding::default()
        }

        pub fn note_typed_otp(&self, _flow: String, _at: i64) -> Forwarding {
            Forwarding::default()
        }

        pub fn dismiss_forwarding_hint(&self, _flow: String) -> Forwarding {
            Forwarding::default()
        }

        pub async fn fetch_forwarded_otp(
            &self,
            _flow: String,
            _since: i64,
        ) -> Result<Option<String>, CoreError> {
            Err(off())
        }

        pub async fn turn_off_forwarding(&self, _flow: String) -> Result<(), CoreError> {
            // The address is forgotten here and queued to leave, but this
            // build cannot take the device off it on the server: answering
            // Ok would claim forwarding stopped while mail still forwards.
            self.queue_leave();
            self.forget_any_forwarding();
            Err(off())
        }

        pub async fn keep_forwarding(&self, _flow: String) -> Result<(), CoreError> {
            Ok(())
        }

        pub async fn leave_old_forwarding(&self, _flow: String) -> Result<(), CoreError> {
            self.send_kept_sign_out(&_flow).await;
            // The leave queue stays: its entries hold no credential, and
            // dropping them would leave this device on old addresses
            // (still receiving forwarded OTPs) with no record to leave by
            // in a server build.
            Ok(())
        }

        pub(crate) fn push_forwarding(&self) {
            self.events.shell.set_forwarding(Forwarding::default());
        }

        /// Queues the saved address to leave, in the real module's
        /// `forwarding_leave.json` shape, so a server build can still take
        /// this device off it after a sign-out or turn-off here.
        pub(crate) fn queue_leave(&self) {
            let Some(mailbox) = self.read::<Value>(FILE) else {
                return;
            };
            let (Some(server), Some(id)) = (
                mailbox.get("server").and_then(Value::as_str),
                mailbox.get("id").and_then(Value::as_str),
            ) else {
                return;
            };
            let _lock = self
                .shared
                .locks
                .forwarding_leave
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let mut queue = self.read::<Vec<Value>>(LEAVE_FILE).unwrap_or_default();
            let queued = queue.iter().any(|leave| {
                leave.get("server").and_then(Value::as_str) == Some(server)
                    && leave.get("id").and_then(Value::as_str) == Some(id)
            });
            if !queued {
                queue.push(json!({ "server": server, "id": id }));
                self.write_plain(LEAVE_FILE, &queue);
            }
        }

        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) async fn leave_with_identity(&self, _flow: &str) {}

        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) async fn leave_queued(&self, _flow: &str) {}

        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) fn forwarding_rejoining(&self) -> bool {
            false
        }

        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) fn promote_joined(&self, _id: &str) {}

        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) fn saved_mailbox(&self) -> Option<(String, String, String)> {
            None
        }

        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) async fn leave_forwarding(
            &self,
            _flow: &str,
            _everywhere: bool,
        ) -> Result<(), CoreError> {
            self.queue_leave();
            self.forget_any_forwarding();
            Err(off())
        }

        /// Marks a joined address as needing rejoin, as the real module
        /// does when sharing stops, so it is not read as still joined.
        pub(crate) fn unjoin_forwarding(&self) {
            if let Some(mut mailbox) = self.read::<Value>(FILE)
                && mailbox.get("joined").and_then(Value::as_bool) == Some(true)
            {
                if let Some(object) = mailbox.as_object_mut() {
                    object.insert("joined".to_string(), json!(false));
                }
                self.write_plain(FILE, &mailbox);
            }
        }

        pub(crate) fn forget_any_forwarding(&self) {
            self.remove_file(FILE);
            self.remove_file(PROGRESS_FILE);
            // `LEAVE_FILE` stays: queued leaves are the only record that
            // this device is still on those addresses server-side.
            self.push_forwarding();
        }

        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) fn forget_forwarding(&self, id: &str) {
            // Only the address named: a stale id must not forget the
            // address now saved.
            let saved = self.read::<Value>(FILE);
            if saved
                .as_ref()
                .and_then(|mailbox| mailbox.get("id"))
                .and_then(Value::as_str)
                == Some(id)
            {
                self.forget_any_forwarding();
            }
        }
    }
}

pub(crate) mod handover {
    use crate::Core;
    use mmate_domain::policy::handover_board::{HandoverEffect, HandoverEvent};
    use mmate_domain::policy::problem::CoreError;

    impl Core {
        pub fn handover(&self, _flow: String, _event: HandoverEvent) -> Vec<HandoverEffect> {
            Vec::new()
        }

        pub async fn answer_handover(
            &self,
            _flow: String,
            _request_id: String,
            _attempt: u64,
            _limit_secs: u32,
        ) -> Result<(), CoreError> {
            Err(super::unavailable())
        }
    }
}

pub(crate) mod keys {
    use crate::Core;
    use crate::device::EdgeError;
    use mmate_domain::policy::problem::CoreError;
    use mmate_domain::server::{ConnectedApps, NewKey, PairApp, SessionRequest};

    #[allow(
        dead_code,
        reason = "stub mirrors the frozen remote-server API; no local-only caller"
    )]
    pub const BROWSER_LABEL: &str = "Browser";

    /// Pairing is disabled; no code is ever accepted.
    pub fn pair_code(_text: String) -> Option<String> {
        None
    }

    #[allow(
        dead_code,
        reason = "stub mirrors the frozen remote-server API; no local-only caller"
    )]
    pub(crate) fn refused(error: EdgeError) -> CoreError {
        error.into()
    }

    /// Mirrors the real module's variants exactly, so a caller written
    /// against either build compiles against both.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    #[allow(
        dead_code,
        reason = "stub mirrors the frozen remote-server API; no local-only caller"
    )]
    pub(crate) enum Delivered {
        Taken,
        Late,
    }

    impl Core {
        pub async fn connected_apps(&self, _flow: String) -> Result<ConnectedApps, CoreError> {
            Err(super::unavailable())
        }

        pub async fn link_phone(&self, _flow: String) -> Result<(), CoreError> {
            Err(super::unavailable())
        }

        pub async fn create_key(
            &self,
            _flow: String,
            _pair_code: Option<String>,
            _name: Option<String>,
        ) -> Result<NewKey, CoreError> {
            Err(super::unavailable())
        }

        pub async fn rename_key(
            &self,
            _flow: String,
            _id: String,
            _name: String,
        ) -> Result<(), CoreError> {
            Err(super::unavailable())
        }

        pub async fn pair_app(
            &self,
            _flow: String,
            _code: String,
        ) -> Result<Option<PairApp>, CoreError> {
            Err(super::unavailable())
        }

        pub async fn revoke_key(&self, _flow: String, _id: String) -> Result<(), CoreError> {
            Err(super::unavailable())
        }

        pub async fn move_keys(
            &self,
            _flow: String,
            _from: Option<String>,
        ) -> Result<u32, CoreError> {
            Err(super::unavailable())
        }

        pub async fn set_key_session(
            &self,
            _flow: String,
            _id: String,
            _session: bool,
        ) -> Result<(), CoreError> {
            Err(super::unavailable())
        }

        pub async fn pending_session_requests(
            &self,
            _flow: String,
        ) -> Result<Vec<SessionRequest>, CoreError> {
            Err(super::unavailable())
        }

        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) async fn answer_session_request(
            &self,
            _flow: &str,
            _request_id: &str,
        ) -> Result<(), CoreError> {
            Err(super::unavailable())
        }

        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) async fn answer_with(
            &self,
            _flow: &str,
            _request_id: &str,
            _session: Result<String, CoreError>,
        ) -> Result<Delivered, CoreError> {
            Err(super::unavailable())
        }
    }
}

pub(crate) mod plugins {}

pub(crate) mod regno {
    use crate::Core;
    use mmate_domain::policy::consent::{RegnoAnswer, RegnoAsk, RegnoSharing};
    use mmate_domain::policy::problem::CoreError;

    pub(crate) const FILE: &str = "regno_sharing.json";

    pub(crate) fn forget(core: &Core) {
        // An empty answers file, not no file: absence means an install
        // from before the question, whose held identity a server build
        // would migrate to Shared without asking (mirrors the real
        // module's `forget`).
        core.write_plain(FILE, &serde_json::json!({ "answers": {} }));
    }

    impl Core {
        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) async fn identity_shared(&self) -> bool {
            false
        }

        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) async fn regno_sharing_now(&self) -> RegnoSharing {
            RegnoSharing::Declined
        }

        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) async fn ask_regno(
            &self,
            _flow: &str,
            _regno: &str,
            _ask: RegnoAsk,
        ) -> RegnoSharing {
            RegnoSharing::Declined
        }

        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) async fn stop_sharing_after_delete(&self, _flow: &str) {}

        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) async fn regno_allowed(
            &self,
            _flow: &str,
            _regno: Option<&str>,
            _may_ask: bool,
        ) -> Result<(), CoreError> {
            Err(CoreError::RegnoNotShared)
        }

        pub async fn regno_sharing(&self, _flow: String) -> RegnoSharing {
            RegnoSharing::Declined
        }

        pub async fn ask_regno_sharing(
            &self,
            _flow: String,
            _ask: RegnoAsk,
        ) -> Result<RegnoSharing, CoreError> {
            Ok(RegnoSharing::Declined)
        }

        pub async fn set_regno_sharing(
            &self,
            _flow: String,
            answer: RegnoAnswer,
        ) -> Result<RegnoSharing, CoreError> {
            // Sharing can only ever be declined in a local-only build.
            // Stopping still sticks: the Declined answer is persisted and
            // the identity artifacts go, so a server build cannot revive
            // sharing from a held refresh token the student just revoked.
            if answer == RegnoAnswer::NotNow {
                // The file is written even when no regno is saved: leaving
                // it absent reads as an install from before the question,
                // whose held forwarding address a server build would
                // migrate to Shared over this stop.
                let mut stored = self
                    .read::<serde_json::Value>(FILE)
                    .filter(|value| value.get("answers").is_some_and(|a| a.is_object()))
                    .unwrap_or_else(|| serde_json::json!({ "answers": {} }));
                if let Some(regno) = self.saved_regno()
                    && let Some(answers) = stored
                        .get_mut("answers")
                        .and_then(serde_json::Value::as_object_mut)
                {
                    answers.insert(regno.to_ascii_uppercase(), serde_json::json!("declined"));
                }
                self.write_plain(FILE, &stored);
                self.forget_identity();
                self.unjoin_forwarding();
                // A server route chosen earlier goes back to Direct for
                // good, as in the real module: hops must not resume
                // through the server's proxy in a server build.
                super::route::reset_to_direct(self);
            }
            Ok(RegnoSharing::Declined)
        }
    }

    #[cfg(test)]
    pub(crate) mod tests {
        use crate::Core;

        pub(crate) fn shared(_core: &Core, _regno: &str) {}
    }
}

pub(crate) mod route {
    use std::sync::{Arc, MutexGuard, PoisonError};

    use page_client::client::{Hop, HopFuture, Transport};
    use serde::{Deserialize, Serialize};

    use crate::{Core, Shared};
    use mmate_domain::policy::problem::CoreError;
    use mmate_domain::policy::route_plan::{Route, RoutePlan, RouteStatus};

    pub(crate) const FILE: &str = "route.json";

    #[derive(Serialize, Deserialize)]
    struct Stored {
        route: Route,
    }

    #[derive(Default)]
    pub(crate) struct State {
        plan: RoutePlan,
    }

    impl Shared {
        fn routes(&self) -> MutexGuard<'_, State> {
            self.route.lock().unwrap_or_else(PoisonError::into_inner)
        }

        #[cfg(test)]
        pub(crate) fn set_proxy_for_test(&self, _url: &str, _now: i64) {}
    }

    /// Always Direct: a saved Proxy choice from an older build is ignored,
    /// and its URL and cached page bodies (another student's, possibly) go.
    pub(crate) fn load(core: &Core) {
        core.shared.routes().plan.choose(Route::Direct);
        core.remove_file("proxy.json");
        #[expect(
            clippy::let_underscore_must_use,
            reason = "best-effort leftover removal; the file may not exist"
        )]
        let _ = core
            .shared
            .fs
            .remove_file(&core.cache.join("proxy_http.json"));
    }

    pub(crate) fn forget(shared: &Shared) {
        shared.routes().plan.choose(Route::Direct);
    }

    /// Back to Direct for good, persisted, as the real module does when
    /// sharing stops: a saved Proxy choice must not resume in a server
    /// build, and the proxy's URL and cached bodies go with it.
    pub(crate) fn reset_to_direct(core: &Core) {
        core.write_plain(
            FILE,
            &Stored {
                route: Route::Direct,
            },
        );
        core.remove_file("proxy.json");
        #[expect(
            clippy::let_underscore_must_use,
            reason = "best-effort leftover removal; the file may not exist"
        )]
        let _ = core
            .shared
            .fs
            .remove_file(&core.cache.join("proxy_http.json"));
        forget(&core.shared);
    }

    impl Core {
        pub(crate) async fn ensure_proxy(&self, _flow: &str) {}

        pub fn route_status(&self, _flow: String) -> RouteStatus {
            self.shared.routes().plan.status(self.shared.unix_now())
        }

        pub fn set_route(&self, _flow: String, route: Route) -> Result<(), CoreError> {
            if route == Route::Proxy {
                return Err(CoreError::Other {
                    reason: "Data saver isn't available in this build.".into(),
                });
            }
            self.try_write(FILE, &Stored { route })?;
            self.shared.routes().plan.choose(Route::Direct);
            Ok(())
        }
    }

    /// Direct passthrough: hops go to ERP exactly as the inner transport sends them.
    pub(crate) struct Routed(
        pub(crate) Arc<dyn Transport>,
        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) Arc<Shared>,
    );

    impl std::fmt::Debug for Routed {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.debug_tuple("Routed").field(&self.0).finish()
        }
    }

    impl Transport for Routed {
        fn send(&self, hop: Hop) -> HopFuture<'_> {
            self.0.send(hop)
        }

        fn pause(
            &self,
            duration: std::time::Duration,
        ) -> std::pin::Pin<Box<dyn Future<Output = ()> + Send + '_>> {
            self.0.pause(duration)
        }
    }
}

pub(crate) mod server {
    use crate::Core;
    use mmate_domain::gmail::GmailGrant;
    use mmate_domain::policy::problem::CoreError;
    use mmate_domain::server::{
        MailPhone, ServerAccount, ServerDevice, ServerSignIn, VaultOptions,
    };

    #[allow(
        dead_code,
        reason = "stub mirrors the frozen remote-server API; no local-only caller"
    )]
    pub(crate) fn label(shared: &crate::Shared) -> &str {
        shared.label.as_deref().unwrap_or("mitaoemate")
    }

    #[allow(
        dead_code,
        reason = "stub mirrors the frozen remote-server API; no local-only caller"
    )]
    pub(crate) fn unexpected(_error: serde_json::Error) -> CoreError {
        super::unavailable()
    }

    impl Core {
        pub async fn server_account(&self, _flow: String) -> Result<ServerAccount, CoreError> {
            Err(super::unavailable())
        }

        pub async fn server_sign_ins(&self, _flow: String) -> Result<Vec<ServerSignIn>, CoreError> {
            Err(super::unavailable())
        }

        pub async fn server_device(&self, _flow: String) -> Result<ServerDevice, CoreError> {
            Err(super::unavailable())
        }

        pub async fn forwarding_phones(&self, _flow: String) -> Result<Vec<MailPhone>, CoreError> {
            Err(super::unavailable())
        }

        pub async fn remove_phone(&self, _flow: String, _id: String) -> Result<(), CoreError> {
            Err(super::unavailable())
        }

        pub async fn send_server_semester(&self, _flow: String) -> Result<(), CoreError> {
            // No server to tell: a no-op, like `semester_to_server`.
            Ok(())
        }

        pub async fn set_server_storage(
            &self,
            _flow: String,
            _enabled: bool,
        ) -> Result<(), CoreError> {
            Err(super::unavailable())
        }

        pub async fn set_vault_options(
            &self,
            _flow: String,
            _options: VaultOptions,
        ) -> Result<(), CoreError> {
            Err(super::unavailable())
        }

        /// The credential-custody call: a password (or Gmail grant) is never
        /// accepted for upload in a local-only build.
        pub async fn save_server_password(
            &self,
            _flow: String,
            _gmail: Option<GmailGrant>,
        ) -> Result<(), CoreError> {
            Err(super::unavailable())
        }

        pub async fn resend_server_password(
            &self,
            _flow: String,
            _gmail: Option<GmailGrant>,
        ) -> Result<bool, CoreError> {
            // Nothing is kept on a server, so nothing is resent.
            Ok(false)
        }

        pub async fn forget_server_password(&self, _flow: String) -> Result<(), CoreError> {
            // Nothing can be dropped from a server this build never talks
            // to: answering Ok would claim a saved password is gone when
            // a server build may still hold it.
            Err(super::unavailable())
        }

        /// Local sign-out always succeeds; the server identity artifacts go.
        pub async fn sign_out_of_server(
            &self,
            _flow: String,
            _everywhere: bool,
        ) -> Result<(), CoreError> {
            self.forget_identity();
            Ok(())
        }

        pub async fn delete_server_account(&self, _flow: String) -> Result<(), CoreError> {
            Err(super::unavailable())
        }

        pub async fn clear_server_sign_ins(&self, _flow: String) -> Result<bool, CoreError> {
            Ok(false)
        }

        pub async fn clear_server_session(&self, _flow: String) -> Result<(), CoreError> {
            // As `forget_server_password`: no false success, and no
            // identity forgotten as a side effect of a call that did
            // nothing on the server.
            Err(super::unavailable())
        }

        pub async fn remove_forwarding_phone(
            &self,
            _flow: String,
            _id: String,
        ) -> Result<(), CoreError> {
            Err(super::unavailable())
        }

        pub async fn delete_forwarding_everywhere(&self, _flow: String) -> Result<(), CoreError> {
            // The local address goes (queued to leave, so this device at
            // least comes off it in a server build), but "everywhere"
            // cannot happen from this build: say so instead of claiming
            // the server deleted it.
            self.queue_leave();
            self.forget_any_forwarding();
            Err(super::unavailable())
        }

        pub async fn delete_server_device(&self, _flow: String) -> Result<bool, CoreError> {
            Ok(false)
        }

        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) async fn semester_to_server(&self, _flow: &str) {}
    }
}

pub(crate) mod backup {
    use std::sync::Arc;

    use page_client::spec::PageSpec;
    use page_client::spec::Query;
    use serde::Serialize;
    use serde::de::DeserializeOwned;

    use crate::{Core, Shared, Slot};
    use mmate_domain::backup::BackupBackup;
    use mmate_domain::policy::problem::CoreError;

    pub(crate) const FILE: &str = "backup_session.sealed";

    pub(crate) enum SecondaryOutcome<T> {
        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        Served(T),
        UseErp,
        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        ErpNeedsRelogin {
            slot: Arc<Slot>,
            seen_logins: u64,
        },
        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        ErpFailed(CoreError),
    }

    #[derive(Default)]
    pub(crate) struct State;

    pub(crate) fn forget(_shared: &Shared) {}

    impl Core {
        pub fn backup_backup(&self) -> BackupBackup {
            BackupBackup::default()
        }

        pub async fn backup_connect(&self, _flow: String) -> Result<(), CoreError> {
            Err(super::unavailable())
        }

        pub async fn backup_submit_otp(
            &self,
            _flow: String,
            _code: String,
        ) -> Result<(), CoreError> {
            Err(super::unavailable())
        }

        pub async fn backup_resend_otp(&self, _flow: String) -> Result<(), CoreError> {
            Err(super::unavailable())
        }

        pub fn backup_cancel_otp(&self, _flow: String) {}

        pub async fn backup_set_enabled(
            &self,
            _flow: String,
            enabled: bool,
        ) -> Result<(), CoreError> {
            if enabled {
                Err(super::unavailable())
            } else {
                // The sealed link cannot be edited here, so disabling
                // removes it: answering Ok while leaving `enabled: true`
                // on disk would let the backup silently resume in a
                // server build. The shell already shows Disconnected.
                self.remove_file(FILE);
                self.push_backup();
                Ok(())
            }
        }

        pub async fn backup_disconnect(&self, _flow: String) {
            // The sealed link a server build left goes too: disconnecting
            // must not keep another build's API key on disk.
            self.remove_file(FILE);
            self.push_backup();
        }

        pub(crate) fn push_backup(&self) {
            self.events.shell.set_backup(BackupBackup::default());
        }

        pub(crate) fn push_backup_loaded(&self, _load: bool) {
            self.push_backup();
        }

        pub(crate) fn schedule_backup_warm(&self) {}

        #[allow(
            dead_code,
            reason = "stub mirrors the frozen remote-server API; no local-only caller"
        )]
        pub(crate) fn warm_backup(&self) {}

        pub(crate) fn clear_backup_cache(&self) {}

        pub(crate) fn erp_answered(&self) {}

        pub(crate) async fn backup_log_out(&self) {}

        pub(crate) async fn page_without_relogin<T: Serialize + DeserializeOwned + Send>(
            &self,
            _spec: &PageSpec<T>,
            _query: &Query<'_>,
            _save: Option<&str>,
        ) -> Result<SecondaryOutcome<T>, CoreError> {
            Ok(SecondaryOutcome::UseErp)
        }

        pub(crate) async fn backup_only<T: DeserializeOwned>(
            &self,
            _spec: &PageSpec<T>,
            _query: &Query<'_>,
            _save: Option<&str>,
        ) -> Result<Option<T>, CoreError> {
            Ok(None)
        }
    }
}
