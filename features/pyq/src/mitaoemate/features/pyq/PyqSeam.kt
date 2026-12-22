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

private const val MAX_TITLE_CHARS = 200
private const val MAX_SUBJECT_CHARS = 200
private const val MAX_SESSION_CHARS = 100
private const val MAX_CREDIT_CHARS = 300
private const val MAX_SOURCE_CHARS = 300

// Control + bidi-override/isolate marks only: other FORMAT chars (ZWJ/ZWNJ)
// are load-bearing in Devanagari text and must survive. U+2028/U+2029 are
// line/paragraph separators, not CONTROL, but break a label across lines
// like a raw newline. Mirrors DesignConfig's sanitizeName set.
private val PYQ_BIDI_CONTROLS: Set<Char> =
    setOf('\u061C', '\u200E', '\u200F', '\u2028', '\u2029', '\uFEFF') +
        ('\u202A'..'\u202E').toSet() + ('\u2066'..'\u2069').toSet()

/**
 * Display text the seam will carry: trimmed, non-blank, length-capped, and
 * free of control/bidi marks and lone surrogates. Without this a supplied
 * (or cached) title/credit/source line could carry a newline or an RTL
 * override that spoofs the attribution next to it, or a megabyte of
 * subject/session text the title/credit caps never bounded.
 */
private fun isCleanPyqText(text: String, maxChars: Int): Boolean {
    if (text.isBlank() || text != text.trim() || text.length > maxChars) return false
    var i = 0
    while (i < text.length) {
        val ch = text[i]
        when {
            ch.isHighSurrogate() && i + 1 < text.length && text[i + 1].isLowSurrogate() -> i += 2
            ch.isSurrogate() -> return false
            ch.category == CharCategory.CONTROL || ch in PYQ_BIDI_CONTROLS -> return false
            else -> i++
        }
    }
    return true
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
        require(isCleanPyqText(title, MAX_TITLE_CHARS)) { "PYQ title must be trimmed, non-blank, clean" }
        require(subject == null || isCleanPyqText(subject, MAX_SUBJECT_CHARS)) {
            "PYQ subject must be null or trimmed, non-blank, clean"
        }
        require(sessionLabel == null || isCleanPyqText(sessionLabel, MAX_SESSION_CHARS)) {
            "PYQ session label must be null or trimmed, non-blank, clean"
        }
        require(isPyqDeepLinkUrl(url)) { "PYQ link must be an https github.com/$PYQ_GITHUB_ORG/... URL" }
        require(isCleanPyqText(creditNote, MAX_CREDIT_CHARS)) {
            "PYQ link needs a permission/credit note"
        }
    }

    /**
     * Duplicate-detection key: scheme/host/org/repo case, `:443` and a
     * trailing path slash do not make a second link.
     */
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
            val cleanSubject = subject?.trim()?.takeIf { it.isNotEmpty() }
            val cleanSession = sessionLabel?.trim()?.takeIf { it.isNotEmpty() }
            val cleanUrl = url.trim()
            val cleanCredit = creditNote.trim()
            // Checked here, not left to init: create() promises null for
            // anything the model refuses, never a throw on a cache load.
            if (!isCleanPyqText(cleanTitle, MAX_TITLE_CHARS)) return null
            if (cleanSubject != null && !isCleanPyqText(cleanSubject, MAX_SUBJECT_CHARS)) return null
            if (cleanSession != null && !isCleanPyqText(cleanSession, MAX_SESSION_CHARS)) return null
            if (!isCleanPyqText(cleanCredit, MAX_CREDIT_CHARS)) return null
            if (!isPyqDeepLinkUrl(cleanUrl)) return null
            return PyqDeepLink(
                title = cleanTitle,
                subject = cleanSubject,
                examKind = examKind,
                sessionLabel = cleanSession,
                url = cleanUrl,
                creditNote = cleanCredit,
            )
        }
    }
}

/**
 * True only for an https URL inside the `mitaoe` org on github.com:
 * `https://github.com/mitaoe/<repo>/...`. Rejects other hosts/orgs,
 * plain http, userinfo, non-443 ports, backslashes, whitespace,
 * `.`/`..`/empty path segments and encoded separators — a supplied link
 * must already be the real destination, never a redirector or a
 * guessed path this seam would have to resolve by scraping.
 */
