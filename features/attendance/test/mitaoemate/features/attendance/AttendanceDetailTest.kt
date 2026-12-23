package mitaoemate.features.attendance

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertIs
import kotlin.test.assertNull
import kotlin.test.assertSame
import kotlin.test.assertTrue
import mitaoemate.core.ErpAttendanceDetail
import mitaoemate.core.ErpAttendanceDetailEntry
import mitaoemate.core.ErpAttendanceStatus
import mitaoemate.core.PageActivity
import mitaoemate.data.PageState
import mitaoemate.data.Problem
import mitaoemate.data.ProblemKind

/**
 * Class-history detail seam (AttendancePage.kt /
 * AttendanceDetailScreen.kt): the bridge record adapts 1:1 with
 * absent optionals staying null, the header counts are the
 * bridge figures (Other only when there is one), the chip word
 * is ERP's label verbatim with a canonical fallback, and a
 * watch problem remaps honestly wherever it surfaces — failed
 * with nothing cached, or stale over a cached history after a
 * pull: UNEXPECTED becomes the plain not-available state, every
 * other kind (sign-in above all) passes through unmasked.
 */
class AttendanceDetailTest {
    private fun bridgeDetail() = ErpAttendanceDetail(
        courseCode = "2301286T",
        courseName = null,
        entries = listOf(
            ErpAttendanceDetailEntry(
                date = "2026-12-01",
                slot = "A1",
                sessionType = "Theory",
                status = ErpAttendanceStatus.PRESENT,
                label = "PRESENT",
            ),
            ErpAttendanceDetailEntry(
                date = "2026-12-02",
                slot = null,
                sessionType = null,
                status = ErpAttendanceStatus.ABSENT,
                label = null,
            ),
            ErpAttendanceDetailEntry(
                date = "2026-12-03",
                slot = "B2",
                sessionType = null,
                status = ErpAttendanceStatus.OD,
                label = "OD",
            ),
            ErpAttendanceDetailEntry(
                date = "03/12/2026",
                slot = null,
                sessionType = "Lab",
                status = ErpAttendanceStatus.OTHER,
                label = "LEAVE",
            ),
        ),
        presentCount = 1u,
        absentCount = 1u,
        odCount = 1u,
        otherCount = 1u,
        fetchedAtUnix = 42uL,
    )

    private fun record(otherCount: UInt = 0u) = AttendanceDetailRecord(
        courseCode = "2301286T",
        courseName = "Computing",
        entries = emptyList(),
        presentCount = 17u,
        absentCount = 2u,
        odCount = 1u,
        otherCount = otherCount,
        fetchedAtUnix = 0uL,
    )

    @Test
    fun adapterCopiesOneToOneWithNullsStayingNull() {
        val detail = bridgeDetail().toAttendanceDetailRecord()
        assertEquals("2301286T", detail.courseCode)
        // The popup printed no course name: unknown, never invented.
        assertNull(detail.courseName)
        assertEquals(1u, detail.presentCount)
        assertEquals(1u, detail.absentCount)
        assertEquals(1u, detail.odCount)
        assertEquals(1u, detail.otherCount)
        assertEquals(42uL, detail.fetchedAtUnix)
        // ERP's printed order, duplicate rows and raw dates included.
        assertEquals(
            listOf("2026-12-01", "2026-12-02", "2026-12-03", "03/12/2026"),
            detail.entries.map { it.date },
        )
        assertEquals(
            listOf(
                AttendanceDetailStatus.Present,
                AttendanceDetailStatus.Absent,
                AttendanceDetailStatus.Od,
                AttendanceDetailStatus.Other,
            ),
            detail.entries.map { it.status },
        )
        assertEquals("A1", detail.entries[0].slot)
        assertEquals("Theory", detail.entries[0].sessionType)
        assertEquals("PRESENT", detail.entries[0].label)
        // Unprinted slot / session type / label stay absent.
        assertNull(detail.entries[1].slot)
        assertNull(detail.entries[1].sessionType)
        assertNull(detail.entries[1].label)
        assertNull(detail.entries[2].sessionType)
        assertNull(detail.entries[3].slot)
        // An Other row's printed label rides verbatim, never
        // guessed into a known status.
        assertEquals("LEAVE", detail.entries[3].label)
    }

    @Test
    fun countCellsAreBridgeFiguresWithOtherOnlyWhenPresent() {
        assertEquals(
            listOf(
                SummaryCell("Present", "17"),
                SummaryCell("Absent", "2"),
                SummaryCell("OD", "1"),
            ),
            detailCountCells(record(otherCount = 0u)),
        )
        assertEquals(
            listOf(
                SummaryCell("Present", "17"),
                SummaryCell("Absent", "2"),
                SummaryCell("OD", "1"),
                SummaryCell("Other", "3"),
            ),
            detailCountCells(record(otherCount = 3u)),
        )
    }

