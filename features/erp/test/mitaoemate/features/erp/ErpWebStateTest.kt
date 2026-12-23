package mitaoemate.features.erp

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertIs
import kotlin.test.assertNull
import kotlin.test.assertTrue
import mitaoemate.core.WebSession
import mitaoemate.data.Problem
import mitaoemate.data.ProblemKind

class ErpWebStateTest {
    private val session1 = WebSession(baseUrl = "https://mitaoe.mastersofterp.in", startUrl = "https://mitaoe.mastersofterp.in/erp/content")
    private val session2 = WebSession(baseUrl = "https://mitaoe.mastersofterp.in", startUrl = "https://mitaoe.mastersofterp.in/erp/content?2")

    // Rust maps a CoreError (problemOf), and host tests load no Rust library.
    private val offlineProblem = Problem(ProblemKind.OFFLINE, "No internet connection", "Check your connection.", "f1", retryable = true, userInitiated = true, scope = null)

    private fun openToActive(nowMs: Long = 1_000L): ErpWebState {
        var state = ErpWebState()
        val opened = state.reduce(ErpWebEvent.Open, nowMs)
        state = opened.state
        val prepare = assertIs<ErpWebEffect.Prepare>(opened.effects.single())
        state = state.reduce(ErpWebEvent.ViewAttached(0), nowMs).state
        state = state.reduce(ErpWebEvent.PrepareSucceeded(prepare.requestId, session1), nowMs).state
        assertEquals(ErpWebPhase.Active(session1, ErpRecovery.Ready), state.phase)
        return state
    }

    @Test
    fun initialPrepareOpensSessionWhenViewAlreadyAttached() {
        val opened = ErpWebState().reduce(ErpWebEvent.Open, nowMs = 100L)
        assertEquals(ErpWebPhase.Preparing(requestId = 1L, force = false), opened.state.phase)
        assertEquals(listOf(ErpWebEffect.Prepare(1L, ErpWebState.FLOW_OPEN, force = false)), opened.effects)

        val attached = opened.state.reduce(ErpWebEvent.ViewAttached(generation = 0), nowMs = 120L)
        assertTrue(attached.state.viewAttached)
        assertEquals(ErpWebPhase.Preparing(requestId = 1L, force = false), attached.state.phase)
        assertEquals(emptyList(), attached.effects)

        val ready = attached.state.reduce(ErpWebEvent.PrepareSucceeded(1L, session1), nowMs = 200L)
        assertEquals(ErpWebPhase.Active(session1, ErpRecovery.Ready), ready.state.phase)
        assertEquals(listOf(ErpWebEffect.OpenSession(session1)), ready.effects)
    }

    @Test
    fun initialPrepareWaitsForViewWhenSessionCompletesFirst() {
        val opened = ErpWebState().reduce(ErpWebEvent.Open, nowMs = 100L)
        val waiting = opened.state.reduce(ErpWebEvent.PrepareSucceeded(1L, session1), nowMs = 150L)
        assertEquals(ErpWebPhase.WaitingForView(session1, ErpRecovery.Ready), waiting.state.phase)
        assertEquals(emptyList(), waiting.effects)

        val active = waiting.state.reduce(ErpWebEvent.ViewAttached(generation = 0), nowMs = 180L)
        assertTrue(active.state.viewAttached)
        assertEquals(ErpWebPhase.Active(session1, ErpRecovery.Ready), active.state.phase)
        assertEquals(listOf(ErpWebEffect.OpenSession(session1)), active.effects)
    }

