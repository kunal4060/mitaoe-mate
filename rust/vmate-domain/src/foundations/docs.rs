//! Pure Docs library domain types, codecs (`docs/index.json`, `docs/downloads.json`) and
//! reducers (sort, filter, add, rename, remove, remap, mess-menu selection, folder reconciliation).
//! Zero filesystem or SAF I/O.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// An ERP download DownloadManager is still fetching, to save as `name` from `source` once done.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct PendingDownload {
    pub id: i64,
    pub source: String,
    pub name: String,
}

/// What Docs can show a file as, from its extension; anything else is a plain [`DocKind::File`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum DocKind {
    Pdf,
    Image,
    Spreadsheet,
    Text,
    File,
}

impl DocKind {
    pub fn as_stored(self) -> &'static str {
        match self {
            Self::Pdf => "Pdf",
            Self::Image => "Image",
            Self::Spreadsheet => "Spreadsheet",
            Self::Text => "Text",
            Self::File => "File",
        }
    }

    pub fn from_stored(name: &str) -> Option<Self> {
        match name {
            "Pdf" => Some(Self::Pdf),
            "Image" => Some(Self::Image),
            "Spreadsheet" => Some(Self::Spreadsheet),
            "Text" => Some(Self::Text),
            "File" => Some(Self::File),
            _ => None,
        }
    }
}

/// Extension-based kind for `file_name` (case-insensitive).
#[cfg_attr(feature = "ffi", boltffi::export)]
pub fn doc_kind_of(file_name: String) -> DocKind {
    kind_of(&file_name)
}

/// [`doc_kind_of`] on a borrowed name.
pub fn kind_of(file_name: &str) -> DocKind {
    let Some((before, ext)) = file_name.rsplit_once('.') else {
        return DocKind::File;
    };
    if before.is_empty() {
        // A hidden name like `.pdf` has no stem (see `stem_of`): the dot
        // does not start an extension.
        return DocKind::File;
    }
    match ext.to_ascii_lowercase().as_str() {
        "pdf" => DocKind::Pdf,
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" => DocKind::Image,
        "xlsx" | "xlsm" | "xls" | "ods" => DocKind::Spreadsheet,
        "xml" | "html" | "htm" | "txt" | "json" | "md" | "csv" => DocKind::Text,
        _ => DocKind::File,
    }
}

/// File name without its trailing extension (keeps hidden names like `.env` intact).
pub fn stem_of(file_name: &str) -> String {
    match file_name.rsplit_once('.') {
        Some((before, _)) if !before.is_empty() => before.to_owned(),
        _ => file_name.to_owned(),
    }
}

/// Docs library sort options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum DocSort {
    #[default]
    RecentlyOpened,
    RecentlyAdded,
    NameAscending,
    NameDescending,
    Largest,
    Type,
}

impl DocSort {
    pub fn as_stored(self) -> &'static str {
        match self {
            Self::RecentlyOpened => "RecentlyOpened",
            Self::RecentlyAdded => "RecentlyAdded",
            Self::NameAscending => "NameAscending",
            Self::NameDescending => "NameDescending",
            Self::Largest => "Largest",
            Self::Type => "Type",
        }
    }

    pub fn from_stored(name: &str) -> Self {
        match name {
            "RecentlyOpened" => Self::RecentlyOpened,
            "RecentlyAdded" => Self::RecentlyAdded,
            "NameAscending" => Self::NameAscending,
            "NameDescending" => Self::NameDescending,
            "Largest" => Self::Largest,
            "Type" => Self::Type,
            _ => Self::RecentlyOpened,
        }
    }
}

#[cfg_attr(feature = "ffi", boltffi::data(impl))]
impl DocSort {
    /// The sort menu's text.
    pub fn label(&self) -> String {
        match self {
            Self::RecentlyOpened => "Recently opened",
            Self::RecentlyAdded => "Recently added",
            Self::NameAscending => "Name A–Z",
            Self::NameDescending => "Name Z–A",
            Self::Largest => "Largest first",
            Self::Type => "Type",
        }
        .to_owned()
    }
}

