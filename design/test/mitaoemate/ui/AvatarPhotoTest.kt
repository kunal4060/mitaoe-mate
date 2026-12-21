package mitaoemate.ui

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class AvatarPhotoTest {
    @Test
    fun sampleSizeBoundsTheLargestSide() {
        assertEquals(1, AvatarPhoto.decodeSampleSize(256, 256))
        assertEquals(1, AvatarPhoto.decodeSampleSize(1024, 768))
        assertEquals(2, AvatarPhoto.decodeSampleSize(2048, 256))
        // 2049 at sample 2 would round up to 1025 decoded, past the cap.
        assertEquals(4, AvatarPhoto.decodeSampleSize(2049, 256))
        assertEquals(4, AvatarPhoto.decodeSampleSize(4000, 3000))
        // Decompression bomb: a tiny file claiming 30000x30000 decodes at most 1024px a side.
        // Ceiling division, as BitmapFactory rounds the decoded side up: floor
        // division here would pass a sample size that decodes past the cap.
        val bomb = AvatarPhoto.decodeSampleSize(30_000, 30_000)
        assertTrue((30_000 + bomb - 1) / bomb <= AvatarPhoto.MAX_DECODE_SIDE)
        // Extreme aspect is bounded by its long side, not its short one.
        val panorama = AvatarPhoto.decodeSampleSize(100_000, 256)
        assertTrue((100_000 + panorama - 1) / panorama <= AvatarPhoto.MAX_DECODE_SIDE)
    }

    @Test
    fun targetSizeBoundsBothSides() {
        assertNull(AvatarPhoto.decodeTargetSize(512, 512))
        assertNull(AvatarPhoto.decodeTargetSize(600, 400))
        assertEquals(682 to 512, AvatarPhoto.decodeTargetSize(4000, 3000))
        val bomb = AvatarPhoto.decodeTargetSize(30_000, 30_000)!!
        assertTrue(maxOf(bomb.first, bomb.second) <= AvatarPhoto.MAX_DECODE_SIDE)
        val panorama = AvatarPhoto.decodeTargetSize(100_000, 256)!!
        assertTrue(panorama.first <= AvatarPhoto.MAX_DECODE_SIDE)
        assertTrue(panorama.second >= 1)
    }

    @Test
    fun storedAvatarPathIsConfinedToABareMintedName() {
        assertTrue(AvatarPhoto.isAvatarName("avatar-1700000000000.webp"))
        assertTrue(AvatarPhoto.isAvatarName("avatar-1700000000000.png"))
        for (bad in listOf(
            "settings.json", "avatar.jpg", "avatar-.webp", "avatar-12a3.webp",
            "avatar-123.gif", "../avatar-123.webp",
            "/data/user/0/app/files/avatar-123.webp", "",
            // Past Rust's 19-digit bound: not a minted name on either side.
            "avatar-" + "1".repeat(20) + ".webp",
        )) {
            assertFalse(AvatarPhoto.isAvatarName(bad), bad)
        }
        // Legacy/restored absolute paths reduce to the confined basename...
        assertEquals(
            "avatar-1700000000000.webp",
            AvatarPhoto.confinedName("/data/user/0/com.mitaoe.mate/files/avatar-1700000000000.webp"),
        )
        assertEquals("avatar-1700000000000.png", AvatarPhoto.confinedName("avatar-1700000000000.png"))
        // ...and a value aimed at another file (settings.json round-trips through
        // backup verbatim) is dropped, never followed as a path.
        for (bad in listOf(
            "/data/user/0/com.mitaoe.mate/files/settings.json", "settings.json",
            "../../settings.json", "/etc/passwd", "avatar.jpg",
        )) {
            assertNull(AvatarPhoto.confinedName(bad), bad)
        }
        assertNull(AvatarPhoto.confinedName(null))
        // Backslash separators and a trailing slash never reduce to a minted name.
        assertNull(AvatarPhoto.confinedName("..\\..\\avatar-123.webp"))
        assertNull(AvatarPhoto.confinedName("avatar-123.webp/"))
    }
}
