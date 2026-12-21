package mitaoemate

import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import mitaoemate.data.AppStore
import mitaoemate.data.Settings
import mitaoemate.data.demo
import mitaoemate.ui.Nav

private val defaultNavTabs = listOf("timetable", "attendance", "more")

/**
 * The tabs the bar/pager may show for a saved [configured] list. Deduped: a saved list
 * naming a tab twice (older build, hand-edited settings) would give HorizontalPager two
 * pages with one key and crash the shell on entry.
 */
internal fun displayNavTabs(configured: List<String>): List<String> =
    configured.distinct().filter { id -> tabChoices.any { it.id == id && available(it) } }
        .ifEmpty { defaultNavTabs }

val navTabs: List<String>
    get() = displayNavTabs(Settings.current.navTabs)

@Composable
fun rememberNavTabs(): List<String> {
    val configured = Settings.current.navTabs
    val demo = AppStore.view.account.demo
    return remember(configured, demo) { displayNavTabs(configured) }
}

/**
 * True when the sole root is a tab-choice screen the bar no longer contains — the student
 * removed the tab they were standing on in the Tabs editor, then backed out to it. Left
 * alone it renders as an orphan overlay with the bar falsely selecting the first tab;
 * the shell instead lands on the first tab. Non-tab roots (Inbox, Account) are untouched.
 */
internal fun isOrphanTabRoot(rootId: String?, stackSize: Int, tabs: List<String>): Boolean =
    stackSize == 1 && rootId != null && rootId !in tabs && tabChoices.any { it.id == rootId }

val Nav.tab: String? get() = tabIn(navTabs)

@Composable
fun rememberNav(): Nav = rememberSaveable(saver = Nav.saver) { Nav(listOf(navTabs.first())) }