    @Test
    fun statusLabelIsVerbatimWithCanonicalFallback() {
        fun entry(status: AttendanceDetailStatus, label: String?) =
            AttendanceDetailEntryRecord("2026-12-01", null, null, status, label)
        // ERP's own word wins, exactly as printed.
        assertEquals("PRESENT", detailStatusLabel(entry(AttendanceDetailStatus.Present, "PRESENT")))
        assertEquals("LEAVE", detailStatusLabel(entry(AttendanceDetailStatus.Other, "LEAVE")))
        // Unprinted (or blank) label: the canonical word.
        assertEquals("Present", detailStatusLabel(entry(AttendanceDetailStatus.Present, null)))
        assertEquals("Absent", detailStatusLabel(entry(AttendanceDetailStatus.Absent, null)))
        assertEquals("OD", detailStatusLabel(entry(AttendanceDetailStatus.Od, "  ")))
        assertEquals("Other", detailStatusLabel(entry(AttendanceDetailStatus.Other, null)))
    }

    @Test
    fun entryMetaJoinsPrintedSlotAndSessionTypeOnly() {
        fun entry(slot: String?, sessionType: String?) = AttendanceDetailEntryRecord(
            "2026-12-01",
            slot,
            sessionType,
            AttendanceDetailStatus.Present,
            null,
        )
        assertEquals("A1 · Theory", detailEntryMeta(entry("A1", "Theory")))
        assertEquals("A1", detailEntryMeta(entry("A1", null)))
        assertEquals("Lab", detailEntryMeta(entry(null, "Lab")))
        assertNull(detailEntryMeta(entry(null, null)))
        assertNull(detailEntryMeta(entry(" ", "")))
    }

    private fun problem(kind: ProblemKind, retryable: Boolean = true) = Problem(
        kind,
        "Something went wrong",
        "Please try again.",
        "attendance_detail.open",
        retryable = retryable,
        userInitiated = true,
        scope = null,
    )

    @Test
    fun unexpectedFailureRemapsToHonestNotAvailable() {
        val real = attendanceDetailProblem(problem(ProblemKind.UNEXPECTED), demo = false)
        assertEquals("Class history isn't available yet", real.title)
        assertFalse(real.retryable)
        assertTrue("Nothing here is demo data" in real.message)
        assertTrue("check the ERP" in real.message)
        // The flow it happened in survives the remap.
        assertEquals("attendance_detail.open", real.flow)

        val demo = attendanceDetailProblem(problem(ProblemKind.UNEXPECTED), demo = true)
        assertEquals("Class history isn't available yet", demo.title)
        assertFalse(demo.retryable)
        // Demo copy is its own story, never the real account's.
        assertTrue("demo data" in demo.message)
        assertTrue("Nothing here is your ERP data" in demo.message)
        assertFalse("check the ERP" in demo.message)
    }

    @Test
    fun signInAndOtherFailuresAreNeverMasked() {
        // Signing in is exactly what would fix these: the original
        // problem, retryable flag included, passes through whole.
        for (kind in listOf(
            ProblemKind.SIGN_IN_NEEDED,
            ProblemKind.OFFLINE,
            ProblemKind.ERP_DOWN,
            ProblemKind.OTP_NEEDED,
        )) {
            val original = problem(kind)
            assertEquals(original, attendanceDetailProblem(original, demo = false))
            assertEquals(original, attendanceDetailProblem(original, demo = true))
        }
    }

    @Test
    fun staleUnexpectedRemapsOverTheCachedHistory() {
        // Cached envelope + a pull the transport still refuses:
        // Ready+Stale, so PageScaffold toasts the stale problem
        // over the rendered history. It gets the same honest
        // not-available remap as a bare failure — no generic copy,
        // no retry a pull cannot satisfy — while the history,
        // counts included, and its age ride through verbatim.
        val cached = bridgeDetail()
        for (demo in listOf(false, true)) {
            val state = PageState.Ready(
                cached,
                updatedAt = 123L,
                activity = PageActivity.Stale(problem(ProblemKind.UNEXPECTED)),
            )
            val remapped = assertIs<PageState.Ready<ErpAttendanceDetail>>(
                attendanceDetailState(state, demo),
            )
            assertSame(cached, remapped.data)
            assertEquals(123L, remapped.updatedAt)
            val stale = assertIs<PageActivity.Stale>(remapped.activity)
            assertEquals("Class history isn't available yet", stale.problem.title)
            assertFalse(stale.problem.retryable)
            assertEquals("attendance_detail.open", stale.problem.flow)
            if (demo) {
                assertTrue("Nothing here is your ERP data" in stale.problem.message)
            } else {
                assertTrue("Nothing here is demo data" in stale.problem.message)
            }
        }
    }

    @Test
    fun staleSignInAndOtherKindsPassThroughUntouched() {
        // The stale arm must not mask a fixable failure either:
        // sign-in (or waiting) is what fixes these, so the state —
        // problem, retryable flag and cached history — is the very
        // one the watch handed over, for either account.
        for (kind in listOf(
            ProblemKind.SIGN_IN_NEEDED,
            ProblemKind.OFFLINE,
            ProblemKind.ERP_DOWN,
            ProblemKind.OTP_NEEDED,
        )) {
            val state = PageState.Ready(
                bridgeDetail(),
                updatedAt = 123L,
                activity = PageActivity.Stale(problem(kind)),
            )
            assertSame(state, attendanceDetailState(state, demo = false))
            assertSame(state, attendanceDetailState(state, demo = true))
        }
        // No stale problem, nothing to remap.
        val idle = PageState.Ready(bridgeDetail(), updatedAt = 123L)
        assertSame(idle, attendanceDetailState(idle, demo = false))
        val loading = PageState.Loading()
        assertSame(loading, attendanceDetailState(loading, demo = false))
    }
}
