//! Remote routes, server account, connected apps/keys, handover, forwarding, consent, regno
//! sharing, live watch, account proof and remote client config exports on [`Core`].
//!
//! Credential-custody exports (cookie/regno consent, session handover, connected-app
//! keys, server account/vault/password) compile only behind the off-by-default
//! `remote-server` feature (local-only default, RED-TEAM-2 P0-2), pending Kunal's
//! D1 delete-vs-freeze decision. Nothing here is deleted.

use std::sync::Arc;

use vmate_domain::client_config::ConfigPreviewKind;
use vmate_domain::forwarding::Forwarding;
#[cfg(feature = "remote-server")]
use vmate_domain::gmail::GmailGrant;
#[cfg(feature = "remote-server")]
use vmate_domain::policy::consent::{
    ConsentAnswer, CookieKind, RegnoAnswer, RegnoAsk, RegnoSharing,
};
#[cfg(feature = "remote-server")]
use vmate_domain::policy::handover_board::{HandoverEffect, HandoverEvent};
use vmate_domain::policy::problem::CoreError;
use vmate_domain::policy::route_plan::{Route, RouteStatus};
#[cfg(feature = "remote-server")]
use vmate_domain::server::{
    ConnectedApps, NewKey, PairApp, ServerAccount, SessionRequest, VaultOptions,
};
use vmate_domain::server::{LiveTopic, MailPhone, ProofConnectivity, ServerDevice, ServerSignIn};

#[cfg(feature = "remote-server")]
use crate::catch_async_or;
use crate::host::{self, LiveListener};
use crate::{Core, LiveWatch, catch_async_result, catch_async_unit, debuggable};

/// Actions on mail forwarding (local progress and edge mutations).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[boltffi::data]
pub enum ForwardingAction {
    SetUp,
    Check,
    MarkDone,
    OpenedConfirm,
    IgnoreConfirm,
    DismissHint,
    TurnOff,
    Keep,
    LeaveOld,
}

/// Mutations on an existing connected-app key.
#[cfg(feature = "remote-server")]
#[derive(Debug, Clone, PartialEq, Eq)]
#[boltffi::data]
pub enum KeyAction {
    Rename { id: String, name: String },
    Revoke { id: String },
    SetOutings { id: String, outings: bool },
    SetSession { id: String, session: bool },
}

/// Mutations on the student's server account, vault, phones and forwarding phones.
#[cfg(feature = "remote-server")]
#[derive(Debug, Clone, PartialEq, Eq)]
#[boltffi::data]
pub enum ServerAction {
    RemovePhone { id: String },
    SendSemester,
    SetStorage { enabled: bool },
    SetVaultOptions { options: VaultOptions },
    SavePassword { gmail: Option<GmailGrant> },
    ForgetPassword,
    DeleteAccount,
    ClearSession,
    RemoveForwardingPhone { id: String },
    DeleteForwardingEverywhere,
}

/// Actions on the optional VITian-AP backup session. `Debug` hides the OTP.
#[derive(Clone, PartialEq, Eq)]
#[boltffi::data]
pub enum VitianAction {
    Connect,
    SubmitOtp { code: String },
    ResendOtp,
    CancelOtp,
    SetEnabled { enabled: bool },
    Disconnect,
}

impl std::fmt::Debug for VitianAction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Connect => f.write_str("Connect"),
            Self::SubmitOtp { .. } => f
                .debug_struct("SubmitOtp")
                .field("code", &"[REDACTED]")
                .finish(),
            Self::ResendOtp => f.write_str("ResendOtp"),
            Self::CancelOtp => f.write_str("CancelOtp"),
            Self::SetEnabled { enabled } => f
                .debug_struct("SetEnabled")
                .field("enabled", enabled)
                .finish(),
            Self::Disconnect => f.write_str("Disconnect"),
        }
    }
}

#[boltffi::export]
impl Core {
    // --- Identity, Live Watch & Proof ---

