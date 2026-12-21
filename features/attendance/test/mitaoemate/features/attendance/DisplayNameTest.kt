package mitaoemate.features.attendance

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import mitaoemate.core.AttendanceCourse
import mitaoemate.core.ClassKind

private fun course(code: String, name: String) =
    AttendanceCourse(
        "key", "AP2026", "ETH", code, name, ClassKind.THEORY, "PC", "Faculty",
        3, 4, 4, 3, 4, 0, 0.0, null, true, 0, 0, "", false, null, null, "",
    )

class DisplayNameTest {
    @Test
    fun nameWinsWhenPresent() {
        assertEquals("Data Structures", course("CSE1001", "Data Structures").displayName)
        assertEquals("Data Structures", course("CSE1001", "  Data Structures  ").displayName)
    }

    @Test
    fun codeOnlyErpShowsTheCode() {
        // The course-name join missed: no name, so the code is the honest label.
        assertEquals("CSE1001", course("CSE1001", "").displayName)
        assertEquals("CSE1001", course("CSE1001", "   ").displayName)
        assertEquals("CSE1001", course("  CSE1001  ", "").displayName)
    }

    @Test
    fun neverBlankWhenNameAndCodeBothMissing() {
        assertEquals("Unnamed course", course("", "").displayName)
        assertEquals("Unnamed course", course("  ", " ").displayName)
        assertTrue(course("", "").displayName.isNotBlank())
    }
}
