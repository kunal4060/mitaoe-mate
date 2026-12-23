package mitaoemate.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.BellRing
import com.composables.icons.lucide.Bug
import com.composables.icons.lucide.CalendarCheck
import com.composables.icons.lucide.CalendarMinus
import com.composables.icons.lucide.CalendarRange
import com.composables.icons.lucide.CalendarX
import com.composables.icons.lucide.CircleMinus
import com.composables.icons.lucide.CircleUser
import com.composables.icons.lucide.ClipboardList
import com.composables.icons.lucide.Cookie
import com.composables.icons.lucide.Database
import com.composables.icons.lucide.Download
import com.composables.icons.lucide.FlaskConical
import com.composables.icons.lucide.History
import com.composables.icons.lucide.KeySquare
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Palette
import com.composables.icons.lucide.Radio
import com.composables.icons.lucide.RefreshCcw
import com.composables.icons.lucide.RefreshCw
import com.composables.icons.lucide.RotateCw
import com.composables.icons.lucide.Scan
import com.composables.icons.lucide.Sparkles
import com.composables.icons.lucide.Trash
import com.composables.icons.lucide.Unplug
import com.composables.icons.lucide.Wrench
import com.composables.icons.lucide.Zap
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import mitaoemate.core.CustomRow
import mitaoemate.core.RowTone
import mitaoemate.core.SettingAction
import mitaoemate.core.SettingChange
import mitaoemate.core.SettingConfirm
import mitaoemate.core.SettingIcon
import mitaoemate.core.SettingRow
import mitaoemate.core.SwitchKey
import mitaoemate.data.AppScope
import mitaoemate.data.Settings
import mitaoemate.observability.Log

fun List<SettingRow>.groups(): List<List<SettingRow>> = fold(mutableListOf<MutableList<SettingRow>>()) { groups, row ->
    // A Block is a whole group on its own ([SettingsGroup] renders only its custom row), so
    // the row after one starts a fresh group instead of joining the Block's — where it
    // would be silently dropped. Rust currently always follows a Block with a Section,
    // another Block or the end of the page, but nothing enforces that.
    val afterBlock = groups.lastOrNull()?.firstOrNull() is SettingRow.Block
    if (groups.isEmpty() || afterBlock || row is SettingRow.Section || row is SettingRow.Block) groups.add(mutableListOf(row)) else groups.last().add(row)
    groups
}

/**
 * Stable `LazyColumn` key for one [groups] entry: the head (section title or block id) plus
 * the first row's identity (tag and switch/tunable/action/page/custom id) — enough to tell
 * groups apart (Main's three untitled sections differ only by their first row) so a group's
 * remembered state (pending confirm, number editor, custom rows) follows the group when
 * groups are inserted, removed or reordered instead of staying with its old position.
 * Later rows are deliberately excluded: a conditional row joining or leaving the group —
 * AllowLiveUpdates under the Live updates switch, AttendanceGuide under Calculated
 * insights, the Developer link in Advanced — must not re-key (and dispose) the whole group,
 * which killed the LiveUpdateKinds unfold/fold animation and made its cards pop. Mutable
 * row state — switch on/enabled, number value, detail text, the section's count note — is
 * likewise excluded, so toggling or editing a row never re-keys its own group either.
 */
fun List<SettingRow>.groupKey(): String {
    val head = firstOrNull() ?: return "empty"
    val keyed = if (head is SettingRow.Section) listOfNotNull(head, getOrNull(1)) else listOf(head)
    // Length-prefix each part: a title/tag containing "|" must not forge another group's key.
    return keyed.joinToString(separator = "|") { row ->
        val part = row.rowKey()
        "${part.length}:$part"
    }
}

/**
 * Collision-proof lazy-list keys from a base identity that may repeat: every
 * key carries its occurrence (`base#0`, `base#1`, …), including the first.
 * Omitting the first suffix is not enough — `A, A, A#1` then keys as
 * `A, A#1, A#1` and the duplicate crashes the list. With the suffix always
 * present, stripping the trailing `#<digits>` recovers the base, so two
 * different bases can never produce the same key.
 */
fun <T> List<T>.occurrenceKeys(base: (T) -> String): List<String> {
    val seen = mutableMapOf<String, Int>()
    return map { item ->
        val identity = base(item)
        val occurrence = seen[identity] ?: 0
        seen[identity] = occurrence + 1
        "$identity#$occurrence"
    }
}

