package mitaoemate.features.courseregistered

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import com.composables.icons.lucide.BookOpen
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.AppTheme
import mitaoemate.ui.EmptyView
import mitaoemate.ui.GroupItem
import mitaoemate.ui.ListGroup
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.Space
import mitaoemate.ui.StatusChip

/**
 * Registered courses, the bridge record rendered as printed
 * ([CourseRegisteredRecord]): the Course Registered rows in ERP
 * order, session/semester and the bridge's derived total credits
 * from the record, each course's printed fields verbatim. The
 * Registration Slip is a flag only: when the ERP offers it, the
 * summary says so in words — there is no URL or button, because no
 * slip target exists on the record to open. Audit/honor/backlog
 * chips and counts appear only when true/non-zero: their absence
 * here is never presented as a verified "none". Absent fields stay
 * absent: nothing is invented here. [data] comes from
 * CourseRegisteredPage: the bridge record over the page watch for a
 * real account, the labelled demo bundle only on the explicit demo
 * account. Read-only: no button registers, submits, pays or opens
 * a form — that stays on the ERP itself.
 */
@Composable
internal fun CourseRegisteredScreen(data: CourseRegisteredRecord, isDemo: Boolean) {
    Column(Modifier.fillMaxSize()) {
        if (isDemo) {
            DemoDataLabel(
                Modifier.padding(
                    start = Space.lg,
                    end = Space.lg,
                    top = Space.xs,
                    bottom = Space.xs,
                ),
            )
        }
        if (data.courses.isEmpty() && !data.registrationSlipAvailable) {
            EmptyView(
                Lucide.BookOpen,
                "No registered courses yet",
                Modifier.testTag("course-registered.empty"),
                message = if (isDemo) {
                    "This is the demo account — fictional registered courses would appear here."
                } else {
                    "Your registered courses from ERP will appear here once they are printed."
                },
            )
            return@Column
        }
        LazyColumn(
            Modifier.fillMaxSize().testTag("course-registered.list"),
            contentPadding = PaddingValues(
                bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg,
            ),
        ) {
            item("course-registered.summary") {
                ListGroup(title = null) {
                    GroupItem(
                        title = "Registered courses",
                        tag = "course-registered.summary",
                        icon = Lucide.BookOpen,
                        supporting = courseRegisteredSummary(data),
                    )
                }
            }
            item("course-registered.courses") {
                ListGroup(
                    title = "Courses",
                    footer = if (isDemo) {
                        "Fictional demo courses — not printed in ERP."
                    } else {
                        "Course, credits, type and status as printed in ERP."
                    },
                ) {
                    if (data.courses.isEmpty()) {
                        GroupItem(
                            title = "No courses printed yet",
                            tag = "course-registered.courses.empty",
                            icon = Lucide.BookOpen,
                            supporting =
                                "ERP offers a registration slip, but printed no courses",
                        )
                    }
                    data.courses.forEachIndexed { index, course ->
                        GroupItem(
                            title = courseRegisteredTitle(course),
                            // Index included: two rows can share a
                            // course (regular + backlog semesters), and
                            // duplicate test tags make the rows
                            // indistinguishable.
                            tag = "course-registered.course.$index",
                            icon = Lucide.BookOpen,
                            supporting = courseRegisteredSupporting(course, data),
                            trailing = {
                                val flags = courseRegisteredFlags(course)
                                if (flags.isNotEmpty()) {
                                    Column(
                                        modifier = Modifier.padding(start = Space.sm),
                                        verticalArrangement = Arrangement.spacedBy(Space.xs),
                                    ) {
                                        flags.forEach { flag ->
                                            StatusChip(
                                                label = flag,
                                                tone = AppTheme.tones.accentTone,
                                            )
                                        }
                                    }
                                }
                            },
                        )
                    }
                }
            }
        }
    }
}

/**
 * Summary line: semester/session as printed, course count, the
 * bridge's total credits when it derived one, and the slip flag in
 * words when the ERP offers it. Audit/honor/backlog counts appear
 * only when non-zero — a zero count is not presented as a verified
 * absence, and neither is a withheld slip.
 */
internal fun courseRegisteredSummary(data: CourseRegisteredRecord): String {
    val parts = buildList {
        data.semester?.let { cleanCourseField(it) }?.takeIf { it.isNotEmpty() }?.let(::add)
        data.session?.let { cleanCourseField(it) }?.takeIf { it.isNotEmpty() }?.let(::add)
        add(
            when (data.courses.size) {
                1 -> "1 course"
                else -> "${data.courses.size} courses"
            },
        )
        data.totalCredits?.takeIf { it.isFinite() }?.let {
            add("${formatCredits(it)} total credits")
        }
        if (data.auditCount > 0u) add("${data.auditCount} audit")
        if (data.honorCount > 0u) add("${data.honorCount} honor")
        if (data.backlogCount > 0u) add("${data.backlogCount} backlog")
        if (data.registrationSlipAvailable) add("Registration slip offered by ERP")
    }
    return parts.joinToString(" · ")
}

