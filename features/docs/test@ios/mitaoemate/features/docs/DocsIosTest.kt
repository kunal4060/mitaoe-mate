@file:OptIn(ExperimentalForeignApi::class)

package mitaoemate.features.docs

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toPixelMap
import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFails
import kotlin.test.assertTrue
import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.cinterop.readBytes
import kotlinx.coroutines.runBlocking
import platform.CoreGraphics.CGRectMake
import platform.CoreGraphics.CGSizeMake
import platform.Foundation.NSTemporaryDirectory
import platform.Foundation.NSURL
import platform.Foundation.NSUUID
import platform.PDFKit.PDFDocument
import platform.UIKit.UIColor
import platform.UIKit.UIGraphicsImageRenderer
import platform.UIKit.UIGraphicsImageRendererFormat
import platform.UIKit.UIGraphicsPDFRenderer
import platform.UIKit.UIRectFill
import mitaoemate.platform.deleteFileIfExists
import mitaoemate.platform.writeFileBytes

class DocsIosTest {
    private val path = NSTemporaryDirectory() + NSUUID().UUIDString

    @AfterTest fun delete() {
        deleteFileIfExists(path)
    }

    /** A 100×200 page, red in its top left quarter. */
    private fun writePdf(rotation: Long) {
        val url = NSURL.fileURLWithPath(path)
        // Asserted: an ignored false here surfaced later as a nil-document
        // crash in pageAtIndex, not as the write failure it was.
        assertTrue(UIGraphicsPDFRenderer(CGRectMake(0.0, 0.0, 100.0, 200.0)).writePDFToURL(url, withActions = { context ->
            context!!.beginPage()
            UIColor.redColor.setFill()
            UIRectFill(CGRectMake(0.0, 0.0, 50.0, 100.0))
        }, error = null))
        val pdf = PDFDocument(uRL = url)
        pdf.pageAtIndex(0u)!!.setRotation(rotation)
        assertTrue(pdf.writeToURL(url))
    }

    private fun corners(rotation: Long): Pair<Float, List<Boolean>> {
        writePdf(rotation)
        val pdf = IosPdfDocument(path)
        val page = runBlocking { pdf.renderPage(0, 300) }
        assertEquals(300, page.width)
        val pixels = page.toPixelMap()
        val red = listOf(0.25f to 0.25f, 0.75f to 0.25f, 0.25f to 0.75f, 0.75f to 0.75f).map { (x, y) ->
            val color = pixels[(x * page.width).toInt(), (y * page.height).toInt()]
            if (color != Color.White) assertTrue(color.red > 0.9f && color.blue < 0.3f, "$color")
            color != Color.White
        }
        return pdf.ratios.single() to red
    }

    @Test fun pdfPagesAreUprightOnWhite() = assertEquals(0.5f to listOf(true, false, false, false), corners(0))

    @Test fun turnedPdfPagesKeepTheirShape() = assertEquals(2f to listOf(false, true, false, false), corners(90))

    @Test fun brokenPdfsFail() {
        // The path is shared across tests: a stale valid PDF left by an
        // earlier test (delete failed silently) made the missing-file
        // case open fine instead of failing.
        deleteFileIfExists(path)
        assertFails { IosPdfDocument(path) }
        writeFileBytes(path, "not a pdf".encodeToByteArray())
        assertFails { IosPdfDocument(path) }
    }

    @Test fun largeImagesShrinkAndBrokenOnesFail() {
        val format = UIGraphicsImageRendererFormat().apply { scale = 1.0 }
        val png = UIGraphicsImageRenderer(CGSizeMake(5000.0, 50.0), format).PNGDataWithActions {}
        val bytes = png.bytes!!.readBytes(png.length.toInt())
        writeFileBytes(path, bytes)
        val decoded = decodeImage(bytes) { path }
        assertEquals(4096, decoded.width)
        // Height shrinks with the width (5000×50 at 4096 wide is ~41 high):
        // width alone passed even if the aspect was not preserved.
        assertTrue(decoded.height in 40..41, "height ${decoded.height}")
        writeFileBytes(path, ByteArray(10))
        assertFails { decodeImage(ByteArray(10)) { path } }
    }

}
