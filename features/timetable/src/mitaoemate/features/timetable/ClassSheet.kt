package mitaoemate.features.timetable

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import com.composables.icons.lucide.Award
import com.composables.icons.lucide.ChevronRight
import com.composables.icons.lucide.Clock
import com.composables.icons.lucide.Hash
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.MapPin
import com.composables.icons.lucide.User
import kotlin.math.round
import mitaoemate.core.AttendanceCourse
import mitaoemate.core.ClassKind
import mitaoemate.core.ClassSlot
import mitaoemate.data.AppStore
import mitaoemate.data.Settings
import mitaoemate.data.demo
import mitaoemate.data.username
import mitaoemate.ui.AppTheme
import mitaoemate.ui.autoMirrored
import mitaoemate.ui.clock
import mitaoemate.ui.formatMinutes
import mitaoemate.ui.nums
import mitaoemate.ui.tappable
import androidx.compose.foundation.background
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import mitaoemate.ui.AppSheet
import mitaoemate.ui.LocalUser
import mitaoemate.ui.rememberAppSheetState

internal val WEEKDAYS = listOf("Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday")

/** Weekday name for a slot day (0 = Monday); a drifted day never renders as a leading ", 9:00". */
internal fun weekdayName(day: Int): String =
    WEEKDAYS.getOrElse(day) { if (day >= WEEKDAYS.size) "Day ${day.toLong() + 1}" else "Unknown day" }

/**
 * "4 credits" / "1 credit" / "1.5 credits", or null when there is no honest
 * figure: absent, non-positive, non-finite, or drifted past any real course
 * (the producer only filters non-finite, so "1e21" would otherwise saturate
 * toLong or print in full). Rounded to three decimals like the grades feature.
 */
internal fun creditsText(credits: Double?): String? {
    val c = credits?.takeIf { it.isFinite() && it > 0 && it <= 30 } ?: return null
    val rounded = round(c * 1000) / 1000
    // A positive drift value under half a milli-credit rounds to "0 credits", which is
    // not an honest figure either.
    if (rounded <= 0.0) return null
    val n = if (rounded % 1.0 == 0.0) rounded.toLong().toString() else rounded.toString()
    return "$n ${if (n == "1") "credit" else "credits"}"
}

