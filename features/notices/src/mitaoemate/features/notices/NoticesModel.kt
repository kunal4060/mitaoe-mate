package mitaoemate.features.notices

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

/**
 * Kotlin-side mirror of the bridge record `ErpNotices`
 * (rust/vmate-domain/src/erp_pages.rs), field for field. ERP prints
 * most notice fields optionally, so they stay optional here — absent
 * is never invented downstream (docs/SCREENS-DATA-AUDIT.md N1).
 * [NoticeRecord.attachmentUrl] is only ever a plain public https
 * URL; session hrefs are dropped by the parser before this exists.
 * When the FFI watch row lands, only the data source changes —
 * `rememberPage<ErpNotices>` feeds [toNotices] through a 1:1 field
 * copy and this mirror goes.
 */
data class NoticesRecord(
    val notices: List<NoticeRecord>,
    val fetchedAtUnix: ULong,
)

data class NoticeRecord(
    val id: String?,
    val title: String,
    val date: String?,
    val category: String?,
    val body: String?,
    val source: String?,
    val expiresOn: String?,
    val hasAttachment: Boolean,
    val attachmentLabel: String?,
    val attachmentUrl: String?,
)

/**
 * A published notice ready to render (docs/SCREENS.md #19), adapted
 * from [NoticeRecord]: [group] is the day heading derived from the
 * printed date, [body] the printed text split into paragraphs, and
 * [category] only ever a category ERP itself prints — null means no
 * filter chip, never an invented keyword bucket (N3). [unread] is
 * app-side read state; ERP prints none (N2).
 */
data class Notice(
    val id: String,
    val title: String,
    val source: String?,
    val date: String?,
    val group: String,
    val category: String?,
    val body: List<String>,
    val attachment: String? = null,
    val attachmentUrl: String? = null,
    val expiresOn: String? = null,
    val unread: Boolean = false,
    /** True only for fictional demo notices; never shown to a non-demo account. */
    val isDemo: Boolean = false,
)

/**
 * The one adapter seam: bridge record in, display notices out, ERP
 * order kept. [unreadIds] is the app-side read state's input (the
 * demo bundle's fictional unread set today; the persisted store
 * when sync lands) — a notice with no printed id is never unread by
 * id, since a blank id identifies nothing.
 */
internal fun NoticesRecord.toNotices(
    isDemo: Boolean = false,
    unreadIds: Set<String> = emptySet(),
): List<Notice> {
    val unread = unreadIds.map { it.trim() }.filter { it.isNotEmpty() }.toSet()
    return notices.map { record ->
        val date = record.date?.let { noticeDateLabel(it) }
        Notice(
            id = record.id?.trim().orEmpty(),
            title = record.title,
            source = record.source?.trim()?.takeIf { it.isNotEmpty() },
            date = date,
            group = date ?: "Undated",
            category = record.category
                ?.trim()?.replace(Regex("\\s+"), " ")?.takeIf { it.isNotEmpty() },
            body = record.body
                ?.replace("\r\n", "\n")
                ?.split(Regex("\n[ \t]*\n"))
                ?.map { it.trim() }
                ?.filter { it.isNotEmpty() }
                .orEmpty(),
            attachment = if (record.hasAttachment) {
                record.attachmentLabel?.trim()?.takeIf { it.isNotEmpty() } ?: "View Attachment"
            } else {
                null
            },
            // Defence in depth behind the parser: only a plain public
            // https URL is kept; anything else (a session href, a
            // relative path) is dropped, never rendered or opened.
            attachmentUrl = record.attachmentUrl?.trim()?.takeIf {
                it.startsWith("https://", ignoreCase = true) && it.none { c -> c.isWhitespace() }
            },
            expiresOn = record.expiresOn?.let { noticeDateLabel(it) },
            unread = record.id?.trim()?.takeIf { it.isNotEmpty() }?.let { it in unread } ?: false,
            isDemo = isDemo,
        )
    }
}

private val NOTICE_MONTH_NAMES = listOf(
    "Jan", "Feb", "Mar", "Apr", "May", "Jun",
    "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
)

