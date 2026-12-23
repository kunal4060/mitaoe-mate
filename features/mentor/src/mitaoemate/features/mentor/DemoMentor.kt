package mitaoemate.features.mentor

/**
 * Obviously fictional demo mentor, in the exact bridge-record shape
 * ([MentorRecord]) so the screen renders demo and ERP data through
 * the same path: a mentor name stated fictional in the value
 * itself, and one generic section of label/value fields — no
 * plausible person's name, contact detail or cabin is invented for
 * the demo account to be mistaken for a real mentor. Never
 * presented as a real account's mentor; the screen labels itself
 * demo data whenever it renders this bundle.
 * [MentorRecord.fetchedAtUnix] is 0: demo data was never fetched.
 */
internal val demoMentor = MentorRecord(
    mentorName = "Demo Mentor (fictional)",
    sections = listOf(
        MentorSectionRecord(
            title = "Mentor-Mentee",
            fields = listOf(
                MentorFieldRecord("Mentor Name", "Demo Mentor (fictional)"),
                MentorFieldRecord("Mentee", "Demo Student (fictional)"),
                MentorFieldRecord("Semester", "Semester 3"),
            ),
        ),
    ),
    fetchedAtUnix = 0uL,
)
