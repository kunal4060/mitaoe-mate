package mitaoemate.features.marks

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

class ScoreTest {
    @Test
    fun marksRoundsHalfUpAndStripsTrailingZeros() {
        assertEquals("0", 0.0.marks())
        assertEquals("0", (-0.0).marks())
        assertEquals("0", (-0.001).marks())
        assertEquals("0", 0.0049.marks())
        assertEquals("0.01", 0.005.marks())
        assertEquals("0", 1.5e-4.marks())
        assertEquals("10", 10.0.marks())
        assertEquals("10.5", 10.50.marks())
        assertEquals("10.25", 10.25.marks())
        assertEquals("12.35", 12.345.marks())
        assertEquals("10.26", 10.255.marks())
        assertEquals("100", 99.995.marks())
        assertEquals("-1.26", (-1.255).marks())
        assertEquals("12500000", 1.25e7.marks())
    }

    @Test
    fun percentLabelRoundsHalfUpToWholePercent() {
        assertEquals("0%", 0.0.percentLabel())
        assertEquals("0%", (-0.0).percentLabel())
        assertEquals("0%", (-0.001).percentLabel())
        assertEquals("0%", 0.49.percentLabel())
        assertEquals("1%", 0.5.percentLabel())
        assertEquals("-1%", (-0.5).percentLabel())
        assertEquals("74%", 74.49.percentLabel())
        assertEquals("75%", 74.5.percentLabel())
        assertEquals("100%", 99.5.percentLabel())
    }

    @Test
    fun nonFiniteAndDriftScaleFiguresStayBounded() {
        // An obtained/max ratio (or a sum) overflowing Double range
        // must not reach a chip/total as "Infinity%"/"Infinity", and a
        // drift-scale finite figure must not expand to 300 digits.
        assertEquals("–", Double.POSITIVE_INFINITY.marks())
        assertEquals("–", Double.NaN.marks())
        assertEquals("–", Double.POSITIVE_INFINITY.percentLabel())
        assertEquals("–", Double.NaN.percentLabel())
        assertEquals((1e308).toString(), 1e308.marks())
        assertEquals("${(1e20).toString()}%", 1e20.percentLabel())
    }

    // ERP Internal Marks: Assessment Type, Marks Obtained, Max Marks only.
    // Totals are the plain obtained/max sum of posted components — never a
    // weightage share of 100 and never an SGPA.

    @Test
    fun totalsSumObtainedAndMaxOfPostedComponents() {
        val totals = marksTotals(
            listOf(
                ComponentScore(obtained = 24.0, max = 30.0, key = "ia 1"),
                ComponentScore(obtained = 16.0, max = 20.0, key = "mse"),
                ComponentScore(obtained = 40.0, max = 50.0, key = "ese"),
            ),
        )
        assertEquals(80.0, totals.obtained)
        assertEquals(100.0, totals.max)
        assertEquals(3, totals.posted)
        assertEquals(0, totals.unposted)
        assertEquals(80.0, totals.percent)
    }

    @Test
    fun unpostedComponentCountsInNeitherSum() {
        // Not posted is not 0 obtained: its Max must not dilute the percent.
        val totals = marksTotals(
            listOf(
                ComponentScore(obtained = 18.0, max = 20.0, key = "ia 1"),
                ComponentScore(obtained = null, max = 50.0, key = "ese"),
            ),
        )
        assertEquals(18.0, totals.obtained)
        assertEquals(20.0, totals.max)
        assertEquals(1, totals.posted)
        assertEquals(1, totals.unposted)
        assertEquals(90.0, totals.percent)
    }

    @Test
    fun nothingPostedHasNoPercentAndNoFakeZeroTotal() {
        val totals = marksTotals(listOf(ComponentScore(obtained = null, max = 30.0, key = "ia 1")))
        assertEquals(0, totals.posted)
        assertEquals(0.0, totals.max)
        assertNull(totals.percent)
        assertNull(marksTotals(emptyList()).percent)
    }

    @Test
    fun postedWithoutMaxKeepsObtainedButPercentIsUnknown() {
        val totals = marksTotals(
            listOf(
                ComponentScore(obtained = 12.0, max = null, key = "assignment"),
                ComponentScore(obtained = 16.0, max = 20.0, key = "mse"),
            ),
        )
        assertEquals(28.0, totals.obtained)
        assertEquals(20.0, totals.max)
        assertNull(totals.percent)
    }

    @Test
    fun corruptObtainedIsNotSummedAndPoisonsPercent() {
        val totals = marksTotals(
            listOf(
                ComponentScore(obtained = -5.0, max = 20.0, key = "ia 1"),
                ComponentScore(obtained = 16.0, max = 20.0, key = "mse"),
            ),
        )
        assertEquals(16.0, totals.obtained)
        assertEquals(1, totals.posted)
        assertNull(totals.percent)
    }

