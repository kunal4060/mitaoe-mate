package mitaoemate.platform

import mitaoemate.core.InstallChannel

/**
 * Second gate behind the Rust evaluator's allowlist (`client_config.rs`): every opener that
 * serves a remote-config update/notice URL must pass the URL through here first, on every
 * platform, so a compromised/mistyped config can never open an arbitrary HTTPS host —
 * including userinfo-disguised ones like `https://github.com@evil.example/app.apk`, whose
 * real host is `evil.example`.
 *
 * Destinations mirror the Rust notice allowlist (this app's Play listing, this repo, the
 * MITAOE ERP) — and never a payment page on any of them (the ERP host is allowlisted,
 * its fee-payment path is not; payment is permanently out, remote config included),
 * with one channel rule: a build with no update destination
 * ([InstallChannel.UNAVAILABLE], iOS until its distribution channel is decided) may open
 * only the ERP — a Play listing or GitHub release/APK link would offer an update that
 * platform cannot install.
 */
fun isTrustedRemoteConfigUrl(raw: String, channel: InstallChannel): Boolean {
    val url = raw.trim()
    // Same length cap as the generic opener, judged here too: a trusted-but-huge
    // URL would otherwise light up an Update button the opener then refuses.
    if (url.isEmpty() || url.length > MAX_EXTERNAL_URL_CHARS ||
        url.any { it.isISOControl() || it.isWhitespace() || it == '\\' }
    ) {
        return false
    }
    val schemeEnd = url.indexOf("://")
    if (schemeEnd <= 0 || !url.substring(0, schemeEnd).equals("https", ignoreCase = true)) return false
    val rest = url.substring(schemeEnd + 3)
    val authorityEnd = rest.indexOfFirst { it == '/' || it == '?' || it == '#' }.let { if (it < 0) rest.length else it }
    val authority = rest.substring(0, authorityEnd)
    // Any '@' is userinfo: the real host is what follows it, whatever the prefix claims.
    if (authority.isEmpty() || '@' in authority) return false
    val host = when {
        ':' !in authority -> authority
        authority.substringAfter(':') == "443" -> authority.substringBefore(':')
        else -> return false
    }.lowercase()
    if (host.endsWith('.') || host.any { it !in 'a'..'z' && it !in '0'..'9' && it != '-' && it != '.' }) return false
    val tail = rest.substring(authorityEnd).substringBefore('#')
    val path = tail.substringBefore('?')
    val query = tail.substringAfter('?', missingDelimiterValue = "")
    if (path.split('/').any { segment ->
            val lower = segment.lowercase()
            // "..;" / "..%3b" too: a server that strips ';' path parameters
            // resolves those as the dot segment they prefix.
            segment.substringBefore(';') in setOf(".", "..") ||
                lower.substringBefore("%3b") in setOf(".", "..") ||
                "%2e" in lower || "%2f" in lower || "%5c" in lower ||
                // Double-encoded forms a lenient server decodes twice.
                "%252e" in lower || "%252f" in lower || "%255c" in lower
        }
    ) {
        return false
    }
    // ';' too: some servers split the query on it, so a second id smuggled after
    // one must count as the duplicate it is. The parameter name is percent-decoded
    // before judging, as the server decodes it: "%69d=com.evil.app" IS a second
    // id to Play, and counting only the literal "id=" spelling let it ride along
    // behind the real one. ('+' needs no decoding: it reads as a space, not "id".)
    val playIds = query.split('&', ';')
        .filter { percentDecoded(it.substringBefore('=')) == "id" }
        .map { it.substringAfter('=', missingDelimiterValue = "") }
    val isPlayListing = host == "play.google.com" && path == "/store/apps/details" &&
        playIds == listOf("com.mitaoe.mate")
    val isRepo = host == "github.com" &&
        (path == "/kunal4060/mitaoe-mate" || path.startsWith("/kunal4060/mitaoe-mate/"))
    val isErp = host == "mitaoe.mastersofterp.in"
    if (isPaymentLikeExternalUrl(url)) return false
    // The generic test lets a bare "gateway" segment pass (an API/display
    // gateway on an ordinary site), but on the ERP host itself that route is
    // the fee-payment hand-off — the ERP-internal callers judge it strictly,
    // and a remote-config notice naming it must not be the way around them.
    // The tail counts too: "?next=/gateway" / "#/gateway" on the ERP is the
    // same destination spelled as a redirect/SPA route.
    if (isErp && (isPaymentLikeHostAndPath(host, path) ||
            isPaymentLikeUrlTail(rest.substring(authorityEnd).removePrefix(path)))
    ) {
        return false
    }
    return if (channel == InstallChannel.UNAVAILABLE) isErp else isPlayListing || isRepo || isErp
}

/**
 * Whether [raw] is a destination this channel can actually update from, mirroring the Rust
 * evaluator's per-channel rule (`resolve_update_url`): Play builds update from this app's Play
 * listing only, sideload/debug builds from this repo's GitHub *releases* only, and a build
 * with no update destination from nowhere. Stricter than [isTrustedRemoteConfigUrl], which
 * also serves notice links (a repo issue, the ERP): those must never be offered behind an
 * "Update"/"Download APK" button, where the opener would either refuse them or land the
 * student somewhere that cannot install anything. UI gates its update buttons/pills on this,
 * so an untrusted or wrong-kind URL reads as "no destination" instead of a dead button.
 * A fragment is refused too, as in Rust: update URLs never carry one.
 */
fun isTrustedUpdateUrl(raw: String, channel: InstallChannel): Boolean {
    if ('#' in raw) return false
    if (!isTrustedRemoteConfigUrl(raw, channel)) return false
    val url = raw.trim()
    val rest = url.substring(url.indexOf("://") + 3)
    val authorityEnd = rest.indexOfFirst { it == '/' || it == '?' }.let { if (it < 0) rest.length else it }
    val host = rest.substring(0, authorityEnd).substringBefore(':').lowercase()
    val path = rest.substring(authorityEnd).substringBefore('?')
    return when (channel) {
        InstallChannel.PLAY -> host == "play.google.com"
        InstallChannel.SIDELOAD, InstallChannel.DEBUG ->
            host == "github.com" &&
                (path == "/kunal4060/mitaoe-mate/releases" || path.startsWith("/kunal4060/mitaoe-mate/releases/"))
        InstallChannel.UNAVAILABLE -> false
    }
}
