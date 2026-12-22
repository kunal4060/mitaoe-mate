package mitaoemate.features.write

/**
 * Write-action hub catalog (Kunal's order, 22 Dec 2026: submit-wale
 * kaam app se asli submit hon; payment kabhi nahi).
 *
 * This is only the hub seam: the list of ERP write actions the app
 * will offer, each with its verbatim menu label and menu path from
 * the real-structure recon (docs/REAL-STRUCTURE-ANALYSIS-22DEC.md).
 * The per-action write paths live in Rust (`erp-client`) on the
 * form-discovery pattern — served form verbatim, confirmation
 * summary, one confirmation = one POST, unknown outcome never
 * retried (docs/WRITE-ACTIONS-CAPTURE-22DEC.md and the per-action
 * `docs/*-WRITE*.md` capture docs). This file invents no form
 * field, option or wording for any action.
 *
 * Every action is [WriteActionAvailability.FormCapturePending]:
 * no form has been captured from the real ERP yet, so nothing here
 * can be opened, filled or submitted — demo or real account alike.
 * Enabling an action means adding a new availability state after
 * its form capture and FFI wiring land, never flipping a boolean
 * on this catalog.
 *
 * Payment actions are absent entirely, not disabled: there is no
 * catalog entry a payment label could bind to, and
 * [isExcludedPaymentLabel] is the fail-closed guard the catalog is
 * checked against (mirrors the Rust `EXCLUDED_WRITE_LABELS`).
 * Fees stay read-only display in the fees feature.
 */

/** Why a write action cannot be used yet. Only one state exists. */
sealed interface WriteActionAvailability {
    /**
     * The ERP form behind this action has not been captured, so the
     * app does not know its fields and must not offer to fill or
     * submit it. The honest student-facing state.
     */
    data object FormCapturePending : WriteActionAvailability
}

/** Hub grouping, in display order. */
enum class WriteActionGroup(val title: String) {
    AttendanceAndLeave("Attendance & leave"),
    FeedbackAndGrievance("Feedback & grievance"),
    CertificatesAndDocuments("Certificates & documents"),
    Applications("Applications"),
    Registration("Registration"),
}

/**
 * One ERP write action as the hub lists it. [menuLabel] and
 * [menuPath] are verbatim from the recon; [title] is the
 * student-facing name (identical to [menuLabel] unless the menu
 * label alone would not say what the action is).
 */
data class WriteAction(
    /** Stable hub id: routes, test tags, log src. Never reused. */
    val id: String,
    val title: String,
    val menuLabel: String,
    val menuPath: String,
    val group: WriteActionGroup,
    val availability: WriteActionAvailability = WriteActionAvailability.FormCapturePending,
) {
    /** Nothing in the hub opens until its form is captured and wired. */
    val canOpen: Boolean get() = false

    /** Nothing in the hub submits; there is no submit path to reach. */
    val canSubmit: Boolean get() = false

    /** Short state chip on the hub row. */
    val stateLabel: String get() = WRITE_CAPTURE_PENDING_CHIP

    /** Honest row supporting line: where it lives, why it is off. */
    val stateNote: String
        get() {
            // The verbatim menu label rides along only when the title
            // is not already that label (grievance: "Transaction").
            val where = if (menuLabel == title) menuPath else "$menuPath > $menuLabel"
            return "$where — $WRITE_CAPTURE_PENDING_NOTE"
        }
}

const val WRITE_HUB_TITLE = "Apply & submit"
const val WRITE_CAPTURE_PENDING_CHIP = "Capture pending"
const val WRITE_CAPTURE_PENDING_NOTE =
    "form capture pending — this ERP form hasn't been captured yet, " +
        "so it can't be filled or submitted from the app."
const val WRITE_HUB_INTRO =
    "These ERP forms will be submittable from the app once each form is " +
        "captured and verified. Until then every action stays disabled — " +
        "nothing here can be opened or submitted, and no form is guessed."
const val WRITE_HUB_PAYMENT_NOTE =
    "Payment is never done in the app: fee payment stays on the ERP " +
        "portal, and no payment action is listed here."

/**
 * Payment-adjacent ERP menu labels that must never become hub
 * actions (verbatim from the recon). Kept only so the catalog can
 * be checked against them; never rendered.
 */
internal val EXCLUDED_PAYMENT_LABELS = listOf(
    "Apply for Exam Fees",
    "Online Payment",
    "Payment History",
)

/**
 * Fail-closed payment-label matcher: case, extra whitespace and
 * punctuation differences do not slip a payment label past it, and
 * any label merely containing a payment word is excluded. A false
 * positive only keeps an action out of the hub; a false negative
 * would put payment in the app, so this errs closed.
 */
fun isExcludedPaymentLabel(label: String): Boolean {
    val normalized = label.lowercase()
        .replace(Regex("[^a-z0-9]+"), " ")
        .trim()
    if (normalized.isEmpty()) return true
    if (EXCLUDED_PAYMENT_LABELS.any {
            it.lowercase().replace(Regex("[^a-z0-9]+"), " ").trim() == normalized
        }
    ) {
        return true
    }
    val words = normalized.split(" ").toSet()
    return words.any { it in PAYMENT_WORDS }
}

