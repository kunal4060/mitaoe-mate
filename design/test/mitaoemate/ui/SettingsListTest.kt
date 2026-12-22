package mitaoemate.ui

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotEquals
import mitaoemate.core.CustomRow
import mitaoemate.core.RowItem
import mitaoemate.core.SettingRow
import mitaoemate.core.SettingsPage
import mitaoemate.core.SwitchKey

class SettingsListTest {
    private fun item(tag: String, detail: String = "") = RowItem(tag, null, tag, detail, null)

    @Test
    fun rowsAfterBlockStartAFreshGroup() {
        // A Block is a whole group: SettingsGroup renders only its custom row, so rows
        // grouped in after it would never be drawn. They must start a fresh group.
        val section = SettingRow.Section("Session", null, null)
        val before = SettingRow.Switch(item("settings.live_updates"), SwitchKey.LIVE_UPDATES, false, true, null)
        val block = SettingRow.Block(CustomRow.APPEARANCE)
        val after = SettingRow.Switch(item("settings.calculated_insights"), SwitchKey.CALCULATED_INSIGHTS, false, true, null)
        val link = SettingRow.Link(item("settings.account"), "account")
        val nextSection = SettingRow.Section(null, null, null)
        val last = SettingRow.Custom(CustomRow.SIGN_OUT)
        val rows = listOf(section, before, block, after, link, nextSection, last)

        assertEquals(
            listOf(listOf(section, before), listOf(block), listOf(after, link), listOf(nextSection, last)),
            rows.groups(),
        )
        // No row is lost or reordered by grouping, wherever Blocks sit.
        assertEquals(rows, rows.groups().flatten())
        val consecutive = listOf(block, SettingRow.Block(CustomRow.SIGN_OUT), after)
        assertEquals(consecutive, consecutive.groups().flatten())
        assertEquals(3, consecutive.groups().size)
    }

    @Test
    fun groupKeySurvivesConditionalRowInsertion() {
        // "On your lock screen": AllowLiveUpdates joins only while Live updates is on.
        // Re-keying here disposed the group and killed the LiveUpdateKinds animation.
        val liveOff = listOf(
            SettingRow.Section("On your lock screen", null, null),
            SettingRow.Switch(item("settings.live_updates"), SwitchKey.LIVE_UPDATES, false, true, null),
            SettingRow.Custom(CustomRow.LIVE_UPDATE_KINDS),
        )
        val liveOn = liveOff + SettingRow.Custom(CustomRow.ALLOW_LIVE_UPDATES)
        assertEquals(liveOff.groupKey(), liveOn.groupKey())

        // "Insights": AttendanceGuide joins only while Calculated insights is on.
        val insightsOff = listOf(
            SettingRow.Section("Insights", null, null),
            SettingRow.Switch(item("settings.calculated_insights"), SwitchKey.CALCULATED_INSIGHTS, false, true, null),
            SettingRow.Switch(item("settings.skip_advice"), SwitchKey.SHOW_SKIP_ADVICE, false, false, null),
        )
        val insightsOn = insightsOff + SettingRow.Custom(CustomRow.ATTENDANCE_GUIDE)
        assertEquals(insightsOff.groupKey(), insightsOn.groupKey())

        // Advanced (untitled): the Developer link joins only once developer mode is on.
        val advanced = listOf(
            SettingRow.Section(null, null, null),
            SettingRow.Link(item("settings.activity"), "activity.history"),
        )
        val advancedDev = advanced + SettingRow.Link(item("settings.developer"), "developer")
        assertEquals(advanced.groupKey(), advancedDev.groupKey())
    }

    @Test
    fun groupKeyIgnoresMutableRowState() {
        val before = listOf(
            SettingRow.Section("Refresh times", null, null),
            SettingRow.Switch(item("settings.live_updates", "off detail"), SwitchKey.LIVE_UPDATES, false, true, null),
        )
        val after = listOf(
            SettingRow.Section("Refresh times", null, "2 changed"),
            SettingRow.Switch(item("settings.live_updates", "on detail"), SwitchKey.LIVE_UPDATES, true, false, null),
        )
        assertEquals(before.groupKey(), after.groupKey())
    }

