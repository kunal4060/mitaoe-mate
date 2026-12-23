package mitaoemate.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.text.intl.Locale

/**
 * Core UI strings (nav, attendance, timetable, login, settings) in English, Hindi and Marathi.
 * The app has no Compose string-resource pipeline (the only Android resources are the launcher /
 * shortcut / widget labels in app/res), so the table lives here as typed fields: a missing
 * translation is a compile error, not a silent English fallback. app/res/values{,-hi,-mr}/
 * strings.xml mirror these keys for Android-side surfaces; keep the two in sync.
 * Feature screens outside design/shell/login still hardcode English (DESIGN-REVIEW P1 #16);
 * they adopt fields from here as they are extracted.
 */
/** Compiled once: format() runs in composition, and Regex() recompiled the pattern on every call. */
private val FORMAT_PLACEHOLDER = Regex("%(?:%|([1-9][0-9]*)[$][ds])")

enum class AppLanguage(val tag: String) {
    English("en"), Hindi("hi"), Marathi("mr");

    /** Devanagari: negative tracking breaks the shirorekha and tight line heights clip matras. */
    val complexScript: Boolean get() = this != English

    companion object {
        fun of(tag: String?): AppLanguage = when (tag?.trim()?.lowercase()?.substringBefore('-')?.substringBefore('_')) {
            "hi" -> Hindi
            "mr" -> Marathi
            else -> English
        }
    }
}

