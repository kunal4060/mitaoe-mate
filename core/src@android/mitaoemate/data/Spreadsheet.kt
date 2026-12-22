package mitaoemate.data

import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.File
import java.util.zip.ZipFile
import javax.xml.XMLConstants
import javax.xml.parsers.DocumentBuilder
import javax.xml.parsers.DocumentBuilderFactory
import javax.xml.parsers.ParserConfigurationException
import org.w3c.dom.Document
import org.w3c.dom.Element
import org.xml.sax.SAXException

private const val MAX_ROWS = 500
private const val MAX_COLS = 50
private const val MAX_SHEETS = 64

/** Decompressed cap per XML part: the row/col caps apply only after a DOM parse. */
private const val MAX_XML_BYTES = 32 * 1024 * 1024

private const val FEATURE_DISALLOW_DOCTYPE = "http://apache.org/xml/features/disallow-doctype-decl"
private const val FEATURE_EXTERNAL_GENERAL_ENTITIES = "http://xml.org/sax/features/external-general-entities"
private const val FEATURE_EXTERNAL_PARAMETER_ENTITIES = "http://xml.org/sax/features/external-parameter-entities"
private const val FEATURE_LOAD_EXTERNAL_DTD = "http://apache.org/xml/features/nonvalidating/load-external-dtd"
private const val ACCESS_EXTERNAL_DTD = "http://javax.xml.XMLConstants/property/accessExternalDTD"
private const val ACCESS_EXTERNAL_SCHEMA = "http://javax.xml.XMLConstants/property/accessExternalSchema"

/** Reads an .xlsx/.xlsm file as sheet name → rows of cell text (empty/merged cells are ""); refuses .xls/.ods. */
fun readSpreadsheet(file: File): Map<String, List<List<String>>> = ZipFile(file).use { zip ->
    val builder = secureDocumentBuilder()
    fun xml(name: String): Document? = zip.getEntry(name)?.let { e ->
        // A small .xlsx can expand to gigabytes of XML (a zip bomb): the
        // import cap bounds the compressed file, not this. Bound the
        // decompressed part as it streams — the central directory's size
        // alone is a claim, and -1 when unknown — before the DOM parser
        // allocates for all of it.
        check(e.size <= MAX_XML_BYTES) { "Spreadsheet part too large" }
        val bytes = zip.getInputStream(e).use { input ->
            val out = ByteArrayOutputStream()
            val buffer = ByteArray(64 * 1024)
            while (true) {
                val read = input.read(buffer)
                if (read < 0) break
                check(out.size() + read <= MAX_XML_BYTES) { "Spreadsheet part too large" }
                out.write(buffer, 0, read)
            }
            out.toByteArray()
        }
        builder.parse(ByteArrayInputStream(bytes)).also { doc ->
            if (doc.doctype != null) throw SAXException("DOCTYPE declarations are not allowed")
        }
    }
    fun Element.all(tag: String): List<Element> = getElementsByTagName(tag).let { l -> List(l.length) { l.item(it) as Element } }
    fun Document.all(tag: String) = documentElement.all(tag)

    // A shared string is its runs' text; reading aids (rPh, furigana) are not part of it.
    val strings = xml("xl/sharedStrings.xml")?.all("si").orEmpty().map { si ->
        si.all("t").filter { (it.parentNode as? Element)?.tagName != "rPh" }.joinToString("") { it.textContent }
    }
    val targetEls = xml("xl/_rels/workbook.xml.rels")?.all("Relationship").orEmpty()
    // Duplicate relationship ids are corrupt: associate{} would silently
    // keep the last and point a sheet at the wrong part.
    check(targetEls.distinctBy { it.getAttribute("Id") }.size == targetEls.size) { "Duplicate relationship ids in spreadsheet" }
    val targets = targetEls.associate { rel ->
        // Targets are relative to xl/ ("worksheets/sheet1.xml"), package-
        // absolute ("/xl/worksheets/sheet1.xml"), or occasionally already
        // xl-prefixed; normalize all three to the zip entry name instead
        // of building "xl/xl/..." and reporting a valid sheet missing.
        // A ".." segment is never a sheet part.
        val raw = rel.getAttribute("Target").trim().removePrefix("/")
        val path = when {
            raw.isEmpty() || raw.split('/').any { it == ".." } -> ""
            raw.startsWith("xl/") -> raw
            else -> "xl/$raw"
        }
        rel.getAttribute("Id") to path
    }
    val sheetEls = xml("xl/workbook.xml")?.all("sheet").orEmpty()
    // A listed sheet with no relationship target is a corrupt workbook, not a
    // sheet to silently omit from the result.
    val sheets = sheetEls.map { s ->
        val target = targets[s.getAttribute("r:id")]?.takeIf { it.isNotEmpty() }
            ?: error("Spreadsheet sheet has no target part.")
        s.getAttribute("name") to target
    }
    if (sheets.isEmpty()) error("Not an .xlsx spreadsheet.")
    // Each listed sheet is parsed whole: an unbounded list is the same
    // decompression work multiplied, and duplicate names would silently
    // overwrite each other in the result map (Excel forbids them).
    check(sheets.size <= MAX_SHEETS) { "Too many sheets in spreadsheet" }
    check(sheets.distinctBy { it.first }.size == sheets.size) { "Duplicate sheet names in spreadsheet" }
    sheets.associate { (name, path) ->
        val cells = sortedMapOf<Int, MutableMap<Int, String>>()
        (xml(path) ?: error("Spreadsheet sheet part is missing.")).all("row").forEachIndexed { i, row ->
            val r = row.getAttribute("r").toIntOrNull()?.minus(1) ?: i
            if (r !in 0 until MAX_ROWS) return@forEachIndexed
            row.all("c").forEachIndexed { j, c ->
                val col = c.getAttribute("r").takeIf { it.isNotEmpty() }?.let(::columnOf) ?: j
                if (col !in 0 until MAX_COLS) return@forEachIndexed
                val raw = c.all("v").firstOrNull()?.textContent
                    ?: c.all("t").filter { (it.parentNode as? Element)?.tagName != "rPh" }.joinToString("") { it.textContent }
                val text = when (c.getAttribute("t")) {
                    "s" -> raw.toIntOrNull()?.let(strings::getOrNull).orEmpty()
                    // An empty boolean cell is empty, not FALSE.
                    "b" -> when (raw) { "1", "true" -> "TRUE"; "0", "false" -> "FALSE"; else -> "" }
                    "inlineStr", "str", "e" -> raw
                    else -> raw.removeSuffix(".0")
                }
                if (text.isNotEmpty()) cells.getOrPut(r) { mutableMapOf() }[col] = text
            }
        }
        val width = (cells.values.flatMap { it.keys }.maxOrNull() ?: -1) + 1
        name to if (cells.isEmpty()) emptyList() else (0..cells.lastKey()).map { r -> List(width) { c -> cells[r]?.get(c).orEmpty() } }
    }
}