/// One saved document in the student's download folder.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct Doc {
    pub id: String,
    pub name: String,
    pub file: String,
    /// `None` only for a document still in app storage from before migration.
    pub uri: Option<String>,
    pub kind: DocKind,
    pub size: i64,
    pub source: String,
    pub added_at: i64,
    pub last_opened_at: Option<i64>,
    /// A spreadsheet read as the mess menu instead of a table; the file is unchanged.
    pub as_mess_menu: bool,
    /// Where the viewer was left.
    pub page: i32,
    pub zoom: f64,
}

/// On-disk Docs index (`files/docs/index.json`): the library's sort and every document, newest last.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct StoredDocIndex {
    /// The `DocSort` name; empty or unknown falls back to the default.
    #[serde(default)]
    pub sort: String,
    /// Read one by one: a malformed document entry is dropped rather than the whole index.
    #[serde(default, deserialize_with = "readable_docs")]
    pub docs: Vec<StoredDoc>,
}

/// On-disk representation of one saved document, preserving legacy JSON field compatibility.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
#[serde(rename_all = "camelCase")]
pub struct StoredDoc {
    pub id: String,
    pub name: String,
    /// File name in the download folder (kind and type derive from it when omitted).
    pub file: String,
    /// `None` only for a document still in app storage from before migration. Older apps wrote
    /// `""` and read a missing field as `""`, so `None` is omitted on write and `""` decodes as `None`.
    #[serde(
        default,
        deserialize_with = "blank_is_none",
        skip_serializing_if = "Option::is_none"
    )]
    pub uri: Option<String>,
    /// The `DocKind` name; empty or unknown derives from [`StoredDoc::file`].
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub size: i64,
    #[serde(default = "default_source")]
    pub source: String,
    #[serde(default)]
    pub added_at: i64,
    #[serde(default)]
    pub last_opened_at: Option<i64>,
    #[serde(default)]
    pub as_mess_menu: bool,
    #[serde(default)]
    pub page: i32,
    #[serde(default = "default_zoom", deserialize_with = "deserialize_zoom")]
    pub zoom: f64,
}

fn default_source() -> String {
    "import".to_owned()
}

fn default_zoom() -> f64 {
    1.0
}

fn sanitize_zoom(zoom: f64) -> f64 {
    if zoom.is_finite() && zoom > 0.0 {
        zoom
    } else {
        default_zoom()
    }
}

fn deserialize_zoom<'de, D: serde::Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    Ok(Option::<f64>::deserialize(d)?.map_or_else(default_zoom, sanitize_zoom))
}

fn blank_is_none<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Ok(Option::<String>::deserialize(d)?
        .map(|uri| uri.trim().to_owned())
        .filter(|uri| !uri.is_empty()))
}

fn readable_docs<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<StoredDoc>, D::Error> {
    let docs = Vec::<Value>::deserialize(d)?;
    Ok(docs
        .into_iter()
        .filter_map(|doc| serde_json::from_value(doc).ok())
        .collect())
}

/// A file the app saved in the download folder, so a folder change moves it (and only it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct StoredSavedFile {
    #[serde(default)]
    pub uri: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub mime: String,
}

impl From<StoredDoc> for Doc {
    fn from(stored: StoredDoc) -> Self {
        let kind = DocKind::from_stored(&stored.kind).unwrap_or_else(|| kind_of(&stored.file));
        Self {
            id: stored.id,
            name: stored.name,
            file: stored.file,
            uri: clean_uri(stored.uri),
            kind,
            size: stored.size.max(0),
            source: stored.source,
            added_at: stored.added_at,
            last_opened_at: stored.last_opened_at,
            as_mess_menu: stored.as_mess_menu,
            page: stored.page.max(0),
            zoom: sanitize_zoom(stored.zoom),
        }
    }
}

