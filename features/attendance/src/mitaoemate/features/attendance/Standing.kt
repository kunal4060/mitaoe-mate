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

/**
 * An ERP-printed percent at the ERP's own precision (89.23%, 71.05%),
 * never rounded to a whole number: the ERP's figure is the truth
 * (Kunal, 22 Dec 2026), and a rounded "89%" beside it is a different
 * number. Trailing zeros the ERP did not print are not invented
 * either (85.0 reads "85%"). A non-finite percent (drifted core data)
 * reads as no figure, not "NaN%"; out-of-range figures clamp to
 * 0–100, like the bar (AttendanceLine) already does.
 */
internal fun erpPercentLabel(reported: Double?): String {
    val value = reported?.takeIf { it.isFinite() } ?: return "–"
    val hundredths = (value.coerceIn(0.0, 100.0) * 100).roundToInt()
    val whole = hundredths / 100
    val fraction = hundredths % 100
    return when {
        fraction == 0 -> "$whole%"
        fraction % 10 == 0 -> "$whole.${fraction / 10}%"
        else -> "$whole.${fraction.toString().padStart(2, '0')}%"
    }
}

// The badge/hero figure is always the ERP-printed percent, insights
// on or off. When the ERP printed none there is no figure here: the
// app-computed percent lives only in the clearly-labelled extras
// (calculator, outlook), never in the ERP figure's place.
internal val AttendanceCourse.percentLabel get() = erpPercentLabel(reportedPercent)

internal val AttendanceCourse.reportedPercentLabel get() = erpPercentLabel(reportedPercent)

/**
 * Exam-kind naming as the core still emits it (CAT-I/CAT-II/FAT, Lab FAT) is
 * legacy VIT-AP terminology; MITAOE's exam naming is unsourced
 * (docs/SCREENS.md), so horizons read "till exams" until ERP prints a name.
 * Only whole-word legacy names are mapped; a real ERP name passes through.
 * Calendar carries its own copy (features cannot depend on each other).
 */
// Roman numerals past V (CAT-VI), en/em-dash separators (CAT–II) and a
// numbered FAT (FAT-1, Lab FAT-2) are the same legacy names; the old
// patterns left those reading as printed. The lookahead keeps
// whole-word only honest: "CAT-2A" is a longer name, not CAT-2 with a
// stray letter, so it passes through whole instead of reading
// "Exam-2A" (the \b after CAT alone matched). Calendar's displayTitle
// carries the same guard (its copy still needs this widening).
private const val EXAM_NUMERAL = """(?:X{1,3}(?:IX|IV|V?I{0,3})?|IX|IV|V?I{1,3}|V|\d+)"""
// The dot alternative keeps a dotted longer token whole ("CAT-1.5" /
// "CAT.II" is not CAT-1/CAT with a stray suffix, so no "Exam.5"), while
// a sentence-ending "CAT-II. Next" still maps. Slash is a separator for
// every legacy name, not just CAT: "FAT/1", "Lab/FAT" and "Lab FAT/2"
// are the same names as their dashed spellings.
private const val EXAM_TAIL = """(?![A-Za-z0-9]|\s*[-–—/]\s*[A-Za-z0-9]|\.[A-Za-z0-9])"""

internal fun examDisplayName(name: String): String = name.trim()
    .replace(Regex("""\bLab[\s\-–—/]+FAT(?:\s*[-–—/]\s*$EXAM_NUMERAL)?\b$EXAM_TAIL""", RegexOption.IGNORE_CASE), "Lab exam")
    .replace(Regex("""\bCAT(?:\s*[-–—/]?\s*$EXAM_NUMERAL)?\b$EXAM_TAIL""", RegexOption.IGNORE_CASE), "Exam")
    .replace(Regex("""\bFAT(?:\s*[-–—/]?\s*$EXAM_NUMERAL)?\b$EXAM_TAIL""", RegexOption.IGNORE_CASE), "Exam")

// Trimmed like every other displayed ERP string: a drifted padded
// " Debarred " must still read (and compare) as the status it is.
internal val AttendanceCourse.verbatimDebar get() = rawDebarStatus.trim().ifBlank { null }

internal fun AttendanceCourse.advice(showSkip: Boolean): String? = when {
    noClassesYet -> null
    // Debarred outranks Safe (standing): a debarred course whose counts
    // read safe must not be told it can skip. Below the line the
    // attend figure still helps clear the debar, so it stays.
    debarred && safe -> null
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
