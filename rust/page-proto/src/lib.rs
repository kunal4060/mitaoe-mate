//! ERP without I/O: HTML parsers, the typed data they return, validated
//! inputs, errors, and the [`http`] request/response shapes a transport
//! carries. No async runtime, networking or TLS; the app (Kotlin, Android
//! HttpURLConnection/HttpEngine) and the server (reqwest) each bring their own
//! transport.
//!
//! Nothing here logs. Cookies, passwords, OTPs and CSRF tokens never appear
//! in a `Debug` output.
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

pub mod captcha;
pub mod course_pages;
pub mod dates;
pub mod error;
pub mod gmail;
pub mod http;
pub mod inputs;
pub mod login;
pub mod machine;
pub mod otp;
pub mod outing;
pub mod pages;
pub mod parser;
pub mod spec;
pub mod types;

pub use error::{ErpError, ErpResult};

/// Canonical course component kind across ERP's short codes (`ETH`, `ELA`, `LO`, `EPJ`, `PJT`,
/// `TH`) and display names (`Embedded Theory`, `Embedded Lab`, `Lab Only`, `Embedded Project`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CourseTypeKind {
    Theory,
    Lab,
    Project,
}

/// Classifies a ERP course type string into [`CourseTypeKind`].
pub fn classify_course_type(raw: &str) -> CourseTypeKind {
    let upper = raw.trim().to_ascii_uppercase();
    // Whole words/codes only: a substring match would call "Collaborative"
    // a lab (it contains LAB) and anything ending in LA (e.g. "MLA") one too.
    let word = |wanted: &str| {
        upper
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|token| token == wanted)
    };
    if matches!(upper.as_str(), "EPJ" | "PJT") || word("PROJECT") {
        CourseTypeKind::Project
    } else if matches!(upper.as_str(), "ELA" | "LO") || word("LAB") || word("LABORATORY") {
        CourseTypeKind::Lab
    } else {
        CourseTypeKind::Theory
    }
}

/// Student-facing label for a ERP course type code (`ETH` → `"Theory"`, `ELA` → `"Lab"`,
/// `EPJ` → `"Project"`, `SS` → `"Soft skills"`, else trimmed raw text).
pub fn course_type_label(raw: &str) -> String {
    match raw.trim().to_ascii_uppercase().as_str() {
        "TH" | "ETH" => "Theory".to_string(),
        "LO" | "ELA" => "Lab".to_string(),
        "EPJ" | "PJT" => "Project".to_string(),
        "SS" => "Soft skills".to_string(),
        _ => raw.trim().to_string(),
    }
}

/// ERP's hostname.
pub const ERP_HOST: &str = "erp.mitaoe.ac.in";

/// ERP's origin, without a trailing slash.
pub const ERP_ORIGIN: &str = "https://erp.mitaoe.ac.in";

/// The address ERP's OTP mails come from.
pub const ERP_OTP_SENDER: &str = "noreply.sdc@mitaoe.ac.in";

/// Intermediate CA ERP sometimes fails to send in its chain.
pub const VITAP_INTERMEDIATE_CA_PEM: &str = include_str!("../assets/sectigo_dv_r36.pem");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn course_types_classify_by_whole_words() {
        assert_eq!(classify_course_type("ELA"), CourseTypeKind::Lab);
        assert_eq!(classify_course_type("Embedded Lab"), CourseTypeKind::Lab);
        assert_eq!(classify_course_type("Lab Only"), CourseTypeKind::Lab);
        assert_eq!(classify_course_type("EPJ"), CourseTypeKind::Project);
        assert_eq!(
            classify_course_type("Embedded Project"),
            CourseTypeKind::Project
        );
        assert_eq!(classify_course_type("ETH"), CourseTypeKind::Theory);
        // Substrings are not types: Collaborative contains LAB, MLA ends LA.
        assert_eq!(
            classify_course_type("Collaborative Learning"),
            CourseTypeKind::Theory
        );
        assert_eq!(classify_course_type("MLA"), CourseTypeKind::Theory);
    }
}
