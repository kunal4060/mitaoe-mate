package mitaoemate.platform

import kotlin.math.abs
import kotlin.test.Test
import kotlin.test.assertContentEquals
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import platform.Foundation.NSFileManager
import platform.Foundation.NSTemporaryDirectory
import platform.Foundation.NSUUID
import mitaoemate.data.IosPdf
import mitaoemate.data.PdfTable

class PlatformRuntimeIosTest {
    @Test fun collectionsTakeWritesFromManyThreads() {
        val set = newThreadSafeSet<Int>()
        val map = newThreadSafeMap<Int, Int>()
        runBlocking {
            repeat(8) { n ->
                launch(Dispatchers.IO) {
                    for (i in n * 500 until (n + 1) * 500) {
                        set += i
                        map[i] = i
                        map.entries.sumOf { it.value.toLong() }.also { if (i % 2 == 0) map.remove(i) }
                        if (i % 2 == 0) set -= i
                    }
                }
            }
        }
        assertEquals(2_000, set.size)
        assertEquals((1 until 4_000 step 2).toSet(), map.keys.toSet())
        assertTrue(1 in set && 2 !in set)
    }

    @Test fun setBulkRemovalsWriteThrough() {
        // removeAll/retainAll must not run over the iterator's copy and report
        // success while removing nothing (Android's set removes for real).
        val set = newThreadSafeSet<Int>()
        set += listOf(1, 2, 3, 4)
        assertTrue(set.removeAll(listOf(2, 4)))
        assertEquals(setOf(1, 3), set.toSet())
        assertTrue(set.retainAll(listOf(3)))
        assertEquals(setOf(3), set.toSet())
        assertFalse(set.removeAll(listOf(9)))
    }

    @Test fun lockIsReentrant() {
        val lock = PlatformLock()
        assertEquals(1, withPlatformLock(lock) { withPlatformLock(lock) { 1 } })
    }

    @Test fun filesUnderRelativePathsAreInDocuments() {
        val path = "test-${NSUUID().UUIDString}/a.bin"
        try {
            assertNull(readFileBytes(path))
            for (bytes in listOf(byteArrayOf(1, 2), ByteArray(0))) {
                writeFileBytes(path, bytes)
                assertTrue(fileExists("$filesDir/$path"))
                assertContentEquals(bytes, readFileBytes(path))
            }
            // deleteFileIfExists is file-only by design (it refuses a
            // directory tree, matching Android): the file goes through it,
            // the now-empty folder through NSFileManager.
            assertFalse(deleteFileIfExists(path.substringBefore('/')))
            assertTrue(deleteFileIfExists(path))
            assertFalse(fileExists(path))
            assertFalse(deleteFileIfExists(path))
            assertTrue(NSFileManager.defaultManager.removeItemAtPath("$filesDir/${path.substringBefore('/')}", null))
            assertFalse(fileExists(path.substringBefore('/')))
        } finally {
            // A failed assert must not leak the folder into Documents.
            runCatching { NSFileManager.defaultManager.removeItemAtPath("$filesDir/${path.substringBefore('/')}", null) }
        }
    }

    @Test fun clocksAgree() {
        assertTrue(nowMs() > 1_700_000_000_000L)
        val start = nanoTime()
        assertTrue(nanoTime() >= start)
        assertTrue(abs(localOffsetMs(nowMs())) <= 14 * 3_600_000L)
        assertTrue(localZoneShortName(nowMs()).isNotEmpty())
        is24HourClock()
    }

    @Test fun longTablesMakeAPdfOfManyPages() {
        val path = NSTemporaryDirectory() + NSUUID().UUIDString + ".pdf"
        val rows = List(100) { listOf("$it", "A long course name that has to be cut ".repeat(5)) }
        try {
            IosPdf.write(path, "Grades", listOf("22BCE0001"), listOf(PdfTable("Fall", listOf("No", "Course"), listOf(1f, 3f), rows)))
            val pdf = assertNotNull(readFileBytes(path), "IosPdf.write left no file at $path")
            assertTrue(pdf.size >= 4, "IosPdf.write left ${pdf.size} bytes at $path")
            assertEquals("%PDF", pdf.decodeToString(0, 4))
            assertEquals(3, Regex("/Type\\s*/Page\\b").findAll(pdf.decodeToString()).count())
        } finally {
            deleteFileIfExists(path)
        }
    }
}
