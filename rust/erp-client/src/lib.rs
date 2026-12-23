//! MITAOE MasterSoft ERP transport client: the session dance
//! `erp-proto` describes, performed over a transport seam.
//!
//! Written clean for MasterSoft (PLAN §2c: `page-client` →
//! `erp-client`, transport shape inspired, auth written for
//! manual-captcha MasterSoft). What it does:
//!
//! - **Login page + captcha fetch**: GET the login page (same-host
//!   redirects followed manually, cookies collected per hop),
//!   discover the form as served — field names, hidden tokens,
//!   action, captcha image — and fetch the captcha image under
//!   its 512 KiB cap. No field name is hardcoded: request
//!   mechanics are still [O] (docs/ERP-MECHANICS.md §1.4), so the
//!   page itself is the source of truth, and an unreadable form
//!   is drift, never a guess.
//! - **Captcha**: manual entry is the base case; the auto-solver
//!   pre-fill wiring (`erp_proto::login_flow`) runs first on each
//!   challenge and declines until calibrated, so today every
//!   challenge lands on manual entry. The solver never submits.
//! - **One permit = one POST**: submission goes through
//!   `erp_proto::auth::AttemptGate` via `LoginFlow` —
//!   user-initiated only, one in flight, cooldown/lockout aware,
//!   outcome recorded by value exactly once, never-sent vs
//!   sent-outcome-unknown distinguished. No silent re-login, no
//!   credential replay, ever.
//! - **Host-pinned cookie jar**: only `mitaoe.mastersofterp.in`
//!   cookies are stored or served; parent-domain/sibling-tenant
//!   cookies are rejected (MasterSoft is multi-tenant). The host
//!   seals the exported jar at rest.
//! - **Menu-label navigation**: post-login hrefs are
//!   session-encrypted, so pages resolve by visible label through
//!   an in-memory [`MenuMap`] that is never persisted or logged.
//!   Excluded payment labels never enter the map and refuse by
//!   type — no payment page is ever navigated (Kunal's decision;
//!   fees are read-only display).
//! - **Registration writes** ([`registration`]): elective/course
//!   registration behind the strictest gate — served form
//!   verbatim, already-registered offers no submit, mandatory
//!   confirmation summary, one confirmation = one POST, unknown
//!   outcome never retries and warns loudly. Payment refused.
//! - **Page fetch by `PageSpec`** and **expiry detection**
//!   (login-form bounce / 401 / 403 → `SessionExpired`, menu map
//!   discarded, caches untouched).
//! - **OD Apply submit** ([`od_apply`]): the one user-confirmed
//!   write. The form was captured 22 Dec 2026
//!   (docs/WRITE-FORM-CAPTURE-22DEC.md: Session preset, OD/Leave
//!   Type, OD Leave Type, OD Event with empty options, From/To
//!   Date `dd/mm/yyyy`, Reason, optional Upload Document,
//!   Submit/Cancel) and is still discovered as served — no field
//!   name or option value is hardcoded — values map only onto
//!   discovered fields, an unknown required field (OD Event
//!   serving no options, as captured) blocks submission loudly,
//!   one confirmation = one POST through
//!   [`od_apply::OdSubmitGate`], unknown success wording =
//!   unknown outcome with no auto-retry, attachments capped by
//!   size/type. Payment is never involved.
//! - **Menu-visibility gating** ([`write::WRITE_REGISTRY`]): a
//!   write action is offered only when this account's discovered
//!   menu actually carries it — the 22 Dec account's menu lacked
//!   Hostel Leave Apply, Assignment Upload, Apply for Bonafide
//!   Certificate and Student Elective Registration, so those stay
//!   hidden there, never an assumed form. Feedback Submission is
//!   half-captured and Student Course Registration / Grievance
//!   served a blank body: both stay pending, with the reason.
//! - **Write actions** ([`write`]): bonafide, document upload,
//!   scholarship (apply + registration) and branch change as
//!   real submits — form discovered as served, one confirmation
//!   = one POST, unknown outcome never retried, demo disabled.
//!   `Apply for Exam Fees` is payment-adjacent: excluded and
//!   flagged, never a write action (payment never happens).
//!
//! The transport is a seam ([`Transport`]): reqwest for
//! desktop/MCP/tests (feature `reqwest`), the phone's
//! `HttpURLConnection` (default) / opt-in `HttpEngine`/Cronet (API 34+)
//! through FFI, a scripted mock in tests (feature
//! `test-util`). Nothing here logs; passwords, cookies, captcha
//! answers and discovered hrefs never appear in `Debug` or error
//! text. The origin pin is by construction: only the ERP origin
//! or a loopback mock origin can exist ([`Origin::parse`]).
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::indexing_slicing,
        clippy::panic,
        clippy::string_slice
    )
)]

