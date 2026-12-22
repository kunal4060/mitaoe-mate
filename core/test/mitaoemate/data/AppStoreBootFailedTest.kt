package mitaoemate.data

import kotlin.test.Test
import kotlin.test.assertEquals
import mitaoemate.core.AccountStatus
import mitaoemate.core.ActivityEntry
import mitaoemate.core.ActivityRun
import mitaoemate.core.AppPhase
import mitaoemate.core.ChangeKind
import mitaoemate.core.ClientNotice
import mitaoemate.core.ClientUpdateInfo
import mitaoemate.core.Doc
import mitaoemate.core.DocKind
import mitaoemate.core.DownloadFolder
import mitaoemate.core.Forwarding
import mitaoemate.core.ForwardingAutofill
import mitaoemate.core.ForwardingReadiness
import mitaoemate.core.ForwardingUses
import mitaoemate.core.GmailAccount
import mitaoemate.core.GmailAutofill
import mitaoemate.core.GmailClient
import mitaoemate.core.InstallChannel
import mitaoemate.core.LiveUpdateKind
import mitaoemate.core.NoticeSeverity
import mitaoemate.core.OtpChallenge
import mitaoemate.core.OtpSource
import mitaoemate.core.PausedScope
import mitaoemate.core.RoutePause
import mitaoemate.core.SemesterState
import mitaoemate.core.Setup
import mitaoemate.core.Standing
import mitaoemate.core.StatusFixAction
import mitaoemate.core.SyncHealth
import mitaoemate.core.ThemeMode
import mitaoemate.core.TimetableViewMode
import mitaoemate.core.TunableKey
import mitaoemate.core.VitianStatus

