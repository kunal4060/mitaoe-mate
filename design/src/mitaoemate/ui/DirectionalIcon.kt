package mitaoemate.ui

import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.VectorGroup
import androidx.compose.ui.graphics.vector.VectorPath
import mitaoemate.platform.PlatformLock
import mitaoemate.platform.withPlatformLock

private val mirroredCache = mutableMapOf<ImageVector, ImageVector>()
private val mirroredCacheLock = PlatformLock()

// Lucide glyphs are singletons, but a caller mirroring freshly built vectors
// would grow the cache for the process lifetime. Cap it: past the cap the
// oldest copy is evicted and simply rebuilt on next use. (No WeakHashMap —
// common code, iOS.)
private const val MIRRORED_CACHE_CAP = 128

/**
 * A copy of this vector with `autoMirror = true`, so `Icon` flips it horizontally in RTL
 * layouts. The Lucide vectors ship with `autoMirror = false`, so directional glyphs (arrows,
 * chevrons, log-in, external-link, history) would keep pointing the LTR way — a "forward"
 * chevron pointing back, a back arrow pointing forward. Apply only to glyphs whose meaning is
 * a direction; symmetric or rotation glyphs (refresh, clock) must not be mirrored.
 * Copies are cached (bounded, see below), so repeated calls normally
 * return the same instance.
 */
fun ImageVector.autoMirrored(): ImageVector {
    if (autoMirror) return this
    // PlatformLock, not synchronized: this is common code and synchronized is
    // JVM-only, so the iOS targets would not compile.
    return withPlatformLock(mirroredCacheLock) {
        // Refresh recency on a hit (remove + reinsert moves it to the
        // newest end): eviction below takes the first key, so without
        // this the earliest-inserted glyph — a hot chevron — was the
        // first evicted and rebuilt under the lock on its next frame.
        mirroredCache.remove(this)?.let {
            mirroredCache[this] = it
            return@withPlatformLock it
        }
        // Evict only the oldest entry: clearing the whole cache for one new glyph
        // made the next frame rebuild every hot mirrored icon (chevrons included)
        // under the lock, a jank spike for a single cache miss.
        if (mirroredCache.size >= MIRRORED_CACHE_CAP) {
            mirroredCache.keys.firstOrNull()?.let { mirroredCache.remove(it) }
        }
        val mirrored = run {
            val builder = ImageVector.Builder(
                name = "$name.autoMirrored",
                defaultWidth = defaultWidth,
                defaultHeight = defaultHeight,
                viewportWidth = viewportWidth,
                viewportHeight = viewportHeight,
                tintColor = tintColor,
                tintBlendMode = tintBlendMode,
                autoMirror = true,
            )
            // Copy the tree as-is, group transforms/clips and path trims included:
            // flattening (the old copy) silently un-rotated, un-scaled and un-clipped
            // any glyph that was not flat paths under the root, as Lucide's happen to be.
            fun addGroup(group: VectorGroup) {
                builder.addGroup(
                    name = group.name,
                    rotate = group.rotation,
                    pivotX = group.pivotX,
                    pivotY = group.pivotY,
                    scaleX = group.scaleX,
                    scaleY = group.scaleY,
                    translationX = group.translationX,
                    translationY = group.translationY,
                    clipPathData = group.clipPathData,
                )
                for (i in 0 until group.size) {
                    when (val node = group[i]) {
                        is VectorGroup -> addGroup(node)
                        is VectorPath -> builder.addPath(
                            pathData = node.pathData,
                            pathFillType = node.pathFillType,
                            name = node.name,
                            fill = node.fill,
                            fillAlpha = node.fillAlpha,
                            stroke = node.stroke,
                            strokeAlpha = node.strokeAlpha,
                            strokeLineWidth = node.strokeLineWidth,
                            strokeLineCap = node.strokeLineCap,
                            strokeLineJoin = node.strokeLineJoin,
                            strokeLineMiter = node.strokeLineMiter,
                            trimPathStart = node.trimPathStart,
                            trimPathEnd = node.trimPathEnd,
                            trimPathOffset = node.trimPathOffset,
                        )
                    }
                }
                builder.clearGroup()
            }
            addGroup(root)
            builder.build()
        }
        mirroredCache[this] = mirrored
        mirrored
    }
}
