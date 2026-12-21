package mitaoemate.features.coursepage

import kotlin.test.Test
import kotlin.test.assertEquals

class InitialsTest {
    @Test
    fun initialsSkipTitlesAndUseFirstAndLastName() {
        assertEquals("MN", initials("Prof. Meera Nair"))
        assertEquals("AK", initials("Dr. A. P. J. Abdul Kalam"))
        assertEquals("MN", initials("Meera Suresh Nair"))
        assertEquals("MN", initials("(Meera) Nair!"))
    }

    @Test
    fun initialsKeepSupplementaryPlaneLettersWhole() {
        // Deseret small letter: take(1) would halve its surrogate pair.
        assertEquals("\uD801\uDC00D", initials("\uD801\uDC28bc Def"))
    }

    @Test
    fun initialsFallBackForSingleOrMissingNames() {
        assertEquals("K", initials("kunal"))
        assertEquals("•", initials(""))
        assertEquals("•", initials("   "))
        assertEquals("•", initials("Dr."))
    }
}
