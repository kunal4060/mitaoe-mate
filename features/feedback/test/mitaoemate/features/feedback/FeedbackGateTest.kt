package mitaoemate.features.feedback

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

class FeedbackGateTest {
    @Test
    fun demoBundleOnlyForExplicitDemoAccount() {
        // Demo standing, and the DEMO2026 identity named before its
        // standing flips (trimmed, any case).
        assertEquals(
            FeedbackDataSource.DemoBundle,
            feedbackDataSource(demoStanding = true, username = null),
        )
        assertEquals(
            FeedbackDataSource.DemoBundle,
            feedbackDataSource(demoStanding = false, username = " demo2026 "),
        )
        assertEquals(
            FeedbackDataSource.DemoBundle,
            feedbackDataSource(demoStanding = false, username = null, localUser = "DEMO2026"),
        )
        // A real identity anywhere wins over a stale Demo standing:
        // the fictional rows are never shown to a real student.
        assertEquals(
            FeedbackDataSource.Bridge,
            feedbackDataSource(demoStanding = true, username = "2026CS101"),
        )
        assertEquals(
            FeedbackDataSource.Bridge,
            feedbackDataSource(demoStanding = true, username = "DEMO2026", localUser = "2026CS101"),
        )
        // Signed out / real account: bridge, never demo data.
        assertEquals(
            FeedbackDataSource.Bridge,
            feedbackDataSource(demoStanding = false, username = null),
        )
        assertEquals(
            FeedbackDataSource.Bridge,
            feedbackDataSource(demoStanding = false, username = "2026CS101"),
        )
    }

    @Test
    fun signedOutAndBlankIdentitiesAreBridge() {
        assertEquals(
            FeedbackDataSource.Bridge,
            feedbackDataSource(demoStanding = false, username = "  ", localUser = ""),
        )
        assertEquals(
            FeedbackDataSource.Bridge,
            feedbackDataSource(demoStanding = false, username = null, localUser = null),
        )
    }

    @Test
    fun demoIdentityIsTrimmedAndCaseInsensitiveInEitherSlice() {
        assertEquals(
            FeedbackDataSource.DemoBundle,
            feedbackDataSource(demoStanding = false, username = "\tDeMo2026\n"),
        )
        assertEquals(
            FeedbackDataSource.DemoBundle,
            feedbackDataSource(demoStanding = true, username = "DEMO2026", localUser = "demo2026"),
        )
    }

    @Test
    fun demoBundleIsInBridgeRecordShapeAndNeverFetched() {
        // Same shape the bridge record carries; fetchedAtUnix 0 (never
        // fetched). Status rides both lifted and as a printed field,
        // exactly as ErpRecordRow carries it, or is absent in both.
        assertEquals(0uL, demoFeedback.fetchedAtUnix)
        assertTrue(demoFeedback.rows.isNotEmpty())
        demoFeedback.rows.forEach { row ->
            val printedStatus = row.fields
                .firstOrNull { it.label.equals("status", ignoreCase = true) }?.value
            assertEquals(printedStatus, row.status)
        }
        assertTrue(demoFeedback.rows.any { it.status == null })
    }

    @Test
    fun statusIsShownVerbatimAndNeverClassified() {
        // An unrecognised status word passes through word for word:
        // no bucket, tone or rewording is invented for it.
        val row = FeedbackRowRecord(
            fields = listOf(
                FeedbackField("Form", "Course feedback"),
                FeedbackField("Status", "Under scrutiny — phase 2"),
            ),
            status = "Under scrutiny — phase 2",
        )
        assertEquals("Course feedback", row.displayTitle())
        assertEquals("Status: Under scrutiny — phase 2", row.displaySupporting())

        // A lifted status with no printed field is appended, not dropped.
        val liftedOnly = FeedbackRowRecord(
            fields = listOf(FeedbackField("Form", "Course feedback")),
            status = "Recorded",
        )
        assertEquals("Status: Recorded", liftedOnly.displaySupporting())

        // No status anywhere: nothing is invented for the subline.
        val noStatus = FeedbackRowRecord(
            fields = listOf(FeedbackField("Form", "Course feedback")),
            status = null,
        )
        assertNull(noStatus.displaySupporting())
    }
}