private val PAYMENT_WORDS = setOf(
    "pay", "payment", "payments", "fee", "fees", "billing", "checkout",
)

/**
 * The hub catalog, grouped in display order. Menu labels/paths are
 * verbatim from docs/REAL-STRUCTURE-ANALYSIS-22DEC.md; the
 * per-action capture docs name the Rust seam behind each one.
 * "EXAM REGISTRATION" is deliberately not listed: its write path
 * is out of scope until a separate order and capture
 * (docs/REGISTRATION-WRITE-CAPTURE.md).
 */
val writeActionCatalog: List<WriteAction> = listOf(
    WriteAction(
        id = "od-apply",
        title = "OD Apply by Student",
        menuLabel = "OD Apply by Student",
        menuPath = "Academic > Attendance Management",
        group = WriteActionGroup.AttendanceAndLeave,
    ),
    WriteAction(
        id = "hostel-leave-apply",
        title = "Hostel Leave Apply",
        menuLabel = "Hostel Leave Apply",
        menuPath = "Academic > Student Related",
        group = WriteActionGroup.AttendanceAndLeave,
    ),
    WriteAction(
        id = "feedback-submission",
        title = "Feedback Submission",
        menuLabel = "Feedback Submission",
        menuPath = "Academic > FeedBack",
        group = WriteActionGroup.FeedbackAndGrievance,
    ),
    WriteAction(
        id = "student-course-feedback",
        title = "Student Course Feedback",
        menuLabel = "Student Course Feedback",
        menuPath = "Academic > Student Related",
        group = WriteActionGroup.FeedbackAndGrievance,
    ),
    WriteAction(
        id = "grievance",
        title = "Grievance Redressal",
        menuLabel = "Transaction",
        menuPath = "Administration > Grievance Redressal",
        group = WriteActionGroup.FeedbackAndGrievance,
    ),
    WriteAction(
        id = "bonafide",
        title = "Apply for Bonafide Certificate",
        menuLabel = "Apply for Bonafide Certificate",
        menuPath = "Academic > Student Related",
        group = WriteActionGroup.CertificatesAndDocuments,
    ),
    WriteAction(
        id = "document-upload",
        title = "Document Upload",
        menuLabel = "Document Upload",
        menuPath = "Academic > Student Related",
        group = WriteActionGroup.CertificatesAndDocuments,
    ),
    WriteAction(
        id = "assignment-upload",
        title = "Assignment Upload",
        menuLabel = "Assignment Upload",
        menuPath = "Academic > Student Related",
        group = WriteActionGroup.CertificatesAndDocuments,
    ),
    WriteAction(
        id = "scholarship-apply",
        title = "Apply for Scholarship",
        menuLabel = "Apply for Scholarship",
        menuPath = "Academic > Student Related",
        group = WriteActionGroup.Applications,
    ),
    WriteAction(
        id = "scholarship-registration",
        title = "Scholarship Registration",
        menuLabel = "Scholarship Registration",
        menuPath = "Academic > Student Related",
        group = WriteActionGroup.Applications,
    ),
    WriteAction(
        id = "branch-change",
        title = "Apply for Branch Change",
        menuLabel = "Apply for Branch Change",
        menuPath = "Academic > Student Related",
        group = WriteActionGroup.Applications,
    ),
    WriteAction(
        id = "elective-registration",
        title = "Student Elective Registration",
        menuLabel = "Student Elective Registration",
        menuPath = "Academic > Student Related",
        group = WriteActionGroup.Registration,
    ),
    WriteAction(
        id = "course-registration",
        title = "Student Course Registration",
        menuLabel = "Student Course Registration",
        menuPath = "Academic > Student Related",
        group = WriteActionGroup.Registration,
    ),
    WriteAction(
        id = "improvement-exam-registration",
        title = "Improvement Exam Registration",
        menuLabel = "Improvement Exam Registration",
        menuPath = "Examination > Student Related",
        group = WriteActionGroup.Registration,
    ),
).also { catalog ->
    // A payment action must be unrepresentable in the hub, not just
    // unlisted today: fail loudly if one is ever added.
    require(catalog.none { isExcludedPaymentLabel(it.menuLabel) || isExcludedPaymentLabel(it.title) }) {
        "payment actions are never listed in the write hub"
    }
    require(catalog.map { it.id }.toSet().size == catalog.size) {
        "write hub ids must be unique"
    }
}

/** Catalog grouped for display: group order, catalog order inside. */
fun writeActionsByGroup(
    catalog: List<WriteAction> = writeActionCatalog,
): List<Pair<WriteActionGroup, List<WriteAction>>> =
    WriteActionGroup.entries.mapNotNull { group ->
        catalog.filter { it.group == group }
            .takeIf { it.isNotEmpty() }
            ?.let { group to it }
    }
