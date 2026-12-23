package mitaoemate.features.feedback

/**
 * Obviously fictional demo feedback history, in the exact
 * bridge-record shape ([FeedbackRecord]) so the screen renders demo
 * and ERP data through the same path: generic label/value rows with
 * the status lifted out and also present as a printed field, exactly
 * as the bridge record carries it. The real grid's columns are
 * unverified, so these labels claim nothing about them — the rows
 * are invented and labelled demo wherever they render.
 * [FeedbackRecord.fetchedAtUnix] is 0: demo data was never fetched.
 */
internal val demoFeedback = FeedbackRecord(
    rows = listOf(
        FeedbackRowRecord(
            fields = listOf(
                FeedbackField("Form", "Course feedback — Semester 3"),
                FeedbackField("Subject", "Data Structures (demo)"),
                FeedbackField("Status", "Recorded"),
            ),
            status = "Recorded",
        ),
        FeedbackRowRecord(
            fields = listOf(
                FeedbackField("Form", "Course feedback — Semester 3"),
                FeedbackField("Subject", "Operating Systems (demo)"),
                FeedbackField("Status", "Awaiting response"),
            ),
            status = "Awaiting response",
        ),
        FeedbackRowRecord(
            fields = listOf(
                FeedbackField("Form", "Faculty feedback — Semester 2"),
                FeedbackField("Subject", "Database Systems (demo)"),
            ),
            status = null,
        ),
    ),
    fetchedAtUnix = 0uL,
)
