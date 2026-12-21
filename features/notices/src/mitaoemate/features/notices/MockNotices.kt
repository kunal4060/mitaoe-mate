package mitaoemate.features.notices

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

/**
 * A published notice (docs/SCREENS.md #19): ERP Notice/News + attachment, Announcement and
 * Notifications. [category] is only ever a category ERP itself prints; the filter shows
 * All/Unread plus those, never invented keyword buckets. [group] is the day heading.
 */
data class Notice(
    val id: String,
    val title: String,
    val source: String,
    val date: String,
    val group: String,
    val category: String,
    val body: List<String>,
    val attachment: String? = null,
    val unread: Boolean = false,
    /** True only for fictional demo notices; never shown to a non-demo account. */
    val isDemo: Boolean = false,
)

/**
 * Demo gate: fictional notices render only on the demo account. A real account gets
 * only real ERP notices (none until sync lands), never mock notices presented as its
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
 * normalised form). Impossible dates are unparseable and sort last
 * (same rule as OD's odDateKey).
 */
internal fun noticeDateKey(date: String): Int {
    val text = date.trim()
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
        field(source),
        if (dateKey == Int.MIN_VALUE) field(date) else "date:$dateKey",
        field(category).lowercase(),
        body.size.toString(),
        body.joinToString("\n") { field(it) },
        field(attachment.orEmpty()),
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
 * chip (first printed spelling wins); blank categories get no chip.
 */
internal fun noticeFilterOptions(notices: List<Notice>, all: String, unread: String): List<String> =
    listOf(all, unread) + notices.map { normalizeNoticeCategory(it.category) }
        .filter { it.isNotEmpty() && !it.equals(all, true) && !it.equals(unread, true) }
        .distinctBy { it.lowercase() }

/** Category match for the filter: the merged chip covers every spelling variant. */
internal fun Notice.inCategory(category: String): Boolean =
    normalizeNoticeCategory(this.category)
        .equals(normalizeNoticeCategory(category), ignoreCase = true)

/** Source/date subline from whichever fields ERP actually printed; null when neither. */
internal fun noticeMeta(source: String, date: String): String? =
    listOf(source.trim(), date.trim()).filter { it.isNotEmpty() }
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
 * unread highlight. Mock-grade: in-memory only. The real store persists it across sync and
 * process death (docs/SCREENS.md #19).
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

/** Obviously fictional demo notices until the ERP parser lands: 9 notices, 3 unread, 2 PDFs. */
val mockNotices: List<Notice> = listOf(
    Notice(
        id = "n1",
        title = "End-semester examination timetable published",
        source = "Examination Section",
        date = "21 Dec 2026",
        group = "Today",
        category = "Exams",
        body = listOf(
            "The end-semester examination timetable for Semester 3 is published. Papers run in the morning slot; check your admit card for the seat number before the first paper.",
            "Students with a backlog paper should confirm the Reg/Backlog flag on their admit card and report any mismatch to the Examination Section.",
        ),
        attachment = "Exam timetable (PDF)",
        unread = true,
    ),
    Notice(
        id = "n2",
        title = "Third instalment due date reminder",
        source = "Accounts Section",
        date = "21 Dec 2026",
        group = "Today",
        category = "Fees",
        body = listOf(
            "The third fee instalment for the academic year 2026–27 is due on 15 Jan 2027. Your balance and instalment dates are shown in the app under Fees.",
            "This is a reminder only. Fee payment is not done through MITAOE Mate.",
        ),
        unread = true,
    ),
    Notice(
        id = "n3",
        title = "Library extended hours during examinations",
        source = "Central Library",
        date = "20 Dec 2026",
        group = "Yesterday",
        category = "General",
        body = listOf(
            "The Central Library reading hall stays open until 10 PM from the week before examinations until the last paper.",
        ),
        unread = true,
    ),
    Notice(
        id = "n4",
        title = "Admit cards available for Semester 3",
        source = "Examination Section",
        date = "18 Dec 2026",
        group = "18 Dec 2026",
        category = "Exams",
        body = listOf(
            "Admit cards for Semester 3 are available. Verify your name, semester and seat number; corrections go through the Examination Section before the first paper.",
        ),
        attachment = "Admit card instructions (PDF)",
    ),
    Notice(
        id = "n5",
        title = "Winter vacation and reopening dates",
        source = "Academic Section",
        date = "15 Dec 2026",
        group = "15 Dec 2026",
        category = "General",
        body = listOf(
            "The institute remains closed for winter vacation as per the academic calendar. Classes resume on the date printed in the calendar; hostel students should plan travel accordingly.",
        ),
    ),
    Notice(
        id = "n6",
        title = "Scholarship document verification camp",
        source = "Student Section",
        date = "10 Dec 2026",
        group = "10 Dec 2026",
        category = "Fees",
        body = listOf(
            "Students who applied for a scholarship should bring their original documents for verification.",
            "Carry one set of photocopies along with the originals.",
        ),
    ),
    Notice(
        id = "n7",
        title = "Internal assessment marks published",
        source = "Academic Section",
        date = "5 Dec 2026",
        group = "5 Dec 2026",
        category = "Exams",
        body = listOf(
            "Internal assessment marks for Semester 3 are published. Component-wise marks are visible in the app under Marks; discrepancies go to the subject teacher first.",
        ),
    ),
    Notice(
        id = "n9",
        title = "Hostel notice for December",
        source = "Hostel Office",
        date = "1 Dec 2026",
        group = "1 Dec 2026",
        category = "General",
        body = listOf(
            "December hostel notices are displayed on the hostel notice board. Changes for holidays will be announced separately.",
        ),
    ),
    Notice(
        id = "n8",
        title = "Equilibrium tech fest: registrations open",
        source = "Student Council",
        date = "28 Nov 2026",
        group = "28 Nov 2026",
        category = "General",
        body = listOf(
            "Registrations for Equilibrium, the annual tech fest, are open. Event rules and team sizes are on the fest notice board.",
        ),
    ),
).map { it.copy(isDemo = true) }
