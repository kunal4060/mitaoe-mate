use super::*;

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
        as_mess_menu: false,
        page: 0,
        zoom: 1.0,
    }
}

fn sample_docs() -> Vec<Doc> {
    vec![
        doc("a", "Mess menu", 3, Some(10), DocKind::Pdf, 1),
        doc("b", "outing pass", 1, None, DocKind::Pdf, 1),
        doc("c", "Fee receipt", 2, Some(20), DocKind::Pdf, 1),
        doc("d", "Calendar", 4, None, DocKind::Pdf, 1),
    ]
}

fn ids(docs: Vec<Doc>) -> Vec<String> {
    docs.into_iter().map(|d| d.id).collect()
}

#[test]
fn kind_and_stem_from_file_name() {
    assert_eq!(kind_of("a.PDF"), DocKind::Pdf);
    assert_eq!(kind_of("x.jpeg"), DocKind::Image);
    assert_eq!(kind_of("menu.xlsx"), DocKind::Spreadsheet);
    assert_eq!(kind_of("notes.md"), DocKind::Text);
    assert_eq!(kind_of("archive.zip"), DocKind::File);
    assert_eq!(kind_of("noext"), DocKind::File);
    assert_eq!(kind_of(".pdf"), DocKind::File);

    assert_eq!(stem_of("Nov Menu.xlsx"), "Nov Menu");
    assert_eq!(stem_of("a.b.pdf"), "a.b");
    assert_eq!(stem_of(".hidden"), ".hidden");
    assert_eq!(stem_of("noext"), "noext");
}

#[test]
fn query_sorts_filters_and_breaks_ties() {
    let sample = sample_docs();
    assert_eq!(
        ids(query_slice(&sample, DocSort::RecentlyOpened, "", None)),
        vec!["c", "a", "d", "b"]
    );
    assert_eq!(
        ids(query_slice(&sample, DocSort::RecentlyAdded, "", None)),
        vec!["d", "a", "c", "b"]
    );
    assert_eq!(
        ids(query_slice(&sample, DocSort::NameAscending, "", None)),
        vec!["d", "c", "a", "b"]
    );
    assert_eq!(
        ids(query_slice(&sample, DocSort::NameDescending, "", None)),
        vec!["b", "a", "c", "d"]
    );
    assert_eq!(
        ids(query_slice(
            &sample,
            DocSort::NameDescending,
            "  MENU ",
            None
        )),
        vec!["a"]
    );

    let mixed = vec![
        doc("p", "b pass", 1, None, DocKind::Pdf, 50),
        doc("i", "photo", 1, None, DocKind::Image, 900),
        doc("s", "menu", 1, None, DocKind::Spreadsheet, 50),
        doc("q", "a notes", 1, None, DocKind::Pdf, 10),
    ];
    assert_eq!(
        ids(query_slice(&mixed, DocSort::Largest, "", None)),
        vec!["i", "p", "s", "q"]
    );
    assert_eq!(
        ids(query_slice(&mixed, DocSort::Type, "", None)),
        vec!["q", "p", "i", "s"]
    );
    assert_eq!(
        ids(query_slice(
            &mixed,
            DocSort::NameAscending,
            "",
            Some(DocKind::Pdf)
        )),
        vec!["q", "p"]
    );

    let ties = vec![
        doc("2", "x", 1, None, DocKind::Pdf, 1),
        doc("1", "x", 1, None, DocKind::Pdf, 1),
        doc("3", "a", 1, None, DocKind::Pdf, 1),
    ];
    assert_eq!(
        ids(query_slice(&ties, DocSort::RecentlyAdded, "", None)),
        vec!["3", "1", "2"]
    );
}

