use serde::Serialize;

/// Every failure the public-web data layer can report.
///
/// Variants are part of the app-facing API (mirrored by the FFI layer when
/// this crate joins the workspace), so add new variants rather than
/// reshaping existing ones. Payloads must never carry a credential —
/// nothing in this crate ever sees one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
pub enum PublicError {
    /// The transport could not reach the public source (offline, DNS, TLS).
    #[error("Network connection error")]
    NetworkError,
    /// The public source answered with a server-side failure; carries a
    /// user-safe note.
    #[error("Public source error: {0}")]
    SourceError(String),
    /// The body did not match any layout the parser knows. `feed` is the
    /// feed name (`calendar`, `exam-timetable`, …); `detail` says what was
    /// missing. This is the "source layout changed" signal — never parse
    /// empty silently.
    #[error("Couldn't read the {feed} feed: {detail}")]
    UnrecognisedLayout { feed: String, detail: String },
    /// A feed arrived without the source + date stamp PLAN.md §3b requires
    /// on every public-web surface. Undated public data is not shown.
    #[error("The {feed} feed has no source/date stamp: {detail}")]
    MissingSourceStamp { feed: String, detail: String },
    /// Parsed data failed a guard (fee components do not sum to the stated
    /// total, a study link has no credit note, …). The feed is refused
    /// rather than shown wrong.
    #[error("The {feed} feed failed validation: {detail}")]
    Validation { feed: String, detail: String },
    /// A caller argument was missing or malformed (unknown fee category,
    /// bad academic-year label, …). Raised before any network use.
    #[error("Invalid argument: {0}")]
    InvalidArgument(String),
    #[error("{0}")]
    ConfigurationError(String),
}

pub type PublicResult<T> = Result<T, PublicError>;

impl PublicError {
    /// Convenience constructor for parser layout failures.
    pub fn layout(feed: &str, detail: impl Into<String>) -> Self {
        PublicError::UnrecognisedLayout {
            feed: feed.to_string(),
            detail: detail.into(),
        }
    }

    /// Convenience constructor for missing source/date stamps.
    pub fn missing_stamp(feed: &str, detail: impl Into<String>) -> Self {
        PublicError::MissingSourceStamp {
            feed: feed.to_string(),
            detail: detail.into(),
        }
    }

    /// Convenience constructor for guard/validation failures.
    pub fn validation(feed: &str, detail: impl Into<String>) -> Self {
        PublicError::Validation {
            feed: feed.to_string(),
            detail: detail.into(),
        }
    }
}