/**
 * [groups] paired with their LazyColumn key. [groupKey] alone can repeat if
 * Rust ever emits two sections with the same head and first row, and a
 * duplicate LazyColumn key crashes composition; [occurrenceKeys] tells the
 * repeats apart. Shared by Settings and Developer so neither can drift back
 * to keying on [groupKey] alone.
 */
fun List<List<SettingRow>>.keyedGroups(): List<Pair<String, List<SettingRow>>> =
    occurrenceKeys { it.groupKey() }.zip(this)

/**
 * Stable identity of one row, ignoring its mutable state (switch on/enabled, number
 * value, detail text): the kind plus its tag and switch/tunable/action/page/custom id.
 * Used for [groupKey] and to key each row inside its group, so a conditional row
 * joining or leaving mid-group cannot shift a following row's remembered state
 * (custom-row unfold state, icon/switch animations) onto its neighbour.
 */
internal fun SettingRow.rowKey(): String {
    // Length-prefix the tag, and mark a null title apart from an empty one:
    // a tag/title containing ":" (or a null title read as "") must not forge
    // another row's key.
    fun tagged(kind: String, tag: String, rest: Any) = "$kind:${tag.length}:$tag:$rest"
    return when (this) {
        is SettingRow.Section -> title?.let { "section:value:$it" } ?: "section:null"
        is SettingRow.Block -> "block:$id"
        is SettingRow.Custom -> "custom:$id"
        is SettingRow.Switch -> tagged("switch", item.tag, key)
        is SettingRow.Number -> tagged("number", item.tag, key)
        is SettingRow.Link -> tagged("link", item.tag, to)
        is SettingRow.Page -> tagged("page", item.tag, page)
        is SettingRow.Action -> tagged("action", item.tag, action)
    }
}

private val savingKeys = mutableSetOf<SwitchKey>()

private class Pending(val confirm: SettingConfirm, val tag: String, val run: () -> Unit)

