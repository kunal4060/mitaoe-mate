package mitaoemate.features.login

import androidx.compose.runtime.Immutable
import mitaoemate.ui.AppLanguage

/**
 * Real-login copy in English, Hindi and Marathi, keyed by the same
 * [AppLanguage] the design module's `AppStrings` table uses
 * (`appStrings.appLanguage`). The app has no Compose string-resource
 * pipeline (see design Strings.kt), so — like that table — these are
 * typed fields: a missing translation is a compile error, never a
 * silent English fallback. Login-local because the design table is
 * another owner's file; fold these fields into `AppStrings` when that
 * owner next edits it. Copy already in `AppStrings` (sign in, signing
 * in, continue, show/hide password, the real-login subtitle) is used
 * from there, not duplicated here.
 *
 * Failure copy never echoes ERP wording and never suggests an
 * automatic retry: every next attempt is the student's own tap, and
 * the wait variants only ever show a wait the core itself reported.
 * `%1$s` / `%1$d` placeholders fill through `AppStrings.format`.
 *
 * Truth notes for the shipped build (real login open, manual captcha,
 * auto-captcha enabled but uncalibrated): the disclaimer says the
 * password *may* be saved on the phone — never that it always is —
 * and the checking status describes loading a captcha image, not a
 * solver reading one, because no auto-filled answer is ever used
 * while uncalibrated. The auto-filled/edited statuses stay for the
 * calibrated future and are unreachable until then.
 */
@Immutable
internal data class LoginStrings(
    val erpUsername: String,
    val erpPassword: String,
    val signingInAs: String,
    val rememberMe: String,
    val contactingErp: String,
    val useDifferentAccount: String,
    val realLoginDisclaimer: String,
    val couldntOpenLink: String,
    val noAppCanOpenLink: String,
    val captchaLabel: String,
    val captchaPlaceholder: String,
    val captchaChecking: String,
    val captchaAutoFilled: String,
    val captchaEdited: String,
    val captchaManual: String,
    val captchaNewImage: String,
    // Accessibility-only copy (never shown): what a screen reader says
    // for the captcha image itself and for the refresh button. The
    // image description must never carry the answer — it only names
    // the image and where to type what it shows.
    val captchaImageDescription: String,
    val captchaRefreshDescription: String,
    val failureNetwork: String,
    val failureInvalidCredentials: String,
    val failureCaptchaWrong: String,
    val failureCaptchaRequired: String,
    val failurePasswordExpired: String,
    val failureLockedOut: String,
    val failureLockedOutWait: String,
    val failureCoolingDown: String,
    val failureCoolingDownWait: String,
    val failureAttemptInFlight: String,
    val failureOutcomeUnknown: String,
    val failureErpUnavailable: String,
    val failureLayoutChanged: String,
    val failureInvalidArgument: String,
    val failureOther: String,
)

internal fun loginStrings(language: AppLanguage): LoginStrings = when (language) {
    AppLanguage.English -> EnglishLoginStrings
    AppLanguage.Hindi -> HindiLoginStrings
    AppLanguage.Marathi -> MarathiLoginStrings
}

