package mitaoemate.data

import androidx.compose.runtime.mutableStateOf
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineExceptionHandler
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import mitaoemate.core.Doc
import mitaoemate.core.DocAction
import mitaoemate.core.DocSort
import mitaoemate.core.FileLink
import mitaoemate.core.FolderFile
import mitaoemate.core.docKindOf
import mitaoemate.observability.Log
import mitaoemate.observability.flow
import mitaoemate.platform.AtomicRef
import mitaoemate.platform.isMainThread
import mitaoemate.platform.isPaymentLikeHostAndPath
import mitaoemate.platform.isPaymentLikeUrlTail
import mitaoemate.platform.nowMs
import mitaoemate.platform.percentDecoded

/**
 * The app's view of the files it saved for the student (ERP downloads, imported files):
 * each lives only in the download folder ([Downloads]); Rust owns `files/docs/index.json`
 * and every mutation on it, while Kotlin owns file I/O. The index moves before any file is
 * deleted, and a failed index persist throws out of `docAction` (Rust leaves its in-memory
 * index unchanged), so a failed call never leaves it pointing at a file that is already gone:
 * [register] drops the just-written file and rethrows, [remove] keeps entry and file.
 * Log src `docs`: counts, sizes and kinds only, never file names.
 */
expect object Docs : DocLibrary

/** MITAOE ERP's host — the only host the ERP session cookie may be sent to. */
internal const val ERP_HOST = "mitaoe.mastersofterp.in"

/** True when [url] is https on exactly [ERP_HOST] (default port, no userinfo): ERP itself, not a sibling or a lookalike. */
internal fun isErpHttpsUrl(url: String): Boolean {
    // A space or control character is never valid unencoded, and transports disagree on
    // stripping tabs/newlines: fail closed rather than gate on a spelling another parser
    // may read as a different authority.
    if (url.any { it <= ' ' || it in '\u007f'..'\u009f' }) return false
    val rest = url.substringAfter("://", "").takeIf { url.substringBefore("://", "").equals("https", ignoreCase = true) } ?: return false
    val authority = rest.takeWhile { it != '/' && it != '?' && it != '#' }
    if (authority.isEmpty() || '@' in authority || '%' in authority) return false
    val host = authority.substringBefore(':').lowercase().removeSuffix(".")
    val port = authority.substringAfter(':', "")
    if (port.isNotEmpty() && port != "443") return false
    return host == ERP_HOST
}

/**
 * [cookie] (the ERP session) only when [url] is ERP itself ([isErpHttpsUrl]); null everywhere
 * else, so a link pointing at any other host — or plain http — is fetched without the
 * session instead of leaking it. The download still proceeds.
 */
internal fun erpCookieFor(url: String, cookie: String): String? =
    // A control character could split the Cookie header on a transport that writes it raw.
    cookie.takeIf { it.isNotEmpty() && it.none { c -> c < ' ' || c in '\u007f'..'\u009f' } && isErpHttpsUrl(url) }

/**
 * The [referer] a download hop may carry: only an ERP referer, and only when the download
 * started on ERP and this [hop] is still (or again) ERP itself. Latched to the start like
 * the cookie in [fetchDoc], so a download beginning off ERP never presents an ERP referer
 * by redirecting onto it, and one that leaves ERP (or drops to http) loses it for that hop.
 * The referer itself is gated too: the caller strips its query, but this gate must not
 * trust that — a non-ERP (or control-character) referer never rides as a header, and the
 * query/fragment (where ERP puts its tokens) is stripped here, not merely by the caller.
 */
internal fun erpRefererFor(start: String, hop: String, referer: String?): String? =
    referer?.takeIf { isErpHttpsUrl(it) && isErpHttpsUrl(start) && isErpHttpsUrl(hop) }
        ?.substringBefore('#')?.substringBefore('?')

/** One hop of a docs download: its status, and where it redirects (the raw `Location`), if anywhere. */
internal class DocHop(val status: Int, val location: String?)

/**
 * A download hop refused before it was fetched (a payment-like route, or a hop the
 * caller's own gate refused): the hop was never sent. Distinct from a plain download
 * failure so the ERP WebView path can tell the student payment is blocked instead of
 * "try again" — [fetchDoc]'s own payment check used to throw a generic
 * [IllegalStateException] ahead of that caller's blocked check, so the payment
 * refusal never reached its handler.
 */
class DocDownloadBlockedException : IllegalStateException("download hop refused")

/**
 * A docs download fetched hop by hop through [send] — the platform's no-redirect transport —
 * following at most [MAX_DOC_REDIRECTS] redirects by hand. DownloadManager must not fetch these:
 * it re-sends request headers across its own redirect hops, so a cookie gated to ERP for the
 * first URL would still ride to whatever host a redirect names. Here [erpCookieFor] re-gates
 * every hop, and the cookie is latched to an ERP start: a download that begins off ERP never
 * gains the session by redirecting onto it, and one that leaves ERP (or drops to http) loses it
 * for that hop and only regains it back on https ERP. Returns the final hop's status; the
 * caller decides which statuses are a file. [send] receives the hop's URL and the cookie header
 * it may carry (null: none).
 */