#[test]
fn stored_index_compat_and_blank_uri_is_none() {
    let legacy = r#"{"sort":"RecentlyAdded","docs":[{"id":"doc-1","name":"Mess menu","file":"doc-1/Mess menu.xlsx","uri":"","kind":"","size":2048,"addedAt":5,"lastOpenedAt":10,"asMessMenu":true,"zoom":1},{"name":"missing-id","file":"bad.pdf"}]}"#;
    let stored = decode_doc_index(legacy).unwrap();
    assert_eq!(stored.sort, "RecentlyAdded");
    assert_eq!(stored.docs.len(), 1);
    assert_eq!(stored.docs[0].uri, None);
    assert_eq!(stored.docs[0].source, "import");
    assert_eq!(stored.docs[0].zoom, 1.0);

    let encoded = encode_doc_index(&stored);
    assert!(!encoded.contains("\"uri\""));
    assert_eq!(decode_doc_index(&encoded), Some(stored.clone()));

    let index = DocIndex::from_stored(stored);
    assert_eq!(index.sort, DocSort::RecentlyAdded);
    assert_eq!(index.docs[0].kind, DocKind::Spreadsheet);
    assert_eq!(index.active_mess_menu().map(|d| d.id), Some("doc-1".into()));
}

#[test]
fn from_stored_keeps_only_newest_mess_menu() {
    let mut m1 = doc("m1", "Oct", 10, None, DocKind::Spreadsheet, 100);
    m1.as_mess_menu = true;
    let mut m2 = doc("m2", "Nov", 20, None, DocKind::Spreadsheet, 100);
    m2.as_mess_menu = true;
    let stored = StoredDocIndex {
        sort: "Unknown".into(),
        docs: vec![StoredDoc::from(&m1), StoredDoc::from(&m2)],
    };
    let index = DocIndex::from_stored(stored);
    assert_eq!(index.sort, DocSort::RecentlyOpened);
    assert!(!index.docs[0].as_mess_menu);
    assert!(index.docs[1].as_mess_menu);
    assert_eq!(index.active_mess_menu().map(|d| d.id), Some("m2".into()));
}

#[test]
fn add_rename_remove_view_and_mess_menu_reducers() {
    let mut index = DocIndex::default();
    let d1 = doc("d1", "Menu", 10, None, DocKind::Spreadsheet, 100);
    let d2 = doc("d2", "Pass", 20, None, DocKind::Pdf, 50);
    index.add(d1.clone());
    index.add(d2);

    // Replacing by same URI replaces the existing entry.
    let mut replacement = doc("d1-new", "Menu v2", 30, None, DocKind::Spreadsheet, 120);
    replacement.uri = d1.uri.clone();
    index.add(replacement);
    assert_eq!(index.docs.len(), 2);
    assert!(index.docs.iter().any(|d| d.id == "d1-new"));

    // Blank rename is a no-op; trimmed rename succeeds.
    assert!(!index.rename("d1-new", "   "));
    assert!(index.rename("d1-new", "  Mess Menu Nov  "));
    assert_eq!(
        index.docs.iter().find(|d| d.id == "d1-new").unwrap().name,
        "Mess Menu Nov"
    );
    assert!(!index.rename("missing", "X"));

    // Mess menu exclusivity.
    assert!(index.set_mess_menu("d1-new", true));
    assert!(index.set_mess_menu("d2", true));
    assert!(
        !index
            .docs
            .iter()
            .find(|d| d.id == "d1-new")
            .unwrap()
            .as_mess_menu
    );
    assert!(
        index
            .docs
            .iter()
            .find(|d| d.id == "d2")
            .unwrap()
            .as_mess_menu
    );
    assert!(!index.set_mess_menu("missing", true));

    // Opened + view state.
    assert!(index.mark_opened("d2", 777));
    assert!(index.save_view("d2", 4, 1.75));
    let updated = index.docs.iter().find(|d| d.id == "d2").unwrap();
    assert_eq!(updated.last_opened_at, Some(777));
    assert_eq!(updated.page, 4);
    assert_eq!(updated.zoom, 1.75);

    // Remove returns the removed doc.
    let removed = index.remove("d2");
    assert_eq!(removed.map(|d| d.id), Some("d2".into()));
    assert_eq!(index.remove("d2"), None);
    assert_eq!(index.docs.len(), 1);
}

