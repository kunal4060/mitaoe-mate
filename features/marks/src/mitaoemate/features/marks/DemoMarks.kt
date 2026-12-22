package mitaoemate.features.marks

/**
 * Obviously fictional demo marks, in the exact bridge-record shape
 * ([MarksRecord]) so the screen renders demo and ERP data through
 * the same path: obtained totals and percents as the bridge would
 * resolve them from the declared components. Never presented as a
 * real account's marks; the screen labels itself demo data
 * whenever it renders this bundle. [MarksRecord.fetchedAtUnix] is
 * 0: demo data was never fetched. Mirrors the Rust demo bundle's
 * `internal_marks` payload (rust/mmate-core/assets/demo.json).
 */
internal val demoMarks = MarksRecord(
    semester = "Semester 3",
    session = "2026-27",
    courses = listOf(
        demoCourse("23CS301", "Data Structures", ia = 24f),
        demoCourse("23CS302", "Database Management Systems", ia = 25f),
        demoCourse("23CS303", "Operating Systems", ia = 26f),
        demoCourse("23MA301", "Discrete Mathematics", ia = 27f),
    ),
    fetchedAtUnix = 0uL,
)

private fun demoCourse(code: String, name: String, ia: Float): MarksCourseRecord {
    val total = ia + 8f
    return MarksCourseRecord(
        courseCode = code,
        courseName = name,
        obtained = total,
        components = listOf(
            MarksComponentRecord("Internal Assessment 1", obtained = ia, max = 30f, isDeclared = true),
            MarksComponentRecord("Assignment 1", obtained = 8f, max = 10f, isDeclared = true),
        ),
        obtainedTotal = total,
        declaredCount = 2u,
        componentCount = 2u,
        percentOfDeclaredMax = total / 40f * 100f,
    )
}
