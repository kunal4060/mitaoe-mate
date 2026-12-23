package mitaoemate.features.erp

/**
 * Write-submit is OFF in MITAOE Mate until Kunal's order (the native hub's
 * `WriteAction.canSubmit` is hard-false and Rust's `WRITE_SUBMIT_ENABLED` is
 * false): no OD, feedback, grievance, registration, upload or other ERP form
 * may be submitted from the app yet. The in-app ERP browser renders the
 * portal's own menu and pages, write forms included, so without this guard
 * the WebView was a bypass around the disabled native actions — a student
 * could open OD Apply in the browser and submit it for real.
 *
 * This guard is the WebView-side enforcement, mirroring [ErpPaymentGuard]
 * (payment stays permanently out and is judged first, unchanged): write
 * menu labels and write-shaped routes are refused wherever a page is
 * listed, opened, recorded or navigated to; a form POST (the login form
 * excepted), a write-shaped fetch/XHR/beacon, a file-carrying request body
 * and the file chooser are refused in the scripts and again natively.
 * Read traffic is untouched: GET pages, and the POST XHR/fetch calls ERP
 * loads its in-place read pages with, pass as before.
 *
 * Enabling submit one day means flipping [ERP_WRITE_SUBMIT_ENABLED] (and
 * Rust's twin) together with the hub wiring on Kunal's order — never
 * deleting this guard piecemeal.
 */

/** The one switch: false while real submit is disabled app-wide. */
internal const val ERP_WRITE_SUBMIT_ENABLED = false

/** Shown whenever a write route/form is refused; the student stays on the ERP page they were on. */
internal const val ERP_WRITE_NOTICE =
    "Submitting from MITAOE Mate is turned off for now, so that was stopped. " +
        "You can still view your ERP pages here."

/**
 * The write actions' verbatim menu labels (the hub catalog in
 * `features/write`, mirroring Rust's `WRITE_REGISTRY`), plus grievance's
 * student-facing title — its menu label "Transaction" alone is too generic
 * to refuse by label, so that page is caught by its section-shaped title
 * and route instead. Keep in sync with the catalog.
 */
internal val ERP_WRITE_MENU_LABELS = listOf(
    "OD Apply by Student",
    "Hostel Leave Apply",
    "Feedback Submission",
    "Student Course Feedback",
    "Grievance Redressal",
    "Apply for Bonafide Certificate",
    "Document Upload",
    "Assignment Upload",
    "Apply for Scholarship",
    "Scholarship Registration",
    "Apply for Branch Change",
    "Student Elective Registration",
    "Student Course Registration",
    "Improvement Exam Registration",
    "Exam Registration",
)

private val WRITE_LABELS_NORMALIZED = ERP_WRITE_MENU_LABELS.map(::normalizeErpLabel).toSet()

/**
 * True when [title] names a write action or a submit affordance and must
 * not be opened, listed or clicked while submit is disabled. Action-shaped
 * only: information about the same topic ("OD Status", "Leave History",
 * "Course Registered", "Registration Status", "Uploaded Documents",
 * "Feedback Status", "Scholarship Details") stays listed and clickable.
 * The scripts mirror this in `MATE_WRITE_JS` (ErpScripts.kt).
 */
