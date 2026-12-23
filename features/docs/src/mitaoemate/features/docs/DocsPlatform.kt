package mitaoemate.features.docs

import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.ImageBitmap
import mitaoemate.core.Doc

@Composable
internal expect fun DocsBackHandler(enabled: Boolean, onBack: () -> Unit)

/** Opens the system's file picker and adds the file picked to Docs. */
@Composable
internal expect fun rememberDocImportPicker(onImported: (Doc) -> Unit = {}): () -> Unit

/**
 * Opens [Doc] in another app; false when nothing was opened (missing/not-ready file, no
 * handler — the platform side has already toasted why). Callers must not record the doc
 * as opened, or log a successful open, on false.
 */
@Composable
internal expect fun rememberDocExternalOpener(): suspend (Doc) -> Boolean

/**
 * Shares [Doc]s through the system sheet; false when nothing was shared
 * (missing/not-ready file, sheet failed to open — the platform side has
 * already toasted why). Callers must not log a successful share on false,
 * as with [rememberDocExternalOpener].
 */
@Composable
internal expect fun rememberSingleDocSharer(): suspend (Doc) -> Boolean

@Composable
internal expect fun rememberMultiDocSharer(): suspend (List<Doc>) -> Boolean

// Blocking: off the main thread. The loaders throw when the file can't be read.

internal expect fun canOpenDoc(doc: Doc): Boolean

/**
 * Decoded at most 2048 px on a side: a 4096² ARGB bitmap is ~64 MiB, and the
 * orientation/shrink copy beside it doubled that peak.
 */
internal expect fun loadDocImage(doc: Doc): ImageBitmap

internal expect fun loadDocText(doc: Doc): String

private const val MAX_TEXT_CHARS = 1_000_000

// 1M chars need at most 4M UTF-8 bytes; decoding past that only to take(1M) afterwards
// held a whole large text file (readBytes allows 64 MiB) as a String first.
private const val MAX_TEXT_BYTES = 4 * MAX_TEXT_CHARS

/** The text preview of [bytes], capped at [MAX_TEXT_CHARS] chars with the cut said, not silent. */
internal fun decodeDocText(bytes: ByteArray): String {
    val cutByBytes = bytes.size > MAX_TEXT_BYTES
    val limit = minOf(bytes.size, MAX_TEXT_BYTES)
    // Decode only to a whole UTF-8 sequence: trimEnd('\uFFFD') also ate
    // replacement chars that were really in the file before the cut.
    val text = bytes.decodeToString(0, if (cutByBytes) utf8CompleteEnd(bytes, limit) else limit)
    val notice = "\n\n[Preview truncated — open this file in another app to see the rest.]"
    return when {
        text.length > MAX_TEXT_CHARS -> {
            // Never leave half a surrogate pair at the cut.
            val end = if (text[MAX_TEXT_CHARS - 1].isHighSurrogate()) MAX_TEXT_CHARS - 1 else MAX_TEXT_CHARS
            text.take(end) + notice
        }
        cutByBytes -> text + notice
        else -> text
    }
}

internal expect fun loadDocSpreadsheet(doc: Doc): Map<String, List<List<String>>>

internal expect fun openPdfDocument(doc: Doc): PdfDocument

/** [limit] moved back past a UTF-8 sequence the byte cap cut in half, if any. */
private fun utf8CompleteEnd(bytes: ByteArray, limit: Int): Int {
    var i = limit - 1
    var continuations = 0
    while (i >= 0 && continuations < 3 && (bytes[i].toInt() and 0xC0) == 0x80) {
        i--
        continuations++
    }
    if (i < 0) return limit
    val lead = bytes[i].toInt() and 0xFF
    val length = when {
        lead < 0x80 -> 1
        lead and 0xE0 == 0xC0 -> 2
        lead and 0xF0 == 0xE0 -> 3
        lead and 0xF8 == 0xF0 -> 4
        else -> 1
    }
    return if (i + length > limit) i else limit
}
