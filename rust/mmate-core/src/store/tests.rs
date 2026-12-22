use std::fs;

use crate::remote::backend::identity::{KEPT_SIGN_OUT, StoredRefresh};
use crate::{Core, PAGES};

#[tokio::test]
async fn another_servers_kept_sign_out_is_kept_and_the_pages_stay() {
    let dir = std::env::temp_dir().join(format!("mmate-core-last-pages-{}", std::process::id()));
    // A leftover from an earlier run, if any.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join(PAGES).join("AP1")).unwrap();
    let core = Core::for_test(&dir);
    let page = format!("{PAGES}/AP1/marks.json");
    core.write_plain(&page, &serde_json::json!({ "records": [] }));
    // Set aside on another server: never sent here, and never
    // deleted either — switching back to that server must still be
    // able to send the old student's sign-out.
    core.write_plain(
        KEPT_SIGN_OUT,
        &StoredRefresh {
            server: "https://elsewhere.invalid".into(),
            token: "t".into(),
            regno: "22BCE0002".into(),
        },
    );
    core.send_kept_sign_out("f").await;
    // With the remote server, another server's kept sign-out is kept
    // for a switch back; the local-only stub has no server to send it
    // to and drops the token instead. Either way the pages stay.
    #[cfg(feature = "remote-server")]
    assert!(core.at(KEPT_SIGN_OUT).exists());
    #[cfg(not(feature = "remote-server"))]
    assert!(!core.at(KEPT_SIGN_OUT).exists());
    assert!(core.at(&page).exists());
    assert!(core.read_kept::<serde_json::Value>(&page).is_some());
}

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("mmate-core-{name}-{}", std::process::id()));
    // A leftover from an earlier run, if any.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn writers_to_one_file_each_land_whole() {
    let dir = scratch("atomic-race");
    let path = dir.join("page.json");
    std::thread::scope(|scope| {
        for writer in 0..8 {
            let path = &path;
            scope.spawn(move || {
                for _ in 0..50 {
                    super::write_atomic(path, format!("{writer}").as_bytes()).unwrap();
                }
            });
        }
    });
    let last: u32 = fs::read_to_string(&path).unwrap().parse().unwrap();
    assert!(last < 8);
    assert_eq!(
        fs::read_dir(&dir).unwrap().count(),
        1,
        "a temporary file left"
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn opening_removes_temporary_files_a_crash_left() {
    let dir = scratch("sweep");
    let pages = dir.join(PAGES).join("AP1").join("attendance_detail");
    fs::create_dir_all(&pages).unwrap();
    let own = std::process::id();
    let other = if own == 4321 { 4322 } else { 4321 };
    let orphans = [
        dir.join(format!("account.json.{other}.0.tmp")),
        dir.join(format!("account_token.json.{other}.7.tmp")),
        pages.join(format!("CSE1001.json.{other}.3.tmp")),
    ];
    let kept = [
        // This process's own write, under way.
        dir.join(format!("account.json.{own}.1.tmp")),
        // Kotlin's writeAtomically: a nanosecond clock in place of the pid.
        dir.join("settings.json.81234567890123.4.tmp"),
        dir.join("notes.tmp"),
        dir.join("account.json"),
        dir.join(format!("account.tmp{other}")),
        // Not names write_atomic writes: pid 0, and a `+`-prefixed pid.
        dir.join("account.json.0.1.tmp"),
        dir.join(format!("account.json.+{other}.1.tmp")),
    ];
    for path in orphans.iter().chain(&kept) {
        fs::write(path, "x").unwrap();
    }
    Core::for_test(&dir).sweep_temporary();
    for path in &orphans {
        assert!(!path.exists(), "{} left", path.display());
    }
    for path in &kept {
        assert!(path.exists(), "{} removed", path.display());
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_failed_write_leaves_no_temporary_file() {
    let dir = scratch("atomic-fail");
    // A folder can't be replaced by a file.
    let path = dir.join("page.json");
    fs::create_dir(&path).unwrap();
    fs::write(path.join("inside"), "x").unwrap();
    assert!(super::write_atomic(&path, b"{}").is_err());
    assert_eq!(
        fs::read_dir(&dir).unwrap().count(),
        1,
        "a temporary file left"
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_store_cap_trims_each_store_to_its_share() {
    const MB: u64 = 1024 * 1024;
    // (bytes used per store, the sizes each is trimmed to)
    let cases: [(&[u64], Option<&[u64]>); 4] = [
        (&[], None),
        (&[10 * MB, 5 * MB, 5 * MB], None),
        (
            &[20 * MB, 10 * MB, 10 * MB],
            Some(&[5 * MB, 5 * MB / 2, 5 * MB / 2]),
        ),
        (&[0, 0, 21 * MB], Some(&[0, 0, 10 * MB])),
    ];
    for (used, trimmed) in cases {
        assert_eq!(
            super::store_shares(used).as_deref(),
            trimmed,
            "used {used:?}"
        );
    }
}

#[test]
fn in_memory_fs_empty_and_root_paths_match_the_real_one() {
    use std::path::Path;

    use crate::store::fs::{FileSystem, InMemoryFs};

    let mem = InMemoryFs::new();
    mem.write_raw("/sim/account.json", b"{}");
    // The real filesystem errors on "" and reports it absent; the double
    // must not mask an empty-path bug by treating it as the relative root.
    assert!(!mem.exists(Path::new("")));
    assert!(mem.stat(Path::new("")).is_err());
    assert!(mem.read_bytes(Path::new("")).is_err());
    assert!(mem.read_capped_with_stamp(Path::new(""), 16).is_err());
    assert!(mem.list_dir(Path::new("")).is_err());
    assert!(mem.remove_file(Path::new("")).is_err());
    // Removing the root (or a path folding into it) never wipes the tree.
    assert!(mem.remove_dir_all(Path::new("/")).is_err());
    assert!(mem.remove_dir_all(Path::new("/..")).is_err());
    assert_eq!(
        mem.read_raw("/sim/account.json").as_deref(),
        Some(&b"{}"[..])
    );
}