@Immutable
data class AppStrings(
    val appLanguage: AppLanguage,
    val timetable: String,
    val attendance: String,
    val more: String,
    val settings: String,
    val marks: String,
    val exams: String,
    val grades: String,
    val calendar: String,
    val docs: String,
    val profile: String,
    val erp: String,
    val wrapped: String,
    val inspector: String,
    val dashboard: String,
    val assignments: String,
    val admitCard: String,
    val examRegistration: String,
    val registeredCourses: String,
    val od: String,
    val fees: String,
    val placement: String,
    val notices: String,
    val studentDetail: String,
    val mentor: String,
    val feedback: String,
    val grievance: String,
    val applyAndSubmit: String,
    val editTabs: String,
    val inTheBar: String,
    val classesGroup: String,
    val examsGroup: String,
    val campusGroup: String,
    val toolsGroup: String,
    val supportGroup: String,
    val appGroup: String,
    val back: String,
    val close: String,
    val cancel: String,
    val done: String,
    val save: String,
    val retry: String,
    val search: String,
    val refresh: String,
    val loading: String,
    val offline: String,
    val signOut: String,
    val showActivity: String,
    val shareOrPrintPdf: String,
    val continueLabel: String,
    val present: String,
    val absent: String,
    val onDuty: String,
    val overallAttendance: String,
    val classesAttended: String,
    val classesMissed: String,
    val canSkip: String,
    val mustAttend: String,
    val below75: String,
    val today: String,
    val tomorrow: String,
    val nextClass: String,
    val noClassesToday: String,
    val room: String,
    val faculty: String,
    val classNow: String,
    val username: String,
    val password: String,
    val showPassword: String,
    val hidePassword: String,
    val signIn: String,
    val signingIn: String,
    val loginSubtitlePaused: String,
    val enterUsername: String,
    val enterPassword: String,
    val credentialsRejected: String,
    val troubleSigningIn: String,
    val openErp: String,
    val tryDemo: String,
    val openingDemo: String,
    val stillPaused: String,
    val couldntCheck: String,
    val couldntOpenDemo: String,
    val tryAgainMoment: String,
    // Legacy field names from the Vitap picker model, kept so existing
    // callers compile; the copy itself is MITAOE direct-entry: the ERP
    // prints the current semester/session, the student chooses nothing
    // app-wide (docs/SEMESTER-SYSTEM-FIX-H-23DEC.md).
    val chooseSemester: String,
    val chooseSemesterBody: String,
    val demoSampleLabel: String,
    val noSemesters: String,
    val noSemestersBody: String,
    val currentTermLoading: String,
    val onboardingTitle: String,
    val onboardingBody: String,
    val appearance: String,
    val language: String,
    val theme: String,
    val notifications: String,
    val account: String,
    val about: String,
    val updates: String,
    val displaySize: String,
    val darkMode: String,
    val newChange: String,
    val newChanges: String,
    val sinceLastChecked: String,
    val refreshAll: String,
    val refreshAllSubtitle: String,
    val whatsNewCredits: String,
    val versionWhatsNew: String,
    // Real ERP login copy (manual captcha; auto-captcha is uncalibrated and
    // not promised) lives with the login feature. The *Demo fields below are
    // demo-only copy, shown only when the real-login build gate is closed,
    // so their "login coming soon / never asks for your password" wording
    // stays truthful by gating; never show them in a gate-open build.
    val loginSubtitleDemo: String,
    val loginDisclaimerDemo: String,
    val needRealErpData: String,
    val openErpWebsite: String,
    val demoUnavailableBody: String,
    val showAnotherSemester: String,
    val showSemester: String,
) {
    /** Nav / More label for a feature id, or null to keep the feature's own (English) label. */
    fun featureLabel(id: String): String? = when (id) {
        "timetable" -> timetable
        "attendance" -> attendance
        "more" -> more
        "settings" -> settings
        "marks" -> marks
        "exams" -> exams
        "grades" -> grades
        "calendar" -> calendar
        "docs" -> docs
        "profile" -> profile
        "erp" -> erp
        "wrapped" -> wrapped
        "inspector" -> inspector
        "dashboard" -> dashboard
        "assignments" -> assignments
        "admit-card" -> admitCard
        "exam-registration" -> examRegistration
        "course-registered" -> registeredCourses
        "od" -> od
        "fees" -> fees
        "placement" -> placement
        "notices" -> notices
        "student-detail" -> studentDetail
        "mentor" -> mentor
        "feedback" -> feedback
        "grievance" -> grievance
        "write" -> applyAndSubmit
        else -> null
    }

    fun groupLabel(englishTitle: String): String = when (englishTitle) {
        "Classes" -> classesGroup
        "Exams and results" -> examsGroup
        "Campus" -> campusGroup
        "Tools" -> toolsGroup
        "Support" -> supportGroup
        "App" -> appGroup
        else -> englishTitle
    }

    /** "%1$d" / "%1$s" placeholder fill, matching the Android resource format. */
    fun format(template: String, vararg args: Any): String =
        // Single pass: an argument that itself contains "%2$s" (a version string, a
        // name) must stay literal, not be substituted again by a later replace.
        FORMAT_PLACEHOLDER.replace(template) { match ->
            // Empty group = the %% escape. A non-empty group that fails to parse
            // overflowed Int (e.g. %9999999999$s): that is an out-of-range
            // placeholder and stays literal, not a bare "%".
            val index = match.groupValues[1].toIntOrNull()
            when {
                match.groupValues[1].isEmpty() -> "%"
                index != null && index in 1..args.size -> args[index - 1].toString()
                else -> match.value
            }
        }
}

fun appStrings(language: AppLanguage): AppStrings = when (language) {
    AppLanguage.English -> EnglishStrings
    AppLanguage.Hindi -> HindiStrings
    AppLanguage.Marathi -> MarathiStrings
}

val LocalAppStrings = staticCompositionLocalOf { EnglishStrings }

/** Current core strings; provided by [AppTheme] from the system locale. */
val appStrings: AppStrings
    @Composable @ReadOnlyComposable get() = LocalAppStrings.current

@Composable
@ReadOnlyComposable
fun rememberAppLanguage(): AppLanguage = AppLanguage.of(Locale.current.language)

