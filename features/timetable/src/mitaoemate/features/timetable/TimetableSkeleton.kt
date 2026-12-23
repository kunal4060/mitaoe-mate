package mitaoemate.features.timetable

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.ListItemDefaults
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import mitaoemate.ui.Skeleton
import mitaoemate.ui.Space

/**
 * Loading placeholder in the exact geometry of the agenda
 * [TimetableScreen] lands in, so content does not jump: the
 * WeekStrip (8dp sides, ~66dp tall), 12dp, then the paged day at
 * 8dp sides — DayHeading inside 4dp, the 12dp DayBar, 16dp, the
 * 28dp-radius hero, the SectionTitle (24dp top / 10dp bottom),
 * then connected class rows offset by the time column + rail
 * (52dp + 6dp gap + 22dp rail ≈ 80dp), 22dp outer corners and
 * the hairline SegmentedGap between them.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun TimetableSkeleton() {
    Column(
        Modifier.fillMaxWidth()
            .padding(start = Space.sm, end = Space.sm)
            .testTag("timetable.loading"),
    ) {
        Skeleton(Modifier.fillMaxWidth(), height = 66.dp, radius = 22.dp)
        Spacer(Modifier.height(Space.md))
        Column(Modifier.padding(horizontal = Space.xs)) {
            Skeleton(width = 150.dp, height = 44.dp)
            Spacer(Modifier.height(Space.xs))
            Skeleton(width = 210.dp, height = 20.dp)
            Spacer(Modifier.height(Space.md))
            Skeleton(Modifier.fillMaxWidth(), height = 12.dp, radius = 6.dp)
        }
        Spacer(Modifier.height(Space.lg))
        Skeleton(Modifier.fillMaxWidth(), height = 185.dp, radius = 28.dp)
        Column(Modifier.padding(start = Space.xs, top = Space.xl, end = Space.xs, bottom = 10.dp)) {
            Skeleton(width = 110.dp, height = 25.dp)
        }
        Column(verticalArrangement = Arrangement.spacedBy(ListItemDefaults.SegmentedGap)) {
            repeat(4) {
                Row(Modifier.fillMaxWidth()) {
                    Skeleton(
                        Modifier.fillMaxWidth().padding(start = 80.dp),
                        height = 67.dp,
                        radius = 22.dp,
                    )
                }
            }
        }
    }
}
