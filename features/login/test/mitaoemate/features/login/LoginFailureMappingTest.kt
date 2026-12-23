package mitaoemate.features.login

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue
import mitaoemate.core.CoreError
import mitaoemate.core.LoginFailureKind as FfiLoginFailureKind
import mitaoemate.ui.AppLanguage

class LoginFailureMappingTest {
    @Test
    fun ffiKindsMapOneForOneWithoutCollapse() {
        // Every structured core kind keeps its own UI kind — captcha
        // wrong, cooldown and lockout must not collapse into Other.
        val expected = mapOf(
            FfiLoginFailureKind.NETWORK to LoginFailureKind.Network,
            FfiLoginFailureKind.INVALID_CREDENTIALS to LoginFailureKind.InvalidCredentials,
            FfiLoginFailureKind.CAPTCHA_WRONG to LoginFailureKind.CaptchaWrong,
            FfiLoginFailureKind.CAPTCHA_REQUIRED to LoginFailureKind.CaptchaRequired,
            FfiLoginFailureKind.PASSWORD_EXPIRED to LoginFailureKind.PasswordExpired,
            FfiLoginFailureKind.LOCKED_OUT to LoginFailureKind.LockedOut,
            FfiLoginFailureKind.COOLING_DOWN to LoginFailureKind.CoolingDown,
            FfiLoginFailureKind.ATTEMPT_IN_FLIGHT to LoginFailureKind.AttemptInFlight,
            FfiLoginFailureKind.OUTCOME_UNKNOWN to LoginFailureKind.OutcomeUnknown,
            FfiLoginFailureKind.ERP_UNAVAILABLE to LoginFailureKind.ErpUnavailable,
            FfiLoginFailureKind.LAYOUT_CHANGED to LoginFailureKind.LayoutChanged,
            FfiLoginFailureKind.INVALID_ARGUMENT to LoginFailureKind.InvalidArgument,
            FfiLoginFailureKind.OTHER to LoginFailureKind.Other,
        )
        assertEquals(FfiLoginFailureKind.entries.size, expected.size)
        expected.forEach { (ffi, ui) -> assertEquals(ui, ffi.toUi(), ffi.name) }
    }

    @Test
    fun typedCoreErrorsMapDirectly() {
        assertEquals(LoginFailureKind.Network, loginFailureOf(CoreError.Offline).kind)
        assertEquals(LoginFailureKind.InvalidCredentials, loginFailureOf(CoreError.InvalidCredentials).kind)
        assertEquals(LoginFailureKind.ErpUnavailable, loginFailureOf(CoreError.ErpUnavailable("down")).kind)
        assertEquals(LoginFailureKind.InvalidArgument, loginFailureOf(CoreError.NotSignedIn).kind)
        assertEquals(LoginFailureKind.Other, loginFailureOf(CoreError.PasswordLocked).kind)
    }

    @Test
    fun coreOtherReasonsClassifyToTheirOwnKinds() {
        // The exact student-facing reasons the core folds into
        // CoreError.Other (erp_client_error in session.rs, ErpError
        // display text): each classifies to its own kind, so the UI
        // never shows one generic failure for all of them.
        val cases = mapOf(
            "That captcha was incorrect. Enter the new one." to LoginFailureKind.CaptchaWrong,
            "ERP needs the captcha from its login page. Enter it to sign in." to
                LoginFailureKind.CaptchaRequired,
            "Your ERP password has expired. Change it on the ERP portal." to
                LoginFailureKind.PasswordExpired,
            "A sign-in attempt is already in progress." to LoginFailureKind.AttemptInFlight,
            "The sign-in was sent but ERP's answer couldn't be confirmed. " +
                "Check ERP before trying again." to LoginFailureKind.OutcomeUnknown,
            "Couldn't read the ERP login page: form missing" to LoginFailureKind.LayoutChanged,
            "Your ERP sign-in expired. Sign in again to continue." to LoginFailureKind.InvalidArgument,
        )
        cases.forEach { (reason, kind) ->
            assertEquals(kind, loginFailureOf(CoreError.Other(reason)).kind, reason)
        }
    }

    @Test
    fun layoutChangedDetailSlugKeepsOnlyTheStaticParserDetail() {
        // The core's static internal detail survives for the log, so a
        // layout drift is diagnosable instead of a bare kind.
        assertEquals(
            "no password form on the page",
            layoutChangedDetailSlug("Couldn't read the ERP login page: no password form on the page"),
        )
        // Case and punctuation are normalised away, not logged raw.
        assertEquals(
            "password form does not submit by post",
            layoutChangedDetailSlug(
                "Couldn't read the ERP login page: password form does not submit by POST",
            ),
        )
        assertEquals(
            "several password fields on the login form ambiguous",
            layoutChangedDetailSlug(
                "Couldn't read the ERP login page: " +
                    "several password fields on the login form; ambiguous",
            ),
        )
        // Anything outside [a-z0-9 _-] is stripped, and the slug is capped.
        val hostile = layoutChangedDetailSlug(
            "Couldn't read the ERP login page: <b>user@example.com</b> " + "x".repeat(200),
        )
        assertTrue(hostile != null && hostile.length <= 80, hostile.toString())
        assertTrue(
            hostile.orEmpty().all { it in 'a'..'z' || it in '0'..'9' || it == ' ' || it == '_' || it == '-' },
            hostile.toString(),
        )
        // Only the core's exact layout shape yields a slug: other
        // reasons (which can carry ERP wording), a page segment that is
        // not a bare internal page name, and an empty detail yield none.
        assertNull(layoutChangedDetailSlug("Authentication failed: account not provisioned"))
        assertNull(layoutChangedDetailSlug("Couldn't read the ERP login form: form missing"))
        assertNull(
            layoutChangedDetailSlug("Couldn't read the ERP <html>body</html> page: form missing"),
        )
        assertNull(layoutChangedDetailSlug("Couldn't read the ERP login page: "))
        assertNull(layoutChangedDetailSlug("Couldn't read the ERP login page: !!!"))
    }