/**
 * Printed date for display: a valid ISO date (the parser's
 * normalised form) reads "21 Dec 2026"; any other printed text is
 * shown as printed; blank is absent, never a guessed date.
 */
internal fun noticeDateLabel(printed: String): String? {
    val text = printed.trim()
    if (text.isEmpty()) return null
    val iso = text.split("-")
    if (iso.size == 3 && iso[0].length == 4 && noticeDateKey(text) != Int.MIN_VALUE) {
        val month = iso[1].toIntOrNull()
        val day = iso[2].toIntOrNull()
        if (month != null && day != null && month in 1..12) {
            return "$day ${NOTICE_MONTH_NAMES[month - 1]} ${iso[0]}"
        }
    }
    return text
}

/**
 * Demo gate: fictional notices render only on the demo account. A real account gets
 * only real ERP notices (none until sync lands), never demo notices presented as its
 * own — labelled or not.
 */
internal fun List<Notice>.visibleNotices(demoAccount: Boolean): List<Notice> =
    (if (demoAccount) this else filterNot { it.isDemo })
        // Read state and the detail route are keyed by id, so a duplicated
        // sync row would open/mark the first copy anyway; keep one row per
        // id instead of two rows that act as one. Ids are trimmed first:
        // the Rust parser retains cell whitespace, so " n1 " and "n1" are
        // the same duplicated row, not two notices. A blank id (the Rust
        // parser's id is optional, so sync can hand one over) must not be
        // shared either: every blank-id row would open the first blank
        // notice and opening one would mark them all read. Blank ids get
        // a content-derived id instead — distinct notices stay distinct
        // and routable, exact duplicates still collapse, and the id is
        // stable across list/detail because both derive it from the
        // same content. Supplying a real stable id remains sync's job.
        .map {
            val id = it.id.trim()
            it.copy(id = if (id.isEmpty()) it.syntheticId() else id)
        }
        .distinctBy { it.id }
        // Newest first, ERP order not trusted (same rule as OD): an
        // oldest-first sync payload would otherwise bury today's group
        // at the bottom. Stable, so same-day notices keep printed order
        // and unparseable dates keep theirs at the end.
        .sortedByDescending { noticeDateKey(it.date) }

/**
 * True when [item] names a demo notice this account may not see — the
 * detail screen's "isn't synced yet" state. Matched against the
 * transformed ids (trimmed/synthetic) the list actually routed with,
 * not the raw ids: a blank-id demo notice routes by its synthetic id,
 * which no raw row carries.
 */
internal fun List<Notice>.isGatedDemoNotice(item: String): Boolean =
    visibleNotices(demoAccount = true).any { it.id == item && it.isDemo }

private val NOTICE_MONTHS = mapOf(
    "jan" to 1, "january" to 1, "feb" to 2, "february" to 2,
    "mar" to 3, "march" to 3, "apr" to 4, "april" to 4, "may" to 5,
    "jun" to 6, "june" to 6, "jul" to 7, "july" to 7, "aug" to 8,
    "august" to 8, "sep" to 9, "sept" to 9, "september" to 9,
    "oct" to 10, "october" to 10, "nov" to 11, "november" to 11,
    "dec" to 12, "december" to 12,
)

private fun noticeDaysInMonth(year: Int, month: Int): Int = when (month) {
    1, 3, 5, 7, 8, 10, 12 -> 31
    4, 6, 9, 11 -> 30
    else -> if (year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)) 29 else 28
}

/**
 * Sortable key for a notice date: "d MMM yyyy" (any month spelling or
 * case, ordinal suffix allowed) or ISO "yyyy-MM-dd" (the parser's
 * normalised form). Absent and impossible dates are unparseable and
 * sort last (same rule as OD's odDateKey).
 */
