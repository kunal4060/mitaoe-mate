package mitaoemate.features.od

/** OD status exactly as ERP prints it; the app never renames or judges it. */
enum class OdStatus(val label: String) {
    Approved("Approved"),
    Pending("Pending"),
    Rejected("Rejected"),
}

/**
 * One on-duty record (docs/SCREENS.md #20). OD also appears in the attendance date popup;
 * this screen is the records list. Applying is write-later — v1 is records only.
 */
data class OdRecord(
    val id: String,
    val reason: String,
    val type: String,
    val from: String,
    val to: String,
    val days: Int,
    val status: OdStatus,
    val appliedOn: String,
) {
    val period: String get() = if (from == to) from else "$from – $to"
}

/** Obviously fictional demo records until the ERP parser lands: approved, pending, rejected. */
val mockOdRecords: List<OdRecord> = listOf(
    OdRecord(
        id = "od1",
        reason = "Smart India Hackathon finals",
        type = "Competition",
        from = "12 Dec 2026",
        to = "13 Dec 2026",
        days = 2,
        status = OdStatus.Approved,
        appliedOn = "5 Dec 2026",
    ),
    OdRecord(
        id = "od2",
        reason = "Inter-college cricket tournament",
        type = "Sports",
        from = "28 Nov 2026",
        to = "28 Nov 2026",
        days = 1,
        status = OdStatus.Approved,
        appliedOn = "24 Nov 2026",
    ),
    OdRecord(
        id = "od3",
        reason = "Android development workshop",
        type = "Workshop",
        from = "9 Jan 2027",
        to = "9 Jan 2027",
        days = 1,
        status = OdStatus.Pending,
        appliedOn = "19 Dec 2026",
    ),
    OdRecord(
        id = "od4",
        reason = "Cultural fest volunteering",
        type = "Cultural",
        from = "17 Oct 2026",
        to = "17 Oct 2026",
        days = 1,
        status = OdStatus.Rejected,
        appliedOn = "14 Oct 2026",
    ),
)
