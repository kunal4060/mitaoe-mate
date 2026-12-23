package mitaoemate.features.attendance

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.TriangleAlert
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Callout
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.SectionCard
import mitaoemate.ui.Space

const val ATTENDANCE_GUIDE = "guide"

/**
 * What the attendance screen's numbers are — and what it
 * deliberately does not claim. The figures are ERP's own; skip /
 * attend planning waits until MITAOE's threshold and OD counting
 * rule are confirmed, because planning against a guessed target
 * could tell a student they may skip into detention.
 */
@Composable
fun AttendanceGuide() {
    val tones = AppTheme.tones
    val bottom = LocalContentPadding.current.calculateBottomPadding()
    LazyColumn(
        Modifier.testTag("attendance.guide"),
        contentPadding = PaddingValues(
            start = Space.page,
            end = Space.page,
            top = Space.sm,
            bottom = bottom + Space.xl,
        ),
        verticalArrangement = Arrangement.spacedBy(Space.md),
    ) {
        item("warning") {
            // Design Callout measurements exactly (shapes.large 16dp,
            // Space.md padding, 18dp icon at top+1, titleSmallEmphasized
            // over bodySmall) — the same banner the demo label mirrors,
            // not a one-off hero variant.
            Callout(
                modifier = Modifier.animateItem(),
                icon = Lucide.TriangleAlert,
                tone = tones.warning,
                title = "ERP's figures, no guessed target",
                text = "This screen shows attendance exactly as ERP prints it. It does not " +
                    "plan skips against an assumed percentage target: MITAOE's " +
                    "attendance threshold and whether OD counts as attended aren't " +
                    "confirmed yet, so no skip/attend advice is shown until they are. " +
                    "Check ERP and official notices before you skip a class.",
            )
        }
        item("numbers") {
            SectionCard(Modifier.animateItem(), title = "What each number means", shape = AppTheme.shapes.extraLargeIncreased) {
                Column(verticalArrangement = Arrangement.spacedBy(Space.lg)) {
                    Explained(
                        "Overall attendance",
                        "ERP's own summary boxes — Total, Present, Absent and OD — exactly as " +
                            "printed, with the overall percent at ERP's own precision. The " +
                            "summary is never worked out by adding the course rows: ERP's " +
                            "boxes can legitimately differ from the rows, and when they do " +
                            "the screen says so instead of fixing either figure.",
                    )
                    Explained(
                        "Course percent",
                        "The percent exactly as ERP reports it for that course (89.23% stays " +
                            "89.23%, never rounded to 89%). When ERP prints no percentage " +
                            "the badge shows –, never a figure the app computed in its place.",
                    )
                    Explained(
                        "Present / Total, Absent, OD",
                        "ERP's printed columns for the course. Absent is ERP's column, not " +
                            "total minus present. Some ERP tables print no per-course OD " +
                            "column; then OD reads – for unknown, never 0, and the summary " +
                            "OD is never split across courses.",
                    )
                    Explained(
                        "No skip/attend advice yet",
                        "How many classes you can miss, or must attend in a row, depends on " +
                            "MITAOE's threshold and OD rule. Until those are confirmed from " +
                            "an official source, the app shows no verdict rather than " +
                            "planning against a guessed target.",
                    )
                    Explained(
                        "Class history",
                        "Tap a course to see its per-class, date-wise history: the classes " +
                            "in the order ERP prints them, each with its slot and session " +
                            "type where ERP prints them and ERP's own status word " +
                            "(Present, Absent, OD, or whatever else ERP printed). The " +
                            "counts at the top are the history's own. No percent, streak " +
                            "or skip/attend plan is worked out from the list. Where a " +
                            "course's history isn't available in the app yet, its page " +
                            "says so plainly instead of showing sample or stale classes — " +
                            "ERP remains the source for those records.",
                    )
                }
            }
        }
    }
}

@Composable
private fun Explained(title: String, body: String) {
    Column(verticalArrangement = Arrangement.spacedBy(Space.xs)) {
        Text(title, style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold)
        Text(
            body,
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}
