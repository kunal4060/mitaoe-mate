package mitaoemate.features.admitcard

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class AdmitCardHardeningTest {
    private fun row(
        courseName: String? = "B.Tech Computer Engineering",
        examName: String? = "End Semester Examination",
        courseCode: String? = null,
        seatNo: String? = null,
        extra: List<AdmitExtraField> = listOf(
            AdmitExtraField("Session", "2026–27"),
            AdmitExtraField("Registration Type", "Regular"),
            AdmitExtraField("Semester", "Semester 3"),
        ),
    ) = AdmitCardRowRecord(courseCode, courseName, examName, seatNo, extra)

    @Test
    fun rowTitleAndSupportingRenderPrintedFieldsOnly() {
        assertEquals("B.Tech Computer Engineering", row().displayTitle())
        assertEquals(
            "End Semester Examination · Session: 2026–27 · " +
                "Registration Type: Regular · Semester: Semester 3",
            row().displaySupporting(),
        )
        // Absent fields stay absent: no seat/code is invented, and a
        // row with nothing printed states it instead of rendering blank.
        val bare = row(courseName = null, examName = null, extra = emptyList())
        assertEquals("Admit card row", bare.displayTitle())
        assertEquals("Details not printed in ERP", bare.displaySupporting())
        // The real page has no Seat No column: even a seat value on
        // the record is never shown (it could only be stale/invented).
        assertTrue(!row(seatNo = "A-214").displaySupporting().contains("Seat"))
        assertTrue(!row(seatNo = "A-214").displaySupporting().contains("A-214"))
        // Blank extras never render as empty claims.
        val blankExtra = row(extra = listOf(AdmitExtraField(" ", "x"), AdmitExtraField("Session", " ")))
        assertEquals("End Semester Examination", blankExtra.displaySupporting())
    }

    @Test
    fun duplicateSyncRowsCollapseAfterNormalisation() {
        val padded = row(
            courseName = "  b.tech   computer engineering ",
            extra = listOf(
                AdmitExtraField("session", "2026–27"),
                AdmitExtraField("Registration Type", "regular"),
                AdmitExtraField("Semester", "Semester  3"),
            ),
        )
        val other = row(examName = "Mid Semester Examination")
        val distinct = listOf(row(), padded, other).distinctAdmitRows()
        assertEquals(2, distinct.size)
        assertEquals("End Semester Examination", distinct[0].examName)
        assertEquals("Mid Semester Examination", distinct[1].examName)
    }

    @Test
    fun downloadNoteNeverClaimsWithheldOrUnwiredDownload() {
        assertEquals(
            "ERP hasn't offered a hall-ticket download yet",
            admitDownloadNote(downloadAvailable = false, isDemo = false),
        )
        assertTrue(
            admitDownloadNote(downloadAvailable = true, isDemo = false)
                .contains("isn't wired yet"),
        )
        assertEquals(
            "Demo only — no real hall ticket to open",
            admitDownloadNote(downloadAvailable = true, isDemo = true),
        )
        assertEquals(
            "Demo only — no real hall ticket to open",
            admitDownloadNote(downloadAvailable = false, isDemo = true),
        )
        assertEquals(
            "2 rows as printed in ERP · hall-ticket download offered by ERP",
            admitHeroSupporting(2, downloadAvailable = true, isDemo = false),
        )
        assertEquals(
            "No rows printed in ERP · no download offered yet (demo)",
            admitHeroSupporting(0, downloadAvailable = false, isDemo = true),
        )
    }

    @Test
    fun printedFieldsAreCleanedToOneLine() {
        // Newlines, line separators and bidi format controls cannot
        // fake a second line of UI copy or reorder the line.
        assertEquals("B.Tech CSE", cleanAdmitField("B.Tech\nCSE"))
        assertEquals("Semester 3", cleanAdmitField("Semester\u20283"))
        assertEquals("Regular", cleanAdmitField("Regu\u202elar"))
        assertEquals("", cleanAdmitField("\u202e\u200f"))
        assertEquals("A B", cleanAdmitField("  A \t  B  "))
    }

    @Test
    fun seatNeverShownAndCodeOnlyWhenPrinted() {
        assertTrue(!row().displaySupporting().contains("Seat"))
        assertTrue(!row(seatNo = "A-214").displaySupporting().contains("Seat"))
        assertTrue(row(courseCode = "CS301").displaySupporting().contains("CS301"))
        // Headline falls back exam → code, never blank.
        assertEquals(
            "End Semester Examination",
            row(courseName = " ").displayTitle(),
        )
        assertEquals(
            "CS301",
            row(courseName = null, examName = null, courseCode = "CS301").displayTitle(),
        )
    }

    @Test
    fun heroSupportingSingularAndDemoWording() {
        assertEquals(
            "1 row as printed in ERP · no download offered yet",
            admitHeroSupporting(1, downloadAvailable = false, isDemo = false),
        )
        assertEquals(
            "3 rows as printed in ERP · hall-ticket download offered by ERP (demo)",
            admitHeroSupporting(3, downloadAvailable = true, isDemo = true),
        )
    }
}
