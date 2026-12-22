package mitaoemate.features.erp

import mitaoemate.core.WebSession
import mitaoemate.data.Problem
import mitaoemate.data.problemOf

internal enum class ErpRecovery {
    /** Ready for a normal cycle: the next bounce to ERP's login page auto-relogins once. */
    Ready,

    /** Already auto-relogged once without seeing a signed-in page; the next login bounce prompts. */
    AutoRelogin,

    /** Asking the student whether to try signing in again after an automatic re-login bounced. */
    PromptRelogin,
}

internal sealed interface ErpWebPhase {
    /** Asking Rust for a confirmed [WebSession]; [requestId] invalidates superseded jobs. */
    data class Preparing(val requestId: Long, val force: Boolean) : ErpWebPhase

    /** Session is ready, waiting for `AndroidView` to attach the freshly created WebView. */
    data class WaitingForView(val session: WebSession, val recovery: ErpRecovery = ErpRecovery.Ready) : ErpWebPhase

    data class Active(val session: WebSession, val recovery: ErpRecovery = ErpRecovery.Ready) : ErpWebPhase

    data class Failed(val problem: Problem) : ErpWebPhase

    /** Renderer process crashed repeatedly within [ErpWebState.CRASH_COOLDOWN_MS]. */
    data class Crashed(val lastLossMs: Long, val problem: Problem) : ErpWebPhase
}

internal sealed interface ErpWebEvent {
    data object Open : ErpWebEvent
    data object Retry : ErpWebEvent
    data class ViewAttached(val generation: Int) : ErpWebEvent
    data class PrepareSucceeded(val requestId: Long, val session: WebSession) : ErpWebEvent
    data class PrepareFailed(val requestId: Long, val problem: Problem) : ErpWebEvent
    data object LoginPageHit : ErpWebEvent
    data object Authenticated : ErpWebEvent
    data object DismissReloginPrompt : ErpWebEvent
    data object ConfirmRelogin : ErpWebEvent
    data class RenderProcessLost(val flow: String) : ErpWebEvent
}

internal sealed interface ErpWebEffect {
    data object DestroyView : ErpWebEffect
    data object CancelPrepare : ErpWebEffect
    data class Prepare(val requestId: Long, val flowName: String, val force: Boolean) : ErpWebEffect
    data class OpenSession(val session: WebSession) : ErpWebEffect
}

internal data class ErpWebTransition(
    val state: ErpWebState,
    val effects: List<ErpWebEffect> = emptyList(),
)

/**
 * Pure, clock-injected state machine for the in-app ERP WebView session, re-login recovery, and
 * renderer-crash handling.
 */