#[test]
fn reconcile_handles_noop_rename_in_place_move_delete_and_add() {
    let mut index = DocIndex::default();
    let mut keep_local = doc("local", "Legacy", 1, None, DocKind::Pdf, 10);
    keep_local.uri = None;
    let d1 = doc("d1", "Menu", 10, None, DocKind::Spreadsheet, 100);
    let d2 = doc("d2", "Gone", 11, None, DocKind::Pdf, 200);
    let d3 = doc("d3", "SameUri", 12, None, DocKind::Text, 30);
    index.add(keep_local);
    index.add(d1);
    index.add(d2);
    index.add(d3);

    let files = vec![
        // d1 renamed externally (different URI, same size + kind)
        FolderFile {
            uri: "content://test/d1-renamed".into(),
            name: "Nov Menu.xlsx".into(),
            size: 100,
        },
        // d3 kept same URI but renamed file name
        FolderFile {
            uri: "content://test/d3".into(),
            name: "readme.md".into(),
            size: 30,
        },
        // Brand-new file in folder
        FolderFile {
            uri: "content://test/new".into(),
            name: "Notes.pdf".into(),
            size: 55,
        },
    ];

    let res = index.reconcile(&files, 999);
    assert!(res.changed);
    assert_eq!(res.removed, 1);
    assert_eq!(res.renamed, 1);
    assert_eq!(res.added, 1);
    assert_eq!(res.docs.len(), 4);
    assert_eq!(res.docs[0].id, "local");
    assert_eq!(res.docs[1].name, "Nov Menu");
    assert_eq!(
        res.docs[1].uri.as_deref(),
        Some("content://test/d1-renamed")
    );
    assert_eq!(res.docs[2].name, "readme");
    assert_eq!(res.docs[2].kind, DocKind::Text);
    assert_eq!(res.docs[3].source, "folder");
    assert_eq!(res.docs[3].id, "doc-999-0-0");

    // Reconciling the exact same folder again is a no-op.
    let again = index.reconcile(&files, 1000);
    assert!(!again.changed);
    assert_eq!(again.removed, 0);
    assert_eq!(again.renamed, 0);
    assert_eq!(again.added, 0);
}

#[test]
fn remap_and_saved_files() {
    let mut docs = vec![doc("d1", "Menu", 10, None, DocKind::Pdf, 10)];
    let moves = HashMap::from([("content://test/d1".into(), "content://moved/d1".into())]);
    assert!(remap_docs(&mut docs, &moves));
    assert_eq!(docs[0].uri.as_deref(), Some("content://moved/d1"));
    assert!(!remap_docs(&mut docs, &moves));

    // A padded move key matches too (keys are trimmed like values), and an
    // exact key wins over a padded spelling naming a different target.
    let mut docs = vec![doc("d1", "Menu", 10, None, DocKind::Pdf, 10)];
    let moves = HashMap::from([
        ("  content://test/d1 ".into(), "content://padded/d1".into()),
        ("content://test/d1".into(), " content://exact/d1 ".into()),
    ]);
    assert!(remap_docs(&mut docs, &moves));
    assert_eq!(docs[0].uri.as_deref(), Some("content://exact/d1"));
    let mut docs = vec![doc("d1", "Menu", 10, None, DocKind::Pdf, 10)];
    let moves = HashMap::from([("  content://test/d1 ".into(), "content://padded/d1".into())]);
    assert!(remap_docs(&mut docs, &moves));
    assert_eq!(docs[0].uri.as_deref(), Some("content://padded/d1"));
}

#[test]
fn recently_opened_puts_never_opened_last_by_name() {
    assert_eq!(
        ids(query_docs(
            sample_docs(),
            DocSort::RecentlyOpened,
            String::new(),
            None
        )),
        vec!["c", "a", "d", "b"]
    );
}

#[test]
fn other_sorts() {
    assert_eq!(
        ids(query_docs(
            sample_docs(),
            DocSort::RecentlyAdded,
            String::new(),
            None
        )),
        vec!["d", "a", "c", "b"]
    );
    assert_eq!(
        ids(query_docs(
            sample_docs(),
            DocSort::NameAscending,
            String::new(),
            None
        )),
        vec!["d", "c", "a", "b"]
    );
    assert_eq!(
        ids(query_docs(
            sample_docs(),
            DocSort::NameDescending,
            String::new(),
            None
        )),
        vec!["b", "a", "c", "d"]
    );
}

