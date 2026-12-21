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

@Composable
internal expect fun rememberSingleDocSharer(): suspend (Doc) -> Unit

@Composable
internal expect fun rememberMultiDocSharer(): suspend (List<Doc>) -> Unit

// Blocking: off the main thread. The loaders throw when the file can't be read.

internal expect fun canOpenDoc(doc: Doc): Boolean

/** Decoded at most 4096 px on a side, so a camera photo fits a texture. */
internal expect fun loadDocImage(doc: Doc): ImageBitmap

internal expect fun loadDocText(doc: Doc): String

private const val MAX_TEXT_CHARS = 1_000_000

// 1M chars need at most 4M UTF-8 bytes; decoding past that only to take(1M) afterwards
// held a whole large text file (readBytes allows 64 MiB) as a String first.
private const val MAX_TEXT_BYTES = 4 * MAX_TEXT_CHARS

/** The text preview of [bytes], capped at [MAX_TEXT_CHARS] chars with the cut said, not silent. */
internal fun decodeDocText(bytes: ByteArray): String {
    val cutByBytes = bytes.size > MAX_TEXT_BYTES
    val text = bytes.decodeToString(0, minOf(bytes.size, MAX_TEXT_BYTES))
    val notice = "\n\n[Preview truncated — open this file in another app to see the rest.]"
    return when {
        text.length > MAX_TEXT_CHARS -> {
            // Never leave half a surrogate pair at the cut.
            val end = if (text[MAX_TEXT_CHARS - 1].isHighSurrogate()) MAX_TEXT_CHARS - 1 else MAX_TEXT_CHARS
            text.take(end) + notice
        }
        cutByBytes -> text.trimEnd('\uFFFD') + notice
        else -> text
    }
}

internal expect fun loadDocSpreadsheet(doc: Doc): Map<String, List<List<String>>>

internal expect fun openPdfDocument(doc: Doc): PdfDocument