/**
 * One group of Rust's rows ([groups]) with the look of [ListGroup] and [GroupItem]: [custom] draws
 * Custom and Block rows, a switch saves to [Settings] (awaited) and only then runs [onSwitch] (the
 * platform's side effects), an Action runs [onAction] once confirmed, a Link pushes its screen, a
 * Number edits in a dialog, a Page opens that settings page.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun SettingsGroup(
    group: List<SettingRow>,
    custom: @Composable (CustomRow) -> Unit,
    onSwitch: (SwitchKey, Boolean) -> Unit = { _, _ -> },
    onAction: (SettingAction) -> Unit = {},
) {
    val nav = LocalNav.current
    val haptics = rememberHaptics()
    var pending by remember { mutableStateOf<Pending?>(null) }
    var editing by remember { mutableStateOf<SettingRow.Number?>(null) }
    // Switch writes land asynchronously and row.on only flips once they do, so a
    // second tap in between re-saved the same value and re-ran onSwitch's side
    // effects (re-posting/re-arming Live updates). One write per key at a time.
    // File-level, not remembered: leaving and re-entering Settings mid-write gave the
    // new composition an empty set, so a second tap re-saved and re-ran onSwitch while
    // the first write was still in flight on AppScope.
    val saving = savingKeys
    fun save(key: SwitchKey, on: Boolean) {
        if (key in saving) return
        saving.add(key)
        haptics.toggle(on)
        // Await the write before the side effects (CalendarSync/ClassMode's pattern):
        // Settings.set is fire-and-forget on a queued writer, so onSwitch could read the
        // pre-toggle value — turning Live updates off re-posted and re-armed it instead of
        // cancelling, and turning it on could refresh before the setting landed. On
        // AppScope, not the screen scope, so leaving Settings can't cancel the queued
        // write or the side effect the old fire-and-forget set would have outlived.
        AppScope.launch {
            try {
                if (!Settings.apply(SettingChange.Switch(key, on))) {
                    // The setting still holds the old value and the switch shows it: don't run
                // the side effects as if the toggle landed.
                    Log.warn("ui.settings", "switch write failed: setting unchanged", fields = mapOf("key" to key.name.lowercase(), "on" to "$on"))
                    return@launch
                }
                Log.info("ui.settings", "switch", fields = mapOf("key" to key.name.lowercase(), "on" to "$on"))
                onSwitch(key, on)
            } finally {
                saving.remove(key)
            }
        }
    }
    fun ask(confirm: SettingConfirm?, tag: String, run: () -> Unit) {
        if (confirm != null) pending = Pending(confirm, tag, run) else run()
    }

    @Composable
    fun Item(row: SettingRow) {
        when (row) {
            is SettingRow.Section, is SettingRow.Block -> Unit
            is SettingRow.Custom -> custom(row.id)
            is SettingRow.Switch -> {
                val i = row.item
                val toggle = { on: Boolean -> if (on) ask(row.confirm, i.tag) { save(row.key, true) } else save(row.key, false) }
                GroupItem(
                    i.label, i.tag, i.icon?.vector, i.detail,
                    enabled = row.enabled,
                    onClick = if (row.enabled) ({ toggle(!row.on) }) else null,
                    trailing = { ItemSwitch(row.on, toggle, enabled = row.enabled, label = i.label) },
                    on = row.on,
                    tone = i.tone?.tone,
                )
            }
            is SettingRow.Link -> GroupItem(
                row.item.label, row.item.tag, row.item.icon?.vector, row.item.detail,
                onClick = { nav.push(Route.Screen(row.to)) },
                trailing = { Chevron() },
                tone = row.item.tone?.tone,
            )
            is SettingRow.Page -> GroupItem(
                row.item.label, row.item.tag, row.item.icon?.vector, row.item.detail,
                onClick = { nav.push(Route.Settings(row.page)) },
                trailing = { Chevron() },
                tone = row.item.tone?.tone,
            )
            is SettingRow.Action -> GroupItem(
                row.item.label, row.item.tag, row.item.icon?.vector, row.item.detail,
                enabled = row.enabled,
                onClick = { ask(row.confirm, row.item.tag) { onAction(row.action) } },
                tone = row.item.tone?.tone,
                iconShape = if (row.helper) MaterialShapes.Cookie7Sided.toShape() else null,
            )
            is SettingRow.Number -> NumberRow(row) { editing = row }
        }
    }

    when (val head = group.firstOrNull()) {
        null -> Unit // an empty group renders nothing, not a first() crash
        is SettingRow.Block -> custom(head.id)
        // A section whose rows were all filtered out (or never emitted) is a stray
        // heading over an empty card — or, untitled, a blank padded gap. Render
        // nothing; a pending confirm/edit dialog below still shows.
        is SettingRow.Section -> if (group.size > 1) {
            ListGroup(head.title, footer = head.footer, titleEnd = head.note) {
                // Occurrence keys, not rowKey alone: Rust emitting one row
                // identity twice in a group would otherwise hand key() a
                // duplicate and crash the group.
                val rowKeys = group.occurrenceKeys { it.rowKey() }
                group.drop(1).forEachIndexed { i, row -> key(rowKeys[i + 1]) { Item(row) } }
            }
        }
        // Rows before any Section (or after a Block) still get the group card and
        // padding; bare, they sat edge-to-edge and transparent unlike every
        // sectioned group around them.
        else -> ListGroup(null) {
            val rowKeys = group.occurrenceKeys { it.rowKey() }
            group.forEachIndexed { i, row -> key(rowKeys[i]) { Item(row) } }
        }
    }
    pending?.let { ConfirmDialog(it) { pending = null } }
    editing?.let { n ->
        TextDialog(
            n.item.label,
            n.note,
            "${n.value}",
            number = true,
            check = { it.toIntOrNull()?.let { v -> v in n.min..n.max } == true },
            onDismiss = { editing = null },
            onDefault = { setTunable(n, null) },
        // Re-validate here, not just in check: check only disables Save, and a
        // semantics click on the disabled button (ConfirmDialog's case) would
        // reach toInt() with non-numeric text and crash, or write a value
        // outside min..max that Rust then has to reject.
        ) { it.toIntOrNull()?.takeIf { v -> v in n.min..n.max }?.let { v -> setTunable(n, v) } }
    }
}

private fun setTunable(n: SettingRow.Number, value: Int?) {
    // Awaited like the switch write: fire-and-forget set() logged success even
    // when the store never loaded or Rust rejected the value.
    AppScope.launch {
        if (!Settings.apply(SettingChange.Tunable(n.key, value))) {
            Log.warn("ui.settings", "tunable write failed: setting unchanged", fields = mapOf("key" to n.key.name.lowercase()))
            return@launch
        }
        Log.info("ui.settings", if (value == null) "tunable default" else "tunable set", fields = mapOf("key" to n.key.name.lowercase()))
    }
}

@Composable
private fun NumberRow(row: SettingRow.Number, onClick: () -> Unit) {
    val changed = row.defaultShown != null
    val scheme = MaterialTheme.colorScheme
    GroupItem(
        row.item.label,
        row.item.tag,
        supporting = row.item.detail,
        onClick = onClick,
        lead = {
            Box(
                Modifier.size(64.dp, 40.dp).background(if (changed) scheme.primary else scheme.secondaryContainer, RoundedCornerShape(14.dp)).padding(horizontal = 4.dp),
                Alignment.Center,
            ) {
                Text(row.shown, style = MaterialTheme.typography.labelMedium.nums(), color = if (changed) scheme.onPrimary else scheme.onSecondaryContainer, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        },
        below = row.defaultShown?.let { { StatusChip(it, neutralTone, Modifier.padding(top = 6.dp)) } },
    )
}

@Composable
private fun ConfirmDialog(p: Pending, onDismiss: () -> Unit) {
    val c = p.confirm
    // waitS is a u32: toInt() wraps past 2^31 to a negative that would enable
    // Accept at once. Clamp to a sane wait instead.
    var left by remember(p) { mutableIntStateOf(c.waitS.toLong().coerceIn(0L, 3600L).toInt()) }
    var ran by remember(p) { mutableStateOf(false) }
    LaunchedEffect(p) {
        while (left > 0) {
            delay(1_000L)
            left--
        }
    }
    AppDialog(
        onDismiss,
        c.title,
        if (left > 0) "${c.accept} ($left)" else c.accept,
        {
            // A double-tap before the dismiss recomposes must not run a
            // confirmed (often destructive) action twice. The wait is re-checked
            // here too: confirmEnabled only disables the button, and a semantics
            // click on a disabled node must not skip the reading wait.
            if (!ran && left == 0) {
                ran = true
                onDismiss()
                p.run()
            }
        },
        icon = c.icon.vector,
        danger = c.danger,
        confirmEnabled = left == 0,
        confirmTag = "${p.tag}.accept",
        dismissTag = "${p.tag}.cancel",
    ) { Text(c.body) }
}

private val RowTone.tone: Tone
    @Composable get() = when (this) {
        RowTone.WARNING -> AppTheme.tones.warning
        RowTone.DANGER -> AppTheme.tones.danger
    }

private val SettingIcon.vector: ImageVector
    get() = when (this) {
        SettingIcon.BELL_RING -> Lucide.BellRing
        SettingIcon.CALENDAR_CHECK -> Lucide.CalendarCheck
        SettingIcon.CALENDAR_MINUS -> Lucide.CalendarMinus
        SettingIcon.CALENDAR_RANGE -> Lucide.CalendarRange
        SettingIcon.CALENDAR_X -> Lucide.CalendarX
        SettingIcon.CIRCLE_MINUS -> Lucide.CircleMinus
        SettingIcon.CIRCLE_USER -> Lucide.CircleUser
        SettingIcon.CLIPBOARD_LIST -> Lucide.ClipboardList
        SettingIcon.COOKIE -> Lucide.Cookie
        SettingIcon.DATABASE -> Lucide.Database
        SettingIcon.DOWNLOAD -> Lucide.Download
        SettingIcon.FLASK_CONICAL -> Lucide.FlaskConical
        SettingIcon.HISTORY -> Lucide.History.autoMirrored()
        SettingIcon.KEY_SQUARE -> Lucide.KeySquare
        SettingIcon.BUG -> Lucide.Bug
        SettingIcon.PALETTE -> Lucide.Palette
        SettingIcon.RADIO -> Lucide.Radio
        SettingIcon.REFRESH_CCW -> Lucide.RefreshCcw
        SettingIcon.REFRESH_CW -> Lucide.RefreshCw
        SettingIcon.ROTATE_CW -> Lucide.RotateCw
        SettingIcon.SCAN -> Lucide.Scan
        SettingIcon.SPARKLES -> Lucide.Sparkles
        SettingIcon.TRASH -> Lucide.Trash
        SettingIcon.UNPLUG -> Lucide.Unplug
        SettingIcon.WRENCH -> Lucide.Wrench
        SettingIcon.ZAP -> Lucide.Zap
    }
