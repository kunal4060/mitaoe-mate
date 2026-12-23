package mitaoemate

import androidx.compose.runtime.Immutable
import mitaoemate.ui.AppLanguage

/**
 * Shell-only copy in English, Hindi and Marathi, keyed by the same
 * [AppLanguage] the design module's `AppStrings` table uses
 * (`appStrings.appLanguage`). The app has no Compose string-resource
 * pipeline (see design Strings.kt), so — like that table — these are
 * typed fields: a missing translation is a compile error, never a
 * silent English fallback. Shell-local because the design table is
 * another owner's file; fold these fields into `AppStrings` when that
 * owner next edits it. Copy already in `AppStrings` (sign out, the
 * login subtitle) is used from there, not duplicated here.
 */
@Immutable
internal data class ShellStrings(
    val couldntStart: String,
    val signInUnavailableTitle: String,
    val inviteGateMessage: String,
    val couldntOpenErpSite: String,
    val noBrowserCanOpenErp: String,
    val updateRequiredToSync: String,
)

internal fun shellStrings(language: AppLanguage): ShellStrings = when (language) {
    AppLanguage.English -> EnglishShellStrings
    AppLanguage.Hindi -> HindiShellStrings
    AppLanguage.Marathi -> MarathiShellStrings
}

private val EnglishShellStrings = ShellStrings(
    couldntStart = "Couldn't start",
    signInUnavailableTitle = "Sign-in isn't available",
    inviteGateMessage = "MITAOE Mate doesn't use invite codes. Sign out, then sign in " +
        "with your MITAOE ERP username and password.",
    couldntOpenErpSite = "Couldn't open the ERP site",
    noBrowserCanOpenErp = "No browser could open it. Try again.",
    updateRequiredToSync = "Update required to keep syncing",
)

private val HindiShellStrings = ShellStrings(
    couldntStart = "शुरू नहीं हो पाया",
    signInUnavailableTitle = "साइन इन उपलब्ध नहीं है",
    inviteGateMessage = "MITAOE Mate इनवाइट कोड इस्तेमाल नहीं करता। साइन आउट करें, फिर अपने " +
        "MITAOE ERP यूज़रनेम और पासवर्ड से साइन इन करें।",
    couldntOpenErpSite = "ERP साइट नहीं खुल पाई",
    noBrowserCanOpenErp = "कोई ब्राउज़र उसे नहीं खोल पाया। फिर कोशिश करें।",
    updateRequiredToSync = "सिंक जारी रखने के लिए अपडेट ज़रूरी है",
)

private val MarathiShellStrings = ShellStrings(
    couldntStart = "सुरू होऊ शकले नाही",
    signInUnavailableTitle = "साइन इन उपलब्ध नाही",
    inviteGateMessage = "MITAOE Mate इनव्हाइट कोड वापरत नाही. साइन आउट करा, मग तुमच्या " +
        "MITAOE ERP युजरनेम आणि पासवर्डने साइन इन करा.",
    couldntOpenErpSite = "ERP साइट उघडता आली नाही",
    noBrowserCanOpenErp = "कोणताही ब्राउझर ती उघडू शकला नाही. पुन्हा प्रयत्न करा.",
    updateRequiredToSync = "सिंक सुरू ठेवण्यासाठी अपडेट आवश्यक आहे",
)
