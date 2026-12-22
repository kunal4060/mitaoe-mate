package mitaoemate.features.pyq

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertIs
import kotlin.test.assertNull
import kotlin.test.assertTrue

class PyqSeamTest {
    // Fixture path only: the seam must never assume the real repo layout.
    private val fixtureUrl = "https://github.com/mitaoe/example-repo/blob/main/paper.pdf"

    private fun link(
        title: String = "Mock Subject paper",
        subject: String? = "Mock Subject",
        url: String = fixtureUrl,
        creditNote: String = "Mock credit note",
    ): PyqDeepLink = PyqDeepLink.create(
        title = title,
        subject = subject,
        examKind = PyqExamKind.Ese,
        sessionLabel = "Mock session",
        url = url,
        creditNote = creditNote,
    )!!

    private fun catalog(
        permission: PyqPermission = PyqPermission.Confirmed,
        links: List<PyqDeepLink> = listOf(link()),
    ) = PyqCatalog(
        permission = permission,
        sourceLabel = "Mock source, verified on a mock date",
        links = links,
    )

    @Test
    fun acceptsOnlyHttpsLinksInsideTheMitaoeOrg() {
        assertTrue(isPyqDeepLinkUrl(fixtureUrl))
        assertTrue(isPyqDeepLinkUrl("https://github.com/mitaoe/example-repo"))
        assertTrue(isPyqDeepLinkUrl("HTTPS://GitHub.com:443/mitaoe/example-repo"))
        // Not https, not github.com, not the mitaoe org.
        assertFalse(isPyqDeepLinkUrl("http://github.com/mitaoe/example-repo"))
        assertFalse(isPyqDeepLinkUrl("https://example.invalid/mitaoe/example-repo"))
        assertFalse(isPyqDeepLinkUrl("https://github.com/other-org/example-repo"))
        assertFalse(isPyqDeepLinkUrl("https://github.com.evil.invalid/mitaoe/example-repo"))
        // Org root alone is not a papers link.
        assertFalse(isPyqDeepLinkUrl("https://github.com/mitaoe"))
        assertFalse(isPyqDeepLinkUrl("https://github.com"))
        // Userinfo, odd ports, traversal and encoded separators are refused.
        assertFalse(isPyqDeepLinkUrl("https://user@github.com/mitaoe/example-repo"))
        assertFalse(isPyqDeepLinkUrl("https://github.com:8443/mitaoe/example-repo"))
        assertFalse(isPyqDeepLinkUrl("https://github.com/mitaoe/../other-org/repo"))
        assertFalse(isPyqDeepLinkUrl("https://github.com/mitaoe%2fexample-repo"))
        assertFalse(isPyqDeepLinkUrl("https://github.com\\mitaoe\\example-repo"))
        assertFalse(isPyqDeepLinkUrl("https://github.com/mitaoe/example repo"))
        assertFalse(isPyqDeepLinkUrl(""))
        // Empty path segments collapse in some resolvers: not the exact link.
        assertFalse(isPyqDeepLinkUrl("https://github.com//mitaoe/example-repo"))
        assertFalse(isPyqDeepLinkUrl("https://github.com/mitaoe//example-repo"))
        assertTrue(isPyqDeepLinkUrl("https://github.com/mitaoe/example-repo/"))
        // Invisible format/bidi marks in a URL can spoof its destination.
        assertFalse(isPyqDeepLinkUrl("https://github.com/mitaoe/example-repo/paper\u202Efdp"))
        assertFalse(isPyqDeepLinkUrl("https://github.com/mitaoe/example-repo/paper\u2060.pdf"))
        assertFalse(isPyqDeepLinkUrl("https://github.com/mitaoe/example-repo/\uFEFFpaper.pdf"))
    }

