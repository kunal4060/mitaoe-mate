@file:OptIn(ExperimentalForeignApi::class)

package mitaoemate.platform

import kotlin.concurrent.Volatile
import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.cinterop.useContents
import platform.CoreGraphics.CGRectMake
import platform.Foundation.NSDate
import platform.Foundation.NSFileManager
import platform.Foundation.NSFileSize
import platform.Foundation.NSFileType
import platform.Foundation.NSFileTypeRegular
import platform.Foundation.NSNumber
import platform.Foundation.NSString
import platform.Foundation.NSURL
import platform.Foundation.dateWithTimeIntervalSinceNow
import platform.Foundation.stringByResolvingSymlinksInPath
import platform.QuickLook.QLPreviewController
import platform.QuickLook.QLPreviewControllerDataSourceProtocol
import platform.QuickLook.QLPreviewItemProtocol
import platform.UIKit.UIActivityViewController
import platform.UIKit.UIApplication
import platform.UIKit.UIImpactFeedbackGenerator
import platform.UIKit.UIImpactFeedbackStyle
import platform.UIKit.UINotificationFeedbackGenerator
import platform.UIKit.UINotificationFeedbackType
import platform.UIKit.UIPasteboard
import platform.UIKit.UIPasteboardOptionExpirationDate
import platform.UIKit.UIPasteboardOptionLocalOnly
import platform.UIKit.UIPrintInfo
import platform.UIKit.UIPrintInteractionController
import platform.UIKit.UISelectionFeedbackGenerator
import platform.UIKit.UIViewController
import platform.UIKit.UIWindow
import platform.UIKit.UIWindowScene
import platform.UIKit.popoverPresentationController
import platform.UserNotifications.UNAuthorizationStatusAuthorized
import platform.UserNotifications.UNAuthorizationStatusEphemeral
import platform.UserNotifications.UNAuthorizationStatusProvisional
import platform.UserNotifications.UNUserNotificationCenter
import platform.darwin.DISPATCH_TIME_NOW
import platform.darwin.NSEC_PER_SEC
import platform.darwin.NSInteger
import platform.darwin.NSObject
import platform.darwin.dispatch_semaphore_create
import platform.darwin.dispatch_semaphore_signal
import platform.darwin.dispatch_semaphore_wait
import platform.darwin.dispatch_time
import mitaoemate.data.IosPdf
import mitaoemate.data.PdfTable
import mitaoemate.data.Settings
import mitaoemate.observability.Log

object IosPlatformServices {
    fun install() = Platform.install(actions = IosPlatformActions, pdf = IosPlatformPdf)
}

/** How long a copied live secret (ERP cookies, an OTP) stays on the pasteboard: long enough to switch app and paste. */
private const val SENSITIVE_COPY_TTL_SECONDS = 120.0

/** The screen on top, to present from. Main thread only. */
fun topViewController(): UIViewController? {
    val windows = UIApplication.sharedApplication.connectedScenes.filterIsInstance<UIWindowScene>().flatMap { it.windows.filterIsInstance<UIWindow>() }
    val root = (windows.firstOrNull { it.keyWindow } ?: windows.firstOrNull())?.rootViewController
    return generateSequence(root) { it.presentedViewController }.lastOrNull()
}

private fun onMain(block: () -> Unit) = if (isMainThread()) block() else postMain(block)

/**
 * Presents what [make] builds over the current screen. False when there is
 * no screen to present from, so share/open callers do not report a success
 * that never appeared (Android's startActivity result says the same). Off
 * the main thread the presentation is queued and counts as accepted.
 */
