package mitaoemate.features.timetable

import mitaoemate.ui.rememberHaptics
import androidx.compose.animation.*
import androidx.compose.animation.core.*
import androidx.compose.foundation.layout.size
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Columns3
import com.composables.icons.lucide.ListTodo
import com.composables.icons.lucide.Lucide
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import mitaoemate.core.SettingChange
import mitaoemate.core.TimetableViewMode
import mitaoemate.data.Settings
import mitaoemate.observability.Log
import mitaoemate.observability.flow
import mitaoemate.ui.IconAction
import mitaoemate.ui.system.IconActionKind

fun timetableViewMode(): TimetableViewMode = Settings.current.timetableView

@Composable
fun TimetableViewToggleButton() {
    val haptics = rememberHaptics()
    val scope = rememberCoroutineScope()
    // Serializes rapid taps: each toggle reads the latest mode only after the previous
    // write has landed, so a double tap flips twice instead of both taps computing the
    // same next mode from the mode captured at composition.
    val toggleLock = remember { Mutex() }
    val current = timetableViewMode()
    val label = when {
        current == TimetableViewMode.AGENDA -> "Show weekly timetable"
        else -> "Show agenda"
    }
    IconAction(
        onPress = {
            haptics.tick()
            scope.launch {
                toggleLock.withLock {
                    flow("timetable.toggle") { id ->
                        val next = if (timetableViewMode() == TimetableViewMode.AGENDA) TimetableViewMode.WEEKLY else TimetableViewMode.AGENDA
                        if (Settings.apply(SettingChange.TimetableView(next))) {
                            Log.info("ui.timetable", "view ${next.name.lowercase()}", id, mapOf("view" to next.name.lowercase()))
                        } else {
                            Log.warn("ui.timetable", "view toggle not applied", id)
                        }
                    }
                }
            }
        },
        label = label,
        modifier = Modifier.testTag("timetable.toggle"),
        kind = IconActionKind.Plain,
    ) {
        AnimatedContent(current, transitionSpec = { fadeIn(tween(200)) togetherWith fadeOut(tween(200)) }, label = "view-icon") { m ->
            val turn by transition.animateFloat({ tween(200) }, label = "turn") { if (it == EnterExitState.Visible) 0f else -90f }
            Icon(
                if (m == TimetableViewMode.AGENDA) Lucide.Columns3 else Lucide.ListTodo,
                null,
                Modifier.size(24.dp).graphicsLayer { rotationZ = turn },
            )
        }
    }
}