    @Test
    fun rendererCrashWhilePreparingReusesInFlightPrepareAndOpensAfterViewAttaches() {
        val opened = ErpWebState().reduce(ErpWebEvent.Open, nowMs = 1_000L)
        val attached = opened.state.reduce(ErpWebEvent.ViewAttached(0), nowMs = 1_050L)

        // Renderer dies while request 1 is still talking to Rust: destroy view, keep request 1 in flight.
        val lost = attached.state.reduce(ErpWebEvent.RenderProcessLost("f1"), nowMs = 1_100L)
        assertFalse(lost.state.viewAttached)
        assertEquals(1, lost.state.viewGeneration)
        assertEquals(1_100L, lost.state.lastLossMs)
        assertEquals(ErpWebPhase.Preparing(requestId = 1L, force = false), lost.state.phase)
        assertEquals(listOf(ErpWebEffect.DestroyView), lost.effects)

        // Stale ViewAttached from generation 0 is ignored.
        val staleAttach = lost.state.reduce(ErpWebEvent.ViewAttached(0), nowMs = 1_110L)
        assertFalse(staleAttach.state.viewAttached)
        assertEquals(emptyList(), staleAttach.effects)

        // Prepare completes before AndroidView attaches generation 1 -> WaitingForView, not lost.
        val waiting = staleAttach.state.reduce(ErpWebEvent.PrepareSucceeded(1L, session1), nowMs = 1_150L)
        assertEquals(ErpWebPhase.WaitingForView(session1, ErpRecovery.Ready), waiting.state.phase)
        assertEquals(emptyList(), waiting.effects)

        // New WebView attaches -> opens session immediately.
        val active = waiting.state.reduce(ErpWebEvent.ViewAttached(1), nowMs = 1_200L)
        assertTrue(active.state.viewAttached)
        assertEquals(ErpWebPhase.Active(session1, ErpRecovery.Ready), active.state.phase)
        assertEquals(listOf(ErpWebEffect.OpenSession(session1)), active.effects)
    }

    @Test
    fun rendererCrashAfterActiveWaitsForRecreatedViewInsteadOfDroppingSession() {
        val active = openToActive(nowMs = 5_000L)

        val lost = active.reduce(ErpWebEvent.RenderProcessLost("f2"), nowMs = 10_000L)
        assertFalse(lost.state.viewAttached)
        assertEquals(1, lost.state.viewGeneration)
        assertEquals(ErpWebPhase.Preparing(requestId = 2L, force = false), lost.state.phase)
        assertEquals(
            listOf(ErpWebEffect.DestroyView, ErpWebEffect.Prepare(2L, ErpWebState.FLOW_OPEN, force = false)),
            lost.effects,
        )

        // Prepare completes while WebView is still torn down.
        val waiting = lost.state.reduce(ErpWebEvent.PrepareSucceeded(2L, session2), nowMs = 10_050L)
        assertEquals(ErpWebPhase.WaitingForView(session2, ErpRecovery.Ready), waiting.state.phase)
        assertEquals(emptyList(), waiting.effects)

        // Recreated WebView attaches -> opens the prepared session.
        val reopened = waiting.state.reduce(ErpWebEvent.ViewAttached(1), nowMs = 10_100L)
        assertEquals(ErpWebPhase.Active(session2, ErpRecovery.Ready), reopened.state.phase)
        assertEquals(listOf(ErpWebEffect.OpenSession(session2)), reopened.effects)
    }

    @Test
    fun rendererCrashAfterActiveOpensImmediatelyWhenViewAttachesBeforePrepareFinishes() {
        val active = openToActive(nowMs = 5_000L)
        val lost = active.reduce(ErpWebEvent.RenderProcessLost("f2"), nowMs = 10_000L)
        val attached = lost.state.reduce(ErpWebEvent.ViewAttached(1), nowMs = 10_020L)
        assertTrue(attached.state.viewAttached)
        assertEquals(ErpWebPhase.Preparing(requestId = 2L, force = false), attached.state.phase)

        val reopened = attached.state.reduce(ErpWebEvent.PrepareSucceeded(2L, session2), nowMs = 10_050L)
        assertEquals(ErpWebPhase.Active(session2, ErpRecovery.Ready), reopened.state.phase)
        assertEquals(listOf(ErpWebEffect.OpenSession(session2)), reopened.effects)
    }

