package mitaoemate.ui

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.RowScope
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.snapshots.Snapshot
import mitaoemate.core.Route as ErpRoute
import mitaoemate.core.SettingsPage

const val MORE = "more"
const val SETTINGS = "settings"
const val INSIGHTS_SETTING = "settings.insights"
const val INSPECTOR = "inspector"
const val ACCOUNT = "account"
const val DEVELOPER = "developer"
const val ACTIVITY = "activity"
const val ACTIVITY_HISTORY = "activity.history"
const val SYNC_HISTORY = "sync_history"
const val UPDATES = "updates"
const val INBOX = "inbox"

fun ErpRoute.title(): String = when (this) {
    ErpRoute.DIRECT -> "Direct"
    ErpRoute.PROXY -> "Data saver"
}

sealed interface Route {
    val key: String

    data class Screen(val id: String) : Route {
        override val key get() = id
    }

    data class Settings(val page: SettingsPage) : Route {
        override val key get() = "settings.page:${page.name}"
    }

    data object Tabs : Route {
        override val key get() = "settings.tabs"
    }

    data object ThemeStudio : Route {
        override val key get() = "settings.theme_studio"
    }

    data class FlowLog(val flow: String) : Route {
        override val key get() = "flow:$flow"
    }

    data class Detail(val feature: String, val item: String, val title: String) : Route {
        // Length-prefixed, not separator-joined: a feature/item/title containing the
        // separator forged another Detail's key (push dedup popped to the wrong screen,
        // and the saver restored shifted fields). Title rides last, unprefixed.
        override val key get() = "detail2:${feature.length}:$feature${item.length}:$item$title"
    }

    companion object {
        fun parse(key: String): Route {
            // Ids never carry surrounding whitespace (feature/flow/tab ids are
            // constants); a restored key that does is stale or hand-edited, and
            // keeping the spaces would render ComingSoon for a screen that
            // exists. The detail title is the one field where spaces are
            // content, so those branches trim only the feature id. Detail keys
            // therefore match on a start-trimmed copy, never the raw key: a
            // leading space before "detail2:" otherwise fell through to a
            // Screen orphan in-session whose saved key restored as the Detail
            // (and goTab rooted the shell on that orphan), while trimming the
            // whole key would eat a title's trailing spaces.
            val trimmed = key.trim()
            val startTrimmed = key.trimStart()
            return when {
                trimmed == Tabs.key -> Tabs
                trimmed == ThemeStudio.key -> ThemeStudio
                trimmed.startsWith("settings.page:") ->
                    // A blank page name is malformed, not a future page: land on the
                    // Settings hub (as DEVELOPER/MAIN below do) instead of a
                    // "settings.page:" ComingSoon orphan. A non-blank unknown name
                    // still falls through to Screen(trimmed) — a newer build's page.
                    if (trimmed.removePrefix("settings.page:").isBlank()) Screen(SETTINGS)
                    else SettingsPage.entries.firstOrNull { it.name == trimmed.removePrefix("settings.page:").trim() }?.let { page ->
                        // DEVELOPER is never a nested Settings page (the shell routes
                        // Screen("developer") to the debuggable-gated DeveloperScreen) and
                        // MAIN is the hub itself, so neither is ever pushed as Route.Settings.
                        // A restored key naming one is stale or forged: land on the Settings
                        // hub instead of rendering the Rust developer rows (the inspect-traffic
                        // switch included) in a release build that hides every other entry.
                        if (page == SettingsPage.DEVELOPER || page == SettingsPage.MAIN) Screen(SETTINGS) else Settings(page)
                    } ?: Screen(trimmed)
                trimmed.startsWith("flow:") -> trimmed.removePrefix("flow:").trim().takeIf { it.isNotBlank() }?.let { FlowLog(it) } ?: Screen(MORE)
                startTrimmed.startsWith("detail2:") -> parseDetail(startTrimmed.removePrefix("detail2:"))
                // Legacy separator-joined keys from stacks saved by older builds.
                startTrimmed.startsWith("detail:") -> startTrimmed.removePrefix("detail:").split("\u0000", limit = 3).let {
                    // A blank item reloads by an empty key and can never resolve
                    // (DetailOpener refuses to push one); as unusable as a blank feature.
                    val item = it.getOrElse(1) { "" }
                    if (it[0].isBlank() || item.isBlank()) Screen(MORE) else Detail(it[0].trim(), item, it.getOrElse(2) { "" })
                }
                // A blank key names no screen (flow:/detail blanks land on More
                // above): Screen("") would carry a blank NavDisplay key that the
                // saver then drops on restore, changing the stack under the user.
                else -> if (trimmed.isBlank()) Screen(MORE) else Screen(trimmed)
            }
        }

        /** "<flen>:<feature><ilen>:<item><title>"; any malformed length lands on More, never a shifted Detail. */
        private fun parseDetail(rest: String): Route {
            fun take(s: String): Pair<String, String>? {
                val colon = s.indexOf(':')
                if (colon <= 0) return null
                val len = s.substring(0, colon).toIntOrNull() ?: return null
                val start = colon + 1
                // len > remaining, not start + len > length: a forged near-Int.MAX
                // length overflows the sum negative and substring() would throw.
                if (len < 0 || len > s.length - start) return null
                return s.substring(start, start + len) to s.substring(start + len)
            }
            val (feature, afterFeature) = take(rest) ?: return Screen(MORE)
            val (item, title) = take(afterFeature) ?: return Screen(MORE)
            return if (feature.isBlank() || item.isBlank()) Screen(MORE) else Detail(feature.trim(), item, title)
        }
    }
}