internal fun isWriteErpTitle(title: String): Boolean {
    if (ERP_WRITE_SUBMIT_ENABLED) return false
    val normalized = normalizeErpLabel(title)
    if (normalized.isEmpty()) return false
    if (normalized in WRITE_LABELS_NORMALIZED) return true
    val words = titleWords(title)
    // "Apply for …" / "Apply Now" / a trailing "… Apply" (OD Apply, Leave
    // Apply) is an application, whatever it applies for. "Applied …" is
    // history and carries neither word.
    if (words.firstOrNull() == "apply" || words.lastOrNull() == "apply") return true
    if (normalized.startsWith("applyfor") || normalized.endsWith("apply")) return true
    // An upload affordance ("Document Upload", "Upload Assignment"); the
    // past-tense "Uploaded Documents" is a list, not the action.
    if ("upload" in words) return true
    if (normalized.contains("upload") && !normalized.contains("uploaded")) return true
    // Feedback being submitted, not read: "Feedback Submission", "Submit
    // Feedback", flat "feedbacksubmit". "Student Course Feedback" is the
    // catalog's feedback form under a topic name — exact-matched above.
    if ("feedback" in words && words.any { it == "submission" || it == "submit" }) return true
    if (normalized.contains("feedbacksubmission") || normalized.contains("feedbacksubmit") ||
        normalized.contains("submitfeedback")
    ) return true
    // Registering, not registered: a trailing "… Registration" is the form
    // ("Course Registration"); "Registration Status/Details" is read-back.
    if (words.lastOrNull() == "registration" || words.firstOrNull() == "register") return true
    if (normalized.endsWith("registration") &&
        !normalized.endsWith("registrationstatus") && !normalized.endsWith("registrationdetails")
    ) return true
    // Filing a grievance, not reading one: "Grievance Redressal" (exact
    // above), "New Grievance", "Grievance Submission"; "Grievance Status"
    // stays.
    if ("grievance" in words &&
        words.any { it in setOf("redressal", "submission", "submit", "apply", "new", "create", "file") }
    ) return true
    // A submit button by its own name ("Submit", "Submit OD", "Save &
    // Submit", "Assignment Submission"): no read page is titled with the
    // verb; a read-back ("Submission Status") carries its suffix.
    if ("submit" in words) return true
    if ("submission" in words &&
        words.none { it in setOf("status", "details", "history", "list", "view") }
    ) return true
    // Write verbs heading a control label ("Save", "Update Profile",
    // "Delete", "Create Grievance"); past-tense information ("Updated
    // Notices") carries none of them.
    if (words.firstOrNull() in setOf("save", "update", "delete", "create")) return true
    return false
}

/**
 * Write-shaped route tokens, judged on the squashed host+path and on each
 * query/fragment segment (segment-scanned only, as the payment guard scans
 * its tail: an opaque ERP token there is not substring-scanned). A route
 * naming the action (`odApply`, `feedback/submit`, `documentUpload`,
 * `courseRegistration`, `saveLeave`) is the write endpoint behind whatever
 * label led to it. Read-back spellings (`registrationDetails`,
 * `uploadedDocuments`, `appliedLeaveList`) are not the action.
 */
private val WRITE_ROUTE_TOKENS = listOf(
    "odapply", "applyod", "leaveapply", "applyleave", "hostelleaveapply",
    "feedbacksubmission", "feedbacksubmit", "submitfeedback",
    "grievanceredressal", "grievancesubmit", "submitgrievance",
    "documentupload", "assignmentupload", "uploaddocument", "uploadassignment",
    "bonafideapply", "applybonafide", "scholarshipapply", "applyscholarship",
    "scholarshipregistration", "branchchangeapply", "applybranchchange",
    "electiveregistration", "courseregistration", "examregistration",
    "improvementexamregistration",
)

/** Verbs that make a route a write endpoint wherever they sit in a segment. */
private val WRITE_ROUTE_VERBS = listOf("submit", "save", "update", "delete", "insert", "create")

/** True when one plain route segment is write-shaped. */
private fun isWriteRouteSegment(segment: String): Boolean {
    // Only plain route words are verb-judged: ERP's session-encrypted
    // segment is a long mixed token that can contain "save"/"apply" by
    // chance, and it names no action. A segment with digits or symbols
    // is such a token (or an id), never a route word.
    if (segment.isEmpty() || segment.length > 48) return false
    if (segment.any { it !in 'a'..'z' && it !in 'A'..'Z' && it != '-' && it != '_' && it != '.' }) {
        return false
    }
    val text = normalizeErpLabel(segment)
    if (WRITE_ROUTE_TOKENS.any { it in text }) return true
    // "apply" the verb, not "applied" the history ("appliedLeaveList").
    if (text.contains("apply") && !text.contains("applied")) return true
    // "upload" the action, not "uploaded" the list.
    if (text.contains("upload") && !text.contains("uploaded")) return true
    // Write verbs as a camel-case word of the segment ("saveLeave",
    // "leaveDelete"), never inside an ordinary word ("savedData" reads
    // back, "createDate" is a column name — both split to a past-tense or
    // noun form, so only a verb heading or trailing the segment counts).
    val words = titleWords(segment)
    if (words.firstOrNull() in WRITE_ROUTE_VERBS || words.lastOrNull() in WRITE_ROUTE_VERBS) {
        return true
    }
    // Registering, not registered/read-back.
    if (text.contains("registration") &&
        !text.contains("registrationdetails") && !text.contains("registrationstatus") &&
        !text.contains("registrationlist") && !text.contains("registrationview") &&
        !text.contains("registrationhistory") && !text.contains("registrationreport")
    ) return true
    return false
}

