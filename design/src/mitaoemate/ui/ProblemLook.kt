package mitaoemate.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.vector.ImageVector
import com.composables.icons.lucide.CalendarRange
import com.composables.icons.lucide.CirclePause
import com.composables.icons.lucide.CloudOff
import com.composables.icons.lucide.KeyRound
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.ServerCrash
import com.composables.icons.lucide.TriangleAlert
import mitaoemate.data.ProblemKind

/**
 * The one tone table for problems: banners, full-screen views and toasts all read it.
 * Only the kinds MITAOE Mate can actually raise are named; anything else reads as unexpected.
 */
@Composable
internal fun ProblemKind.look(): Pair<ImageVector, Tone> = AppTheme.tones.let { t ->
    icon to when (this) {
        ProblemKind.OFFLINE -> neutralTone
        ProblemKind.VTOP_DOWN, ProblemKind.FEATURE_PAUSED -> t.warning
        ProblemKind.SIGN_IN_NEEDED, ProblemKind.SEMESTER_NEEDED -> t.accentTone
        else -> t.danger
    }
}

/** [look]'s tone for toasts: notices that only need a tap read as neutral, not as alarms. */
fun ProblemKind.toastTone(): ToastTone = when (this) {
    ProblemKind.OFFLINE, ProblemKind.SIGN_IN_NEEDED, ProblemKind.SEMESTER_NEEDED -> ToastTone.Neutral
    ProblemKind.VTOP_DOWN, ProblemKind.FEATURE_PAUSED -> ToastTone.Warning
    else -> ToastTone.Error
}

/** The status badge silhouette for [look]'s tone (BadgeRole.Status: 0 Cookie9, 1 Sunny, 2 Burst, 3 circle). */
internal val ProblemKind.badgeVariant: Int get() = when (this) {
    ProblemKind.OFFLINE -> 3
    ProblemKind.VTOP_DOWN, ProblemKind.FEATURE_PAUSED -> 1
    ProblemKind.SIGN_IN_NEEDED, ProblemKind.SEMESTER_NEEDED -> 0
    else -> 2
}

internal val ProblemKind.icon: ImageVector get() = when (this) {
    ProblemKind.OFFLINE -> Lucide.CloudOff
    ProblemKind.VTOP_DOWN -> Lucide.ServerCrash
    ProblemKind.SIGN_IN_NEEDED -> Lucide.KeyRound
    ProblemKind.SEMESTER_NEEDED -> Lucide.CalendarRange
    ProblemKind.FEATURE_PAUSED -> Lucide.CirclePause
    else -> Lucide.TriangleAlert
}

val LocalSignIn = staticCompositionLocalOf<(() -> Unit)?> { null }
