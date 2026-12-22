package mitaoemate.features.docs

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.FlowPreview
import kotlinx.coroutines.flow.debounce
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.isActive
import kotlinx.coroutines.withContext
import mitaoemate.core.Doc
import mitaoemate.data.Docs
import mitaoemate.data.attempt
import mitaoemate.data.orNull
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Space

/** Platform-neutral open PDF document (implemented by `PdfViewAndroid.kt` and `PdfViewIos.kt`). */
internal interface PdfDocument {
    val ratios: List<Float>
    suspend fun renderPage(index: Int, widthPx: Int): ImageBitmap
    fun close()
}

@OptIn(FlowPreview::class)
@Composable
internal fun PdfDocumentView(doc: Doc, embedded: Boolean, onFailed: (Throwable) -> Unit, onPreviewed: () -> Unit = {}) {
    // Tagged with the uri it was opened for (produceState keeps the previous
    // value while a new key's producer runs): a bare value showed — and
    // rendered pages from — the previous document under the new one.
    // awaitDispose owns the close, and the open itself is NonCancellable:
    // leaving mid-open used to cancel at the withContext return, after
    // openPdfDocument had already handed back a document (and its fd)
    // that nothing then closed. Now the open always lands, awaitDispose
    // fires at once on the cancelled producer, and it closes there.
    // (awaitDispose is ProduceStateScope's member; awaitClose is
    // callbackFlow's ProducerScope extension and does not exist here.)
    val pdf by produceState<Pair<String?, PdfDocument?>?>(null, doc.uri) {
        val opened = attempt {
            withContext(NonCancellable + Dispatchers.IO) { openPdfDocument(doc) }
        }.onFailure { if (isActive) onFailed(it) }.getOrNull()
        value = doc.uri to opened
        awaitDispose { opened?.close() }
    }
    // Was a blank box while opening (and on failure, until the parent swapped in its
    // error): every other viewer shows the loading indicator here.
    val open = pdf?.takeIf { it.first == doc.uri }?.second ?: return Loading()
    val list = rememberLazyListState(doc.page.coerceIn(0, (open.ratios.size - 1).coerceAtLeast(0)))
    val zoom = rememberZoom(if (embedded) 1f else doc.zoom.toFloat())
    if (!embedded) {
        LaunchedEffect(list, zoom) {
            // A PDF with no readable pages has no position to save: the list sits
            // at index 0, and saving that overwrote the student's saved page for
            // when the file is restored/replaced with a readable copy.
            if (open.ratios.isEmpty()) return@LaunchedEffect
            try {
                snapshotFlow { list.firstVisibleItemIndex to zoom.scale }.debounce(500).collect { (page, scale) -> Docs.saveView(doc.id, page, scale) }
            } finally {
                // Leaving within the debounce window cancelled the pending
                // save, so a quick look at a later page reopened at the old
                // one. Flush the final position on the way out.
                withContext(NonCancellable) { Docs.saveView(doc.id, list.firstVisibleItemIndex, zoom.scale) }
            }
        }
    }
    if (open.ratios.isEmpty()) {
        Box(Modifier.fillMaxSize().testTag("docs.viewer.pdf.empty"), Alignment.Center) {
            Text("This PDF has no pages.", color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        return
    }
    // Pages are actually on screen only past the empty check above.
    LaunchedEffect(open) { onPreviewed() }
    BoxWithConstraints(
        Modifier.fillMaxSize()
            .zoomGestures(zoom, list = true, atTop = { !list.canScrollBackward }, atBottom = { !list.canScrollForward })
            .testTag("docs.viewer.pdf"),
    ) {
        // Pages render at 1.5× the screen width, sharp enough up to about 2× zoom.
        // At least 1: a zero-width constraint made the platform renderers throw/blank.
        val px = with(LocalDensity.current) { (maxWidth.toPx() * 1.5f).toInt().coerceIn(1, 2400) }
        LazyColumn(
            Modifier.fillMaxSize().zoomed(zoom),
            list,
            PaddingValues(Space.sm),
            verticalArrangement = Arrangement.spacedBy(Space.sm),
        ) {
            itemsIndexed(open.ratios) { i, rawRatio ->
                // A corrupt page box can yield 0/NaN/infinite ratios: aspectRatio throws
                // on those, and the render height (width / ratio) can explode. A merely
                // tiny positive ratio explodes it too: pagePx below is coerced to at
                // least 1, so the height cap stops binding once ratio < 1/4096 and the
                // bitmap grows as 1/ratio without bound. No readable page is 4096x
                // taller than wide, so treat that as corrupt like the rest.
                val ratio = rawRatio.takeIf { it.isFinite() && it >= 1f / 4096f && it <= 4096f } ?: 1f
                // Cap the rendered height too, not just the width: a very tall page at
                // 2400px wide is a bitmap hundreds of thousands of pixels high.
                val pagePx = minOf(px, (4096f * ratio).toInt()).coerceAtLeast(1)
                // Keyed by the open document too: a replaced file (same doc, new uri)
                // kept showing the previous document's rendered pages at each index.
                var page by remember(open, i, pagePx) { mutableStateOf<ImageBitmap?>(null) }
                var renderFailed by remember(open, i, pagePx) { mutableStateOf(false) }
                LaunchedEffect(open, i, pagePx) {
                    page = orNull { open.renderPage(i, pagePx) }
                    renderFailed = page == null
                }
                Box(
                    Modifier.fillMaxWidth().aspectRatio(ratio).clip(AppTheme.shapes.tight).background(AppTheme.colors.card).testTag("docs.viewer.page.$i"),
                    Alignment.Center,
                ) {
                    val rendered = page
                    when {
                        rendered != null -> Image(rendered, "Page ${i + 1}", Modifier.fillMaxSize(), contentScale = ContentScale.FillBounds)
                        // Was indistinguishable from still-loading: a blank page forever.
                        renderFailed -> Text(
                            "Couldn't render page ${i + 1}",
                            Modifier.testTag("docs.viewer.page.$i.failed"),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            }
        }
        if (!embedded) ZoomControls(zoom)
    }
}