#[test]
fn largest_and_type_sorts() {
    let mixed = vec![
        doc("p", "b pass", 1, None, DocKind::Pdf, 50),
        doc("i", "photo", 1, None, DocKind::Image, 900),
        doc("s", "menu", 1, None, DocKind::Spreadsheet, 50),
        doc("q", "a notes", 1, None, DocKind::Pdf, 10),
    ];
    assert_eq!(
        ids(query_docs(
            mixed.clone(),
            DocSort::Largest,
            String::new(),
            None
        )),
        vec!["i", "p", "s", "q"]
    );
    assert_eq!(
        ids(query_docs(
            mixed.clone(),
            DocSort::Type,
            String::new(),
            None
        )),
        vec!["q", "p", "i", "s"]
    );
    assert_eq!(
        ids(query_docs(
            mixed,
            DocSort::NameAscending,
            String::new(),
            Some(DocKind::Pdf)
        )),
        vec!["q", "p"]
    );
}

#[test]
fn search_ignores_case_and_spaces() {
    assert_eq!(
        ids(query_docs(
            sample_docs(),
            DocSort::NameDescending,
            "  MENU ".into(),
            None
        )),
        vec!["a"]
    );
    assert_eq!(
        ids(query_docs(
            sample_docs(),
            DocSort::RecentlyOpened,
            "e".into(),
            None
        )),
        vec!["c", "a", "d"]
    );
    assert_eq!(
        ids(query_docs(
            sample_docs(),
            DocSort::NameAscending,
            "PASS".into(),
            None
        )),
        vec!["b"]
    );
    assert!(query_docs(sample_docs(), DocSort::NameAscending, "zzz".into(), None).is_empty());
}

#[test]
fn ties_fall_back_to_name_then_id() {
    let same = vec![
        doc("2", "x", 1, None, DocKind::Pdf, 1),
        doc("1", "x", 1, None, DocKind::Pdf, 1),
        doc("3", "a", 1, None, DocKind::Pdf, 1),
    ];
    assert_eq!(
        ids(query_docs(
            same,
            DocSort::RecentlyAdded,
            String::new(),
            None
        )),
        vec!["3", "1", "2"]
    );
}

#[test]
fn the_mess_menu_is_the_newest_marked_one() {
    let mut menus = sample_docs();
    let mut m1 = doc("m1", "Menu Oct", 5, None, DocKind::Spreadsheet, 1);
    m1.as_mess_menu = true;
    let mut m2 = doc("m2", "Menu Nov", 9, None, DocKind::Spreadsheet, 1);
    m2.as_mess_menu = true;
    menus.push(m1);
    menus.push(m2);
    assert_eq!(active_mess_menu(menus).map(|d| d.id), Some("m2".into()));
    assert_eq!(active_mess_menu(sample_docs()), None);
}

#[test]
fn kind_from_extension() {
    assert_eq!(doc_kind_of("a.PDF".into()), DocKind::Pdf);
    assert_eq!(doc_kind_of("x.jpeg".into()), DocKind::Image);
    assert_eq!(doc_kind_of("menu.xlsx".into()), DocKind::Spreadsheet);
    assert_eq!(doc_kind_of("notes.md".into()), DocKind::Text);
    assert_eq!(doc_kind_of("archive.zip".into()), DocKind::File);
    assert_eq!(doc_kind_of("noext".into()), DocKind::File);
}

