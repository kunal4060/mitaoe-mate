package mitaoemate.features.calendar

/**
 * Obviously fictional demo events, in the exact bridge-record shape
 * ([CalendarRecord]) so the screen renders demo and ERP data
 * through the same path: the demo holidays and exam sittings merged
 * in date order, subtitles resolved as the Rust builder resolves
 * them, and the counts it would report. No instructional days, no
 * semester start/end — the clean model carries none, demo included.
 * Never presented as a real account's calendar; the screen labels
 * itself demo data whenever it renders this bundle.
 * [CalendarRecord.fetchedAtUnix] is 0: demo data was never fetched.
 * Mirrors the Rust demo bundle's `holidays` + `exam_schedule`
 * payloads (rust/mmate-core/assets/demo.json).
 */
internal val demoCalendar = CalendarRecord(
    events = listOf(
        CalendarEventRecord(
            date = "2026-12-25",
            kind = CalendarEventKindRecord.Holiday,
            title = "Christmas",
            subtitle = "Friday",
            startMin = null,
            endMin = null,
        ),
        CalendarEventRecord(
            date = "2027-01-01",
            kind = CalendarEventKindRecord.Holiday,
            title = "New Year",
            subtitle = "Friday",
            startMin = null,
            endMin = null,
        ),
        CalendarEventRecord(
            date = "2027-01-05",
            kind = CalendarEventKindRecord.Exam,
            title = "Data Structures",
            subtitle = "23CS301 · 10:00 AM - 01:00 PM",
            startMin = 600u,
            endMin = 780u,
        ),
        CalendarEventRecord(
            date = "2027-01-06",
            kind = CalendarEventKindRecord.Exam,
            title = "Database Management Systems",
            subtitle = "23CS302 · 10:00 AM - 01:00 PM",
            startMin = 600u,
            endMin = 780u,
        ),
        CalendarEventRecord(
            date = "2027-01-07",
            kind = CalendarEventKindRecord.Exam,
            title = "Operating Systems",
            subtitle = "23CS303 · 10:00 AM - 01:00 PM",
            startMin = 600u,
            endMin = 780u,
        ),
        CalendarEventRecord(
            date = "2027-01-08",
            kind = CalendarEventKindRecord.Exam,
            title = "Discrete Mathematics",
            subtitle = "23MA301 · 10:00 AM - 01:00 PM",
            startMin = 600u,
            endMin = 780u,
        ),
    ),
    holidayCount = 2u,
    examCount = 4u,
    fetchedAtUnix = 0uL,
)