    @Test
    fun repeatedRendererCrashWithinCooldownStopsInCrashedAndRecoversAfterCooldownOrRetry() {
        val active = openToActive(nowMs = 1_000L)
        val firstLoss = active.reduce(ErpWebEvent.RenderProcessLost("f1"), nowMs = 10_000L)
        assertEquals(ErpWebPhase.Preparing(requestId = 2L, force = false), firstLoss.state.phase)

        // Second crash 29.999 s later while Preparing -> cancels prepare and enters Crashed.
        val secondLoss = firstLoss.state.reduce(ErpWebEvent.RenderProcessLost("f2"), nowMs = 39_999L)
        val crashed = assertIs<ErpWebPhase.Crashed>(secondLoss.state.phase)
        assertEquals(39_999L, crashed.lastLossMs)
        assertEquals("f2", crashed.problem.flow)
        assertEquals(ProblemKind.UNEXPECTED, crashed.problem.kind)
        assertEquals(listOf(ErpWebEffect.DestroyView, ErpWebEffect.CancelPrepare), secondLoss.effects)

        // Stale completion for cancelled request 2 is ignored while Crashed.
        val stale = secondLoss.state.reduce(ErpWebEvent.PrepareSucceeded(2L, session2), nowMs = 40_000L)
        assertEquals(secondLoss.state, stale.state)
        assertEquals(emptyList(), stale.effects)

        // View attaches while Crashed, then user taps Retry.
        val attached = secondLoss.state.reduce(ErpWebEvent.ViewAttached(2), nowMs = 40_100L)
        val retried = attached.state.reduce(ErpWebEvent.Retry, nowMs = 40_200L)
        assertEquals(ErpWebPhase.Preparing(requestId = 3L, force = false), retried.state.phase)
        assertEquals(listOf(ErpWebEffect.Prepare(3L, ErpWebState.FLOW_OPEN, force = false)), retried.effects)

        val activeAgain = retried.state.reduce(ErpWebEvent.PrepareSucceeded(3L, session2), nowMs = 40_500L).state
        // Crash at exact 30 s boundary after lastLossMs (39_999 + 30_000 = 69_999) is no longer repeated.
        val afterCooldown = activeAgain.reduce(ErpWebEvent.RenderProcessLost("f3"), nowMs = 69_999L)
        assertEquals(ErpWebPhase.Preparing(requestId = 4L, force = false), afterCooldown.state.phase)
        assertEquals(
            listOf(ErpWebEffect.DestroyView, ErpWebEffect.Prepare(4L, ErpWebState.FLOW_OPEN, force = false)),
            afterCooldown.effects,
        )
    }

    @Test
    fun stalePrepareCompletionAndFailureAreIgnoredWhenSuperseded() {
        val opened = ErpWebState().reduce(ErpWebEvent.Open, nowMs = 100L)
        val attached = opened.state.reduce(ErpWebEvent.ViewAttached(0), nowMs = 110L)

        // Opened again while request 1 is still in flight -> cancels 1 and starts 2.
        val superseded = attached.state.reduce(ErpWebEvent.Open, nowMs = 150L)
        assertEquals(ErpWebPhase.Preparing(requestId = 2L, force = false), superseded.state.phase)
        assertEquals(
            listOf(ErpWebEffect.CancelPrepare, ErpWebEffect.Prepare(2L, ErpWebState.FLOW_OPEN, force = false)),
            superseded.effects,
        )

        // Stale request 1 succeeding or failing cannot overwrite request 2.
        val staleSuccess = superseded.state.reduce(ErpWebEvent.PrepareSucceeded(1L, session1), nowMs = 160L)
        assertEquals(superseded.state, staleSuccess.state)
        assertEquals(emptyList(), staleSuccess.effects)

        val staleFail = superseded.state.reduce(
            ErpWebEvent.PrepareFailed(1L, offlineProblem),
            nowMs = 170L,
        )
        assertEquals(superseded.state, staleFail.state)
        assertEquals(emptyList(), staleFail.effects)

        // Request 2 succeeds normally.
        val active = superseded.state.reduce(ErpWebEvent.PrepareSucceeded(2L, session2), nowMs = 200L)
        assertEquals(ErpWebPhase.Active(session2, ErpRecovery.Ready), active.state.phase)
        assertEquals(listOf(ErpWebEffect.OpenSession(session2)), active.effects)
    }

