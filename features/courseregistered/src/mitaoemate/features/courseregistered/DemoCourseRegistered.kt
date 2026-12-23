package mitaoemate.features.courseregistered

/**
 * Obviously fictional demo registered courses, in the exact
 * bridge-record shape ([CourseRegisteredRecord]) so the screen
 * renders demo and ERP data through the same path: printed
 * session/semester, course rows with their verbatim fields (one
 * audit course at a printed 0 credits and one honor course, so the
 * only-when-true flag rendering is exercised; no backlog course),
 * the registration slip on offer as a flag only, and the total
 * credits and counts the bridge would derive. Never presented as a
 * real account's registration; the screen labels itself demo data
 * whenever it renders this bundle.
 * [CourseRegisteredRecord.fetchedAtUnix] is 0: demo data was never
 * fetched.
 */
internal val demoCourseRegistered = CourseRegisteredRecord(
    session = "2026–27",
    semester = "Semester 3",
    courses = listOf(
        RegisteredCourseRecord(
            courseCode = "23CS301",
            courseName = "Data Structures",
            credits = 4f,
            isAudit = false,
            isHonor = false,
            isBacklog = false,
            courseType = "Theory",
            session = "2026–27",
            semester = "Semester 3",
            section = "A",
            courseStatus = "Registered",
            examType = "Regular",
            registrationType = "Regular",
        ),
        RegisteredCourseRecord(
            courseCode = "23CS302",
            courseName = "Database Management Systems",
            credits = 3f,
            isAudit = false,
            isHonor = true,
            isBacklog = false,
            courseType = "Theory",
            session = "2026–27",
            semester = "Semester 3",
            section = "A",
            courseStatus = "Registered",
            examType = "Regular",
            registrationType = "Regular",
        ),
        RegisteredCourseRecord(
            courseCode = "23CS303",
            courseName = "Operating Systems Lab",
            credits = 1f,
            isAudit = false,
            isHonor = false,
            isBacklog = false,
            courseType = "Lab",
            session = "2026–27",
            semester = "Semester 3",
            section = "A1",
            courseStatus = "Registered",
            examType = "Regular",
            registrationType = "Regular",
        ),
        RegisteredCourseRecord(
            courseCode = "23HS301",
            courseName = "Professional Ethics",
            credits = 0f,
            isAudit = true,
            isHonor = false,
            isBacklog = false,
            courseType = "Theory",
            session = "2026–27",
            semester = "Semester 3",
            section = "A",
            courseStatus = "Registered",
            examType = "Regular",
            registrationType = "Audit",
        ),
    ),
    registrationSlipAvailable = true,
    totalCredits = 8f,
    auditCount = 1u,
    honorCount = 1u,
    backlogCount = 0u,
    fetchedAtUnix = 0uL,
)
