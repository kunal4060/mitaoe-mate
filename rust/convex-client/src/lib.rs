//! A Convex sync client on a caller-supplied WebSocket, with no async runtime: `base_client`
//! is the sync state machine and `client` drives it from the socket's callbacks and one timer
//! thread.

#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::indexing_slicing,
        clippy::string_slice,
        clippy::panic
    )
)]

mod base_client;
mod client;
mod socket;
pub mod value;
pub mod wire;

#[cfg(test)]
mod tests;

pub use client::{CallError, ConvexClient, Served, SubscriptionId};
pub use socket::{ConvexNetwork, ConvexSocket, ConvexSocketListener};

/// A bounded prefix of server/socket text for a log line: control and bidi
/// format characters become spaces, so the text cannot forge extra log
/// lines or reorder what a reader sees.
pub(crate) fn sanitize_for_log(text: &str, max_chars: usize) -> String {
    text.chars()
        .take(max_chars)
        .map(|c| {
            if c.is_control()
                || matches!(
                    c,
                    // U+2028/U+2029 are not `char::is_control`, yet they
                    // break log lines in viewers that honour them; the
                    // bidi marks reorder text like the embedding controls;
                    // the zero-width, word-joiner, soft-hyphen, variation
                    // selector and tag characters hide text outright.
                    '\u{00ad}'
                        | '\u{034f}'
                        | '\u{061c}'
                        | '\u{115f}'..='\u{1160}'
                        | '\u{17b4}'..='\u{17b5}'
                        | '\u{180e}'
                        | '\u{200b}'..='\u{200f}'
                        | '\u{2028}'..='\u{202e}'
                        | '\u{2060}'..='\u{2064}'
                        | '\u{2066}'..='\u{206f}'
                        | '\u{3164}'
                        | '\u{fe00}'..='\u{fe0f}'
                        | '\u{feff}'
                        | '\u{ffa0}'
                        | '\u{fff9}'..='\u{fffb}'
                        | '\u{1bca0}'..='\u{1bca3}'
                        | '\u{1d173}'..='\u{1d17a}'
                        | '\u{e0000}'..='\u{e0001}'
                        | '\u{e0020}'..='\u{e007f}'
                        | '\u{e0100}'..='\u{e01ef}'
                )
            {
                ' '
            } else {
                c
            }
        })
        .collect()
}