internal suspend fun fetchDoc(url: String, cookie: String, send: suspend (url: String, cookie: String?) -> DocHop): Int {
    val session = erpCookieFor(url, cookie)
    var current = url
    repeat(MAX_DOC_REDIRECTS + 1) { hop ->
        // Payment is permanently out, downloads included: a payment-like hop —
        // the starting link or any redirect target, http or https — is refused
        // unfetched, exactly as the ERP WebView's download path already refused
        // it. The ordinary Docs download previously fetched such hops and saved
        // the gateway page as a document.
        if (isPaymentLikeDocHop(current)) throw DocDownloadBlockedException()
        // Only web hops are ever fetched, judged here rather than trusting
        // every caller's scheme check: a redirect to file:/content:/intent:
        // (or a bare "https:host" a transport reads differently) is refused
        // unfetched, on the tab/backslash-normalized spelling transports use.
        val normalizedHop = backslashNormalizedHead(current.filterNot { it == '\t' || it == '\r' || it == '\n' })
        val hopScheme = normalizedHop.substringBefore("://", "").lowercase()
        if (hopScheme != "https" && hopScheme != "http") throw DocDownloadBlockedException()
        val answer = send(current, session?.let { erpCookieFor(current, it) })
        val location = answer.location?.takeIf { it.isNotBlank() }
        if (answer.status !in REDIRECT_STATUSES || location == null || hop == MAX_DOC_REDIRECTS) return answer.status
        current = resolveRedirect(current, location)
    }
    error("unreachable")
}

/**
 * True when a download hop's host or path is payment-like, whatever its scheme
 * (the shared token test, [isPaymentLikeHostAndPath]), or its query/fragment tail
 * names a payment route as a whole segment ([isPaymentLikeUrlTail]: a
 * `?next=/payonline` hop is fetched-then-saved exactly like the path spelling).
 * The tail is segment-scanned only, never substring-scanned, so an opaque ERP
 * file token there does not trip it. A non-web hop is [fetchDoc]'s scheme
 * check to refuse, not this one's.
 */
internal fun isPaymentLikeDocHop(url: String): Boolean {
    // Judged on the backslash-normalized spelling (see [backslashNormalizedHead]):
    // `https://erp\payment@evil.example/file` reads here as host evil.example,
    // path /file, but a parser that treats `\` as `/` fetches ERP's /payment@…
    // route — the payment word must not hide behind that differential. The same
    // goes for the other WHATWG normalizations a transport applies before
    // fetching: tab/CR/LF are stripped anywhere in the URL (`/gate<TAB>way`
    // fetches `/gateway`, a `?next=/gate<TAB>way` tail likewise), and the host
    // is percent-decoded and IDNA-mapped (`%70ayment.example`,
    // `securepg%2ehdfcbank.com`, a fullwidth `ｐayment.example`, and its
    // percent-encoded UTF-8 spelling `%EF%BD%90ayment.example` — which the
    // ASCII-only percentDecoded left untouched — all fetch the payment host
    // their raw spelling hides). Judge that spelling, not the raw
    // one — [isErpHttpsUrl] already fails closed on controls for this reason,
    // but this gate must also catch the route they join back together.
    val normalized = backslashNormalizedHead(url.filterNot { it == '\t' || it == '\r' || it == '\n' })
    val scheme = normalized.substringBefore("://", "").lowercase()
    if (scheme != "https" && scheme != "http") return false
    val rest = normalized.substringAfter("://")
    val authority = rest.takeWhile { it != '/' && it != '?' && it != '#' }
    val host = percentUtf8Decoded(percentDecoded(authority.substringAfterLast('@').substringBefore(':')))
        .map {
            when {
                it in '\uFF01'..'\uFF5E' -> (it.code - 0xFEE0).toChar()
                it == '\u3002' -> '.'
                else -> it
            }
        }
        .joinToString("")
    val afterAuthority = rest.substring(authority.length)
    val path = afterAuthority.substringBefore('#').substringBefore('?')
    return isPaymentLikeHostAndPath(host, path) ||
        isPaymentLikeUrlTail(afterAuthority.removePrefix(path))
}

