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
    fun semesterCopyIsDemoOnly() {
        // A real account never sees a semester pick: the surviving
        // choose/no-semesters fields are the demo account's sample
        // pick copy, so every line is demo-labelled and none of it
        // describes a real student's current term or ERP account as
        // the thing being chosen.
        val en = appStrings(AppLanguage.English)
        for (copy in listOf(en.chooseSemester, en.chooseSemesterBody, en.noSemesters, en.noSemestersBody)) {
            assertTrue("demo" in copy.lowercase() || "sample" in copy.lowercase(), copy)
            assertTrue("current semester" !in copy.lowercase(), copy)
            assertTrue("current term" !in copy.lowercase(), copy)
        }
        assertTrue("not your ERP account" in en.chooseSemesterBody)
        // The demo/onboarding strings are real translations, not
        // English fallbacks.
        val hi = appStrings(AppLanguage.Hindi)
        val mr = appStrings(AppLanguage.Marathi)
        for (pick in listOf<(AppStrings) -> String>(
            { it.chooseSemester }, { it.chooseSemesterBody },
            { it.noSemesters }, { it.noSemestersBody },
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
