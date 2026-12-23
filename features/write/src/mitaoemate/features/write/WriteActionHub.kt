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
 * the docs WRITE capture files capture docs). This file invents no form
 * field, option or wording for any action.
 *
 * Capture states are the 22 Dec 2026 capture
 * (docs/WRITE-FORM-CAPTURE-22DEC.md), mirroring the Rust
 * `WRITE_REGISTRY`: OD Apply captured whole (OD Event options
 * empty), Feedback Submission half-captured, Student Course
 * Registration and Grievance blank-bodied — pending, with the
 * reason — and the rest uncaptured. Nothing here can be opened,
 * filled or submitted yet — demo or real account alike. Enabling
 * an action means adding a new availability state after its FFI
 * wiring lands, never flipping a boolean on this catalog.
 *
 * Menu-visibility gating: the ERP menu varies by account/role —
 * that capture's account had no Hostel Leave Apply, Assignment
 * Upload, Apply for Bonafide Certificate or Student Elective
 * Registration in its menu. An action is listed only when this
 * account's discovered menu actually carries it
 * ([visibleWriteActions]); absent from the menu means hidden,
 * never an assumed form, and no discovered menu yet means
 * nothing is listed.
 *
 * Payment actions are absent entirely, not disabled: there is no
 * catalog entry a payment label could bind to, and
 * [isExcludedPaymentLabel] is the fail-closed guard the catalog is
 * checked against (mirrors the Rust `EXCLUDED_WRITE_LABELS`).
 * Fees stay read-only display in the fees feature.
 */

/** Why a write action cannot be used yet. */
sealed interface WriteActionAvailability {
    /**
     * The ERP form behind this action has not been captured, so the
     * app does not know its fields and must not offer to fill or
     * submit it. The honest student-facing state.
     */
    data object FormCapturePending : WriteActionAvailability

    /**
     * Form captured (labels/kinds/required/option labels), app
     * wiring still pending: listed honestly, still not openable
     * or submittable from the hub.
     */
    data class FormCaptured(val note: String) : WriteActionAvailability

    /** Capture started but the form could not be read whole. */
    data class HalfCaptured(val reason: String) : WriteActionAvailability

    /** The page served header/sidebar only, body blank. */
    data class BlankBody(val reason: String) : WriteActionAvailability

    /**
     * Capture-state only: false once the form is captured, even though
     * wiring may still block opening and submitting. Never an enable
     * signal — [WriteAction.canOpen] and [WriteAction.canSubmit] govern.
     */
    val isPending: Boolean get() = this !is FormCaptured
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
    /**
     * Nothing in the hub opens yet — not even OD, whose form is
     * captured: opening waits for the action's wiring, on Kunal's
     * order. Hard false, never a flag a capture state can flip.
     */
    val canOpen: Boolean get() = false

    /**
     * Real submit stays disabled until Kunal's order, for every
     * action and every capture state; there is no submit path in
     * the hub to reach. Enabling one means a new availability
     * state after its FFI wiring lands, never flipping this.
     */
    val canSubmit: Boolean get() = false

    /** Full verbatim menu path: the menu-visibility gate key. */
    val menuPathKey: String get() = "$menuPath > $menuLabel"

    /** Short state chip on the hub row. */
    val stateLabel: String
        get() = when (availability) {
            WriteActionAvailability.FormCapturePending -> WRITE_CAPTURE_PENDING_CHIP
            is WriteActionAvailability.FormCaptured -> WRITE_FORM_CAPTURED_CHIP
            is WriteActionAvailability.HalfCaptured -> WRITE_HALF_CAPTURED_CHIP
            is WriteActionAvailability.BlankBody -> WRITE_BLANK_BODY_CHIP
        }

    /** Honest row supporting line: where it lives, why it is off. */
    val stateNote: String
        get() {
            // The verbatim menu label rides along only when the title
            // is not already that label (grievance: "Transaction").
            val where = if (menuLabel == title) menuPath else "$menuPath > $menuLabel"
            val why = when (val state = availability) {
                WriteActionAvailability.FormCapturePending -> WRITE_CAPTURE_PENDING_NOTE
                is WriteActionAvailability.FormCaptured -> state.note
                is WriteActionAvailability.HalfCaptured -> state.reason
                is WriteActionAvailability.BlankBody -> state.reason
            }
            return "$where — $why"
        }
}

const val WRITE_HUB_TITLE = "Apply & submit"
const val WRITE_CAPTURE_PENDING_CHIP = "Capture pending"
const val WRITE_CAPTURE_PENDING_NOTE =
    "form capture pending — this ERP form hasn't been captured yet, " +
        "so it can't be filled or submitted from the app."
const val WRITE_FORM_CAPTURED_CHIP = "Form captured"
const val WRITE_HALF_CAPTURED_CHIP = "Half-captured"
const val WRITE_BLANK_BODY_CHIP = "Blank page"
const val WRITE_HUB_INTRO =
    "These ERP forms will be submittable from the app once each form is " +
        "captured and verified. Until then every action stays disabled — " +
        "nothing here can be opened or submitted, and no form is guessed. " +
        "Only actions in your account's ERP menu are listed."
const val WRITE_HUB_MENU_EMPTY_TITLE = "Nothing in your ERP menu yet"
const val WRITE_HUB_MENU_EMPTY_NOTE =
    "No apply/submit action from your account's ERP menu is available " +
        "to list. Actions your menu doesn't carry stay hidden — the app " +
        "never guesses a form your account doesn't offer."