/** [text] with runs of `%XX` escapes decoded as UTF-8 bytes (invalid sequences become U+FFFD). */
private fun percentUtf8Decoded(text: String): String {
    if ('%' !in text) return text
    val out = StringBuilder(text.length)
    var i = 0
    while (i < text.length) {
        if (text[i] == '%' && i + 2 < text.length && text.substring(i + 1, i + 3).toIntOrNull(16) != null) {
            val bytes = mutableListOf<Byte>()
            while (i + 2 < text.length && text[i] == '%') {
                val hex = text.substring(i + 1, i + 3).toIntOrNull(16) ?: break
                bytes.add(hex.toByte())
                i += 3
            }
            out.append(bytes.toByteArray().decodeToString())
        } else {
            out.append(text[i])
            i++
        }
    }
    return out.toString()
}

private const val MAX_DOC_REDIRECTS = 10
private const val MAX_RECONCILE_ATTEMPTS = 3
private val REDIRECT_STATUSES = setOf(301, 302, 303, 307, 308)

/**
 * [location] (a redirect's `Location`) against the URL that answered it; fragments never
 * ride. Only a scheme at the very start makes [location] absolute — a `://` inside a
 * relative path or query (`/download?next=https://…`) is data for the answering host, not
 * a new authority, and treating it as absolute would hand the transport a hostless string
 * the cookie gate then (correctly) refuses, failing a legitimate ERP download. Relative
 * and absolute-path targets get their dot segments removed here, so the URL the cookie
 * and caller gates judge is the path the transport actually fetches, not a spelling a
 * server would normalize differently. Backslashes in the target's (and base's) head are
 * normalized the same way ([backslashNormalizedHead]): `/\evil.example/file` is a
 * scheme-relative target to a parser that treats `\` as `/`, and resolving it as an
 * ERP path would hand that parser a cross-host URL the cookie gate judged as ERP's.
 * An empty (fragment-only) target is the answering URL itself, query included.
 */
internal fun resolveRedirect(base: String, location: String): String {
    val target = backslashNormalizedHead(location.trim().substringBefore('#'))
    if (isAbsoluteRedirect(target)) return target
    val normalizedBase = backslashNormalizedHead(base)
    val scheme = normalizedBase.substringBefore("://", "")
    if (scheme.isEmpty()) return target
    val rest = normalizedBase.substringAfter("://")
    val authority = rest.takeWhile { it != '/' && it != '?' && it != '#' }
    val afterAuthority = rest.substring(authority.length).substringBefore('#')
    val path = afterAuthority.substringBefore('?')
    val query = afterAuthority.substringAfter('?', "")
    return when {
        target.startsWith("//") -> "$scheme:$target"
        target.startsWith("/") -> "$scheme://$authority${removeDotSegments(target)}"
        target.startsWith("?") -> "$scheme://$authority$path$target"
        target.isEmpty() -> "$scheme://$authority$path" + if (query.isEmpty()) "" else "?$query"
        else -> {
            val merged = "${path.substringBeforeLast('/', "")}/$target"
            "$scheme://$authority${removeDotSegments(merged)}"
        }
    }
}

/**
 * [url] with `\` read as `/` in its head (everything before the query/fragment):
 * WHATWG-style parsers and some servers normalize a backslash in a special scheme's
 * authority/path to a slash, while a plain split on `/` reads a different authority
 * and path. Normalizing here makes the cookie, payment and caller gates judge the
 * destination such a parser would fetch. The query/fragment tail is data, not
 * structure, and is left byte-for-byte (a token there may legitimately hold `\`).
 */
private fun backslashNormalizedHead(url: String): String {
    val cut = url.indexOfFirst { it == '?' || it == '#' }
    val head = if (cut < 0) url else url.substring(0, cut)
    if ('\\' !in head) return url
    return head.replace('\\', '/') + if (cut < 0) "" else url.substring(cut)
}

/** True when [target] starts with a scheme: `scheme://…`, or a bare `http:`/`https:` URI. */
private fun isAbsoluteRedirect(target: String): Boolean {
    val colon = target.indexOf(':')
    if (colon <= 0) return false
    val scheme = target.substring(0, colon)
    if (!scheme[0].isLetter() || !scheme.all { it.isLetterOrDigit() || it == '+' || it == '-' || it == '.' }) return false
    return target.startsWith("://", colon) || scheme.equals("http", ignoreCase = true) || scheme.equals("https", ignoreCase = true)
}

/** [pathAndQuery] with literal `.`/`..` segments removed (RFC 3986 §5.2.4); query untouched. */
private fun removeDotSegments(pathAndQuery: String): String {
    val path = pathAndQuery.substringBefore('?')
    val query = pathAndQuery.substringAfter('?', "")
    if ('.' !in path) return pathAndQuery
    val kept = mutableListOf<String>()
    for (segment in path.split('/')) {
        when (segment) {
            "." -> Unit
            ".." -> if (kept.isNotEmpty()) kept.removeAt(kept.lastIndex)
            else -> kept += segment
        }
    }
    var normalized = kept.joinToString("/")
    // A trailing "." or ".." names the directory itself, so it keeps its slash.
    val last = path.substringAfterLast('/')
    if ((last == "." || last == "..") && !normalized.endsWith('/')) normalized += "/"
    if (path.startsWith('/') && !normalized.startsWith('/')) normalized = "/$normalized"
    return if (query.isEmpty() && '?' !in pathAndQuery) normalized else "$normalized?$query"
}

