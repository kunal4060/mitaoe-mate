//! Mechanical architecture guardrails for the Rust workspace.
//!
//! These tests inspect the workspace dependency graph (`cargo metadata` / `cargo tree`) and source
//! tree to enforce crate boundaries so accidental server/OS dependencies fail fast in CI.

#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "architecture tests invoke cargo and scan workspace sources"
)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

fn workspace_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("mmate-domain sits inside rust/ workspace")
        .to_path_buf()
}

fn cargo_metadata_no_deps() -> Value {
    // `--locked --offline`: a test must not reach the network or rewrite
    // Cargo.lock (the outer `cargo test --locked` does not pass either down
    // to this inner invocation), and the build that compiled this test has
    // already fetched everything the lock names.
    let output = Command::new(env!("CARGO"))
        .args([
            "metadata",
            "--format-version",
            "1",
            "--no-deps",
            "--locked",
            "--offline",
        ])
        .current_dir(workspace_dir())
        .output()
        .expect("run cargo metadata");
    assert!(
        output.status.success(),
        "cargo metadata failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("parse cargo metadata JSON")
}

fn normal_dep_tree(package: &str) -> BTreeSet<String> {
    // `--locked` but deliberately not `--offline`: `--target all` reaches
    // android/wasm/windows-only dependencies (e.g. `android_log-sys`,
    // `bumpalo`) that a host build never fetches, so on a fresh cargo
    // cache `--offline` fails the tree with a download error even though
    // the graph is clean — the guard then reports a cache miss, not an
    // architecture violation. `--locked` still pins the exact graph and
    // forbids rewriting Cargo.lock; cargo only downloads already-locked
    // packages, as the outer `cargo test` build itself does.
    let output = Command::new(env!("CARGO"))
        .args([
            "tree", "-p", package, "-e", "normal",
            // All platforms, not just the CI host: a forbidden crate hiding
            // behind `cfg(target_os = "android")` (the phone target that
            // matters) is invisible to a host-only tree.
            "--target", "all", "--prefix", "none", "--format", "{p}", "--locked",
        ])
        .current_dir(workspace_dir())
        .output()
        .expect("run cargo tree");
    assert!(
        output.status.success(),
        "cargo tree -p {package} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .map(str::to_owned)
        .collect()
}

#[test]
fn phone_crates_never_pull_server_or_root_bundle_normal_deps() {
    // Runtimes, transports, OS networking and the root bundle. The
    // `async-*` I/O crates are listed individually because `async-std`
    // (and its executor) pulls none of the `smol` facade crates:
    // naming only the facade would let that whole runtime in unseen.
    // `mmate-core`'s manifest already promises to keep `async-io`,
    // `polling`, `socket2` and `blocking` out of the phone build.
    const FORBIDDEN: [&str; 17] = [
        "tokio",
        "reqwest",
        "axum",
        "hyper",
        "mio",
        "socket2",
        "mmate-server",
        "webpki-roots",
        "smol",
        "async-std",
        "async-global-executor",
        "async-io",
        "async-net",
        "async-process",
        "async-fs",
        "blocking",
        "polling",
    ];

    for pkg in ["mmate-ffi", "mmate-core"] {
        let deps = normal_dep_tree(pkg);
        let hits: Vec<&str> = FORBIDDEN
            .into_iter()
            .filter(|banned| deps.contains(*banned))
            .collect();
        assert!(
            hits.is_empty(),
            "{pkg} normal dependency tree must not include forbidden crates: {hits:?}"
        );
    }
}

#[test]
fn pure_and_protocol_crates_keep_exact_workspace_dependencies() {
    let metadata = cargo_metadata_no_deps();
    let packages = metadata["packages"]
        .as_array()
        .expect("metadata.packages array");
    let workspace_names: BTreeSet<&str> = packages
        .iter()
        .filter_map(|pkg| pkg["name"].as_str())
        .collect();

    const EXPECTED: [(&str, &[&str]); 8] = [
        ("page-proto", &[]),
        ("backup-proto", &["page-proto"]),
        ("convex-client", &[]),
        ("erp-analytics", &["page-proto"]),
        ("mmate-domain", &["erp-analytics", "page-proto"]),
        // The MITAOE crates are sans-I/O / local-stdio by design: no
        // workspace dependency may sneak a transport or server into them.
        ("erp-proto", &[]),
        ("public-proto", &[]),
        // mmate-mcp reads the typed erp-proto payloads directly
        // (cache core); erp-proto is sans-I/O, so this stays local.
        ("mmate-mcp", &["erp-proto"]),
    ];

    for (crate_name, expected_deps) in EXPECTED {
        let pkg = packages
            .iter()
            .find(|pkg| pkg["name"].as_str() == Some(crate_name))
            .unwrap_or_else(|| panic!("{crate_name} in workspace metadata"));

        // Normal and build dependencies: a build script runs arbitrary
        // code at build time, so a workspace build-dep on a server crate
        // breaks the boundary just as a normal dep does. Dev-deps are
        // test-only and stay excluded.
        let workspace_deps: BTreeSet<&str> = pkg["dependencies"]
            .as_array()
            .unwrap_or_else(|| panic!("{crate_name} dependencies"))
            .iter()
            .filter(|dep| dep["kind"].is_null() || dep["kind"].as_str() == Some("build"))
            .filter_map(|dep| dep["name"].as_str())
            .filter(|name| workspace_names.contains(name))
            .collect();

        let expected: BTreeSet<&str> = expected_deps.iter().copied().collect();
        assert_eq!(
            workspace_deps, expected,
            "{crate_name} normal+build workspace dependencies must be exactly {expected:?}"
        );
    }
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut visited = BTreeSet::new();
    collect_rs_files_inner(dir, out, &mut visited);
}

fn collect_rs_files_inner(dir: &Path, out: &mut Vec<PathBuf>, visited: &mut BTreeSet<PathBuf>) {
    // Follow symlinked directories — modules behind one are still
    // compiled source, so skipping them would let a target cfg hide
    // behind the link — but visit each canonical directory once, so a
    // cycle back to an ancestor cannot send the walk into unbounded
    // recursion.
    let canonical = std::fs::canonicalize(dir).expect("canonicalize source directory");
    if !visited.insert(canonical) {
        return;
    }
    for entry in std::fs::read_dir(dir).expect("read directory") {
        let entry = entry.expect("dir entry");
        let file_type = entry.file_type().expect("dir entry file type");
        let path = entry.path();
        if file_type.is_dir() || (file_type.is_symlink() && path.is_dir()) {
            collect_rs_files_inner(&path, out, visited);
        } else if (file_type.is_file() || (file_type.is_symlink() && path.is_file()))
            && path.extension().and_then(|ext| ext.to_str()) == Some("rs")
        {
            out.push(path);
        }
    }
}

/// Source with comments and string/char literals blanked out, so a
/// `#[cfg(target_os = …)]` quoted in a doc comment, a trailing comment, a
/// block comment or a string literal is not mistaken for a real cfg (the
/// old line-prefix filter missed all four and failed CI on prose).
fn strip_comments_and_literals(src: &str) -> String {
    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    while i < bytes.len() {
        let rest = &src[i..];
        if rest.starts_with("//") {
            let end = rest.find('\n').unwrap_or(rest.len());
            i += end;
        } else if rest.starts_with("/*") {
            // Block comments nest in Rust.
            let mut depth = 0usize;
            while i < bytes.len() {
                if src[i..].starts_with("/*") {
                    depth += 1;
                    i += 2;
                } else if src[i..].starts_with("*/") {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    i += src[i..].chars().next().map_or(1, char::len_utf8);
                }
            }
            out.push(' ');
        } else if rest.starts_with('"') || rest.starts_with("b\"") {
            i += if rest.starts_with('"') { 1 } else { 2 };
            while i < bytes.len() {
                match bytes[i] {
                    b'\\' => i += 2,
                    b'"' => {
                        i += 1;
                        break;
                    }
                    _ => i += 1,
                }
            }
            out.push_str("\"\"");
        } else if let Some(raw) = raw_string_len(rest) {
            i += raw;
            out.push_str("\"\"");
        } else if rest.starts_with('\'') {
            // A char literal (`'x'`, `'\n'`, `'\''`, `'\u{1f600}'`) vs a
            // lifetime (`'a`, `'a, 'b`, `&'a str`): blank only the exact
            // literal shapes — one char between quotes, or an escape up to
            // the closing quote. Searching for any quote within a few
            // chars misread `<'a, 'b>` / `&'a` + `&'b` as one literal and
            // blanked the code between the lifetimes.
            let mut chars = rest.strip_prefix('\'').unwrap_or_default().char_indices();
            let literal_len = match chars.next() {
                // Escape literal: closing quote is the first unescaped
                // quote, within the longest escape (`\u{10ffff}`).
                Some((_, '\\')) => {
                    let mut escaped_next = false;
                    rest.strip_prefix('\'')
                        .unwrap_or_default()
                        .char_indices()
                        .take(12)
                        .find(|(_, c)| {
                            if escaped_next {
                                escaped_next = false;
                                return false;
                            }
                            if *c == '\\' {
                                escaped_next = true;
                                return false;
                            }
                            *c == '\''
                        })
                        .map(|(at, _)| 1 + at + 1)
                }
                // Single-char literal: quote, one char (not a quote), quote.
                Some((_, first)) if first != '\'' => match chars.next() {
                    Some((at, '\'')) => Some(1 + at + 1),
                    _ => None,
                },
                _ => None,
            };
            match literal_len {
                Some(len) => {
                    i += len;
                    out.push_str("' '");
                }
                None => {
                    out.push('\'');
                    i += 1;
                }
            }
        } else {
            let ch = rest.chars().next().expect("non-empty rest");
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// Byte length of a raw string literal at the start of `rest`
/// (`r"…"`, `r#"…"#`, `br##"…"##`), or `None` if there is none.
fn raw_string_len(rest: &str) -> Option<usize> {
    let after_r = rest.strip_prefix("br").or_else(|| rest.strip_prefix('r'))?;
    let hashes = after_r.bytes().take_while(|b| *b == b'#').count();
    let body = after_r[hashes..].strip_prefix('"')?;
    let terminator = format!("\"{}", "#".repeat(hashes));
    let end = body.find(&terminator)?;
    Some(rest.len() - body.len() + end + terminator.len())
}

fn has_target_cfg(src: &str) -> bool {
    let compact: String = strip_comments_and_literals(src)
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .collect();
    // A `target_*` key (`target_os`, `target_family`, `target_arch`,
    // `target_env`, `target_feature`, …) must sit inside a cfg
    // construct, not merely somewhere in a file that also has an
    // unrelated cfg: the cfg opener's paren must still be open at the
    // key (depth never returns to zero in between — a `cfg!(test)`
    // followed by a `target_os` variable is not a cfg), the key must
    // start a whole identifier (`my_target_os` is a custom flag, and
    // `target_bytes` outside a cfg is just a variable), and in
    // `cfg_attr` it must be in the first argument (the condition), not
    // a later one (`allow(target_os)`). Checking only `target_os`
    // would let `cfg(target_family = "unix")` — the usual way to reach
    // `std::os::unix` — into a platform-neutral crate unseen.
    const OPENERS: [(&str, bool); 5] = [
        ("#[cfg(", false),
        ("#![cfg(", false),
        ("#[cfg_attr(", true),
        ("#![cfg_attr(", true),
        ("cfg!(", false),
    ];
    let is_ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    compact.match_indices("target_").any(|(at, _)| {
        let boundary = !compact[..at].chars().next_back().is_some_and(is_ident)
            && compact[at + "target_".len()..]
                .chars()
                .next()
                .is_some_and(is_ident);
        if !boundary {
            return false;
        }
        let before = &compact[..at];
        OPENERS.iter().any(|(opener, first_arg_only)| {
            before.rfind(opener).is_some_and(|start| {
                let between = &before[start + opener.len()..];
                let mut depth = 1i32;
                for c in between.chars() {
                    match c {
                        '(' => depth += 1,
                        ')' => {
                            depth -= 1;
                            if depth == 0 {
                                return false;
                            }
                        }
                        // A top-level comma ends cfg_attr's condition.
                        ',' if *first_arg_only && depth == 1 => return false,
                        _ => {}
                    }
                }
                depth >= 1
            })
        })
    })
}

#[test]
fn platform_neutral_crates_have_no_target_cfgs() {
    assert!(has_target_cfg("#[cfg(\n    target_os = \"android\"\n)]"));
    assert!(has_target_cfg(
        "#[cfg_attr(\n    all(unix, target_os = \"linux\"),\n    allow(dead_code)\n)]"
    ));
    assert!(!has_target_cfg("// #[cfg(target_os = \"android\")]"));
    // Quoted in prose, not a real cfg: trailing/block comments, strings
    // and raw strings must not fail the guard.
    assert!(!has_target_cfg(
        "let x = 1; // #[cfg(target_os = \"android\")]"
    ));
    assert!(!has_target_cfg(
        "/* #[cfg(target_os = \"android\")] /* nested */ still comment */ let x = 1;"
    ));
    assert!(!has_target_cfg(
        "let s = \"#[cfg(target_os = \\\"android\\\")]\";"
    ));
    assert!(!has_target_cfg(
        "let s = r#\"#[cfg(target_os = \"android\")]\"#;"
    ));
    // An unrelated cfg plus a `target_os` identifier is not a cfg either.
    assert!(!has_target_cfg(
        "#[cfg(test)] fn f() { let target_os = \"android\"; }"
    ));
    assert!(has_target_cfg(
        "fn f() { if cfg!(target_os = \"android\") {} }"
    ));
    // A closed cfg! plus a later `target_os` identifier is not a cfg, and
    // neither is a custom flag merely containing the name, nor a
    // `target_os` in cfg_attr's attribute argument.
    assert!(!has_target_cfg("fn f() { if cfg!(test) { target_os } }"));
    assert!(!has_target_cfg("#[cfg(my_target_os)] fn f() {}"));
    assert!(!has_target_cfg(
        "#[cfg_attr(test, allow(target_os))] fn f() {}"
    ));
    // Nested predicates keep the opener's paren open at `target_os`, and
    // lifetimes/char literals around a real cfg do not blank it out.
    assert!(has_target_cfg(
        "fn f() { if cfg!(all(any(unix, windows), target_os = \"android\")) {} }"
    ));
    assert!(has_target_cfg(
        "#[cfg(target_os = \"android\")] fn f<'a, 'b>(x: &'a str) -> &'b str { x }"
    ));
    assert!(!has_target_cfg(
        "fn f<'a, 'b>(x: &'a str) -> &'b str { let c = '\\''; x }"
    ));
    // Every `target_*` key is platform coupling, not just `target_os`:
    // `target_family` is how `std::os::unix` usually sneaks in.
    assert!(has_target_cfg("#[cfg(target_family = \"unix\")] fn f() {}"));
    assert!(has_target_cfg(
        "#[cfg_attr(target_arch = \"aarch64\", allow(dead_code))] fn f() {}"
    ));
    assert!(has_target_cfg(
        "fn f() { if cfg!(target_feature = \"avx2\") {} }"
    ));
    // A `target_*` variable outside a cfg, and a custom flag merely
    // containing the prefix, stay clean.
    assert!(!has_target_cfg(
        "#[cfg(test)] fn f() { let target_bytes = 1; }"
    ));
    assert!(!has_target_cfg("#[cfg(my_target_arch)] fn f() {}"));

    const CRATES: [&str; 6] = [
        "mmate-core",
        "mmate-domain",
        "erp-analytics",
        "page-proto",
        "erp-proto",
        "public-proto",
    ];

    let mut offenders = Vec::new();
    for crate_name in CRATES {
        let src_dir = workspace_dir().join(crate_name).join("src");
        let mut files = Vec::new();
        collect_rs_files(&src_dir, &mut files);
        assert!(
            !files.is_empty(),
            "expected Rust source files under {}",
            src_dir.display()
        );
        for path in files {
            let src = std::fs::read_to_string(&path).expect("read crate source file");
            if has_target_cfg(&src) {
                offenders.push(path.display().to_string());
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "platform-neutral crates must have zero #[cfg(target_* = ...)]:\n{}",
        offenders.join("\n")
    );
}
