package mitaoemate.features.examregistration

/**
 * Obviously fictional demo exam registration, in the exact
 * bridge-record shape ([ExamRegistrationRecord]) so the screen
 * renders demo and ERP data through the same path: printed
 * semester/session, course rows with their status verbatim (one
 * row not yet registered, so the unclassified status rendering is
 * exercised), an unmapped column riding in `extra`, and the
 * registered count the bridge would derive. Never presented as a
 * real account's registration; the screen labels itself demo data
 * whenever it renders this bundle.
 * [ExamRegistrationRecord.fetchedAtUnix] is 0: demo data was never
 * fetched.
 */
internal val demoExamRegistration = ExamRegistrationRecord(
    semester = "Semester 3",
    session = "2026–27",
    rows = listOf(
        ExamRegistrationRowRecord(
            courseCode = "23CS301",
            courseName = "Data Structures",
            semester = "Semester 3",
            status = "REGISTERED",
            extra = listOf(
                ExamRegistrationExtraField("Registration Type", "Regular"),
            ),
        ),
        ExamRegistrationRowRecord(
            courseCode = "23CS302",
            courseName = "Database Management Systems",
            semester = "Semester 3",
            status = "REGISTERED",
            extra = listOf(
                ExamRegistrationExtraField("Registration Type", "Regular"),
            ),
        ),
        ExamRegistrationRowRecord(
            courseCode = "23CS303",
            courseName = "Operating Systems",
            semester = "Semester 3",
            status = "NOT REGISTERED",
            extra = listOf(
                ExamRegistrationExtraField("Registration Type", "Regular"),
            ),
        ),
    ),
    registeredCount = 2u,
    fetchedAtUnix = 0uL,
)