#[test]
fn non_finite_and_non_positive_zoom_is_rejected_and_sanitized() {
    let mut index = DocIndex::default();
    let mut bad = doc("bad", "Notes", 10, None, DocKind::Pdf, 100);
    bad.zoom = f64::NAN;
    index.add(bad);
    assert_eq!(index.docs[0].zoom, 1.0);

    for bad_zoom in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -1.5] {
        assert!(!index.save_view("bad", 3, bad_zoom), "{bad_zoom:?}");
        assert_eq!(index.docs[0].zoom, 1.0);
        assert_eq!(index.docs[0].page, 0);
    }

    // Even if a caller mutates Doc::zoom directly, encoding never emits JSON `null`.
    index.docs[0].zoom = f64::INFINITY;
    let encoded = encode_doc_index(&index.to_stored());
    assert!(!encoded.contains("\"zoom\":null"), "{encoded}");
    let reloaded = decode_doc_index(&encoded).expect("index remains valid JSON");
    assert_eq!(reloaded.docs.len(), 1);
    assert_eq!(reloaded.docs[0].zoom, 1.0);

    // A directly constructed StoredDocIndex is sanitized on encode too.
    let direct = StoredDocIndex {
        sort: "RecentlyOpened".into(),
        docs: vec![StoredDoc {
            id: "d1".into(),
            name: "Keep".into(),
            file: "d1.pdf".into(),
            uri: Some("  ".into()),
            kind: "Pdf".into(),
            size: -5,
            source: "import".into(),
            added_at: 0,
            last_opened_at: None,
            as_mess_menu: false,
            page: -2,
            zoom: f64::NAN,
        }],
    };
    let encoded = encode_doc_index(&direct);
    assert!(!encoded.contains("\"zoom\":null"), "{encoded}");
    let reloaded = decode_doc_index(&encoded).expect("valid JSON");
    assert_eq!(reloaded.docs[0].zoom, 1.0);
    assert_eq!(reloaded.docs[0].size, 0);
    assert_eq!(reloaded.docs[0].page, 0);
    assert_eq!(reloaded.docs[0].uri, None);

    // Legacy index with `"zoom": null` recovers to 1.0 instead of dropping the document.
    let legacy_null = r#"{"sort":"RecentlyOpened","docs":[{"id":"d1","name":"Keep","file":"d1.pdf","zoom":null}]}"#;
    let recovered = decode_doc_index(legacy_null).expect("recovers null zoom");
    assert_eq!(recovered.docs.len(), 1);
    assert_eq!(recovered.docs[0].zoom, 1.0);
}

#[test]
fn duplicate_ids_blank_uris_and_repeated_folder_files_stay_single() {
    // Duplicate ids: only the newest marked doc stays the mess menu.
    let mut a = doc("dup", "Menu A", 5, None, DocKind::Spreadsheet, 1);
    a.as_mess_menu = true;
    let mut b = doc("dup", "Menu B", 9, None, DocKind::Spreadsheet, 1);
    b.as_mess_menu = true;
    let mut docs = vec![a, b];
    normalize_mess_menus(&mut docs);
    assert_eq!(docs.iter().filter(|d| d.as_mess_menu).count(), 1);
    assert!(docs[1].as_mess_menu);

    // A blank URI is no identity: adding one blank-uri doc keeps the other.
    let mut index = DocIndex::default();
    let mut one = doc("one", "One", 1, None, DocKind::Pdf, 1);
    one.uri = Some(String::new());
    let mut two = doc("two", "Two", 2, None, DocKind::Pdf, 1);
    two.uri = Some("  ".into());
    index.add(one);
    index.add(two);
    assert_eq!(index.docs().len(), 2);
    assert!(index.docs().iter().all(|d| d.uri.is_none()));

    // A folder listing repeating a URI joins it once; blank URIs never join.
    let file = FolderFile {
        uri: "content://test/a".into(),
        name: "a.pdf".into(),
        size: 3,
    };
    let blank = FolderFile {
        uri: String::new(),
        name: "b.pdf".into(),
        size: 3,
    };
    let res = index.reconcile(&[file.clone(), file, blank], 100);
    assert_eq!(res.added, 1);
    assert_eq!(
        index
            .docs()
            .iter()
            .filter(|d| d.uri.as_deref() == Some("content://test/a"))
            .count(),
        1
    );
}