@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun ClassSheet(
    slot: ClassSlot,
    record: AttendanceCourse?,
    labFat: Boolean,
    h24: Boolean,
    showAttendance: Boolean = true,
    // ERP prints no theory/lab kind: callers on that record pass false
    // so the eyebrow is the code alone, never an invented "Theory".
    showKind: Boolean = true,
    onDismiss: () -> Unit,
    onOpenAttendance: (AttendanceCourse) -> Unit = {},
) {
    val scheme = MaterialTheme.colorScheme

    @Composable
    fun tile(icon: ImageVector, label: String, text: String, shape: Shape, modifier: Modifier = Modifier) =
        Column(modifier.background(scheme.surfaceContainerHigh, shape).padding(horizontal = 14.dp, vertical = 12.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(icon, null, Modifier.size(14.dp), tint = scheme.onSurfaceVariant)
                Spacer(Modifier.width(6.dp))
                Text(label, style = MaterialTheme.typography.bodySmall, color = scheme.onSurfaceVariant)
            }
            Spacer(Modifier.height(3.dp))
            Text(text, style = MaterialTheme.typography.titleSmallEmphasized.nums())
        }

    AppSheet(onDismiss, "timetable.sheet", rememberAppSheetState(halfStop = true)) {
        Column(Modifier.fillMaxWidth().padding(start = 24.dp, end = 24.dp, bottom = 24.dp)) {
            // The sheet covers the labelled timetable behind it; the class and
            // its attendance are demo figures on the demo account, so the
            // sheet carries the label itself (padding rides on the label, so
            // a real account gets no extra gap). Same guarded
            // multi-identity judgement as the screen's data source: a
            // real identity in either slice is never labelled on a
            // stale Demo standing.
            val account = AppStore.view.account
            if (timetableDataSource(account.demo, account.username, LocalUser.current) ==
                TimetableDataSource.DemoBundle
            ) {
                DemoDataLabel(Modifier.padding(bottom = 12.dp))
            }
            val lab = slot.kind == ClassKind.LAB
            val tone = if (labFat) AppTheme.tones.warning else if (lab) AppTheme.tones.lab else AppTheme.tones.accentTone
            Row(verticalAlignment = Alignment.Top) {
                Column(Modifier.weight(1f)) {
                    Text(
                        listOfNotNull(
                            if (labFat) "Lab FAT" else if (!showKind) null else if (lab) "Lab" else "Theory",
                            slot.code.takeIf { it.isNotBlank() },
                        ).joinToString(" · "),
                        style = MaterialTheme.typography.labelLarge,
                        color = tone.onSubtle,
                    )
                    Spacer(Modifier.height(6.dp))
                    Text(slotTitle(slot), style = MaterialTheme.typography.headlineSmallEmphasized)
                }
                if (slot.room.isNotBlank() || slot.block.isNotBlank()) {
                    Spacer(Modifier.width(12.dp))
                    RoomTile(slot.room, slot.block, tone.subtle, tone.onSubtle, size = 80.dp)
                }
            }
            Spacer(Modifier.height(18.dp))
            val big = CornerSize(AppTheme.shapes.cornerRadius(20.dp))
            val small = CornerSize(AppTheme.shapes.cornerRadius(6.dp))
            val credits = creditsText(slot.credits)
            // No honest duration for a reversed/zero slot, and none past a
            // day: "-1 hr" / "35791394 hr" from drifted times is not a class
            // length (the list and focus card already omit it the same way).
            val duration = (slot.end.toLong() - slot.start).takeIf { it in 1L..24 * 60L }
                ?.let { " · ${formatMinutes(it.toInt())}" }.orEmpty()
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                val wide = Modifier.fillMaxWidth()
                tile(Lucide.Clock, "When", "${weekdayName(slot.day)}, ${clock(slot.start, h24)} – ${clock(slot.end, h24)}$duration", RoundedCornerShape(big, big, small, small), wide)
                if (slot.room.isNotBlank() || slot.block.isNotBlank()) {
                    tile(
                        Lucide.MapPin, "Where",
                        listOfNotNull(slot.room.takeIf { it.isNotBlank() }?.let { "Room $it" }, slot.block.takeIf { it.isNotBlank() }).joinToString(" · "),
                        RoundedCornerShape(small), wide,
                    )
                }
                if (slot.faculty.isNotBlank()) tile(Lucide.User, "Faculty", slot.faculty, RoundedCornerShape(small), wide)
                Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                    val code = listOfNotNull(slot.code.takeIf { it.isNotBlank() }, slot.slot.takeIf { it.isNotBlank() }?.let { "Slot $it" }).joinToString(" · ").ifBlank { "—" }
                    if (credits == null) {
                        tile(Lucide.Hash, "Code and slot", code, RoundedCornerShape(small, small, big, big), wide)
                    } else {
                        tile(Lucide.Hash, "Code and slot", code, RoundedCornerShape(small, small, small, big), Modifier.weight(3f).fillMaxHeight())
                        tile(Lucide.Award, "Credits", credits, RoundedCornerShape(small, small, big, small), Modifier.weight(2f).fillMaxHeight())
                    }
                }
            }
            if (showAttendance) {
                Spacer(Modifier.height(14.dp))
                when {
                    labFat -> Note("Lab FAT: this session doesn't count towards attendance.")
                    record == null -> Note("No attendance for this course yet. It shows here once ERP counts a class.")
                    else -> AttendanceBox(record) { onOpenAttendance(record) }
                }
            }
        }
    }
}

@Composable
private fun Note(text: String) = Text(
    text,
    Modifier.fillMaxWidth().background(MaterialTheme.colorScheme.surfaceContainerHigh, AppTheme.shapes.large).padding(16.dp).testTag("timetable.sheet.note"),
    style = MaterialTheme.typography.bodyMedium,
    color = MaterialTheme.colorScheme.onSurfaceVariant,
)

