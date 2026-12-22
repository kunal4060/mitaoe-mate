package mitaoemate.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.spring
import androidx.compose.runtime.*
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import mitaoemate.ui.system.isReducedMotion

@Stable
class PillEdges internal constructor(start: Float) {
    // A NaN start (empty pager, indexOf miss) would poison both edges for the
    // lifetime of the composition; Animatable never recovers from NaN.
    // Clamp magnitude too: a finite-but-huge start makes right = start + 1
    // overflow to Infinity (covered() then returns 0 forever) and a spring
    // toward 1e38 overflows its velocity to NaN. No pager has a million pages.
    private val safeStart = if (start.isFinite()) start.coerceIn(-1_000_000f, 1_000_000f) else 0f
    val left = Animatable(safeStart)
    val right = Animatable(safeStart + 1f)

    fun covered(index: Int): Float {
        if (!left.value.isFinite() || !right.value.isFinite()) return 0f
        return (minOf(right.value, index + 1f) - maxOf(left.value, index.toFloat())).coerceIn(0f, 1f)
    }
}

@Composable
fun rememberPillEdges(position: () -> Float): PillEdges {
    val at by rememberUpdatedState(position)
    val reduced = isReducedMotion()
    val latestReduced by rememberUpdatedState(reduced)
    val edges = remember { PillEdges(at()) }
    // Reduced motion turning on mid-spring: the snapshotFlow below only snaps
    // on the next position change, so a settled pager kept springing to its
    // target. Snap (which also cancels the springs) the moment it turns on.
    LaunchedEffect(edges, reduced) {
        if (reduced) {
            val p = at()
            if (p.isFinite()) {
                val clamped = p.coerceIn(-1_000_000f, 1_000_000f)
                // Child jobs, one per edge (the collector below does the same):
                // a snapTo in this effect itself can be cancelled by the
                // collector's retarget job, and that CancellationException
                // would skip the right edge's snap — leaving the pill the
                // wrong width until the next position change.
                launch { edges.left.snapTo(clamped) }
                launch { edges.right.snapTo(clamped + 1f) }
            }
        }
    }
    // Every frame of a swipe retargets the springs, so the pill follows the finger, not the settle.
    LaunchedEffect(edges) {
        var leftJob: Job? = null
        var rightJob: Job? = null
        snapshotFlow { at() }.collect { raw ->
            // NaN != NaN, so snapshotFlow would re-emit it forever and animateTo(NaN)
            // corrupts the edges; skip non-finite positions entirely.
            if (!raw.isFinite()) return@collect
            val p = raw.coerceIn(-1_000_000f, 1_000_000f)
            // Cancel the previous retarget before launching the next: under
            // main-thread jank the queued launches otherwise ran in order,
            // chasing stale positions frame by frame. Snaps go through child
            // jobs too — a snapTo in the collector itself could be cancelled
            // by the reduced-motion snap above, and that CancellationException
            // would kill this collector (and the pill) for good.
            leftJob?.cancel()
            rightJob?.cancel()
            if (latestReduced) {
                leftJob = launch { edges.left.snapTo(p) }
                rightJob = launch { edges.right.snapTo(p + 1f) }
            } else {
                val forward = p > edges.left.value
                // Re-check inside the job: it may only start after reduced
                // motion turned on and the snap above already ran, and an
                // animateTo started then would spring despite the setting
                // (the snap cannot cancel a job that had not begun).
                leftJob = launch {
                    if (latestReduced) edges.left.snapTo(p)
                    else edges.left.animateTo(p, if (forward) PillTrail else PillLead)
                }
                rightJob = launch {
                    if (latestReduced) edges.right.snapTo(p + 1f)
                    else edges.right.animateTo(p + 1f, if (forward) PillLead else PillTrail)
                }
            }
        }
    }
    return edges
}

private val PillLead = spring<Float>(dampingRatio = 0.8f, stiffness = 900f)

private val PillTrail = spring<Float>(dampingRatio = 0.9f, stiffness = 380f)