internal fun noticeDateKey(date: String?): Int {
    val text = date?.trim().orEmpty()
    if (text.isEmpty()) return Int.MIN_VALUE
    val iso = text.split("-")
    val (day, month, year) = if (iso.size == 3 && iso[0].length == 4) {
        Triple(
            iso[2].toIntOrNull() ?: return Int.MIN_VALUE,
            iso[1].toIntOrNull() ?: return Int.MIN_VALUE,
            iso[0].toIntOrNull() ?: return Int.MIN_VALUE,
        )
    } else {
        val parts = text.split(Regex("\\s+")).filter { it.isNotEmpty() }
        if (parts.size != 3) return Int.MIN_VALUE
        Triple(
            parts[0].lowercase().removeSuffix("st").removeSuffix("nd")
                .removeSuffix("rd").removeSuffix("th").toIntOrNull()
                ?: return Int.MIN_VALUE,
            NOTICE_MONTHS[parts[1].trimEnd('.').lowercase()] ?: return Int.MIN_VALUE,
            parts[2].toIntOrNull() ?: return Int.MIN_VALUE,
        )
    }
    if (year !in 1970..2100 || month !in 1..12 || day !in 1..noticeDaysInMonth(year, month)) {
        return Int.MIN_VALUE
    }
    return year * 10_000 + month * 100 + day
}

private fun Notice.syntheticId(): String {
    // Fields are whitespace-collapsed (a padded duplicate sync row is
    // the same notice), the date is keyed by value ("21 Dec 2026" and
    // "2026-12-21" are one notice, not two), and every field is
    // length-prefixed: a bare separator join let field boundaries
    // shift (title "a\u0000b" + source "c" hashed exactly like title
    // "a" + source "b\u0000c"), collapsing two distinct blank-id
    // notices into one row.
    fun field(value: String) = value.trim().replace(Regex("\\s+"), " ")
    val dateKey = noticeDateKey(date)
    val content = listOf(
        field(title),
        field(source.orEmpty()),
        if (dateKey == Int.MIN_VALUE) field(date.orEmpty()) else "date:$dateKey",
        field(category.orEmpty()).lowercase(),
        body.size.toString(),
        body.joinToString("\n") { field(it) },
        field(attachment.orEmpty()),
        field(attachmentUrl.orEmpty()),
        field(expiresOn.orEmpty()),
    ).joinToString("\u0000") { "${it.length}:$it" }
    var hash = -3750763034362895579L // FNV-1a 64 offset basis
    for (ch in content) {
        hash = hash xor ch.code.toLong()
        hash *= 1099511628211L // FNV prime; overflow wraps by design
    }
    return "blank:" + hash.toULong().toString(16) + ":" + content.length
}

/**
 * Day groups in list order: consecutive notices sharing a group label
 * (whitespace collapsed, case-folded — "Today" and " today " from two
 * ERP widgets are one heading, first spelling wins; blank is
 * "Undated"). Consecutive-only, never `groupBy`: a label recurring
 * after another day (a second "Today" block below "Yesterday") must
 * head its own block where it sits, not silently pull those notices
 * up under the first heading and break the newest-first order.
 */
internal fun noticeGroups(notices: List<Notice>): List<Pair<String, List<Notice>>> {
    val groups = mutableListOf<Pair<String, MutableList<Notice>>>()
    for (notice in notices) {
        val label = notice.group.trim().replace(Regex("\\s+"), " ").ifBlank { "Undated" }
        val last = groups.lastOrNull()
        if (last != null && last.first.equals(label, ignoreCase = true)) {
            last.second.add(notice)
        } else {
            groups.add(label to mutableListOf(notice))
        }
    }
    return groups.map { it.first to it.second.toList() }
}

/** Title as printed, whitespace collapsed; a blank title is stated, never an empty row. */
internal fun Notice.displayTitle(): String =
    title.trim().replace(Regex("\\s+"), " ").ifBlank { "Untitled notice" }

/** Category with whitespace collapsed, so spelling variants share one chip. */
internal fun normalizeNoticeCategory(category: String): String =
    category.trim().replace(Regex("\\s+"), " ")

/**
 * Filter chips: All/Unread plus the categories ERP printed. A printed
 * category that collides with a sentinel ("All"/"Unread", any case) gets no
 * chip of its own — it would duplicate the sentinel's chip key and selecting
 * it would run the sentinel filter instead — but its notices still show
 * under All. Case/whitespace variants of one category merge into a single
 * chip (first printed spelling wins); absent/blank categories get no chip
 * and are never keyword-bucketed (N3).
 */