internal data class ErpWebState(
    val phase: ErpWebPhase = ErpWebPhase.Preparing(requestId = 0L, force = false),
    val viewAttached: Boolean = false,
    val viewGeneration: Int = 0,
    val lastLossMs: Long? = null,
    val nextRequestId: Long = 1L,
) {
    fun reduce(event: ErpWebEvent, nowMs: Long): ErpWebTransition = when (event) {
        // A repeat Open supersedes a plain prepare still in flight (the stale
        // completion is then ignored by requestId), but it must not cancel a
        // relogin prepare (force) and downgrade it to a plain session check.
        ErpWebEvent.Open -> if (phase is ErpWebPhase.Preparing && !phase.force) {
            startPrepare(FLOW_OPEN, force = false)
        } else {
            noOp()
        }

        ErpWebEvent.Retry -> when (phase) {
            is ErpWebPhase.Failed, is ErpWebPhase.Crashed -> startPrepare(FLOW_OPEN, force = false)
            else -> noOp()
        }

        is ErpWebEvent.ViewAttached -> onViewAttached(event.generation)

        is ErpWebEvent.PrepareSucceeded -> onPrepareSucceeded(event.requestId, event.session)

        is ErpWebEvent.PrepareFailed -> onPrepareFailed(event.requestId, event.problem)

        ErpWebEvent.LoginPageHit -> onLoginPageHit()

        ErpWebEvent.Authenticated -> {
            // A signed-in page starts a new recovery cycle; a sign-in alone doesn't (ERP may bounce straight back).
            if (phase is ErpWebPhase.Active && phase.recovery != ErpRecovery.Ready) {
                ErpWebTransition(copy(phase = phase.copy(recovery = ErpRecovery.Ready)))
            } else {
                noOp()
            }
        }

        ErpWebEvent.DismissReloginPrompt -> {
            if (phase is ErpWebPhase.Active && phase.recovery == ErpRecovery.PromptRelogin) {
                ErpWebTransition(copy(phase = phase.copy(recovery = ErpRecovery.AutoRelogin)))
            } else {
                noOp()
            }
        }

        ErpWebEvent.ConfirmRelogin -> when {
            phase is ErpWebPhase.Active && phase.recovery == ErpRecovery.PromptRelogin ->
                startPrepare(FLOW_RELOGIN, force = true)
            else -> noOp()
        }

        is ErpWebEvent.RenderProcessLost -> onRenderProcessLost(event.flow, nowMs)
    }

    private fun onViewAttached(generation: Int): ErpWebTransition {
        if (generation != viewGeneration) return noOp()
        val attached = copy(viewAttached = true)
        return when (val current = phase) {
            is ErpWebPhase.WaitingForView -> ErpWebTransition(
                state = attached.copy(phase = ErpWebPhase.Active(current.session, current.recovery)),
                effects = listOf(ErpWebEffect.OpenSession(current.session)),
            )
            else -> ErpWebTransition(attached)
        }
    }

    private fun onPrepareSucceeded(requestId: Long, session: WebSession): ErpWebTransition {
        val current = phase as? ErpWebPhase.Preparing ?: return noOp()
        if (current.requestId == 0L || current.requestId != requestId) return noOp()
        val recovery = if (current.force) ErpRecovery.AutoRelogin else ErpRecovery.Ready
        return if (viewAttached) {
            ErpWebTransition(
                state = copy(phase = ErpWebPhase.Active(session, recovery)),
                effects = listOf(ErpWebEffect.OpenSession(session)),
            )
        } else {
            ErpWebTransition(copy(phase = ErpWebPhase.WaitingForView(session, recovery)))
        }
    }

    private fun onPrepareFailed(requestId: Long, problem: Problem): ErpWebTransition {
        val current = phase as? ErpWebPhase.Preparing ?: return noOp()
        if (current.requestId == 0L || current.requestId != requestId) return noOp()
        return ErpWebTransition(copy(phase = ErpWebPhase.Failed(problem)))
    }

    private fun onLoginPageHit(): ErpWebTransition {
        val current = phase as? ErpWebPhase.Active ?: return noOp()
        return when (current.recovery) {
            ErpRecovery.Ready -> startPrepare(FLOW_RELOGIN, force = true)
            ErpRecovery.AutoRelogin -> ErpWebTransition(copy(phase = current.copy(recovery = ErpRecovery.PromptRelogin)))
            ErpRecovery.PromptRelogin -> noOp()
        }
    }

    private fun onRenderProcessLost(flow: String, nowMs: Long): ErpWebTransition {
        // A page that keeps crashing stops here instead of looping.
        val repeated = lastLossMs != null && (nowMs - lastLossMs) in 0L until CRASH_COOLDOWN_MS
        val reset = copy(viewAttached = false, viewGeneration = viewGeneration + 1, lastLossMs = nowMs)
        if (repeated) {
            val cancel = if (phase is ErpWebPhase.Preparing && phase.requestId > 0L) listOf(ErpWebEffect.CancelPrepare) else emptyList()
            val problem = problemOf(IllegalStateException("ERP stopped responding"), flow)
            return ErpWebTransition(
                state = reset.copy(phase = ErpWebPhase.Crashed(lastLossMs = nowMs, problem = problem)),
                effects = listOf(ErpWebEffect.DestroyView) + cancel,
            )
        }
        return when (phase) {
            is ErpWebPhase.Active -> reset.startPrepare(FLOW_OPEN, force = false, prefixEffects = listOf(ErpWebEffect.DestroyView))
            is ErpWebPhase.Preparing,
            is ErpWebPhase.WaitingForView,
            is ErpWebPhase.Failed,
            is ErpWebPhase.Crashed,
            -> ErpWebTransition(reset, listOf(ErpWebEffect.DestroyView))
        }
    }

    private fun startPrepare(
        flowName: String,
        force: Boolean,
        prefixEffects: List<ErpWebEffect> = emptyList(),
    ): ErpWebTransition {
        val cancel = if (phase is ErpWebPhase.Preparing && phase.requestId > 0L) listOf(ErpWebEffect.CancelPrepare) else emptyList()
        val requestId = nextRequestId
        return ErpWebTransition(
            state = copy(
                phase = ErpWebPhase.Preparing(requestId = requestId, force = force),
                nextRequestId = requestId + 1L,
            ),
            effects = prefixEffects + cancel + ErpWebEffect.Prepare(requestId, flowName, force),
        )
    }

    private fun noOp() = ErpWebTransition(this)

    companion object {
        const val CRASH_COOLDOWN_MS = 30_000L
        const val FLOW_OPEN = "erp.open"
        const val FLOW_RELOGIN = "erp.relogin"
    }
}
