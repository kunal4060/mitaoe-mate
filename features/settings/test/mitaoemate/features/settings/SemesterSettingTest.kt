package mitaoemate.features.settings

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import mitaoemate.core.Semester

/**
 * The Settings semester row (SemesterSetting.kt) is a label only:
 * it shows the known semester's label and hides when there is no
 * honest label. There is no pick sheet behind it.
 */
class SemesterSettingTest {
    private fun semester(id: String, name: String) =
        Semester(id = id, name = name, season = name, year = "", note = "")

    private val current = semester("DEC2026-III", "Semester III (DECEMBER 2026)")
    private val demo = listOf(
        semester("AP2026272", "Winter Semester 2026-27"),
        semester("AP2026271", "Fall Semester 2026-27"),
    )

    @Test
    fun singleFixedSemesterIsTheLabel() {
        assertEquals("Semester III (DECEMBER 2026)", semesterSettingLabel(listOf(current), null))
        assertEquals("Semester III (DECEMBER 2026)", semesterSettingLabel(listOf(current), ""))
        assertEquals(
            "Semester III (DECEMBER 2026)",
            semesterSettingLabel(listOf(current, current.copy()), "DEC2026-III"),
        )
    }

    @Test
    fun heldPickIsTheLabelAmongSeveral() {
        assertEquals("Fall Semester 2026-27", semesterSettingLabel(demo, "AP2026271"))
    }

    @Test
    fun noHonestLabelHidesTheRow() {
        // Nothing known yet, nothing offered, several with none
        // held, and a stale held pick the list no longer contains:
        // the row hides instead of guessing or offering a pick.
        assertNull(semesterSettingLabel(emptyList(), null))
        assertNull(semesterSettingLabel(listOf(semester(" ", "Ghost")), null))
        assertNull(semesterSettingLabel(demo, null))
        assertNull(semesterSettingLabel(demo, "AP2026270"))
        assertNull(semesterSettingLabel(listOf(current), "DEC2025-II"))
    }
}