internal fun noticeFilterOptions(notices: List<Notice>, all: String, unread: String): List<String> =
    listOf(all, unread) + notices.mapNotNull { it.category?.let { category -> normalizeNoticeCategory(category) } }
        .filter { it.isNotEmpty() && !it.equals(all, true) && !it.equals(unread, true) }
        .distinctBy { it.lowercase() }

/** Category match for the filter: the merged chip covers every spelling variant. */
internal fun Notice.inCategory(category: String): Boolean =
    this.category?.let { normalizeNoticeCategory(it) }
        ?.equals(normalizeNoticeCategory(category), ignoreCase = true) == true

/** Source/date subline from whichever fields ERP actually printed; null when neither. */
internal fun noticeMeta(source: String?, date: String?): String? =
    listOf(source?.trim().orEmpty(), date?.trim().orEmpty()).filter { it.isNotEmpty() }
        .joinToString(" · ").takeIf { it.isNotEmpty() }

/**
 * Attachment chip: "PDF" only when the attachment name says so. ERP's
 * "View Attachment" affordance does not verify the file type, so claiming
 * PDF for every attachment would mislabel a docx/image notice.
 */
internal fun attachmentChipLabel(attachment: String): String =
    // "(pdf)" only as the trailing label: "form.docx (pdf version on
    // request)" is a docx, and claiming PDF for it mislabels the file.
    if (attachment.trim().let {
            it.endsWith(".pdf", true) || it.endsWith("(pdf)", true)
        }
    ) {
        "PDF"
    } else {
        "File"
    }

/**
 * Local read state, shared by the list and the detail screen so opening a notice clears its
 * unread highlight. App-side only — ERP prints no read state (N2) — and still
 * mock-grade: in-memory only. The real store persists it across sync and
 * process death, keyed by the stable/synthetic id (docs/SCREENS.md #19).
 *
 * Account-scoped: read IDs are keyed by the signed-in username, never held globally. A global
 * set outlives an account switch in the same process, so a demo notice read as "n1" would
 * suppress a real notice reusing that ID for the next account. Keying by account (rather than
 * clearing on switch) also keeps each account's state when switching back, and has no
 * first-frame window where the old account's IDs still apply. A null account (signed out)
 * reads nothing and marks nothing, so it can neither inherit nor seed suppression. Username
 * identity is case-insensitive, as in DemoGate.
 */
object NoticeReadState {
    var readIdsByAccount: Map<String, Set<String>> by mutableStateOf(emptyMap())
        private set

    // Trimmed, and blank counts as signed out: a blank username must not
    // become a shared bucket that one account seeds and another inherits.
    private fun key(account: String?): String? =
        account?.trim()?.lowercase()?.takeIf { it.isNotEmpty() }

    fun markRead(account: String?, id: String) {
        // A blank id identifies nothing: storing it would mark every
        // blank-id notice read at once. Visible notices carry synthetic
        // ids instead (see visibleNotices), so this only guards direct
        // callers that bypass the gate.
        // Trimmed to match visibleNotices: a padded id stored raw would
        // never match the trimmed id the list/detail actually carry.
        val trimmed = id.trim()
        if (trimmed.isEmpty()) return
        val key = key(account) ?: return
        readIdsByAccount = readIdsByAccount + (key to (readIdsByAccount[key].orEmpty() + trimmed))
    }

    fun markAllRead(account: String?, notices: List<Notice>) {
        val key = key(account) ?: return
        readIdsByAccount = readIdsByAccount +
            (key to (readIdsByAccount[key].orEmpty() +
                notices.map { it.id.trim() }.filter { it.isNotEmpty() }))
    }

    fun isUnread(account: String?, notice: Notice): Boolean {
        val key = key(account) ?: return notice.unread
        val id = notice.id.trim()
        return notice.unread &&
            (id.isEmpty() || id !in readIdsByAccount[key].orEmpty())
    }
}
