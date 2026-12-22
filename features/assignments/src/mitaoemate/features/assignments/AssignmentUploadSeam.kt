package mitaoemate.features.assignments

/**
 * Assignment Upload UI seam (Kunal's order, 22 Dec 2026: submit-wale kaam
 * app se asli submit hon; payment kabhi nahi).
 *
 * The write path itself lives in Rust (`erp-client::assignment_upload`):
 * served-form discovery, printed size/type rules plus the app hard cap,
 * one confirmation = one multipart POST, unknown outcome never retried.
 * This file is only the UI contract a screen binds to — picker seam,
 * confirmation state machine, demo gating — so the screen cannot invent
 * a second submit path or a retry button the core does not offer.
 *
 * Demo accounts never submit: [ASSIGNMENT_UPLOAD_DEMO_ENABLED] is false
 * and [AssignmentUploadFlow.prepare] refuses on a demo account before
 * anything else, mirroring the Rust preparation gate.
 */
internal const val ASSIGNMENT_UPLOAD_DEMO_ENABLED = false

/** One file handed over by the platform picker. Bytes are read by the host. */
class PickedAssignmentFile(
    val fileName: String,
    val bytes: ByteArray,
) {
    val sizeBytes: Int get() = bytes.size
}

/**
 * Platform file-picker seam: the host shows the system picker and calls
 * back with the picked file, or null when the student cancels. The
 * screen never reads storage itself and never trusts a picker-reported
 * content type — the Rust core derives it from the extension.
 */
fun interface AssignmentFilePicker {
    fun pick(onPicked: (PickedAssignmentFile?) -> Unit)
}

/** What the confirmation step shows: chosen printed labels, file, printed rules. */
data class AssignmentUploadSummary(
    /** (field label, chosen printed label) in served order, e.g. Subject → … */
    val choices: List<Pair<String, String>>,
    val fileName: String,
    val fileBytes: Int,
    /** Printed rule sentences verbatim; empty when the ERP printed none. */
    val printedNotes: List<String>,
    val printedConstraintsFound: Boolean,
    val effectiveMaxBytes: Int,
)

/** Terminal outcomes, mirroring `erp_client::assignment_upload`. */
enum class AssignmentUploadOutcome {
    Confirmed,
    AlreadySubmitted,
    RejectedByErp,
    /** Sent (or maybe sent), outcome unknown: check Assignment Marks, never resubmit blind. */
    Unconfirmed,
    /** Provably nothing was sent: may prepare again, fresh confirmation only. */
    NotSent,
}

enum class AssignmentUploadPhase {
    Idle,
    /** Demo account: upload disabled, no picker, no confirmation. */
    DisabledDemo,
    AwaitingConfirmation,
    Submitting,
    Done,
}

/**
 * Confirmation state machine for one prepared upload.
 *
 * [confirm] returns true exactly once — double-taps and replayed UI
 * events return false and send nothing. After an outcome the flow is
 * terminal: there is no retry transition from any outcome. Only
 * [AssignmentUploadOutcome.NotSent] and
 * [AssignmentUploadOutcome.RejectedByErp] may start a fresh preparation
 * (a new flow, a new confirmation); an unconfirmed outcome sends the
 * student to Assignment Marks instead.
 */
class AssignmentUploadFlow {
    var phase: AssignmentUploadPhase = AssignmentUploadPhase.Idle
        private set
    var summary: AssignmentUploadSummary? = null
        private set
    var outcome: AssignmentUploadOutcome? = null
        private set

    /** True only while the student may still confirm this preparation. */
    val canConfirm: Boolean get() = phase == AssignmentUploadPhase.AwaitingConfirmation

    /**
     * A validated preparation (Rust core) is ready to show for
     * confirmation. On a demo account this refuses and disables the
     * flow, whatever the summary says.
     */
    fun prepare(summary: AssignmentUploadSummary, demoAccount: Boolean): Boolean {
        if (phase != AssignmentUploadPhase.Idle) return false
        if (demoAccount && !ASSIGNMENT_UPLOAD_DEMO_ENABLED) {
            phase = AssignmentUploadPhase.DisabledDemo
            return false
        }
        // Fail closed on a summary that contradicts itself, even though
        // the Rust core validated it: an empty/oversize file or a blank
        // name must never reach the one confirmation. The same goes for
        // missing choices — confirming without seeing which subject /
        // assignment the file goes to is a blind submit. Stays Idle, so
        // a corrected preparation can still be offered.
        if (summary.fileName.isBlank() ||
            summary.fileBytes !in 1..summary.effectiveMaxBytes ||
            summary.choices.isEmpty() ||
            summary.choices.any { (label, chosen) -> label.isBlank() || chosen.isBlank() }
        ) return false
        this.summary = summary
        phase = AssignmentUploadPhase.AwaitingConfirmation
        return true
    }

    /**
     * The one confirmation. True exactly once per preparation; the
     * caller then runs the single Rust submit. Every later call —
     * double-tap, replay, confirm after cancel — returns false.
     */
    fun confirm(): Boolean {
        if (!canConfirm) return false
        phase = AssignmentUploadPhase.Submitting
        return true
    }

    /** Abandon before confirming. After confirming there is nothing to cancel. */
    fun cancel() {
        if (phase == AssignmentUploadPhase.AwaitingConfirmation) {
            summary = null
            phase = AssignmentUploadPhase.Idle
        }
    }

    /** Record the terminal outcome of the one POST. */
    fun onOutcome(outcome: AssignmentUploadOutcome) {
        if (phase != AssignmentUploadPhase.Submitting) return
        this.outcome = outcome
        phase = AssignmentUploadPhase.Done
    }

    /** No outcome ever retries automatically, and the UI offers no retry. */
    val mayRetryAutomatically: Boolean get() = false

    /**
     * Whether the student may prepare a fresh upload after this
     * outcome: only when nothing was sent or the ERP plainly refused.
     * Unconfirmed/already-submitted/confirmed go to Assignment Marks.
     */
    val mayPrepareAgain: Boolean
        get() = outcome == AssignmentUploadOutcome.NotSent ||
            outcome == AssignmentUploadOutcome.RejectedByErp

    /** Student-facing line for the terminal state; null before Done. */
    fun outcomeMessage(): String? = when (outcome) {
        null -> null
        AssignmentUploadOutcome.Confirmed -> "Assignment submitted."
        AssignmentUploadOutcome.AlreadySubmitted ->
            "ERP already has a submission for this assignment. Check Assignment Marks."
        AssignmentUploadOutcome.RejectedByErp ->
            "ERP refused the submission. Fix the cause and prepare it again."
        AssignmentUploadOutcome.Unconfirmed ->
            "Submission could not be confirmed. Check Assignment Marks in ERP before submitting again."
        AssignmentUploadOutcome.NotSent ->
            "Nothing was sent. Check your connection and prepare it again."
    }
}
