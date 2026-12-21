package mitaoemate.features.coursepage

import kotlin.test.Test
import kotlin.test.assertEquals

class OccurrenceKeysTest {
    @Test
    fun blankAndRepeatedIdsGetDistinctKeys() {
        // Blank-coded courses are each their own group, so the course list can
        // hold several groups whose code is empty; keyed by code alone they
        // collided and crashed the LazyColumn.
        assertEquals(listOf("0#", "1#", "0#CSE2007", "2#"), occurrenceKeys(listOf("", "", "CSE2007", "")))
        assertEquals(listOf("0#A", "1#A", "0#B"), occurrenceKeys(listOf("A", "A", "B")))
    }

    @Test
    fun anIdEndingInHashCountCannotCollideWithARepeatedPlainId() {
        val keys = occurrenceKeys(listOf("A", "A", "1#A", "0#A"))
        assertEquals(keys.size, keys.toSet().size)
    }

    @Test
    fun emptyListStaysEmpty() {
        assertEquals(emptyList(), occurrenceKeys(emptyList()))
    }
}
