package mitaoemate.features.erp

/**
 * Recents are stored by Rust (`erp_recent`) as label + safe route only: the
 * session-encrypted segment of a menu `data-url` (`/<enc>/my-time-table`) is
 * stripped before it reaches plaintext storage, so a stored recent
 * (`/my-time-table`) never exact-matches the current session's menu item
 * (`/<new-enc>/my-time-table`). Opening a recent therefore rebases its safe
 * route onto the current menu: a menu item is the same page when its label
 * matches and its own safe route — the same stripping Rust applied — equals
 * the recent's. The encrypted segment is only ever read from the live menu
 * (or a sidebar list already in memory) to click that item; it is never
 * persisted or logged here, and the stored recent stays label + safe route.
 */

/**
 * [url] as Rust stores it in a recent: query/fragment and userinfo gone,
 * every enc-shaped path segment and matrix parameter (`;jsessionid=…`)
 * removed, the remaining safe route kept verbatim. A url that is nothing
 * but enc material has no safe route and reads as empty. Mirrors
 * `sanitized_url`/`enc_shaped_segment` in `rust/mmate-core/src/erp_recent.rs`;
 * keep the two in step, or a recent stops matching the menu item it came from.
 */
internal fun erpSafeRoute(url: String): String {
    // Browsers strip ASCII tab/newline anywhere in a URL and C0/space at its
    // ends; judge (and match) the spelling the browser would open.
    val trimmed = url.filter { it != '\t' && it != '\r' && it != '\n' }
        .trim { it.code <= 0x20 }
    val main = trimmed.substringBefore('?').substringBefore('#')
    val authority = erpAuthorityStart(main)
    if (authority != null) {
        val rest = main.substring(authority)
        val authorityText = rest.substringBefore('/').substringBefore('\\')
        // The blob parked in host position (`https:///<enc>/route`): there
        // is no safe host to keep, as in Rust.
        if (isEncShapedHost(authorityText)) return ""
        val noUserinfo = authorityText.lastIndexOf('@').let { at ->
            if (at >= 0) main.substring(0, authority) + rest.substring(at + 1) else main
        }
        val pathStart = erpPathStart(noUserinfo) ?: return noUserinfo
        val (route, changed, remains) = safeRoutePath(noUserinfo.substring(pathStart))
        return if (changed && !remains) "" else noUserinfo.substring(0, pathStart) + route
    }
    val (route, changed, remains) = safeRoutePath(main)
    return if (changed && !remains) "" else route
}

/** True when [a] and [b] name the same menu page: byte-equal, or safe routes equal. */
internal fun erpMenuUrlsSamePage(a: String, b: String): Boolean {
    if (a == b) return true
    val safe = erpSafeRoute(a)
    return safe.isNotEmpty() && safe == erpSafeRoute(b)
}

/**
 * The current menu item [page] opens: the exact `data-url` match first
 * (byte behaviour for a menu item picked from search, or a url with no enc
 * segment), else the item whose label and safe route both match [page]'s —
 * a stored recent rebased onto this session's enc segment. Null when the
 * menu no longer carries that page; the caller then asks by label + safe
 * route in the page itself, where the live menu may still render.
 */
internal fun resolveErpMenuPage(page: ErpPage, menu: List<ErpPage>): ErpPage? {
    menu.firstOrNull { it.url == page.url }?.let { return it }
    val label = normalizeErpLabel(page.title)
    val safe = erpSafeRoute(page.url)
    if (label.isEmpty() || safe.isEmpty()) return null
    return menu.firstOrNull {
        normalizeErpLabel(it.title) == label && erpSafeRoute(it.url) == safe
    }
}

/** Where the authority starts in [main], if it has one; mirrors Rust's `authority_start`. */
private fun erpAuthorityStart(main: String): Int? {
    val colon = main.indexOf(':')
    val scheme = if (colon > 0) main.substring(0, colon) else ""
    val schemeLike = scheme.isNotEmpty() && scheme.first().isAsciiLetter() &&
        scheme.all { it.isAsciiLetterOrDigit() || it == '+' || it == '-' || it == '.' }
    if (schemeLike) {
        val slashes = main.substring(colon + 1).takeWhile { it == '/' || it == '\\' }.length
        val special = scheme.lowercase() in setOf("http", "https", "ws", "wss", "ftp")
        return if (special || slashes >= 2) colon + 1 + slashes else null
    }
    val slashes = main.takeWhile { it == '/' || it == '\\' }.length
    return if (slashes >= 2) slashes else null
}

