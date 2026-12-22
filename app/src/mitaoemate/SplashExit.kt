package mitaoemate

import android.animation.Animator
import android.animation.AnimatorListenerAdapter
import android.animation.ValueAnimator
import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Rect
import android.os.Handler
import android.os.Looper
import android.graphics.drawable.Drawable
import android.view.View
import android.view.ViewGroup
import android.view.ViewTreeObserver
import android.view.animation.LinearInterpolator
import android.view.animation.PathInterpolator
import android.window.SplashScreenView
import androidx.annotation.RequiresApi
import androidx.compose.ui.graphics.toArgb
import kotlin.math.exp
import kotlin.math.hypot
import kotlin.math.ln
import kotlin.math.roundToInt
import mitaoemate.features.settings.AppIcon

private const val OPEN_MS = 260L

/** Last-resort splash removal if the exit window never draws (see openSplashWindow). */
private const val FALLBACK_REMOVE_MS = 1500L

/** Of [OPEN_MS]: the badge fades within the first ~94 ms, leaving a clear window. */
private const val BADGE_FADE = 0.36f

/** The badge's 108-unit viewport, as drawn in ic_launcher_foreground.xml. */
private const val VIEWPORT = 108f

/**
 * Radius of the largest circle inside the upright cookie badge (rotation 0 in
 * ic_launcher_foreground.xml / splash_badge.xml): its scalloped edge reaches
 * 21.23 units from the viewport centre at its nearest, so the opening stays
 * just inside the badge and never peeks past a scallop valley.
 */
private const val BADGE_RADIUS = 21.2f

/**
 * The system lays an animated splash icon's 108-unit viewport over 1.5 times the icon view, which
 * is the disc (SplashscreenIconDrawableFactory's AdaptiveForegroundDrawable), as a launcher does
 * for an adaptive icon's 72-unit safe zone.
 */
private const val FOREGROUND_PER_ICON = 1.5f

/** Standard ease in log space: opens smoothly through the disc ring and clears ~85% of the screen by ~140 ms. */
private val Grow = PathInterpolator(0.4f, 0f, 0.2f, 1f)

/**
 * The splash's exit (API 31+): the cookie badge grows from its place on the splash into a window
 * onto the app, which stays still underneath. The overlay draws the splash's own background and
 * the system's icon disc around the badge, and the launcher badge inside it, at the icon view's
 * exact place and scale, so nothing moves when it takes over from the splash.
 */
@RequiresApi(31)
internal fun openSplash(splash: SplashScreenView) {
    // Once this listener is set the app owns removing the splash: any throw
    // in the setup below (drawable load, bitmap allocation under memory
    // pressure) must still remove it, not leave the splash stuck over the
    // app or crash the exit.
    try {
        openSplashWindow(splash)
    } catch (_: Throwable) {
        runCatching { splash.remove() }
    }
}