/** Course name as printed, else its code, else a plain label — never blank. */
internal fun courseRegisteredTitle(course: RegisteredCourseRecord): String =
    cleanCourseField(course.courseName).takeIf { it.isNotEmpty() }
        ?: cleanCourseField(course.courseCode).takeIf { it.isNotEmpty() }
        ?: "Registered course"

/**
 * The line under a course: code (unless it already is the title),
 * printed credits, then the verbatim printed fields under their
 * labels. The course's own session/semester ride only when they
 * differ from the record's, so the common case is not repeated on
 * every row. Flags are not repeated here — they are the trailing
 * chips, shown only when true.
 */
internal fun courseRegisteredSupporting(
    course: RegisteredCourseRecord,
    data: CourseRegisteredRecord,
): String? {
    val title = courseRegisteredTitle(course)
    val parts = buildList {
        cleanCourseField(course.courseCode).takeIf { it.isNotEmpty() && it != title }
            ?.let(::add)
        course.credits?.takeIf { it.isFinite() }?.let { add("${formatCredits(it)} credits") }
        fun labelled(label: String, value: String?) {
            val cleaned = value?.let { cleanCourseField(it) }
            if (!cleaned.isNullOrEmpty()) add("$label: $cleaned")
        }
        labelled("Type", course.courseType)
        labelled("Section", course.section)
        labelled("Status", course.courseStatus)
        labelled("Exam type", course.examType)
        labelled("Registration type", course.registrationType)
        val semester = course.semester?.let { cleanCourseField(it) }
            ?.takeIf { it.isNotEmpty() }
        if (semester != null &&
            !semester.equals(data.semester?.let { cleanCourseField(it) }, ignoreCase = true)
        ) {
            add(semester)
        }
        val session = course.session?.let { cleanCourseField(it) }
            ?.takeIf { it.isNotEmpty() }
        if (session != null &&
            !session.equals(data.session?.let { cleanCourseField(it) }, ignoreCase = true)
        ) {
            add(session)
        }
    }
    return parts.joinToString(" · ").takeIf { it.isNotEmpty() }
}

/** Audit/honor/backlog chips, only for flags the record sets. */
internal fun courseRegisteredFlags(course: RegisteredCourseRecord): List<String> = buildList {
    if (course.isAudit) add("Audit")
    if (course.isHonor) add("Honor")
    if (course.isBacklog) add("Backlog")
}

/** Credits as printed: a whole number without a trailing `.0`. */
internal fun formatCredits(credits: Float): String =
    if (credits % 1f == 0f) credits.toInt().toString() else credits.toString()

/**
 * One printed field on one line: whitespace collapsed, and
 * control/format characters neutralised as AdmitCardScreen does. An
 * ERP value carrying a newline, a U+2028 line separator or a bidi
 * format control could otherwise fake a second line of UI copy or
 * reorder the line into saying something else.
 */
internal fun cleanCourseField(value: String): String {
    val out = StringBuilder(value.length)
    var i = 0
    while (i < value.length) {
        val ch = value[i]
        if (ch.isHighSurrogate() && i + 1 < value.length && value[i + 1].isLowSurrogate()) {
            // Supplementary-plane format characters (tag characters
            // U+E0001/U+E0020–U+E007F, shorthand/musical format controls,
            // variation selectors U+E0100–U+E01EF) are invisible and pass a
            // per-Char category check as two surrogates; drop the pair.
            val codePoint = 0x10000 + ((ch.code - 0xD800) shl 10) + (value[i + 1].code - 0xDC00)
            if (codePoint !in 0xE0001..0xE007F && codePoint !in 0x1BCA0..0x1BCA3 &&
                codePoint !in 0x1D173..0x1D17A && codePoint !in 0xE0100..0xE01EF
            ) {
                out.append(ch).append(value[i + 1])
            }
            i += 2
            continue
        }
        when {
            // An unpaired surrogate renders as a replacement glyph; drop it.
            ch.isHighSurrogate() || ch.isLowSurrogate() -> Unit
            ch.isISOControl() || ch.category in setOf(
                CharCategory.LINE_SEPARATOR,
                CharCategory.PARAGRAPH_SEPARATOR,
                CharCategory.SPACE_SEPARATOR,
            ) -> out.append(' ')
            ch.category == CharCategory.FORMAT -> Unit
            else -> out.append(ch)
        }
        i++
    }
    return out.toString().trim().replace(Regex("\\s+"), " ")
}
