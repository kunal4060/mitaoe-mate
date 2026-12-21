package mitaoemate.platform

import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import mitaoemate.core.InstallChannel

class RemoteConfigUrlTest {
    @Test
    fun `allowlisted destinations open on channels with an update destination`() {
        for (channel in listOf(InstallChannel.PLAY, InstallChannel.SIDELOAD, InstallChannel.DEBUG)) {
            assertTrue(isTrustedRemoteConfigUrl("https://play.google.com/store/apps/details?id=com.mitaoe.mate", channel))
            assertTrue(isTrustedRemoteConfigUrl("https://github.com/kunal4060/mitaoe-mate/releases/latest", channel))
            assertTrue(isTrustedRemoteConfigUrl("https://mitaoe.mastersofterp.in/status", channel))
        }
    }

    @Test
    fun `unavailable channel opens only the ERP, never Play or an APK`() {
        // iOS until its distribution channel is decided: no Play offer, no
        // sideload/APK offer, but an ERP status link still works.
        assertFalse(
            isTrustedRemoteConfigUrl(
                "https://play.google.com/store/apps/details?id=com.mitaoe.mate",
                InstallChannel.UNAVAILABLE,
            ),
        )
        assertFalse(
            isTrustedRemoteConfigUrl(
                "https://github.com/kunal4060/mitaoe-mate/releases/latest",
                InstallChannel.UNAVAILABLE,
            ),
        )
        assertTrue(isTrustedRemoteConfigUrl("https://mitaoe.mastersofterp.in/status", InstallChannel.UNAVAILABLE))
    }

    @Test
    fun `an update destination must match the channel, not merely be trusted`() {
        val play = "https://play.google.com/store/apps/details?id=com.mitaoe.mate"
        val release = "https://github.com/kunal4060/mitaoe-mate/releases/latest"
        assertTrue(isTrustedUpdateUrl(play, InstallChannel.PLAY))
        assertTrue(isTrustedUpdateUrl(release, InstallChannel.SIDELOAD))
        assertTrue(isTrustedUpdateUrl(release, InstallChannel.DEBUG))
        // Trusted as notice links, useless as update destinations.
        assertFalse(isTrustedUpdateUrl(release, InstallChannel.PLAY))
        assertFalse(isTrustedUpdateUrl(play, InstallChannel.SIDELOAD))
        assertFalse(isTrustedUpdateUrl("https://github.com/kunal4060/mitaoe-mate/issues/1", InstallChannel.SIDELOAD))
        assertFalse(isTrustedUpdateUrl("https://github.com/kunal4060/mitaoe-mate", InstallChannel.SIDELOAD))
        assertFalse(isTrustedUpdateUrl("https://mitaoe.mastersofterp.in/status", InstallChannel.PLAY))
        assertFalse(isTrustedUpdateUrl("$release#notes", InstallChannel.SIDELOAD))
        assertFalse(isTrustedUpdateUrl(play, InstallChannel.UNAVAILABLE))
        assertFalse(isTrustedUpdateUrl(release, InstallChannel.UNAVAILABLE))
        assertFalse(isTrustedUpdateUrl("", InstallChannel.PLAY))
    }

    @Test
    fun `hostile remote urls fail closed on every channel`() {
        val hostile = listOf(
            "",
            "https://evil.example/app.apk",
            "https://github.com@evil.example/kunal4060/mitaoe-mate/releases/latest",
            "https://play.google.com@evil.example/store/apps/details?id=com.mitaoe.mate",
            "https://github.com.evil.example/kunal4060/mitaoe-mate/releases/latest",
            "https://github.com/other/mitaoe-mate/releases/latest",
            "https://github.com/kunal4060/mitaoe-mate-evil/releases/latest",
            "https://github.com/kunal4060/mitaoe-mate/releases/%2e%2e/%2e%2e/other",
            "https://github.com/kunal4060/mitaoe-mate/releases/..;/other",
            "https://github.com/kunal4060/mitaoe-mate/releases/..%3b/other",
            "https://github.com:8443/kunal4060/mitaoe-mate/releases/latest",
            "https://github.com./kunal4060/mitaoe-mate/releases/latest",
            "https://play.google.com/store/apps/details?id=com.evil.app",
            "https://play.google.com/store/apps/details?id=com.mitaoe.mate&id=com.evil.app",
            "http://github.com/kunal4060/mitaoe-mate/releases/latest",
            "javascript:alert(1)",
            // Allowlisted host, payment destination: still refused.
            "https://mitaoe.mastersofterp.in/onlinepayment",
            "https://mitaoe.mastersofterp.in/fees/payment",
            "https://github.com/kunal4060/mitaoe-mate/releases/%252e%252e/other",
            "https://play.google.com/store/apps/details?id=com.mitaoe.mate;id=com.evil.app",
            // The server percent-decodes the parameter name: "%69d" is a second id.
            "https://play.google.com/store/apps/details?%69d=com.evil.app&id=com.mitaoe.mate",
            "https://play.google.com/store/apps/details?id=com.mitaoe.mate&%69d=com.evil.app",
            "https://github.com/kunal4060/mitaoe-mate/releases/" + "a".repeat(8_192),
        )
        for (channel in InstallChannel.entries) {
            hostile.forEach { assertFalse(isTrustedRemoteConfigUrl(it, channel), "$channel $it") }
        }
    }
}