#[test]
fn set_mess_menu_with_duplicate_ids_marks_only_one() {
    let mut a = doc("dup", "Menu A", 5, None, DocKind::Spreadsheet, 1);
    let mut b = doc("dup", "Menu B", 9, None, DocKind::Spreadsheet, 1);
    a.uri = Some("content://test/a".into());
    b.uri = Some("content://test/b".into());
    let mut docs = vec![a, b];
    assert!(set_mess_menu(&mut docs, "dup", true));
    assert_eq!(docs.iter().filter(|d| d.as_mess_menu).count(), 1);
    assert!(docs[0].as_mess_menu);
    // Unmarking the id leaves no duplicate marked either.
    docs[1].as_mess_menu = true;
    assert!(set_mess_menu(&mut docs, "dup", false));
    assert_eq!(docs.iter().filter(|d| d.as_mess_menu).count(), 0);
}

#[test]
fn reconcile_syncs_size_of_a_file_replaced_in_place() {
    let mut index = DocIndex::default();
    index.add(doc("d1", "Menu", 10, None, DocKind::Spreadsheet, 100));
    // Same URI and file name, different size: replaced externally.
    let files = vec![FolderFile {
        uri: "content://test/d1".into(),
        name: "d1.pdf".into(),
        size: 250,
    }];
    let res = index.reconcile(&files, 999);
    assert!(res.changed);
    assert_eq!(res.docs[0].size, 250);
    // And the next reconcile of the same listing is a no-op again.
    assert!(!index.reconcile(&files, 1000).changed);
}

#[test]
fn reconcile_does_not_infer_a_rename_from_zero_or_ambiguous_sizes() {
    // Zero size (also "unknown" from the platform listers): the appearing
    // spreadsheet must not inherit the missing menu's mark or id.
    let mut index = DocIndex::default();
    let mut menu = doc("menu", "Menu", 10, None, DocKind::Spreadsheet, 0);
    menu.as_mess_menu = true;
    index.add(menu);
    let res = index.reconcile(
        &[FolderFile {
            uri: "content://test/other".into(),
            name: "Other.xlsx".into(),
            size: 0,
        }],
        999,
    );
    assert_eq!((res.removed, res.renamed, res.added), (1, 0, 1));
    assert!(res.docs.iter().all(|d| !d.as_mess_menu && d.id != "menu"));

    // Ambiguous: two missing PDFs and one appearing PDF of the same size —
    // no first-match inheritance; both missing go, the file joins as new.
    let mut index = DocIndex::default();
    index.add(doc("p1", "One", 10, None, DocKind::Pdf, 100));
    index.add(doc("p2", "Two", 11, None, DocKind::Pdf, 100));
    let res = index.reconcile(
        &[FolderFile {
            uri: "content://test/new".into(),
            name: "New.pdf".into(),
            size: 100,
        }],
        999,
    );
    assert_eq!((res.removed, res.renamed, res.added), (2, 0, 1));
    assert_eq!(res.docs[0].source, "folder");

    // Ambiguous the other way: one missing, two appearing of that size.
    let mut index = DocIndex::default();
    index.add(doc("p1", "One", 10, None, DocKind::Pdf, 100));
    let res = index.reconcile(
        &[
            FolderFile {
                uri: "content://test/a".into(),
                name: "A.pdf".into(),
                size: 100,
            },
            FolderFile {
                uri: "content://test/b".into(),
                name: "B.pdf".into(),
                size: 100,
            },
        ],
        999,
    );
    assert_eq!((res.removed, res.renamed, res.added), (1, 0, 2));
}

#[test]
fn reconcile_keeps_a_blank_uri_doc_as_local() {
    let mut index = DocIndex::default();
    let mut local = doc("local", "Legacy", 1, None, DocKind::Pdf, 10);
    local.uri = Some("  ".into());
    // Directly, not via `add` (which already cleans): a restored index can
    // carry a blank URI into reconcile.
    index.docs.push(local);
    let res = index.reconcile(&[], 999);
    assert_eq!(res.removed, 0);
    assert_eq!(res.docs.len(), 1);
    assert_eq!(res.docs[0].uri, None);
}