    @Test
    fun reevaluationCountsOnceKeepingTheBetterAttempt() {
        val better = marksTotals(
            listOf(
                ComponentScore(obtained = 10.0, max = 20.0, key = "mse"),
                ComponentScore(obtained = 15.0, max = 20.0, key = "mse", reevaluation = true),
            ),
        )
        assertEquals(15.0, better.obtained)
        assertEquals(20.0, better.max)
        assertEquals(1, better.components)

        val worse = marksTotals(
            listOf(
                ComponentScore(obtained = 15.0, max = 20.0, key = "mse"),
                ComponentScore(obtained = 10.0, max = 20.0, key = "mse", reevaluation = true),
            ),
        )
        assertEquals(15.0, worse.obtained)
        assertEquals(1, worse.components)
    }

    @Test
    fun reevaluationBeforeBaseCountsOnceKeepingTheBetterAttempt() {
        // The ERP may list the re-evaluation row first; that order must not
        // double-count the component in the totals or the percent.
        val betterFirst = marksTotals(
            listOf(
                ComponentScore(obtained = 15.0, max = 20.0, key = "mse", reevaluation = true),
                ComponentScore(obtained = 10.0, max = 20.0, key = "mse"),
            ),
        )
        assertEquals(15.0, betterFirst.obtained)
        assertEquals(20.0, betterFirst.max)
        assertEquals(1, betterFirst.components)
        assertEquals(1, betterFirst.posted)
        assertEquals(75.0, betterFirst.percent)

        val worseFirst = marksTotals(
            listOf(
                ComponentScore(obtained = 10.0, max = 20.0, key = "mse", reevaluation = true),
                ComponentScore(obtained = 15.0, max = 20.0, key = "mse"),
            ),
        )
        assertEquals(15.0, worseFirst.obtained)
        assertEquals(20.0, worseFirst.max)
        assertEquals(1, worseFirst.components)
        assertEquals(75.0, worseFirst.percent)
    }

    @Test
    fun foldReevaluationsLeavesOneBarSegmentWhenReevaluationComesFirst() {
        // MarksBar draws one segment per folded component, so the folded
        // list is what keeps a re-evaluation from getting a second segment.
        val folded = foldReevaluations(
            listOf(
                ComponentScore(obtained = 15.0, max = 20.0, key = "mse", reevaluation = true),
                ComponentScore(obtained = 10.0, max = 20.0, key = "mse"),
                ComponentScore(obtained = 40.0, max = 50.0, key = "ese"),
            ),
        )
        assertEquals(2, folded.size)
        assertEquals(15.0, folded[0].obtained)
        assertEquals(20.0, folded[0].max)
        assertEquals(40.0, folded[1].obtained)
    }

    @Test
    fun baseKeyFoldsRepeatedSeparatorReevaluationOntoBase() {
        // The Rust core flags any run of spaces/hyphens between "re" and
        // "evaluation" as a re-evaluation; baseKey must strip the same
        // titles or the row never folds and totals/the bar double-count it.
        assertEquals("mse", "MSE".baseKey())
        assertEquals("mse", "MSE re  evaluation".baseKey())
        assertEquals("mse", "MSE re--evaluation".baseKey())
        assertEquals("mse", "MSE re - evaluation".baseKey())
        assertEquals("mse 1", "MSE-1 (Re-evaluation)".baseKey())

        // Keys as componentScores derives them: the double-space
        // re-evaluation folds into the base and counts once.
        val totals = marksTotals(
            listOf(
                ComponentScore(obtained = 10.0, max = 20.0, key = "MSE".baseKey()),
                ComponentScore(
                    obtained = 15.0,
                    max = 20.0,
                    key = "MSE re  evaluation".baseKey(),
                    reevaluation = true,
                ),
            ),
        )
        assertEquals(15.0, totals.obtained)
        assertEquals(20.0, totals.max)
        assertEquals(1, totals.components)
    }

    @Test
    fun absentIsPostedButNeverSummedOrAwaited() {
        // Absent is a result, not a pending component and not 0 obtained:
        // it must not dilute the percent, inflate "unposted", or be summed
        // even if a stray obtained value rides along with the absent flag.
        val totals = marksTotals(
            listOf(
                ComponentScore(obtained = 18.0, max = 20.0, key = "ia 1"),
                ComponentScore(obtained = 7.0, max = 20.0, key = "mse", absent = true),
            ),
        )
        assertEquals(18.0, totals.obtained)
        assertEquals(20.0, totals.max)
        assertEquals(1, totals.posted)
        assertEquals(1, totals.absent)
        assertEquals(0, totals.unposted)
        assertEquals(90.0, totals.percent)

        val allAbsent = marksTotals(
            listOf(ComponentScore(obtained = null, max = 20.0, key = "mse", absent = true)),
        )
        assertEquals(0, allAbsent.posted)
        assertEquals(1, allAbsent.absent)
        assertEquals(0, allAbsent.unposted)
        assertNull(allAbsent.percent)
    }

