package mitaoemate.themes.nothing

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathBuilder
import androidx.compose.ui.unit.dp
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin

// Drawn in black and recoloured by `Icon(tint = ...)`, like the Lucide vectors they replace.
private val Ink = SolidColor(Color.Black)
private const val VIEWPORT = 24f
private const val DOT_R = 1.3f
private const val STROKE = 1.7f

/**
 * Dot-matrix technical glyphs for feature and nav ids: uniform round dots plus crisp round-capped
 * lines on a 24-unit grid. Built once per id on first use.
 */
internal object NothingIcons {
    private val aliases = mapOf(
        "p_tt" to "timetable",
        "p_att" to "attendance",
        "p_more" to "more",
        "erp" to "erp",
    )

    // Built eagerly in object init (class-init is thread-safe): a lazy
    // mutableMap cache races if iconOverride is ever called off the main
    // thread, and there are only a handful of glyphs to build.
    private val built: Map<String, ImageVector> =
        Glyphs.mapValues { (key, spec) -> buildGlyph(key, spec) }

    fun forId(featureId: String): ImageVector? = built[aliases[featureId] ?: featureId]
}

private class GlyphScope {
    val dots = PathBuilder()
    val lines = PathBuilder()

    fun dot(x: Float, y: Float, r: Float = DOT_R) {
        dots.moveTo(x - r, y)
        dots.arcToRelative(r, r, 0f, isMoreThanHalf = true, isPositiveArc = false, dx1 = r * 2f, dy1 = 0f)
        dots.arcToRelative(r, r, 0f, isMoreThanHalf = true, isPositiveArc = false, dx1 = -r * 2f, dy1 = 0f)
        dots.close()
    }

    /** [count] dots on a circle, starting at [startDeg] (0 = 3 o'clock, clockwise). */
    fun dotRing(cx: Float, cy: Float, radius: Float, count: Int, r: Float = DOT_R, startDeg: Float = -90f) {
        for (i in 0 until count) {
            val a = (startDeg + i * 360f / count).toDouble() * (PI / 180.0)
            dot(cx + radius * cos(a).toFloat(), cy + radius * sin(a).toFloat(), r)
        }
    }

    /** Open polyline through x,y pairs. */
    fun line(vararg xy: Float) {
        require(xy.size >= 4 && xy.size % 2 == 0) { "line needs at least two x,y points" }
        lines.moveTo(xy[0], xy[1])
        for (i in 2 until xy.size step 2) lines.lineTo(xy[i], xy[i + 1])
    }

    fun ring(cx: Float, cy: Float, r: Float) {
        lines.moveTo(cx - r, cy)
        lines.arcToRelative(r, r, 0f, isMoreThanHalf = true, isPositiveArc = false, dx1 = r * 2f, dy1 = 0f)
        lines.arcToRelative(r, r, 0f, isMoreThanHalf = true, isPositiveArc = false, dx1 = -r * 2f, dy1 = 0f)
        lines.close()
    }

    fun frame(left: Float, top: Float, right: Float, bottom: Float, radius: Float) {
        lines.moveTo(left + radius, top)
        lines.lineTo(right - radius, top)
        lines.arcTo(radius, radius, 0f, isMoreThanHalf = false, isPositiveArc = true, x1 = right, y1 = top + radius)
        lines.lineTo(right, bottom - radius)
        lines.arcTo(radius, radius, 0f, isMoreThanHalf = false, isPositiveArc = true, x1 = right - radius, y1 = bottom)
        lines.lineTo(left + radius, bottom)
        lines.arcTo(radius, radius, 0f, isMoreThanHalf = false, isPositiveArc = true, x1 = left, y1 = bottom - radius)
        lines.lineTo(left, top + radius)
        lines.arcTo(radius, radius, 0f, isMoreThanHalf = false, isPositiveArc = true, x1 = left + radius, y1 = top)
        lines.close()
    }

    fun stroke(block: PathBuilder.() -> Unit) {
        lines.block()
    }
}