class AppStoreBootFailedTest {
    // The latch itself is process-wide and one-shot, so it is not exercised here:
    // bootFailedView is the pure part bootFailed publishes, and pinning its exact
    // output pins that nothing account-shaped survives into the terminal view.
    @Test
    fun `boot failure view carries nothing from a tainted first push but the theme`() {
        val initial = initialBootView()
        // A possibly non-demo first push, as create()'s watch may have delivered
        // before boot() failed: every field bootFailed used to retain by copying
        // the current view and clearing only a named subset. That includes the
        // nested ones (activity, the OTP prompt, the Gmail account, forwarding
        // readiness, VITian status, and every client-config subfield): leaving
        // any at its initial value would let a copy-and-clear regression leak
        // exactly that field past this test.
        val notice = ClientNotice(
            id = "tainted-notice", revision = 99u, severity = NoticeSeverity.DANGER,
            title = "tainted", shortMessage = "tainted", body = "tainted",
            belowBuild = 99u, dismissible = true, actionLabel = "tainted",
            actionUrl = "https://example.com/tainted", affectedScopes = listOf("tainted"),
            affectedScopeLabels = listOf("tainted"), updatedAt = 99u, expiresAt = 99u,
            etaShort = "tainted", etaDetail = "tainted", fixAction = StatusFixAction.Wait,
            isVtopScope = true,
        )
        val paused = PausedScope(
            scope = "tainted", label = "tainted", title = "tainted", message = "tainted",
            noticeId = "tainted-notice", fixBuild = 99u,
            updateUrl = "https://example.com/tainted", expiresAt = 99u,
            etaShort = "tainted", etaDetail = "tainted", fixAction = StatusFixAction.Wait,
            isVtopScope = true,
        )
        val tainted = initial.copy(
            version = 99uL,
            settings = initial.settings.copy(
                student = "STUDENT1",
                avatarPath = "/files/avatar.png",
                themeMode = ThemeMode.DARK,
                colorChoice = "wallpaper",
                pureBlack = true,
                displaySize = 120,
                designConfig = """{"preset":"x"}""",
                backgroundSync = true,
                developerEnabled = true,
                outingContact = "9999999999",
                syncCourse = "CSE1005",
                wrappedSeen = listOf("2026"),
                // Every other settings field, so a copy-and-clear-subset
                // regression cannot leak one this taint forgot to move.
                showSkipAdvice = true,
                calculatedInsights = true,
                storageNoteSeen = true,
                otpSource = OtpSource.entries.first(),
                haptics = false,
                autoRefresh = true,
                showBackgroundErrors = true,
                timetableView = TimetableViewMode.WEEKLY,
                navTabs = listOf("tainted"),
                inspectTraffic = true,
                httpEngine = false,
                liveUpdates = true,
                classMode = true,
                assistant = true,
                calendarSync = true,
                setup = Setup.entries.first { it != Setup.NOT_YET },
                wrappedHideGrades = listOf("2026"),
                wrappedHideName = true,
                wrappedHideHostel = true,
                syncHours = 99,
                syncHealth = SyncHealth.Active(99u),
                notifyOff = listOf(ChangeKind.ATTENDANCE),
                liveUpdatesOff = listOf(LiveUpdateKind.TIMETABLE),
                tuned = mapOf(TunableKey.PAGE_MAX_AGE to 99),
                vtopCompact = false,
                vtopDesktop = true,
                semesterPicker = false,
                downloadFolder = DownloadFolder.Default,
                messTimings = emptyList(),
                messSheet = "Special",
            ),
            account = AccountStatus.SignedIn("STUDENT1", Standing.Demo),
            semesters = SemesterState.Loading,
            syncHealth = SyncHealth.Active(99u),
            docs = listOf(
                Doc(
                    "tainted-doc", "tainted", "tainted.pdf", "mitaoemate/tainted.pdf",
                    // The enum value directly, not docKindOf(...): that is a
                    // boltffi native call and the JVM unit test has no native
                    // library loaded (UnsatisfiedLinkError). The kind's exact
                    // value is irrelevant — the whole doc must be dropped.
                    DocKind.PDF, 1L, "erp", 1L,
                    lastOpenedAt = null, asMessMenu = false, page = 0, zoom = 1.0,
                ),
            ),
            activity = listOf(
                ActivityEntry(
                    id = 99u, flow = "tainted", label = "tainted",
                    startedAt = 99L, run = ActivityRun.Running,
                ),
            ),
            otp = OtpChallenge(id = 99u, message = "tainted", issuedAt = 99u),
            gmail = GmailAccount(
                email = "tainted@example.com",
                client = GmailClient(id = "tainted", secret = "tainted", project = "tainted"),
                refreshToken = "tainted", deleteAfterReading = true,
                grantEndsAtMs = 99L, ended = true, needsReconnect = true, daysLeft = 99L,
            ),
            forwarding = (initial.forwarding as Forwarding.Off).copy(
                sender = "tainted@example.com",
                readiness = ForwardingReadiness.READY,
                uses = ForwardingUses(usableForAutofill = true, readyForSync = true),
            ),
            autofill = initial.autofill.copy(
                picked = OtpSource.entries.first(),
                forwarding = ForwardingAutofill.entries.first { it != ForwardingAutofill.OFF },
                gmail = GmailAutofill.entries.first { it != GmailAutofill.DISCONNECTED },
            ),
            syncPaused = "Paused: account",
            fetchAllRunning = true,
            fetchAllStatus = "Updating attendance…",
            unseenChanges = 7u,
            discordUrl = "https://discord.example/invite",
            inviteMessage = "invite only",
            features = initial.features.copy(
                serverConfigured = true,
                connectedApps = true,
                accountSync = true,
                mailForwarding = true,
                proxy = true,
                vitianBackup = true,
            ),
            clientConfig = initial.clientConfig.copy(
                synced = true,
                updatedAt = 42u,
                appBuild = 42u,
                appVersion = "9.9.9",
                installChannel = InstallChannel.PLAY,
                update = ClientUpdateInfo(
                    forceUpdate = true, updateAvailable = true, minBuild = 99u,
                    latestBuild = 99u, latestVersion = "9.9.9", allowOfflineRead = true,
                    updateUrl = "https://example.com/tainted", noticeId = "tainted-notice",
                    note = "tainted",
                ),
                notices = listOf(notice),
                allMatchingNotices = listOf(notice),
                pausedScopes = listOf(paused),
                loginPaused = paused,
                writesPaused = paused,
                pagePauses = listOf(RoutePause(routeId = "tainted", paused = paused)),
                updateButtonLabel = "tainted update",
            ),
            vitian = initial.vitian.copy(
                available = true, enabled = true,
                status = VitianStatus.Connected(linkedAt = 42L), lastUsedAt = 42L,
            ),
        )

        val expected = initial.copy(
            phase = AppPhase.BootFailed("demo gate"),
            settings = initial.settings.copy(
                themeMode = ThemeMode.DARK,
                colorChoice = "wallpaper",
                pureBlack = true,
                displaySize = 120,
                designConfig = """{"preset":"x"}""",
            ),
        )
        assertEquals(expected, bootFailedView(tainted, "demo gate"))
    }
}
