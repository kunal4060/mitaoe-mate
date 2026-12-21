package mitaoemate.data

import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class DocsSharedTypeTest {
    @Test
    fun `manifest types are accepted`() {
        assertTrue(isSharedDocType("menu.xlsx", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"))
        assertTrue(isSharedDocType("menu.xlsm", "application/vnd.ms-excel.sheet.macroEnabled.12"))
        assertTrue(isSharedDocType("menu.xls", "application/vnd.ms-excel"))
        assertTrue(isSharedDocType("menu.ods", "application/vnd.oasis.opendocument.spreadsheet"))
        assertTrue(isSharedDocType("pass.PDF", "application/pdf"))
        assertTrue(isSharedDocType("photo.jpg", "image/jpeg"))
        assertTrue(isSharedDocType("photo.heic", "image/heic"))
        // No extension to check, and no usable MIME: the other signal decides.
        assertTrue(isSharedDocType("Document", "application/pdf"))
        assertTrue(isSharedDocType("menu.xlsx", "application/octet-stream"))
        assertTrue(isSharedDocType("menu.xlsx", null))
        // Trailing spaces/dots are trimmed by the save's naming, so they do not
        // hide the extension from this gate either.
        assertTrue(isSharedDocType("menu.xlsx ", "application/octet-stream"))
        assertTrue(isSharedDocType("photo.jpg.", "application/octet-stream"))
    }

    @Test
    fun `types outside the manifest list are refused`() {
        assertFalse(isSharedDocType("app.apk", "application/vnd.android.package-archive"))
        assertFalse(isSharedDocType("page.html", "text/html"))
        assertFalse(isSharedDocType("archive.zip", "application/zip"))
        assertFalse(isSharedDocType("notes.txt", "text/plain"))
        assertFalse(isSharedDocType("data.csv", "text/csv"))
        // A lying MIME or name does not launder the other signal.
        assertFalse(isSharedDocType("app.apk", "image/png"))
        assertFalse(isSharedDocType("pass.pdf", "application/vnd.android.package-archive"))
        assertFalse(isSharedDocType("pass.pdf", "image/png"))
        assertFalse(isSharedDocType("photo.bin", "image/png"))
        // Nothing verifiable at all.
        assertFalse(isSharedDocType("Document", "application/octet-stream"))
        assertFalse(isSharedDocType("Document", null))
        assertFalse(isSharedDocType("Document", "image/*"))
    }
}
