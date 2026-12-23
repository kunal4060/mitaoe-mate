use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use super::*;
use crate::Core;
use mmate_domain::foundations::docs::decode_doc_index;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mmate-core-docs-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn doc(id: &str, name: &str, added: i64, opened: Option<i64>, kind: DocKind, size: i64) -> Doc {
    Doc {
        id: id.into(),
        name: name.into(),
        file: format!("{id}.pdf"),
        uri: Some(format!("content://test/{id}")),
        kind,
        size,
        source: "import".into(),
        added_at: added,
        last_opened_at: opened,
        page: 0,
        zoom: 1.0,
    }
}

fn ids(docs: Vec<Doc>) -> Vec<String> {
    docs.into_iter().map(|d| d.id).collect()
}

#[test]
fn existing_index_json_reads_unchanged() {
    let dir = scratch("existing-index");
    let docs_dir = dir.join("docs");
    fs::create_dir_all(&docs_dir).unwrap();
    let fixture = r#"{"sort":"RecentlyAdded","docs":[{"id":"doc-1","name":"Mess menu","file":"Mess menu.xlsx","uri":"content://media/1","kind":"Spreadsheet","size":2048,"source":"import","addedAt":1700000000000,"lastOpenedAt":null,"asMessMenu":true,"page":2,"zoom":1.5},{"id":"doc-2","name":"Syllabus","file":"Syllabus.pdf","uri":"content://media/2","kind":"","size":1024,"source":"import","addedAt":1700000005000,"lastOpenedAt":1700000009000,"asMessMenu":false,"page":0,"zoom":1}]}"#;
    fs::write(docs_dir.join("index.json"), fixture).unwrap();

    let core = Core::for_test(&dir);
    assert_eq!(core.docs_sort("f".into()), DocSort::RecentlyAdded);
    let list = core.docs("f".into());
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].id, "doc-1");
    assert_eq!(list[0].kind, DocKind::Spreadsheet);
    assert_eq!(list[0].page, 2);
    assert_eq!(list[0].zoom, 1.5);
    // Empty kind in index.json falls back to extension.
    assert_eq!(list[1].id, "doc-2");
    assert_eq!(list[1].kind, DocKind::Pdf);
    assert_eq!(list[1].last_opened_at, Some(1_700_000_009_000));
    assert_eq!(
        ids(core.docs_query("f".into(), DocSort::RecentlyAdded, String::new(), None)),
        vec!["doc-2", "doc-1"]
    );

    // Writing back keeps the exact StoredDocIndex format.
    core.docs_sort_set("f".into(), DocSort::NameAscending)
        .unwrap();
    let raw = fs::read_to_string(docs_dir.join("index.json")).unwrap();
    let stored = decode_doc_index(&raw).unwrap();
    assert_eq!(stored.sort, "NameAscending");
    assert_eq!(stored.docs.len(), 2);
    assert_eq!(stored.docs[0].id, "doc-1");
    // The legacy `asMessMenu` mark in the fixture is gone on write.
    assert!(!raw.contains("asMessMenu"), "{raw}");
    assert_eq!(stored.docs[1].kind, "Pdf");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn rename_blank_keeps_old_name() {
    let dir = scratch("rename-blank");
    let core = Core::for_test(&dir);
    core.doc_add("f".into(), doc("a", "Original", 1, None, DocKind::Pdf, 10))
        .unwrap();

    let after_blank = core
        .doc_rename("f".into(), "a".into(), "   ".into())
        .unwrap();
    assert_eq!(after_blank[0].name, "Original");

    let after_trim = core
        .doc_rename("f".into(), "a".into(), "  Renamed  ".into())
        .unwrap();
    assert_eq!(after_trim[0].name, "Renamed");

    // Reopen verifies persistence.
    let reopened = Core::for_test(&dir);
    assert_eq!(reopened.docs("f".into())[0].name, "Renamed");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn remove_returns_doc_for_file_delete() {
    let dir = scratch("remove");
    let core = Core::for_test(&dir);
    let added = doc("a", "Pass", 1, None, DocKind::Pdf, 42);
    core.doc_add("f".into(), added.clone()).unwrap();

    let removed = core.doc_remove("f".into(), "a".into()).unwrap();
    assert_eq!(removed, Some(added));
    assert!(core.docs("f".into()).is_empty());
    assert_eq!(core.doc_remove("f".into(), "a".into()).unwrap(), None);

    let reopened = Core::for_test(&dir);
    assert!(reopened.docs("f".into()).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn operations_reconcile_remap_and_downloads_persist() {
    let dir = scratch("ops");
    let core = Core::for_test(&dir);
    core.doc_add(
        "f".into(),
        doc("d1", "Menu", 10, None, DocKind::Spreadsheet, 100),
    )
    .unwrap();
    core.doc_opened("f".into(), "d1".into(), 555).unwrap();
    core.doc_save_view("f".into(), "d1".into(), 3, 2.25)
        .unwrap();

    let d = &core.docs("f".into())[0];
    assert_eq!(d.last_opened_at, Some(555));
    assert_eq!(d.page, 3);
    assert_eq!(d.zoom, 2.25);

    // Remap updates URI after folder move.
    let remapped = core
        .docs_remap(
            "f".into(),
            HashMap::from([("content://test/d1".into(), "content://moved/d1".into())]),
        )
        .unwrap();
    assert_eq!(remapped[0].uri.as_deref(), Some("content://moved/d1"));

    // Reconcile handles rename (matched by size + kind) and external addition.
    let rec = core.docs_reconcile(
        "f".into(),
        vec![
            FolderFile {
                uri: "content://moved/d1-renamed".into(),
                name: "Nov Menu.xlsx".into(),
                size: 100,
            },
            FolderFile {
                uri: "content://moved/extra".into(),
                name: "Notes.pdf".into(),
                size: 50,
            },
        ],
        999,
    );
    assert!(rec.changed);
    assert_eq!(rec.renamed, 1);
    assert_eq!(rec.added, 1);
    assert_eq!(rec.removed, 0);
    assert_eq!(rec.docs.len(), 2);
    assert_eq!(rec.docs[0].name, "Nov Menu");
    assert_eq!(rec.docs[1].source, "folder");

    // Downloads bookkeeping.
    core.downloads_saved(
        "f".into(),
        "pass.pdf".into(),
        "content://tree/1".into(),
        "application/pdf".into(),
    )
    .unwrap();
    core.downloads_saved(
        "f".into(),
        "menu.xlsx".into(),
        "content://tree/2".into(),
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".into(),
    )
    .unwrap();
    core.downloads_moved(
        "f".into(),
        "content://tree/1".into(),
        "content://tree/1-new".into(),
    )
    .unwrap();
    let list = core.downloads_saved_list("f".into());
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].uri, "content://tree/1-new");
    assert_eq!(list[1].uri, "content://tree/2");

    core.downloads_forget("f".into(), "content://tree/2".into())
        .unwrap();
    let reopened = Core::for_test(&dir);
    let reopened_list = reopened.downloads_saved_list("f".into());
    assert_eq!(reopened_list.len(), 1);
    assert_eq!(reopened_list[0].uri, "content://tree/1-new");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn pending_downloads_survive_a_restart() {
    let dir = scratch("pending");
    let core = Core::for_test(&dir);
    core.docs_download_started("f".into(), 7, "erp".into(), "Hall ticket.pdf".into());
    core.docs_download_started("f".into(), 8, "outing".into(), "pass.pdf".into());
    let pending = core.docs_downloads_pending("f".into());
    assert_eq!(pending.len(), 2);
    assert!(pending.contains(&PendingDownload {
        id: 7,
        source: "erp".into(),
        name: "Hall ticket.pdf".into(),
    }));
    core.docs_download_finished("f".into(), 8);
    let reopened = Core::for_test(&dir);
    let left = reopened.docs_downloads_pending("f".into());
    assert_eq!(left.iter().map(|p| p.id).collect::<Vec<_>>(), [7]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn persist_failure_surfaces_and_leaves_index_unchanged() {
    use std::sync::Arc;

    use crate::runtime::ManualClock;
    use crate::store::fs::InMemoryFs;

    // ENOSPC on every write: Kotlin gates file deletion on doc_action succeeding, so
    // add/remove must report the failure instead of looking like they landed.
    let fs = Arc::new(InMemoryFs::new());
    let dir = PathBuf::from("/sim/docs-enospc");
    let core = Core::open_simulated(&dir, fs.clone(), Arc::new(ManualClock::default())).unwrap();
    core.doc_add("f".into(), doc("a", "Original", 1, None, DocKind::Pdf, 10))
        .unwrap();
    core.downloads_saved(
        "f".into(),
        "pass.pdf".into(),
        "content://tree/1".into(),
        "application/pdf".into(),
    )
    .unwrap();

    fs.fail_writes_enospc(true);
    // Replacing "a" fails: the old entry stays, so its file must not be deleted.
    assert!(
        core.doc_add(
            "f".into(),
            doc("a", "Replacement", 2, None, DocKind::Pdf, 20)
        )
        .is_err()
    );
    assert_eq!(core.docs("f".into())[0].name, "Original");
    // Removing "a" fails: the entry stays, so its file must not be deleted either.
    assert!(core.doc_remove("f".into(), "a".into()).is_err());
    assert_eq!(ids(core.docs("f".into())), ["a"]);
    // Downloads bookkeeping likewise: Kotlin must not treat the new file as tracked,
    // delete the old file after a move, or delete a file it failed to forget.
    assert!(
        core.downloads_saved(
            "f".into(),
            "menu.xlsx".into(),
            "content://tree/2".into(),
            "application/vnd.ms-excel".into(),
        )
        .is_err()
    );
    assert!(
        core.downloads_moved(
            "f".into(),
            "content://tree/1".into(),
            "content://tree/1-new".into(),
        )
        .is_err()
    );
    assert!(
        core.downloads_forget("f".into(), "content://tree/1".into())
            .is_err()
    );
    let list = core.downloads_saved_list("f".into());
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].uri, "content://tree/1");

    // Once space is freed both land and persist across a restart.
    fs.fail_writes_enospc(false);
    core.downloads_moved(
        "f".into(),
        "content://tree/1".into(),
        "content://tree/1-new".into(),
    )
    .unwrap();
    core.doc_add(
        "f".into(),
        doc("a", "Replacement", 2, None, DocKind::Pdf, 20),
    )
    .unwrap();
    assert_eq!(core.docs("f".into())[0].name, "Replacement");
    assert!(core.doc_remove("f".into(), "a".into()).unwrap().is_some());
    let reopened = Core::open_simulated(&dir, fs, Arc::new(ManualClock::default())).unwrap();
    assert!(reopened.docs("f".into()).is_empty());
    let reopened_list = reopened.downloads_saved_list("f".into());
    assert_eq!(reopened_list.len(), 1);
    assert_eq!(reopened_list[0].uri, "content://tree/1-new");
}

#[test]
fn downloads_upsert_and_move_never_duplicate_a_uri() {
    let dir = scratch("downloads-dedupe");
    // A downloads.json from before upserts: duplicate and blank uris load cleaned.
    let docs_dir = dir.join("docs");
    fs::create_dir_all(&docs_dir).unwrap();
    fs::write(
        docs_dir.join("downloads.json"),
        r#"[{"uri":"content://tree/1","name":"a.pdf","mime":"application/pdf"},{"uri":"content://tree/1","name":"a2.pdf","mime":"application/pdf"},{"uri":"  ","name":"blank.pdf","mime":"application/pdf"}]"#,
    )
    .unwrap();
    let core = Core::for_test(&dir);
    assert_eq!(core.downloads_saved_list("f".into()).len(), 1);

    // Re-recording the same uri updates it; a blank uri is refused, not tracked.
    core.downloads_saved(
        "f".into(),
        "renamed.pdf".into(),
        "content://tree/1".into(),
        "application/pdf".into(),
    )
    .unwrap();
    assert!(
        core.downloads_saved(
            "f".into(),
            "x.pdf".into(),
            " ".into(),
            "application/pdf".into()
        )
        .is_err()
    );
    let list = core.downloads_saved_list("f".into());
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name, "renamed.pdf");

    // Moving onto an already-tracked uri leaves one entry, so forget cannot drop the
    // tracking of a file that still exists; a blank destination is refused.
    core.downloads_saved(
        "f".into(),
        "b.pdf".into(),
        "content://tree/2".into(),
        "application/pdf".into(),
    )
    .unwrap();
    assert!(
        core.downloads_moved("f".into(), "content://tree/1".into(), " ".into())
            .is_err()
    );
    core.downloads_moved(
        "f".into(),
        "content://tree/1".into(),
        "content://tree/2".into(),
    )
    .unwrap();
    let list = core.downloads_saved_list("f".into());
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].uri, "content://tree/2");
    let reopened = Core::for_test(&dir);
    assert_eq!(reopened.downloads_saved_list("f".into()).len(), 1);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn duplicated_pending_ids_resume_once_and_stay_deduped() {
    let dir = scratch("pending-dedupe");
    let docs_dir = dir.join("docs");
    fs::create_dir_all(&docs_dir).unwrap();
    fs::write(
        docs_dir.join("pending.json"),
        r#"[{"id":7,"source":"erp","name":"a.pdf"},{"id":7,"source":"erp","name":"a.pdf"},{"id":-1,"source":"erp","name":"failed.pdf"},{"id":8,"source":"outing","name":"b.pdf"}]"#,
    )
    .unwrap();
    let core = Core::for_test(&dir);
    let pending = core.docs_downloads_pending("f".into());
    assert_eq!(pending.iter().map(|p| p.id).collect::<Vec<_>>(), [7, 8]);
    // The dedupe persisted: the file holds two entries, a reopened core reads two.
    let raw = fs::read_to_string(docs_dir.join("pending.json")).unwrap();
    assert_eq!(raw.matches("\"id\"").count(), 2);
    let reopened = Core::for_test(&dir);
    assert_eq!(reopened.docs_downloads_pending("f".into()).len(), 2);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn noop_mutations_do_not_persist_or_fail_on_a_full_disk() {
    use std::sync::Arc;

    use crate::runtime::ManualClock;
    use crate::store::fs::InMemoryFs;

    // A mutation that changes nothing must not report a persist failure:
    // Kotlin gates file deletion on these results, so a no-op rename/remap/
    // forget failing on ENOSPC stranded files nothing needed to move.
    let fs = Arc::new(InMemoryFs::new());
    let dir = PathBuf::from("/sim/docs-noop");
    let core = Core::open_simulated(&dir, fs.clone(), Arc::new(ManualClock::default())).unwrap();
    core.doc_add("f".into(), doc("a", "Original", 1, None, DocKind::Pdf, 10))
        .unwrap();
    core.doc_opened("f".into(), "a".into(), 555).unwrap();
    core.downloads_saved(
        "f".into(),
        "pass.pdf".into(),
        "content://tree/1".into(),
        "application/pdf".into(),
    )
    .unwrap();
    let sort = core.docs_sort("f".into());

    fs.fail_writes_enospc(true);
    assert!(
        core.doc_rename("f".into(), "a".into(), "Original".into())
            .is_ok()
    );
    assert!(core.docs_sort_set("f".into(), sort).is_ok());
    assert!(
        core.docs_remap(
            "f".into(),
            HashMap::from([("content://absent".into(), "content://moved".into())]),
        )
        .is_ok()
    );
    assert!(core.doc_opened("f".into(), "a".into(), 555).is_ok());
    assert!(core.doc_save_view("f".into(), "a".into(), 0, 1.0).is_ok());
    assert!(
        core.downloads_saved(
            "f".into(),
            "pass.pdf".into(),
            "content://tree/1".into(),
            "application/pdf".into(),
        )
        .is_ok()
    );
    assert!(
        core.downloads_forget("f".into(), "content://absent".into())
            .is_ok()
    );
    assert!(
        core.downloads_moved(
            "f".into(),
            "content://absent".into(),
            "content://tree/9".into(),
        )
        .is_ok()
    );
    // A real change still fails and leaves state unchanged.
    assert!(
        core.doc_rename("f".into(), "a".into(), "Renamed".into())
            .is_err()
    );
    assert_eq!(core.docs("f".into())[0].name, "Original");
}

#[test]
fn a_noop_mutation_rewrites_a_stale_bookkeeping_file() {
    // Corrupt index / duplicated downloads load cleaned in memory; the first
    // mutation — even a no-op — persists the correction instead of leaving
    // the stale file to be re-read (and re-warned about) every launch.
    let dir = scratch("stale-rewrite");
    let docs_dir = dir.join("docs");
    fs::create_dir_all(&docs_dir).unwrap();
    fs::write(docs_dir.join("index.json"), "{not json").unwrap();
    fs::write(
        docs_dir.join("downloads.json"),
        r#"[{"uri":"content://tree/1","name":"a.pdf","mime":"application/pdf"},{"uri":" content://tree/1 ","name":"a2.pdf","mime":"application/pdf"}]"#,
    )
    .unwrap();
    let core = Core::for_test(&dir);
    assert!(core.docs("f".into()).is_empty());
    assert_eq!(core.downloads_saved_list("f".into()).len(), 1);
    assert_eq!(
        core.downloads_saved_list("f".into())[0].uri,
        "content://tree/1"
    );

    core.doc_rename("f".into(), "absent".into(), "Name".into())
        .unwrap();
    let raw = fs::read_to_string(docs_dir.join("index.json")).unwrap();
    assert!(decode_doc_index(&raw).is_some(), "{raw}");
    core.downloads_forget("f".into(), "content://absent".into())
        .unwrap();
    let raw = fs::read_to_string(docs_dir.join("downloads.json")).unwrap();
    assert_eq!(raw.matches("\"uri\"").count(), 1, "{raw}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn padded_download_uris_are_trimmed_before_matching() {
    let dir = scratch("padded-uri");
    let core = Core::for_test(&dir);
    core.downloads_saved(
        "f".into(),
        "pass.pdf".into(),
        " content://tree/1 ".into(),
        "application/pdf".into(),
    )
    .unwrap();
    assert_eq!(
        core.downloads_saved_list("f".into())[0].uri,
        "content://tree/1"
    );
    core.downloads_forget("f".into(), " content://tree/1 ".into())
        .unwrap();
    assert!(core.downloads_saved_list("f".into()).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn demo_preview_mutates_no_docs_or_recent_files() {
    // Demo preview is pure RAM: Docs/downloads/pending/recent mutations from
    // inside it must not write the real student's files (a preview visit
    // previously overwrote the recent list under the demo name, and a
    // preview download joined — or cleared — the real pending list).
    let dir = scratch("demo-preview");
    let core = Core::for_test(&dir);
    core.doc_add("f".into(), doc("a", "Original", 1, None, DocKind::Pdf, 10))
        .unwrap();
    core.docs_sort_set("f".into(), DocSort::NameAscending)
        .unwrap();
    core.downloads_saved(
        "f".into(),
        "pass.pdf".into(),
        "content://tree/1".into(),
        "application/pdf".into(),
    )
    .unwrap();
    core.docs_download_started("f".into(), 7, "erp".into(), "pass.pdf".into());
    let docs_dir = dir.join("docs");
    let recent = dir.join(crate::erp_recent::FILE);
    fs::write(
        &recent,
        r#"{"user":"23BCE1234","pages":[{"url":"fees","title":"Fees Details","section":"Academic"}]}"#,
    )
    .unwrap();
    let before: Vec<Vec<u8>> = [
        docs_dir.join("index.json"),
        docs_dir.join("downloads.json"),
        docs_dir.join("pending.json"),
        recent.clone(),
    ]
    .iter()
    .map(|path| fs::read(path).unwrap())
    .collect();

    futures_lite::future::block_on(core.enter_demo_preview("f".into())).unwrap();
    assert!(core.is_demo_preview());
    // Reads hide the real library too, not just mutations refuse it.
    assert!(core.docs("f".into()).is_empty());
    assert!(
        core.docs_query("f".into(), DocSort::NameAscending, String::new(), None)
            .is_empty()
    );
    assert_eq!(core.docs_sort("f".into()), DocSort::default());
    assert!(core.downloads_saved_list("f".into()).is_empty());
    let reconciled = core.docs_reconcile("f".into(), Vec::new(), 999);
    assert!(!reconciled.changed);
    assert!(reconciled.docs.is_empty());
    assert!(
        core.doc_add("f".into(), doc("b", "Demo", 2, None, DocKind::Pdf, 10))
            .is_err()
    );
    assert!(
        core.downloads_saved(
            "f".into(),
            "demo.pdf".into(),
            "content://tree/2".into(),
            "application/pdf".into(),
        )
        .is_err()
    );
    assert!(core.docs_downloads_pending("f".into()).is_empty());
    core.docs_download_started("f".into(), 8, "erp".into(), "demo.pdf".into());
    core.docs_download_finished("f".into(), 7);
    assert!(core.erp_recent("f".into()).is_empty());
    assert!(
        core.erp_visited(
            "f".into(),
            mmate_domain::dev::ErpRecentPage {
                url: "demo".into(),
                title: "Demo".into(),
                section: String::new(),
            },
        )
        .is_empty()
    );

    let after: Vec<Vec<u8>> = [
        docs_dir.join("index.json"),
        docs_dir.join("downloads.json"),
        docs_dir.join("pending.json"),
        recent,
    ]
    .iter()
    .map(|path| fs::read(path).unwrap())
    .collect();
    assert_eq!(before, after);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn unreadable_pending_file_is_never_overwritten_by_a_mutation() {
    // The pending file is the only copy of what to resume: starting or
    // finishing a download must not replace an unreadable list with
    // just the new entry (or an empty one).
    let dir = scratch("pending-corrupt");
    let docs_dir = dir.join("docs");
    fs::create_dir_all(&docs_dir).unwrap();
    fs::write(docs_dir.join("pending.json"), "{not json").unwrap();
    let core = Core::for_test(&dir);
    core.docs_download_started("f".into(), 9, "erp".into(), "new.pdf".into());
    core.docs_download_finished("f".into(), 7);
    assert_eq!(
        fs::read_to_string(docs_dir.join("pending.json")).unwrap(),
        "{not json"
    );
    // A negative DownloadManager id is its failure sentinel, not a download.
    let dir = scratch("pending-negative");
    let core = Core::for_test(&dir);
    core.docs_download_started("f".into(), -1, "erp".into(), "failed.pdf".into());
    assert!(core.docs_downloads_pending("f".into()).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn blank_doc_id_and_blank_download_name_are_refused() {
    let dir = scratch("blank-id-name");
    let core = Core::for_test(&dir);
    core.doc_add("f".into(), doc("a", "Original", 1, None, DocKind::Pdf, 10))
        .unwrap();
    // A blank id would match/replace other blank-id entries and could
    // never be addressed alone by rename/remove.
    assert!(
        core.doc_add("f".into(), doc("  ", "Blank", 2, None, DocKind::Pdf, 10))
            .is_err()
    );
    assert_eq!(ids(core.docs("f".into())), ["a"]);
    // A blank download name tracks a file no folder move can place.
    assert!(
        core.downloads_saved(
            "f".into(),
            "  ".into(),
            "content://tree/1".into(),
            "application/pdf".into()
        )
        .is_err()
    );
    assert!(core.downloads_saved_list("f".into()).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_noop_pending_finish_still_persists_the_dedupe() {
    let dir = scratch("pending-noop-dedupe");
    let docs_dir = dir.join("docs");
    fs::create_dir_all(&docs_dir).unwrap();
    fs::write(
        docs_dir.join("pending.json"),
        r#"[{"id":7,"source":"erp","name":"a.pdf"},{"id":7,"source":"erp","name":"a.pdf"}]"#,
    )
    .unwrap();
    let core = Core::for_test(&dir);
    // Finishing an absent id changes nothing, but the duplicated stored
    // list must still be rewritten cleaned.
    core.docs_download_finished("f".into(), 99);
    let raw = fs::read_to_string(docs_dir.join("pending.json")).unwrap();
    assert_eq!(raw.matches("\"id\"").count(), 1, "{raw}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sign_out_tears_down_docs_library_and_memory() {
    // HIGH-1: docs/index.json + downloads + pending are the
    // student's; sign-out deletes the folder and the in-memory
    // index so the next account never inherits the library list.
    let dir = scratch("teardown");
    let core = Core::for_test(&dir);
    core.doc_add("f".into(), doc("a", "Syllabus", 1, None, DocKind::Pdf, 10))
        .unwrap();
    let docs_dir = dir.join("docs");
    fs::write(docs_dir.join("downloads.json"), "[]").unwrap();
    fs::write(docs_dir.join("pending.json"), "[]").unwrap();
    assert_eq!(core.docs("f".into()).len(), 1);
    assert!(docs_dir.join("index.json").exists());

    core.sign_out_here("sign-out");

    assert!(!docs_dir.exists(), "docs folder deleted on sign-out");
    assert!(core.docs("f".into()).is_empty(), "in-memory index reset");
    let _ = fs::remove_dir_all(&dir);
}
