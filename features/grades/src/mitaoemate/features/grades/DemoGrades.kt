package mitaoemate.features.grades

/**
 * Obviously fictional demo results, in the exact bridge-record
 * shape ([GradesRecord]) so the screen renders demo and ERP data
 * through the same path: per-semester summary rows as Result
 * Details prints them, SGPA/CGPA as printed figures. Never
 * presented as a real account's results; the screen labels itself
 * demo data whenever it renders this bundle.
 * [GradesRecord.fetchedAtUnix] is 0: demo data was never fetched.
 * Mirrors the Rust demo bundle's `results` payload
 * (rust/mmate-core/assets/demo.json).
 */
internal val demoGrades = GradesRecord(
    semester = "Semester 3",
    session = "2026-27",
    courses = emptyList(),
    summaries = listOf(
        GradesSummaryRecord(
            session = "2025-26",
            section = null,
            registeredCourses = 6u,
            failedCourses = 0u,
            registeredCredits = 22f,
            earnedCredits = 22f,
            sgpa = 8.42f,
            cgpa = 8.42f,
            resultDate = null,
        ),
        GradesSummaryRecord(
            session = "2025-26",
            section = null,
            registeredCourses = 6u,
            failedCourses = 0u,
            registeredCredits = 22f,
            earnedCredits = 22f,
            sgpa = 8.71f,
            cgpa = 8.56f,
            resultDate = null,
        ),
    ),
    sgpa = 8.71f,
    cgpa = 8.56f,
    isPublished = true,
    totalCredits = 44f,
    schemaVerified = true,
    fetchedAtUnix = 0uL,
)