    @Test
    fun groupKeyDistinguishesUntitledSectionsByFirstRow() {
        // Main's three untitled sections share a head; only the first row tells them apart.
        val account = listOf(
            SettingRow.Section(null, null, null),
            SettingRow.Link(item("settings.account"), "account"),
        )
        val pages = listOf(
            SettingRow.Section(null, null, null),
            SettingRow.Page(item("settings.group.insights"), SettingsPage.INSIGHTS),
        )
        val advanced = listOf(
            SettingRow.Section(null, null, null),
            SettingRow.Page(item("settings.group.developer"), SettingsPage.DEVELOPER),
        )
        assertNotEquals(account.groupKey(), pages.groupKey())
        assertNotEquals(account.groupKey(), advanced.groupKey())
        assertNotEquals(pages.groupKey(), advanced.groupKey())

        // Same title, different first row; and blocks keyed by id alone.
        val titledA = listOf(SettingRow.Section("Session", null, null), SettingRow.Custom(CustomRow.SERVER))
        val titledB = listOf(SettingRow.Section("Session", null, null), SettingRow.Custom(CustomRow.SIGN_OUT))
        assertNotEquals(titledA.groupKey(), titledB.groupKey())
        assertNotEquals(
            listOf(SettingRow.Block(CustomRow.SIGN_OUT)).groupKey(),
            listOf(SettingRow.Block(CustomRow.APPEARANCE)).groupKey(),
        )
    }

    @Test
    fun rowKeyIgnoresMutableStateButDistinguishesRows() {
        // Rows are keyed inside their group by rowKey: toggling a switch must not
        // re-key (and dispose) its row, but a different row must never share the key
        // and inherit its remembered state when a conditional row joins mid-group.
        val off = SettingRow.Switch(item("settings.live_updates", "off detail"), SwitchKey.LIVE_UPDATES, false, true, null)
        val on = SettingRow.Switch(item("settings.live_updates", "on detail"), SwitchKey.LIVE_UPDATES, true, false, null)
        assertEquals(off.rowKey(), on.rowKey())
        assertNotEquals(
            off.rowKey(),
            SettingRow.Switch(item("settings.calculated_insights"), SwitchKey.CALCULATED_INSIGHTS, false, true, null).rowKey(),
        )
        // Same tag, different kind/target: still distinct rows.
        assertNotEquals(
            SettingRow.Link(item("settings.account"), "account").rowKey(),
            SettingRow.Link(item("settings.account"), "developer").rowKey(),
        )
        assertNotEquals(
            SettingRow.Custom(CustomRow.SERVER).rowKey(),
            SettingRow.Block(CustomRow.SERVER).rowKey(),
        )
    }

    @Test
    fun groupKeyCannotBeForgedByTitlesOrTags() {
        // Null title vs empty title, same first row: distinct groups, distinct keys.
        val row = SettingRow.Link(item("settings.account"), "account")
        assertNotEquals(
            listOf(SettingRow.Section(null, null, null), row).groupKey(),
            listOf(SettingRow.Section("", null, null), row).groupKey(),
        )
        // A tag containing ":<to>" must not forge another row's key.
        val forged = listOf(SettingRow.Link(item("a:account"), "x"))
        val plain = listOf(SettingRow.Link(item("a"), "account:x"))
        assertNotEquals(forged.groupKey(), plain.groupKey())
        // rowKey is also used directly to key rows inside a group, where
        // groupKey's length-prefixing cannot mask a forgery in rowKey itself.
        assertNotEquals(forged.single().rowKey(), plain.single().rowKey())
        assertNotEquals(
            SettingRow.Section(null, null, null).rowKey(),
            SettingRow.Section("", null, null).rowKey(),
        )
    }
}