private val EnglishStrings = AppStrings(
    appLanguage = AppLanguage.English,
    timetable = "Timetable",
    attendance = "Attendance",
    more = "More",
    settings = "Settings",
    marks = "Marks",
    exams = "Exams",
    grades = "Grades",
    calendar = "Calendar",
    docs = "Docs",
    profile = "Profile",
    erp = "ERP",
    wrapped = "Wrapped",
    inspector = "Inspector",
    dashboard = "Dashboard",
    assignments = "Assignments",
    admitCard = "Admit card",
    examRegistration = "Exam registration",
    registeredCourses = "Registered courses",
    od = "OD",
    fees = "Fees",
    placement = "Placement",
    notices = "Notices",
    studentDetail = "Student detail",
    mentor = "Mentor",
    feedback = "Feedback",
    grievance = "Grievance",
    applyAndSubmit = "Apply & submit",
    editTabs = "Edit tabs",
    inTheBar = "in the bar",
    classesGroup = "Classes",
    examsGroup = "Exams and results",
    campusGroup = "Campus",
    toolsGroup = "Tools",
    supportGroup = "Support",
    appGroup = "App",
    back = "Back",
    close = "Close",
    cancel = "Cancel",
    done = "Done",
    save = "Save",
    retry = "Retry",
    search = "Search",
    refresh = "Refresh",
    loading = "Loading…",
    offline = "Offline",
    signOut = "Sign out",
    showActivity = "Show activity",
    shareOrPrintPdf = "Share or print as PDF",
    continueLabel = "Continue",
    present = "Present",
    absent = "Absent",
    onDuty = "On duty",
    overallAttendance = "Overall attendance",
    classesAttended = "Classes attended",
    classesMissed = "Classes missed",
    canSkip = "You can skip",
    mustAttend = "You must attend",
    below75 = "Below 75%",
    today = "Today",
    tomorrow = "Tomorrow",
    nextClass = "Next class",
    noClassesToday = "No classes today",
    room = "Room",
    faculty = "Faculty",
    classNow = "Now",
    username = "Username",
    password = "Password",
    showPassword = "Show password",
    hidePassword = "Hide password",
    signIn = "Sign in",
    signingIn = "Signing in…",
    loginSubtitlePaused = "Your timetable, attendance and marks from the MITAOE ERP, on your phone.",
    enterUsername = "Enter your ERP username",
    enterPassword = "Enter your ERP password",
    credentialsRejected = "The MITAOE ERP didn't accept this username and password",
    troubleSigningIn = "Need your real ERP data today? Open the MITAOE ERP website and sign in there.",
    openErp = "Open ERP",
    tryDemo = "Try demo account",
    openingDemo = "Opening demo…",
    stillPaused = "Still paused · checked just now",
    couldntCheck = "Couldn't check right now",
    couldntOpenDemo = "Couldn't open demo",
    tryAgainMoment = "Try again in a moment.",
    chooseSemester = "Your current semester",
    chooseSemesterBody = "MITAOE Mate reads your current semester and session from your ERP account and shows that term's timetable, attendance and marks. There's nothing to choose.",
    demoSampleLabel = "Demo account · sample data",
    noSemesters = "Current term not found yet",
    noSemestersBody = "We couldn't read a current semester or session from your ERP account yet. The rest of the app still works — try again here, open the ERP to check your account, or sign out and use another account.",
    currentTermLoading = "Finding your current term…",
    onboardingTitle = "Make it yours",
    onboardingBody = "Turn on what you'd like — you can change any of these later in Settings. Your timetable, attendance and marks follow the current term on your ERP account.",
    appearance = "Appearance",
    language = "Language",
    theme = "Theme",
    notifications = "Notifications",
    account = "Account",
    about = "About",
    updates = "Updates",
    displaySize = "Display size",
    darkMode = "Dark mode",
    newChange = "1 new change",
    newChanges = "%1\$d new changes",
    sinceLastChecked = "Since you last checked",
    refreshAll = "Refresh all",
    refreshAllSubtitle = "Update all your ERP pages now",
    whatsNewCredits = "What's new and credits",
    versionWhatsNew = "Version %1\$s · What's new and credits",
    loginSubtitleDemo = "Your timetable, attendance and marks from the MITAOE ERP, on your phone. ERP login is coming soon — explore the demo meanwhile.",
    loginDisclaimerDemo = "Unofficial app: MITAOE Mate is not affiliated with MITAOE or MasterSoft.\n\nERP login coming soon — demo only in this build. This build never asks for your MITAOE ERP username or password, and it creates no ERP session. Please don't enter your ERP password anywhere in this app.\n\nThe demo opens sample data so you can look around. It is not your ERP account and shows none of your real timetable, attendance or marks.",
    needRealErpData = "Need your real ERP data today? Open the MITAOE ERP website and sign in there.",
    openErpWebsite = "Open ERP website",
    demoUnavailableBody = "The demo account isn't available right now. Try again in a moment.",
    showAnotherSemester = "Show another semester",
    showSemester = "Show semester",
)

