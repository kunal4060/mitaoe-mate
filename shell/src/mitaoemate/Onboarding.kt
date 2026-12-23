package mitaoemate

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.*
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Sparkles
import kotlinx.coroutines.delay
import mitaoemate.core.CustomRow
import mitaoemate.data.SemesterChoice
import mitaoemate.features.settings.BackgroundSyncSetting
import mitaoemate.features.settings.InsightsSetting
import mitaoemate.features.settings.LiveUpdatesSetting
import mitaoemate.ui.LocalUser
import mitaoemate.ui.Space
import mitaoemate.ui.shortSemesterName

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun Onboarding(onDone: () -> Unit) {
    val scheme = MaterialTheme.colorScheme
    val host = LocalHostAppActions.current
    val semester = SemesterChoice.semesters?.let { list -> list.items.firstOrNull { it.id == list.selected } }
    // Done fires a core call and the phase only flips when it lands; a second tap
    // in between must not fire it again. Keyed on the account: saveable state
    // outlives this screen, so the previous student's tap restored Done
    // disabled (until the retry timer below) on the next account's setup page.
    val user = LocalUser.current
    var doneTapped by rememberSaveable(user) { mutableStateOf(false) }
    // If the core call fails the phase never flips: re-enable so Done can be retried
    // instead of leaving the student on a dead screen.
    LaunchedEffect(doneTapped) {
        if (doneTapped) {
            delay(3_000)
            doneTapped = false
        }
    }
    Box(Modifier.fillMaxSize().background(scheme.background).systemBarsPadding().testTag("onboarding.screen"), Alignment.TopCenter) {
        Column(Modifier.widthIn(max = 480.dp).fillMaxSize()) {
            Column(Modifier.weight(1f).verticalScroll(rememberScrollState())) {
                Box(Modifier.padding(start = Space.xl, top = Space.xxl).size(140.dp, 104.dp)) {
                    Box(Modifier.offset(56.dp, 46.dp).size(52.dp).background(scheme.tertiaryContainer, MaterialShapes.Circle.toShape()))
                    Box(Modifier.offset(88.dp, 0.dp).size(38.dp).rotate(18f).background(scheme.secondaryContainer, MaterialShapes.Square.toShape()))
                    Box(Modifier.size(88.dp).background(scheme.primaryContainer, MaterialShapes.Cookie9Sided.toShape()), Alignment.Center) {
                        Icon(Lucide.Sparkles, null, Modifier.size(36.dp), tint = scheme.onPrimaryContainer)
                    }
                }
                Spacer(Modifier.height(Space.lg))
                Text("Make it yours", Modifier.padding(horizontal = Space.xl), style = MaterialTheme.typography.displaySmallEmphasized)
                Spacer(Modifier.height(Space.sm))
                Text(
                    // No semester picked/loaded yet: don't claim one is ready.
                    if (semester != null) {
                        "${shortSemesterName(semester)} is ready. Turn on what you'd like — you can change any of these later in Settings."
                    } else {
                        "Turn on what you'd like — you can change any of these later in Settings."
                    },
                    Modifier.padding(horizontal = Space.xl),
                    style = MaterialTheme.typography.bodyLarge,
                    color = scheme.onSurfaceVariant,
                )
                Spacer(Modifier.height(Space.md))
                InsightsSetting()
                host.HostSettingRow(CustomRow.CLASS_MODE)
                LiveUpdatesSetting()
                BackgroundSyncSetting()
                host.HostSettingRow(CustomRow.CALENDAR)
                Spacer(Modifier.height(Space.lg))
            }
            Button(
                onClick = { if (!doneTapped) { doneTapped = true; onDone() } },
                enabled = !doneTapped,
                modifier = Modifier.fillMaxWidth().padding(horizontal = Space.xl, vertical = Space.lg)
                    .heightIn(min = ButtonDefaults.MediumContainerHeight).testTag("onboarding.done"),
                shapes = ButtonDefaults.shapes(),
            ) {
                Text("Done", style = MaterialTheme.typography.titleSmall)
            }
        }
    }
}