private val EnglishLoginStrings = LoginStrings(
    erpUsername = "Student ID or college email",
    erpPassword = "ERP password",
    signingInAs = "Signing in as %1\$s",
    rememberMe = "Remember me on this phone",
    contactingErp = "Contacting the ERP…",
    useDifferentAccount = "Use a different account",
    realLoginDisclaimer = "Unofficial app: MITAOE Mate is not affiliated with MITAOE or MasterSoft. " +
        "The app sends your ERP password only to the MITAOE ERP to sign in — never to us or anyone else. " +
        "If it is saved on this phone to keep you signed in, it stays in the app's protected storage.",
    couldntOpenLink = "Couldn't open the link",
    noAppCanOpenLink = "It couldn't be opened on this phone.",
    captchaLabel = "Captcha",
    captchaPlaceholder = "Captcha image will appear here",
    captchaChecking = "Loading a captcha image…",
    captchaAutoFilled = "Auto-filled — check it against the image before signing in. You can edit it.",
    captchaEdited = "Edited — signing in will use exactly what you typed.",
    captchaManual = "Type the captcha shown above.",
    captchaNewImage = "New image",
    captchaImageDescription = "Captcha image. Type the characters shown in the image " +
        "into the captcha field below. If you cannot read it, get a new image.",
    captchaRefreshDescription = "Get a new captcha image",
    failureNetwork = "Couldn't reach the MITAOE ERP. Check your connection and try again.",
    failureInvalidCredentials = "The ERP didn't accept that username or password. Check both and try again.",
    failureCaptchaWrong = "That captcha was incorrect — your password may still be right. " +
        "Enter your password again and type the new captcha.",
    failureCaptchaRequired = "The ERP needs the captcha from its login page. " +
        "Enter your password again and type the captcha shown.",
    failurePasswordExpired = "Your ERP password has expired. Change it on the MITAOE ERP website, " +
        "then sign in here with the new one.",
    failureLockedOut = "Your ERP account is locked after too many failed attempts. " +
        "Wait before trying again, or contact the college office.",
    failureLockedOutWait = "Your ERP account is locked after too many failed attempts. " +
        "Try again in %1\$d seconds, or contact the college office.",
    failureCoolingDown = "Too many sign-in attempts. Wait a bit before trying again — don't keep tapping.",
    failureCoolingDownWait = "Too many sign-in attempts. Try again in %1\$d seconds — don't keep tapping.",
    failureAttemptInFlight = "A sign-in attempt is already in progress. Wait for it to finish.",
    failureOutcomeUnknown = "The sign-in was sent, but the ERP's answer couldn't be confirmed — " +
        "it may already have accepted it. Don't try again yet: check the MITAOE ERP website " +
        "first, and only sign in again if it shows you are not signed in.",
    failureErpUnavailable = "The MITAOE ERP isn't answering properly right now. Try again later.",
    failureLayoutChanged = "The ERP login page has changed, so the app couldn't read it. " +
        "Sign in on the MITAOE ERP website for now.",
    failureInvalidArgument = "That sign-in couldn't continue. Enter your password again to start again.",
    failureOther = "Sign-in couldn't be completed. Wait a bit, then try signing in again — don't keep tapping.",
)