private val sharedSpreadsheetMimes = setOf(
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    // Lowercase throughout: the reported MIME is lowercased before lookup (the manifest spells
    // this one "macroEnabled.12").
    "application/vnd.ms-excel.sheet.macroenabled.12",
    "application/vnd.ms-excel",
    "application/vnd.oasis.opendocument.spreadsheet",
)

private val sharedDocExtensions = mapOf(
    "xlsx" to "spreadsheet", "xlsm" to "spreadsheet", "xls" to "spreadsheet", "ods" to "spreadsheet",
    "pdf" to "pdf",
    "png" to "image", "jpg" to "image", "jpeg" to "image", "jfif" to "image", "gif" to "image",
    "webp" to "image", "bmp" to "image", "tif" to "image", "tiff" to "image", "heic" to "image",
    "heif" to "image", "avif" to "image", "svg" to "image", "ico" to "image",
)

/**
 * Whether a file another app shares or opens into MITAOE Mate may enter Docs: only the types the
 * manifest's SEND/VIEW filter advertises (spreadsheets, PDF, images). An explicit intent naming
 * MainActivity bypasses that filter entirely, so the import path re-checks the provider's MIME
 * type and the display name's extension here, whatever route the file arrived by. Both, when
 * present, must be allowed and agree — a `.apk` name with an image MIME, or a PDF name with an
 * APK MIME, is refused — while a missing or generic MIME falls back to the extension, as some
 * file managers report no type. With neither to go on, the file is refused.
 */
internal fun isSharedDocType(displayName: String, mime: String?): Boolean {
    val type = mime?.substringBefore(';')?.trim()?.lowercase()
    val mimeCategory = when {
        type.isNullOrEmpty() || type == "application/octet-stream" || type == "*/*" -> null
        type in sharedSpreadsheetMimes -> "spreadsheet"
        type == "application/pdf" -> "pdf"
        type.startsWith("image/") && type.removePrefix("image/").let { it.isNotEmpty() && it != "*" } -> "image"
        else -> return false
    }
    // Trailing spaces/dots are not part of the extension ("menu.xlsx ", "photo.jpg."):
    // fileNameOf trims them when saving, so judging the raw spelling here refused a
    // manifest type the save would have named correctly.
    val name = displayName.substringAfterLast('/').substringAfterLast('\\').trim().trimEnd('.', ' ')
    val extension = if ('.' in name) name.substringAfterLast('.').lowercase().takeIf { it.isNotEmpty() } else null
    val extensionCategory = extension?.let { sharedDocExtensions[it] ?: return false }
    if (mimeCategory == null && extensionCategory == null) return false
    return mimeCategory == null || extensionCategory == null || mimeCategory == extensionCategory
}

/** What [Docs] does on both platforms; the abstract members are the files themselves. */
abstract class DocLibrary internal constructor() {
    private val sortState = mutableStateOf(DocSort.RECENTLY_OPENED)
    private val lock = Mutex()
    internal val scope = CoroutineScope(
        // Class name only, never the message: a save/download failure's message can
        // carry the file name or the signed URL, and this log's contract is counts,
        // sizes and kinds only.
        SupervisorJob() + Dispatchers.IO + CoroutineExceptionHandler { _, e -> Log.warn("docs", "uncaught: ${e::class.simpleName}") },
    )
    private val ready = CompletableDeferred<Unit>()
    private val readState = mutableStateOf(false)
    private val savedUriById = mutableMapOf<String, String>()
    private var counter = 0

    /**
     * Bumped (under [lock]) whenever [register], [remove] or a remap ([act]) changes which
     * files the index points at, so [reconcile] can tell whether its folder listing predates
     * such a change.
     * A listing taken before a save landed would otherwise reconcile the just-saved entry
     * away as "deleted from the folder"; one taken before a delete would resurrect it.
     */
    private var indexGeneration = 0

    /** True when some entry other than [exceptId] still points at [uri], in the index or in [savedUriById]. */
    private fun uriReferenced(uri: String, exceptId: String?): Boolean =
        currentDocs.any { it.id != exceptId && it.uri == uri } ||
            savedUriById.any { (id, saved) -> id != exceptId && saved == uri }

    val docs: List<Doc> get() = AppStore.view.docs

    private val currentDocs: List<Doc> get() = AppStore.flow.value.docs

    val isLoaded: Boolean get() = readState.value

    suspend fun loaded(): List<Doc> {
        ready.await()
        return currentDocs
    }

