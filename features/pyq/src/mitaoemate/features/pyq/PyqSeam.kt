package mitaoemate.features.pyq

/**
 * PYQ (previous-year questions) seam — deep-links only.
 *
 * Source of truth for the rules (docs/PLAN.md P3, docs/SCREENS.md
 * Study Links, docs/ARCHITECTURE.md "PYQ linked index"): the GitHub
 * org `mitaoe` pyqs repo is a student/community source, not a college
 * publication. Papers are **linked, never bundled, mirrored or
 * scraped**, and permission/credit from the maintainers is required
 * before linking. This file is only the model a screen binds to; it
 * does no network, file or scraping work, and it invents no URL:
 *
 * - A [PyqDeepLink] exists only when a caller supplies the exact URL.
 *   Nothing here builds a repo path from a subject/year guess, walks
 *   the org, or searches GitHub — search below filters links already
 *   supplied to the app and says so in its empty state.
 * - Permission is a state the host supplies ([PyqPermission]), never
 *   assumed. Until it is [PyqPermission.Confirmed] no link is
 *   openable or listed, however many links were supplied.
 * - The offline cache shape ([PyqCacheRecord]) stores link metadata
 *   only. There is deliberately no field that could carry paper
 *   content, so a cached link can never be presented as a paper
 *   available offline: opening one always needs the network.
 * - No paper count is modelled. The verified count in the docs is a
 *   dated reference, not a number to display as current.
 *
 * Registration/wiring (project.yaml, shell route, cache persistence,
 * the permission conversation itself) lives outside this seam.
 */

/** The GitHub org that hosts the papers (docs/PLAN.md P3). */
const val PYQ_GITHUB_ORG = "mitaoe"

/**
 * Attribution shown with the links. It claims no permission and no
 * college endorsement — both would need the maintainers'/college's
 * actual say-so, which this seam does not have.
 */
const val PYQ_ATTRIBUTION_LINE =
    "Papers belong to their maintainers (GitHub org: mitaoe) — " +
        "linked here, not copied into the app."

/** Cache record version this seam reads and writes. */
const val PYQ_CACHE_SCHEMA_VERSION = 1

/** Exam kind as printed for a paper; [Other]/[Unknown] never guess MSE/ESE. */
enum class PyqExamKind(val label: String) {
    Mse("MSE"),
    Ese("ESE"),
    Other("Other exam"),
    Unknown("Exam not stated"),
}

/**
 * Whether the maintainers' permission/credit for linking is settled.
 * Supplied by the host; the seam's default posture is not-confirmed.
 */
enum class PyqPermission {
    NotConfirmed,
    Confirmed,
    Withdrawn,
}

/**
 * One supplied deep-link to papers in the `mitaoe` org: metadata plus
 * the exact URL, nothing that could hold the paper itself. Build via
 * [create] so invalid input is refused (null) instead of crashing a
 * cache load; the init checks keep direct construction honest too.
 */
data class PyqDeepLink(
    val title: String,
    /** Subject as supplied, or null when the link is not subject-scoped. */
    val subject: String?,
    val examKind: PyqExamKind,
    /** Session/year label verbatim as supplied; format never assumed. */
    val sessionLabel: String?,
    val url: String,
    /** Permission/credit note shown next to the link. Mandatory. */
    val creditNote: String,
) {
    init {
        require(title.isNotBlank() && title == title.trim()) { "PYQ title must be trimmed, non-blank" }
        require(subject == null || (subject.isNotBlank() && subject == subject.trim())) {
            "PYQ subject must be null or trimmed, non-blank"
        }
        require(sessionLabel == null || (sessionLabel.isNotBlank() && sessionLabel == sessionLabel.trim())) {
            "PYQ session label must be null or trimmed, non-blank"
        }
        require(isPyqDeepLinkUrl(url)) { "PYQ link must be an https github.com/$PYQ_GITHUB_ORG/... URL" }
        require(creditNote.isNotBlank() && creditNote == creditNote.trim()) {
            "PYQ link needs a permission/credit note"
        }
    }

    /** Duplicate-detection key: scheme/host case and `:443` do not make a second link. */
    val canonicalUrl: String get() = canonicalPyqUrl(url)

    companion object {
        /**
         * Validated construction: trims text fields, treats blank
         * subject/session as absent, and returns null for anything the
         * model refuses (bad URL, blank title, missing credit note).
         */
        fun create(
            title: String,
            subject: String?,
            examKind: PyqExamKind,
            sessionLabel: String?,
            url: String,
            creditNote: String,
        ): PyqDeepLink? {
            val cleanTitle = title.trim()
            val cleanUrl = url.trim()
            val cleanCredit = creditNote.trim()
            if (cleanTitle.isEmpty() || cleanTitle.length > MAX_TITLE_CHARS) return null
            if (cleanCredit.isEmpty() || cleanCredit.length > MAX_CREDIT_CHARS) return null
            if (!isPyqDeepLinkUrl(cleanUrl)) return null
            return PyqDeepLink(
                title = cleanTitle,
                subject = subject?.trim()?.takeIf { it.isNotEmpty() },
                examKind = examKind,
                sessionLabel = sessionLabel?.trim()?.takeIf { it.isNotEmpty() },
                url = cleanUrl,
                creditNote = cleanCredit,
            )
        }

        private const val MAX_TITLE_CHARS = 200
        private const val MAX_CREDIT_CHARS = 300
    }
}

