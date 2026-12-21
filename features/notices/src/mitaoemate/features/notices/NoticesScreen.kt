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
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Chevron
import mitaoemate.ui.ConnectedChoice
import mitaoemate.ui.EmptyView
import mitaoemate.ui.GroupItem
import mitaoemate.ui.ListGroup
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.LocalOpenDetail
import mitaoemate.ui.Space
import mitaoemate.ui.StatusChip
import mitaoemate.ui.Surface
import mitaoemate.ui.ThemeBadge
import mitaoemate.ui.heroCookie
import mitaoemate.ui.system.BadgeRole
import mitaoemate.ui.system.SurfaceRole
import mitaoemate.ui.tappable

private const val ALL = "All"
private const val UNREAD = "Unread"

/**
 * Notices (docs/SCREENS.md #19): unread hero, All/Unread/category filter, day-grouped
 * connected rows, detail route per notice. [notices] is mock until ERP sync lands.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun NoticesScreen(notices: List<Notice> = mockNotices) {
    val tones = AppTheme.tones
    val openDetail = LocalOpenDetail.current
    var filter by rememberSaveable { mutableStateOf(ALL) }
    val unreadCount = notices.count { NoticeReadState.isUnread(it) }
    val categories = notices.map { it.category }.distinct()
    val options = listOf(ALL, UNREAD) + categories
    val shown = when (filter) {
        ALL -> notices
        UNREAD -> notices.filter { NoticeReadState.isUnread(it) }
        else -> notices.filter { it.category == filter }
    }
    LazyColumn(
        Modifier.fillMaxSize().testTag("notices.list"),
        contentPadding = PaddingValues(bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg),
    ) {
        if (unreadCount > 0) item("notices.hero") {
            Surface(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp)
                    .tappable({ filter = UNREAD }, "Show unread notices", Role.Button)
                    .testTag("notices.hero"),
                padding = PaddingValues(horizontal = 16.dp, vertical = 14.dp),
                color = tones.accentTone.subtle,
                role = SurfaceRole.Card,
            ) {
                Row(
                    Modifier.fillMaxWidth().heroCookie(),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    ThemeBadge(BadgeRole.Hero, tones.accent, Modifier.size(44.dp)) {
                        Icon(Lucide.Megaphone, null, Modifier.size(20.dp), tint = tones.onAccent)
                    }
                    Column(Modifier.weight(1f)) {
                        Text(
                            if (unreadCount == 1) "1 new notice" else "$unreadCount new notices",
                            style = MaterialTheme.typography.titleMediumEmphasized,
                            color = MaterialTheme.colorScheme.onSurface,
                        )
                        Text(
                            "Tap to see only what's unread",
                            style = MaterialTheme.typography.bodyMedium,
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
                filter,
                onSelect = { filter = it },
                tag = "notices.filter",
                key = { it.lowercase() },
                label = { it },
                badge = { if (it == UNREAD) unreadCount else 0 },
                modifier = Modifier.padding(horizontal = 16.dp, vertical = Space.sm),
            )
        }
        if (unreadCount > 0) item("notices.mark_all") {
            ListGroup(null) {
                GroupItem(
                    "Mark all read",
                    "notices.mark_all",
                    Lucide.CheckCheck,
                    onClick = { NoticeReadState.markAllRead(notices) },
                )
            }
        }
        if (shown.isEmpty()) {
            item("notices.empty") {
                Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
                    EmptyView(
                        Lucide.Megaphone,
                        when (filter) {
                            UNREAD -> "You're all caught up"
                            ALL -> "No notices yet"
                            else -> "No $filter notices"
                        },
                        Modifier.testTag("notices.empty"),
                        message = if (filter == ALL) "College notices from ERP will appear here." else null,
                    )
                }
            }
        }
        shown.groupBy { it.group }.forEach { (group, dayNotices) ->
            item("notices.group.$group") {
                ListGroup(group) {
                    dayNotices.forEach { notice ->
                        val unread = NoticeReadState.isUnread(notice)
                        GroupItem(
                            notice.title,
                            "notices.item.${notice.id}",
                            Lucide.Megaphone,
                            supporting = "${notice.source} · ${notice.date}",
                            onClick = { openDetail.open(notice.id, notice.title) },
                            highlight = unread,
                            trailing = {
                                Column(horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                    if (unread) StatusChip("New", tones.accentTone)
                                    notice.attachment?.let { StatusChip("PDF", tones.lab, icon = Lucide.Paperclip) }
                                    if (!unread && notice.attachment == null) Chevron()
                                }
                            },
                        )
                    }
                }
            }
        }
        item("notices.footer") {
            Text(
                "Demo data — ERP sync isn't wired yet, so these notices are fictional.",
                Modifier.padding(horizontal = 32.dp, vertical = Space.sm).testTag("notices.footer"),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

/** One notice: body paragraphs as printed, attachment row, mark-read on open. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun NoticeDetailScreen(item: String, notices: List<Notice> = mockNotices) {
    val tones = AppTheme.tones
    val notice = notices.firstOrNull { it.id == item }
    if (notice == null) {
        Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
            EmptyView(Lucide.Megaphone, "Notice not found", Modifier.testTag("notices.detail.empty"))
        }
        return
    }
    LaunchedEffect(notice.id) { NoticeReadState.markRead(notice.id) }
    LazyColumn(
        Modifier.fillMaxSize().testTag("notices.detail"),
        contentPadding = PaddingValues(bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg),
    ) {
        item("notices.detail.hero") {
            Surface(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
                padding = PaddingValues(horizontal = 16.dp, vertical = 14.dp),
                color = tones.accentTone.subtle,
                role = SurfaceRole.Card,
            ) {
                Row(
                    Modifier.fillMaxWidth().heroCookie(),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    ThemeBadge(BadgeRole.Hero, tones.accent, Modifier.size(44.dp)) {
                        Icon(Lucide.Megaphone, null, Modifier.size(20.dp), tint = tones.onAccent)
                    }
                    Column(Modifier.weight(1f)) {
                        Text(
                            notice.title,
                            style = MaterialTheme.typography.titleMediumEmphasized,
                            color = MaterialTheme.colorScheme.onSurface,
                        )
                        Text(
                            "${notice.source} · ${notice.date}",
                            style = MaterialTheme.typography.bodyMedium,
                            color = tones.accentTone.onSubtle,
                        )
                    }
                    StatusChip(notice.category, tones.accentTone)
                }
            }
        }
        item("notices.detail.body") {
            ListGroup(null) {
                notice.body.forEachIndexed { index, paragraph ->
                    GroupItem(paragraph, "notices.detail.body.$index")
                }
            }
        }
        notice.attachment?.let { attachment ->
            item("notices.detail.attachment") {
                ListGroup(
                    "Attachment",
                    footer = "Attachments open in Docs once ERP sync lands; nothing is downloaded in demo data.",
                ) {
                    GroupItem(
                        attachment,
                        "notices.detail.attachment",
                        Lucide.FileText,
                        supporting = "PDF from ${notice.source}",
                        enabled = false,
                        trailing = { StatusChip("PDF", tones.lab, icon = Lucide.Paperclip) },
                    )
                }
            }
        }
    }
}
