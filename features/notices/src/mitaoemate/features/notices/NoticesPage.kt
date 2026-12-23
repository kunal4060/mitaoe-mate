package mitaoemate.features.notices

import androidx.compose.runtime.Composable
import mitaoemate.core.ErpNotices
import mitaoemate.core.PageId
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.rememberPage
import mitaoemate.data.username
import mitaoemate.ui.LocalUser
import mitaoemate.ui.PageScaffold

/**
 * Notices data source: the bridge record over the page watch
 * (`rememberPage<ErpNotices>` → Rust watch row → bridge cache
 * envelope), through the same adapter the demo bundle uses.
 * Fictional demo notices appear only on the explicit demo account
 * (identity first, as the shell judges it — the account can name
 * DEMO2026 before its standing flips, and any real identity named
 * anywhere wins over a stale Demo standing); a real account with no
 * cached envelope yet gets the watch's honest Loading/Failed state,
 * never demo data.
 */
@Composable
fun NoticesPage() {
    if (isDemoAccount()) {
        NoticesScreen(demoNotices)
        return
    }
    val page = rememberPage<ErpNotices>(PageId.NOTICES)
    PageScaffold(
        page.state,
        { page.refresh("pull") },
        // NoticesScreen owns its empty state (incl. the gated-demo copy).
        isEmpty = { false },
        empty = {},
    ) { data ->
        NoticesScreen(data.toNoticesRecord().toNotices(isDemo = false))
    }
}

/** One notice, same source rule as [NoticesPage]. */
@Composable
fun NoticeDetailPage(item: String) {
    if (isDemoAccount()) {
        NoticeDetailScreen(item, demoNotices)
        return
    }
    val page = rememberPage<ErpNotices>(PageId.NOTICES)
    PageScaffold(
        page.state,
        { page.refresh("pull") },
        isEmpty = { false },
        empty = {},
    ) { data ->
        NoticeDetailScreen(item, data.toNoticesRecord().toNotices(isDemo = false))
    }
}

@Composable
private fun isDemoAccount(): Boolean =
    isDemoAccount(AppStore.view.account.demo, AppStore.view.account.username, LocalUser.current)

/** FFI record → display record: field copy, absent stays absent —
 *  except the attachment URL, which is never copied or stored. */
internal fun ErpNotices.toNoticesRecord(): NoticesRecord = NoticesRecord(
    notices = notices.map { notice ->
        NoticeRecord(
            id = notice.id,
            title = notice.title,
            date = notice.date,
            category = notice.category,
            body = notice.body,
            source = notice.source,
            expiresOn = notice.expiresOn,
            hasAttachment = notice.hasAttachment,
            attachmentLabel = notice.attachmentLabel,
            // notice.attachmentUrl deliberately not copied: never stored.
        )
    },
    fetchedAtUnix = fetchedAtUnix,
)
