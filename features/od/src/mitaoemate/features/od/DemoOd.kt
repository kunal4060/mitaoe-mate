package mitaoemate.features.od

/**
 * Obviously fictional demo OD records, in the exact bridge-record
 * shape ([OdRecordsRecord]) so the screens render demo and ERP data
 * through the same path: ISO dates (the parser's normalised form),
 * status verbatim, and the columns the record has no typed field
 * for (Type, Semester) riding in `extra` under their printed
 * headers. Never presented as a real account's records; the screens
 * label themselves demo data whenever they render this bundle.
 * [OdRecordsRecord.fetchedAtUnix] is 0: demo data was never fetched.
 */
internal val demoOdRecords = OdRecordsRecord(
    records = listOf(
        OdRecord(
            id = "od1",
            fromDate = "2026-12-12",
            toDate = "2026-12-13",
            reason = "Smart India Hackathon finals",
            status = "Approved",
            extra = listOf(
                OdExtraField("Type", "Competition"),
                OdExtraField("Semester", "Semester 3"),
            ),
        ),
        OdRecord(
            id = "od2",
            fromDate = "2026-11-28",
            toDate = "2026-11-28",
            reason = "Inter-college cricket tournament",
            status = "Approved",
            extra = listOf(
                OdExtraField("Type", "Sports"),
                OdExtraField("Semester", "Semester 3"),
            ),
        ),
        OdRecord(
            id = "od3",
            fromDate = "2027-01-09",
            toDate = "2027-01-09",
            reason = "Android development workshop",
            status = "Pending",
            extra = listOf(
                OdExtraField("Type", "Workshop"),
                OdExtraField("Semester", "Semester 3"),
            ),
        ),
        OdRecord(
            id = "od4",
            fromDate = "2026-10-17",
            toDate = "2026-10-17",
            reason = "Cultural fest volunteering",
            status = "Rejected",
            extra = listOf(
                OdExtraField("Type", "Cultural"),
                OdExtraField("Semester", "Semester 3"),
            ),
        ),
    ),
    fetchedAtUnix = 0uL,
)