impl From<&Doc> for StoredDoc {
    fn from(doc: &Doc) -> Self {
        Self {
            id: doc.id.clone(),
            name: doc.name.clone(),
            file: doc.file.clone(),
            uri: clean_uri(doc.uri.clone()),
            kind: doc.kind.as_stored().to_owned(),
            size: doc.size.max(0),
            source: doc.source.clone(),
            added_at: doc.added_at,
            last_opened_at: doc.last_opened_at,
            as_mess_menu: doc.as_mess_menu,
            page: doc.page.max(0),
            zoom: sanitize_zoom(doc.zoom),
        }
    }
}

/// One file observed in the download folder by a SAF listing, for [`reconcile_docs`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct FolderFile {
    pub uri: String,
    pub name: String,
    pub size: i64,
}

/// Result of catching up the Docs index with external folder changes.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct DocReconcile {
    pub changed: bool,
    pub docs: Vec<Doc>,
    pub removed: u32,
    pub renamed: u32,
    pub added: u32,
}

/// Decodes a [`StoredDocIndex`] from JSON; returns `None` when unreadable.
pub fn decode_doc_index(raw: &str) -> Option<StoredDocIndex> {
    serde_json::from_str(raw).ok()
}

/// Encodes a [`StoredDocIndex`] to JSON. Fields are sanitized first, so a
/// directly constructed index (non-finite zoom, negative size/page, blank
/// URI) never writes `null` zoom or other values the reader must repair.
pub fn encode_doc_index(index: &StoredDocIndex) -> String {
    let mut index = index.clone();
    for doc in &mut index.docs {
        doc.zoom = sanitize_zoom(doc.zoom);
        doc.size = doc.size.max(0);
        doc.page = doc.page.max(0);
        doc.uri = clean_uri(doc.uri.take());
    }
    serde_json::to_string(&index).unwrap_or_default()
}

/// Filters `docs` by case-insensitive substring `query` and optional `kind`, sorted by `sort`
/// with ties broken by lowercase name then id.
#[cfg_attr(feature = "ffi", boltffi::export)]
pub fn query_docs(docs: Vec<Doc>, sort: DocSort, query: String, kind: Option<DocKind>) -> Vec<Doc> {
    query_slice(&docs, sort, &query, kind)
}

/// [`query_docs`] over borrowed docs.
pub fn query_slice(docs: &[Doc], sort: DocSort, query: &str, kind: Option<DocKind>) -> Vec<Doc> {
    let needle = query.trim().to_lowercase();
    let mut filtered: Vec<Doc> = docs
        .iter()
        .filter(|d| {
            d.name.to_lowercase().contains(&needle) && kind.is_none_or(|wanted| d.kind == wanted)
        })
        .cloned()
        .collect();
    filtered.sort_by(|a, b| compare_docs(a, b, sort));
    filtered
}

fn compare_docs(a: &Doc, b: &Doc, sort: DocSort) -> Ordering {
    let primary = match sort {
        // Never-opened documents go last.
        DocSort::RecentlyOpened => match (a.last_opened_at, b.last_opened_at) {
            (Some(ta), Some(tb)) => tb.cmp(&ta),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        },
        DocSort::RecentlyAdded => b.added_at.cmp(&a.added_at),
        DocSort::NameAscending => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        DocSort::NameDescending => b.name.to_lowercase().cmp(&a.name.to_lowercase()),
        DocSort::Largest => b.size.cmp(&a.size),
        DocSort::Type => a.kind.cmp(&b.kind),
    };
    primary
        .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        .then_with(|| a.id.cmp(&b.id))
}

/// The mess menu in use: the one document marked as the menu (the newest, for an index saved
/// while several could be).
#[cfg_attr(feature = "ffi", boltffi::export)]
pub fn active_mess_menu(docs: Vec<Doc>) -> Option<Doc> {
    newest_mess_menu(&docs)
}