    @Test
    fun baseKeyMatchesRustBoundaryAndSeparatorRules() {
        // Rust flags "MSE_re-evaluation" (underscore is not alphanumeric)
        // so baseKey must strip it or the row double-counts; a tab
        // separator is never flagged by Rust, so it must not strip and
        // fold a distinct component into a re-evaluation's base.
        assertEquals("mse", "MSE_re-evaluation".baseKey())
        assertEquals("mse", "MSE.reevaluation".baseKey())
        assertEquals("mse re evaluation", "MSE re\tevaluation".baseKey())
        assertEquals("pre evaluation", "Pre-evaluation".baseKey())
        assertEquals("mse re evaluation2", "MSE re-evaluation2".baseKey())

        val totals = marksTotals(
            listOf(
                ComponentScore(obtained = 10.0, max = 20.0, key = "MSE".baseKey()),
                ComponentScore(
                    obtained = 15.0,
                    max = 20.0,
                    key = "MSE_re-evaluation".baseKey(),
                    reevaluation = true,
                ),
            ),
        )
        assertEquals(15.0, totals.obtained)
        assertEquals(20.0, totals.max)
        assertEquals(1, totals.components)
    }

    @Test
    fun repeatedAssessmentTypeWithoutReevaluationBothCount() {
        val totals = marksTotals(
            listOf(
                ComponentScore(obtained = 8.0, max = 10.0, key = "quiz"),
                ComponentScore(obtained = 9.0, max = 10.0, key = "quiz"),
            ),
        )
        assertEquals(17.0, totals.obtained)
        assertEquals(20.0, totals.max)
        assertEquals(2, totals.components)
    }

    @Test
    fun baseKeyKeepsNonAsciiLetters() {
        // An ASCII-only strip collapsed distinct titles to one key
        // and erased a wholly non-ASCII title to "", so its
        // re-evaluation never folded into its base.
        assertEquals("mse é", "MSE-é".baseKey())
        assertEquals("mse ü", "MSE-ü".baseKey())
        assertEquals("परीक्षा".baseKey(), "परीक्षा (Re-evaluation)".baseKey())
    }

    @Test
    fun overflowingSumsHaveNoPercentChip() {
        // Individually finite marks can sum past Double range: the
        // percent must be unknown, never "Infinity%"/"NaN%".
        val totals = marksTotals(
            listOf(
                ComponentScore(obtained = 1e308, max = 1e308, key = "a"),
                ComponentScore(obtained = 1e308, max = 1e308, key = "b"),
            ),
        )
        assertNull(totals.percent)
    }

    @Test
    fun overflowingMaxSumHasNoFakeZeroPercent() {
        // The obtained sum stays finite while the max sum overflows:
        // finite/infinite divides to a finite 0%, but the true ratio
        // is 50%, so the percent must be unknown, never a 0% chip.
        val totals = marksTotals(
            listOf(
                ComponentScore(obtained = 1e308, max = 1e308, key = "a"),
                ComponentScore(obtained = 0.0, max = 1e308, key = "b"),
            ),
        )
        assertNull(totals.percent)
    }

    @Test
    fun absentReevaluationSupersedesUnpostedOrCorruptBase() {
        // Absent is a result that is in: it must count as absent (not
        // awaited) over an unposted base, and supersede a corrupt
        // base instead of the corrupt row winning on obtained.
        val overUnposted = marksTotals(
            listOf(
                ComponentScore(obtained = null, max = 20.0, key = "mse"),
                ComponentScore(obtained = null, max = 20.0, key = "mse", reevaluation = true, absent = true),
            ),
        )
        assertEquals(1, overUnposted.absent)
        assertEquals(0, overUnposted.unposted)
        assertEquals(1, overUnposted.components)

        val overCorrupt = marksTotals(
            listOf(
                ComponentScore(obtained = -5.0, max = 20.0, key = "mse"),
                ComponentScore(obtained = null, max = 20.0, key = "mse", reevaluation = true, absent = true),
                ComponentScore(obtained = 16.0, max = 20.0, key = "ia 1"),
            ),
        )
        assertEquals(1, overCorrupt.absent)
        assertEquals(80.0, overCorrupt.percent)
    }

    @Test
    fun baseKeyKeepsLetterAndOtherNumbers() {
        // Rust's is_alphanumeric keeps ²/Ⅷ; folding them to a space
        // merged "Quiz²" into "Quiz" and could fold a re-evaluation
        // into the wrong base.
        assertEquals("quiz²", "Quiz²".baseKey())
        assertEquals("quiz", "Quiz".baseKey())
        assertEquals("mse²re evaluation", "MSE²re-evaluation".baseKey())
    }

