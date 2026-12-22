package mitaoemate.features.docs

import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.pdf.PdfRenderer
import android.os.ParcelFileDescriptor
import android.util.LruCache
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.withContext
import mitaoemate.core.Doc
import mitaoemate.data.Docs

internal actual fun openPdfDocument(doc: Doc): PdfDocument = AndroidPdfDocument(Docs.open(doc))

/** An open PDF: page sizes up front, pages rendered one at a time on its own thread (PdfRenderer allows one). */
private class AndroidPdfDocument(fd: ParcelFileDescriptor) : PdfDocument {
    private val executor = Executors.newSingleThreadExecutor()
    private val thread = executor.asCoroutineDispatcher()
    private val cache = object : LruCache<Int, Bitmap>(16 * 1024 * 1024) {
        override fun sizeOf(key: Int, value: Bitmap) = value.byteCount
    }
    private val closed = AtomicBoolean(false)

    private val renderer: PdfRenderer
    override val ratios: List<Float>

    init {
        // A throw here (corrupt file, a page that won't open) used to leak
        // the fd, the renderer and the executor thread: the object never
        // exists, so close() is never called on it.
        var opened: PdfRenderer? = null
        try {
            opened = PdfRenderer(fd)
            ratios = (0 until opened.pageCount).map { i -> opened.openPage(i).use { it.width.toFloat() / it.height } }
            renderer = opened
        } catch (e: Throwable) {
            runCatching { opened?.close() }
            if (opened == null) runCatching { fd.close() }
            executor.shutdown()
            throw e
        }
    }

    override suspend fun renderPage(index: Int, widthPx: Int): ImageBitmap {
        // The caller caps its width from a sanitized ratio, but this recomputes height
        // from the raw one: a zero-width page box (ratio 0) made the height
        // Int.MAX_VALUE and createBitmap threw/OOMed instead of failing the page.
        val ratio = ratios.getOrNull(index)?.takeIf { it.isFinite() && it > 0f } ?: error("invalid page size")
        val width = widthPx.coerceIn(1, 4096)
        val height = (width / ratio).toInt().coerceIn(1, 4096)
        val bitmap = cache.get(index)?.takeIf { it.width >= width } ?: withContext(thread) {
            // Queued behind close()'s renderer.close() on this thread (or the
            // flag set while queued): opening a page then threw from the
            // closed renderer, and caching it kept up to 16 MB of pages alive
            // in a document nothing will show again.
            if (closed.get()) error("document closed")
            renderer.openPage(index).use { page ->
                val rendered = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
                rendered.eraseColor(Color.WHITE)
                page.render(rendered, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
                rendered.also { if (!closed.get()) cache.put(index, it) }
            }
        }
        return bitmap.asImageBitmap()
    }

    /** After any page being rendered, on the same thread. Idempotent: a second close must not throw RejectedExecutionException into disposal. */
    override fun close() {
        if (!closed.compareAndSet(false, true)) return
        cache.evictAll()
        executor.execute { renderer.close() }
        executor.shutdown()
    }
}