private val HindiStrings = AppStrings(
    appLanguage = AppLanguage.Hindi,
    timetable = "समय-सारणी",
    attendance = "उपस्थिति",
    more = "और",
    settings = "सेटिंग्स",
    marks = "अंक",
    exams = "परीक्षाएँ",
    grades = "ग्रेड",
    calendar = "कैलेंडर",
    docs = "दस्तावेज़",
    profile = "प्रोफ़ाइल",
    erp = "ERP",
    wrapped = "रैप्ड",
    inspector = "इंस्पेक्टर",
    dashboard = "डैशबोर्ड",
    assignments = "असाइनमेंट",
    admitCard = "प्रवेश पत्र",
    examRegistration = "परीक्षा पंजीकरण",
    registeredCourses = "पंजीकृत पाठ्यक्रम",
    od = "OD",
    fees = "शुल्क",
    placement = "प्लेसमेंट",
    notices = "नोटिस",
    studentDetail = "विद्यार्थी विवरण",
    mentor = "मार्गदर्शक",
    feedback = "प्रतिक्रिया",
    grievance = "शिकायत",
    applyAndSubmit = "आवेदन और जमा करें",
    editTabs = "टैब बदलें",
    inTheBar = "बार में है",
    classesGroup = "कक्षाएँ",
    examsGroup = "परीक्षाएँ और परिणाम",
    campusGroup = "कैंपस",
    toolsGroup = "टूल्स",
    supportGroup = "सहायता",
    appGroup = "ऐप",
    back = "वापस",
    close = "बंद करें",
    cancel = "रद्द करें",
    done = "हो गया",
    save = "सहेजें",
    retry = "फिर कोशिश करें",
    search = "खोजें",
    refresh = "रीफ़्रेश करें",
    loading = "लोड हो रहा है…",
    offline = "ऑफ़लाइन",
    signOut = "साइन आउट",
    showActivity = "गतिविधि देखें",
    shareOrPrintPdf = "PDF साझा करें या प्रिंट करें",
    continueLabel = "आगे बढ़ें",
    present = "उपस्थित",
    absent = "अनुपस्थित",
    onDuty = "ऑन ड्यूटी",
    overallAttendance = "कुल उपस्थिति",
    classesAttended = "उपस्थित कक्षाएँ",
    classesMissed = "छूटी कक्षाएँ",
    canSkip = "आप छोड़ सकते हैं",
    mustAttend = "आपको उपस्थित होना होगा",
    below75 = "75% से कम",
    today = "आज",
    tomorrow = "कल",
    nextClass = "अगली कक्षा",
    noClassesToday = "आज कोई कक्षा नहीं",
    room = "कमरा",
    faculty = "शिक्षक",
    classNow = "अभी",
    username = "यूज़रनेम",
    password = "पासवर्ड",
    showPassword = "पासवर्ड दिखाएँ",
    hidePassword = "पासवर्ड छिपाएँ",
    signIn = "साइन इन करें",
    signingIn = "साइन इन हो रहा है…",
    loginSubtitlePaused = "MITAOE ERP से आपकी समय-सारणी, उपस्थिति और अंक, आपके फ़ोन पर।",
    enterUsername = "अपना ERP यूज़रनेम डालें",
    enterPassword = "अपना ERP पासवर्ड डालें",
    credentialsRejected = "MITAOE ERP ने यह यूज़रनेम और पासवर्ड स्वीकार नहीं किया",
    troubleSigningIn = "आज अपना असली ERP डेटा चाहिए? MITAOE ERP वेबसाइट खोलकर वहाँ साइन इन करें।",
    openErp = "ERP खोलें",
    tryDemo = "डेमो खाता आज़माएँ",
    openingDemo = "डेमो खुल रहा है…",
    stillPaused = "अभी भी रुका है · अभी जाँच की",
    couldntCheck = "अभी जाँच नहीं हो पाई",
    couldntOpenDemo = "डेमो नहीं खुल पाया",
    tryAgainMoment = "थोड़ी देर में फिर कोशिश करें।",
    chooseSemester = "आपका वर्तमान सेमेस्टर",
    chooseSemesterBody = "MITAOE Mate आपके ERP खाते से आपका वर्तमान सेमेस्टर और सत्र पढ़ता है और उसी अवधि की समय-सारणी, उपस्थिति और अंक दिखाता है। चुनने के लिए कुछ नहीं है।",
    demoSampleLabel = "डेमो खाता · नमूना डेटा",
    noSemesters = "वर्तमान अवधि अभी नहीं मिली",
    noSemestersBody = "हम अभी आपके ERP खाते से वर्तमान सेमेस्टर या सत्र नहीं पढ़ पाए। बाकी ऐप फिर भी काम करता है — यहाँ फिर कोशिश करें, अपना खाता जाँचने के लिए ERP खोलें, या साइन आउट करके दूसरा खाता इस्तेमाल करें।",
    currentTermLoading = "आपकी वर्तमान अवधि खोजी जा रही है…",
    onboardingTitle = "इसे अपना बनाइए",
    onboardingBody = "जो चाहें चालू करें — आप बाद में सेटिंग्स में इनमें से कुछ भी बदल सकते हैं। आपकी समय-सारणी, उपस्थिति और अंक आपके ERP खाते की वर्तमान अवधि के अनुसार चलते हैं।",
    appearance = "रूप-रंग",
    language = "भाषा",
    theme = "थीम",
    notifications = "सूचनाएँ",
    account = "खाता",
    about = "ऐप के बारे में",
    updates = "अपडेट",
    displaySize = "डिस्प्ले आकार",
    darkMode = "डार्क मोड",
    newChange = "1 नया बदलाव",
    newChanges = "%1\$d नए बदलाव",
    sinceLastChecked = "जब से आपने पिछली बार देखा",
    refreshAll = "सब रीफ़्रेश करें",
    refreshAllSubtitle = "अपने सभी ERP पेज अभी अपडेट करें",
    whatsNewCredits = "नया क्या है और श्रेय",
    versionWhatsNew = "संस्करण %1\$s · नया क्या है और श्रेय",
    loginSubtitleDemo = "MITAOE ERP से आपकी समय-सारणी, उपस्थिति और अंक, आपके फ़ोन पर। ERP लॉगिन जल्द आ रहा है — तब तक डेमो देखें।",
    loginDisclaimerDemo = "अनौपचारिक ऐप: MITAOE Mate का MITAOE या MasterSoft से कोई संबंध नहीं है।\n\nERP लॉगिन जल्द आ रहा है — इस बिल्ड में केवल डेमो है। यह बिल्ड आपका MITAOE ERP यूज़रनेम या पासवर्ड कभी नहीं माँगता, और कोई ERP सत्र नहीं बनाता। कृपया इस ऐप में कहीं भी अपना ERP पासवर्ड न डालें।\n\nडेमो नमूना डेटा खोलता है ताकि आप देख सकें। वह आपका ERP खाता नहीं है और आपकी असली समय-सारणी, उपस्थिति या अंक नहीं दिखाता।",
    needRealErpData = "आज अपना असली ERP डेटा चाहिए? MITAOE ERP वेबसाइट खोलकर वहाँ साइन इन करें।",
    openErpWebsite = "ERP वेबसाइट खोलें",
    demoUnavailableBody = "डेमो खाता अभी उपलब्ध नहीं है। थोड़ी देर में फिर कोशिश करें।",
    showAnotherSemester = "दूसरा सेमेस्टर देखें",
    showSemester = "सेमेस्टर दिखाएँ",
)

