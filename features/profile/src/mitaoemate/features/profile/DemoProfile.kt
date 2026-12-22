package mitaoemate.features.profile

/**
 * Obviously fictional demo identity, in the exact bridge-record
 * shape ([ProfileRecord]) so the screen renders demo and ERP data
 * through the same path: identity and enrolment only, no contact
 * field exists to fill. Never presented as a real account's
 * profile; the screen labels itself demo data whenever it renders
 * this bundle. [ProfileRecord.fetchedAtUnix] is 0: demo data was
 * never fetched. Mirrors the Rust demo bundle's `profile` payload
 * (rust/mmate-core/assets/demo.json).
 */
internal val demoProfile = ProfileRecord(
    name = "Demo Student",
    prn = "DEMO2026",
    programme = "B.Tech",
    branch = "Computer Engineering",
    semester = "Semester 3",
    division = null,
    batch = null,
    displaySubtitle = "B.Tech · Computer Engineering",
    photoPattern = null,
    fetchedAtUnix = 0uL,
)
