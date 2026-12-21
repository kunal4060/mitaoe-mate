package mitaoemate.data

import kotlin.math.abs
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class PdfTableTest {
    private class FakeCanvas : PdfCanvas {
        var pages = 0
        val texts = mutableListOf<Triple<String, Float, Float>>() // text, x, y
        val widths = mutableListOf<Float>()

        override fun newPage() {
            pages++
        }

        override fun text(text: String, x: Float, y: Float, width: Float, size: Float, bold: Boolean, argb: Int) {
            texts += Triple(text, x, y)
            widths += width
        }

        override fun rule(fromX: Float, toX: Float, y: Float, argb: Int) = Unit
    }

    @Test
    fun `column widths follow the weights across the printable width`() {
        val canvas = FakeCanvas()
        canvas.draw("T", emptyList(), listOf(PdfTable("", listOf("A", "B"), listOf(1f, 3f), emptyList())))
        // Printable width is 595 - 2*40 = 515pt, split 1:3, each cell 8pt short.
        val cells = canvas.texts.drop(1) // the title
        assertEquals(listOf("A", "B"), cells.map { it.first })
        assertEquals(40f, cells[0].second)
        assertEquals(168.75f, cells[1].second)
        assertEquals(listOf(120.75f, 378.25f), canvas.widths.drop(1))
        assertEquals(1, canvas.pages)
    }

    @Test
    fun `missing or malformed weights fall back instead of crashing or going NaN`() {
        val canvas = FakeCanvas()
        // Fewer weights than cells, and the given ones zero/NaN: the export
        // must still draw every cell at a finite, positive width.
        canvas.draw(
            "T",
            emptyList(),
            listOf(PdfTable("", listOf("A", "B", "C"), listOf(0f, Float.NaN), listOf(listOf("1", "2", "3")))),
        )
        assertEquals(listOf("T", "A", "B", "C", "1", "2", "3"), canvas.texts.map { it.first })
        assertTrue(canvas.widths.all { it.isFinite() && it > 0f }, canvas.widths.toString())
        val header = canvas.texts.subList(1, 4)
        assertTrue(header.zipWithNext().all { (a, b) -> b.second > a.second })
        // Three equal shares still span exactly the printable width.
        val lastRight = header.last().second + canvas.widths[3] + 8f
        assertTrue(abs(lastRight - 555f) < 0.01f, "last column ends at $lastRight")
    }

    @Test
    fun `huge finite weights still split the width instead of overflowing`() {
        val canvas = FakeCanvas()
        // 3e38 + 1e38 overflows a Float sum to Infinity (every column
        // 0 wide) and width * 3e38 overflows on its own (NaN widths).
        canvas.draw(
            "T",
            emptyList(),
            listOf(PdfTable("", listOf("A", "B"), listOf(3e38f, 1e38f), emptyList())),
        )
        val cells = canvas.texts.drop(1)
        assertEquals(listOf("A", "B"), cells.map { it.first })
        assertTrue(canvas.widths.all { it.isFinite() && it > 0f }, canvas.widths.toString())
        // Still a 3:1 split of the 515pt printable width.
        assertTrue(abs(cells[1].second - (40f + 515f * 0.75f)) < 0.01f, cells.toString())
    }

    @Test
    fun `many lines paginate instead of walking off the page`() {
        val canvas = FakeCanvas()
        val lines = (1..100).map { "line $it" }
        canvas.draw("T", lines, emptyList())
        assertEquals(lines, canvas.texts.drop(1).map { it.first })
        assertTrue(canvas.pages >= 2, "pages=${canvas.pages}")
        assertTrue(canvas.texts.all { it.third <= PDF_HEIGHT - 40f }, canvas.texts.maxOf { it.third }.toString())
    }

    @Test
    fun `long tables paginate with every row drawn inside the margins`() {
        val canvas = FakeCanvas()
        val rows = (1..100).map { listOf("$it", "course $it") }
        canvas.draw("T", emptyList(), listOf(PdfTable("Fall", listOf("No", "Course"), listOf(1f, 3f), rows)))
        assertEquals(3, canvas.pages)
        assertEquals(rows.map { it[1] }, canvas.texts.map { it.first }.filter { it.startsWith("course ") })
        assertTrue(canvas.texts.all { it.third <= PDF_HEIGHT - 40f }, canvas.texts.maxOf { it.third }.toString())
    }
}