/// [`active_mess_menu`] over borrowed docs.
pub fn newest_mess_menu(docs: &[Doc]) -> Option<Doc> {
    let mut best: Option<&Doc> = None;
    for doc in docs.iter().filter(|d| d.as_mess_menu) {
        if best.is_none_or(|b| doc.added_at > b.added_at) {
            best = Some(doc);
        }
    }
    best.cloned()
}

/// Ensures at most one document is marked as the mess menu (the newest by `added_at`).
/// By position, not id: a restored index with duplicate ids must not keep two menus.
pub fn normalize_mess_menus(docs: &mut [Doc]) {
    let mut keep: Option<usize> = None;
    for (i, doc) in docs.iter().enumerate() {
        if doc.as_mess_menu
            && keep.is_none_or(|k| docs.get(k).is_none_or(|kept| doc.added_at > kept.added_at))
        {
            keep = Some(i);
        }
    }
    if let Some(keep) = keep {
        for (i, doc) in docs.iter_mut().enumerate() {
            doc.as_mess_menu = i == keep;
        }
    }
}

/// A blank URI is no URI (older apps wrote `""`): it must never act as a shared
/// identity that makes unrelated documents replace or remap onto each other.
fn clean_uri(uri: Option<String>) -> Option<String> {
    // Trimmed, not just blank-checked: a padded URI would never match the
    // folder listing or a remap key, so the doc would look deleted/moved.
    uri.map(|uri| uri.trim().to_owned())
        .filter(|uri| !uri.is_empty())
}

/// Pure in-memory Docs index state (sort order, documents, monotonic reconcile counter).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DocIndex {
    sort: DocSort,
    docs: Vec<Doc>,
    reconcile_counter: u64,
}

impl DocIndex {
    /// Builds a normalized [`DocIndex`] from a decoded [`StoredDocIndex`].
    pub fn from_stored(stored: StoredDocIndex) -> Self {
        let mut docs: Vec<Doc> = stored.docs.into_iter().map(Doc::from).collect();
        normalize_mess_menus(&mut docs);
        Self {
            sort: DocSort::from_stored(&stored.sort),
            docs,
            reconcile_counter: 0,
        }
    }

    /// Replaces sort order and documents from `stored` while keeping the reconcile counter.
    pub fn load_stored(&mut self, stored: StoredDocIndex) {
        let mut docs: Vec<Doc> = stored.docs.into_iter().map(Doc::from).collect();
        normalize_mess_menus(&mut docs);
        self.sort = DocSort::from_stored(&stored.sort);
        self.docs = docs;
    }

    /// Serializes this index into its on-disk [`StoredDocIndex`] shape.
    pub fn to_stored(&self) -> StoredDocIndex {
        StoredDocIndex {
            sort: self.sort.as_stored().to_owned(),
            docs: self.docs.iter().map(StoredDoc::from).collect(),
        }
    }

    pub fn sort(&self) -> DocSort {
        self.sort
    }

    pub fn docs(&self) -> &[Doc] {
        &self.docs
    }

    pub fn set_sort(&mut self, sort: DocSort) {
        self.sort = sort;
    }

    pub fn query(&self, sort: DocSort, query: &str, kind: Option<DocKind>) -> Vec<Doc> {
        query_slice(&self.docs, sort, query, kind)
    }

    pub fn active_mess_menu(&self) -> Option<Doc> {
        newest_mess_menu(&self.docs)
    }

    pub fn add(&mut self, doc: Doc) {
        add_doc(&mut self.docs, doc);
    }

    pub fn rename(&mut self, id: &str, name: &str) -> bool {
        rename_doc(&mut self.docs, id, name)
    }

    pub fn remove(&mut self, id: &str) -> Option<Doc> {
        remove_doc(&mut self.docs, id)
    }