    @Test
    fun loginPageAutoReloginsOnceThenPromptsAndAuthenticatedResetsCycle() {
        val active = openToActive(nowMs = 1_000L)

        // First login bounce auto-relogins with force = true.
        val autoRelogin = active.reduce(ErpWebEvent.LoginPageHit, nowMs = 2_000L)
        assertEquals(ErpWebPhase.Preparing(requestId = 2L, force = true), autoRelogin.state.phase)
        assertEquals(listOf(ErpWebEffect.Prepare(2L, ErpWebState.FLOW_RELOGIN, force = true)), autoRelogin.effects)

        // Duplicate LoginPageHit while relogin is in flight is ignored.
        val duplicateWhilePreparing = autoRelogin.state.reduce(ErpWebEvent.LoginPageHit, nowMs = 2_100L)
        assertEquals(autoRelogin.state, duplicateWhilePreparing.state)
        assertEquals(emptyList(), duplicateWhilePreparing.effects)

        // Relogin succeeds -> lands in Active with AutoRelogin recovery.
        val relogged = autoRelogin.state.reduce(ErpWebEvent.PrepareSucceeded(2L, session2), nowMs = 2_500L)
        assertEquals(ErpWebPhase.Active(session2, ErpRecovery.AutoRelogin), relogged.state.phase)
        assertEquals(listOf(ErpWebEffect.OpenSession(session2)), relogged.effects)

        // Second login bounce without seeing an authenticated page -> PromptRelogin dialog.
        val prompt = relogged.state.reduce(ErpWebEvent.LoginPageHit, nowMs = 3_000L)
        assertEquals(ErpWebPhase.Active(session2, ErpRecovery.PromptRelogin), prompt.state.phase)
        assertEquals(emptyList(), prompt.effects)

        // Another hit while prompt is open is a no-op.
        val promptAgain = prompt.state.reduce(ErpWebEvent.LoginPageHit, nowMs = 3_100L)
        assertEquals(prompt.state, promptAgain.state)

        // Dismissing returns to AutoRelogin (next bounce prompts again instead of auto-relogging).
        val dismissed = prompt.state.reduce(ErpWebEvent.DismissReloginPrompt, nowMs = 3_200L)
        assertEquals(ErpWebPhase.Active(session2, ErpRecovery.AutoRelogin), dismissed.state.phase)
        val reprompted = dismissed.state.reduce(ErpWebEvent.LoginPageHit, nowMs = 3_300L)
        assertEquals(ErpWebPhase.Active(session2, ErpRecovery.PromptRelogin), reprompted.state.phase)

        // Confirming prompt triggers forced relogin.
        val manualRelogin = reprompted.state.reduce(ErpWebEvent.ConfirmRelogin, nowMs = 3_400L)
        assertEquals(ErpWebPhase.Preparing(requestId = 3L, force = true), manualRelogin.state.phase)
        assertEquals(listOf(ErpWebEffect.Prepare(3L, ErpWebState.FLOW_RELOGIN, force = true)), manualRelogin.effects)

        val manualActive = manualRelogin.state.reduce(ErpWebEvent.PrepareSucceeded(3L, session1), nowMs = 3_800L).state
        assertEquals(ErpWebPhase.Active(session1, ErpRecovery.AutoRelogin), manualActive.phase)

        // Seeing a signed-in page resets recovery back to Ready, allowing a fresh auto-relogin later.
        val authed = manualActive.reduce(ErpWebEvent.Authenticated, nowMs = 4_000L)
        assertEquals(ErpWebPhase.Active(session1, ErpRecovery.Ready), authed.state.phase)

        val laterBounce = authed.state.reduce(ErpWebEvent.LoginPageHit, nowMs = 5_000L)
        assertEquals(ErpWebPhase.Preparing(requestId = 4L, force = true), laterBounce.state.phase)
        assertEquals(listOf(ErpWebEffect.Prepare(4L, ErpWebState.FLOW_RELOGIN, force = true)), laterBounce.effects)
    }

    @Test
    fun failureAndManualRetryRecoversAndRetryIsIgnoredWhenNotFailed() {
        val opened = ErpWebState().reduce(ErpWebEvent.Open, nowMs = 100L)
        val attached = opened.state.reduce(ErpWebEvent.ViewAttached(0), nowMs = 110L)
        // Retry while Preparing is a no-op.
        assertEquals(emptyList(), attached.state.reduce(ErpWebEvent.Retry, nowMs = 120L).effects)

        val offline = offlineProblem
        val failed = attached.state.reduce(ErpWebEvent.PrepareFailed(1L, offline), nowMs = 200L)
        assertEquals(ErpWebPhase.Failed(offline), failed.state.phase)

        val retried = failed.state.reduce(ErpWebEvent.Retry, nowMs = 300L)
        assertEquals(ErpWebPhase.Preparing(requestId = 2L, force = false), retried.state.phase)
        assertEquals(listOf(ErpWebEffect.Prepare(2L, ErpWebState.FLOW_OPEN, force = false)), retried.effects)

        val active = retried.state.reduce(ErpWebEvent.PrepareSucceeded(2L, session1), nowMs = 400L)
        assertEquals(ErpWebPhase.Active(session1, ErpRecovery.Ready), active.state.phase)
        assertEquals(listOf(ErpWebEffect.OpenSession(session1)), active.effects)

        // Retry while Active is a no-op.
        assertEquals(emptyList(), active.state.reduce(ErpWebEvent.Retry, nowMs = 500L).effects)
    }

