//! `mmate-mcp` binary: stdio MCP server over the mock core.
//!
//! Usage: `mmate-mcp [--demo | --help]`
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

use std::io::{self, BufReader, Write};
use std::process::ExitCode;

use mmate_mcp::{ConsentGate, MockCore, Server};

/// Best-effort stderr line. `eprintln!` panics when stderr is closed
/// or broken, so a host that went away (or never opened stderr) could
/// crash the binary before it served anything — a log line must never
/// be fatal to a stdio server whose real channel is stdout.
fn log_line(message: &str) {
    drop(writeln!(io::stderr(), "{message}"));
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Serve,
    Demo,
    Help,
}

/// Exact-shape argument parsing, split out of `main` so it is unit
/// tested: this match is the only thing standing between a stray
/// flag and demo allow-all, so `--demo` with anything beside it (or
/// repeated) must be a usage error, never demo mode.
fn parse_args(args: &[std::ffi::OsString]) -> Result<Mode, ()> {
    match args {
        [] => Ok(Mode::Serve),
        [flag] if flag.as_os_str() == "--demo" => Ok(Mode::Demo),
        [flag] if flag.as_os_str() == "--help" || flag.as_os_str() == "-h" => Ok(Mode::Help),
        _ => Err(()),
    }
}

fn main() -> ExitCode {
    // args_os, not args: `std::env::args` panics on a non-UTF-8
    // argument, so one stray byte on the command line crashed the
    // binary instead of printing usage.
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let demo = match parse_args(&args) {
        Ok(Mode::Serve) => false,
        Ok(Mode::Demo) => true,
        Ok(Mode::Help) => {
            log_line("usage: mmate-mcp [--demo | --help]");
            return ExitCode::SUCCESS;
        }
        Err(()) => {
            log_line("usage: mmate-mcp [--demo | --help]");
            return ExitCode::from(2);
        }
    };
    let consent = if demo {
        log_line("mmate-mcp: demo mode — serving invented mock data, not ERP data");
        ConsentGate::demo_allow_all()
    } else {
        log_line("mmate-mcp: no real core wired; consent gate denies all tool calls");
        ConsentGate::deny_all()
    };
    let mut server = Server::new(MockCore, consent);
    let stdin = io::stdin();
    let stdout = io::stdout();
    match server.serve_stdio(BufReader::new(stdin.lock()), stdout.lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            log_line(&format!("mmate-mcp: stdio error: {error}"));
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(raw: &[&str]) -> Vec<std::ffi::OsString> {
        raw.iter().map(std::ffi::OsString::from).collect()
    }

    #[test]
    fn only_the_exact_demo_flag_enables_demo() {
        assert_eq!(parse_args(&args(&[])), Ok(Mode::Serve));
        assert_eq!(parse_args(&args(&["--demo"])), Ok(Mode::Demo));
        assert_eq!(parse_args(&args(&["--help"])), Ok(Mode::Help));
        assert_eq!(parse_args(&args(&["-h"])), Ok(Mode::Help));
        // Anything beside, repeated, abbreviated or misspelled is a
        // usage error — in particular it must never fall through to
        // demo allow-all.
        for bad in [
            &["--demo", "extra"][..],
            &["extra", "--demo"][..],
            &["--demo", "--demo"][..],
            &["--help", "--demo"][..],
            &["--dem"][..],
            &["-demo"][..],
            &["--DEMO"][..],
            &["--demo=true"][..],
            &[""][..],
        ] {
            assert_eq!(parse_args(&args(bad)), Err(()), "{bad:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_argument_is_a_usage_error_not_a_panic() {
        use std::os::unix::ffi::OsStringExt;
        let bad = vec![std::ffi::OsString::from_vec(vec![0xff, 0xfe])];
        assert_eq!(parse_args(&bad), Err(()));
    }
}