    /** A sort picked but not yet written; it wins over the index's when picked before that is read. */
    private val pickedSort = AtomicRef<DocSort?>(null)

    /**
     * The library's sort, kept in Rust's index. A pick shows at once; the write that follows saves
     * the latest pick, so quick picks land in the order they were made.
     */
    var sort: DocSort
        get() = sortState.value
        set(value) {
            pickedSort.set(value)
            if (isMainThread()) sortState.value = value else AppScope.launch { sortState.value = value }
            scope.launch {
                ready.await()
                lock.withLock {
                    // Null: a later pick's write already saved it.
                    val latest = pickedSort.getAndSet(null) ?: return@withLock
                    withContext(Dispatchers.Main) { sortState.value = latest }
                    // Bookkeeping only: the pick already shows; a failed persist is logged.
                    attempt {
                        flow("docs.sort") { f -> AppCore.await().docAction(f, DocAction.SetSort(latest)) }
                    }.onFailure { Log.warn("docs", "sort not saved: ${it::class.simpleName}") }
                }
            }
        }

    /** Waits for the settings and [AppCore], then shows the saved sort. */
    internal suspend fun load(loadSettings: () -> Unit) {
        try {
            loadSettings()
            lock.withLock {
                attempt {
                    flow("docs.init") { f ->
                        val core = AppCore.await()
                        AppStore.awaitSync()
                        val savedSort = core.docsSort(f)
                        // Consume the pick only once it is persisted: clearing it
                        // first meant a failed SetSort lost the pick for good —
                        // the setter's own write then saw null and saved nothing,
                        // so the sort silently reverted on the next launch.
                        val picked = pickedSort.get()
                        val activeSort = picked ?: savedSort
                        if (picked != null) {
                            core.docAction(f, DocAction.SetSort(picked))
                            pickedSort.compareAndSet(picked, null)
                        }
                        withContext(Dispatchers.Main) { sortState.value = activeSort }
                    }
                }.onFailure { Log.error("docs", "index unreadable: ${it::class.simpleName}") }
            }
        } finally {
            ready.complete(Unit)
            withContext(Dispatchers.Main) { readState.value = true }
        }
    }

    fun byId(id: String): Doc? =
        (if (isMainThread()) docs else currentDocs).firstOrNull { it.id == id }

    abstract fun mimeOf(fileName: String, fallback: String? = null): String

    internal abstract fun extensionOf(mime: String): String?

    abstract fun exists(doc: Doc): Boolean

    abstract fun readBytes(doc: Doc): ByteArray

    /** [doc]'s file for [mitaoemate.platform.PlatformActions] to open or share; null while it is still being moved to the download folder. */
    abstract fun pathOf(doc: Doc): String?

    internal abstract suspend fun deleteFile(uri: String)

    /** Every file in the download folder, or null when it can't be read. Off the main thread. */
    internal abstract fun listFiles(): List<FolderFile>?

    /**
     * True while the download folder itself is being changed and its files moved
     * (Android's folder pick): a listing taken then names the new folder before
     * the files (or the index remap) land there, so [reconcile] must defer
     * instead of reading every not-yet-moved entry as folder-deleted and
     * dropping it, metadata and all, for the moved files to return as new
     * folder docs. Platforms with one fixed folder never move.
     */
    internal open fun folderMoving(): Boolean = false

    /**
     * The one save for fetched files: [bytes] as [name] (an extension from [mime] is added when
     * the name has none) into the download folder ([Downloads], which asks for one the first
     * time) and Docs, with its [source] ("erp", "coursepage", "import", ...). An [id] saved
     * before is replaced.
     */
    abstract suspend fun save(name: String, mime: String?, bytes: ByteArray, source: String, id: String? = null, flow: String? = null): Doc

    /** The saved document [id], while its file is still there. */
    internal suspend fun kept(id: String): Doc? {
        ready.await()
        return currentDocs.firstOrNull { it.id == id }?.takeIf { withContext(Dispatchers.IO) { exists(it) } }
    }

    /**
     * The document [id] from Docs when [reuse] and its file is still there (second: true), else
     * downloaded straight from ERP (whatever the connection setting) from the [link] Rust signs,
     * and saved as [id] under ERP's name. Finishes even if the caller's screen goes.
     */
    abstract suspend fun download(id: String, source: String, flow: String, reuse: Boolean, link: suspend () -> FileLink): Pair<Doc, Boolean>

    suspend fun rename(id: String, name: String) = act("docs.rename", DocAction.Rename(id, name))

    // Bookkeeping only: a failure is logged, never shown or thrown into the screen.
    suspend fun opened(id: String) {
        // Throwable, not attempt's Exception: "never thrown" includes a
        // native Error from the index write.
        try {
            act("docs.opened", DocAction.Opened(id, nowMs()))
        } catch (e: CancellationException) {
            throw e
        } catch (e: Throwable) {
            Log.warn("docs", "opened not saved: ${e::class.simpleName}")
        }
    }