private val MarathiStrings = AppStrings(
    appLanguage = AppLanguage.Marathi,
    timetable = "वेळापत्रक",
    attendance = "हजेरी",
    more = "अधिक",
    settings = "सेटिंग्ज",
    marks = "गुण",
    exams = "परीक्षा",
    grades = "ग्रेड",
    calendar = "कॅलेंडर",
    docs = "कागदपत्रे",
    profile = "प्रोफाइल",
    erp = "ERP",
    wrapped = "रॅप्ड",
    inspector = "इन्स्पेक्टर",
    dashboard = "डॅशबोर्ड",
    assignments = "असाइनमेंट्स",
    admitCard = "प्रवेशपत्र",
    examRegistration = "परीक्षा नोंदणी",
    registeredCourses = "नोंदणीकृत अभ्यासक्रम",
    od = "OD",
    fees = "शुल्क",
    placement = "प्लेसमेंट",
    notices = "नोटीस",
    studentDetail = "विद्यार्थी माहिती",
    mentor = "मार्गदर्शक",
    feedback = "अभिप्राय",
    grievance = "तक्रार",
    applyAndSubmit = "अर्ज आणि सबमिट करा",
    editTabs = "टॅब बदला",
    inTheBar = "बारमध्ये आहे",
    classesGroup = "वर्ग",
    examsGroup = "परीक्षा आणि निकाल",
    campusGroup = "कॅम्पस",
    toolsGroup = "टूल्स",
    supportGroup = "मदत",
    appGroup = "अ‍ॅप",
    back = "मागे",
    close = "बंद करा",
    cancel = "रद्द करा",
    done = "झाले",
    save = "जतन करा",
    retry = "पुन्हा प्रयत्न करा",
    search = "शोधा",
    refresh = "रिफ्रेश करा",
    loading = "लोड होत आहे…",
    offline = "ऑफलाइन",
    signOut = "साइन आउट",
    showActivity = "हालचाल पहा",
    shareOrPrintPdf = "PDF शेअर करा किंवा प्रिंट करा",
    continueLabel = "पुढे जा",
    present = "हजर",
    absent = "गैरहजर",
    onDuty = "ऑन ड्यूटी",
    overallAttendance = "एकूण हजेरी",
    classesAttended = "हजर वर्ग",
    classesMissed = "चुकलेले वर्ग",
    canSkip = "तुम्ही सोडू शकता",
    mustAttend = "तुम्हाला हजर राहावे लागेल",
    below75 = "75% पेक्षा कमी",
    today = "आज",
    tomorrow = "उद्या",
    nextClass = "पुढचा वर्ग",
    noClassesToday = "आज वर्ग नाहीत",
    room = "खोली",
    faculty = "शिक्षक",
    classNow = "आता",
    username = "युजरनेम",
    password = "पासवर्ड",
    showPassword = "पासवर्ड दाखवा",
    hidePassword = "पासवर्ड लपवा",
    signIn = "साइन इन करा",
    signingIn = "साइन इन होत आहे…",
    loginSubtitlePaused = "MITAOE ERP मधील तुमचे वेळापत्रक, हजेरी आणि गुण, तुमच्या फोनवर.",
    enterUsername = "तुमचे ERP युजरनेम टाका",
    enterPassword = "तुमचा ERP पासवर्ड टाका",
    credentialsRejected = "MITAOE ERP ने हे युजरनेम आणि पासवर्ड स्वीकारले नाही",
    troubleSigningIn = "आज तुमचा खरा ERP डेटा हवा आहे? MITAOE ERP वेबसाइट उघडून तिथे साइन इन करा.",
    openErp = "ERP उघडा",
    tryDemo = "डेमो खाते वापरून पहा",
    openingDemo = "डेमो उघडत आहे…",
    stillPaused = "अजूनही थांबले आहे · आत्ताच तपासले",
    couldntCheck = "आत्ता तपासता आले नाही",
    couldntOpenDemo = "डेमो उघडता आला नाही",
    tryAgainMoment = "थोड्या वेळाने पुन्हा प्रयत्न करा.",
    chooseSemester = "तुमचा सध्याचा सेमिस्टर",
    chooseSemesterBody = "MITAOE Mate तुमच्या ERP खात्यातून तुमचा सध्याचा सेमिस्टर आणि सत्र वाचतो आणि त्याच कालावधीचे वेळापत्रक, हजेरी आणि गुण दाखवतो. निवडायचे काही नाही.",
    demoSampleLabel = "डेमो खाते · नमुना डेटा",
    noSemesters = "सध्याचा कालावधी अजून सापडला नाही",
    noSemestersBody = "आम्हाला अजून तुमच्या ERP खात्यातून सध्याचा सेमिस्टर किंवा सत्र वाचता आले नाही. उरलेले अ‍ॅप तरीही काम करते — इथे पुन्हा प्रयत्न करा, तुमचे खाते तपासण्यासाठी ERP उघडा, किंवा साइन आउट करून दुसरे खाते वापरा.",
    currentTermLoading = "तुमचा सध्याचा कालावधी शोधत आहे…",
    onboardingTitle = "हे तुमचे बनवा",
    onboardingBody = "तुम्हाला हवे ते चालू करा — तुम्ही नंतर सेटिंग्जमध्ये यांपैकी काहीही बदलू शकता. तुमचे वेळापत्रक, हजेरी आणि गुण तुमच्या ERP खात्यातील सध्याच्या कालावधीनुसार चालतात.",
    appearance = "रूप",
    language = "भाषा",
    theme = "थीम",
    notifications = "सूचना",
    account = "खाते",
    about = "अ‍ॅपबद्दल",
    updates = "अपडेट्स",
    displaySize = "डिस्प्ले आकार",
    darkMode = "डार्क मोड",
    newChange = "1 नवीन बदल",
    newChanges = "%1\$d नवीन बदल",
    sinceLastChecked = "तुम्ही शेवटचे पाहिल्यापासून",
    refreshAll = "सर्व रिफ्रेश करा",
    refreshAllSubtitle = "तुमची सर्व ERP पाने आता अपडेट करा",
    whatsNewCredits = "नवीन काय आहे आणि श्रेय",
    versionWhatsNew = "आवृत्ती %1\$s · नवीन काय आहे आणि श्रेय",
    loginSubtitleDemo = "MITAOE ERP मधील तुमचे वेळापत्रक, हजेरी आणि गुण, तुमच्या फोनवर. ERP लॉगिन लवकरच येत आहे — तोपर्यंत डेमो पहा.",
    loginDisclaimerDemo = "अनधिकृत अ‍ॅप: MITAOE Mate चा MITAOE किंवा MasterSoft शी कोणताही संबंध नाही.\n\nERP लॉगिन लवकरच येत आहे — या बिल्डमध्ये फक्त डेमो आहे. हे बिल्ड तुमचे MITAOE ERP युजरनेम किंवा पासवर्ड कधीही मागत नाही, आणि कोणतेही ERP सत्र बनवत नाही. कृपया या अ‍ॅपमध्ये कुठेही तुमचा ERP पासवर्ड टाकू नका.\n\nडेमो नमुना डेटा उघडतो जेणेकरून तुम्ही पाहू शकता. ते तुमचे ERP खाते नाही आणि तुमचे खरे वेळापत्रक, हजेरी किंवा गुण दाखवत नाही.",
    needRealErpData = "आज तुमचा खरा ERP डेटा हवा आहे? MITAOE ERP वेबसाइट उघडून तिथे साइन इन करा.",
    openErpWebsite = "ERP वेबसाइट उघडा",
    demoUnavailableBody = "डेमो खाते आत्ता उपलब्ध नाही. थोड्या वेळाने पुन्हा प्रयत्न करा.",
    showAnotherSemester = "दुसरा सेमिस्टर पहा",
    showSemester = "सेमिस्टर दाखवा",
)
