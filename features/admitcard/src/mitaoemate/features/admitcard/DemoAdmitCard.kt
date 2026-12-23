package mitaoemate.features.admitcard

/**
 * Obviously fictional demo admit card, in the exact bridge-record
 * shape ([AdmitCardRecord]) so the screen renders demo and ERP data
 * through the same path: rows as the real ADMIT CARD table prints
 * them (Course / Exam Type typed; Session, Registration Type and
 * Semester verbatim in `extra`), no seat number — the real page
 * prints none, so the demo invents none either — and a download on
 * offer. Never presented as a real account's card; the screen labels
 * itself demo data whenever it renders this bundle.
 * [AdmitCardRecord.fetchedAtUnix] is 0: demo data was never fetched.
 */
internal val demoAdmitCard = AdmitCardRecord(
    rows = listOf(
        AdmitCardRowRecord(
            courseCode = null,
            courseName = "B.Tech Computer Engineering",
            examName = "End Semester Examination",
            seatNo = null,
            extra = listOf(
                AdmitExtraField("Session", "2026–27"),
                AdmitExtraField("Registration Type", "Regular"),
                AdmitExtraField("Semester", "Semester 3"),
            ),
        ),
        AdmitCardRowRecord(
            courseCode = null,
            courseName = "B.Tech Computer Engineering",
            examName = "Mid Semester Examination",
            seatNo = null,
            extra = listOf(
                AdmitExtraField("Session", "2026–27"),
                AdmitExtraField("Registration Type", "Regular"),
                AdmitExtraField("Semester", "Semester 3"),
            ),
        ),
    ),
    downloadAvailable = true,
    fetchedAtUnix = 0uL,
)