/**
 * True only for an https URL inside the `mitaoe` org on github.com:
 * `https://github.com/mitaoe/<repo>/...`. Rejects other hosts/orgs,
 * plain http, userinfo, non-443 ports, backslashes, whitespace,
 * `.`/`..` path segments and encoded separators — a supplied link
 * must already be the real destination, never a redirector or a
 * guessed path this seam would have to resolve by scraping.
 */
fun isPyqDeepLinkUrl(url: String): Boolean {
    if (url.isEmpty() || url.length > 2048) return false
    if (url.any { it.isWhitespace() || it.isISOControl() || it == '\\' }) return false
    val schemeEnd = url.indexOf("://")
    if (schemeEnd <= 0) return false
    if (!url.substring(0, schemeEnd).equals("https", ignoreCase = true)) return false
    val rest = url.substring(schemeEnd + 3)
    val authorityEnd = rest.indexOfFirst { it == '/' || it == '?' || it == '#' }
    if (authorityEnd < 0) return false // no path: not a link into the org
    val authority = rest.substring(0, authorityEnd)
    if (authority.contains('@')) return false // userinfo
    val host = authority.substringBefore(':')
    if (!host.equals("github.com", ignoreCase = true)) return false
    if (authority.contains(':')) {
        val port = authority.substringAfter(':')
        if (port.isEmpty() || port.any { !it.isDigit() } || port.toIntOrNull() != 443) return false
    }
    val path = rest.substring(authorityEnd).substringBefore('?').substringBefore('#')
    if (!path.startsWith('/')) return false
    val lowerPath = path.lowercase()
    if ("%2f" in lowerPath || "%5c" in lowerPath || "%2e" in lowerPath) return false
    val segments = path.split('/').filter { it.isNotEmpty() }
    // Org + at least a repo: the org root alone is not a papers link.
    if (segments.size < 2) return false
    if (!segments[0].equals(PYQ_GITHUB_ORG, ignoreCase = true)) return false
    if (segments.any { it == "." || it == ".." }) return false
    return true
}

/** Canonical form for duplicate detection; path/query stay verbatim (case-sensitive). */
fun canonicalPyqUrl(url: String): String {
    val schemeEnd = url.indexOf("://")
    if (schemeEnd < 0) return url
    val rest = url.substring(schemeEnd + 3)
    val authorityEnd = rest.indexOfFirst { it == '/' || it == '?' || it == '#' }
    if (authorityEnd < 0) return url.lowercase()
    var authority = rest.substring(0, authorityEnd).lowercase()
    val port = authority.substringAfter(':', "")
    if (port.isNotEmpty() && port.toIntOrNull() == 443) {
        authority = authority.substringBefore(':')
    }
    return "https://" + authority + rest.substring(authorityEnd)
}

/** Platform seam: the host opens [url] externally (browser/GitHub app). */
fun interface PyqLinkOpener {
    fun open(url: String)
}

/**
 * The supplied links plus the permission state they may be shown
 * under. [sourceLabel] is the host's provenance line (source + date
 * as verified); the seam never fabricates one.
 */