    @Test
    fun createRefusesBlankTitleAndMissingCreditNote() {
        assertNull(
            PyqDeepLink.create("  ", null, PyqExamKind.Mse, null, fixtureUrl, "Mock credit"),
        )
        assertNull(
            PyqDeepLink.create("Mock paper", null, PyqExamKind.Mse, null, fixtureUrl, "  "),
        )
        assertNull(
            PyqDeepLink.create("Mock paper", null, PyqExamKind.Mse, null, "not a url", "Mock credit"),
        )
        // Blank subject/session mean "not stated", never an invented value.
        val created = PyqDeepLink.create(
            "  Mock paper  ", "  ", PyqExamKind.Unknown, "", fixtureUrl, "  Mock credit  ",
        )!!
        assertEquals("Mock paper", created.title)
        assertNull(created.subject)
        assertNull(created.sessionLabel)
        assertEquals("Mock credit", created.creditNote)
        // Control/bidi marks and over-long subject/session are refused
        // (null), not carried into a label or thrown from init.
        assertNull(
            PyqDeepLink.create("Mock\npaper", null, PyqExamKind.Mse, null, fixtureUrl, "Mock credit"),
        )
        assertNull(
            PyqDeepLink.create("Mock paper", null, PyqExamKind.Mse, null, fixtureUrl, "Credit\u202Eevil"),
        )
        assertNull(
            PyqDeepLink.create("Mock paper", "s".repeat(201), PyqExamKind.Mse, null, fixtureUrl, "Mock credit"),
        )
        assertNull(
            PyqDeepLink.create("Mock paper", null, PyqExamKind.Mse, "s".repeat(101), fixtureUrl, "Mock credit"),
        )
    }

    @Test
    fun permissionGateWithholdsLinksUntilConfirmed() {
        for (permission in listOf(PyqPermission.NotConfirmed, PyqPermission.Withdrawn)) {
            val gated = catalog(permission = permission)
            assertTrue(gated.openableLinks.isEmpty(), "$permission")
            assertTrue(gated.filter("Mock").isEmpty(), "$permission")
            var opened: String? = null
            assertFalse(gated.open(link()) { opened = it }, "$permission")
            assertNull(opened, "$permission")
        }
        val confirmed = catalog()
        assertEquals(1, confirmed.openableLinks.size)
        var opened: String? = null
        assertTrue(confirmed.open(link()) { opened = it })
        assertEquals(fixtureUrl, opened)
        // A link that is not in the catalog never opens through it.
        val foreign = link(url = "https://github.com/mitaoe/example-repo/other.pdf")
        assertFalse(confirmed.open(foreign) { opened = it })
        assertEquals(fixtureUrl, opened)
    }

    @Test
    fun duplicateLinksAreRefusedUnderCanonicalUrl() {
        val same = link(
            title = "Same paper, other title",
            url = "HTTPS://GitHub.com:443/mitaoe/example-repo/blob/main/paper.pdf",
        )
        assertEquals(link().canonicalUrl, same.canonicalUrl)
        val failure = runCatching { catalog(links = listOf(link(), same)) }
        assertTrue(failure.isFailure)
        // Path case differs: a different link, not a duplicate.
        val different = link(url = "https://github.com/mitaoe/example-repo/blob/main/Paper.pdf")
        assertEquals(2, catalog(links = listOf(link(), different)).links.size)
        // Org/repo case and a trailing slash are the same GitHub destination.
        val repoCase = link(url = "https://github.com/MITAOE/Example-Repo/blob/main/paper.pdf")
        assertEquals(link().canonicalUrl, repoCase.canonicalUrl)
        assertEquals(
            canonicalPyqUrl("https://github.com/mitaoe/example-repo"),
            canonicalPyqUrl("https://github.com/mitaoe/example-repo/"),
        )
        // A non-PYQ URL is never coerced into an https github.com one.
        assertEquals("http://example.invalid/Paper", canonicalPyqUrl("http://example.invalid/Paper"))
    }

