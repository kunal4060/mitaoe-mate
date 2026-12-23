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
        // Exact, not just bounded: an over-sampling regression (sample x4 per
        // step) satisfies every <= cap bound while decoding a blurry avatar.
        assertEquals(32, AvatarPhoto.decodeSampleSize(30_000, 30_000))
        // Extreme aspect is bounded by its long side, not its short one.
        assertEquals(128, AvatarPhoto.decodeSampleSize(100_000, 256))
    }

    @Test
    fun targetSizeBoundsBothSides() {
        assertNull(AvatarPhoto.decodeTargetSize(512, 512))
        assertNull(AvatarPhoto.decodeTargetSize(600, 400))
        assertEquals(682 to 512, AvatarPhoto.decodeTargetSize(4000, 3000))
        // Exact for the same reason: bounds alone pass a target shrunk to 1x1.
        assertEquals(512 to 512, AvatarPhoto.decodeTargetSize(30_000, 30_000))
        assertEquals(1024 to 2, AvatarPhoto.decodeTargetSize(100_000, 256))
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

    @Test
    fun demoPreviewSteadyStateAndOwnSettings() {
        // Steady-state preview: Demo standing, demo identity in both slices,
        // a real student's saved settings — changes stay refused.
        assertTrue(
            AvatarPhoto.demoPreviewFor(
                demoStanding = true, username = "DEMO2026", localUser = "DEMO2026", student = "student1",
            ),
        )
        assertTrue(
            AvatarPhoto.demoPreviewFor(
                demoStanding = true, username = " demo2026 ", localUser = null, student = " student1 ",
            ),
        )
        // The demo account's own settings are not a preview, padded or not.
        assertFalse(
            AvatarPhoto.demoPreviewFor(
                demoStanding = true, username = "DEMO2026", localUser = "DEMO2026", student = "DEMO2026",
            ),
        )
        assertFalse(
            AvatarPhoto.demoPreviewFor(
                demoStanding = true, username = "demo2026", localUser = null, student = "  Demo2026\t",
            ),
        )
        // Nobody's settings under the demo account are still a preview:
        // there is no owner whose photo a change could legitimately set.
        assertTrue(
            AvatarPhoto.demoPreviewFor(
                demoStanding = true, username = "DEMO2026", localUser = "DEMO2026", student = null,
            ),
        )
        assertTrue(
            AvatarPhoto.demoPreviewFor(
                demoStanding = true, username = null, localUser = "  ", student = "   ",
            ),
        )
    }

    @Test
    fun demoPreviewNamedBeforeStandingFlips() {
        // DEMO2026 named in the account slice before its standing flips to
        // Demo, over a real student's saved settings: a preview already, so
        // the avatar change is refused instead of overwriting their photo.
        assertTrue(
            AvatarPhoto.demoPreviewFor(
                demoStanding = false, username = "DEMO2026", localUser = null, student = "student1",
            ),
        )
        assertTrue(
            AvatarPhoto.demoPreviewFor(
                demoStanding = false, username = " demo2026 ", localUser = "", student = "student1",
            ),
        )
        // Named only in the LocalUser slice, account slice naming nobody.
        assertTrue(
            AvatarPhoto.demoPreviewFor(
                demoStanding = false, username = null, localUser = "DEMO2026", student = "student1",
            ),
        )
        assertTrue(
            AvatarPhoto.demoPreviewFor(
                demoStanding = false, username = "  ", localUser = " Demo2026\t", student = " student1 ",
            ),
        )
        // Pre-flip over the demo account's own settings is still its own.
        assertFalse(
            AvatarPhoto.demoPreviewFor(
                demoStanding = false, username = "DEMO2026", localUser = "DEMO2026", student = "demo2026",
            ),
        )
        // Pre-flip over nobody's settings refuses, as the standing would.
        assertTrue(
            AvatarPhoto.demoPreviewFor(
                demoStanding = false, username = "DEMO2026", localUser = null, student = null,
            ),
        )
    }

    @Test
    fun demoPreviewAnyRealIdentityWins() {
        // A real account identity beats a stale Demo standing and DEMO2026
        // lingering in the other slice: the real student changes their own
        // photo, whoever the settings owner string names.
        assertFalse(
            AvatarPhoto.demoPreviewFor(
                demoStanding = true, username = "student1", localUser = "DEMO2026", student = "student1",
            ),
        )
        assertFalse(
            AvatarPhoto.demoPreviewFor(
                demoStanding = true, username = "DEMO2026", localUser = " student1 ", student = "student1",
            ),
        )
        assertFalse(
            AvatarPhoto.demoPreviewFor(
                demoStanding = false, username = "DEMO2026", localUser = "student1", student = "student1",
            ),
        )
        assertFalse(
            AvatarPhoto.demoPreviewFor(
                demoStanding = true, username = "DEMO2027", localUser = "DEMO2026", student = "student1",
            ),
        )
        assertFalse(
            AvatarPhoto.demoPreviewFor(
                demoStanding = true, username = "student1", localUser = null, student = null,
            ),
        )
    }

    @Test
    fun demoPreviewStandingDecidesOnlyWhenNobodyIsNamed() {
        // Blank in both slices is transition noise: standing decides, and
        // the settings owner then separates preview from own settings.
        assertTrue(
            AvatarPhoto.demoPreviewFor(
                demoStanding = true, username = "", localUser = "  ", student = "student1",
            ),
        )
        assertFalse(
            AvatarPhoto.demoPreviewFor(
                demoStanding = true, username = null, localUser = null, student = "DEMO2026",
            ),
        )
        assertFalse(
            AvatarPhoto.demoPreviewFor(
                demoStanding = false, username = "  ", localUser = null, student = "student1",
            ),
        )
        assertFalse(
            AvatarPhoto.demoPreviewFor(
                demoStanding = false, username = null, localUser = "", student = null,
            ),
        )
    }
}
