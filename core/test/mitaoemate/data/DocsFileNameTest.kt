package mitaoemate.data

import kotlin.test.Test
import kotlin.test.assertEquals
import mitaoemate.core.Doc
import mitaoemate.core.FileLink
import mitaoemate.core.FolderFile

class DocsFileNameTest {
    // fileNameOf is the only member under test; the rest are inert stubs.
    private val library = object : DocLibrary() {
        override fun mimeOf(fileName: String, fallback: String?): String = fallback ?: "application/octet-stream"
        override fun extensionOf(mime: String): String? = if (mime == "application/pdf") "pdf" else null
        override fun exists(doc: Doc): Boolean = false
        override fun readBytes(doc: Doc): ByteArray = ByteArray(0)
        override fun pathOf(doc: Doc): String? = null
        override suspend fun deleteFile(uri: String) = Unit
        override fun listFiles(): List<FolderFile>? = null
        override suspend fun save(name: String, mime: String?, bytes: ByteArray, source: String, id: String?, flow: String?): Doc =
            error("unused")
        override suspend fun download(id: String, source: String, flow: String, reuse: Boolean, link: suspend () -> FileLink): Pair<Doc, Boolean> =
            error("unused")
    }

    @Test
    fun `ordinary names are preserved`() {
        assertEquals("menu.xlsx", library.fileNameOf("menu.xlsx", null))
        assertEquals("archive.tar.gz", library.fileNameOf("archive.tar.gz", null))
        assertEquals("notes", library.fileNameOf("notes", null))
        assertEquals("pass.pdf", library.fileNameOf("pass", "application/pdf"))
        // A MIME with parameters still names its type (Android's MimeTypeMap
        // would not recognise the parameterised spelling on its own).
        assertEquals("pass.pdf", library.fileNameOf("pass", "Application/PDF; charset=binary"))
        assertEquals("b_pass.pdf", library.fileNameOf("a/b:pass", "application/pdf"))
        // A longer plain extension is part of the name, not dropped with the stem
        // truncated at the dot ("notes.markdown" used to land as "notes").
        assertEquals("notes.markdown", library.fileNameOf("notes.markdown", null))
        assertEquals("backup.20261221", library.fileNameOf("backup.20261221", null))
    }

    @Test
    fun `extension cannot smuggle controls or separators`() {
        // A newline in the extension would break the staged-import sidecar's line format.
        assertEquals("file.pdf", library.fileNameOf("file.p\nf", "application/pdf"))
        assertEquals("file.pdf", library.fileNameOf("file.p:f", "application/pdf"))
        assertEquals("file", library.fileNameOf("file.p f", null))
    }

    @Test
    fun `long unicode names are capped in bytes and bidi overrides are stripped`() {
        // 120 CJK chars would be 360 UTF-8 bytes, past the 255-byte filename limit.
        assertEquals("\u754c".repeat(60) + ".pdf", library.fileNameOf("\u754c".repeat(120) + ".pdf", null))
        assertEquals("invoice_fdp.pdf", library.fileNameOf("invoice\u202efdp.pdf", null))
    }

    @Test
    fun `dot-only and hidden names get a real stem`() {
        assertEquals("document.pdf", library.fileNameOf(".", "application/pdf"))
        assertEquals("document.pdf", library.fileNameOf("..", "application/pdf"))
        assertEquals("document.pdf", library.fileNameOf(".pdf", "application/pdf"))
        assertEquals("document", library.fileNameOf("", null))
        // A leading dot is a hidden file, and ".staging-…" collides with the
        // iOS download folder's staging names (swept at startup).
        assertEquals("hidden.pdf", library.fileNameOf(".hidden.pdf", null))
        assertEquals("staging-report.pdf", library.fileNameOf(".staging-report.pdf", null))
    }
}