    pub async fn set_push_token(&self, flow: String, token: String) -> Result<(), CoreError> {
        catch_async_result(self.0.set_push_token(flow, token)).await
    }

    pub async fn wait_server_identity(&self, flow: String) {
        catch_async_unit(self.0.wait_server_identity(flow)).await;
    }

    pub async fn live_watch(
        &self,
        flow: String,
        topic: LiveTopic,
        listener: Arc<dyn LiveListener>,
    ) -> Result<LiveWatch, CoreError> {
        catch_async_result(async move {
            let watch = self
                .0
                .clone()
                .live_watch(flow, topic, host::live_listener(listener))
                .await?;
            Ok(LiveWatch(watch))
        })
        .await
    }

    pub fn live_changes(&self, flow: String, topic: LiveTopic) -> u32 {
        self.0.live_changes(flow, topic)
    }

    pub async fn prove_in_background(
        &self,
        flow: String,
        network: ProofConnectivity,
    ) -> Result<bool, CoreError> {
        catch_async_result(self.0.clone().prove_in_background(flow, network)).await
    }

    pub async fn retry_access_check(&self, flow: String) {
        catch_async_unit(self.0.clone().retry_access_check(flow)).await;
    }

    // --- Remote client config (notices, kill-switches, version policy) ---

    /// "Check again" on a paused banner.
    pub async fn refresh_client_config(&self, flow: String) {
        catch_async_unit(self.0.clone().refresh_client_config(flow)).await;
    }

    /// For `BackgroundSync`: at most one short `GET /v1/config` per cooldown.
    pub async fn sync_client_config_background(&self, flow: String) {
        catch_async_unit(self.0.sync_client_config_if_stale(flow)).await;
    }

    pub fn dismiss_notice(&self, flow: String, notice_id: String, revision: u32) {
        self.0.dismiss_notice(flow, notice_id, revision);
    }

    /// Developer preview of a config state, enforced like the real config
    /// (a previewed force-update or login pause really gates the app), so a
    /// non-`Off` preview is debuggable-only at the bindings too — the core
    /// does not gate this one. `Off` always lands: clearing a preview must
    /// never be refused.
    pub fn set_config_preview(&self, flow: String, preview: ConfigPreviewKind) {
        if preview != ConfigPreviewKind::Off && !debuggable() {
            return;
        }
        self.0.set_config_preview(flow, preview);
    }

    // --- Consent & Routes ---

    #[cfg(feature = "remote-server")]
    pub fn consent_answer(&self, flow: String, id: u64, answer: ConsentAnswer) {
        self.0.consent_answer(flow, id, answer);
    }

    #[cfg(feature = "remote-server")]
    pub fn cookie_consent_remembered(&self, flow: String) -> Vec<CookieKind> {
        self.0.cookie_consent_remembered(flow)
    }

    #[cfg(feature = "remote-server")]
    pub fn set_cookie_consent(
        &self,
        flow: String,
        kind: CookieKind,
        remembered: bool,
    ) -> Result<(), CoreError> {
        if remembered {
            self.0.remember_cookie_consent(flow, kind)
        } else {
            self.0.forget_cookie_consent(flow, kind)
        }
    }

    pub fn route_status(&self, flow: String) -> RouteStatus {
        self.0.route_status(flow)
    }

    pub fn set_route(&self, flow: String, route: Route) -> Result<(), CoreError> {
        self.0.set_route(flow, route)
    }

    // --- Forwarding ---