private val HindiLoginStrings = LoginStrings(
    erpUsername = "स्टूडेंट ID या कॉलेज ईमेल",
    erpPassword = "ERP पासवर्ड",
    signingInAs = "%1\$s के रूप में साइन इन हो रहा है",
    rememberMe = "इस फ़ोन पर मुझे याद रखें",
    contactingErp = "ERP से संपर्क हो रहा है…",
    useDifferentAccount = "दूसरा खाता इस्तेमाल करें",
    realLoginDisclaimer = "अनौपचारिक ऐप: MITAOE Mate का MITAOE या MasterSoft से कोई संबंध नहीं है। " +
        "ऐप आपका ERP पासवर्ड केवल साइन इन के लिए MITAOE ERP को भेजता है — हमें या किसी और को कभी नहीं। " +
        "यदि वह आपको साइन इन रखने के लिए इस फ़ोन पर सहेजा जाता है, तो वह ऐप के सुरक्षित स्टोरेज में रहता है।",
    couldntOpenLink = "लिंक नहीं खुल पाया",
    noAppCanOpenLink = "वह इस फ़ोन पर नहीं खुल पाया।",
    captchaLabel = "कैप्चा",
    captchaPlaceholder = "कैप्चा छवि यहाँ दिखेगी",
    captchaChecking = "कैप्चा छवि लोड हो रही है…",
    captchaAutoFilled = "अपने आप भर गया — साइन इन से पहले छवि से मिलाकर देखें। आप इसे बदल सकते हैं।",
    captchaEdited = "बदल दिया गया — साइन इन में ठीक वही जाएगा जो आपने लिखा है।",
    captchaManual = "ऊपर दिखा कैप्चा लिखें।",
    captchaNewImage = "नई छवि",
    captchaImageDescription = "कैप्चा छवि। छवि में दिखे अक्षर नीचे के कैप्चा फ़ील्ड में लिखें। " +
        "यदि पढ़ न पाएँ, तो नई छवि लें।",
    captchaRefreshDescription = "नई कैप्चा छवि लें",
    failureNetwork = "MITAOE ERP तक नहीं पहुँच पाए। अपना कनेक्शन जाँचकर फिर कोशिश करें।",
    failureInvalidCredentials = "ERP ने वह यूज़रनेम या पासवर्ड स्वीकार नहीं किया। दोनों जाँचकर फिर कोशिश करें।",
    failureCaptchaWrong = "वह कैप्चा गलत था — आपका पासवर्ड फिर भी सही हो सकता है। " +
        "अपना पासवर्ड फिर डालें और नया कैप्चा लिखें।",
    failureCaptchaRequired = "ERP को उसके लॉगिन पेज का कैप्चा चाहिए। " +
        "अपना पासवर्ड फिर डालें और दिखा कैप्चा लिखें।",
    failurePasswordExpired = "आपका ERP पासवर्ड समाप्त हो गया है। MITAOE ERP वेबसाइट पर उसे बदलें, " +
        "फिर नए पासवर्ड से यहाँ साइन इन करें।",
    failureLockedOut = "बहुत अधिक असफल कोशिशों के बाद आपका ERP खाता लॉक हो गया है। " +
        "फिर कोशिश करने से पहले प्रतीक्षा करें, या कॉलेज कार्यालय से संपर्क करें।",
    failureLockedOutWait = "बहुत अधिक असफल कोशिशों के बाद आपका ERP खाता लॉक हो गया है। " +
        "%1\$d सेकंड में फिर कोशिश करें, या कॉलेज कार्यालय से संपर्क करें।",
    failureCoolingDown = "साइन इन की बहुत अधिक कोशिशें हो गईं। फिर कोशिश करने से पहले थोड़ी प्रतीक्षा करें — बार-बार न दबाएँ।",
    failureCoolingDownWait = "साइन इन की बहुत अधिक कोशिशें हो गईं। %1\$d सेकंड में फिर कोशिश करें — बार-बार न दबाएँ।",
    failureAttemptInFlight = "साइन इन की एक कोशिश पहले से चल रही है। उसके पूरे होने की प्रतीक्षा करें।",
    failureOutcomeUnknown = "साइन इन भेज दिया गया, लेकिन ERP का उत्तर पक्का नहीं हो पाया — " +
        "हो सकता है ERP ने उसे स्वीकार कर लिया हो। अभी फिर कोशिश न करें: पहले MITAOE ERP " +
        "वेबसाइट जाँच लें, और केवल तभी दोबारा साइन इन करें जब वहाँ दिखे कि आप साइन इन नहीं हैं।",
    failureErpUnavailable = "MITAOE ERP अभी ठीक से उत्तर नहीं दे रहा है। बाद में फिर कोशिश करें।",
    failureLayoutChanged = "ERP लॉगिन पेज बदल गया है, इसलिए ऐप उसे पढ़ नहीं पाया। " +
        "अभी MITAOE ERP वेबसाइट पर साइन इन करें।",
    failureInvalidArgument = "वह साइन इन आगे नहीं बढ़ पाया। फिर शुरू करने के लिए अपना पासवर्ड फिर डालें।",
    failureOther = "साइन इन पूरा नहीं हो पाया। थोड़ी प्रतीक्षा करें, फिर दोबारा साइन इन करने की कोशिश करें — बार-बार न दबाएँ।",
)