private fun glyph(block: GlyphScope.() -> Unit): GlyphScope.() -> Unit = block

private fun buildGlyph(name: String, spec: GlyphScope.() -> Unit): ImageVector {
    val scope = GlyphScope().apply(spec)
    return ImageVector.Builder(
        name = "Nothing.$name",
        defaultWidth = 24.dp,
        defaultHeight = 24.dp,
        viewportWidth = VIEWPORT,
        viewportHeight = VIEWPORT,
        // Only the od exit arrow's meaning is a direction; in RTL it must
        // point out of the gate the other way. The rest are objects.
        autoMirror = name == "od",
    )
        .addPath(
            pathData = scope.lines.nodes,
            stroke = Ink,
            strokeLineWidth = STROKE,
            strokeLineCap = StrokeCap.Round,
            strokeLineJoin = StrokeJoin.Round,
        )
        .addPath(pathData = scope.dots.nodes, fill = Ink)
        .build()
}

private val Glyphs: Map<String, GlyphScope.() -> Unit> = mapOf(
    // Schedule: time column of dots, class blocks as bars.
    "timetable" to glyph {
        frame(3f, 4f, 21f, 20f, 3.5f)
        line(9.5f, 4f, 9.5f, 20f)
        dot(6.25f, 8.5f)
        dot(6.25f, 12f)
        dot(6.25f, 15.5f)
        line(13f, 8.5f, 17.5f, 8.5f)
        line(13f, 12f, 15f, 12f)
        line(13f, 15.5f, 17.5f, 15.5f)
    },
    // Check inside a ring of LEDs.
    "attendance" to glyph {
        dotRing(12f, 12f, 8.6f, 12, r = 1.1f)
        line(8f, 12.5f, 11f, 15.5f, 16.5f, 9f)
    },
    "more" to glyph {
        for (y in floatArrayOf(5f, 12f, 19f)) {
            for (x in floatArrayOf(5f, 12f, 19f)) dot(x, y, 1.9f)
        }
    },
    // Gear: hub ring with eight dot teeth.
    "settings" to glyph {
        ring(12f, 12f, 3.4f)
        dotRing(12f, 12f, 8.2f, 8, r = 1.6f, startDeg = -67.5f)
    },
    // Answer sheet with a marked bubble.
    "exams" to glyph {
        frame(5f, 3f, 19f, 21f, 3f)
        line(8.5f, 8f, 15.5f, 8f)
        line(8.5f, 11.5f, 13f, 11.5f)
        dot(9f, 16f, 1.2f)
        dot(12f, 16f, 1.2f)
        ring(15.2f, 16f, 1.8f)
    },
    // Rising dot-matrix bar chart on a baseline.
    "marks" to glyph {
        line(3.5f, 20.5f, 20.5f, 20.5f)
        val rows = floatArrayOf(16.5f, 12.5f, 8.5f, 4.5f)
        floatArrayOf(6f, 10f, 14f, 18f).forEachIndexed { col, x ->
            for (row in 0..col) dot(x, rows[row], 1.35f)
        }
    },
    // Medal with ribbon.
    "grades" to glyph {
        ring(12f, 9.5f, 5.5f)
        dot(12f, 9.5f, 1.7f)
        line(8.6f, 13.8f, 7f, 21f, 12f, 18.5f, 17f, 21f, 15.4f, 13.8f)
    },
    "calendar" to glyph {
        frame(3f, 5f, 21f, 21f, 3.5f)
        line(8f, 3f, 8f, 7f)
        line(16f, 3f, 16f, 7f)
        line(3f, 10.5f, 21f, 10.5f)
        dot(7.5f, 14.25f)
        dot(12f, 14.25f)
        dot(16.5f, 14.25f)
        dot(7.5f, 17.75f)
        dot(12f, 17.75f)
        ring(16.5f, 17.75f, 1.9f)
    },
    "docs" to glyph {
        line(3f, 5.5f, 9f, 5.5f, 11f, 7.5f, 21f, 7.5f, 21f, 19f, 3f, 19f, 3f, 5.5f)
        dot(8f, 13.25f)
        dot(12f, 13.25f)
        dot(16f, 13.25f)
    },
    "profile" to glyph {
        ring(12f, 8f, 4f)
        dot(12f, 8f, 1.2f)
        stroke {
            moveTo(4.5f, 20.5f)
            curveTo(4.5f, 16.5f, 8f, 14.5f, 12f, 14.5f)
            curveTo(16f, 14.5f, 19.5f, 16.5f, 19.5f, 20.5f)
        }
    },
    // Portal window: header LEDs above content bars.
    "erp" to glyph {
        frame(3f, 4f, 21f, 20f, 3.5f)
        line(3f, 8.5f, 21f, 8.5f)
        dot(6f, 6.25f, 0.9f)
        dot(8.5f, 6.25f, 0.9f)
        dot(11f, 6.25f, 0.9f)
        line(7f, 12.5f, 17f, 12.5f)
        line(7f, 16f, 12.5f, 16f)
        dot(16.5f, 16f, 1.2f)
    },
    // Open book with dotted lines of text.
    "course-registered" to glyph {
        line(12f, 6.5f, 12f, 20f)
        line(12f, 6.5f, 8f, 4.8f, 3f, 5.2f, 3f, 18.8f, 8f, 18.4f, 12f, 20f)
        line(12f, 6.5f, 16f, 4.8f, 21f, 5.2f, 21f, 18.8f, 16f, 18.4f, 12f, 20f)
        for (y in floatArrayOf(9.5f, 13f)) {
            dot(6.5f, y, 1f)
            dot(17.5f, y, 1f)
        }
    },
    // Wallet with a dot clasp and a coin slot of LEDs.
    "fees" to glyph {
        frame(3f, 6f, 21f, 19f, 3.5f)
        line(3f, 10f, 21f, 10f)
        dot(17f, 14.5f, 1.4f)
        dot(6.5f, 14.5f, 1f)
        dot(10f, 14.5f, 1f)
    },
    // Bell with a dotted clapper arc.
    "notices" to glyph {
        stroke {
            moveTo(6f, 18f)
            curveTo(6f, 12f, 7f, 5.5f, 12f, 5.5f)
            curveTo(17f, 5.5f, 18f, 12f, 18f, 18f)
        }
        line(4.5f, 18f, 19.5f, 18f)
        dot(12f, 3.8f, 1.1f)
        dot(9.5f, 20.8f, 1f)
        dot(12f, 21.4f, 1.2f)
        dot(14.5f, 20.8f, 1f)
    },
    // Gate pass: door frame, exit arrow, LED studs on the post.
    "od" to glyph {
        frame(4f, 3.5f, 15f, 20.5f, 2.5f)
        dot(7f, 7f, 1f)
        dot(7f, 12f, 1f)
        dot(7f, 17f, 1f)
        line(10.5f, 12f, 20.5f, 12f)
        line(17f, 8.5f, 20.5f, 12f, 17f, 15.5f)
    },
    // ID card: photo ring, name bars, chip dots.
    "admit-card" to glyph {
        frame(2.5f, 5f, 21.5f, 19f, 3f)
        ring(8f, 11f, 2.6f)
        dot(8f, 11f, 1f)
        line(13.5f, 9.5f, 18.5f, 9.5f)
        line(13.5f, 12.5f, 17f, 12.5f)
        dot(6f, 16.2f, 1f)
        dot(9.5f, 16.2f, 1f)
        dot(13f, 16.2f, 1f)
        dot(16.5f, 16.2f, 1f)
    },
    // House outline with an LED window and door studs.
    "dashboard" to glyph {
        line(3.5f, 11f, 12f, 3.5f, 20.5f, 11f)
        line(6f, 9.5f, 6f, 20.5f, 18f, 20.5f, 18f, 9.5f)
        dot(12f, 12f, 1.5f)
        dot(10f, 17f, 1f)
        dot(14f, 17f, 1f)
    },
    // Clipboard list: LED checkboxes beside ruled rows.
    "assignments" to glyph {
        frame(5f, 3f, 19f, 21f, 3f)
        dot(8.5f, 8f, 1.2f)
        line(11.5f, 8f, 16f, 8f)
        dot(8.5f, 12.5f, 1.2f)
        line(11.5f, 12.5f, 16f, 12.5f)
        ring(8.5f, 17f, 1.6f)
        line(11.5f, 17f, 14.5f, 17f)
    },
    // Registration sheet with a marked bubble and tick.
    "exam-registration" to glyph {
        frame(5f, 3f, 19f, 21f, 3f)
        line(8.5f, 7.5f, 15.5f, 7.5f)
        ring(12f, 14.5f, 4f)
        line(9.8f, 14.5f, 11.4f, 16.2f, 14.4f, 12.6f)
    },
    // Briefcase with a dot clasp.
    "placement" to glyph {
        frame(3f, 8f, 21f, 20f, 3f)
        line(9f, 8f, 9f, 5.5f, 15f, 5.5f, 15f, 8f)
        line(3f, 13f, 9f, 13f)
        line(15f, 13f, 21f, 13f)
        dot(12f, 13f, 1.5f)
        dot(7f, 17f, 1f)
        dot(17f, 17f, 1f)
    },
    // Pencil over a dotted writing line.
    "write" to glyph {
        line(4.5f, 19.5f, 6f, 14.5f, 16.5f, 4f, 20f, 7.5f, 9.5f, 18f, 4.5f, 19.5f)
        line(14f, 6.5f, 17.5f, 10f)
        dot(5f, 22f, 1f)
        dot(9f, 22f, 1f)
        dot(13f, 22f, 1f)
    },
    // Mentor head and shoulders with an LED star cluster.
    "mentor" to glyph {
        ring(10f, 9f, 3.8f)
        dot(10f, 9f, 1.2f)
        stroke {
            moveTo(3.5f, 20.5f)
            curveTo(3.5f, 16.5f, 6.5f, 14.5f, 10f, 14.5f)
            curveTo(13f, 14.5f, 15.5f, 16f, 16.5f, 18.5f)
        }
        dot(18.5f, 5f, 1.4f)
        dot(15.5f, 8f, 1f)
        dot(20.5f, 9f, 1f)
    },
    // Flag on a pole with LED finial and hoist studs.
    "grievance" to glyph {
        line(6f, 21.5f, 6f, 4f)
        line(6f, 5.5f, 18.5f, 5.5f, 15.5f, 9.5f, 18.5f, 13.5f, 6f, 13.5f)
        dot(6f, 3.2f, 1.2f)
        dot(9.5f, 17.5f, 1f)
        dot(13f, 17.5f, 1f)
    },
    // Speech bubble with a row of LED dots.
    "feedback" to glyph {
        frame(3f, 4f, 21f, 16f, 4f)
        line(8f, 16f, 6f, 20.5f, 12f, 16f)
        dot(8f, 10f, 1.3f)
        dot(12f, 10f, 1.3f)
        dot(16f, 10f, 1.3f)
    },
    // Student record: photo ring, detail bars, chip dots.
    "student-detail" to glyph {
        frame(4f, 3f, 20f, 21f, 3f)
        ring(9f, 9.5f, 2.6f)
        dot(9f, 9.5f, 1f)
        line(14f, 8f, 17.5f, 8f)
        line(14f, 11.5f, 17.5f, 11.5f)
        line(7f, 16f, 17f, 16f)
        dot(8f, 19f, 1f)
        dot(12f, 19f, 1f)
        dot(16f, 19f, 1f)
    },
    // Wrapped: gift box with a dotted ribbon cross and bow studs.
    "wrapped" to glyph {
        frame(4.5f, 9.5f, 19.5f, 20.5f, 2f)
        line(3f, 9.5f, 21f, 9.5f)
        line(12f, 9.5f, 12f, 20.5f)
        dot(8.5f, 6f, 1.5f)
        dot(15.5f, 6f, 1.5f)
        dot(12f, 7.5f, 1.2f)
    },
)
