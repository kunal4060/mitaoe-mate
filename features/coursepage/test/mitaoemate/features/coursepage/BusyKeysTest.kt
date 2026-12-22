package mitaoemate.features.coursepage

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class BusyKeysTest {
    @Test
    fun materialPathEqualToATileKeyCannotCollideWithThatTile() {
        // A material whose ERP path is literally "syllabus" used to share the
        // Syllabus tile's busy key: it spun the tile and blocked its download.
        val busyHere = setOf(materialBusyKey("syllabus"), "plan")
        assertTrue("syllabus" !in busyHere)
        assertEquals(setOf("syllabus"), busyMaterialPaths(busyHere))
    }

    @Test
    fun tileKeysDecodeToNoMaterials() {
        assertEquals(emptySet(), busyMaterialPaths(setOf("syllabus", "plan", "general", "all")))
        assertEquals(setOf("a/b.pdf"), busyMaterialPaths(setOf(materialBusyKey("a/b.pdf"))))
        // A path that itself starts with the namespace round-trips whole:
        // decoding strips exactly one prefix, never both.
        assertEquals(setOf("material:x.pdf"), busyMaterialPaths(setOf(materialBusyKey("material:x.pdf"))))
    }
}
