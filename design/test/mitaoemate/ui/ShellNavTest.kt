package mitaoemate.ui

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFails
import kotlin.test.assertNotEquals
import mitaoemate.core.SettingsPage

class ShellNavTest {
    private fun Nav.keys(): List<String> = stack.map { it.key }

    @Test
    fun pushNewDestinationAppendsAndPopReturns() {
        val nav = Nav(listOf(MORE))
        nav.push(Route.Screen("attendance"))
        nav.push(Route.Screen(INBOX))
        assertEquals(listOf(MORE, "attendance", INBOX), nav.keys())

        nav.pop()
        assertEquals(listOf(MORE, "attendance"), nav.keys())
        nav.pop()
        nav.pop() // root stays
        assertEquals(listOf(MORE), nav.keys())
    }

    @Test
    fun pushDestinationAlreadyBelowTopPopsBackToIt() {
        // Settings tab -> feature -> header account button pushes Settings again.
        val nav = Nav(listOf(SETTINGS))
        nav.push(Route.Screen("attendance"))
        nav.push(Route.Screen(SETTINGS))
        assertEquals(listOf(SETTINGS), nav.keys())

        // An Inbox change pushes a target already sitting below Inbox.
        val inbox = Nav(listOf(MORE))
        inbox.push(Route.Screen("attendance"))
        inbox.push(Route.Screen(INBOX))
        inbox.push(Route.Screen("attendance"))
        assertEquals(listOf(MORE, "attendance"), inbox.keys())
    }

    @Test
    fun pushTopDestinationIsNoOp() {
        val nav = Nav(listOf(SETTINGS))
        nav.push(Route.Screen(SETTINGS))
        assertEquals(listOf(SETTINGS), nav.keys())
    }

    @Test
    fun dedupIsByKeyNotRouteEquality() {
        // Tabs and Screen("settings.tabs") are unequal routes sharing one NavDisplay key.
        val nav = Nav(listOf(MORE))
        nav.push(Route.Tabs)
        nav.push(Route.Screen("settings.tabs"))
        assertEquals(listOf(MORE, Route.Tabs.key), nav.keys())
        assertEquals(Route.Tabs, nav.top)
    }

    @Test
    fun restoredDuplicateKeysAreDedupedKeepingTop() {
        // A stack saved before push() deduped: NavDisplay would crash on the repeated key.
        // The last occurrence wins, so the restored top and its back target survive.
        val nav = Nav(listOf(SETTINGS, "attendance", SETTINGS))
        assertEquals(listOf("attendance", SETTINGS), nav.keys())
        assertEquals(Route.Screen(SETTINGS), nav.top)

        val inbox = Nav(listOf(MORE, "attendance", INBOX, "attendance"))
        assertEquals(listOf(MORE, INBOX, "attendance"), inbox.keys())
    }

    @Test
    fun restoredDeveloperAndMainSettingsKeysLandOnSettingsHub() {
        // Neither page is ever pushed as Route.Settings (Developer is the gated
        // Screen("developer"); MAIN is the hub itself), so a restored key naming
        // one must not resurrect the Rust developer rows in a release build.
        assertEquals(Route.Screen(SETTINGS), Route.parse("settings.page:DEVELOPER"))
        assertEquals(Route.Screen(SETTINGS), Route.parse("settings.page:MAIN"))

        val nav = Nav(listOf(SETTINGS, "settings.page:ADVANCED", "settings.page:DEVELOPER"))
        assertEquals(listOf("settings.page:ADVANCED", SETTINGS), nav.keys())
        assertEquals(Route.Screen(SETTINGS), nav.top)

        // Real nested pages still restore, and unknown pages keep the old fallback.
        assertEquals(Route.Settings(SettingsPage.ADVANCED), Route.parse("settings.page:ADVANCED"))
        assertEquals(Route.Screen("settings.page:NOPE"), Route.parse("settings.page:NOPE"))
    }