    @Test
    fun knownShareReevaluationBeatsUnknownMaxAttempt() {
        // 15 with no usable Max may be 15%: it must not displace a
        // known 10/20 on obtained alone and turn the percent unknown
        // (the Rust core's better_attempt keeps the known share).
        val unknownReeval = marksTotals(
            listOf(
                ComponentScore(obtained = 10.0, max = 20.0, key = "mse"),
                ComponentScore(obtained = 15.0, max = null, key = "mse", reevaluation = true),
            ),
        )
        assertEquals(10.0, unknownReeval.obtained)
        assertEquals(50.0, unknownReeval.percent)
        val unknownBase = marksTotals(
            listOf(
                ComponentScore(obtained = 15.0, max = null, key = "mse"),
                ComponentScore(obtained = 10.0, max = 20.0, key = "mse", reevaluation = true),
            ),
        )
        assertEquals(10.0, unknownBase.obtained)
        assertEquals(50.0, unknownBase.percent)
    }

    @Test
    fun totalsDoNotDependOnListingOrder() {
        // Float addition is not associative: 1e16 + 1 + 1 loses both
        // 1s, 1 + 1 + 1e16 keeps them; the same rows permuted must
        // give the same total.
        val rows = listOf(
            ComponentScore(obtained = 1e16, max = 1e16, key = "a"),
            ComponentScore(obtained = 1.0, max = 1.0, key = "b"),
            ComponentScore(obtained = 1.0, max = 1.0, key = "c"),
        )
        assertEquals(
            marksTotals(rows).obtained,
            marksTotals(rows.reversed()).obtained,
        )
        assertEquals(10000000000000002.0, marksTotals(rows).obtained)
    }

    @Test
    fun baseKeyKeepsSupplementaryPlaneLetters() {
        // Deseret 𐐨 is a surrogate pair: per-Char folding erased it,
        // merging distinct titles while the Rust core keeps it.
        assertEquals("quiz 𐐨", "Quiz-𐐨".baseKey())
        assertEquals("quiz", "Quiz".baseKey())
        assertEquals("𐐨", "𐐨 (Re-evaluation)".baseKey())
    }

    @Test
    fun overflowingComponentPercentIsStrongNotUnposted() {
        val component = ComponentScore(obtained = 1.0, max = Double.MIN_VALUE, key = "a")
        assertEquals(
            mitaoemate.core.ScoreBand.STRONG,
            component.displayBand,
        )
    }

    @Test
    fun baseKeyKeepsCombiningMarksAndSymbolTitles() {
        // Matras/virama are part of the letter: dropping them keyed
        // "परीक्षा" as "प र क ष" and merged titles differing only in a
        // matra, so a re-evaluation could fold into the wrong base.
        assertEquals("परीक्षा", "परीक्षा".baseKey())
        assertTrue("परीक्षा".baseKey() != "परिक्षा".baseKey())
        assertEquals("परीक्षा", "परीक्षा (Re-evaluation)".baseKey())
        // A symbol-only title folded to an empty key, which never folds
        // its re-evaluation in and double-counts the component.
        assertEquals("★", "★".baseKey())
        assertEquals("★", "★ (Re-evaluation)".baseKey())
        val totals = marksTotals(
            listOf(
                ComponentScore(obtained = 10.0, max = 20.0, key = "★".baseKey()),
                ComponentScore(
                    obtained = 15.0, max = 20.0,
                    key = "★ (Re-evaluation)".baseKey(), reevaluation = true,
                ),
            ),
        )
        assertEquals(1, totals.components)
        assertEquals(15.0, totals.obtained)
    }

    @Test
    fun overflowingCoursePercentIsStrongNotUnposted() {
        // The component band already reads an overflowing ratio as
        // STRONG; the course band read the same totals as NOT_POSTED
        // because percent is null on overflow.
        val ratio = marksTotals(
            listOf(ComponentScore(obtained = 1.0, max = Double.MIN_VALUE, key = "a")),
        )
        assertNull(ratio.percent)
        assertEquals(mitaoemate.core.ScoreBand.STRONG, ratio.displayBand)
        val sum = marksTotals(
            listOf(
                ComponentScore(obtained = 1e308, max = 10.0, key = "a"),
                ComponentScore(obtained = 1e308, max = 10.0, key = "b"),
            ),
        )
        assertEquals(mitaoemate.core.ScoreBand.STRONG, sum.displayBand)
        // An infinite max sum is genuinely unknown (could be 50%).
        val unknown = marksTotals(
            listOf(
                ComponentScore(obtained = 1e308, max = 1e308, key = "a"),
                ComponentScore(obtained = 0.0, max = 1e308, key = "b"),
            ),
        )
        assertEquals(mitaoemate.core.ScoreBand.NOT_POSTED, unknown.displayBand)
    }
}
