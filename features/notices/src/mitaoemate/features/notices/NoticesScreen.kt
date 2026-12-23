package mitaoemate.features.notices

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.CheckCheck
import com.composables.icons.lucide.FileText
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Megaphone
import com.composables.icons.lucide.Paperclip
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.username
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Chevron
import mitaoemate.ui.ConnectedChoice
import mitaoemate.ui.EmptyView
import mitaoemate.ui.GroupItem
import mitaoemate.ui.GroupSegment
import mitaoemate.ui.ListGroup
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.LocalOpenDetail
import mitaoemate.ui.LocalUser
import mitaoemate.ui.Space
import mitaoemate.ui.StatusChip
import mitaoemate.ui.Surface
import mitaoemate.ui.ThemeBadge
import mitaoemate.ui.UpdatedFooter
import mitaoemate.ui.heroCookie
import mitaoemate.ui.system.BadgeRole
import mitaoemate.ui.system.SurfaceRole
import mitaoemate.ui.tappable

private const val ALL = "All"
private const val UNREAD = "Unread"

/**
 * Notices (docs/SCREENS.md #19): unread hero, All/Unread/category filter, day-grouped
 * connected rows, detail route per notice. [notices] comes from NoticesPage: the
 * bridge record over the page watch for a real account, the labelled demo bundle
 * only on the explicit demo account. Demo notices are gated to the demo account
 * and labelled at the top when shown. [notices] has no default on purpose: a
 * caller that forgets it must fail to compile, never silently show the
 * fictional demo bundle without the demo-account gate.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun NoticesScreen(notices: List<Notice>) {
    val tones = AppTheme.tones
    val openDetail = LocalOpenDetail.current
    val account = AppStore.view.account.username
    // Keyed by account (as OD's filter is): an Unread/category filter
    // picked on one account must not greet the next account as an
    // unexplained empty or partial list. The stale-category guard
    // below still covers a category vanishing within one account.
    var filter by rememberSaveable(account) { mutableStateOf(ALL) }
    val visible = notices.visibleNotices(isDemoAccount(AppStore.view.account.demo, account, LocalUser.current))
    val showingDemo = visible.any { it.isDemo }
    val gatedDemo = visible.isEmpty() && notices.any { it.isDemo }
    val unreadCount = visible.count { NoticeReadState.isUnread(account, it) }
    val options = noticeFilterOptions(visible, ALL, UNREAD)
    // Switching accounts can strand a saved category filter: e.g. "Exams" picked on the
    // demo account, then a real account whose visible notices have no such category
    // (none at all while demo notices are gated). The stale value matches no chip and
    // no notice, so the list empties under a filter the user cannot see or clear, and
    // the empty state misses the gated explanation below. Ignore it for display, and
    // drop it once the notice list is known non-empty (not while it is still empty).
    val activeFilter = if (filter in options) filter else ALL
    LaunchedEffect(notices.isEmpty(), options, filter) {
        if (notices.isNotEmpty() && filter !in options) filter = ALL
    }
    val shown = when (activeFilter) {
        ALL -> visible
        UNREAD -> visible.filter { NoticeReadState.isUnread(account, it) }
        else -> visible.filter { it.inCategory(activeFilter) }
    }
    Column(Modifier.fillMaxSize()) {
        // Above the list, not its first item: the label must stay
        // visible however far the fictional notices are scrolled
        // (docs/SCREENS-DATA-AUDIT.md L6).
        if (showingDemo) {
            DemoDataLabel(Modifier.padding(start = Space.lg, end = Space.lg, top = Space.xs, bottom = Space.xs))
        }
        LazyColumn(
            Modifier.fillMaxSize().testTag("notices.list"),
            contentPadding = PaddingValues(
                bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg,
            ),
        ) {
            if (unreadCount > 0) item("notices.hero") {
                Surface(
                    modifier = Modifier.fillMaxWidth().animateItem().padding(horizontal = Space.lg, vertical = Space.sm)
                        .tappable({ filter = UNREAD }, "Show unread notices", Role.Button)
                        .testTag("notices.hero"),
                    padding = PaddingValues(horizontal = Space.lg, vertical = 14.dp),
                    color = tones.accentTone.subtle,
                    role = SurfaceRole.Card,
                    // Hero radius (DESIGN-AUDIT §4.4): extraLarge 24dp,
                    // not Surface's default large (16dp) card shape.
                    shape = AppTheme.shapes.extraLarge,
                ) {
                    Row(
                        Modifier.fillMaxWidth().heroCookie(),
                        horizontalArrangement = Arrangement.spacedBy(Space.md),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        ThemeBadge(BadgeRole.Hero, tones.accent, Modifier.size(54.dp)) {
                            Icon(Lucide.Megaphone, null, Modifier.size(24.dp), tint = tones.onAccent)
                        }
                        Column(Modifier.weight(1f)) {
                            Text(
                                if (unreadCount == 1) "1 new notice" else "$unreadCount new notices",
                                style = MaterialTheme.typography.titleLargeEmphasized,
                                color = MaterialTheme.colorScheme.onSurface,
                            )
                            Text(
                                "Tap to see only what's unread",
                                style = MaterialTheme.typography.bodySmall,
                                color = tones.accentTone.onSubtle,
                            )
                        }
                        Chevron()
                    }
                }
            }
            item("notices.filter") {
                ConnectedChoice(
                    options,
                    activeFilter,
                    onSelect = { filter = it },
                    tag = "notices.filter",
                    key = { it.lowercase() },
                    label = { it },
                    badge = { if (it == UNREAD) unreadCount else 0 },
                    modifier = Modifier.animateItem().padding(horizontal = Space.lg, vertical = Space.sm),
                )
            }
            // Only when the shown filter actually has unread notices to clear.
            if (shown.any { NoticeReadState.isUnread(account, it) }) item("notices.mark_all") {
                ListGroup(null, modifier = Modifier.animateItem()) {
                    GroupItem(
                        // Scoped to the active filter: marking from the Exams
                        // filter must not silently clear unread Fees notices
                        // the user is not looking at.
                        if (activeFilter == ALL || activeFilter == UNREAD) {
                            "Mark all read"
                        } else {
                            "Mark $activeFilter read"
                        },
                        "notices.mark_all",
                        Lucide.CheckCheck,
                        onClick = { NoticeReadState.markAllRead(account, shown) },
                    )
                }
            }
            if (shown.isEmpty()) {
                item("notices.empty") {
                    Column(Modifier.fillMaxWidth().animateItem(), horizontalAlignment = Alignment.CenterHorizontally) {
                        EmptyView(
                            Lucide.Megaphone,
                            when {
                                gatedDemo -> "No notices for this account"
                                activeFilter == UNREAD -> "You're all caught up"
                                activeFilter == ALL -> "No notices yet"
                                else -> "No $activeFilter notices"
                            },
                            Modifier.testTag("notices.empty"),
                            message = when {
                                gatedDemo ->
                                    "There are no real notices to show for this account. " +
                                        "Demo notices only appear on the demo account."
                                activeFilter == ALL -> "College notices from ERP will appear here."
                                else -> null
                            },
                        )
                    }
                }
            }
            noticeGroups(shown).forEach { (group, dayNotices) ->
                // Keyed by the block's first notice, not the label: the same
                // label can head two blocks (see noticeGroups), and duplicate
                // LazyColumn keys crash the list.
                item("notices.group.${dayNotices.first().id}") {
                    ListGroup(group, modifier = Modifier.animateItem()) {
                        dayNotices.forEach { notice ->
                            val unread = NoticeReadState.isUnread(account, notice)
                            GroupItem(
                                notice.displayTitle(),
                                "notices.item.${notice.id}",
                                Lucide.Megaphone,
                                supporting = noticeMeta(notice.source, notice.date),
                                onClick = { openDetail.open(notice.id, notice.displayTitle()) },
                                highlight = unread,
                                trailing = {
                                    Column(horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(Space.xs)) {
                                        if (unread) StatusChip("New", tones.accentTone)
                                        val attachment = notice.attachment?.takeIf { it.isNotBlank() }
                                        attachment?.let {
                                            StatusChip(attachmentChipLabel(it), tones.lab, icon = Lucide.Paperclip)
                                        }
                                        if (!unread && attachment == null) Chevron()
                                    }
                                },
                            )
                        }
                    }
                }
            }
            // PageScaffold supplies LocalUpdated on the real path; the demo
            // bundle has none, so this stays invisible there (no fake age).
            item("updated") { UpdatedFooter(Modifier.animateItem()) }
        }
    }
}

/**
 * One notice: body paragraphs as printed, attachment row, mark-read on open.
 * [notices] has no default on purpose (see [NoticesScreen]): the caller must
 * pass the gated demo bundle or the real record explicitly.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun NoticeDetailScreen(item: String, notices: List<Notice>) {
    val tones = AppTheme.tones
    val account = AppStore.view.account.username
    val notice = notices.visibleNotices(isDemoAccount(AppStore.view.account.demo, account, LocalUser.current)).firstOrNull { it.id == item }
    if (notice == null) {
        val gatedDemo = notices.isGatedDemoNotice(item)
        Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
            EmptyView(
                Lucide.Megaphone,
                if (gatedDemo) "Notice not available" else "Notice not found",
                Modifier.testTag("notices.detail.empty"),
                message = if (gatedDemo) {
                    "Demo notices only appear on the demo account."
                } else {
                    null
                },
            )
        }
        return
    }
    // Keyed on account too: switching accounts with this detail open marks it read
    // for the new account only, never carrying the old account's read state over.
    // Only an unread notice seeds read state: marking an already-read
    // notice's id would suppress a later unread notice reusing that id.
    LaunchedEffect(account, notice.id, notice.unread) {
        if (notice.unread) NoticeReadState.markRead(account, notice.id)
    }
    Column(Modifier.fillMaxSize()) {
        if (notice.isDemo) {
            DemoDataLabel(Modifier.padding(start = Space.lg, end = Space.lg, top = Space.xs, bottom = Space.xs))
        }
        LazyColumn(
            Modifier.fillMaxSize().testTag("notices.detail"),
            contentPadding = PaddingValues(
                bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg,
            ),
        ) {
            item("notices.detail.hero") {
                Surface(
                    modifier = Modifier.fillMaxWidth().animateItem().padding(horizontal = Space.lg, vertical = Space.sm),
                    padding = PaddingValues(horizontal = Space.lg, vertical = 14.dp),
                    color = tones.accentTone.subtle,
                    role = SurfaceRole.Card,
                    // Same hero radius as the list hero (§4.4): extraLarge 24dp.
                    shape = AppTheme.shapes.extraLarge,
                ) {
                    Row(
                        Modifier.fillMaxWidth().heroCookie(),
                        horizontalArrangement = Arrangement.spacedBy(Space.md),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        ThemeBadge(BadgeRole.Hero, tones.accent, Modifier.size(44.dp)) {
                            Icon(Lucide.Megaphone, null, Modifier.size(20.dp), tint = tones.onAccent)
                        }
                        Column(Modifier.weight(1f)) {
                            Text(
                                notice.displayTitle(),
                                style = MaterialTheme.typography.titleMediumEmphasized,
                                color = MaterialTheme.colorScheme.onSurface,
                            )
                            noticeMeta(notice.source, notice.date)?.let { meta ->
                                Text(
                                    meta,
                                    style = MaterialTheme.typography.bodySmall,
                                    color = tones.accentTone.onSubtle,
                                )
                            }
                            notice.expiresOn?.trim()?.takeIf { it.isNotEmpty() }?.let { expires ->
                                Text(
                                    "Expires $expires",
                                    style = MaterialTheme.typography.bodySmall,
                                    color = tones.accentTone.onSubtle,
                                )
                            }
                        }
                        notice.category?.let { normalizeNoticeCategory(it) }
                            ?.takeIf { it.isNotEmpty() }?.let { category ->
                                StatusChip(category, tones.accentTone)
                            }
                    }
                }
            }
            item("notices.detail.body") {
                ListGroup(null, modifier = Modifier.animateItem()) {
                    // Not GroupItem: its headline caps at 2 lines with ellipsis, which
                    // truncates notice paragraphs. GroupSegment keeps the segmented
                    // card look while the Text wraps to the paragraph's full length.
                    val paragraphs = notice.body.map { it.trim() }.filter { it.isNotEmpty() }
                    if (paragraphs.isEmpty()) {
                        GroupSegment {
                            Text(
                                "No body text was printed for this notice in ERP.",
                                Modifier.testTag("notices.detail.body.empty"),
                                style = MaterialTheme.typography.bodyLarge,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                    paragraphs.forEachIndexed { index, paragraph ->
                        GroupSegment {
                            Text(
                                paragraph,
                                Modifier.testTag("notices.detail.body.$index"),
                                style = MaterialTheme.typography.bodyLarge,
                                color = MaterialTheme.colorScheme.onSurface,
                            )
                        }
                    }
                }
            }
            notice.attachment?.takeIf { it.isNotBlank() }?.let { attachment ->
                item("notices.detail.attachment") {
                    ListGroup(
                        "Attachment",
                        modifier = Modifier.animateItem(),
                        footer = if (notice.isDemo) {
                            "Nothing is downloaded in demo data."
                        } else {
                            // The row is disabled: do not promise Docs until
                            // attachment download is actually wired.
                            "Attachment download isn't wired yet — open it in ERP for now."
                        },
                    ) {
                        GroupItem(
                            attachment,
                            "notices.detail.attachment",
                            Lucide.FileText,
                            supporting = listOf(
                                attachmentChipLabel(attachment),
                                notice.source?.trim()?.takeIf { it.isNotEmpty() }?.let { "from $it" },
                            ).filterNotNull().joinToString(" "),
                            enabled = false,
                            trailing = {
                                StatusChip(attachmentChipLabel(attachment), tones.lab, icon = Lucide.Paperclip)
                            },
                        )
                    }
                }
            }
            item("updated") { UpdatedFooter(Modifier.animateItem()) }
        }
    }
}