private fun present(src: String, make: () -> UIViewController): Boolean {
    if (!isMainThread()) {
        postMain { present(src, make) }
        return true
    }
    val top = topViewController()?.takeUnless { it.isBeingDismissed } ?: run {
        // Presenting from a controller on its way out is a UIKit no-op with a
        // console warning; reporting success would be a share that never appeared.
        Log.warn(src, "open failed: no screen")
        return false
    }
    val next = make()
    // An iPad shows it as a popover, which must point somewhere.
    next.popoverPresentationController?.apply {
        sourceView = top.view
        sourceRect = top.view.bounds.useContents { CGRectMake(size.width / 2, size.height / 2, 0.0, 0.0) }
        permittedArrowDirections = 0u
    }
    top.presentViewController(next, animated = true, completion = null)
    return true
}

/**
 * The staged roots the generic share/open paths may reach: `Caches/share` (exports the
 * app staged for a share sheet) and `Documents/mitaoemate` (the student's Docs). Every
 * other app-private file — settings, the sealed cookie jar, the raw `logs/` directory —
 * is outside both and refused, as is any `file:`/`content:` URI argument.
 */
private fun stagedRoots(): List<String> = listOf("$cacheDir/share", "$filesDir/mitaoemate")

/** [path] with every symlink resolved ("/var" itself resolves to "/private/var"). */
@Suppress("CAST_NEVER_SUCCEEDS") // A Kotlin String is an NSString on Apple platforms.
private fun resolvedPath(path: String): String = (path as NSString).stringByResolvingSymlinksInPath

/**
 * [path] as a staged regular file under [roots]; null when unstaged, sensitive,
 * missing, a directory, or a symlink out of the root. The string check runs on
 * both the named and the resolved path (roots resolved too, so the comparison is
 * like with like) — a link inside Docs/share pointing at the sealed cookie jar
 * must not launder it into a shareable document, and a folder must never reach
 * the share sheet as if it were one file.
 */
private fun fileUrl(path: String, roots: List<String> = stagedRoots()): NSURL? {
    val absolute = absolutePath(path)
    if (!isShareableStagedPath(absolute, roots)) return null
    val real = resolvedPath(absolute)
    if (!isShareableStagedPath(real, roots.map(::resolvedPath))) return null
    val type = NSFileManager.defaultManager.attributesOfItemAtPath(real, error = null)?.get(NSFileType)
    if (type != NSFileTypeRegular) return null
    return NSURL.fileURLWithPath(real)
}

private fun share(items: List<Any>, src: String): Boolean {
    if (items.isEmpty()) return false
    return present(src) { UIActivityViewController(items, null) }
}

private object IosPlatformActions : PlatformActions {
    override val capabilities = PlatformCapabilities(
        dynamicWallpaper = false,
        liveUpdates = false,
        classMode = false,
        assistant = false,
        calendarSync = false,
        appIconChange = false,
        downloadFolderPicker = false,
        backgroundSync = false,
        httpEngineToggle = false,
    )

    // QLPreviewController holds its source weakly, so the sources are kept here
    // (main thread only: present() builds on it). A list, not one slot: opening
    // a second file over a still-presented preview used to drop the first
    // preview's source, leaving it blank when the second was dismissed. The
    // last few are plenty — a dismissed preview's source is dead weight, and
    // each is just a URL.
    private val previews = mutableListOf<PreviewSource>()

    override fun copyText(label: String, text: String): Boolean {
        // No pay link on the pasteboard either (ExternalOpen.kt): payment is
        // permanently out, and copy-then-paste into a browser is the same
        // hand-off the opener refuses.
        if (containsPaymentLink(text)) {
            Log.warn("ui", "copy refused: payment link")
            return false
        }
        // Keyed on the secret markers as well as the one known label, so a future
        // caller copying a session under another label still gets the TTL copy.
        if (isSensitiveCopyLabel(label) || containsShareSecretMarker(text)) return copySensitiveText(text)
        // Plainly personal copies (email/phone/regno from Profile, a log
        // line, and anything the caller labelled personal — an address
        // or mentor message has no shape the text scan can see) stay on
        // this phone: local-only without a TTL, so pasting later still
        // works but Universal Clipboard does not hand the student's
        // contact details to a Mac or another device. Android hides
        // the same copies from its clipboard preview.
        if (isPersonalCopy(label, text)) return copySensitiveText(text, expires = false)
        UIPasteboard.generalPasteboard.string = text
        return true
    }