const val WRITE_HUB_PAYMENT_NOTE =
    "Payment is never done in the app: fee payment stays on the ERP " +
        "portal, and no payment action is listed here."
const val WRITE_HUB_MENU_UNKNOWN_TITLE = "ERP menu not loaded yet"
const val WRITE_HUB_MENU_UNKNOWN_NOTE =
    "Your account's ERP menu hasn't been loaded, so no apply/submit " +
        "action is listed yet. The app never guesses a form your " +
        "account may not offer."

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
    // A letter outside a-z (a homoglyph or accented lookalike) would
    // vanish in the normalisation below, so a payment label spelled
    // with one would slip past every stem check. ERP menu labels are
    // plain ASCII; anything else is excluded, never listed.
    if (label.any { it.isLetter() && it !in 'a'..'z' && it !in 'A'..'Z' }) return true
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
    if (words.any { it in PAYMENT_WORDS }) return true
    // Concatenated labels ("OnlinePayment", "PayNow", "ExamFee",
    // "FeePayment") contain no separate payment word, so the word
    // check alone let them through. Check the spaceless form for
    // payment stems too. "fee" needs the "feedback" carve-out:
    // Feedback Submission is a real hub action, not a fee.
    val compact = normalized.replace(" ", "")
    if (PAYMENT_STEMS.any { it in compact }) return true
    return "fee" in compact.replace("feedback", "")
}

private val PAYMENT_WORDS = setOf(
    "pay", "payment", "payments", "fee", "fees", "billing", "checkout",
)

private val PAYMENT_STEMS = listOf(
    "pay", "fees", "billing", "checkout",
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
        availability = WriteActionAvailability.FormCaptured(
            "form captured 22 Dec 2026; OD Event is required but its " +
                "options were empty, so submit is blocked — and even " +
                "once the ERP offers options, real submit still needs " +
                "FFI wiring and Kunal's test order, so it can't be " +
                "submitted from the app yet.",
        ),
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
        availability = WriteActionAvailability.HalfCaptured(
            "half-captured 22 Dec 2026 — only the identity labels and an " +
                "empty Session dropdown could be read, so it stays pending " +
                "and can't be filled or submitted from the app.",
        ),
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
        availability = WriteActionAvailability.BlankBody(
            "blank body 22 Dec 2026 — the Grievance page served " +
                "header/sidebar only, so it stays pending and can't be " +
                "filled or submitted from the app.",
        ),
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
        availability = WriteActionAvailability.BlankBody(
            "blank body 22 Dec 2026 — the Course Registration page served " +
                "header/sidebar only, even after reload, so it stays " +
                "pending and can't be filled or submitted from the app.",
        ),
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

/**
 * Menu-visibility gate: the actions this account's discovered ERP
 * menu actually carries, in catalog order. [menuPaths] are full
 * verbatim menu paths (`"Academic > Student Related > Hostel
 * Leave Apply"` — [WriteAction.menuPathKey]); matching ignores
 * case and extra whitespace, but a bare label never matches, so a
 * generic label like grievance's "Transaction" cannot leak in
 * from another section. `null` (menu not discovered yet — demo,
 * signed out, still loading) lists nothing: an action the menu
 * doesn't carry is hidden, never an assumed form. Mirrors the
 * Rust `visible_write_registry`.
 */
fun visibleWriteActions(
    menuPaths: Collection<String>?,
    catalog: List<WriteAction> = writeActionCatalog,
): List<WriteAction> {
    if (menuPaths == null) return emptyList()
    val present = menuPaths.map(::normaliseMenuPath).toSet()
    // The default catalog is payment-checked at init, but a caller
    // may supply its own catalog: a payment entry in it must stay
    // unlistable here too, not merely absent from today's catalog.
    return catalog.filter {
        !isExcludedPaymentLabel(it.title) && !isExcludedPaymentLabel(it.menuLabel) &&
            normaliseMenuPath(it.menuPathKey) in present
    }
}

// ERP HTML carries non-breaking and other unicode spaces inside menu
// labels; the whitespace regex and trim do not fold those, so a real
// menu path carrying one would never match its catalog key and the
// action would stay hidden even though the account's menu offers it.
private val UNICODE_SPACES = setOf(
    '\u00A0', '\u1680', '\u2000', '\u2001', '\u2002', '\u2003', '\u2004',
    '\u2005', '\u2006', '\u2007', '\u2008', '\u2009', '\u200A', '\u202F',
    '\u205F', '\u3000',
)

private fun normaliseMenuPath(path: String): String =
    UNICODE_SPACES.fold(path) { acc, space -> acc.replace(space, ' ') }
        .lowercase()
        .split(">")
        .joinToString(" > ") { segment ->
            segment.trim().replace(Regex("\\s+"), " ")
        }

/**
 * Catalog grouped for display: group order, catalog order inside.
 * Payment entries are dropped here as well, so no rendering path
 * can list one even from a caller-supplied catalog.
 */
fun writeActionsByGroup(
    catalog: List<WriteAction> = writeActionCatalog,
): List<Pair<WriteActionGroup, List<WriteAction>>> =
    WriteActionGroup.entries.mapNotNull { group ->
        catalog.filter {
            it.group == group &&
                !isExcludedPaymentLabel(it.title) && !isExcludedPaymentLabel(it.menuLabel)
        }
            .takeIf { it.isNotEmpty() }
            ?.let { group to it }
    }