    @Test
    fun emptyOrBlankRestoredStackFallsBackToMore() {
        // top/root on an empty stack would crash, and every recreation restoring the
        // same saved state would crash again.
        assertEquals(listOf(MORE), Nav(emptyList()).keys())
        assertEquals(listOf(MORE), Nav(listOf("", "  ")).keys())
        assertEquals(listOf(MORE, "attendance"), Nav(listOf("", MORE, "attendance")).keys())
    }

    @Test
    fun pushSameDetailBelowTopPopsBackButDifferentDetailPushes() {
        val detail = Route.Detail("attendance", "guide", "How the numbers work")
        val nav = Nav(listOf(MORE))
        nav.push(detail)
        nav.push(Route.Screen(SETTINGS))
        nav.push(Route.Detail("attendance", "other", "Other"))
        assertEquals(listOf(MORE, detail.key, SETTINGS, Route.Detail("attendance", "other", "Other").key), nav.keys())

        nav.push(detail)
        assertEquals(listOf(MORE, detail.key), nav.keys())
    }

    @Test
    fun detailKeyCannotBeForgedBySeparatorInFields() {
        // The old separator-joined key made these two Details share one key:
        // push dedup popped to the wrong screen and restore shifted the fields.
        val a = Route.Detail("a\u0000b", "c", "d")
        val b = Route.Detail("a", "b", "c\u0000d")
        assertNotEquals(a.key, b.key)
        assertEquals(a, Route.parse(a.key))
        assertEquals(b, Route.parse(b.key))
        // Legacy keys from older builds still restore; malformed lengths land on More.
        assertEquals(Route.Detail("attendance", "guide", "T"), Route.parse("detail:attendance\u0000guide\u0000T"))
        assertEquals(Route.Screen(MORE), Route.parse("detail2:2147483647:x"))
        assertEquals(Route.Screen(MORE), Route.parse("detail2:nope"))
        assertEquals(Route.Screen(MORE), Route.parse("detail2:1:a"))
    }

    @Test
    fun pushRefusesWhatParseRefuses() {
        val nav = Nav(listOf(MORE))
        nav.push(Route.FlowLog("  "))
        nav.push(Route.Detail("", "guide", "T"))
        assertEquals(listOf(MORE), nav.keys())
        nav.push(Route.Settings(SettingsPage.DEVELOPER))
        assertEquals(listOf(MORE, SETTINGS), nav.keys())
        assertEquals(Route.Screen(SETTINGS), nav.top)
        // MAIN is the hub itself, likewise never a nested page (parse agrees).
        val main = Nav(listOf(MORE))
        main.push(Route.Settings(SettingsPage.MAIN))
        assertEquals(Route.Screen(SETTINGS), main.top)
        // A padded Detail feature canonicalises like a padded Screen id, or
        // the in-session route and its restored key name different features.
        val padded = Nav(listOf(MORE))
        padded.push(Route.Detail(" attendance ", "guide", "T"))
        assertEquals(Route.Detail("attendance", "guide", "T"), padded.top)
    }

    @Test
    fun blankDetailItemIsRefusedEverywhere() {
        // A blank item reloads by an empty key and can never resolve.
        val nav = Nav(listOf(MORE))
        nav.push(Route.Detail("attendance", "", "T"))
        nav.push(Route.Detail("attendance", "  ", "T"))
        assertEquals(listOf(MORE), nav.keys())
        assertEquals(Route.Screen(MORE), Route.parse(Route.Detail("attendance", "", "T").key))
        assertEquals(Route.Screen(MORE), Route.parse("detail:attendance\u0000\u0000T"))
    }

    @Test
    fun pushCanonicalisesReservedScreenKeys() {
        // Screen("settings.tabs") rendered ComingSoon in-session but restored
        // as Tabs; the pushed route must be the restored route.
        val nav = Nav(listOf(MORE))
        nav.push(Route.Screen("settings.tabs"))
        assertEquals(Route.Tabs, nav.top)
        nav.push(Route.Screen("flow: attendance.refresh "))
        assertEquals(Route.FlowLog("attendance.refresh"), nav.top)
        nav.push(Route.Screen(" attendance "))
        assertEquals(Route.Screen("attendance"), nav.top)
        // The blank reserved forms parse to More; pushing them must not pop there.
        nav.push(Route.Screen("flow:"))
        nav.push(Route.Screen("detail:attendance"))
        assertEquals(Route.Screen("attendance"), nav.top)
        assertEquals(Route.Screen("attendance"), Route.parse(" attendance "))
    }