    @Test
    fun cooldownAndLockoutCarryOnlyTheCoreReportedWait() {
        val cooling = loginFailureOf(CoreError.Other("Too many attempts. Try again in 45 seconds."))
        assertEquals(LoginFailureKind.CoolingDown, cooling.kind)
        assertEquals(45L, cooling.retryAfterSeconds)

        val locked = loginFailureOf(
            CoreError.Other("Your ERP account is locked. Try again in 900 seconds."),
        )
        assertEquals(LoginFailureKind.LockedOut, locked.kind)
        assertEquals(900L, locked.retryAfterSeconds)

        // No printed wait: none is guessed.
        val lockedUnknown = loginFailureOf(
            CoreError.Other("Your ERP account is locked. Try again later or contact the college office."),
        )
        assertEquals(LoginFailureKind.LockedOut, lockedUnknown.kind)
        assertNull(lockedUnknown.retryAfterSeconds)

        // An absurd wait from a reworded reason is dropped, not shown.
        val absurd = loginFailureOf(CoreError.Other("Too many attempts. Try again in 99999999 seconds."))
        assertEquals(LoginFailureKind.CoolingDown, absurd.kind)
        assertNull(absurd.retryAfterSeconds)
    }

    @Test
    fun unrecognisedOtherStaysGenericAndNeverEchoesWording() {
        // An Other reason can carry ERP wording; it stays the generic
        // kind and the failure value carries no text at all.
        val failure = loginFailureOf(CoreError.Other("Authentication failed: account not provisioned"))
        assertEquals(LoginFailureKind.Other, failure.kind)
        assertNull(failure.retryAfterSeconds)
    }

    @Test
    fun errorAttachesOnlyToFieldsTheFailureJudged() {
        // Credential failures mark the judged field(s): the ERP does
        // not say which half of the pair was wrong, so invalid
        // credentials mark both; an expired password marks only it.
        assertEquals(
            setOf(LoginErrorField.Username, LoginErrorField.Password),
            loginErrorFields(LoginFailureKind.InvalidCredentials),
        )
        assertEquals(
            setOf(LoginErrorField.Password),
            loginErrorFields(LoginFailureKind.PasswordExpired),
        )
        // Captcha failures mark the captcha alone — never the
        // password the ERP may not have judged.
        assertEquals(setOf(LoginErrorField.Captcha), loginErrorFields(LoginFailureKind.CaptchaWrong))
        assertEquals(setOf(LoginErrorField.Captcha), loginErrorFields(LoginFailureKind.CaptchaRequired))
        // Everything that judged no field is live-region only: no
        // field is marked invalid for a network, cooldown, lockout,
        // in-flight, unknown-outcome, ERP/layout/session or
        // unclassified failure, and no failure marks nothing.
        val liveRegionOnly = listOf(
            LoginFailureKind.Network,
            LoginFailureKind.LockedOut,
            LoginFailureKind.CoolingDown,
            LoginFailureKind.AttemptInFlight,
            LoginFailureKind.OutcomeUnknown,
            LoginFailureKind.ErpUnavailable,
            LoginFailureKind.LayoutChanged,
            LoginFailureKind.InvalidArgument,
            LoginFailureKind.Other,
        )
        liveRegionOnly.forEach { kind ->
            assertEquals(emptySet(), loginErrorFields(kind), kind.name)
        }
        assertEquals(emptySet(), loginErrorFields(null))
        // Exhaustive: every kind is accounted for above, so a new
        // kind cannot silently inherit a field association.
        assertEquals(LoginFailureKind.entries.size, liveRegionOnly.size + 4)
    }

    @Test
    fun onlyGateRefusalsPreserveThePendingChallenge() {
        // Cooling down, locked out and attempt-in-flight refused the
        // tap before anything was sent, so the core's pending
        // challenge survives and the UI stays on the captcha step.
        // Every other kind — outcome-unknown above all, where the ERP
        // may already have accepted the sign-in — consumed or lost
        // the challenge and must not keep it for an immediate retry.
        val preserving = listOf(
            LoginFailureKind.CoolingDown,
            LoginFailureKind.LockedOut,
            LoginFailureKind.AttemptInFlight,
        )
        preserving.forEach { kind -> assertTrue(isGateRefusal(kind), kind.name) }
        val consumed = LoginFailureKind.entries - preserving.toSet()
        consumed.forEach { kind -> assertEquals(false, isGateRefusal(kind), kind.name) }
        assertEquals(LoginFailureKind.entries.size, preserving.size + consumed.size)
    }

