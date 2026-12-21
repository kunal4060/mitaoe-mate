package mitaoemate.platform

import android.Manifest
import android.app.Activity
import android.app.NotificationManager
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.PersistableBundle
import android.view.HapticFeedbackConstants as H
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import java.io.File
import java.lang.ref.WeakReference
import mitaoemate.data.PdfExport
import mitaoemate.data.PdfTable
import mitaoemate.data.Settings
import mitaoemate.observability.Log

object AndroidPlatformServices {
    private val activityRef = AtomicRef<WeakReference<Activity>?>(null)

    fun install(context: Context) {
        val app = context.applicationContext
        attachRuntimeContext(app)
        val activityProvider: () -> Activity? = { activityRef.get()?.get()?.takeIf { !it.isFinishing && !it.isDestroyed } }
        Platform.install(
            actions = AndroidPlatformActions(app, activityProvider),
            pdf = AndroidPlatformPdf(app, activityProvider),
        )
    }

    fun attachActivity(activity: Activity) {
        activityRef.set(WeakReference(activity))
    }

    fun detachActivity(activity: Activity) {
        // CAS on the exact reference read: a plain set(null) after the check
        // could land after a newer activity attached and detach that one.
        val ref = activityRef.get() ?: return
        if (ref.get() === activity) {
            activityRef.compareAndSet(ref, null)
        }
    }
}

