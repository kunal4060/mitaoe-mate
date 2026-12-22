use std::fs;

use super::*;
use crate::store::fs::{InMemoryFs, RealFs};

#[test]
fn a_copy_forgotten_while_parsing_is_not_kept() {
    let dir = std::env::temp_dir().join(format!("mmate-core-decoded-gen-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("page.json");
    fs::write(&path, "1").unwrap();
    let real_fs = RealFs::new();
    let decoded = Decoded::default();
    let read = decoded.read_arc(&real_fs, &path, |bytes| {
        // A write lands while this read parses, outside the lock.
        decoded.forget(&path);
        Some(bytes.to_vec())
    });
    assert_eq!(read.as_deref().map(Vec::as_slice), Some(&b"1"[..]));
    assert_eq!(decoded.kept(&path), 0);
    // Undisturbed, the next read is kept.
    decoded.read_arc(&real_fs, &path, |bytes| Some(bytes.to_vec()));
    assert_eq!(decoded.kept(&path), 1);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn in_memory_fs_stamp_invalidates_cached_copy_on_external_overwrite() {
    let mem = InMemoryFs::new();
    let path = PathBuf::from("/mem/pages/AP1/attendance.json");
    mem.write_raw(&path, b"v1");
    let decoded = Decoded::default();
    let mut parses = 0_usize;
    let first = decoded.read_arc(&mem, &path, |bytes| {
        parses += 1;
        Some(bytes.to_vec())
    });
    let second = decoded.read_arc(&mem, &path, |bytes| {
        parses += 1;
        Some(bytes.to_vec())
    });
    assert_eq!(first.as_deref().map(Vec::as_slice), Some(&b"v1"[..]));
    assert_eq!(second.as_deref().map(Vec::as_slice), Some(&b"v1"[..]));
    assert_eq!(parses, 1, "second read hits cache");

    // Same-length overwrite still bumps inode in InMemoryFs so Decoded re-reads.
    mem.corrupt_file(&path, b"v2");
    let third = decoded.read_arc(&mem, &path, |bytes| {
        parses += 1;
        Some(bytes.to_vec())
    });
    assert_eq!(third.as_deref().map(Vec::as_slice), Some(&b"v2"[..]));
    assert_eq!(parses, 2, "overwrite invalidates cache via FileStamp");

    decoded.clear();
    assert_eq!(decoded.kept(&path), 0, "clear evicts all decoded entries");
}

#[test]
fn a_file_that_no_longer_decodes_evicts_the_kept_copy() {
    let mem = InMemoryFs::new();
    let path = PathBuf::from("/mem/account.json");
    mem.write_raw(&path, b"v1");
    let decoded = Decoded::default();
    assert!(
        decoded
            .read_arc(&mem, &path, |bytes| Some(bytes.to_vec()))
            .is_some()
    );
    assert_eq!(decoded.kept(&path), 1);
    // The file is replaced by a form the loader refuses: the old copy
    // must not stay kept in memory.
    mem.corrupt_file(&path, b"plain");
    assert!(decoded.read_arc(&mem, &path, |_| None::<Vec<u8>>).is_none());
    assert_eq!(decoded.kept(&path), 0);
}

#[test]
fn forgetting_an_empty_path_drops_nothing_else() {
    let mem = InMemoryFs::new();
    let path = PathBuf::from("/mem/pages/AP1/attendance.json");
    mem.write_raw(&path, b"v1");
    let decoded = Decoded::default();
    assert!(
        decoded
            .read_arc(&mem, &path, |bytes| Some(bytes.to_vec()))
            .is_some()
    );
    assert_eq!(decoded.kept(&path), 1);
    // Every path starts with "", but "" is no folder: the kept copy and
    // reads in flight survive forgetting it.
    decoded.forget(Path::new(""));
    assert_eq!(decoded.kept(&path), 1);
    decoded.forget(&path);
    assert_eq!(decoded.kept(&path), 0);
}
