package mitaoemate.features.assignments

/**
 * Obviously fictional demo assignments count, in the exact
 * bridge-record shape ([AssignmentsRecord]) so the screen renders
 * demo and ERP data through the same path: a count and nothing
 * else — the real dashboard widget prints no subjects, due dates
 * or submission state, so the demo invents none either. Never
 * presented as a real account's count; the screen labels itself
 * demo data whenever it renders this bundle.
 * [AssignmentsRecord.fetchedAtUnix] is 0: demo data was never
 * fetched.
 */
internal val demoAssignments = AssignmentsRecord(
    count = 3u,
    fetchedAtUnix = 0uL,
)
