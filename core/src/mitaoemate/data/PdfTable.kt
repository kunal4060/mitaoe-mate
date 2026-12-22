package mitaoemate.data

class PdfTable(val title: String, val header: List<String>, val weights: List<Float>, val rows: List<List<String>>)

/** Draws A4 pages one after another, in points from the top left. */
internal interface PdfCanvas {
    fun newPage()

    /** [text] with its baseline at [y], cut with an ellipsis at [width]. */
    fun text(text: String, x: Float, y: Float, width: Float, size: Float, bold: Boolean, argb: Int)

    fun rule(fromX: Float, toX: Float, y: Float, argb: Int)
}

internal const val PDF_WIDTH = 595
internal const val PDF_HEIGHT = 842
private const val MARGIN = 40f
private const val ROW = 20f
private const val INK = 0xFF1C1C1F.toInt()
private const val INK_SOFT = 0xFF3F3F46.toInt()
private const val INK_MUTED = 0xFF6A6A75.toInt()
private const val RULE = 0xFFD0D0D6.toInt()

// Controls and bidi overrides/isolates: as in Docs' file names, an RLO in ERP
// text must not make the exported PDF display a different string than it holds.
private val PDF_UNSAFE = Regex("[\u0000-\u001f\u007f-\u009f\u202a-\u202e\u2066-\u2069]")

internal fun PdfCanvas.draw(title: String, lines: List<String>, tables: List<PdfTable>) {
    val width = PDF_WIDTH - 2 * MARGIN
    newPage()
    var y = MARGIN
    fun room(height: Float) {
        if (y + height <= PDF_HEIGHT - MARGIN) return
        newPage()
        y = MARGIN
    }
    // One baseline per call: an embedded newline in ERP text must not draw a
    // second line over the next row (the canvas ellipsizes, it does not wrap).
    fun clean(s: String) = s.replace('\n', ' ').replace('\r', ' ').replace('\t', ' ').replace(PDF_UNSAFE, "")
    fun line(s: String, size: Float, bold: Boolean, argb: Int) = text(clean(s), MARGIN, y, width, size, bold, argb)
    fun row(cells: List<String>, weights: List<Float>, header: Boolean, columns: Int) {
        room(ROW)
        y += ROW
        // A missing, zero, negative or non-finite weight must not crash the
        // export (index/sum) or hand the canvas a NaN/negative column: that
        // column falls back to an equal share. Shares span the table's whole
        // column count, not this row's cell count: a ragged row (fewer cells
        // than the header) used to stretch its cells across the full width,
        // misaligning every column after the gap.
        val rawShares = (0 until columns).map { i ->
            weights.getOrNull(i)?.takeIf { it.isFinite() && it > 0f } ?: 1f
        }
        // Normalise by the largest share before summing (as MarksBar
        // does): finite-but-huge weights (3e38 + 3e38) overflowed the
        // Float sum to Infinity, so every column came out 0 wide —
        // and width * share alone overflowed to Infinity/NaN.
        val largest = rawShares.maxOrNull() ?: 1f
        val shares = rawShares.map { it / largest }
        val total = shares.sum()
        var x = MARGIN
        for (i in 0 until columns) {
            val w = width * shares[i] / total
            // Many/tiny columns: w - 8 went negative, which ellipsize and
            // CGRect both handle undefinedly; clamp to an empty cell.
            cells.getOrNull(i)?.let { cell ->
                text(clean(cell), x, y, (w - 8).coerceAtLeast(0f), if (header) 8.5f else 9.5f, header, if (header) INK_MUTED else INK)
            }
            x += w
        }
        rule(MARGIN, PDF_WIDTH - MARGIN, y + 6, RULE)
    }
    y += 22
    line(title, 20f, true, INK)
    lines.forEach {
        // Paginate like rows do: without this, enough lines walked the
        // baseline off the bottom of the page and silently vanished.
        room(15f)
        y += 15
        line(it, 10f, false, INK_MUTED)
    }
    tables.forEach { t ->
        // A table's title stays with its header and first row.
        room(26 + ROW * 2)
        if (t.title.isNotEmpty()) {
            y += 26
            line(t.title, 12f, true, INK_SOFT)
        }
        // Weights alone create no columns: a weights list longer than every
        // row/header only made row() allocate and walk phantom columns.
        val columns = maxOf(t.header.size, t.rows.maxOfOrNull { it.size } ?: 0)
        row(t.header, t.weights, true, columns)
        t.rows.forEach { row(it, t.weights, false, columns) }
    }
}