    pub fn set_mess_menu(&mut self, id: &str, on: bool) -> bool {
        set_mess_menu(&mut self.docs, id, on)
    }

    pub fn mark_opened(&mut self, id: &str, now_ms: i64) -> bool {
        mark_opened(&mut self.docs, id, now_ms)
    }

    pub fn save_view(&mut self, id: &str, page: i32, zoom: f64) -> bool {
        save_view(&mut self.docs, id, page, zoom)
    }

    pub fn remap(&mut self, moves: &HashMap<String, String>) -> bool {
        remap_docs(&mut self.docs, moves)
    }

    pub fn reconcile(&mut self, files: &[FolderFile], now_ms: i64) -> DocReconcile {
        reconcile_docs(&mut self.docs, &mut self.reconcile_counter, files, now_ms)
    }
}

/// Adds or replaces `doc` (matching by `id` or non-empty `uri`).
pub fn add_doc(docs: &mut Vec<Doc>, mut doc: Doc) {
    doc.size = doc.size.max(0);
    doc.zoom = sanitize_zoom(doc.zoom);
    doc.page = doc.page.max(0);
    doc.uri = clean_uri(doc.uri);
    for existing in docs.iter_mut() {
        existing.uri = clean_uri(existing.uri.take());
    }
    docs.retain(|existing| existing.id != doc.id && (doc.uri.is_none() || existing.uri != doc.uri));
    // At most one mess menu (see `normalize_mess_menus`): adding a marked
    // doc unmarks the rest, or the older menu can stay the active one.
    if doc.as_mess_menu {
        for existing in docs.iter_mut() {
            existing.as_mess_menu = false;
        }
    }
    docs.push(doc);
}

/// Renames `id` to trimmed `name` (blank keeps the old name); returns whether the index changed.
/// Every entry with `id` is renamed: a restored index can carry duplicate ids, and
/// renaming only the first would leave its twin under the old name.
pub fn rename_doc(docs: &mut [Doc], id: &str, name: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return false;
    }
    let mut changed = false;
    for doc in docs.iter_mut().filter(|d| d.id == id) {
        if doc.name != trimmed {
            doc.name = trimmed.to_owned();
            changed = true;
        }
    }
    changed
}

/// Removes `id` from `docs`, returning the first removed [`Doc`] if present.
/// Duplicate-id entries go too, or the deleted document resurfaces as its twin.
pub fn remove_doc(docs: &mut Vec<Doc>, id: &str) -> Option<Doc> {
    let pos = docs.iter().position(|d| d.id == id)?;
    let removed = docs.remove(pos);
    docs.retain(|d| d.id != id);
    Some(removed)
}

/// Marks `id` as the sole mess menu (or unmarks it); returns whether `id` existed.
/// By position, like [`normalize_mess_menus`]: a restored index with duplicate
/// ids must not end up with two marked menus when marking one of them.
pub fn set_mess_menu(docs: &mut [Doc], id: &str, on: bool) -> bool {
    let Some(pos) = docs.iter().position(|d| d.id == id) else {
        return false;
    };
    for (i, doc) in docs.iter_mut().enumerate() {
        if i == pos {
            doc.as_mess_menu = on;
        } else if on || doc.id == id {
            doc.as_mess_menu = false;
        }
    }
    true
}

/// Records `now_ms` as when `id` was last opened; returns whether `id` existed.
/// Duplicate-id entries are all marked, like [`rename_doc`].
pub fn mark_opened(docs: &mut [Doc], id: &str, now_ms: i64) -> bool {
    let mut found = false;
    for doc in docs.iter_mut().filter(|d| d.id == id) {
        doc.last_opened_at = Some(now_ms);
        found = true;
    }
    found
}

