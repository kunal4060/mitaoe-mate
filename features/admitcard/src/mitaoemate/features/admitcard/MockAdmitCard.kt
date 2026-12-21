package mitaoemate.features.admitcard

/** One Exam TT row as ERP prints it: Date, Slot, CCode, Course, Sem, Reg/Backlog. */
data class AdmitPaper(
    val date: String,
    val slot: String,
    val code: String,
    val course: String,
    val backlog: Boolean = false,
)

/**
 * Admit card summary mirroring printed fields only (docs/SCREENS.md, "Admit card") — never a
 * fabricated hall ticket. [identifier] carries ERP's own label once synced; the label is
 * unverified (PRN vs roll number), so the mock says "Student ID".
 */
data class AdmitCardData(
    val studentName: String,
    val identifier: String,
    val programme: String,
    val semester: String,
    val academicYear: String,
    val seatNumber: String,
    val registrationStatus: String,
    val papers: List<AdmitPaper>,
)

/** Obviously fictional demo admit card until the ERP parser lands. */
val mockAdmitCard = AdmitCardData(
    studentName = "Aarav Deshmukh",
    identifier = "2026DEMO001",
    programme = "B.Tech Computer Engineering",
    semester = "Semester 3",
    academicYear = "2026–27",
    seatNumber = "A-214",
    registrationStatus = "REGISTERED",
    papers = listOf(
        AdmitPaper("5 Jan 2027", "Morning", "CS301", "Data Structures"),
        AdmitPaper("7 Jan 2027", "Morning", "CS302", "Database Management Systems"),
        AdmitPaper("9 Jan 2027", "Morning", "CS303", "Operating Systems"),
        AdmitPaper("12 Jan 2027", "Morning", "MA301", "Probability and Statistics"),
        AdmitPaper("14 Jan 2027", "Afternoon", "CS201", "Discrete Mathematics", backlog = true),
    ),
)