    @Test
    fun gateWaitCountsDownOnlyACoreReportedCoolingOrLockedWait() {
        assertEquals(45L, gateWaitSeconds(LoginFailureKind.CoolingDown, 45L))
        assertEquals(900L, gateWaitSeconds(LoginFailureKind.LockedOut, 900L))
        // No reported wait: none is guessed and sign-in is not
        // disabled indefinitely on an unknown duration.
        assertNull(gateWaitSeconds(LoginFailureKind.CoolingDown, null))
        assertNull(gateWaitSeconds(LoginFailureKind.LockedOut, null))
        assertNull(gateWaitSeconds(LoginFailureKind.CoolingDown, 0L))
        assertNull(gateWaitSeconds(LoginFailureKind.LockedOut, -5L))
        // Attempt-in-flight has no wait to count, and a stray
        // retry-after on a non-gate kind starts no countdown.
        assertNull(gateWaitSeconds(LoginFailureKind.AttemptInFlight, 45L))
        assertNull(gateWaitSeconds(LoginFailureKind.OutcomeUnknown, 45L))
        assertNull(gateWaitSeconds(LoginFailureKind.Network, 45L))
    }

    @Test
    fun outcomeUnknownCopySaysCheckErpBeforeAnyRetry() {
        // The POST was sent and may have been accepted: the copy must
        // say so and send the student to check the ERP first, never
        // invite an immediate retry, in every language.
        AppLanguage.entries.forEach { language ->
            val copy = loginStrings(language)
            assertTrue(copy.failureOutcomeUnknown.contains("MITAOE ERP"), language.name)
        }
        val english = loginStrings(AppLanguage.English).failureOutcomeUnknown
        assertTrue(english.contains("may already have accepted"), english)
        assertTrue(english.contains("Don't try again yet"), english)
        assertTrue(english.contains("only sign in again if"), english)
    }

    @Test
    fun loginCopyExistsInAllThreeLanguages() {
        // Typed fields already make a missing translation a compile
        // error; this pins that no field is blank and the wait
        // templates keep their placeholder in every language.
        AppLanguage.entries.forEach { language ->
            val copy = loginStrings(language)
            val fields = listOf(
                copy.erpUsername, copy.erpPassword, copy.signingInAs, copy.rememberMe,
                copy.contactingErp, copy.useDifferentAccount, copy.realLoginDisclaimer,
                copy.couldntOpenLink, copy.noAppCanOpenLink, copy.captchaLabel,
                copy.captchaPlaceholder, copy.captchaChecking, copy.captchaAutoFilled,
                copy.captchaEdited, copy.captchaManual, copy.captchaNewImage,
                copy.captchaImageDescription, copy.captchaRefreshDescription,
                copy.failureNetwork, copy.failureInvalidCredentials, copy.failureCaptchaWrong,
                copy.failureCaptchaRequired, copy.failurePasswordExpired, copy.failureLockedOut,
                copy.failureLockedOutWait, copy.failureCoolingDown, copy.failureCoolingDownWait,
                copy.failureAttemptInFlight, copy.failureOutcomeUnknown, copy.failureErpUnavailable,
                copy.failureLayoutChanged, copy.failureInvalidArgument, copy.failureOther,
            )
            // All 33 fields, in every language — parity is pinned, not
            // just non-blankness of whichever fields happen to be listed.
            assertEquals(33, fields.size, language.name)
            assertTrue(fields.all { it.isNotBlank() }, language.name)
            // Real login exists in this build: no login copy may claim
            // it is still coming, in any language.
            assertTrue(
                fields.none {
                    it.contains("coming soon", ignoreCase = true) ||
                        it.contains("जल्द आ रहा") || it.contains("लवकरच येत")
                },
                language.name,
            )
            // The disclaimer names both parties it disclaims in every
            // language, so a translation cannot drop the non-affiliation.
            assertTrue(copy.realLoginDisclaimer.contains("MITAOE"), language.name)
            assertTrue(copy.realLoginDisclaimer.contains("MasterSoft"), language.name)
            assertTrue(copy.signingInAs.contains("%1\$s"), language.name)
            assertTrue(copy.failureLockedOutWait.contains("%1\$d"), language.name)
            assertTrue(copy.failureCoolingDownWait.contains("%1\$d"), language.name)
            // Captcha-wrong copy must not blame the password.
            assertTrue(copy.failureCaptchaWrong != copy.failureInvalidCredentials, language.name)
            // The refresh button's accessible label names what it
            // refreshes, so it cannot collapse to the visible
            // "new image" text that needs visual context.
            assertTrue(copy.captchaRefreshDescription != copy.captchaNewImage, language.name)
        }
    }
}
