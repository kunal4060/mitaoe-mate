package mitaoemate.features.erp

import kotlinx.coroutines.launch
import platform.Foundation.NSData
import platform.Foundation.NSError
import platform.Foundation.NSHTTPURLResponse
import platform.Foundation.NSTemporaryDirectory
import platform.Foundation.NSURL
import platform.Foundation.NSURLResponse
import platform.Foundation.NSUUID
import platform.WebKit.WKDownload
import platform.WebKit.WKDownloadDelegateProtocol
import platform.darwin.NSObject
import mitaoemate.data.AppScope
import mitaoemate.data.Docs
import mitaoemate.data.attempt
import mitaoemate.observability.Log
import mitaoemate.platform.deleteFileIfExists
import mitaoemate.ui.ToastTone
import mitaoemate.ui.showToast

// WebKit holds a download's delegate weakly. Delegate callbacks are main
// thread, but the save cleanup below runs on IO: guard every access.
private val running = mutableSetOf<ErpDownload>()

/**
 * Whether a download's final response may be saved: a plain 200, as every other docs fetch
 * requires. An error status (a 401/403/500 attachment, say) is ERP's error page, not the
 * student's file, and saving it would report success over junk. No HTTP response at all
 * (a `blob:` download) has no status to refuse.
 */
internal fun erpDownloadStatusAllowed(status: Long?): Boolean = status == null || status == 200L

/**
 * The suggested filename as it may be shown (toast) and used as the Docs id:
 * no path, no control/bidi characters (a name carrying an RLO could display
 * as a different file type in the toast), capped without splitting a
 * surrogate pair. Docs' own fileNameOf cleans the on-disk name again.
 */
internal fun erpDownloadName(suggested: String): String =
    suggested.substringAfterLast('/').substringAfterLast('\\')
        .filter {
            it.code >= 0x20 && it.code !in 0x7f..0x9f && it.code != 0x061c &&
                it.code !in 0x200e..0x200f && it.code !in 0x202a..0x202e && it.code !in 0x2066..0x2069
        }
        .trim()
        .take(120)
        .dropLastWhile { it.isHighSurrogate() }
        .trim()
        .ifBlank { "document" }

/** A file the student downloads in ERP's pages: to a temporary file, then Docs, even once the screen has closed. */
internal class ErpDownload private constructor(private val source: String, private val flow: String?) : NSObject(), WKDownloadDelegateProtocol {
    private val path = NSTemporaryDirectory() + NSUUID().UUIDString
    private var name = ""
    private var mime: String? = null
    private var ended = false
    private var destinationDecided = false

    override fun download(download: WKDownload, decideDestinationUsingResponse: NSURLResponse, suggestedFilename: String, completionHandler: (NSURL?) -> Unit) {
        if (ended) return completionHandler(null)
        // A download that redirected onto a payment route — or anywhere the
        // initiation gate would have refused (plain http, a userinfo/IP/
        // intranet host, a non-443 port) — is refused here, at its final
        // response: no destination, so nothing is saved to Docs. WebKit
        // follows redirect hops the navigation policy is not re-asked about,
        // so this is the hop-by-hop gate Android's fetch applies.
        if (!erpDownloadFinalAllowed(decideDestinationUsingResponse.URL)) {
            val payment = isPaymentLikeErpUrl(decideDestinationUsingResponse.URL?.absoluteString.orEmpty())
            Log.warn(ERP_LOG_SRC, if (payment) "payment blocked" else "download refused", flow, mapOf("route" to "download-redirect", "host" to decideDestinationUsingResponse.URL?.host.orEmpty()))
            showToast(
                "Download failed",
                if (payment) "Online payment isn't available in MITAOE Mate. Fees here are read-only." else "Please try the download again.",
                tone = ToastTone.Error,
            )
            completionHandler(null)
            end()
            return
        }
        val status = (decideDestinationUsingResponse as? NSHTTPURLResponse)?.statusCode
        if (!erpDownloadStatusAllowed(status)) {
            Log.warn(ERP_LOG_SRC, "download refused", flow, mapOf("route" to erpLogRoute(decideDestinationUsingResponse.URL?.absoluteString.orEmpty()), "status" to status.toString()))
            showToast("Download failed", "Please try the download again.", tone = ToastTone.Error)
            completionHandler(null)
            end()
            return
        }
        // The destination is decided once: a second response (re-gated above,
        // so a redirect onto a payment route or an error status is still
        // refused) must not rename the file mid-download or toast a second
        // start for the same bytes.
        if (destinationDecided) return completionHandler(NSURL.fileURLWithPath(path))
        name = erpDownloadName(suggestedFilename)
        mime = decideDestinationUsingResponse.MIMEType
        destinationDecided = true
        Log.info(ERP_LOG_SRC, "download started", flow, mapOf("route" to erpLogRoute(decideDestinationUsingResponse.URL?.absoluteString.orEmpty()), "mime" to mime.orEmpty()))
        showToast("Downloading", "$name is saving to your download folder.")
        completionHandler(NSURL.fileURLWithPath(path))
    }

    override fun downloadDidFinish(download: WKDownload) {
        if (ended) return
        // A finish with no destination decided has no file to save (and no
        // name to save it under): fail it instead of adopting a missing path.
        if (!destinationDecided) {
            failed("no destination")
            end()
            return
        }
        // Settled now, cleaned up once the save lands: a second terminal callback during
        // the save must not save (or toast) the same file again.
        ended = true
        AppScope.launch {
            // The finished file is moved into Docs as it is: reading it whole into memory
            // (and writing it out again) would put a large ERP file's full size on the heap.
            try {
                attempt {
                    Docs.saveFile(path, name, mime, source, "$source:$name", flow)
                }.fold({ showToast("Download finished", "$name is in Docs.", tone = ToastTone.Success) }, { failed(it::class.simpleName.orEmpty()) })
            } finally {
                cleanup()
            }
        }
    }

    override fun download(download: WKDownload, didFailWithError: NSError, resumeData: NSData?) {
        // A refused destination can still be followed by a failure callback: one toast only.
        if (ended) return
        failed("${didFailWithError.domain} ${didFailWithError.code}")
        end()
    }

    private fun failed(why: String) {
        Log.warn(ERP_LOG_SRC, "download failed: $why", flow)
        showToast("Download failed", "Please try the download again.", tone = ToastTone.Error)
    }

    private fun end() {
        if (ended) return
        ended = true
        cleanup()
    }

    private fun cleanup() {
        deleteFileIfExists(path)
        synchronized(running) { running -= this }
    }

    companion object {
        fun start(download: WKDownload, source: String, flow: String?) {
            download.delegate = ErpDownload(source, flow).also { synchronized(running) { running += it } }
        }
    }
}