    /**
     * The ERP session cookies (Developer screen's Cookie-Editor JSON) are a live login, so they
     * stay on this phone: local-only keeps them off Universal Clipboard (no Handoff to a Mac or
     * another device), and the pasteboard itself drops them after [SENSITIVE_COPY_TTL_SECONDS]
     * instead of leaving them for the next app that reads the clipboard. Paste promptly, or copy
     * again. The item key is the UTF-8 plain-text type [UIPasteboard.string] itself uses, so
     * paste targets see the same text as an ordinary copy.
     */
    private fun copySensitiveText(text: String, expires: Boolean = true): Boolean = runCatching {
        UIPasteboard.generalPasteboard.setItems(
            listOf(mapOf<Any?, Any?>("public.utf8-plain-text" to text)),
            if (expires) {
                mapOf<Any?, Any?>(
                    UIPasteboardOptionLocalOnly to true,
                    UIPasteboardOptionExpirationDate to NSDate.dateWithTimeIntervalSinceNow(SENSITIVE_COPY_TTL_SECONDS),
                )
            } else {
                mapOf<Any?, Any?>(UIPasteboardOptionLocalOnly to true)
            },
        )
    }.onFailure {
        Log.warn("ui", "sensitive copy failed: ${it::class.simpleName}")
    }.isSuccess

    // Generic opener, confined (ExternalOpen.kt): https to a public host only, never
    // payment-like. file:/content:/javascript:/intent:/data:/deep links are refused
    // here whatever the caller was fed; remote-derived destinations additionally pass
    // their caller's allowlist before reaching this.
    override fun openUrl(url: String): Boolean {
        if (!isSafeExternalUrl(url)) {
            Log.warn("open_url", "refused unsafe url")
            return false
        }
        val link = NSURL.URLWithString(url.trim()) ?: return false
        onMain {
            UIApplication.sharedApplication.openURL(link, emptyMap<Any?, Any>()) { opened -> if (!opened) Log.warn("open_url", "link not opened") }
        }
        return true
    }

    override fun openContactUrl(url: String): Boolean {
        if (!isSafeContactUrl(url)) {
            Log.warn("open_contact", "refused unsafe contact link")
            return false
        }
        val link = NSURL.URLWithString(url.trim()) ?: return false
        onMain {
            UIApplication.sharedApplication.openURL(link, emptyMap<Any?, Any>()) { opened -> if (!opened) Log.warn("open_contact", "link not opened") }
        }
        return true
    }


    /** The answer comes on another thread in a few ms, so waiting here is safe on any thread. */
    override fun canNotify(): Boolean {
        val answer = Answer()
        val ready = dispatch_semaphore_create(0)
        UNUserNotificationCenter.currentNotificationCenter().getNotificationSettingsWithCompletionHandler { settings ->
            answer.yes = settings?.authorizationStatus in setOf(UNAuthorizationStatusAuthorized, UNAuthorizationStatusProvisional, UNAuthorizationStatusEphemeral)
            dispatch_semaphore_signal(ready)
        }
        dispatch_semaphore_wait(ready, dispatch_time(DISPATCH_TIME_NOW, NSEC_PER_SEC.toLong()))
        return answer.yes
    }

    private class Answer {
        @Volatile var yes = false
    }

    override fun shareText(title: String, text: String): Boolean {
        if (text.isBlank() || containsShareSecretMarker(text) || containsPaymentLink(text)) {
            Log.warn("share_text", "refused empty, secret-bearing or payment-link text")
            return false
        }
        return share(listOf(text), "share_text")
    }

    override fun shareFile(path: String, mime: String, title: String): Boolean =
        if (isSafeShareMime(mime)) share(listOfNotNull(fileUrl(path)), "share_file") else false