    suspend fun saveView(id: String, page: Int, zoom: Float) {
        // Rust stores the page as given and rejects a non-finite/non-positive zoom
        // outright (page included): clamp here so a transient bad scale or index
        // cannot persist a negative page or lose the position entirely.
        val safeZoom = if (zoom.isFinite() && zoom > 0f) zoom else 1f
        try {
            act("docs.view", DocAction.SaveView(id, page.coerceAtLeast(0), safeZoom.toDouble()))
        } catch (e: CancellationException) {
            throw e
        } catch (e: Throwable) {
            Log.warn("docs", "view not saved: ${e::class.simpleName}")
        }
    }

    suspend fun remove(id: String) {
        ready.await()
        lock.withLock {
            val doc = currentDocs.firstOrNull { it.id == id }
            // The saved-uri handle is the fresher of the two: it is written under
            // this lock the moment a save lands, while [currentDocs] still shows
            // the replaced file until ShellHub pushes the new index. Deleting
            // only the stale URI (the old `doc?.uri ?: savedUriById[id]`) left
            // the file the index actually pointed at orphaned, for reconcile to
            // resurrect as a new doc. Delete both spellings, each still guarded
            // by [uriReferenced] below.
            // Every row with this id, not just the first: Rust's remove drops
            // duplicate-id twins too, and a twin's file left behind is one
            // reconcile resurrects as a new doc.
            val uris = (listOfNotNull(savedUriById[id]) +
                currentDocs.filter { it.id == id }.mapNotNull { it.uri })
                .filter { it.isNotEmpty() }.distinct()
            if (doc == null && uris.isEmpty()) return@withLock
            // Index first: if the Rust call fails, the entry, its file and the saved-uri
            // handle all stay, so the delete can simply be retried. Deleting the file
            // first would leave the index pointing at a file that is gone. NonCancellable
            // once the delete starts: cancellation delivered after Rust removed the entry
            // but before the file goes would strand the file for reconcile to resurrect.
            withContext(NonCancellable) {
                flow("docs.remove") { f ->
                    val core = AppCore.await()
                    withContext(Dispatchers.IO) { core.docAction(f, DocAction.Remove(id)) }
                }
                indexGeneration++
                savedUriById.remove(id)
                // Another entry may share this URI (a duplicated index row, or a save that
                // replaced a different id by URI): its file must stay.
                for (uri in uris) {
                    uri.takeIf { !uriReferenced(it, exceptId = id) }?.let { deleteQuietly(it, "removed") }
                }
            }
        }
    }

    internal fun fileNameOf(name: String, mime: String?): String {
        val clean = name.substringAfterLast('/').substringAfterLast('\\').trim()
        // The extension is a path segment too, and (on Android) a line of the staged-import
        // sidecar: only a plain alphanumeric one survives. Anything else (a newline, a colon,
        // spaces) falls back to the MIME type's extension instead of riding into the folder
        // name raw, where it could break the sidecar's line format or the provider's naming.
        // The length bound is generous (16: "markdown", "webarchive", a dated suffix) —
        // at 5, "notes.markdown" silently landed as "notes" — and applies to the MIME
        // extension too, so base (180 bytes) + extension stays under the 255-byte limit.
        // A MIME may carry parameters ("application/pdf; charset=binary"):
        // iOS's extensionOf strips them, Android's MimeTypeMap does not, so
        // the same download kept its extension on one platform and lost it
        // on the other. Judge the bare type here, once.
        val mimeExt = mime?.substringBefore(';')?.trim()?.lowercase()?.takeIf { it.isNotEmpty() }
            ?.let { extensionOf(it) }?.lowercase()
            ?.takeIf { it.isNotEmpty() && it.length <= 16 && it.all(Char::isLetterOrDigit) }
        // A leading dot is not an extension separator: ".hidden" is a stem,
        // not an empty stem with a "hidden" extension (which landed the file
        // as "document.hidden"). Only a dot after some stem splits — except a
        // bare known extension (".pdf", or one the MIME itself names), which
        // is an extension with no stem and lands as "document.pdf".
        val dot = clean.lastIndexOf('.')
        val leadingDotExt = if (dot == 0) {
            clean.substring(1).lowercase()
                .takeIf { it in sharedDocExtensions || it == mimeExt }
        } else {
            null
        }
        val ext = (if (dot > 0) clean.substring(dot + 1).lowercase() else "")
            .takeIf { it.isNotEmpty() && it.length <= 16 && it.all(Char::isLetterOrDigit) }
            ?: leadingDotExt ?: mimeExt
        val stem = when {
            dot > 0 -> clean.substring(0, dot)
            leadingDotExt != null -> ""
            else -> clean
        }
        // DEL/C1 controls and bidi overrides/isolates go too: the latter can make
        // "invoice<RLO>fdp.exe" display as a PDF in Docs and the file manager.
        var base = stem.replace(Regex("""[\\/:*?"<>|\u0000-\u001f\u007f-\u009f\u202a-\u202e\u2066-\u2069]"""), "_")
            .trimEnd('.', ' ')
            .take(120)
            // Never split a surrogate pair at the cap, and never hand a provider "." or ".."
            // (or a bare ".pdf"-style hidden name, whose stem is empty) as the file name.
            .dropLastWhile { it.isHighSurrogate() }
            .trimEnd('.', ' ')
            // A leading dot makes a hidden file: on iOS it would be skipped by
            // the folder listing and a ".staging-…" name swept as a staging
            // orphan at startup, deleting a registered doc. ".hidden.pdf"
            // lands as "hidden.pdf" instead.
            .trimStart('.', ' ')
        // The cap is bytes as well as chars: 120 CJK chars are 360 UTF-8 bytes, past the
        // 255-byte filename limit, so a long Unicode name would fail the SAF/MediaStore
        // write outright instead of landing truncated.
        while (base.encodeToByteArray().size > 180) {
            base = base.dropLast(1).dropLastWhile { it.isHighSurrogate() }.trimEnd('.', ' ')
        }
        if (base.isEmpty() || base == "." || base == "..") base = "document"
        return base + (ext?.let { ".$it" } ?: "")
    }