private fun secureDocumentBuilder(): DocumentBuilder {
    val factory = DocumentBuilderFactory.newInstance()
    factory.isExpandEntityReferences = false
    // Android's Harmony parser omits some Apache/JAXP feature URIs; try each and keep the
    // doctype + EntityResolver checks below as defense in depth on both JVM and Android.
    for ((feature, value) in listOf(
        XMLConstants.FEATURE_SECURE_PROCESSING to true,
        FEATURE_DISALLOW_DOCTYPE to true,
        FEATURE_EXTERNAL_GENERAL_ENTITIES to false,
        FEATURE_EXTERNAL_PARAMETER_ENTITIES to false,
        FEATURE_LOAD_EXTERNAL_DTD to false,
    )) {
        try {
            factory.setFeature(feature, value)
        } catch (_: ParserConfigurationException) {
            // Unsupported by the platform's parser implementation; covered by the resolver/doctype guard.
        }
    }
    try {
        factory.isXIncludeAware = false
    } catch (_: UnsupportedOperationException) {
        // Unsupported by Android's Harmony DocumentBuilderFactory.
    }
    for (attr in listOf(ACCESS_EXTERNAL_DTD, ACCESS_EXTERNAL_SCHEMA)) {
        try {
            factory.setAttribute(attr, "")
        } catch (_: IllegalArgumentException) {
            // Unsupported by the platform's parser implementation.
        }
    }
    return factory.newDocumentBuilder().apply {
        setEntityResolver { _, _ -> throw SAXException("External entities are disabled") }
    }
}

/** "AB12" → 27 (zero-based column); -1 for invalid or overflowing references. */
private fun columnOf(ref: String): Int {
    val letters = ref.takeWhile(Char::isLetter)
    if (letters.isEmpty() || letters.length > 4) return -1
    var n = 0
    for (ch in letters) {
        val upper = ch.uppercaseChar()
        if (upper !in 'A'..'Z') return -1
        n = n * 26 + (upper - 'A' + 1)
    }
    return n - 1
}
