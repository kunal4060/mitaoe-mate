package mitaoemate.features.grievance

/**
 * Obviously fictional demo grievance history, in the exact
 * bridge-record shape ([GrievanceRecord]) so the screen renders
 * demo and ERP data through the same path: generic printed
 * columns in `fields`, the status lifted out verbatim. Never
 * presented as a real account's history; the screen labels itself
 * demo data whenever it renders this bundle.
 * [GrievanceRecord.fetchedAtUnix] is 0: demo data was never fetched.
 */
internal val demoGrievanceHistory = GrievanceRecord(
    history = listOf(
        GrievanceRowRecord(
            fields = listOf(
                GrievanceField("Subject", "Library book renewal"),
                GrievanceField("Category", "Library"),
                GrievanceField("Date", "2026-12-10"),
            ),
            status = "Under review",
        ),
        GrievanceRowRecord(
            fields = listOf(
                GrievanceField("Subject", "Hostel water supply"),
                GrievanceField("Category", "Hostel"),
                GrievanceField("Date", "2026-11-28"),
            ),
            status = "Resolved",
        ),
    ),
    fetchedAtUnix = 0uL,
)