/// Saves viewer `page` and `zoom` for `id`; rejects a negative `page` and
/// non-finite or non-positive `zoom` so `docs/index.json` never serializes
/// `null` or a page the viewer cannot show. Returns whether the document was updated.
pub fn save_view(docs: &mut [Doc], id: &str, page: i32, zoom: f64) -> bool {
    if page < 0 || !zoom.is_finite() || zoom <= 0.0 {
        return false;
    }
    let mut found = false;
    for doc in docs.iter_mut().filter(|d| d.id == id) {
        doc.page = page;
        doc.zoom = zoom;
        found = true;
    }
    found
}

/// Remaps document URIs after a download-folder move (`old_uri -> new_uri`).
pub fn remap_docs(docs: &mut [Doc], moves: &HashMap<String, String>) -> bool {
    // Keys and values are matched/stored trimmed, like `clean_uri`: a padded
    // URI on either side must not miss the move or be persisted. An exact key
    // wins over a padded spelling of it; among padded spellings the smallest
    // key wins, so the result never depends on hash iteration order.
    let mut padded: Vec<(&str, &str)> = moves
        .iter()
        .map(|(old, new)| (old.trim(), new.as_str()))
        .filter(|(old, _)| !old.is_empty())
        .collect();
    padded.sort_unstable();
    let mut changed = false;
    for doc in docs {
        let cleaned = clean_uri(doc.uri.clone());
        if cleaned != doc.uri {
            changed = true;
        }
        doc.uri = cleaned;
        if let Some(uri) = doc.uri.as_deref()
            && let Some(new_uri) = moves
                .get(uri)
                .map(|new| new.trim())
                .filter(|new_uri| !new_uri.is_empty())
                .or_else(|| {
                    // A blank exact target is no move at all; it must not
                    // shadow a padded spelling naming a real target.
                    padded
                        .iter()
                        .filter(|(old, _)| *old == uri)
                        .map(|(_, new)| new.trim())
                        .find(|new_uri| !new_uri.is_empty())
                })
            && new_uri != uri
        {
            doc.uri = Some(new_uri.to_owned());
            changed = true;
        }
    }
    changed
}

