package mitaoemate.features.placement

/**
 * Obviously fictional demo placement drives, in the exact
 * bridge-record shape ([PlacementsRecord]) so the screen renders demo
 * and ERP data through the same path: every company is named as a
 * demo/example company, and salary stays verbatim text exactly as a
 * printed range or LPA figure would. Never presented as a real
 * account's drives; the screen labels itself demo data whenever it
 * renders this bundle. [PlacementsRecord.fetchedAtUnix] is 0: demo
 * data was never fetched.
 */
internal val demoPlacements = PlacementsRecord(
    drives = listOf(
        PlacementDriveRecord(
            company = "Demo NovaSoft (fictional)",
            date = "2027-01-15",
            salary = "₹6–8 LPA",
            eligibility = "CGPA 7.0 and above, no active backlogs",
            degreeBranch = "B.Tech Computer Engineering",
        ),
        PlacementDriveRecord(
            company = "Example FinEdge (fictional)",
            date = "2027-01-22",
            salary = "₹4.5 LPA",
            eligibility = "All branches, 60% throughout",
            degreeBranch = "B.Tech — all branches",
        ),
        PlacementDriveRecord(
            company = "Sample AutoWorks (fictional)",
            date = null,
            salary = null,
            eligibility = null,
            degreeBranch = "B.Tech Mechanical Engineering",
        ),
    ),
    fetchedAtUnix = 0uL,
)
