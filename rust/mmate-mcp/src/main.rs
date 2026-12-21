//! `mmate-mcp` binary: stdio MCP server over the mock core.
//!
//! Usage: `mmate-mcp [--demo]`
//!
//! Without `--demo` the consent gate denies every tool call (there is
//! no real core or student consent behind this skeleton yet). With
//! `--demo`, clients may read the invented, labelled demo data. Logs go
//! to stderr only; stdout is the JSON-RPC channel and nothing else may
//! be written to it.

#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]
#![expect(
    clippy::print_stderr,
    reason = "a stdio MCP binary: stdout is the JSON-RPC channel, so usage and mode lines go to stderr"
)]

use std::io::{self, BufReader};
use std::process::ExitCode;

use mmate_mcp::{ConsentGate, MockCore, Server};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let demo = match args.as_slice() {
        [] => false,
        [flag] if flag == "--demo" => true,
        _ => {
            eprintln!("usage: mmate-mcp [--demo]");
            return ExitCode::from(2);
        }
    };
    let consent = if demo {
        eprintln!("mmate-mcp: demo mode — serving invented mock data, not ERP data");
        ConsentGate::demo_allow_all()
    } else {
        eprintln!("mmate-mcp: no real core wired; consent gate denies all tool calls");
        ConsentGate::deny_all()
    };
    let mut server = Server::new(MockCore, consent);
    let stdin = io::stdin();
    let stdout = io::stdout();
    match server.serve_stdio(BufReader::new(stdin.lock()), stdout.lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("mmate-mcp: stdio error: {error}");
            ExitCode::FAILURE
        }
    }
}
