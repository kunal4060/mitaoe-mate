//! `mmate-mcp` binary: stdio MCP server over the cache core or the
//! mock core.
//!
//! Usage:
//!
//! ```text
//! mmate-mcp --cache-dir <data-dir> [--session <label> --semester <label>]
//!           [--allow-client <name>]... [--demo-namespace]
//! mmate-mcp [--demo | --help]
//! ```
//!
//! `--cache-dir` serves the real, read-only cache core over the
//! `erp_bridge` envelope files under `<data-dir>/erp-pages/real/`
//! (or `demo/` with `--demo-namespace`, disclosed as demo mode).
//! `--session`/`--semester` name the current term for term-scoped
//! pages — labels only, never credentials; without them those pages
//! honestly report `cache_unavailable` while global pages still
//! read. Consent is deny-by-default: each `--allow-client <name>`
//! grants that named local client read consent (the student naming
//! it at launch, on their own machine, is the grant act); with none,
//! every tool call is refused. `--demo` serves invented, labelled
//! mock data with demo consent. With no arguments the consent gate
//! denies everything — the safe default. Logs go to stderr only;
//! stdout is the JSON-RPC channel and nothing else may be written
//! to it. No network, no login, no credentials, no hosting (gate
//! D3, undecided).

#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

use std::io::{self, BufReader, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use mmate_mcp::{CacheCore, CacheNamespace, ConsentGate, CoreData, MockCore, Scope, Server};

const USAGE: &str = "usage: mmate-mcp --cache-dir <data-dir> \
                     [--session <label> --semester <label>] \
                     [--allow-client <name>]... [--demo-namespace]\n       \
                     mmate-mcp [--demo | --help]";

/// Best-effort stderr line. `eprintln!` panics when stderr is closed
/// or broken, so a host that went away (or never opened stderr) could
/// crash the binary before it served anything — a log line must never
/// be fatal to a stdio server whose real channel is stdout.
fn log_line(message: &str) {
    drop(writeln!(io::stderr(), "{message}"));
}

#[derive(Clone, PartialEq, Eq)]
struct CacheConfig {
    data_dir: PathBuf,
    session: Option<String>,
    semester: Option<String>,
    allow_clients: Vec<String>,
    demo_namespace: bool,
}

/// Redacted: the cache path can carry the student's username and
/// the allow-list their client names; neither belongs in a log
/// line via a stray `{:?}` (the launch log prints counts only).
impl std::fmt::Debug for CacheConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CacheConfig")
            .field("data_dir", &"<redacted>")
            .field(
                "term_configured",
                &(self.session.is_some() && self.semester.is_some()),
            )
            .field("allow_clients", &self.allow_clients.len())
            .field("demo_namespace", &self.demo_namespace)
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Mode {
    Serve,
    Demo,
    Help,
    Cache(CacheConfig),
}

/// Exact-shape argument parsing, split out of `main` so it is unit
/// tested: this match is the only thing standing between a stray
/// flag and demo allow-all or an unintended consent grant, so
/// `--demo` with anything beside it, a repeated singleton flag, a
/// missing value, or a value that is itself a flag is a usage
/// error, never a mode. `--allow-client` is the one repeatable
/// flag, and only beside `--cache-dir`.
fn parse_args(args: &[std::ffi::OsString]) -> Result<Mode, ()> {
    match args {
        [] => Ok(Mode::Serve),
        [flag] if flag.as_os_str() == "--demo" => Ok(Mode::Demo),
        [flag] if flag.as_os_str() == "--help" || flag.as_os_str() == "-h" => Ok(Mode::Help),
        _ => parse_cache_args(args),
    }
}

fn parse_cache_args(args: &[std::ffi::OsString]) -> Result<Mode, ()> {
    let mut config = CacheConfig {
        data_dir: PathBuf::new(),
        session: None,
        semester: None,
        allow_clients: Vec::new(),
        demo_namespace: false,
    };
    let mut have_cache_dir = false;
    let mut index = 0;
    while index < args.len() {
        let Some(flag) = args.get(index).and_then(|arg| arg.to_str()) else {
            // A non-UTF-8 flag position is never a known flag. (The
            // cache-dir *value* may be non-UTF-8; it is consumed as
            // a path below, never parsed as a flag.)
            return Err(());
        };
        match flag {
            "--demo-namespace" => {
                if config.demo_namespace {
                    return Err(());
                }
                config.demo_namespace = true;
                index += 1;
            }
            "--cache-dir" | "--session" | "--semester" | "--allow-client" => {
                let value = args.get(index + 1).ok_or(())?;
                // A value that looks like a flag means the value is
                // missing and the next flag would be swallowed as a
                // path/label/name — in particular `--cache-dir
                // --demo` must never become a cache dir named
                // "--demo" beside a lost demo flag.
                if value.to_str().is_some_and(|text| text.starts_with("--")) {
                    return Err(());
                }
                match flag {
                    "--cache-dir" => {
                        // An empty value would make the cache root
                        // the relative `erp-pages/…` under whatever
                        // directory the host launched us from —
                        // reading a cache the student never pointed
                        // at. Labels/names already reject empty.
                        if have_cache_dir || value.is_empty() {
                            return Err(());
                        }
                        have_cache_dir = true;
                        config.data_dir = PathBuf::from(value);
                    }
                    "--session" | "--semester" | "--allow-client" => {
                        // Labels and client names are text; a
                        // non-UTF-8 one is a usage error, not a
                        // lossy guess.
                        let text = value.to_str().ok_or(())?;
                        if text.trim().is_empty() {
                            return Err(());
                        }
                        match flag {
                            "--session" => {
                                if config.session.is_some() {
                                    return Err(());
                                }
                                config.session = Some(text.to_string());
                            }
                            "--semester" => {
                                if config.semester.is_some() {
                                    return Err(());
                                }
                                config.semester = Some(text.to_string());
                            }
                            _ => config.allow_clients.push(text.to_string()),
                        }
                    }
                    _ => return Err(()),
                }
                index += 2;
            }
            _ => return Err(()),
        }
    }
    // Cache mode requires the directory, and a term is both labels
    // or neither: a session without its semester (or the reverse)
    // is not a term identity and must not half-configure one.
    if !have_cache_dir || config.session.is_some() != config.semester.is_some() {
        return Err(());
    }
    Ok(Mode::Cache(config))
}

fn main() -> ExitCode {
    // args_os, not args: `std::env::args` panics on a non-UTF-8
    // argument, so one stray byte on the command line crashed the
    // binary instead of printing usage.
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let mode = match parse_args(&args) {
        Ok(mode) => mode,
        Err(()) => {
            log_line(USAGE);
            return ExitCode::from(2);
        }
    };
    let (core, consent): (Box<dyn CoreData>, ConsentGate) = match mode {
        Mode::Help => {
            log_line(USAGE);
            return ExitCode::SUCCESS;
        }
        Mode::Serve => {
            log_line(
                "mmate-mcp: no cache directory configured; consent gate denies \
                 all tool calls (see --help)",
            );
            (Box::new(MockCore), ConsentGate::deny_all())
        }
        Mode::Demo => {
            log_line("mmate-mcp: demo mode — serving invented mock data, not ERP data");
            (Box::new(MockCore), ConsentGate::demo_allow_all())
        }
        Mode::Cache(config) => {
            let term = match (config.session, config.semester) {
                (Some(session), Some(semester)) => {
                    match erp_proto::term::TermKey::new(session, semester) {
                        Ok(term) => Some(term),
                        Err(_) => {
                            log_line(
                                "mmate-mcp: --session/--semester labels are not a \
                                 usable term (empty, control characters or too long)",
                            );
                            log_line(USAGE);
                            return ExitCode::from(2);
                        }
                    }
                }
                _ => None,
            };
            let namespace = if config.demo_namespace {
                CacheNamespace::Demo
            } else {
                CacheNamespace::Real
            };
            let mut consent = ConsentGate::deny_all();
            for client in &config.allow_clients {
                consent.grant(client.clone(), Scope::Read);
            }
            let grant_count = consent.grant_count();
            // Log the mode and grant count only: never the cache
            // path (it can carry the student's username), term
            // labels, or client names into a transcript.
            log_line(&format!(
                // Grant count, not client count: duplicate or
                // canonicalising-equal names are one grant in the
                // gate, and the log must not overstate how many
                // clients were consented.
                "mmate-mcp: cache mode ({} namespace, term {}, {} \
                 --allow-client grant(s) named)",
                if config.demo_namespace {
                    "demo — invented demo data, not ERP data"
                } else {
                    "real"
                },
                if term.is_some() {
                    "configured"
                } else {
                    "not configured; term-scoped pages will report cache_unavailable"
                },
                grant_count,
            ));
            if grant_count == 0 {
                log_line(
                    "mmate-mcp: no usable --allow-client grant; consent gate \
                     denies all tool calls",
                );
            }
            (
                Box::new(CacheCore::new(config.data_dir, term).with_namespace(namespace)),
                consent,
            )
        }
    };
    let mut server = Server::new(core, consent);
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

    #[test]
    fn cache_mode_parses_exactly() {
        let parsed = parse_args(&args(&[
            "--cache-dir",
            "/data/app",
            "--session",
            "2026-27",
            "--semester",
            "Sem 5",
            "--allow-client",
            "claude-code",
            "--allow-client",
            "other-client",
        ]))
        .expect("cache mode");
        assert_eq!(
            parsed,
            Mode::Cache(CacheConfig {
                data_dir: PathBuf::from("/data/app"),
                session: Some("2026-27".to_string()),
                semester: Some("Sem 5".to_string()),
                allow_clients: vec!["claude-code".to_string(), "other-client".to_string()],
                demo_namespace: false,
            })
        );
        // Minimal cache mode: no term, no grants, demo namespace.
        let parsed = parse_args(&args(&["--demo-namespace", "--cache-dir", "/data/app"]))
            .expect("minimal cache mode");
        assert!(matches!(
            parsed,
            Mode::Cache(CacheConfig {
                demo_namespace: true,
                session: None,
                ..
            })
        ));
    }

    #[test]
    fn cache_mode_rejects_everything_inexact() {
        for bad in [
            // No directory: grants/term/demo-namespace alone grant
            // and serve nothing.
            &["--allow-client", "claude-code"][..],
            &["--demo-namespace"][..],
            &["--session", "2026-27", "--semester", "Sem 5"][..],
            // Half a term is not a term.
            &["--cache-dir", "/data", "--session", "2026-27"][..],
            &["--cache-dir", "/data", "--semester", "Sem 5"][..],
            // Repeated singletons.
            &["--cache-dir", "/a", "--cache-dir", "/b"][..],
            &[
                "--cache-dir",
                "/a",
                "--session",
                "2026-27",
                "--session",
                "2026-27",
                "--semester",
                "Sem 5",
            ][..],
            &["--cache-dir", "/a", "--demo-namespace", "--demo-namespace"][..],
            // Missing values, and flag-shaped values (a swallowed
            // --demo must never read as a path).
            &["--cache-dir"][..],
            // Empty cache dir would resolve relative to the host's
            // working directory, not a directory the student named.
            &["--cache-dir", ""][..],
            &["--cache-dir", "--demo"][..],
            &["--cache-dir", "/a", "--allow-client"][..],
            &["--cache-dir", "/a", "--allow-client", "--demo"][..],
            // Demo/help never combine with cache mode.
            &["--cache-dir", "/a", "--demo"][..],
            &["--demo", "--cache-dir", "/a"][..],
            &["--cache-dir", "/a", "--help"][..],
            // Unknown flags, =-forms, empty labels, stray positionals.
            &["--cache-dir", "/a", "--host", "0.0.0.0"][..],
            &["--cache-dir=/a"][..],
            &["--cache-dir", "/a", "--allow-client", "  "][..],
            &["--cache-dir", "/a", "extra"][..],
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
        // But a non-UTF-8 cache-dir value is a legitimate path.
        let ok = vec![
            std::ffi::OsString::from("--cache-dir"),
            std::ffi::OsString::from_vec(vec![b'/', 0xff]),
        ];
        assert!(matches!(parse_args(&ok), Ok(Mode::Cache(_))));
    }
}
