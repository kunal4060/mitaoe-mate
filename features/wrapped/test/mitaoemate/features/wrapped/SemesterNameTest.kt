package mitaoemate.features.wrapped

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotEquals

class SemesterNameTest {
    @Test
    fun mitaoeSemesterNamesKeepTheirNumber() {
        assertEquals("Sem 3", shortName("Semester 3 (2026-27)"))
        assertEquals("Sem 3", shortName("Semester 3"))
        assertEquals("Sem 5", shortName("  semester   5  (2026-27) "))
        // The bug: every MITAOE semester shortened to the same "Semester",
        // so the opening heading and both compare bars were identical.
        assertNotEquals(shortName("Semester 2 (2025-26)"), shortName("Semester 3 (2026-27)"))
    }

    @Test
    fun seasonNamesKeepTheirFirstToken() {
        assertEquals("Winter", shortName("Winter Semester 2026-27"))
        assertEquals("Fall", shortName("Fall Semester 2025-26"))
        assertEquals("Winter", shortName("Winter 2026-27"))
    }

    @Test
    fun unknownLabelsAreNotInventedOrTruncatedMidWord() {
        assertEquals("Monsoon", shortName("Monsoon 2026"))
        assertEquals("Semester", shortName("Semester"))
        assertEquals("", shortName("  "))
    }

    @Test
    fun badgeCarriesSemesterNumberAndYear() {
        assertEquals("3·26", semesterBadge("Semester 3 (2026-27)", 2026))
        assertEquals("4·27", semesterBadge("Semester 4 (2026-27)", 2027))
        assertEquals("W26", semesterBadge("Winter Semester 2026-27", 2026))
        assertEquals("F25", semesterBadge("Fall Semester 2025-26", 2025))
    }

    @Test
    fun chipStillKeepsTheYear() {
        assertEquals("Sem 3 (2026-27)", semesterChip("Semester 3 (2026-27)"))
    }
}
