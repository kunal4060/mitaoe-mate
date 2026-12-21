@file:OptIn(ExperimentalForeignApi::class)

package mitaoemate.ui

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFails
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.cinterop.readBytes
import platform.CoreGraphics.CGRectMake
import platform.CoreGraphics.CGSizeMake
import platform.Foundation.NSTemporaryDirectory
import platform.Foundation.NSUUID
import platform.UIKit.UIColor
import platform.UIKit.UIGraphicsImageRenderer
import platform.UIKit.UIGraphicsImageRendererFormat
import platform.UIKit.UIRectFill
import mitaoemate.platform.deleteFileIfExists
import mitaoemate.platform.writeFileBytes

class AvatarIosTest {
    private fun png(width: Double, height: Double) =
        UIGraphicsImageRenderer(
            CGSizeMake(width, height),
            UIGraphicsImageRendererFormat().apply { scale = 1.0 },
        ).PNGDataWithActions {
            UIColor.redColor.setFill()
            UIRectFill(CGRectMake(0.0, 0.0, width, height))
        }

    @Test fun photosBecomeSquarePngsThatDecode() {
        val path = NSTemporaryDirectory() + NSUUID().UUIDString
        try {
            writeFileBytes(path, squarePng(png(300.0, 100.0)))
            val image = assertNotNull(decodeImageFile(path))
            assertEquals(AvatarPhoto.SIZE to AvatarPhoto.SIZE, image.width to image.height)
            writeFileBytes(path, byteArrayOf(1, 2, 3))
            assertNull(decodeImageFile(path))
            assertFails { squarePng(byteArrayOf(1, 2, 3).toData()) }
        } finally {
            deleteFileIfExists(path)
        }
    }

    @Test fun oversizedValidImageIsRejectedBeforeDecode() {
        // A valid PNG padded past the encoded cap: without the size-first check
        // in decodeImageFile, UIImage would decode it (trailing bytes ignored)
        // after the whole oversized file had been read into memory.
        val path = NSTemporaryDirectory() + NSUUID().UUIDString
        try {
            val valid = png(10.0, 10.0).let { it.bytes!!.readBytes(it.length.toInt()) }
            writeFileBytes(path, valid + ByteArray(AvatarPhoto.MAX_SOURCE_BYTES + 1 - valid.size))
            assertNull(decodeImageFile(path))
        } finally {
            deleteFileIfExists(path)
        }
    }

    @Test fun largeImagesDownscaleInsteadOfVanishing() {
        // Guide images are wider than the avatar bound: decodeImageFile used to
        // reject anything over MAX_DECODE_SIDE on iOS (Android downsamples), so
        // they rendered blank. It must downscale, preserving aspect.
        val path = NSTemporaryDirectory() + NSUUID().UUIDString
        try {
            writeFileBytes(path, png(2000.0, 1000.0).let { it.bytes!!.readBytes(it.length.toInt()) })
            val image = assertNotNull(decodeImageFile(path))
            assertEquals(AvatarPhoto.MAX_DECODE_SIDE to AvatarPhoto.MAX_DECODE_SIDE / 2, image.width to image.height)
        } finally {
            deleteFileIfExists(path)
        }
    }

    @Test fun relativeNameResolvesUnderDocuments() {
        // writeFileBytes/readFileBytes resolve a relative name under Documents;
        // decodeImageFile's size check used the raw path, so a relative name
        // failed it (cwd-relative) and decoded to null despite the file existing.
        val name = NSUUID().UUIDString
        try {
            writeFileBytes(name, squarePng(png(300.0, 100.0)))
            val image = assertNotNull(decodeImageFile(name))
            assertEquals(AvatarPhoto.SIZE to AvatarPhoto.SIZE, image.width to image.height)
        } finally {
            deleteFileIfExists(name)
        }
    }
}
