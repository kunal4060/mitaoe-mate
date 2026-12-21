package mitaoemate.ui

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

class StringsTest {
    @Test
    fun languageResolution() {
        assertEquals(AppLanguage.Hindi, AppLanguage.of("hi"))
        assertEquals(AppLanguage.Hindi, AppLanguage.of("hi-IN"))
        assertEquals(AppLanguage.Marathi, AppLanguage.of("mr_IN"))
        assertEquals(AppLanguage.English, AppLanguage.of("en"))
        assertEquals(AppLanguage.English, AppLanguage.of(null))
        assertEquals(AppLanguage.English, AppLanguage.of("te"))
    }

    @Test
    fun hindiAndMarathiAreActuallyTranslated() {
        val en = appStrings(AppLanguage.English)
        val hi = appStrings(AppLanguage.Hindi)
        val mr = appStrings(AppLanguage.Marathi)
        // Core surfaces named in DESIGN-REVIEW P1 #16: nav, attendance, timetable, login, settings.
        for (pick in listOf<(AppStrings) -> String>(
            { it.timetable }, { it.attendance }, { it.settings }, { it.signIn },
            { it.present }, { it.today }, { it.loginDisclaimerDemo },
        )) {
            assertNotEquals(pick(en), pick(hi))
            assertNotEquals(pick(en), pick(mr))
            assertTrue(pick(hi).isNotBlank() && pick(mr).isNotBlank())
        }
        assertTrue(hi.language.complexScript && mr.language.complexScript)
        assertTrue(!en.language.complexScript)
    }

    @Test
    fun featureAndGroupLabels() {
        val hi = appStrings(AppLanguage.Hindi)
        assertEquals(hi.timetable, hi.featureLabel("timetable"))
        assertEquals(hi.messOrExams, hi.featureLabel("mess_or_exams"))
        assertNull(hi.featureLabel("no-such-feature"))
        assertEquals(hi.classesGroup, hi.groupLabel("Classes"))
        assertEquals("Unknown", hi.groupLabel("Unknown"))
    }

    @Test
    fun formatFillsPlaceholders() {
        val en = appStrings(AppLanguage.English)
        assertEquals("3 new changes", en.format(en.newChanges, 3))
        assertEquals("Version 1.2 · What's new and credits", en.format(en.versionWhatsNew, "1.2"))
    }
}