    internal suspend fun register(uri: String, fileName: String, size: Long, source: String, id: String?, flow: String?): Doc {
        ready.await()
        return lock.withLock {
            // Saving an [id] again replaces it (a re-download); [kept] finds the copy to reuse.
            // Both previous spellings, handle first: [savedUriById] is written under this
            // lock when a save lands, [currentDocs] lags until ShellHub pushes, so after
            // two quick re-saves they name different files — deleting only the stale
            // [currentDocs] one (the old `?.uri ?: savedUriById` pick) orphaned the file
            // the index actually pointed at, for reconcile to resurrect as a duplicate.
            val previousUris = (listOfNotNull(id?.let(savedUriById::get)) +
                currentDocs.filter { id != null && it.id == id }.mapNotNull { it.uri })
                .filter { it.isNotEmpty() }.distinct()
            // A generated id must not collide with an entry already here: the
            // counter restarts with the process, so the same millisecond after
            // a relaunch regenerates an id Rust's add then replaces by,
            // orphaning that entry's file. Bump past anything taken.
            val docId = id ?: run {
                var generated = "doc-${nowMs()}-${counter++}"
                while (generated in savedUriById || currentDocs.any { it.id == generated }) {
                    generated = "doc-${nowMs()}-${counter++}"
                }
                generated
            }
            val doc = Doc(
                docId,
                fileName.substringBeforeLast('.').ifEmpty { fileName },
                fileName,
                uri,
                docKindOf(fileName),
                // A provider reporting a negative size must not persist one:
                // the index and every size format downstream assume >= 0.
                size.coerceAtLeast(0),
                source,
                nowMs(),
                lastOpenedAt = null,
                asMessMenu = false,
                page = 0,
                zoom = 1.0,
            )
            // Index first, replaced file after: if the Rust call fails, the old entry and
            // its file stay exactly as they were, and the just-written file is dropped
            // instead of orphaned — unless it is a file the index still points at (this
            // id's previous copy, another entry sharing the URI, or a save ShellHub has
            // not pushed yet, known only through [savedUriById]). NonCancellable once the
            // add starts: cancellation delivered after Rust persisted the entry but
            // before this returns would otherwise delete the file the index now names.
            withContext(NonCancellable) {
                try {
                    val core = AppCore.await()
                    withContext(Dispatchers.IO) { core.docAction(flow ?: "docs.save", DocAction.Add(doc)) }
                } catch (e: Throwable) {
                    // Throwable, not Exception: a native Error after Rust
                    // persisted (or not) still needs the generation bump and
                    // the unsaved-file cleanup, or reconcile resurrects it.
                    indexGeneration++
                    if (uri !in previousUris && !uriReferenced(uri, exceptId = null)) deleteQuietly(uri, "unsaved")
                    throw e
                }
                indexGeneration++
                // The handle is kept for a generated id too: [remove] of the Doc this
                // call returns, before ShellHub pushes it, otherwise found neither
                // entry nor handle and silently did nothing, resurrecting the doc
                // when the push landed. Explicit ids already worked that way.
                savedUriById[doc.id] = uri
                // Rust's add replaces by URI as well as by id, so a saved-uri handle for
                // another id naming this file now names an entry that no longer exists;
                // dropping it stops a later remove of that id deleting this entry's file.
                savedUriById.entries.removeAll { (otherId, saved) -> otherId != doc.id && saved == uri }
                for (previousUri in previousUris) {
                    previousUri.takeIf { it != uri && !uriReferenced(it, exceptId = id) }
                        ?.let { deleteQuietly(it, "replaced") }
                }
            }
            Log.info("docs", "saved", flow, mapOf("kind" to doc.kind.name, "bytes" to "${doc.size}", "source" to source, "count" to "${currentDocs.size}"))
            doc
        }
    }