    @Test
    fun formatBytesMatchesHumanShortSizes() {
        assertEquals("0 B", formatBytes(-10L))
        assertEquals("0 B", formatBytes(0L))
        assertEquals("999 B", formatBytes(999L))
        assertEquals("1 KB", formatBytes(1_000L))
        assertEquals("1.5 KB", formatBytes(1_540L))
        assertEquals("123 KB", formatBytes(123_456L))
        // The band just under a boundary rounds up into the next unit, never
        // to "1000 KB" / "1000 MB".
        assertEquals("999 KB", formatBytes(999_949L))
        assertEquals("1 MB", formatBytes(999_950L))
        assertEquals("1 MB", formatBytes(999_999L))
        assertEquals("1 GB", formatBytes(999_950_000L))
        assertEquals("1.5 MB", formatBytes(1_500_000L))
        assertEquals("15.4 MB", formatBytes(15_400_000L))
        assertEquals("1.2 GB", formatBytes(1_200_000_000L))
    }

    @Test
    fun erpUrlPathStripsOriginQueryAndFragment() {
        assertEquals("", erpUrlPath(""))
        assertEquals("", erpUrlPath("https://mitaoe.mastersofterp.in"))
        assertEquals("/erp/content", erpUrlPath("https://mitaoe.mastersofterp.in/erp/content?token=secret#top"))
        assertEquals("academics/common/StudentTimeTable", erpUrlPath("academics/common/StudentTimeTable?x=1"))
    }

    @Test
    fun erpLogRouteNeverCarriesTheFullPathOrSessionSegment() {
        // The first segment (ERP's session-encrypted segment under the root) is
        // always dropped; only plain later route words survive for the log.
        assertEquals("", erpLogRoute(""))
        assertEquals("", erpLogRoute("https://mitaoe.mastersofterp.in"))
        assertEquals("", erpLogRoute("https://mitaoe.mastersofterp.in/Ab3dEf7Gh9JkLm2Np5Qr8StUvWx"))
        assertEquals("login", erpLogRoute("https://mitaoe.mastersofterp.in/erp/login"))
        assertEquals("content", erpLogRoute("https://mitaoe.mastersofterp.in/erp/content?token=<redacted>#top"))
        assertEquals("common/StudentTimeTable", erpLogRoute("academics/common/StudentTimeTable?x=1"))
        assertEquals("js/app.js", erpLogRoute("https://mitaoe.mastersofterp.in/assets/js/app.js"))
        val encrypted = "Ab3dEf7Gh9JkLm2Np5Qr8StUvWx"
        val route = erpLogRoute("https://anything@mitaoe.mastersofterp.in/$encrypted/student/StudentProfile?token=<redacted>")
        assertEquals("student/StudentProfile", route)
        assertFalse(route.contains(encrypted))
        // A token in a later segment is redacted too: opaque, encoded, numeric
        // and jsessionid-style segments never reach the log as written.
        assertEquals("redacted", erpLogRoute("https://mitaoe.mastersofterp.in/erp/$encrypted"))
        assertEquals("redacted", erpLogRoute("https://mitaoe.mastersofterp.in/erp/abcdef1234567890abcdef12"))
        assertEquals("redacted", erpLogRoute("https://mitaoe.mastersofterp.in/erp/%41b3dEf7Gh9Jk"))
        assertEquals("redacted", erpLogRoute("https://mitaoe.mastersofterp.in/erp/login;jsessionid=ABC123"))
        assertEquals("downloadPdf/redacted", erpLogRoute("https://mitaoe.mastersofterp.in/$encrypted/downloadPdf/123456"))
    }

    @Test
    fun jsStringLiteralEscapesQuotesBackslashesAndControls() {
        assertEquals("\"plain\"", ErpScripts.jsStringLiteral("plain"))
        assertEquals("\"a\\\"b\\\\c\\/d\\ne\\u0000\\u2028\"", ErpScripts.jsStringLiteral("a\"b\\c/d\ne\u0000\u2028"))
    }

