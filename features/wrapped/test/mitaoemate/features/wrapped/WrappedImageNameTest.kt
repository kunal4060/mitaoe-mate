package mitaoemate.features.wrapped

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotEquals

class WrappedImageNameTest {
    @Test
    fun storyAndWallpaperDoNotCollide() {
        // Saving the wallpaper used to replace the story card in Docs, and
        // sharing it overwrote the staged story file, because both exports
        // of a slide shared one name/id.
        assertEquals("wrapped-3-summary.png", wrappedImageName("3", "summary", wallpaper = false))
        assertEquals("wrapped-3-summary-wallpaper.png", wrappedImageName("3", "summary", wallpaper = true))
        assertNotEquals(
            wrappedImageName("3", "summary", wallpaper = false),
            wrappedImageName("3", "summary", wallpaper = true),
        )
    }

    @Test
    fun slideIsSanitizedForAPathToo() {
        // The name becomes a path under cache/share; a slide with a separator
        // must not write outside that root.
        assertEquals("wrapped-3-______evil.png", wrappedImageName("3", "../../evil", wallpaper = false))
    }

    @Test
    fun shareStagingNameIsUniquePerShare() {
        // A reused staging name let a previous share receiver, still holding
        // its read grant, read the next share's image instead of its own.
        val a = wrappedShareName("3", "summary", wallpaper = false)
        val b = wrappedShareName("3", "summary", wallpaper = false)
        assertNotEquals(a, b)
        assertEquals(true, a.startsWith("wrapped-3-summary-") && a.endsWith(".png") && "/" !in a)
    }

    @Test
    fun semesterIdIsSanitizedForAPath() {
        assertEquals("wrapped-2026_27_3-title.png", wrappedImageName("2026/27 3", "title", wallpaper = false))
        assertEquals("wrapped-_-title.png", wrappedImageName(".", "title", wallpaper = false))
    }
}