/// Catches up `docs` with external edits in the download folder: removes deleted files, matches
/// renames by size and kind, and adds newly appearing files with source `"folder"`. A rename is
/// only inferred when the size is positive (zero is also how the platform listers report an
/// unknown size) and the size+kind pair is unambiguous on both sides — otherwise the missing
/// document is removed and the appearing file joins as new, rather than an unrelated file
/// inheriting the missing document's id, view state or mess-menu mark by first match.
pub fn reconcile_docs(
    docs: &mut Vec<Doc>,
    reconcile_counter: &mut u64,
    files: &[FolderFile],
    now_ms: i64,
) -> DocReconcile {
    // A listing can repeat a URI (or carry a blank one): first wins, so one
    // folder file can never join the index twice under two ids. URIs are
    // compared trimmed everywhere, like `clean_uri`.
    let mut seen_uris: HashSet<&str> = HashSet::new();
    let files: Vec<&FolderFile> = files
        .iter()
        .filter(|f| {
            let uri = f.uri.trim();
            !uri.is_empty() && seen_uris.insert(uri)
        })
        .collect();
    let by_uri: HashMap<&str, &FolderFile> = files.iter().map(|f| (f.uri.trim(), *f)).collect();
    let known: HashSet<&str> = docs
        .iter()
        .filter_map(|d| d.uri.as_deref().map(str::trim))
        .filter(|uri| !uri.is_empty())
        .collect();
    let mut added: Vec<&FolderFile> = files
        .iter()
        .copied()
        .filter(|f| !known.contains(f.uri.trim()))
        .collect();
    // How many missing documents / appearing files share each positive
    // size+kind: a rename match needs exactly one of each (see above).
    let mut missing_counts: HashMap<(i64, &'static str), usize> = HashMap::new();
    for d in docs.iter() {
        let Some(uri) = d
            .uri
            .as_deref()
            .map(str::trim)
            .filter(|uri| !uri.is_empty())
        else {
            continue;
        };
        if d.size > 0 && !by_uri.contains_key(uri) {
            *missing_counts
                .entry((d.size, d.kind.as_stored()))
                .or_default() += 1;
        }
    }
    let mut added_counts: HashMap<(i64, &'static str), usize> = HashMap::new();
    for f in &added {
        if f.size > 0 {
            *added_counts
                .entry((f.size, kind_of(&f.name).as_stored()))
                .or_default() += 1;
        }
    }
    let mut renamed = 0u32;
    let mut removed = 0u32;
    let mut kept: Vec<Doc> = Vec::with_capacity(docs.len());
    // A restored index can carry two docs for one URI; first wins, like the
    // listing dedup above, or one folder file stays in the index twice.
    let mut kept_uris: HashSet<&str> = HashSet::new();

    for d in docs.iter() {
        // A blank URI is no URI (see `clean_uri`): a local document, kept
        // like a `None` one instead of being matched or removed by it.
        let Some(uri) = d
            .uri
            .as_deref()
            .map(str::trim)
            .filter(|uri| !uri.is_empty())
        else {
            let mut local = d.clone();
            local.uri = None;
            kept.push(local);
            continue;
        };
        if !kept_uris.insert(uri) {
            removed = removed.saturating_add(1);
            continue;
        }
        if let Some(file) = by_uri.get(uri) {
            let mut updated = d.clone();
            updated.uri = Some(uri.to_owned());
            if file.name != d.file {
                updated.file = file.name.clone();
                updated.name = stem_of(&file.name);
                updated.kind = kind_of(&file.name);
            }
            // The file may have been replaced in place under the same URI
            // and name: sync the size, or Largest sorting and later rename
            // matching keep using the stale one forever. A non-positive
            // listing size is "unknown" (zero included, as above), never
            // an overwrite of a known size.
            if file.size > 0 {
                updated.size = file.size;
            }
            kept.push(updated);
        } else if d.size > 0
            && missing_counts.get(&(d.size, d.kind.as_stored())) == Some(&1)
            && added_counts.get(&(d.size, d.kind.as_stored())) == Some(&1)
            && let Some(pos) = added
                .iter()
                .position(|f| f.size == d.size && kind_of(&f.name) == d.kind)
        {
            let moved = added.remove(pos);
            renamed = renamed.saturating_add(1);
            let mut updated = d.clone();
            updated.uri = Some(moved.uri.trim().to_owned());
            updated.file = moved.name.clone();
            updated.name = stem_of(&moved.name);
            kept.push(updated);
        } else {
            removed = removed.saturating_add(1);
        }
    }

    let mut joined: Vec<Doc> = Vec::with_capacity(added.len());
    for (i, f) in added.into_iter().enumerate() {
        let counter = *reconcile_counter;
        *reconcile_counter = reconcile_counter.saturating_add(1);
        joined.push(Doc {
            id: format!("doc-{now_ms}-{counter}-{i}"),
            name: stem_of(&f.name),
            file: f.name.clone(),
            uri: Some(f.uri.trim().to_owned()),
            kind: kind_of(&f.name),
            // A negative listing size is "unknown", stored as zero.
            size: f.size.max(0),
            source: "folder".to_owned(),
            added_at: now_ms,
            last_opened_at: None,
            as_mess_menu: false,
            page: 0,
            zoom: 1.0,
        });
    }

    let added_count = u32::try_from(joined.len()).unwrap_or(u32::MAX);
    if removed == 0 && renamed == 0 && joined.is_empty() && kept == *docs {
        return DocReconcile {
            changed: false,
            docs: docs.clone(),
            removed: 0,
            renamed: 0,
            added: 0,
        };
    }
    kept.extend(joined);
    *docs = kept;
    DocReconcile {
        changed: true,
        docs: docs.clone(),
        removed,
        renamed,
        added: added_count,
    }
}

#[cfg(test)]
mod tests;
