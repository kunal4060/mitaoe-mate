package mitaoemate.features.grades

import kotlin.test.Test
import kotlin.test.assertEquals

class CountUpTest {
    @Test
    fun countUpTargetNeverHandsTheAnimatableANonFiniteFloat() {
        assertEquals(8.75f, countUpTarget(8.75))
        assertEquals(0f, countUpTarget(0.0))
        // Non-finite values animate to 0, never NaN/Infinity.
        assertEquals(0f, countUpTarget(Double.NaN))
        assertEquals(0f, countUpTarget(Double.POSITIVE_INFINITY))
        assertEquals(0f, countUpTarget(Double.NEGATIVE_INFINITY))
        // A finite Double past Float.MAX_VALUE converts to Float
        // Infinity; it must be stopped the same way, or the animatable
        // sticks at Infinity for every later value.
        assertEquals(0f, countUpTarget(1e308))
        assertEquals(0f, countUpTarget(-1e308))
    }
}
