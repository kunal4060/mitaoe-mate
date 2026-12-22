package mitaoemate.features.grades

import kotlin.test.Test
import kotlin.test.assertEquals

class ResultsFormatTest {
    @Test
    fun fixed2FormatsTwoDecimalPlaces() {
        assertEquals("0.00", 0.0.fixed2())
        assertEquals("0.00", (-0.001).fixed2())
        assertEquals("8.00", 8.0.fixed2())
        assertEquals("8.10", 8.1.fixed2())
        assertEquals("8.35", 8.35.fixed2())
        assertEquals("10.00", 9.995.fixed2())
        assertEquals("-0.05", (-0.05).fixed2())
    }

    @Test
    fun creditsLabelOmitsWholeDecimals() {
        assertEquals("0", 0.0.creditsLabel())
        assertEquals("4", 4.0.creditsLabel())
        assertEquals("1.5", 1.5.creditsLabel())
        // Exact, not rounded to one decimal: the record carries
        // 3.25, so it must not be labelled 3.3.
        assertEquals("3.25", 3.25.creditsLabel())
        assertEquals("24.25", 24.25.creditsLabel())
        assertEquals("0.3", (0.1 + 0.2).creditsLabel())
        assertEquals("—", Double.POSITIVE_INFINITY.creditsLabel())
        assertEquals("—", Double.NaN.creditsLabel())
        // Drift-scale credits stay bounded, not a 300-digit label.
        assertEquals("1.0E308", (1e308).creditsLabel())
    }

}