/**
 * [Route.key] reduced to what may leave the phone in the shareable log / state dump:
 * a Detail key embeds its item and title verbatim (a doc's file name, an OD reason, a
 * notice title), and a restored Screen/FlowLog id is whatever the saved stack held.
 * Only short id-shaped names survive; everything else collapses to its kind.
 */
val Route.logKey: String
    get() {
        fun idShaped(s: String): Boolean =
            s.length in 1..48 && s.all { it in 'a'..'z' || it in '0'..'9' || it in "._-" }
        return when (this) {
            is Route.Screen -> if (idShaped(id)) id else "screen"
            is Route.Detail -> if (idShaped(feature)) "detail:$feature" else "detail"
            is Route.FlowLog -> if (idShaped(flow)) "flow:$flow" else "flow"
            is Route.Settings, Route.Tabs, Route.ThemeStudio -> key
        }
    }

@Stable
class Nav(keys: List<String>) {
    // A restored stack (the saver below) can hold duplicate keys — saved by a build from
    // before push() deduped, say — and NavDisplay keys entries by route key, so a second
    // copy crashes. Dedup by key on the way in, keeping each key's last occurrence so the
    // restored top (and what back from it lands on) is the screen that was showing.
    private val mutableStack = mutableStateListOf<Route>().apply {
        // Blank keys name no screen, and an empty restored stack would crash on the
        // first top/root read and keep crashing on every recreation that restores it:
        // fall back to More, a built-in root that always resolves.
        val restored = keys.filter { it.isNotBlank() }
            .map(Route::parse).asReversed().distinctBy { it.key }.asReversed()
        addAll(restored.ifEmpty { listOf(Route.Screen(MORE)) })
    }

    /**
     * Read-only live view: emptying or duplicating the stack from outside would crash
     * top/root and NavDisplay. A delegating [AbstractList], not [mutableStack] itself —
     * the snapshot list is a MutableList, so handing it out let any holder cast and
     * clear/duplicate it despite the List type. Reads still go through the snapshot
     * list's size/get, so composition and derivedStateOf keep observing mutations.
     */
    val stack: List<Route> = object : AbstractList<Route>() {
        override val size: Int get() = mutableStack.size
        override fun get(index: Int): Route = mutableStack[index]
    }

    val top: Route get() = mutableStack.last()
    val root: Route get() = mutableStack.first()

    /**
     * The root a fresh cold start opened on, while the shell has yet to
     * judge it against the loaded tabs; null once judged, and always null
     * for a saver-restored stack. Settings load off the main thread after
     * the first composition, so a fresh [Nav] is rooted on the default
     * first tab before the configured tabs are known — without this, a
     * student whose first tab is not the default landed on the default
     * tab at every cold start. Set only by the shell's fresh-nav factory,
     * never by the saver, so a restored stack is never yanked to the
     * first tab.
     */
    var coldStartRoot: String? = null