    @Test
    fun webViewErrorMessagesDistinguishErpOutageFromOffline() {
        assertTrue(erpLoadErrorMessage(timedOut = true, online = false).contains("ERP isn't responding"))
        assertTrue(erpLoadErrorMessage(timedOut = false, online = true).contains("ERP isn't responding"))
        assertTrue(erpLoadErrorMessage(timedOut = false, online = false).contains("Check your internet connection"))
        for (status in 502..504) {
            assertTrue(erpHttpErrorMessage(status).contains("ERP isn't responding"), "HTTP $status")
        }
        assertTrue(erpHttpErrorMessage(500).contains("problem loading this page"))
    }

    @Test
    fun erpAddressShowsThePageActuallyShown() {
        assertEquals(ErpAddress("mitaoe.mastersofterp.in", secure = true, erp = true), erpAddress("https://mitaoe.mastersofterp.in/erp/content?token=x"))
        assertEquals(ErpAddress("mitaoe.mastersofterp.in", secure = true, erp = true), erpAddress("https://mitaoe.mastersofterp.in:443/erp/content"))
        // A redirect off ERP, a downgrade, and lookalikes are none of them ERP under a lock.
        assertEquals(ErpAddress("pay.example", secure = true, erp = false), erpAddress("https://pay.example/checkout"))
        assertEquals(ErpAddress("mitaoe.mastersofterp.in", secure = false, erp = false), erpAddress("http://mitaoe.mastersofterp.in/erp/content"))
        assertEquals(ErpAddress("evil.example", secure = true, erp = false), erpAddress("https://mitaoe.mastersofterp.in@evil.example/"))
        assertEquals(ErpAddress("mitaoe.mastersofterp.in.evil.example", secure = true, erp = false), erpAddress("https://mitaoe.mastersofterp.in.evil.example/"))
        assertEquals(ErpAddress("mitaoe.mastersofterp.in:8443", secure = true, erp = false), erpAddress("https://mitaoe.mastersofterp.in:8443/"))
        assertNull(erpAddress(null))
        assertNull(erpAddress(""))
        assertNull(erpAddress("about:blank"))
    }

    @Test
    fun formatBytesPromotesIntoTbAndAddressRejectsMalformedAuthorities() {
        assertEquals("1 TB", formatBytes(999_950_000_000L))
        assertEquals("1.5 TB", formatBytes(1_500_000_000_000L))
        // Case does not make ERP another origin; a trailing dot, a backslash
        // authority and a malformed port are never shown as ERP under a lock.
        assertEquals(ErpAddress("mitaoe.mastersofterp.in", secure = true, erp = true), erpAddress("HTTPS://MITAOE.MASTERSOFTERP.IN/erp/content"))
        assertEquals(ErpAddress("mitaoe.mastersofterp.in.", secure = true, erp = false), erpAddress("https://mitaoe.mastersofterp.in./erp/content"))
        assertEquals(ErpAddress("evil.example", secure = true, erp = false), erpAddress("https://evil.example\\@mitaoe.mastersofterp.in/erp/content"))
        assertNull(erpAddress("https://mitaoe.mastersofterp.in:abc/erp/content"))
        assertNull(erpAddress("https://mitaoe.mastersofterp.in:0/erp/content"))
        assertNull(erpAddress("https://mitaoe.mastersofterp.in:65536/erp/content"))
        assertEquals(ErpAddress("[::1]", secure = true, erp = false), erpAddress("https://[::1]/notice"))
        assertNull(erpAddress("https://[::1]443/notice"))
        // The guard's full path never carries userinfo or the query tail (and is never logged).
        assertEquals("/erp/content", erpUrlPath("https://anything@mitaoe.mastersofterp.in/erp/content?token=x"))
        // A script-closing tag in a menu url stays escaped inside the literal.
        assertEquals("\"<\\/script>\\u2029\"", ErpScripts.jsStringLiteral("</script>\u2029"))
    }

    @Test
    fun bridgeShimStaysOnErpAndUsesTheOriginRestrictedObject() {
        assertTrue(ErpScripts.BRIDGE.contains("location.origin !== 'https://mitaoe.mastersofterp.in'"))
        assertTrue(ErpScripts.BRIDGE.contains("window.mitaoemate.postMessage"))
        for (script in listOf(ErpScripts.PAGES, ErpScripts.CLOSE_OVERLAY, ErpScripts.HOME, ErpScripts.waitForMenu("a", "1"))) {
            assertTrue(script.contains("location.origin !== 'https://mitaoe.mastersofterp.in'"), script)
        }
    }
}
