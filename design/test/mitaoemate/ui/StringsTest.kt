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
        assertEquals(AppLanguage.Hindi, AppLanguage.of("HI"))
        assertEquals(AppLanguage.Marathi, AppLanguage.of("mr-IN"))
        assertEquals(AppLanguage.English, AppLanguage.of(""))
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
        assertTrue(hi.appLanguage.complexScript && mr.appLanguage.complexScript)
        assertTrue(!en.appLanguage.complexScript)
    }

    @Test
    fun semesterCopyIsDirectEntryNotChooseSemester() {
        // MITAOE has no app-wide semester pick (FIX H truth doc): the
        // legacy-named fields must not tell the student to choose one
        // or to change it in Settings, in any language's English loan
        // words either.
        val en = appStrings(AppLanguage.English)
        for (copy in listOf(en.chooseSemester, en.chooseSemesterBody, en.noSemesters, en.noSemestersBody)) {
            assertTrue("Choose your semester" !in copy && "Pick the semester" !in copy, copy)
            assertTrue("change it later in Settings" !in copy, copy)
        }
        assertTrue("nothing to choose" in en.chooseSemesterBody)
        // The degraded/onboarding strings are real translations, not
        // English fallbacks.
        val hi = appStrings(AppLanguage.Hindi)
        val mr = appStrings(AppLanguage.Marathi)
        for (pick in listOf<(AppStrings) -> String>(
            { it.chooseSemester }, { it.noSemesters }, { it.currentTermLoading },
            { it.onboardingTitle }, { it.onboardingBody },
        )) {
            assertNotEquals(pick(en), pick(hi))
            assertNotEquals(pick(en), pick(mr))
            assertTrue(pick(hi).isNotBlank() && pick(mr).isNotBlank())
        }
    }

    @Test
    fun featureAndGroupLabels() {
        val hi = appStrings(AppLanguage.Hindi)
        assertEquals(hi.timetable, hi.featureLabel("timetable"))
        assertNull(hi.featureLabel("mess_or_exams"))
        assertNull(hi.featureLabel("no-such-feature"))
        assertEquals(hi.classesGroup, hi.groupLabel("Classes"))
        assertEquals("Unknown", hi.groupLabel("Unknown"))
    }

    @Test
    fun formatFillsPlaceholders() {
        val en = appStrings(AppLanguage.English)
        assertEquals("3 new changes", en.format(en.newChanges, 3))
        assertEquals("Version 1.2 · What's new and credits", en.format(en.versionWhatsNew, "1.2"))
        assertEquals("100%", en.format("100%%"))
        // The %% escape wins over the placeholder it prefixes: "%%1$s" is the
        // literal text "%1$s", never argument 1 with a stray "%".
        assertEquals("%1\$s", en.format("%%1\$s", "x"))
        // Out-of-range and Int-overflowing indices stay literal, not a bare "%".
        assertEquals("%2\$s", en.format("%2\$s", "only"))
        assertEquals("%0\$s", en.format("%0\$s", "only"))
        assertEquals("%9999999999\$s", en.format("%9999999999\$s", "only"))
        // Single pass: an argument that itself looks like a placeholder (a
        // version string, a name) stays literal, never substituted again.
        assertEquals("%2\$s", en.format("%1\$s", "%2\$s", "x"))
    }
}