    @Test
    fun goTabRefusesReservedKeys() {
        val nav = Nav(listOf("attendance"))
        nav.goTab("settings.tabs")
        assertEquals(listOf(MORE), nav.keys())
        nav.goTab(" attendance ")
        assertEquals(listOf("attendance"), nav.keys())
        nav.goTab("flow:x")
        assertEquals(listOf(MORE), nav.keys())
        // ThemeStudio is a reserved key like Tabs: pushing its Screen form must
        // canonicalise to the studio (not a ComingSoon orphan that restores as
        // the studio), and it can never root a tab.
        val studio = Nav(listOf(MORE))
        studio.push(Route.Screen("settings.theme_studio"))
        assertEquals(Route.ThemeStudio, studio.top)
        assertEquals(Route.ThemeStudio, Route.parse(Route.ThemeStudio.key))
        studio.goTab("settings.theme_studio")
        assertEquals(listOf(MORE), studio.keys())
    }

    @Test
    fun leadingWhitespaceDetailKeysParseAsDetailNotScreenOrphan() {
        // Every other reserved prefix matched the trimmed key; detail matched the
        // raw key, so " detail2:..." was a ComingSoon Screen in-session whose saved
        // key restored as the Detail after process death. Title trailing spaces are
        // content and must survive.
        val detail = Route.Detail("attendance", "guide", "T ")
        assertEquals(detail, Route.parse(" " + detail.key))
        assertEquals(detail, Route.parse("\t" + detail.key))
        assertEquals(
            Route.Detail("attendance", "guide", "T"),
            Route.parse(" detail:attendance\u0000guide\u0000T"),
        )
        // Malformed detail behind leading whitespace is refused like the bare form,
        // not pushed/rooted as an orphan Screen.
        val nav = Nav(listOf(MORE))
        nav.push(Route.Screen(" detail2:bad"))
        assertEquals(listOf(MORE), nav.keys())
        nav.push(Route.Screen(" " + detail.key))
        assertEquals(detail, nav.top)
        nav.goTab(" " + detail.key)
        assertEquals(listOf(MORE), nav.keys())
        assertEquals(detail, Nav(listOf(MORE, " " + detail.key)).top)
    }

    @Test
    fun logKeyNeverCarriesDetailItemOrTitle() {
        // The shell logs/reports logKey: a Detail key embeds item+title (doc file
        // name, OD reason) and must not reach the shareable log or state dump.
        assertEquals("detail:docs", Route.Detail("docs", "doc-1", "Aadhaar scan.pdf").logKey)
        assertEquals("detail", Route.Detail("My Docs", "x", "y").logKey)
        assertEquals("attendance", Route.Screen("attendance").logKey)
        assertEquals("screen", Route.Screen("Some Personal Title").logKey)
        assertEquals("flow:sync.all", Route.FlowLog("sync.all").logKey)
        assertEquals("flow", Route.FlowLog("a b").logKey)
        assertEquals(Route.Tabs.key, Route.Tabs.logKey)
    }

    @Test
    fun stackViewCannotBeMutatedFromOutsideButStaysLive() {
        // stack handed out the snapshot MutableList itself: a cast could clear it
        // and crash top/root. The view must refuse mutation yet reflect pushes.
        val nav = Nav(listOf(MORE))
        val view = nav.stack
        assertFails { (view as MutableList<Route>).clear() }
        assertEquals(listOf(MORE), nav.keys())
        nav.push(Route.Screen("attendance"))
        assertEquals(listOf(MORE, "attendance"), view.map { it.key })
    }
}
