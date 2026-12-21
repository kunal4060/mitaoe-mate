package mitaoemate.features.attendance

import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import kotlin.math.roundToInt
import mitaoemate.core.AttendanceCourse
import mitaoemate.core.ClassKind
import mitaoemate.core.attendanceThreshold
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Tone

internal enum class Standing {
    NoClasses,
    Debarred,
    Below,
    Edge,
    Safe;

    val label: String
        get() = when (this) {
            NoClasses -> "No classes yet"
            Debarred -> "Debarred"
            Below -> "Below ${attendanceThreshold()}%"
            Edge -> "On the line"
            Safe -> "Safe"
        }
}

/**
 * No counted class yet, the one reading every calculated surface shares
 * (the timetable feature carries its own copy; features cannot depend on
 * each other). [AttendanceCourse.sessionsHeld] is checked too, so a corrupt
 * cache with a positive total but no counted session gets the same honest
 * "no classes yet" as an early-semester course — never Below/Edge/Safe, a
 * percent figure, or skip advice computed from nothing counted. Debarred
 * still outranks it, as everywhere else. ERP-verbatim surfaces (insights
 * off: reported percent, attended/total) do not use this.
 */
internal val AttendanceCourse.noClassesYet: Boolean get() = total <= 0 || sessionsHeld <= 0

internal val AttendanceCourse.standing: Standing
    get() = when {
        debarred -> Standing.Debarred
        noClassesYet -> Standing.NoClasses
        !safe -> Standing.Below
        // A drifted negative canSkip is no margin, not Safe.
        canSkip <= 0 -> Standing.Edge
        else -> Standing.Safe
    }

// Counted sessions as shown: a drifted cache must not print "-5 of 10"
// or "50 of 40" beside the clamped percent/bar. The core caps these at
// production; this is the same reading for data that drifted after.
internal val AttendanceCourse.countedHeld: Int get() = sessionsHeld.coerceAtLeast(0)
internal val AttendanceCourse.countedAttended: Int get() = sessionsAttended.coerceIn(0, countedHeld)

@Composable
internal fun Standing.tone(): Tone = AppTheme.tones.let {
    when (this) {
        Standing.NoClasses -> MaterialTheme.colorScheme.run { Tone(outline, surfaceContainerHigh, onSurfaceVariant) }
        Standing.Debarred, Standing.Below -> it.danger
        Standing.Edge -> it.warning
        Standing.Safe -> it.success
    }
}

internal val AttendanceCourse.isLab get() = kind == ClassKind.LAB

/**
 * What to call a course on screen. A code-only ERP row (the course-name join missed) has no
 * name, so the code itself is the honest label; if even that is blank, say so rather than
 * rendering an empty heading.
 */
internal val AttendanceCourse.displayName: String
    get() = name.trim().ifEmpty { code.trim() }.ifEmpty { "Unnamed course" }

// A non-finite percent (drifted core data) must read as no figure, not
// crash roundToInt or render "NaN%". Out-of-range figures clamp to
// 0–100, like the bar (AttendanceLine) and the outlook max already do:
// "104%" / "-3%" in the badge beside a full/empty bar is a contradiction.
internal val AttendanceCourse.percentLabel
    get() = if (noClassesYet || !percent.isFinite()) "–" else "${percent.roundToInt().coerceIn(0, 100)}%"

internal val AttendanceCourse.reportedPercentLabel
    get() = reportedPercent?.takeIf { it.isFinite() }?.let { "${it.roundToInt().coerceIn(0, 100)}%" } ?: "–"

/**
 * Exam-kind naming as the core still emits it (CAT-I/CAT-II/FAT, Lab FAT) is
 * legacy VIT-AP terminology; MITAOE's exam naming is unsourced
 * (docs/SCREENS.md), so horizons read "till exams" until ERP prints a name.
 * Only whole-word legacy names are mapped; a real ERP name passes through.
 * Calendar carries its own copy (features cannot depend on each other).
 */
internal fun examDisplayName(name: String): String = name
    // The lookahead keeps whole-word only honest: "CAT-2A" is a longer
    // name, not CAT-2 with a stray letter, so it passes through whole
    // instead of reading "Exam-2A" (the \b after CAT alone matched).
    // Calendar's displayTitle carries the same guard.
    .replace(Regex("""\bLab\s+FAT\b(?![A-Za-z0-9]|\s*-\s*[A-Za-z0-9])""", RegexOption.IGNORE_CASE), "Lab exam")
    .replace(Regex("""\bCAT\s*-?\s*(?:I{1,3}|IV|V|\d+)\b(?![A-Za-z0-9])|\bCAT\b(?![A-Za-z0-9]|\s*-\s*[A-Za-z0-9])""", RegexOption.IGNORE_CASE), "Exam")
    .replace(Regex("""\bFAT\b(?![A-Za-z0-9]|\s*-\s*[A-Za-z0-9])""", RegexOption.IGNORE_CASE), "Exam")

internal val AttendanceCourse.verbatimDebar get() = rawDebarStatus.ifBlank { null }

internal fun AttendanceCourse.advice(showSkip: Boolean): String? = when {
    noClassesYet -> null
    // Rebuilt from the counts, never the verbatim string: a drifted
    // advice ("Attend 0" / "Can skip 5" beside canSkip 2 / "Can skip 5"
    // below the line) must not contradict the must-attend / can-skip
    // figures beside it. The producer's own wording is exactly this.
    !safe -> mustAttend.coerceAtLeast(1).let { "Attend $it${labs(it)}" }
    !showSkip -> null
    canSkip <= 0 -> "Don't skip"
    else -> "Can skip $canSkip${labs(canSkip)}"
}

internal fun AttendanceCourse.labs(n: Int) = if (!isLab) "" else if (n == 1) " lab" else " labs"