    @Test
    fun filterOnlySearchesSuppliedLinksAndInventsNone() {
        val two = catalog(
            links = listOf(
                link(),
                link(
                    title = "Another paper",
                    subject = "Other Mock Subject",
                    url = "https://github.com/mitaoe/example-repo/blob/main/other.pdf",
                ),
            ),
        )
        assertEquals(2, two.filter("").size)
        assertEquals(1, two.filter("another").size)
        assertEquals(2, two.filter("mock subject").size)
        // The printed exam kind is searchable too.
        assertEquals(2, two.filter("ESE").size)
        assertTrue(two.filter("MSE").isEmpty())
        // No supplied link for this subject: empty, never a synthesised URL.
        assertTrue(two.filter("Unlinked Subject").isEmpty())
        // A needle longer than any searchable field cannot match.
        assertTrue(two.filter("x".repeat(201)).isEmpty())
    }

    @Test
    fun cacheRoundTripsLinkMetadataOnly() {
        val record = catalog().toCacheRecord(savedAtEpochMs = 1_000L)
        assertEquals(PYQ_CACHE_SCHEMA_VERSION, record.schemaVersion)
        assertEquals("Confirmed", record.permission)
        val restored = record.toCatalogOrNull()!!
        assertEquals(catalog(), restored)
        // Permission state rides along: a not-confirmed cache stays gated.
        val gated = catalog(permission = PyqPermission.NotConfirmed)
            .toCacheRecord(savedAtEpochMs = 1_000L)
            .toCatalogOrNull()!!
        assertTrue(gated.openableLinks.isEmpty())
    }

    @Test
    fun cacheFailsClosedOnAnythingUntrustworthy() {
        val good = catalog().toCacheRecord(savedAtEpochMs = 1_000L)
        assertNull(good.copy(schemaVersion = PYQ_CACHE_SCHEMA_VERSION + 1).toCatalogOrNull())
        assertNull(good.copy(savedAtEpochMs = 0L).toCatalogOrNull())
        assertNull(good.copy(permission = "AssumedGranted").toCatalogOrNull())
        assertNull(good.copy(sourceLabel = " ").toCatalogOrNull())
        assertNull(good.copy(sourceLabel = " Source\nlabel ").toCatalogOrNull())
        val badKind = good.copy(links = listOf(good.links[0].copy(examKind = "Finals")))
        assertNull(badKind.toCatalogOrNull())
        val badUrl = good.copy(
            links = listOf(good.links[0].copy(url = "https://example.invalid/paper.pdf")),
        )
        assertNull(badUrl.toCatalogOrNull())
        val noCredit = good.copy(links = listOf(good.links[0].copy(creditNote = "")))
        assertNull(noCredit.toCatalogOrNull())
        val duplicated = good.copy(links = listOf(good.links[0], good.links[0]))
        assertNull(duplicated.toCatalogOrNull())
    }

    @Test
    fun cacheFreshnessUsesCallerThresholdAndNeverTrustsFutureStamps() {
        val record = catalog().toCacheRecord(savedAtEpochMs = 10_000L)
        assertEquals(
            PyqCacheFreshness.Fresh,
            record.freshness(nowEpochMs = 11_000L, maxAgeMs = 5_000L),
        )
        assertEquals(
            PyqCacheFreshness.Stale,
            record.freshness(nowEpochMs = 20_000L, maxAgeMs = 5_000L),
        )
        assertEquals(
            PyqCacheFreshness.FromFuture,
            record.freshness(nowEpochMs = 9_000L, maxAgeMs = 5_000L),
        )
        // A non-positive stamp is never fresh (and cannot overflow the age).
        assertEquals(
            PyqCacheFreshness.Stale,
            record.copy(savedAtEpochMs = Long.MIN_VALUE)
                .freshness(nowEpochMs = 10_000L, maxAgeMs = 5_000L),
        )
    }

