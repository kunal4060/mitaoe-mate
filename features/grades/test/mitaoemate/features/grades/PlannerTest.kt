package mitaoemate.features.grades

import androidx.compose.runtime.saveable.SaverScope
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import mitaoemate.core.PlanCourse

class PlannerTest {
    @Test
    fun saverRoundTripsTypedPlan() {
        val planner = Planner()
        planner.cgpa = "8.35"
        planner.completed = "54"
        planner.target = 8.75
        planner.prefilledCgpa = "8.35"
        planner.add()
        planner.update(planner.rows[1].id) { it.copy(credits = 1.5, grade = "S", code = "CSE1001", name = "Intro") }

        val scope = object : SaverScope {
            override fun canBeSaved(value: Any): Boolean = true
        }
        val saved = with(Planner.saver) { scope.save(planner) }
        val restored = Planner.saver.restore(saved!!)!!

        assertEquals("8.35", restored.cgpa)
        assertEquals("54", restored.completed)
        assertEquals(8.75, restored.target)
        assertEquals("8.35", restored.prefilledCgpa)
        assertEquals(null, restored.prefilledCompleted)
        assertEquals(planner.rows.toList(), restored.rows.toList())
        // Restored ids must not collide with the next added row.
        restored.add()
        assertEquals(restored.rows.size, restored.rows.map { it.id }.distinct().size)
    }

    @Test
    fun saverRejectsCorruptBundle() {
        val restored = Planner.saver.restore(listOf("only", "three", "fields"))!!
        assertEquals(1, restored.rows.size)
        assertEquals("", restored.cgpa)
    }

    @Test
    fun addIsBoundedAndLoadedNonFiniteCreditsRecover() {
        val planner = Planner()
        repeat(Planner.MAX_ROWS + 5) { planner.add() }
        assertEquals(Planner.MAX_ROWS, planner.rows.size)

        planner.semester = listOf(PlanCourse(code = "CSE1001", name = "Intro", credits = Double.POSITIVE_INFINITY))
        planner.loadSemester()
        assertEquals(Planner.MAX_CREDITS, planner.rows.single().credits)
        assertTrue(planner.rows.single().credits.isFinite())
    }

    @Test
    fun loadedSemesterIsCappedAtWhatTheSaverRestores() {
        val planner = Planner()
        planner.semester = List(Planner.MAX_LOADED_ROWS + 1) {
            PlanCourse(code = "CSE$it", name = "Course $it", credits = 1.0)
        }
        planner.loadSemester()
        assertEquals(Planner.MAX_LOADED_ROWS, planner.rows.size)

        val scope = object : SaverScope {
            override fun canBeSaved(value: Any): Boolean = true
        }
        val restored = Planner.saver.restore(with(Planner.saver) { scope.save(planner) }!!)!!
        assertEquals(Planner.MAX_LOADED_ROWS, restored.rows.size)
    }

    @Test
    fun saverRenumberIdsAtTheIntCeiling() {
        // A crafted bundle at Int.MAX_VALUE: maxId + 1 used to wrap
        // and the next Add resurrected a duplicate row key.
        val saved = listOf(
            "8.35", "54", "", "0", "0", Int.MAX_VALUE.toString(),
            "0", "", "0", "", "1",
            Int.MAX_VALUE.toString(), "4.0", "A", "CSE1001", "Intro",
        )
        val restored = Planner.saver.restore(saved)!!
        assertEquals("CSE1001", restored.rows.single().code)
        restored.add()
        assertEquals(restored.rows.size, restored.rows.map { it.id }.distinct().size)
    }

    @Test
    fun repeatedLoadsNearTheIntCeilingDoNotWrapIds() {
        // Restore leaves nextId at Int.MAX_VALUE - MAX_LOADED_ROWS
        // (row id one below that): the first 500-course load ends
        // exactly at the ceiling, so a second load used to wrap
        // ids negative.
        val saved = listOf(
            "8.35", "54", "", "0", "0", "0",
            "0", "", "0", "", "1",
            (Int.MAX_VALUE - Planner.MAX_LOADED_ROWS - 1).toString(), "4.0", "A", "CSE1001", "Intro",
        )
        val restored = Planner.saver.restore(saved)!!
        restored.semester = List(Planner.MAX_LOADED_ROWS) {
            PlanCourse(code = "CSE$it", name = "Course $it", credits = 1.0)
        }
        restored.loadSemester()
        assertEquals(restored.rows.size, restored.rows.map { it.id }.distinct().size)
        restored.loadSemester()
        assertEquals(restored.rows.size, restored.rows.map { it.id }.distinct().size)
        assertTrue(restored.rows.all { it.id > 0 })
    }

    @Test
    fun saverRepairsNegativeCreditsOffPickerGradeAndOutOfScaleTarget() {
        // A corrupt/stale bundle: negative credits weigh nothing and
        // dead-end the minus stepper, an off-picker grade selects and
        // weighs nothing, and a target off the 0-10 scale is clamped.
        val saved = listOf(
            "8.35", "54", "15", "0", "0", "2",
            "0", "", "0", "", "1",
            "1", "-4.0", "P", "CSE1001", "Intro",
        )
        val restored = Planner.saver.restore(saved)!!
        assertEquals(0.5, restored.rows.single().credits)
        assertEquals("A", restored.rows.single().grade)
        assertEquals(10.0, restored.target)
    }
}