    pub async fn forwarding_action(
        &self,
        flow: String,
        action: ForwardingAction,
    ) -> Result<Forwarding, CoreError> {
        catch_async_result(async move {
            match action {
                ForwardingAction::SetUp => self.0.set_up_forwarding(flow).await,
                ForwardingAction::Check => self.0.check_forwarding(flow).await,
                ForwardingAction::MarkDone => Ok(self.0.mark_forwarding_done(flow)),
                ForwardingAction::OpenedConfirm => Ok(self.0.opened_forwarding_confirm(flow)),
                ForwardingAction::IgnoreConfirm => Ok(self.0.ignore_forwarding_confirm(flow)),
                ForwardingAction::DismissHint => Ok(self.0.dismiss_forwarding_hint(flow)),
                ForwardingAction::TurnOff => {
                    self.0.turn_off_forwarding(flow.clone()).await?;
                    Ok(self.0.forwarding_status(flow))
                }
                ForwardingAction::Keep => {
                    self.0.keep_forwarding(flow.clone()).await?;
                    Ok(self.0.forwarding_status(flow))
                }
                ForwardingAction::LeaveOld => {
                    self.0.leave_old_forwarding(flow.clone()).await?;
                    Ok(self.0.forwarding_status(flow))
                }
            }
        })
        .await
    }

    // --- Handover & Connected Apps / Keys ---

    #[cfg(feature = "remote-server")]
    pub fn handover(&self, flow: String, event: HandoverEvent) -> Vec<HandoverEffect> {
        self.0.handover(flow, event)
    }

    #[cfg(feature = "remote-server")]
    pub async fn answer_handover(
        &self,
        flow: String,
        request_id: String,
        attempt: u64,
        limit_secs: u32,
    ) -> Result<(), CoreError> {
        catch_async_result(
            self.0
                .answer_handover(flow, request_id, attempt, limit_secs),
        )
        .await
    }

    #[cfg(feature = "remote-server")]
    pub async fn connected_apps(&self, flow: String) -> Result<ConnectedApps, CoreError> {
        catch_async_result(self.0.connected_apps(flow)).await
    }

    #[cfg(feature = "remote-server")]
    pub async fn link_phone(&self, flow: String) -> Result<(), CoreError> {
        catch_async_result(self.0.link_phone(flow)).await
    }

    #[cfg(feature = "remote-server")]
    pub async fn create_key(
        &self,
        flow: String,
        outings: bool,
        pair_code: Option<String>,
        name: Option<String>,
    ) -> Result<NewKey, CoreError> {
        catch_async_result(self.0.create_key(flow, outings, pair_code, name)).await
    }

    #[cfg(feature = "remote-server")]
    pub async fn pair_app(&self, flow: String, code: String) -> Result<Option<PairApp>, CoreError> {
        catch_async_result(self.0.pair_app(flow, code)).await
    }

    #[cfg(feature = "remote-server")]
    pub async fn move_keys(&self, flow: String, from: Option<String>) -> Result<u32, CoreError> {
        catch_async_result(self.0.move_keys(flow, from)).await
    }

    #[cfg(feature = "remote-server")]
    pub async fn key_action(&self, flow: String, action: KeyAction) -> Result<(), CoreError> {
        catch_async_result(async move {
            match action {
                KeyAction::Rename { id, name } => self.0.rename_key(flow, id, name).await,
                KeyAction::Revoke { id } => self.0.revoke_key(flow, id).await,
                KeyAction::SetOutings { id, outings } => {
                    self.0.set_key_outings(flow, id, outings).await
                }
                KeyAction::SetSession { id, session } => {
                    self.0.set_key_session(flow, id, session).await
                }
            }
        })
        .await
    }

    #[cfg(feature = "remote-server")]
    pub async fn pending_session_requests(
        &self,
        flow: String,
    ) -> Result<Vec<SessionRequest>, CoreError> {
        catch_async_result(self.0.pending_session_requests(flow)).await
    }

    // --- Regno Sharing & Server Account ---

    #[cfg(feature = "remote-server")]
    pub async fn regno_sharing(&self, flow: String) -> RegnoSharing {
        catch_async_or(self.0.regno_sharing(flow), |_| RegnoSharing::Declined).await
    }