@RequiresApi(31)
private fun openSplashWindow(splash: SplashScreenView) {
    val icon = splash.iconView
    if (!ValueAnimator.areAnimatorsEnabled() || icon == null || icon.width == 0 || icon.height == 0) return splash.remove()
    val at = IntArray(2).also(icon::getLocationInWindow)
    val origin = IntArray(2).also(splash::getLocationInWindow)
    val left = at[0] - origin[0]
    val top = at[1] - origin[1]
    val iconRect = Rect(left, top, left + icon.width, top + icon.height)
    val disc = icon.background
    // The badge's colour follows the app icon picked (AppIcon), read off the disc the system drew.
    val lightBadge = disc?.let { d -> AppIcon.entries.firstOrNull { it.background.toArgb() == d.centerColor(iconRect) }?.lightBadge } ?: false
    val badge = splash.context.getDrawable(if (lightBadge) R.drawable.ic_launcher_foreground_light else R.drawable.ic_launcher_foreground)?.mutate()
        ?: return splash.remove()
    val window = BadgeWindow(splash.context, splash.background, disc, badge, iconRect, splash.width, splash.height)
    // The overlay draws them from here on; the icon stays attached until remove() so its disc
    // bitmap isn't recycled under the overlay.
    splash.background = null
    icon.visibility = View.INVISIBLE
    splash.addView(window, ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
    // Removal exactly once, whichever path reaches it first: the animator
    // ending, or the fallback below if the first draw never lands (window
    // detached before it) and the animator therefore never starts — without
    // it the splash overlay stayed over the app for the process life.
    var removed = false
    fun removeOnce() {
        if (removed) return
        removed = true
        runCatching { splash.remove() }
    }
    val animator = ValueAnimator.ofFloat(0f, 1f).apply {
        duration = OPEN_MS
        // Linear time: the zoom and the fade ease on their own in BadgeWindow.
        interpolator = LinearInterpolator()
        addUpdateListener { window.progress = it.animatedValue as Float }
        // Also after a cancel: the splash never outlives its exit.
        addListener(object : AnimatorListenerAdapter() {
            override fun onAnimationEnd(animation: Animator) = removeOnce()
        })
    }
    // Generous against a slow first frame (the animation itself is OPEN_MS
    // once drawing starts); only a splash that never drew is cut short.
    Handler(Looper.getMainLooper()).postDelayed({ removeOnce() }, FALLBACK_REMOVE_MS)
    // Start the clock once the first frame (including Compose's first layout/draw) has landed, so
    // cold-start frame work doesn't burn through the animation before anything moves.
    var started = false
    window.viewTreeObserver.addOnDrawListener(object : ViewTreeObserver.OnDrawListener {
        override fun onDraw() {
            if (started) return
            started = true
            val listener = this
            window.post {
                if (window.viewTreeObserver.isAlive) window.viewTreeObserver.removeOnDrawListener(listener)
                animator.start()
            }
        }
    })
}

/** The colour at the middle of this drawable laid over [rect]. */
private fun Drawable.centerColor(rect: Rect): Int {
    val pixel = Bitmap.createBitmap(1, 1, Bitmap.Config.ARGB_8888)
    try {
        val canvas = Canvas(pixel)
        canvas.translate(-rect.exactCenterX(), -rect.exactCenterY())
        bounds = rect
        draw(canvas)
        return pixel.getPixel(0, 0)
    } finally {
        // Recycled even when draw/getPixel throws (the caller then removes
        // the splash): the old also{} only ran on the success path.
        pixel.recycle()
    }
}

@SuppressLint("ViewConstructor")
private class BadgeWindow(
    context: Context,
    private val background: Drawable?,
    private val disc: Drawable?,
    badge: Drawable,
    private val iconRect: Rect,
    width: Int,
    height: Int,
) : View(context) {
    private val cx = iconRect.exactCenterX()
    private val cy = iconRect.exactCenterY()

    /** Screen pixels per viewport unit at the start, the icon's own scale. */
    private val unit = iconRect.width() * FOREGROUND_PER_ICON / VIEWPORT

    /**
     * How far the badge grows: until its circle reaches the splash's farthest corner.
     * Floored at 0: on a small splash with a large icon the circle already
     * covers every corner, and a negative log shrank the opening instead of
     * leaving it covering the screen while the badge fades.
     */
    private val logMaxScale = ln(maxOf(hypot(cx, cy), hypot(width - cx, cy), hypot(cx, height - cy), hypot(width - cx, height - cy)) / (BADGE_RADIUS * unit)).coerceAtLeast(0f)

    private val matrix = Matrix()
    private val opening = Path()

    /**
     * The badge drawn once at the icon's own size, as the system drew it; scaled up from there while
     * it fades, where re-rendering the vector at every larger size would cost a bitmap per frame.
     */
    private val badgeBitmap = Bitmap.createBitmap((VIEWPORT * unit).roundToInt().coerceAtLeast(1), (VIEWPORT * unit).roundToInt().coerceAtLeast(1), Bitmap.Config.ARGB_8888).also {
        badge.setBounds(0, 0, it.width, it.height)
        badge.draw(Canvas(it))
    }
    private val badgePaint = Paint(Paint.FILTER_BITMAP_FLAG)

    var progress = 0f
        set(value) {
            field = value
            invalidate()
        }

    init {
        importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
        disc?.bounds = iconRect
    }

    override fun onDraw(canvas: Canvas) {
        val grown = Grow.getInterpolation(progress)
        val scale = unit * exp(logMaxScale * grown)
        // The opening sits a pixel inside the badge, so the badge's soft edge falls on the splash, not the app.
        val inset = 1f / scale
        opening.rewind()
        opening.addCircle(VIEWPORT / 2, VIEWPORT / 2, BADGE_RADIUS - inset, Path.Direction.CW)
        matrix.setTranslate(-VIEWPORT / 2, -VIEWPORT / 2)
        matrix.postScale(scale, scale)
        matrix.postTranslate(cx, cy)
        opening.transform(matrix)
        canvas.save()
        canvas.clipOutPath(opening)
        background?.setBounds(0, 0, width, height)
        background?.draw(canvas)
        disc?.draw(canvas)
        canvas.restore()
        val badgeAlpha = 1 - progress / BADGE_FADE
        if (badgeAlpha <= 0f) return
        // The badge is upright (rotation 0); the bitmap only scales, never turns.
        badgePaint.alpha = (badgeAlpha * 255).roundToInt()
        matrix.setTranslate(-badgeBitmap.width / 2f, -badgeBitmap.height / 2f)
        matrix.postScale(scale / unit, scale / unit)
        matrix.postTranslate(cx, cy)
        canvas.drawBitmap(badgeBitmap, matrix, badgePaint)
    }
}