pub mod assignment_upload;
pub mod client;
pub mod cookies;
pub mod feedback_write;
/// Grievance filing (write): served-form discovery, validation,
/// one-confirmation-one-POST gate, demo submit disabled. Payment
/// is never built; see docs/GRIEVANCE-WRITE-CAPTURE.md.
pub mod grievance;
/// Hostel Leave Apply write action: served-form discovery
/// verbatim, printed date formats, one confirmation = one POST,
/// unknown outcome never retried, demo submit disabled. Payment
/// / hostel-fees pages never; see docs/HOSTEL-LEAVE-WRITE.md.
pub mod hostel_leave;
mod html;
/// Improvement Exam Registration write action: form discovery
/// verbatim, payment-shaped ⇒ refuse + flag (never a payment
/// page), mandatory confirmation summary, one confirmation =
/// one POST, unknown outcome never retried.
pub mod improvement_exam;
pub mod login;
pub mod menu;
#[cfg(feature = "test-util")]
pub mod mock;
pub mod od_apply;
pub mod registration;
#[cfg(feature = "reqwest")]
mod reqwest_transport;
pub mod transport;
pub mod url;
pub mod write;

pub use client::{
    ChallengeFetch, ClientError, ErpClient, ErpClientConfig, LoginChallenge, LoginCredentials,
    ProfilePhoto, SessionState,
};
pub use cookies::{CookieJar, PersistedJar};
pub use grievance::{
    Attachment, ConfirmationSummary, FieldKind, FieldOption, FieldRole, GrievanceDraft,
    GrievanceField, GrievanceForm, GrievanceFormSchema, GrievanceSubmission, GrievanceUiModel,
    PreparedGrievance, SchemaField, SubmissionMode, SubmitOutcome, SubmitRefusal, UnknownReason,
    discover_grievance_form, prepare as prepare_grievance,
};
pub use improvement_exam::{
    ImprovementConfirmation, ImprovementConfirmationSummary, ImprovementExamFetch,
    ImprovementExamFormView, ImprovementField, ImprovementFieldKind, ImprovementOption,
    ImprovementSelection, ImprovementSubmitOutcome, ImprovementSummaryLine, PAYMENT_GUIDANCE,
    PaymentFlag, PaymentSignal, PreparedImprovementExam,
};
pub use login::{LoginForm, LoginOutcome};
pub use menu::{MenuMap, discover_row_href};
pub use od_apply::{
    MAX_OD_ATTACHMENT_BYTES, OD_ATTACHMENT_EXTENSIONS, OdApplyError, OdApplyForm, OdApplyOutcome,
    OdAttachment, OdFieldKind, OdFieldOption, OdFieldValue, OdFormField, OdFormSchema,
    OdGateRefusal, OdRejection, OdSubmission, OdSubmitGate, OdUnknownReason, OdValidationError,
};
pub use registration::{
    RegistrationAttempt, RegistrationConfirmationSummary, RegistrationForm, RegistrationKind,
    RegistrationOutcome, RegistrationRefusal, RegistrationState, SuccessMarkers,
    UNKNOWN_OUTCOME_WARNING, discover_registration_form,
};
#[cfg(feature = "reqwest")]
pub use reqwest_transport::ReqwestTransport;
pub use transport::{Transport, TransportError, TransportErrorKind};
pub use url::Origin;