    fun tabIn(tabs: List<String>): String? = (root as? Route.Screen)?.id?.takeIf { it in tabs }

    fun goTab(id: String) = Snapshot.withMutableSnapshot {
        // A tab root is a plain Screen: a reserved key ("settings.tabs",
        // "flow:x") naming a non-Screen route, or a blank id, falls back to
        // More instead of rooting the shell on a ComingSoon orphan.
        val target = (Route.parse(id) as? Route.Screen)?.id?.takeIf { it.isNotBlank() } ?: MORE
        mutableStack.clear()
        mutableStack.add(Route.Screen(target))
    }

    fun push(raw: Route) {
        // Same refusals parse() applies to restored keys, for direct pushes: a blank
        // flow/feature names nothing (and would restore as More, changing the stack),
        // and DEVELOPER/MAIN are never nested Settings pages (see parse).
        val route = when (raw) {
            // Canonicalise through parse(): Screen("settings.tabs") rendered
            // ComingSoon in-session but restored as Tabs, and Screen("flow:")
            // restored as More — the pushed route must be the restored route.
            // The blank forms parse to More; refuse them rather than pop there.
            is Route.Screen -> Route.parse(raw.id).takeIf {
                raw.id.isNotBlank() && !(it == Route.Screen(MORE) && raw.id.trim() != MORE)
            } ?: return
            is Route.FlowLog -> raw.flow.trim().takeIf { it.isNotBlank() }?.let { Route.FlowLog(it) } ?: return
            is Route.Detail -> raw.takeIf { it.feature.isNotBlank() && it.item.isNotBlank() }
                ?.let { it.copy(feature = it.feature.trim()) } ?: return
            is Route.Settings ->
                if (raw.page == SettingsPage.DEVELOPER || raw.page == SettingsPage.MAIN) Route.Screen(SETTINGS) else raw
            Route.Tabs, Route.ThemeStudio -> raw
        }
        // NavDisplay keys its entries by route key, so a destination already anywhere in the
        // stack must be returned to, not pushed again: a second copy duplicates the key and
        // crashes. Checking only the top missed ordinary paths back to a screen below the top
        // (Settings tab -> feature -> header account button pushes Settings again; an Inbox
        // change pushes a target already sitting below Inbox). Dedup by key, not route
        // equality: distinct routes can share a key (Tabs vs Screen("settings.tabs")).
        // Popping to the existing entry keeps one copy and a sensible back stack: back from
        // there goes to whatever was below it originally.
        val existing = mutableStack.indexOfFirst { it.key == route.key }
        Snapshot.withMutableSnapshot {
            if (existing >= 0) {
                while (mutableStack.size > existing + 1) mutableStack.removeAt(mutableStack.lastIndex)
            } else {
                mutableStack.add(route)
            }
        }
    }

    fun pop() {
        if (mutableStack.size > 1) mutableStack.removeAt(mutableStack.lastIndex)
    }

    companion object {
        val saver = listSaver<Nav, String>({ nav -> nav.stack.map { it.key } }, ::Nav)
    }
}

val LocalNav = staticCompositionLocalOf<Nav> { error("no Nav") }

/**
 * The route of the entry being drawn. Screens ask it, not the stack, whether they are the root:
 * during back the page below is drawn while the stack still holds the one leaving.
 */
val LocalRoute = staticCompositionLocalOf<Route?> { null }

val LocalUser = staticCompositionLocalOf<String?> { null }

fun interface PageHost {
    @Composable
    fun Draw(
        title: String,
        tag: String,
        actions: @Composable RowScope.() -> Unit,
        content: @Composable (PaddingValues) -> Unit,
    )
}

val LocalPage = staticCompositionLocalOf<PageHost> { error("no PageHost") }

@Composable
fun Page(
    title: String,
    tag: String,
    actions: @Composable RowScope.() -> Unit = {},
    content: @Composable (PaddingValues) -> Unit,
) = LocalPage.current.Draw(title, tag, actions, content)