#[test]
fn add_marked_menu_unmarks_the_previous_one_and_padded_uris_match() {
    let mut index = DocIndex::default();
    let mut old = doc("old", "Old menu", 10, None, DocKind::Spreadsheet, 100);
    old.as_mess_menu = true;
    index.add(old);
    // Newer mark wins even when its added_at is older than the old menu's.
    let mut new = doc("new", "New menu", 5, None, DocKind::Spreadsheet, 100);
    new.as_mess_menu = true;
    new.uri = Some("  content://test/new  ".into());
    index.add(new);
    assert_eq!(index.docs().iter().filter(|d| d.as_mess_menu).count(), 1);
    assert_eq!(index.active_mess_menu().map(|d| d.id), Some("new".into()));
    assert_eq!(index.docs()[1].uri.as_deref(), Some("content://test/new"));

    // A padded stored URI matches the folder listing instead of looking deleted,
    // and a duplicate-URI twin does not keep the file in the index twice.
    let mut twin = index.docs()[1].clone();
    twin.id = "twin".into();
    twin.uri = Some(" content://test/new ".into());
    index.docs.push(twin);
    let res = index.reconcile(
        &[FolderFile {
            uri: "content://test/new".into(),
            name: "new.xlsx".into(),
            size: 100,
        }],
        999,
    );
    assert_eq!(
        res.docs
            .iter()
            .filter(|d| d.uri.as_deref() == Some("content://test/new"))
            .count(),
        1
    );
}

#[test]
fn duplicate_id_reducers_act_on_every_twin_and_negative_page_is_rejected() {
    let mut a = doc("dup", "A", 1, None, DocKind::Pdf, 1);
    a.uri = Some("content://test/a".into());
    let mut b = doc("dup", "B", 2, None, DocKind::Pdf, 1);
    b.uri = Some("content://test/b".into());
    let mut docs = vec![a, b];
    assert!(rename_doc(&mut docs, "dup", "Renamed"));
    assert!(docs.iter().all(|d| d.name == "Renamed"));
    // Same name again is not a change.
    assert!(!rename_doc(&mut docs, "dup", " Renamed "));
    assert!(mark_opened(&mut docs, "dup", 42));
    assert!(docs.iter().all(|d| d.last_opened_at == Some(42)));
    assert!(!save_view(&mut docs, "dup", -1, 1.5));
    assert!(docs.iter().all(|d| d.page == 0 && d.zoom == 1.0));
    assert!(save_view(&mut docs, "dup", 3, 1.5));
    assert!(docs.iter().all(|d| d.page == 3));
    assert_eq!(
        remove_doc(&mut docs, "dup").map(|d| d.id),
        Some("dup".into())
    );
    assert!(docs.is_empty());
}

#[test]
fn unknown_size_blank_uri_negative_size_and_blank_remap_target() {
    // A 0 listing size is "unknown": it must not erase a known size.
    let mut index = DocIndex::default();
    index.add(doc("d1", "Menu", 10, None, DocKind::Spreadsheet, 100));
    let res = index.reconcile(
        &[FolderFile {
            uri: "content://test/d1".into(),
            name: "d1.pdf".into(),
            size: 0,
        }],
        999,
    );
    assert_eq!(res.docs[0].size, 100);

    // Negative sizes never enter or leave the index.
    let mut bad = doc("bad", "Bad", 1, None, DocKind::Pdf, -50);
    bad.uri = Some("content://test/bad".into());
    index.add(bad);
    assert!(index.docs().iter().all(|d| d.size >= 0));
    assert!(index.to_stored().docs.iter().all(|d| d.size >= 0));

    // A whitespace-only stored URI is no URI.
    let stored = decode_doc_index(
        r#"{"sort":"","docs":[{"id":"d1","name":"Keep","file":"d1.pdf","uri":"   "}]}"#,
    )
    .unwrap();
    assert_eq!(stored.docs[0].uri, None);

    // A blank exact remap target does not shadow a padded real one.
    let mut docs = vec![doc("d1", "Menu", 10, None, DocKind::Pdf, 10)];
    let moves = HashMap::from([
        ("content://test/d1".into(), "  ".into()),
        (" content://test/d1 ".into(), "content://moved/d1".into()),
    ]);
    assert!(remap_docs(&mut docs, &moves));
    assert_eq!(docs[0].uri.as_deref(), Some("content://moved/d1"));
}