/** Offset of the path in [main] (query/fragment already cut), or null when it has none. */
private fun erpPathStart(main: String): Int? {
    val authority = erpAuthorityStart(main) ?: return 0
    val rest = main.substring(authority)
    val at = rest.indexOfFirst { it == '/' || it == '\\' }
    return if (at >= 0) authority + at else null
}

/** True when [authority]'s host is enc-shaped: the blob parked in host position. */
private fun isEncShapedHost(authority: String): Boolean {
    val host = authority.substringAfterLast('@').substringBefore(':')
    return '.' !in host && isEncShapedSegment(host)
}

/**
 * [path] with every enc-shaped segment removed and every matrix parameter
 * stripped: the rebuilt route, whether anything changed, and whether any
 * route segment remains. Unchanged paths keep their spelling verbatim.
 */
private fun safeRoutePath(path: String): Triple<String, Boolean, Boolean> {
    val kept = mutableListOf<String>()
    var changed = false
    for (segment in path.split('/', '\\')) {
        if (segment.isEmpty() || segment == "." || segment == "..") {
            kept += segment
            continue
        }
        val core = segment.substringBefore(';')
        if (core.length != segment.length) changed = true
        if (core.isEmpty() || isEncShapedSegment(core)) {
            changed = true
            continue
        }
        kept += core
    }
    if (!changed) return Triple(path, false, true)
    val leading = path.firstOrNull()?.takeIf { it == '/' || it == '\\' }?.toString().orEmpty()
    val segments = kept.filter { it.isNotEmpty() }
    val remains = segments.any { it != "." && it != ".." }
    var route = leading + segments.joinToString("/")
    if ((path.endsWith('/') || path.endsWith('\\')) && remains && !route.endsWith('/')) {
        route += "/"
    }
    return Triple(route, true, remains)
}

/**
 * True when a path [segment] is shaped like session-encrypted material
 * rather than a route slug: a long opaque token (base64/base64url/hex,
 * mixed case with digits, a UUID, a long single-case blob). Route slugs
 * survive: hyphen/underscore words, camel-case without digits, and short
 * segments are not token-shaped. Mirrors Rust's `enc_shaped_segment`.
 */
private fun isEncShapedSegment(segment: String): Boolean {
    // A matrix parameter is judged by the route before it.
    val core = segment.substringBefore(';')
    val token = percentDecodedSegment(core).trimEnd('=')
    if (token.length < 20) return false
    val uuid = token.length == 36 && token.withIndex().all { (n, ch) ->
        if (n in setOf(8, 13, 18, 23)) ch == '-' else ch.isAsciiHexDigit()
    }
    if (uuid) return true
    // Token charset only: a slug's `@`, `:` or other punctuation, and any
    // non-ASCII, means this is not an opaque ASCII blob.
    if (!token.all {
            it.isAsciiLetterOrDigit() || it == '+' || it == '/' || it == '-' ||
                it == '_' || it == '.' || it == '='
        }
    ) {
        return false
    }
    val upper = token.any { it in 'A'..'Z' }
    val lower = token.any { it in 'a'..'z' }
    val digit = token.any { it in '0'..'9' }
    if (upper && lower && digit) return true
    if (token.length >= 32 && token.all { it.isAsciiHexDigit() }) return true
    // A long single-case blob with digits and no word separators.
    return token.length >= 32 && digit && (upper || lower) &&
        token.all { it.isAsciiLetterOrDigit() || it == '+' || it == '/' }
}

/** [segment] percent-decoded (bounded, printable ASCII only), as Rust judges it. */
private fun percentDecodedSegment(segment: String): String {
    var current = segment
    repeat(3) {
        val out = StringBuilder(current.length)
        var i = 0
        while (i < current.length) {
            val hex = if (current[i] == '%' && i + 2 < current.length) {
                current.substring(i + 1, i + 3).toIntOrNull(16)
            } else {
                null
            }
            if (hex != null && hex in 0x20..0x7E) {
                out.append(hex.toChar())
                i += 3
            } else {
                out.append(current[i])
                i++
            }
        }
        val next = out.toString()
        if (next == current) return current
        current = next
    }
    return current
}

private fun Char.isAsciiLetter(): Boolean = this in 'a'..'z' || this in 'A'..'Z'

private fun Char.isAsciiLetterOrDigit(): Boolean = isAsciiLetter() || this in '0'..'9'

private fun Char.isAsciiHexDigit(): Boolean =
    this in '0'..'9' || this in 'a'..'f' || this in 'A'..'F'