fun isPyqDeepLinkUrl(url: String): Boolean {
    if (url.isEmpty() || url.length > 2048) return false
    // FORMAT marks (bidi overrides/isolates, word joiner, tag chars, BOM)
    // are invisible in a rendered link and can spoof where it points;
    // ZWJ/ZWNJ stay allowed for Indic file names, as in display text.
    if (url.any {
            it.isWhitespace() || it.isISOControl() || it == '\\' || it in PYQ_BIDI_CONTROLS ||
                (it.category == CharCategory.FORMAT && it != '\u200C' && it != '\u200D')
        }
    ) return false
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
    // An empty segment (`//`) is a dot-segment equivalent some resolvers
    // collapse: the supplied link would not be the exact destination.
    // A single trailing slash stays allowed; canonical form drops it.
    if ("//" in path) return false
    val lowerPath = path.lowercase()
    if ("%2f" in lowerPath || "%5c" in lowerPath || "%2e" in lowerPath) return false
    val segments = path.split('/').filter { it.isNotEmpty() }
    // Org + at least a repo: the org root alone is not a papers link.
    if (segments.size < 2) return false
    if (!segments[0].equals(PYQ_GITHUB_ORG, ignoreCase = true)) return false
    if (segments.any { it == "." || it == ".." }) return false
    return true
}

/**
 * Canonical form for duplicate detection. Only a valid PYQ link is
 * canonicalised — anything else returns verbatim, never coerced into an
 * https github.com URL it is not. Scheme/host and the org/repo segments
 * (case-insensitive on GitHub) lower-case, `:443` and a trailing path
 * slash drop; the rest of the path and the query/fragment stay verbatim
 * (branch and file names are case-sensitive).
 */
fun canonicalPyqUrl(url: String): String {
    if (!isPyqDeepLinkUrl(url)) return url
    val rest = url.substring(url.indexOf("://") + 3)
    val authorityEnd = rest.indexOf('/')
    val authority = rest.substring(0, authorityEnd).lowercase().substringBefore(':')
    val tail = rest.substring(authorityEnd)
    val pathEnd = tail.indexOfFirst { it == '?' || it == '#' }
        .let { if (it < 0) tail.length else it }
    val segments = tail.substring(0, pathEnd).split('/').filter { it.isNotEmpty() }
    val canonicalPath = segments.mapIndexed { index, segment ->
        if (index < 2) segment.lowercase() else segment
    }.joinToString(separator = "/", prefix = "/")
    return "https://" + authority + canonicalPath + tail.substring(pathEnd)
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
        require(isCleanPyqText(sourceLabel, MAX_SOURCE_CHARS)) {
            "PYQ catalog needs a trimmed, clean source label"
        }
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
        // No searchable field is longer than the title/subject cap, so a
        // longer needle cannot match; refuse it without scanning links.
        if (needle.length > MAX_TITLE_CHARS) return emptyList()
        return openableLinks.filter { link ->
            needle in link.title.lowercase() ||
                (link.subject?.lowercase()?.contains(needle) == true) ||
                (link.sessionLabel?.lowercase()?.contains(needle) == true) ||
                // The exam kind is printed next to every link; searching
                // "ESE"/"MSE" must find the papers labelled that way.
                needle in link.examKind.label.lowercase()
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
    // Same check the catalog init makes, so a refused cache returns null
    // here instead of throwing out of the catalog constructor.
    if (!isCleanPyqText(sourceLabel, MAX_SOURCE_CHARS)) return null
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
    // A non-positive stamp is unusable (toCatalogOrNull refuses it), never
    // fresh — and now - Long.MIN_VALUE would overflow into a small age.
    if (savedAtEpochMs <= 0L) return PyqCacheFreshness.Stale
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
 * Bounded echo of a no-match query for the empty-state message: control,
 * bidi/format marks and quotes are dropped (they could spoof the sentence
 * around the echo), lone surrogates never reach the message, and the cap
 * never splits a surrogate pair.
 */
private fun pyqQueryEcho(query: String): String {
    val cleaned = buildString {
        var i = 0
        val trimmed = query.trim()
        while (i < trimmed.length) {
            val ch = trimmed[i]
            when {
                ch.isHighSurrogate() && i + 1 < trimmed.length && trimmed[i + 1].isLowSurrogate() -> {
                    append(ch)
                    append(trimmed[i + 1])
                    i += 2
                }
                ch.isSurrogate() || ch == '"' ||
                    ch.category == CharCategory.CONTROL || ch in PYQ_BIDI_CONTROLS ||
                    (ch.category == CharCategory.FORMAT && ch != '\u200C' && ch != '\u200D') -> i++
                else -> {
                    append(ch)
                    i++
                }
            }
        }
    }
    if (cleaned.isBlank()) return "…"
    if (cleaned.length <= 80) return cleaned
    val cut = cleaned.take(80).let { if (it.last().isHighSurrogate()) it.dropLast(1) else it }
    return cut + "…"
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
    // Permission first, even with no links supplied: an empty withdrawn
    // catalog reported as "no links added yet" invites re-adding links
    // whose permission was taken away, and an empty not-confirmed one
    // promises links the maintainers have not agreed to.
    if (catalog != null) {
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
    }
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
    val matches = catalog.filter(query)
    if (matches.isEmpty()) {
        val shownQuery = pyqQueryEcho(query)
        return PyqUiState.Empty(
            reason = PyqEmptyReason.NoMatches,
            title = "No matching paper links",
            message = "Nothing already linked in the app matches \"$shownQuery\". " +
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