    #[cfg(feature = "remote-server")]
    pub async fn ask_regno_sharing(
        &self,
        flow: String,
        ask: RegnoAsk,
    ) -> Result<RegnoSharing, CoreError> {
        catch_async_result(self.0.ask_regno_sharing(flow, ask)).await
    }

    #[cfg(feature = "remote-server")]
    pub async fn set_regno_sharing(
        &self,
        flow: String,
        answer: RegnoAnswer,
    ) -> Result<RegnoSharing, CoreError> {
        catch_async_result(self.0.set_regno_sharing(flow, answer)).await
    }

    #[cfg(feature = "remote-server")]
    pub async fn server_account(&self, flow: String) -> Result<ServerAccount, CoreError> {
        catch_async_result(self.0.server_account(flow)).await
    }

    pub async fn server_sign_ins(&self, flow: String) -> Result<Vec<ServerSignIn>, CoreError> {
        catch_async_result(self.0.server_sign_ins(flow)).await
    }

    pub async fn server_device(&self, flow: String) -> Result<ServerDevice, CoreError> {
        catch_async_result(self.0.server_device(flow)).await
    }

    pub async fn forwarding_phones(&self, flow: String) -> Result<Vec<MailPhone>, CoreError> {
        catch_async_result(self.0.forwarding_phones(flow)).await
    }

    #[cfg(feature = "remote-server")]
    pub async fn server_action(&self, flow: String, action: ServerAction) -> Result<(), CoreError> {
        catch_async_result(async move {
            match action {
                ServerAction::RemovePhone { id } => self.0.remove_phone(flow, id).await,
                ServerAction::SendSemester => self.0.send_server_semester(flow).await,
                ServerAction::SetStorage { enabled } => {
                    self.0.set_server_storage(flow, enabled).await
                }
                ServerAction::SetVaultOptions { options } => {
                    self.0.set_vault_options(flow, options).await
                }
                ServerAction::SavePassword { gmail } => {
                    self.0.save_server_password(flow, gmail).await
                }
                ServerAction::ForgetPassword => self.0.forget_server_password(flow).await,
                ServerAction::DeleteAccount => self.0.delete_server_account(flow).await,
                ServerAction::ClearSession => self.0.clear_server_session(flow).await,
                ServerAction::RemoveForwardingPhone { id } => {
                    self.0.remove_forwarding_phone(flow, id).await
                }
                ServerAction::DeleteForwardingEverywhere => {
                    self.0.delete_forwarding_everywhere(flow).await
                }
            }
        })
        .await
    }

    #[cfg(feature = "remote-server")]
    pub async fn resend_server_password(
        &self,
        flow: String,
        gmail: Option<GmailGrant>,
    ) -> Result<bool, CoreError> {
        catch_async_result(self.0.resend_server_password(flow, gmail)).await
    }

    pub async fn clear_server_sign_ins(&self, flow: String) -> Result<bool, CoreError> {
        catch_async_result(self.0.clear_server_sign_ins(flow)).await
    }

    pub async fn delete_server_device(&self, flow: String) -> Result<bool, CoreError> {
        catch_async_result(self.0.delete_server_device(flow)).await
    }

    // --- VITian Backup ---

    pub async fn vitian_action(&self, flow: String, action: VitianAction) -> Result<(), CoreError> {
        catch_async_result(async move {
            match action {
                VitianAction::Connect => self.0.vitian_connect(flow).await,
                VitianAction::SubmitOtp { code } => self.0.vitian_submit_otp(flow, code).await,
                VitianAction::ResendOtp => self.0.vitian_resend_otp(flow).await,
                VitianAction::CancelOtp => {
                    self.0.vitian_cancel_otp(flow);
                    Ok(())
                }
                VitianAction::SetEnabled { enabled } => {
                    self.0.vitian_set_enabled(flow, enabled).await
                }
                VitianAction::Disconnect => {
                    self.0.vitian_disconnect(flow).await;
                    Ok(())
                }
            }
        })
        .await
    }
}