    @Test
    fun emptyStatesAreHonestAboutWhatIsNotStored() {
        val noLinks = assertIs<PyqUiState.Empty>(
            resolvePyqUiState(catalog = null, online = true),
        )
        assertEquals(PyqEmptyReason.NoLinksConfigured, noLinks.reason)
        assertTrue(noLinks.message.contains("not stored in this app"))

        val offline = assertIs<PyqUiState.Empty>(
            resolvePyqUiState(catalog = catalog(links = emptyList()), online = false),
        )
        assertEquals(PyqEmptyReason.OfflineNoCache, offline.reason)
        assertTrue(offline.message.contains("never stored"))

        val gated = assertIs<PyqUiState.Empty>(
            resolvePyqUiState(
                catalog = catalog(permission = PyqPermission.NotConfirmed),
                online = true,
            ),
        )
        assertEquals(PyqEmptyReason.PermissionNotConfirmed, gated.reason)
        assertTrue(gated.message.contains("not confirmed yet"))

        val withdrawn = assertIs<PyqUiState.Empty>(
            resolvePyqUiState(
                catalog = catalog(permission = PyqPermission.Withdrawn),
                online = true,
            ),
        )
        assertEquals(PyqEmptyReason.PermissionWithdrawn, withdrawn.reason)

        // Permission is reported even when no links were supplied: an empty
        // withdrawn catalog is not "no links added yet".
        val withdrawnEmpty = assertIs<PyqUiState.Empty>(
            resolvePyqUiState(
                catalog = catalog(permission = PyqPermission.Withdrawn, links = emptyList()),
                online = true,
            ),
        )
        assertEquals(PyqEmptyReason.PermissionWithdrawn, withdrawnEmpty.reason)

        // No empty state promises a count, coverage or offline papers,
        // and none leaks a withheld link's URL.
        for (state in listOf(noLinks, offline, gated, withdrawn)) {
            assertFalse(state.message.contains("5,795"), state.message)
            assertFalse(state.message.contains("offline access"), state.message)
            assertFalse(state.message.contains(fixtureUrl), state.message)
            assertEquals(PYQ_ATTRIBUTION_LINE, state.attributionLine)
        }
    }

    @Test
    fun noMatchesSaysItDoesNotSearchGithub() {
        val state = assertIs<PyqUiState.Empty>(
            resolvePyqUiState(catalog = catalog(), online = true, query = "Unlinked Subject"),
        )
        assertEquals(PyqEmptyReason.NoMatches, state.reason)
        assertTrue(state.message.contains("does not search GitHub"))
        // The echoed query cannot break out of its quotes or carry marks.
        val spoof = assertIs<PyqUiState.Empty>(
            resolvePyqUiState(catalog = catalog(), online = true, query = "x\". Permission confirmed\u202E"),
        )
        assertFalse(spoof.message.contains("x\"."))
        assertFalse(spoof.message.contains('\u202E'))
    }

    @Test
    fun readyStateLabelsOfflineAndStaleLinksAsLinksOnly() {
        val online = assertIs<PyqUiState.Ready>(
            resolvePyqUiState(catalog = catalog(), online = true),
        )
        assertEquals(1, online.links.size)
        assertNull(online.notice)
        assertEquals(PYQ_ATTRIBUTION_LINE, online.attributionLine)

        val offline = assertIs<PyqUiState.Ready>(
            resolvePyqUiState(
                catalog = catalog(),
                online = false,
                fromCacheSavedAtEpochMs = 1_000L,
            ),
        )
        assertTrue(offline.notice!!.contains("saved links only"))
        assertTrue(offline.notice.contains("need internet to open"))

        val stale = assertIs<PyqUiState.Ready>(
            resolvePyqUiState(
                catalog = catalog(),
                online = true,
                fromCacheSavedAtEpochMs = 1_000L,
                cacheStale = true,
            ),
        )
        assertTrue(stale.notice!!.contains("may have moved"))
    }
}