data class PyqCatalog(
    val permission: PyqPermission,
    val sourceLabel: String,
    val links: List<PyqDeepLink>,
) {
    init {
        require(sourceLabel.isNotBlank()) { "PYQ catalog needs a source label" }
        require(links.distinctBy { it.canonicalUrl }.size == links.size) {
            "PYQ catalog lists a link twice"
        }
    }

    /** Links a screen may list/open: none until permission is confirmed. */
    val openableLinks: List<PyqDeepLink>
        get() = if (permission == PyqPermission.Confirmed) links else emptyList()

    /**
     * Local filter over already-supplied, openable links only. This
     * never queries GitHub and never synthesises a link for a subject
     * that has none — no match is an honest empty state, not a search.
     */
    fun filter(query: String): List<PyqDeepLink> {
        val needle = query.trim().lowercase()
        if (needle.isEmpty()) return openableLinks
        return openableLinks.filter { link ->
            needle in link.title.lowercase() ||
                (link.subject?.lowercase()?.contains(needle) == true) ||
                (link.sessionLabel?.lowercase()?.contains(needle) == true)
        }
    }

    /**
     * Open [link] through the host. Refuses (false, opens nothing)
     * unless permission is confirmed and the link is in this catalog,
     * so a screen cannot open a withheld or foreign URL by accident.
     */
    fun open(link: PyqDeepLink, opener: PyqLinkOpener): Boolean {
        if (permission != PyqPermission.Confirmed) return false
        if (links.none { it.canonicalUrl == link.canonicalUrl }) return false
        opener.open(link.url)
        return true
    }
}

/**
 * Flat offline-cache record for one link — the exact shape the host
 * persists. Metadata + URL only: no paper text, bytes or download
 * state exists here, by design.
 */
data class PyqCacheLinkRecord(
    val title: String,
    val subject: String?,
    /** [PyqExamKind] name, verbatim; unknown names refuse the whole cache. */
    val examKind: String,
    val sessionLabel: String?,
    val url: String,
    val creditNote: String,
)

/**
 * The offline cache shape: versioned, timestamped, permission state
 * carried with the links so a cache written before a withdrawal (or
 * before confirmation) cannot quietly start showing links.
 */
data class PyqCacheRecord(
    val schemaVersion: Int,
    val savedAtEpochMs: Long,
    /** [PyqPermission] name, verbatim; unknown names refuse the whole cache. */
    val permission: String,
    val sourceLabel: String,
    val links: List<PyqCacheLinkRecord>,
)

/** Host persistence seam. The seam itself does no IO and no network. */
interface PyqCacheStore {
    fun load(): PyqCacheRecord?
    fun save(record: PyqCacheRecord)
    fun clear()
}

fun PyqCatalog.toCacheRecord(savedAtEpochMs: Long): PyqCacheRecord = PyqCacheRecord(
    schemaVersion = PYQ_CACHE_SCHEMA_VERSION,
    savedAtEpochMs = savedAtEpochMs,
    permission = permission.name,
    sourceLabel = sourceLabel,
    links = links.map { link ->
        PyqCacheLinkRecord(
            title = link.title,
            subject = link.subject,
            examKind = link.examKind.name,
            sessionLabel = link.sessionLabel,
            url = link.url,
            creditNote = link.creditNote,
        )
    },
)

/**
 * Rebuild a catalog from cache, failing closed (null) on a version
 * mismatch, an unusable timestamp, an unknown permission/exam-kind
 * name, any invalid link, or a duplicated link. A refused cache is
 * an empty state, never a partially trusted list.
 */
fun PyqCacheRecord.toCatalogOrNull(): PyqCatalog? {
    if (schemaVersion != PYQ_CACHE_SCHEMA_VERSION) return null
    if (savedAtEpochMs <= 0L) return null
    if (sourceLabel.isBlank()) return null
    val parsedPermission = PyqPermission.entries.firstOrNull { it.name == permission } ?: return null
    val parsedLinks = ArrayList<PyqDeepLink>(links.size)
    for (record in links) {
        val kind = PyqExamKind.entries.firstOrNull { it.name == record.examKind } ?: return null
        val link = PyqDeepLink.create(
            title = record.title,
            subject = record.subject,
            examKind = kind,
            sessionLabel = record.sessionLabel,
            url = record.url,
            creditNote = record.creditNote,
        ) ?: return null
        parsedLinks += link
    }
    if (parsedLinks.distinctBy { it.canonicalUrl }.size != parsedLinks.size) return null
    return PyqCatalog(permission = parsedPermission, sourceLabel = sourceLabel, links = parsedLinks)
}

enum class PyqCacheFreshness { Fresh, Stale, FromFuture }

/**
 * Freshness against a caller-supplied [maxAgeMs] — how long saved
 * links may be shown before they must be labelled stale is a host
 * policy, so this seam sets no threshold of its own. A cache stamped
 * in the future (clock skew) is never called fresh.
 */
