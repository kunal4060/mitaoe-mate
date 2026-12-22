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
        override fun extensionOf(mime: String): String? = when (mime) {
            "application/pdf" -> "pdf"
            // A provider reporting a long/control-carrying extension: fileNameOf
            // must apply the same guard it applies to a name's own extension.
            "application/x-long" -> "12345678901234567"
            "application/x-ctl" -> "p\nf"
            else -> null
        }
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
        // The extension bound itself: 16 plain chars survive, 17 fall back
        // (here to the MIME extension, here to nothing) instead of riding raw.
        assertEquals("notes.1234567890123456", library.fileNameOf("notes.1234567890123456", null))
        assertEquals("notes.pdf", library.fileNameOf("notes.12345678901234567", "application/pdf"))
        assertEquals("pass", library.fileNameOf("pass", "application/x-long"))
        assertEquals("pass", library.fileNameOf("pass", "application/x-ctl"))
    }

    @Test
    fun `extension cannot smuggle controls or separators`() {
        // A newline in the extension would break the staged-import sidecar's line format.
        assertEquals("file.pdf", library.fileNameOf("file.p\nf", "application/pdf"))
        assertEquals("file.pdf", library.fileNameOf("file.p:f", "application/pdf"))
        assertEquals("file", library.fileNameOf("file.p f", null))
        // Controls in the stem are replaced, not just in the extension: a
        // newline there would break the same sidecar line.
        assertEquals("a_b.pdf", library.fileNameOf("a\nb.pdf", null))
        assertEquals("a_b.pdf", library.fileNameOf("a\u0085b.pdf", null))
        assertEquals("a_b.pdf", library.fileNameOf("a\u2066b.pdf", null))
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
        assertEquals("document", library.fileNameOf("   ", null))
        // A leading dot is a hidden file, and ".staging-…" collides with the
        // iOS download folder's staging names (swept at startup).
        assertEquals("hidden.pdf", library.fileNameOf(".hidden.pdf", null))
        assertEquals("staging-report.pdf", library.fileNameOf(".staging-report.pdf", null))
    }

    @Test
    fun `uppercase extension folds and a trailing dot takes the mime extension`() {
        assertEquals("pass.pdf", library.fileNameOf("pass.PDF", null))
        assertEquals("file.pdf", library.fileNameOf("file.", "application/pdf"))
    }

    @Test
    fun `surrogate pairs are never split at the caps`() {
        // 61 emoji = 122 chars / 244 UTF-8 bytes: the byte cap lands on a
        // whole pair (45 emoji = 180 bytes), never a lone surrogate the
        // provider would mangle or reject.
        assertEquals("\uD83D\uDE00".repeat(45) + ".pdf", library.fileNameOf("\uD83D\uDE00".repeat(61) + ".pdf", null))
        // The 120-char cap falling between a pair drops the half pair.
        assertEquals("a".repeat(119) + ".pdf", library.fileNameOf("a".repeat(119) + "\uD83D\uDE00.pdf", null))
    }
}
