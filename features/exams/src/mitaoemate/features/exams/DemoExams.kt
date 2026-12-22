package mitaoemate.features.exams

/**
 * Obviously fictional demo sittings, in the exact bridge-record
 * shape ([ExamsRecord]) so the screen renders demo and ERP data
 * through the same path: ISO dates, printed slot labels, regular
 * registration, and the counts the bridge would resolve. No venue
 * or seat exists to show. Never presented as a real account's
 * schedule; the screen labels itself demo data whenever it renders
 * this bundle. [ExamsRecord.fetchedAtUnix] is 0: demo data was
 * never fetched. Mirrors the Rust demo bundle's `exam_schedule`
 * payload (rust/mmate-core/assets/demo.json).
 */
internal val demoExams = ExamsRecord(
    semester = "Semester 3",
    exams = listOf(
        ExamRecord(
            date = "2027-01-05",
            slotLabel = "10:00 AM - 01:00 PM",
            startMin = 600u,
            endMin = 780u,
            courseCode = "23CS301",
            courseName = "Data Structures",
            semester = "Semester 3",
            registrationKind = "Regular",
            isBacklog = false,
        ),
        ExamRecord(
            date = "2027-01-06",
            slotLabel = "10:00 AM - 01:00 PM",
            startMin = 600u,
            endMin = 780u,
            courseCode = "23CS302",
            courseName = "Database Management Systems",
            semester = "Semester 3",
            registrationKind = "Regular",
            isBacklog = false,
        ),
        ExamRecord(
            date = "2027-01-07",
            slotLabel = "10:00 AM - 01:00 PM",
            startMin = 600u,
            endMin = 780u,
            courseCode = "23CS303",
            courseName = "Operating Systems",
            semester = "Semester 3",
            registrationKind = "Regular",
            isBacklog = false,
        ),
        ExamRecord(
            date = "2027-01-08",
            slotLabel = "10:00 AM - 01:00 PM",
            startMin = 600u,
            endMin = 780u,
            courseCode = "23MA301",
            courseName = "Discrete Mathematics",
            semester = "Semester 3",
            registrationKind = "Regular",
            isBacklog = false,
        ),
    ),
    regularCount = 4u,
    backlogCount = 0u,
    fetchedAtUnix = 0uL,
)