    /**
     * Best-effort file cleanup once the index no longer points at [uri] (or never did): a
     * failure is logged, not thrown, since the index change it follows has already landed —
     * a leftover file is an orphan [refresh]'s reconcile re-adds, never a dangling entry.
     */
    private suspend fun deleteQuietly(uri: String, what: String) {
        // NonCancellable: the index change this follows has already landed, so a caller
        // cancelled in between must not strand the file for reconcile to resurrect.
        withContext(NonCancellable) {
            // Throwable, not attempt's Exception: an Error here escaped
            // register/remove after the index change had already landed —
            // register then reported failure for a saved doc, and remove
            // skipped deleting the remaining URIs.
            try {
                deleteFile(uri)
            } catch (e: Throwable) {
                Log.warn("docs", "$what file not deleted: ${e::class.simpleName}")
            }
        }
    }

    /**
     * Catches up with what the student did in the download folder outside the app (Docs opened):
     * lists its files and lets Rust reconcile removed, renamed and newly added files.
     */
    suspend fun refresh() {
        try {
            reconcile()
        } catch (e: CancellationException) {
            throw e
        } catch (e: Throwable) {
            Log.warn("docs", "refresh failed: ${e::class.simpleName}")
        }
    }

    private suspend fun reconcile() {
        ready.await()
        // The listing is taken outside [lock] (a SAF query must not block saves), so it can
        // predate a register/remove that lands while it runs. Reconciling that stale
        // listing would drop a just-saved entry as folder-deleted, or resurrect a just-
        // deleted one; [indexGeneration] detects the interleaving and the listing is
        // retaken. Bounded: refresh is best-effort and the next Docs open retries anyway.
        repeat(MAX_RECONCILE_ATTEMPTS) {
            val generation = lock.withLock { indexGeneration }
            val files = withContext(Dispatchers.IO) { listFiles() } ?: return
            val settled = lock.withLock {
                // A folder move that started after the listing (or is still
                // running) makes it a partial view of either folder; the
                // remap at its end bumps the generation, so a listing that
                // predates the whole move is retaken by the check above, and
                // one taken mid-move is deferred here instead of settling.
                if (generation != indexGeneration || folderMoving()) return@withLock false
                flow("docs.refresh") { f ->
                    val core = AppCore.await()
                    val res = withContext(Dispatchers.IO) { core.docsReconcile(f, files, nowMs()) }
                    // Rust's returned index is authoritative: a saved-uri handle it no
                    // longer backs (entry reconciled away, URI remapped or renamed) is
                    // stale, and a later remove must not delete through it.
                    savedUriById.entries.removeAll { (id, saved) ->
                        res.docs.none { it.id == id && it.uri == saved }
                    }
                    if (res.changed) {
                        Log.info("docs", "folder caught up", f, mapOf("removed" to "${res.removed}", "renamed" to "${res.renamed}", "added" to "${res.added}", "count" to "${res.docs.size}"))
                    }
                }
                true
            }
            if (settled) return
        }
        Log.warn("docs", "refresh deferred: index kept changing")
    }

    internal suspend fun act(flowName: String, action: DocAction) {
        ready.await()
        lock.withLock {
            // NonCancellable once started, as in register/remove: cancellation
            // delivered after Rust persisted but before the bookkeeping below
            // would leave it half-applied. Waiting for ready/the lock above
            // stays cancellable.
            withContext(NonCancellable) {
                try {
                    flow(flowName) { f ->
                        val core = AppCore.await()
                        withContext(Dispatchers.IO) { core.docAction(f, action) }
                    }
                    if (action is DocAction.Remap) {
                        // A remap moves which files the index points at, exactly
                        // like register/remove: bump the generation so a folder
                        // listing taken before the move is retaken instead of
                        // reconciling the moved entries away as folder-deleted,
                        // and point the saved-uri handles at the new URIs so a
                        // later remove deletes the moved file, not whatever now
                        // sits at the old URI.
                        indexGeneration++
                        for (id in savedUriById.keys.toList()) {
                            savedUriById[id]?.let { saved -> action.moves[saved]?.let { savedUriById[id] = it } }
                        }
                    }
                } catch (e: Throwable) {
                    // The files already moved even when the remap persist failed,
                    // so a pre-move listing is stale either way.
                    if (action is DocAction.Remap) indexGeneration++
                    throw e
                }
            }
        }
    }
}
