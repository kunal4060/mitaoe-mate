package mitaoemate.data

import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertContentEquals
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertTrue
import platform.Foundation.NSFileManager
import platform.Foundation.NSTemporaryDirectory
import platform.Foundation.NSUUID
import mitaoemate.platform.deleteFileIfExists
import mitaoemate.platform.filesDir
import mitaoemate.platform.readFileBytes
import mitaoemate.platform.writeFileBytes

/**
 * Name claiming in the download folder: collisions suffix, never overwrite —
 * including a case-only difference, which APFS and the Docs index both
 * treat as the same name. Runs only with the iOS flag on (macOS CI).
 */
class DownloadsIosTest {
    private val saved = mutableListOf<String>()
    private val source = NSTemporaryDirectory() + NSUUID().UUIDString
    // Unique per test instance: fixed names in the real download folder
    // would suffix (and fail the exact-uri asserts) after any leaked file
    // from a crashed run, or if two runs ever share a simulator.
    private val tag = NSUUID().UUIDString.take(8).lowercase()

    @AfterTest fun clean() {
        // Guarded per file: one delete throwing must not skip the rest.
        saved.forEach { runCatching { deleteFileIfExists(it) } }
        runCatching { deleteFileIfExists(source) }
    }

    private fun save(name: String, bytes: ByteArray): String =
        Downloads.save(name, bytes).also { saved += it }

    @Test fun collisionsSuffixAndNeverOverwrite() {
        val first = save("shard100-$tag-pass.pdf", byteArrayOf(1))
        val second = save("shard100-$tag-pass.pdf", byteArrayOf(2))
        assertEquals("mitaoemate/shard100-$tag-pass.pdf", first)
        assertEquals("mitaoemate/shard100-$tag-pass (1).pdf", second)
        assertContentEquals(byteArrayOf(1), readFileBytes(first))
        assertContentEquals(byteArrayOf(2), readFileBytes(second))
    }

    @Test fun caseOnlyDifferenceIsACollision() {
        save("shard100-$tag-Case.pdf", byteArrayOf(1))
        val second = save("shard100-$tag-case.pdf", byteArrayOf(2))
        assertEquals("mitaoemate/shard100-$tag-case (1).pdf", second)
    }

    /** Staging names in the real download folder (Downloads.list hides dotfiles). */
    private fun stagingNames(): Set<String> =
        NSFileManager.defaultManager.contentsOfDirectoryAtPath("$filesDir/mitaoemate", error = null)
            ?.filterIsInstance<String>()?.filter { it.startsWith(".staging-") }?.toSet() ?: emptySet()

    @Test fun hiddenAndStagingLikeNamesLandVisibleAndSurviveTheSweep() {
        val uri = save(".staging-$tag-report.pdf", byteArrayOf(3))
        assertEquals("mitaoemate/staging-$tag-report.pdf", uri)
        // A student's own staging-like file is not a staging orphan.
        val manual = "mitaoemate/.staging-$tag-keep.pdf"
        writeFileBytes(manual, byteArrayOf(4)).also { saved += manual }
        Downloads.sweepStaging()
        assertContentEquals(byteArrayOf(3), readFileBytes(uri))
        assertContentEquals(byteArrayOf(4), readFileBytes(manual))
    }

    @Test fun copyLeavesTheSourceAndClaimsTheName() {
        writeFileBytes(source, byteArrayOf(7, 8, 9))
        // Snapshot first: an orphan from a crashed run is not this copy's leak,
        // and checking only the returned uri (as before) could never see one.
        val stagingBefore = stagingNames()
        val uri = Downloads.copy(source, "shard100-$tag-copy.pdf").also { saved += it }
        assertEquals("mitaoemate/shard100-$tag-copy.pdf", uri)
        assertContentEquals(byteArrayOf(7, 8, 9), readFileBytes(uri))
        // The source is the picker's file: copying must not consume it.
        assertContentEquals(byteArrayOf(7, 8, 9), readFileBytes(source))
        assertEquals(stagingBefore, stagingNames())
    }

    @Test fun pathAndOversizedExtensionStillLandInTheFolder() {
        // A separator must not claim a subdirectory (or escape the folder),
        // and an extension longer than the 255-byte component cap must
        // truncate instead of failing the claim and losing the download.
        val uri = save("elsewhere/shard100-$tag-path.pdf", byteArrayOf(5))
        assertEquals("mitaoemate/shard100-$tag-path.pdf", uri)
        val long = save("shard100-$tag-long." + "a".repeat(300), byteArrayOf(6))
        assertTrue(long.substringAfterLast('/').encodeToByteArray().size <= 255)
        assertContentEquals(byteArrayOf(6), readFileBytes(long))
        // A huge stem is bounded before the byte-trimming loops (they
        // re-encode per dropped character): it still lands, extension kept.
        val huge = save("shard100-$tag-huge-" + "a".repeat(100_000) + ".pdf", byteArrayOf(7))
        assertTrue(huge.substringAfterLast('/').encodeToByteArray().size <= 255)
        assertTrue(huge.endsWith(".pdf"))
        assertContentEquals(byteArrayOf(7), readFileBytes(huge))
    }

    @Test fun emptyAndChunkedSavesRoundTrip() {
        val empty = save("shard100-$tag-empty.pdf", ByteArray(0))
        assertContentEquals(ByteArray(0), readFileBytes(empty))
        // Past one 64 KiB write chunk, with a tail that is not a whole chunk.
        val bytes = ByteArray(200_001) { (it % 251).toByte() }
        val uri = save("shard100-$tag-big.pdf", bytes)
        assertContentEquals(bytes, readFileBytes(uri))
    }

    @Test fun directoryIsNeitherCopiedNorAdopted() {
        // A directory's entry size passes upstream cap checks; claiming it
        // whole would register a document the folder listing then skips.
        val dir = NSTemporaryDirectory() + NSUUID().UUIDString
        assertTrue(NSFileManager.defaultManager.createDirectoryAtPath(dir, true, null, null))
        try {
            val stagingBefore = stagingNames()
            assertFailsWith<IllegalStateException> { Downloads.copy(dir, "shard100-$tag-dir.pdf") }
            assertFailsWith<IllegalStateException> { Downloads.adopt(dir, "shard100-$tag-dir.pdf") }
            // Neither consumed the source nor left a staging copy behind.
            assertTrue(NSFileManager.defaultManager.fileExistsAtPath(dir))
            assertEquals(stagingBefore, stagingNames())
        } finally {
            // deleteFileIfExists refuses directories by design; remove the
            // tree directly or every run leaks it into the temp folder.
            NSFileManager.defaultManager.removeItemAtPath(dir, null)
        }
    }
}