/**
 * The big number inside the ring: ERP's printed percent at ERP's precision
 * ("89.23"), the computed whole percent when ERP printed none, or "–" when
 * neither exists / no class is counted yet ([noClassesYet]) — never the
 * producer's placeholder 0. Same reading as [AttendancePill]; a computed
 * figure is labelled by [estimatedPercentText] beside the ring.
 */
internal fun bigPercentText(record: AttendanceCourse): String =
    percentDigits(record) ?: "–"

/**
 * "Estimated" when the ring's figure is the app-computed percent rather
 * than ERP's print, else null (ERP figure, or no figure at all): the sheet
 * labels the computed number instead of letting it pass as ERP's.
 */
internal fun estimatedPercentText(record: AttendanceCourse): String? =
    if (isComputedPercent(record)) "Estimated" else null

/**
 * The count line under the advice: null (hidden) when [noClassesYet], so
 * "No classes yet" / "–" never sits above a contradictory "0 of N attended"
 * (early semester, or a corrupt total with nothing counted). A genuine
 * 0 attended of counted classes still shows. Sessions, not the raw
 * attended/total: total counts unposted classes the percentage excludes (so
 * "8 of 12" would sit under a 100% ring) and labs count double periods there.
 * The attendance card reads the same sessions pair under insights.
 */
internal fun attendedLineText(record: AttendanceCourse): String? =
    if (noClassesYet(record)) null else "${record.sessionsAttended.coerceIn(0, record.sessionsHeld)} of ${record.sessionsHeld} attended"

/**
 * The box title: "No classes yet" when [noClassesYet], never the producer's
 * advice — it is computed from total alone, so a corrupt total > 0 with
 * nothing counted would title the "–" ring "Don't skip" / "Attend N".
 * Counted courses keep the advice with skip advice on, plain "Attendance" off.
 */
internal fun attendanceBoxTitle(record: AttendanceCourse, skips: Boolean): String = when {
    // Debarred outranks the advice ("Can skip N") and the no-classes reading.
    record.debarred -> "Debarred"
    noClassesYet(record) -> "No classes yet"
    skips -> record.advice.ifBlank { "Attendance" }
    else -> "Attendance"
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun AttendanceBox(record: AttendanceCourse, onClick: () -> Unit) {
    val tone = toneOf(record)
    val skips = Settings.current.effectiveSkipAdvice()
    Row(
        Modifier.fillMaxWidth()
            .tappable(onClick, "Open attendance details", Role.Button, haptic = true)
            .background(tone.subtle, AppTheme.shapes.extraLarge)
            .padding(16.dp)
            .testTag("timetable.sheet.attendance"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(contentAlignment = Alignment.Center) {
            CircularProgressIndicator(
                progress = { progressFraction(record) },
                modifier = Modifier.size(60.dp),
                color = tone.base,
                trackColor = MaterialTheme.colorScheme.surfaceContainerHighest,
                strokeWidth = 5.dp,
            )
            Text(bigPercentText(record), style = MaterialTheme.typography.labelLargeEmphasized.nums(), color = tone.onSubtle)
        }
        Spacer(Modifier.width(16.dp))
        Column(Modifier.weight(1f)) {
            Text(attendanceBoxTitle(record, skips), style = MaterialTheme.typography.titleSmallEmphasized, color = tone.onSubtle)
            attendedLineText(record)?.let {
                Text(it, style = MaterialTheme.typography.bodyMedium.nums(), color = tone.onSubtle)
            }
            estimatedPercentText(record)?.let {
                Text(it, style = MaterialTheme.typography.bodySmall, color = tone.onSubtle.copy(alpha = 0.75f))
            }
        }
        Spacer(Modifier.width(8.dp))
        Icon(Lucide.ChevronRight.autoMirrored(), null, Modifier.size(18.dp), tint = tone.onSubtle.copy(alpha = 0.7f))
    }
}
