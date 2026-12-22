//! A downloadable file link for Android's DownloadManager, minted by a
//! page fetch that needs the session cookie. Docs downloads ride on it;
//! it outlived the outing pass that first needed it.

/// A file for DownloadManager. `url` (contains CSRF token) and
/// `cookie` are secrets and are redacted in `Debug`.
#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct FileLink {
    pub url: String,
    pub cookie: String,
    pub name: String,
    pub mime: Option<String>,
}

impl std::fmt::Debug for FileLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileLink")
            .field("name", &self.name)
            .field("mime", &self.mime)
            .finish_non_exhaustive()
    }
}
