package mitaoemate.features.attendance

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Ban
import com.composables.icons.lucide.CalendarClock
import com.composables.icons.lucide.CalendarX
import com.composables.icons.lucide.Clock
import com.composables.icons.lucide.FlaskConical
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.RefreshCw
import com.composables.icons.lucide.Repeat
import com.composables.icons.lucide.TriangleAlert
import mitaoemate.ui.nums
import mitaoemate.ui.AppTheme
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.SectionCard
import mitaoemate.ui.Space
import mitaoemate.ui.Tone

const val ATTENDANCE_GUIDE = "guide"

@Composable
fun AttendanceGuide() {
    val tones = AppTheme.tones
    val bottom = LocalContentPadding.current.calculateBottomPadding()
    LazyColumn(
        Modifier.testTag("attendance.guide"),
        contentPadding = PaddingValues(start = Space.page, end = Space.page, top = Space.sm, bottom = bottom + Space.xl),
        verticalArrangement = Arrangement.spacedBy(Space.md),
    ) {
        item("warning") {
            Row(
                Modifier.fillMaxWidth().background(tones.warning.subtle, AppTheme.shapes.extraLarge).padding(Space.lg),
                horizontalArrangement = Arrangement.spacedBy(Space.md),
            ) {
                Icon(Lucide.TriangleAlert, null, Modifier.size(22.dp), tint = tones.warning.onSubtle)
                // Weighted: unweighted, the long warning text measures at
                // full row width and clips past the icon on narrow screens.
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(Space.xs)) {
                    Text("Estimates only, not official", style = MaterialTheme.typography.titleMedium, color = tones.warning.onSubtle)
                    Text(
                        "The app works these numbers out from ERP's attendance, your timetable and the academic " +
                            "calendar, planning against a 75% target. That target and the counting rules below are " +
                            "the app's assumptions, not confirmed MITAOE rules, and the numbers can be wrong. " +
                            "Check ERP and official notices before you skip a class. The app isn't " +
                            "responsible for attendance you lose by relying on them.",
                        style = MaterialTheme.typography.bodyMedium,
                        color = tones.warning.onSubtle,
                    )
                }
            }
        }
        item("example") { ExampleCourse() }
        item("numbers") {
            SectionCard(title = "What each number means") {
                Column(verticalArrangement = Arrangement.spacedBy(Space.lg)) {
                    Explained(1, "92%", "The percentage exactly as ERP reports it, at ERP's own precision (89.23% stays 89.23%, never rounded to 89%). Safe or Below follows that reported figure itself, not attended ÷ held: a reported 75% or more never says Attend (it may say Don't skip when the counts leave no margin), while a reported figure just under 75% says Attend. Treat a borderline 75% as no margin. When ERP reports no percentage, the badge shows –; the app's own computed figure appears only in the calculator and other labelled estimates, never in the badge.")
                    Explained(2, "22/24", "Attended out of total, exactly as ERP's Present and Total columns show them. For labs the app's counted sessions appear beside them as a labelled extra (see Labs); ERP's own counts stay first.")
                    Explained(3, "1 not posted", "Classes already held that ERP hasn't posted yet. They are not counted as left, but the app can't know whether you went, so it counts them as open, together with the classes left, for to spare, needed and max.")
                    Explained(
                        4,
                        "Can skip 5",
                        "Classes you can miss in a row and keep attended ÷ held at 75% or above. A course below the target instead reads something like Attend 2: the classes in a row you need to get back. Don't skip means the counts leave no margin for a miss.",
                        math = "22 ÷ 29 = 75.9%     22 ÷ 30 = 73.3%",
                    ) { SkipStrip() }
                    Explained(5, "16 left", "Classes still to come, estimated from your timetable and the academic calendar the app has. Days that calendar marks as no-class or exam days aren't counted, and today's classes count until their timetable start time. Not-posted classes are never part of left. On the course card, left, to spare and max run only till the next exam when one is coming (the card says left till Exam); the calculator's goal card lets you switch between till the exam and the semester end.")
                    Explained(
                        6,
                        "8 to spare",
                        "How many of the 17 open classes (16 left + 1 not posted) you can miss and still finish at 75% or above, so to spare and needed add up to open, not left. A course below the target usually reads something like 3 needed instead; the exception is a course ERP reports below 75% whose counts already finish at the target, which still reads to spare. Short of 75% means attending every open class won't get you there. If you did attend a not-posted class, your real position is better than this estimate.",
                        math = "(22 + 9) ÷ (24 + 17) = 75.6%",
                    )
                    Explained(7, "95% max", "Where you finish if every open class counts as attended, including the not-posted ones.", math = "(22 + 17) ÷ (24 + 17) = 95.1%")
                }
            }
        }
        item("calculator") {
            SectionCard(title = "Calculator") {
                Text(
                    "What if adds everything together: the Attend and Skip steppers, the days you mark, and OD pending turning posted absences into attended. Marking a day and also counting it in a stepper counts it twice. The goal card below it is separate — it splits the open classes from where you stand now, ignoring your What if — and Try it loads that split into the steppers and clears the marked days and OD pending. Plan days on the attendance list works the same way across every course at once, but only shows class days till the next exam when one is coming.",
                    style = MaterialTheme.typography.bodyMedium,
                )
            }
        }
        item("labs") {
            SectionCard(title = "Labs") {
                Row(horizontalArrangement = Arrangement.spacedBy(Space.md)) {
                    Icon(Lucide.FlaskConical, null, Modifier.size(20.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
                    Text(
                        "The card and detail always show ERP's own attended/total and percentage first. Inside the estimates, the app counts a lab session as one unit: Can skip, left, to spare and the calculator are all sessions, shown beside ERP's counts as a labelled extra. If ERP lists a two-period lab as 2 classes, the app halves ERP's attended and held counts into sessions before working out Can skip (an odd held count rounds up, an odd attended count rounds down). The app also stops counting labs at the lab-exam days on its calendar. Whether MITAOE's ERP counts labs either way is unverified, so check ERP.",
                        // Weighted so it wraps beside the icon, not past it.
                        modifier = Modifier.weight(1f),
                        style = MaterialTheme.typography.bodyMedium,
                    )
                }
            }
        }
        item("off") {
            SectionCard(title = "Where it can be off") {
                Column(verticalArrangement = Arrangement.spacedBy(Space.md)) {
                    OffReason(Lucide.Repeat, "A day that follows another day's timetable, such as a Saturday running Monday's classes.")
                    OffReason(Lucide.CalendarX, "A holiday announced after the academic calendar, or one ERP adds late.")
                    OffReason(Lucide.CalendarClock, "The college counting attendance only up to a cut-off date before an exam, not every class.")
                    OffReason(Lucide.Ban, "Cancelled, extra or rescheduled classes.")
                    OffReason(Lucide.Clock, "Attendance posted late, or corrected by the faculty afterwards.")
                    OffReason(Lucide.RefreshCw, "Saved data is older than ERP. Pull down to refresh for the latest numbers.")
                }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun ExampleCourse() {
    val tones = AppTheme.tones
    val muted = MaterialTheme.colorScheme.onSurfaceVariant
    SectionCard(title = "An example course") {
        Column(verticalArrangement = Arrangement.spacedBy(Space.md)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.sm)) {
                Text("92%", style = MaterialTheme.typography.displaySmallEmphasized)
                Mark(1)
                Box(Modifier.weight(1f))
                Text("22/24", style = MaterialTheme.typography.titleMedium, color = muted)
                Mark(2)
                Text("· 1 not posted", style = MaterialTheme.typography.bodyMedium, color = muted)
                Mark(3)
            }
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.sm)) {
                Text(
                    "Can skip 5",
                    Modifier.background(tones.success.subtle, AppTheme.shapes.pill).padding(horizontal = Space.md, vertical = Space.xs),
                    style = MaterialTheme.typography.labelLarge,
                    color = tones.success.onSubtle,
                )
                Mark(4)
            }
            FlowRow(horizontalArrangement = Arrangement.spacedBy(Space.xs), itemVerticalAlignment = Alignment.CenterVertically) {
                Text("16 left ·", style = MaterialTheme.typography.bodyMedium)
                Mark(5)
                Text("8 to spare ·", style = MaterialTheme.typography.bodyMedium)
                Mark(6)
                Text("95% max", style = MaterialTheme.typography.bodyMedium)
                Mark(7)
            }
        }
    }
}

@Composable
private fun Mark(n: Int) {
    val scheme = MaterialTheme.colorScheme
    // A visual cross-reference only; TalkBack reads the explanations in
    // order without stray numbers between them.
    Box(Modifier.size(20.dp).background(scheme.primaryContainer, AppTheme.shapes.pill).clearAndSetSemantics { }, Alignment.Center) {
        Text("$n", style = MaterialTheme.typography.labelSmall, color = scheme.onPrimaryContainer)
    }
}

@Composable
private fun Explained(n: Int, title: String, body: String, math: String? = null, visual: (@Composable () -> Unit)? = null) {
    Row(horizontalArrangement = Arrangement.spacedBy(Space.md)) {
        Mark(n)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(Space.xs)) {
            Text(title, style = MaterialTheme.typography.titleSmall)
            Text(body, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            math?.let {
                Text(
                    it,
                    Modifier.background(MaterialTheme.colorScheme.surfaceContainerHigh, AppTheme.shapes.medium).padding(horizontal = Space.md, vertical = Space.sm),
                    style = MaterialTheme.typography.bodySmall.nums(),
                )
            }
            visual?.invoke()
        }
    }
}

@Composable
private fun SkipStrip() {
    val tones = AppTheme.tones
    Column(verticalArrangement = Arrangement.spacedBy(Space.xs)) {
        // The caption below says what the dots show.
        Row(Modifier.clearAndSetSemantics { }, horizontalArrangement = Arrangement.spacedBy(3.dp), verticalAlignment = Alignment.CenterVertically) {
            repeat(8) { Dot(tones.success) }
            Text("…", style = MaterialTheme.typography.labelSmall)
            repeat(2) { Dot(tones.danger) }
            Box(Modifier.size(Space.xs))
            repeat(5) { Dot(tones.success, hollow = true) }
            Dot(tones.danger, hollow = true)
        }
        Text("Attended and missed so far, then 5 skips that keep 75%. The 6th doesn't.", style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@Composable
private fun Dot(tone: Tone, hollow: Boolean = false) {
    val m = Modifier.size(10.dp)
    val pill = AppTheme.shapes.pill
    Box(if (hollow) m.border(1.5.dp, tone.base, pill) else m.background(tone.base, pill))
}

@Composable
private fun OffReason(icon: ImageVector, text: String) {
    val scheme = MaterialTheme.colorScheme
    Row(horizontalArrangement = Arrangement.spacedBy(Space.md), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(36.dp).background(scheme.secondaryContainer, AppTheme.shapes.pill), Alignment.Center) {
            Icon(icon, null, Modifier.size(18.dp), tint = scheme.onSecondaryContainer)
        }
        Text(text, Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium)
    }
}
