package mitaoemate.features.erp

import kotlin.test.Test
import kotlin.test.assertEquals

class ErpSearchTest {
    @Test
    fun sameUrlUnderADifferentTitleIsListedOnce() {
        // A recent recorded under an older title for a URL the menu still
        // lists: label+route alone kept both, and the match rows then
        // duplicated their `match:<url>` LazyColumn key and crashed.
        val menu = listOf(ErpPage("student/profile", "My Profile", "Student"))
        val recent = listOf(ErpPage("student/profile", "Profile", "Student"))
        assertEquals(menu, erpSearchablePages(menu, recent))
    }

    @Test
    fun recentOnlyPagesStaySearchableAndMenuItemWins() {
        val menu = listOf(ErpPage("student/profile", "My Profile", "Student"))
        val recent = listOf(
            ErpPage("student/profile", "My Profile", "Student"),
            ErpPage("student/hostel", "Hostel", "Student"),
        )
        assertEquals(menu + recent[1], erpSearchablePages(menu, recent))
    }
}