/**
 * True when [url] (absolute) is a write-action route. The login route is
 * never a write route: signing in is the one POST the browser must keep.
 */
internal fun isWriteLikeErpUrl(url: String): Boolean {
    if (ERP_WRITE_SUBMIT_ENABLED) return false
    erpAddress(url) ?: return false
    if (isErpLoginUrl(url)) return false
    val path = percentDecodedErpPath(erpUrlPath(url))
    val segments = path.split('/').filter { it.isNotEmpty() }
    if (segments.any(::isWriteRouteSegment)) return true
    // A write action split across segments ("feedback/submit",
    // "document/upload") squashes to its token; only the long, specific
    // tokens are judged squashed, never the short verbs.
    val squashed = normalizeErpLabel(segments.joinToString(""))
    if (WRITE_ROUTE_TOKENS.any { it in squashed }) return true
    val afterAuthority = url.substringAfter("://", "")
        .let { it.substring(it.indexOfFirst { c -> c == '/' || c == '?' || c == '#' }.coerceAtLeast(0)) }
    val tail = afterAuthority.removePrefix(erpUrlPath(url))
    val tailSegments = percentDecodedErpPath(tail)
        .split(Regex("[^A-Za-z0-9._-]+")).filter { it.isNotEmpty() }
    return tailSegments.any(::isWriteRouteSegment)
}

/**
 * True when a menu `data-url` (usually ERP-relative) resolves to a
 * write-action route, mirroring [isPaymentLikeErpMenuUrl].
 */
internal fun isWriteLikeErpMenuUrl(url: String): Boolean {
    val trimmed = url.trim()
    if (trimmed.isEmpty()) return false
    val absolute = when {
        trimmed.startsWith("https://", ignoreCase = true) ||
            trimmed.startsWith("http://", ignoreCase = true) -> trimmed
        trimmed.startsWith("//") -> "https:$trimmed"
        else -> ErpScripts.ORIGIN + "/" + trimmed.trimStart('/')
    }
    return isWriteLikeErpUrl(absolute)
}

/** True when a menu page is a write action by title or by route. */
internal fun isWriteErpPage(page: ErpPage): Boolean =
    isWriteErpTitle(page.title) || isWriteLikeErpMenuUrl(page.url)

/**
 * True when [url] is ERP's login route (segment-exact head, as the scripts
 * judge it): the one form POST that stays allowed, so a signed-out student
 * can still sign in inside the browser.
 */
internal fun isErpLoginUrl(url: String): Boolean {
    val path = percentDecodedErpPath(erpUrlPath(url)).lowercase()
    return path == "/erp/login" || path.startsWith("/erp/login/")
}

/**
 * True when a main-frame form navigation ([method] to [url]) is a submit
 * that must be stopped: any non-GET form POST to ERP except the login
 * form. ERP loads its read pages in place by XHR, so a document-level POST
 * is a form being submitted, not a page being read. GET forms (search,
 * filters) pass unless their route is write-shaped ([isWriteLikeErpUrl]).
 */
internal fun isBlockedErpFormPost(url: String, method: String): Boolean {
    if (ERP_WRITE_SUBMIT_ENABLED) return false
    if (method.equals("GET", ignoreCase = true) || method.equals("HEAD", ignoreCase = true)) {
        return false
    }
    if (erpAddress(url)?.erp != true) return false
    return !isErpLoginUrl(url)
}