fun PyqCacheRecord.freshness(nowEpochMs: Long, maxAgeMs: Long): PyqCacheFreshness {
    require(maxAgeMs >= 0L) { "maxAgeMs must not be negative" }
    if (savedAtEpochMs > nowEpochMs) return PyqCacheFreshness.FromFuture
    return if (nowEpochMs - savedAtEpochMs <= maxAgeMs) {
        PyqCacheFreshness.Fresh
    } else {
        PyqCacheFreshness.Stale
    }
}

enum class PyqEmptyReason {
    NoLinksConfigured,
    PermissionNotConfirmed,
    PermissionWithdrawn,
    OfflineNoCache,
    NoMatches,
}

/** What a PYQ screen renders: links with an honest notice, or an honest empty state. */
sealed interface PyqUiState {
    data class Ready(
        val links: List<PyqDeepLink>,
        val sourceLabel: String,
        val attributionLine: String,
        /** Offline/stale honesty line; null only for fresh, online links. */
        val notice: String?,
    ) : PyqUiState

    data class Empty(
        val reason: PyqEmptyReason,
        val title: String,
        val message: String,
        val attributionLine: String,
    ) : PyqUiState
}

/**
 * Resolve the screen state. [catalog] is whatever the host supplied
 * (fresh or rebuilt from cache); [fromCacheSavedAtEpochMs] and
 * [cacheStale] describe that provenance when it came from cache.
 * Every empty branch says plainly that no papers are stored in the
 * app — none of them promises a count, coverage or offline access.
 */
fun resolvePyqUiState(
    catalog: PyqCatalog?,
    online: Boolean,
    query: String = "",
    fromCacheSavedAtEpochMs: Long? = null,
    cacheStale: Boolean = false,
): PyqUiState {
    if (catalog == null || catalog.links.isEmpty()) {
        return if (online) {
            PyqUiState.Empty(
                reason = PyqEmptyReason.NoLinksConfigured,
                title = "No paper links yet",
                message = "Previous-year papers are not stored in this app, and no links " +
                    "to them have been added yet. When links are added they will open " +
                    "the source on GitHub (org: mitaoe).",
                attributionLine = PYQ_ATTRIBUTION_LINE,
            )
        } else {
            PyqUiState.Empty(
                reason = PyqEmptyReason.OfflineNoCache,
                title = "You're offline",
                message = "No paper links are saved on this device, and papers themselves " +
                    "are never stored in this app. Connect to the internet and try again.",
                attributionLine = PYQ_ATTRIBUTION_LINE,
            )
        }
    }
    when (catalog.permission) {
        PyqPermission.NotConfirmed -> return PyqUiState.Empty(
            reason = PyqEmptyReason.PermissionNotConfirmed,
            title = "Paper links not available yet",
            message = "Links to previous-year papers are shown only with the maintainers' " +
                "permission and credit. That is not confirmed yet, so no links are shown.",
            attributionLine = PYQ_ATTRIBUTION_LINE,
        )
        PyqPermission.Withdrawn -> return PyqUiState.Empty(
            reason = PyqEmptyReason.PermissionWithdrawn,
            title = "Paper links removed",
            message = "Permission to link to these papers was withdrawn, so the links " +
                "are no longer shown. Papers were never stored in this app.",
            attributionLine = PYQ_ATTRIBUTION_LINE,
        )
        PyqPermission.Confirmed -> Unit
    }
    val matches = catalog.filter(query)
    if (matches.isEmpty()) {
        return PyqUiState.Empty(
            reason = PyqEmptyReason.NoMatches,
            title = "No matching paper links",
            message = "Nothing already linked in the app matches \"${query.trim()}\". " +
                "This only filters links in the app — it does not search GitHub, " +
                "so a paper may exist there without being linked here.",
            attributionLine = PYQ_ATTRIBUTION_LINE,
        )
    }
    val notice = when {
        !online ->
            "You're offline. These are saved links only — the papers themselves " +
                "aren't stored in the app and need internet to open."
        cacheStale ->
            "These links were saved earlier and may have moved. " +
                "If one doesn't open, it has changed at the source."
        fromCacheSavedAtEpochMs != null ->
            "Showing saved links. Papers open at the source on GitHub."
        else -> null
    }
    return PyqUiState.Ready(
        links = matches,
        sourceLabel = catalog.sourceLabel,
        attributionLine = PYQ_ATTRIBUTION_LINE,
        notice = notice,
    )
}
