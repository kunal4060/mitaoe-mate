package mitaoemate.features.studentdetail

/**
 * Obviously fictional demo student detail, in the exact
 * bridge-record shape ([StudentDetailRecord]) so the screen renders
 * demo and ERP data through the same path: the identity tabs as
 * generic titled sections, every identity value stated fictional
 * in the value itself — no plausible name, date of birth, address
 * or contact detail is invented for the demo account to be
 * mistaken for a real student's record. Never presented as a real
 * account's detail; the screen labels itself demo data whenever it
 * renders this bundle. [StudentDetailRecord.fetchedAtUnix] is 0:
 * demo data was never fetched.
 */
internal val demoStudentDetail = StudentDetailRecord(
    sections = listOf(
        StudentDetailSectionRecord(
            title = "Student Info",
            fields = listOf(
                StudentDetailFieldRecord("Name", "Demo Student (fictional)"),
                StudentDetailFieldRecord("PRN", "DEMO2026"),
                StudentDetailFieldRecord("Programme", "B.Tech"),
                StudentDetailFieldRecord("Branch", "Computer Engineering"),
                StudentDetailFieldRecord("Semester", "Semester 3"),
            ),
        ),
        StudentDetailSectionRecord(
            title = "Personal",
            fields = listOf(
                StudentDetailFieldRecord("Full name", "Demo Student (fictional)"),
                StudentDetailFieldRecord("Date of birth", "Not shown in demo"),
            ),
        ),
        StudentDetailSectionRecord(
            title = "Address",
            fields = listOf(
                StudentDetailFieldRecord("Address", "Fictional demo address — not a real address"),
            ),
        ),
        StudentDetailSectionRecord(
            title = "Qualification",
            fields = listOf(
                StudentDetailFieldRecord("Previous qualification", "Demo qualification (fictional)"),
            ),
        ),
    ),
    fetchedAtUnix = 0uL,
)
