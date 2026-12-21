package mitaoemate.data

import java.io.File
import java.nio.file.Files
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import org.xml.sax.SAXException

class SpreadsheetTest {
    private fun xlsx(entries: Map<String, String>): File {
        // deleteOnExit is the backstop for the finally-delete() calls below,
        // whose result is deliberately unchecked (asserting in a finally
        // would mask the real failure); a zip write that throws must not
        // leak the temp file either.
        val file = Files.createTempFile("spreadsheet-test-", ".xlsx").toFile().apply { deleteOnExit() }
        try {
            ZipOutputStream(file.outputStream()).use { zip ->
                for ((name, content) in entries) {
                    zip.putNextEntry(ZipEntry(name))
                    zip.write(content.encodeToByteArray())
                    zip.closeEntry()
                }
            }
        } catch (e: Throwable) {
            file.delete()
            throw e
        }
        return file
    }

    private fun workbookEntries(sheetXml: String, sharedStringsXml: String? = null): Map<String, String> = buildMap {
        put(
            "xl/workbook.xml",
            """<?xml version="1.0" encoding="UTF-8"?>
            <workbook xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
              <sheets><sheet name="Menu" sheetId="1" r:id="rId1"/></sheets>
            </workbook>""",
        )
        put(
            "xl/_rels/workbook.xml.rels",
            """<?xml version="1.0" encoding="UTF-8"?>
            <Relationships>
              <Relationship Id="rId1" Target="worksheets/sheet1.xml"/>
            </Relationships>""",
        )
        put("xl/worksheets/sheet1.xml", sheetXml)
        if (sharedStringsXml != null) put("xl/sharedStrings.xml", sharedStringsXml)
    }

    @Test
    fun `parses valid workbook rows and shared strings`() {
        val file = xlsx(
            workbookEntries(
                sheetXml = """<?xml version="1.0" encoding="UTF-8"?>
                <worksheet><sheetData>
                  <row r="1">
                    <c r="A1" t="s"><v>0</v></c>
                    <c r="B1" t="inlineStr"><is><t>Idli</t></is></c>
                  </row>
                  <row r="2">
                    <c r="A2"><v>42.0</v></c>
                    <c r="C2" t="b"><v>1</v></c>
                  </row>
                </sheetData></worksheet>""",
                sharedStringsXml = """<?xml version="1.0" encoding="UTF-8"?>
                <sst><si><t>Breakfast</t></si></sst>""",
            ),
        )
        try {
            val tables = readSpreadsheet(file)
            assertEquals(
                mapOf(
                    "Menu" to listOf(
                        listOf("Breakfast", "Idli", ""),
                        listOf("42", "", "TRUE"),
                    ),
                ),
                tables,
            )
        } finally {
            file.delete()
        }
    }

    @Test
    fun `rejects XXE DOCTYPE declarations`() {
        val secret = Files.createTempFile("xxe-secret-", ".txt").toFile().apply { deleteOnExit(); writeText("TOP_SECRET") }
        try {
            val file = xlsx(
                workbookEntries(
                    sheetXml = """<?xml version="1.0" encoding="UTF-8"?>
                    <!DOCTYPE worksheet [<!ENTITY xxe SYSTEM "${secret.toURI()}">]>
                    <worksheet><sheetData>
                      <row r="1"><c r="A1" t="inlineStr"><is><t>&xxe;</t></is></c></row>
                    </sheetData></worksheet>""",
                ),
            )
            try {
                assertFailsWith<SAXException> { readSpreadsheet(file) }
            } finally {
                file.delete()
            }
        } finally {
            // Even if building the workbook above throws.
            secret.delete()
        }
    }

    @Test
    fun `caps sparse out-of-bounds cell coordinates without OOM`() {
        val file = xlsx(
            workbookEntries(
                sheetXml = """<?xml version="1.0" encoding="UTF-8"?>
                <worksheet><sheetData>
                  <row r="1">
                    <c r="A1" t="inlineStr"><is><t>Safe</t></is></c>
                    <c r="XFD1" t="inlineStr"><is><t>WideBomb</t></is></c>
                    <c r="123" t="inlineStr"><is><t>NoLetters</t></is></c>
                    <c r="AAAAA1" t="inlineStr"><is><t>OverflowRef</t></is></c>
                  </row>
                  <row r="1048576">
                    <c r="XFD1048576" t="inlineStr"><is><t>SparseBomb</t></is></c>
                  </row>
                  <row r="0">
                    <c r="A0" t="inlineStr"><is><t>NegativeRow</t></is></c>
                  </row>
                </sheetData></worksheet>""",
            ),
        )
        try {
            val tables = readSpreadsheet(file)
            assertEquals(mapOf("Menu" to listOf(listOf("Safe"))), tables)
        } finally {
            file.delete()
        }
    }

    @Test
    fun `rejects a zip-bomb XML part instead of parsing it into memory`() {
        // ~33 MiB of one repeated byte compresses to almost nothing, so the
        // compressed import cap never sees it; the row/col caps apply only
        // after a DOM parse that would already have allocated for all of it.
        val file = xlsx(
            workbookEntries(
                sheetXml = "<worksheet><!--" + "x".repeat(33 * 1024 * 1024) + "--></worksheet>",
            ),
        )
        try {
            val error = assertFailsWith<IllegalStateException> { readSpreadsheet(file) }
            assertEquals("Spreadsheet part too large", error.message)
        } finally {
            file.delete()
        }
    }

    @Test
    fun `rejects too many sheets and duplicate sheet names`() {
        fun workbook(sheets: String): Map<String, String> = mapOf(
            "xl/workbook.xml" to
                """<workbook xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets>$sheets</sheets></workbook>""",
            "xl/_rels/workbook.xml.rels" to
                """<Relationships><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>""",
            "xl/worksheets/sheet1.xml" to "<worksheet><sheetData/></worksheet>",
        )
        // Every listed sheet is parsed whole, so the list itself is bounded.
        val many = xlsx(workbook((1..65).joinToString("") { """<sheet name="S$it" sheetId="$it" r:id="rId1"/>""" }))
        try {
            assertFailsWith<IllegalStateException> { readSpreadsheet(many) }
        } finally {
            many.delete()
        }
        // Duplicate names would silently overwrite each other in the map.
        val duplicate = xlsx(
            workbook("""<sheet name="Menu" sheetId="1" r:id="rId1"/><sheet name="Menu" sheetId="2" r:id="rId1"/>"""),
        )
        try {
            assertFailsWith<IllegalStateException> { readSpreadsheet(duplicate) }
        } finally {
            duplicate.delete()
        }
    }
}