private val MarathiLoginStrings = LoginStrings(
    erpUsername = "विद्यार्थी ID किंवा कॉलेज ईमेल",
    erpPassword = "ERP पासवर्ड",
    signingInAs = "%1\$s म्हणून साइन इन होत आहे",
    rememberMe = "या फोनवर मला लक्षात ठेवा",
    contactingErp = "ERP शी संपर्क होत आहे…",
    useDifferentAccount = "दुसरे खाते वापरा",
    realLoginDisclaimer = "अनधिकृत अ‍ॅप: MITAOE Mate चा MITAOE किंवा MasterSoft शी कोणताही संबंध नाही. " +
        "अ‍ॅप तुमचा ERP पासवर्ड फक्त साइन इनसाठी MITAOE ERP ला पाठवते — आम्हाला किंवा इतर कोणालाही कधीही नाही. " +
        "तुम्हाला साइन इन ठेवण्यासाठी तो या फोनवर जतन केला गेल्यास, तो अ‍ॅपच्या सुरक्षित स्टोरेजमध्ये राहतो.",
    couldntOpenLink = "लिंक उघडता आली नाही",
    noAppCanOpenLink = "ती या फोनवर उघडता आली नाही.",
    captchaLabel = "कॅप्चा",
    captchaPlaceholder = "कॅप्चा प्रतिमा येथे दिसेल",
    captchaChecking = "कॅप्चा प्रतिमा लोड होत आहे…",
    captchaAutoFilled = "आपोआप भरले — साइन इनपूर्वी प्रतिमेशी तपासून पहा. तुम्ही ते बदलू शकता.",
    captchaEdited = "बदलले — साइन इनमध्ये नेमके तुम्ही लिहिले तेच जाईल.",
    captchaManual = "वर दिसलेला कॅप्चा लिहा.",
    captchaNewImage = "नवी प्रतिमा",
    captchaImageDescription = "कॅप्चा प्रतिमा. प्रतिमेत दिसलेली अक्षरे खालील कॅप्चा " +
        "फील्डमध्ये लिहा. वाचता येत नसल्यास नवी प्रतिमा मिळवा.",
    captchaRefreshDescription = "नवी कॅप्चा प्रतिमा मिळवा",
    failureNetwork = "MITAOE ERP पर्यंत पोहोचता आले नाही. तुमचे कनेक्शन तपासून पुन्हा प्रयत्न करा.",
    failureInvalidCredentials = "ERP ने ते युजरनेम किंवा पासवर्ड स्वीकारला नाही. दोन्ही तपासून पुन्हा प्रयत्न करा.",
    failureCaptchaWrong = "तो कॅप्चा चुकीचा होता — तुमचा पासवर्ड तरीही बरोबर असू शकतो. " +
        "तुमचा पासवर्ड पुन्हा टाका आणि नवा कॅप्चा लिहा.",
    failureCaptchaRequired = "ERP ला त्याच्या लॉगिन पेजचा कॅप्चा हवा आहे. " +
        "तुमचा पासवर्ड पुन्हा टाका आणि दिसलेला कॅप्चा लिहा.",
    failurePasswordExpired = "तुमचा ERP पासवर्ड संपला आहे. MITAOE ERP वेबसाइटवर तो बदला, " +
        "मग नव्या पासवर्डने येथे साइन इन करा.",
    failureLockedOut = "खूप अयशस्वी प्रयत्नांनंतर तुमचे ERP खाते लॉक झाले आहे. " +
        "पुन्हा प्रयत्न करण्यापूर्वी प्रतीक्षा करा, किंवा कॉलेज कार्यालयाशी संपर्क साधा.",
    failureLockedOutWait = "खूप अयशस्वी प्रयत्नांनंतर तुमचे ERP खाते लॉक झाले आहे. " +
        "%1\$d सेकंदांत पुन्हा प्रयत्न करा, किंवा कॉलेज कार्यालयाशी संपर्क साधा.",
    failureCoolingDown = "साइन इनचे खूप प्रयत्न झाले. पुन्हा प्रयत्न करण्यापूर्वी थोडी प्रतीक्षा करा — वारंवार दाबू नका.",
    failureCoolingDownWait = "साइन इनचे खूप प्रयत्न झाले. %1\$d सेकंदांत पुन्हा प्रयत्न करा — वारंवार दाबू नका.",
    failureAttemptInFlight = "साइन इनचा एक प्रयत्न आधीच सुरू आहे. तो पूर्ण होण्याची प्रतीक्षा करा.",
    failureOutcomeUnknown = "साइन इन पाठवले, पण ERP चे उत्तर निश्चित करता आले नाही — " +
        "ERP ने ते आधीच स्वीकारले असू शकते. आत्ताच पुन्हा प्रयत्न करू नका: आधी MITAOE ERP " +
        "वेबसाइट तपासा, आणि तेथे तुम्ही साइन इन नसल्याचे दिसल्यासच पुन्हा साइन इन करा.",
    failureErpUnavailable = "MITAOE ERP सध्या नीट उत्तर देत नाही. नंतर पुन्हा प्रयत्न करा.",
    failureLayoutChanged = "ERP लॉगिन पेज बदलले आहे, त्यामुळे अ‍ॅप ते वाचू शकले नाही. " +
        "सध्या MITAOE ERP वेबसाइटवर साइन इन करा.",
    failureInvalidArgument = "ते साइन इन पुढे जाऊ शकले नाही. पुन्हा सुरू करण्यासाठी तुमचा पासवर्ड पुन्हा टाका.",
    failureOther = "साइन इन पूर्ण होऊ शकले नाही. थोडी प्रतीक्षा करा, मग पुन्हा साइन इन करण्याचा प्रयत्न करा — वारंवार दाबू नका.",
)