    override fun shareFiles(paths: List<String>, mime: String, title: String): Boolean {
        if (!isSafeShareMime(mime) || paths.isEmpty()) return false
        // All or nothing: a refused path must not silently shrink the share.
        val urls = paths.map { fileUrl(it) ?: return false }
        return share(urls, "share_files")
    }

    override fun openFile(path: String, mime: String): Boolean {
        if (!isSafeShareMime(mime)) return false
        val url = fileUrl(path) ?: return false
        return present("open_file") {
            val source = PreviewSource(url).also {
                previews += it
                while (previews.size > 4) previews.removeAt(0)
            }
            QLPreviewController().apply { dataSource = source }
        }
    }

    override fun haptic(kind: HapticKind) {
        if (!Settings.current.haptics) return
        onMain {
            when (kind) {
                HapticKind.TICK, HapticKind.TOGGLE_ON, HapticKind.TOGGLE_OFF -> UISelectionFeedbackGenerator().selectionChanged()
                HapticKind.CONFIRM -> UINotificationFeedbackGenerator().notificationOccurred(UINotificationFeedbackType.UINotificationFeedbackTypeSuccess)
                HapticKind.REJECT -> UINotificationFeedbackGenerator().notificationOccurred(UINotificationFeedbackType.UINotificationFeedbackTypeError)
                HapticKind.THRESHOLD, HapticKind.OPEN -> UIImpactFeedbackGenerator(UIImpactFeedbackStyle.UIImpactFeedbackStyleLight).impactOccurred()
                HapticKind.LONG_PRESS -> UIImpactFeedbackGenerator(UIImpactFeedbackStyle.UIImpactFeedbackStyleMedium).impactOccurred()
            }
        }
    }
}

private class PreviewSource(private val url: NSURL) : NSObject(), QLPreviewControllerDataSourceProtocol {
    override fun numberOfPreviewItemsInPreviewController(controller: QLPreviewController): NSInteger = 1

    override fun previewController(controller: QLPreviewController, previewItemAtIndex: NSInteger): QLPreviewItemProtocol = url as QLPreviewItemProtocol
}

private object IosPlatformPdf : PlatformPdf {
    override fun write(name: String, title: String, lines: List<String>, tables: List<PdfTable>): String {
        // `name` becomes a file under Caches/share; a traversal name would write
        // the PDF outside the staged root (see isSafeStagedFileName).
        require(isSafeStagedFileName(name)) { "not a staged pdf name" }
        makeFolder("$cacheDir/share")
        return "$cacheDir/share/$name.pdf".also { IosPdf.write(it, title, lines, tables) }
    }

    // write() stages under Caches/share; share/print accept only that root.
    override fun share(path: String) {
        share(listOfNotNull(fileUrl(path, listOf("$cacheDir/share"))), "share_pdf")
    }

    override fun print(path: String) = onMain {
        val url = fileUrl(path, listOf("$cacheDir/share")) ?: return@onMain
        val top = topViewController()?.takeUnless { it.isBeingDismissed } ?: return@onMain
        UIPrintInteractionController.sharedPrintController().apply {
            printInfo = UIPrintInfo.printInfo().apply { jobName = path.substringAfterLast('/').substringBeforeLast('.') }
            printingItem = url
            // On iPad the print sheet is a popover and must point somewhere,
            // as in present(); presentAnimated alone does not appear there.
            val rect = top.view.bounds.useContents { CGRectMake(size.width / 2, size.height / 2, 0.0, 0.0) }
            presentFromRect(rect, inView = top.view, animated = true, completionHandler = null)
        }
    }

    // Only the staged PDF's size; any other path is not this port's to measure
    // (an unrestricted attributes read is a size oracle for the private stores).
    override fun fileSize(path: String): Long {
        val real = fileUrl(path, listOf("$cacheDir/share"))?.path ?: return 0L
        return (NSFileManager.defaultManager.attributesOfItemAtPath(real, error = null)?.get(NSFileSize) as? NSNumber)?.longLongValue ?: 0L
    }
}
