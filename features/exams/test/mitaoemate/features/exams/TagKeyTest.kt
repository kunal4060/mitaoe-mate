package mitaoemate.features.exams

import kotlin.test.Test
import kotlin.test.assertEquals

class TagKeyTest {
    @Test
    fun tagKeyIsStableLowercaseHyphenatedTestTagSegment() {
        assertEquals("cat-1", "CAT 1".tagKey())
        assertEquals("end-semester", "End Semester".tagKey())
        assertEquals("fat", "FAT".tagKey())
        assertEquals("", "".tagKey())
        // Whitespace runs of any kind collapse to one hyphen, ends trimmed:
        // raw tabs/newlines must not ride into a test tag.
        assertEquals("cat-1", "  CAT\t 1\n".tagKey())
        assertEquals("cat-1", "CAT  1".tagKey())
    }
}
