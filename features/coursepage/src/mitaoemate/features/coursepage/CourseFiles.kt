package mitaoemate.features.coursepage

import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.withContext
import mitaoemate.core.Core
import mitaoemate.core.Doc
import mitaoemate.core.DocKind
import mitaoemate.core.FileLink
import mitaoemate.data.AppCore
import mitaoemate.data.Docs
import mitaoemate.data.attempt
import mitaoemate.data.problemOf
import mitaoemate.observability.Log
import mitaoemate.observability.flow
import mitaoemate.ui.DetailOpener
import mitaoemate.ui.showToast

internal interface CourseFilePlatform {
    suspend fun download(
        id: String,
        source: String,
        flow: String,
        reuse: Boolean,
        link: suspend () -> FileLink,
    ): Pair<Doc, Boolean>

    suspend fun openExternal(doc: Doc, flow: String): Boolean
}

@Composable
internal expect fun rememberCourseFilePlatform(): CourseFilePlatform

@Composable
internal fun rememberCourseFileOpener(
    opener: DetailOpener,
): suspend (id: String, kind: String, keep: Boolean, fetch: suspend (Core, String) -> FileLink) -> Unit {
    val platform = rememberCourseFilePlatform()
    return remember(platform, opener) {
        { id, kind, keep, fetch -> openCourseFile(platform, opener, id, kind, keep, fetch) }
    }
}

internal suspend fun openCourseFile(
    platform: CourseFilePlatform,
    opener: DetailOpener,
    id: String,
    kind: String,
    keep: Boolean,
    fetch: suspend (Core, String) -> FileLink,
) {
    attempt {
        flow("coursepage.file") { f ->
            val (doc, kept) = platform.download("coursepage:$id", "coursepage", f, reuse = keep) {
                withContext(Dispatchers.IO) { fetch(AppCore.await(), f) }
            }
            Log.info("ui.coursepage", "file ready", f, mapOf("kind" to kind, "kept" to "$kept", "bytes" to "${doc.size}"))
            if (doc.kind != DocKind.FILE) {
                opener.open("docs", doc.id, doc.name)
                return@flow
            }
            Docs.opened(doc.id)
            if (!platform.openExternal(doc, f)) {
                showToast("Saved to Docs", "No app on this phone opens this file.")
            }
        }
    }.onFailure { e ->
        showToast("Couldn't get the file", problemOf(e, "").message)
    }
}

/**
 * File name for the staged copy Android hands to a viewer. A kept doc's name can
 * carry a path, controls, unpaired surrogates, or exceed the filesystem's
 * 255-BYTE limit — a 100-character Devanagari name is ~300 bytes, so the cap is
 * on UTF-8 bytes (120, as before in spirit), never splitting a code point, and
 * the extension survives (the viewer is picked by it).
 */
internal fun stagedCourseFileName(file: String): String {
    val raw = file.substringAfterLast('/').substringAfterLast('\\')
        .map { if (it.code < 32 || it.code == 127) '_' else it }.joinToString("")
        .replaceUnpairedSurrogates()
        .takeIf { it.isNotBlank() && it != "." && it != ".." } ?: "document"
    if (raw.encodeToByteArray().size <= 120) return raw
    val dot = raw.lastIndexOf('.')
    val ext = if (dot > 0) raw.substring(dot + 1).takeIf { it.isNotEmpty() && it.length <= 10 } else null
    val stem = if (ext != null) raw.substring(0, dot) else raw
    val suffix = ext?.let { ".$it" }.orEmpty()
    val truncated = truncateUtf8(stem, 120 - suffix.encodeToByteArray().size)
    return truncated.ifBlank { "document" } + suffix
}

private fun String.replaceUnpairedSurrogates(): String {
    // Named source: inside buildString, bare `length` is the builder's length
    // (0 before anything is appended), so the loop never ran, every name came
    // back empty, and stagedCourseFileName fell back to "document" for all.
    val source = this
    return buildString(source.length) {
        var i = 0
        while (i < source.length) {
            val c = source[i]
            when {
                c.isHighSurrogate() && i + 1 < source.length && source[i + 1].isLowSurrogate() -> {
                    append(c)
                    append(source[i + 1])
                    i += 2
                }
                c.isSurrogate() -> {
                    append('_')
                    i++
                }
                else -> {
                    append(c)
                    i++
                }
            }
        }
    }
}

private fun truncateUtf8(text: String, maxBytes: Int): String {
    var bytes = 0
    var i = 0
    while (i < text.length) {
        val c = text[i]
        val pair = c.isHighSurrogate() && i + 1 < text.length && text[i + 1].isLowSurrogate()
        val width = when {
            pair -> 4
            c.code < 0x80 -> 1
            c.code < 0x800 -> 2
            else -> 3
        }
        if (bytes + width > maxBytes) break
        bytes += width
        i += if (pair) 2 else 1
    }
    return text.substring(0, i)
}