private class AndroidPlatformActions(
    private val app: Context,
    private val activityProvider: () -> Activity?,
) : PlatformActions {
    override val capabilities: PlatformCapabilities = PlatformCapabilities(
        dynamicWallpaper = Build.VERSION.SDK_INT >= 31,
        liveUpdates = true,
        classMode = true,
        assistant = true,
        calendarSync = true,
        appIconChange = true,
        downloadFolderPicker = true,
        backgroundSync = true,
        httpEngineToggle = Build.VERSION.SDK_INT >= 34,
    )

    override fun copyText(label: String, text: String): Boolean {
        // No pay link on the clipboard either (ExternalOpen.kt): payment is
        // permanently out, and copy-then-paste into a browser is the same
        // hand-off the opener refuses.
        if (containsPaymentLink(text)) {
            Log.warn("ui", "copy refused: payment link", fields = mapOf("label" to label))
            return false
        }
        return copyTextChecked(label, text)
    }

    private fun copyTextChecked(label: String, text: String): Boolean = runCatching {
        val clip = ClipData.newPlainText(label, text)
        // A live session (the Developer screen's ERP cookie JSON) must not sit in
        // clipboard previews/history in plain sight: mark it sensitive so the
        // system hides it from the paste preview. Android has no pasteboard TTL
        // or local-only flag (iOS gets both), so the mark is what exists here —
        // and it keys on the secret markers too, not only on one caller's label.
        // Plainly personal copies (email/phone/regno from Profile, and
        // anything the caller labelled personal — an address or mentor
        // message has no shape the text scan can see) get the same
        // preview hiding; pasting is unaffected.
        if (isSensitiveCopyLabel(label) || containsShareSecretMarker(text) || isPersonalCopy(label, text)) {
            clip.description.extras = PersistableBundle().apply {
                putBoolean("android.content.extra.IS_SENSITIVE", true)
            }
        }
        app.getSystemService(ClipboardManager::class.java)!!.setPrimaryClip(clip)
    }.onFailure {
        Log.warn("ui", "copy failed: ${it::class.simpleName}", fields = mapOf("label" to label))
    }.isSuccess

    // No clipboard read: nothing in the app pastes for the student, and a
    // standing read surface is how a future caller ends up harvesting
    // whatever another app left on the clipboard.

    // Generic opener, confined (ExternalOpen.kt): https to a public host only, never
    // payment-like. file:/content:/javascript:/intent:/data:/deep links are refused
    // here whatever the caller was fed; remote-derived destinations additionally pass
    // their caller's allowlist before reaching this.
    override fun openUrl(url: String): Boolean {
        if (!isSafeExternalUrl(url)) {
            Log.warn("open_url", "refused unsafe url")
            return false
        }
        // BROWSABLE: only a browser (or a verified app link) may take this, never
        // an arbitrary app that merely claims the https scheme.
        val view = Intent(Intent.ACTION_VIEW, Uri.parse(url.trim())).addCategory(Intent.CATEGORY_BROWSABLE)
        return startIntent(view, "open_url")
    }

    override fun openContactUrl(url: String): Boolean {
        if (!isSafeContactUrl(url)) {
            Log.warn("open_contact", "refused unsafe contact link")
            return false
        }
        return startIntent(Intent(Intent.ACTION_VIEW, Uri.parse(url.trim())), "open_contact")
    }


    override fun canNotify(): Boolean {
        // The permission alone is not enough pre-33 (and a channel-less
        // app toggle still exists there): notifications switched off for
        // the app must read as cannot-notify, as iOS's status does.
        val enabled = app.getSystemService(NotificationManager::class.java)?.areNotificationsEnabled() ?: false
        return enabled &&
            (Build.VERSION.SDK_INT < 33 ||
                ContextCompat.checkSelfPermission(app, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED)
    }

    override fun shareText(title: String, text: String): Boolean {
        if (text.isBlank() || containsShareSecretMarker(text) || containsPaymentLink(text)) {
            Log.warn("share_text", "refused empty, secret-bearing or payment-link text")
            return false
        }
        val send = Intent(Intent.ACTION_SEND)
            .setType("text/plain")
            .putExtra(Intent.EXTRA_TEXT, text)
        return startIntent(Intent.createChooser(send, title), "share_text")
    }

    override fun shareFile(path: String, mime: String, title: String): Boolean {
        if (!isSafeShareMime(mime)) return false
        val uri = runCatching { resolveUri(path) }.getOrNull() ?: return false
        val send = Intent(Intent.ACTION_SEND)
            .setType(mime)
            .putExtra(Intent.EXTRA_STREAM, uri)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        send.clipData = ClipData.newRawUri(title, uri)
        return startIntent(Intent.createChooser(send, title), "share_file")
    }

    override fun shareFiles(paths: List<String>, mime: String, title: String): Boolean {
        if (paths.isEmpty()) return false
        if (paths.size == 1) return shareFile(paths.first(), mime, title)
        if (!isSafeShareMime(mime)) return false
        // All or nothing: a refused path must not silently shrink the share.
        val uris = ArrayList(paths.map { runCatching { resolveUri(it) }.getOrNull() ?: return false })
        val send = Intent(Intent.ACTION_SEND_MULTIPLE)
            .setType(mime)
            .putParcelableArrayListExtra(Intent.EXTRA_STREAM, uris)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        val clip = ClipData.newRawUri(title, uris.first())
        for (i in 1 until uris.size) clip.addItem(ClipData.Item(uris[i]))
        send.clipData = clip
        return startIntent(Intent.createChooser(send, title), "share_files")
    }

    override fun openFile(path: String, mime: String): Boolean {
        if (!isSafeShareMime(mime)) return false
        val uri = runCatching { resolveUri(path) }.getOrNull() ?: return false
        val view = Intent(Intent.ACTION_VIEW)
            .setDataAndType(uri, mime)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        return startIntent(view, "open_file")
    }

    override fun haptic(kind: HapticKind) {
        if (!Settings.current.haptics) return
        val view = activityProvider()?.window?.decorView ?: return
        view.performHapticFeedback(hapticConstant(kind))
    }

    /**
     * Only a file the app staged under `cache/share` (the FileProvider's share root),
     * addressed by plain path and canonicalized so a symlink cannot escape the root.
     * A `content://`/`file://` argument — including this app's own provider, whose
     * same-UID reads need no grant — is refused, as is any settings/cookie/log store.
     * The grant flag + clip data at the call sites give the receiver read access to
     * exactly this staged file and nothing else.
     */
    private fun resolveUri(path: String): Uri {
        val root = File(app.cacheDir, "share").canonicalFile
        check(isShareableStagedPath(path, listOf(root.path))) { "not a staged file" }
        val file = File(path).canonicalFile
        check(file.isFile && file.path.startsWith(root.path + File.separator)) { "not a staged file" }
        check(isShareableStagedPath(file.path, listOf(root.path))) { "not a staged file" }
        return FileProvider.getUriForFile(app, "${app.packageName}.logs", file)
    }

    private fun startIntent(intent: Intent, src: String): Boolean {
        val host = activityProvider()
        val target = if (host != null) {
            host
        } else {
            intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            app
        }
        return runCatching { target.startActivity(intent) }
            .onFailure { Log.warn(src, "open failed: ${it::class.simpleName}", fields = mapOf("action" to intent.action.orEmpty())) }
            .isSuccess
    }
}

private class AndroidPlatformPdf(
    private val app: Context,
    private val activityProvider: () -> Activity?,
) : PlatformPdf {
    override fun write(name: String, title: String, lines: List<String>, tables: List<PdfTable>): String {
        // `name` becomes a file under cache/share; a traversal name would write
        // the PDF outside the staged root (see isSafeStagedFileName).
        require(isSafeStagedFileName(name)) { "not a staged pdf name" }
        return PdfExport.write(app, name, title, lines, tables).path
    }

    // Platform.pdf.write stages under cache/share; share/print accept only that.
    private fun stagedPdf(path: String): File? {
        val root = File(app.cacheDir, "share").canonicalFile
        if (!isShareableStagedPath(path, listOf(root.path))) return null
        // Re-check the canonical target, as resolveUri does: a symlink inside the
        // share root named notice.pdf must not launder share/settings.json (or a
        // cookie store staged beside it) into a shareable PDF.
        return File(path).canonicalFile.takeIf {
            it.isFile && it.path.startsWith(root.path + File.separator) &&
                isShareableStagedPath(it.path, listOf(root.path))
        }
    }

    override fun share(path: String) {
        val file = stagedPdf(path) ?: return Log.warn("share_pdf", "refused unstaged pdf")
        PdfExport.share(activityProvider() ?: app, file)
    }

    override fun print(path: String) {
        val file = stagedPdf(path) ?: return Log.warn("print_pdf", "refused unstaged pdf")
        PdfExport.print(activityProvider() ?: app, file)
    }

    // Only the staged PDF's size; any other path is not this port's to measure
    // (an unrestricted length() is a size oracle for the private stores).
    override fun fileSize(path: String): Long = stagedPdf(path)?.length() ?: 0L
}



private fun hapticConstant(kind: HapticKind): Int = when (kind) {
    HapticKind.TICK -> if (Build.VERSION.SDK_INT >= 34) H.SEGMENT_TICK else H.CLOCK_TICK
    HapticKind.TOGGLE_ON -> if (Build.VERSION.SDK_INT >= 34) H.TOGGLE_ON else H.CLOCK_TICK
    HapticKind.TOGGLE_OFF -> if (Build.VERSION.SDK_INT >= 34) H.TOGGLE_OFF else H.CLOCK_TICK
    HapticKind.CONFIRM -> if (Build.VERSION.SDK_INT >= 30) H.CONFIRM else H.CONTEXT_CLICK
    HapticKind.REJECT -> if (Build.VERSION.SDK_INT >= 30) H.REJECT else H.LONG_PRESS
    HapticKind.THRESHOLD -> if (Build.VERSION.SDK_INT >= 34) H.GESTURE_THRESHOLD_ACTIVATE else H.CONTEXT_CLICK
    HapticKind.LONG_PRESS -> H.LONG_PRESS
    HapticKind.OPEN -> H.CONTEXT_CLICK
}
