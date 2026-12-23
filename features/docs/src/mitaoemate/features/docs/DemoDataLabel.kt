package mitaoemate.features.docs

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Info
import com.composables.icons.lucide.Lucide
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.username
import mitaoemate.ui.AppTheme
import mitaoemate.ui.LocalUser
import mitaoemate.ui.Space

/**
 * Guarded multi-identity demo judgement for the docs label (the
 * canonical AccountIdentity rule): DEMO2026 (trimmed, any case) named
 * in either slice — [username] from the account, [localUser] from the
 * shell — before its standing flips to Demo is demo, but any real
 * identity named anywhere wins over a stale Demo standing, so a real
 * student is never labelled demo. Standing decides only when nobody
 * is named (null/blank in both slices). Shared by [DemoDataLabel] and
 * [DocsScreen]'s grid-item gate so the two can never disagree (a
 * label item that renders nothing, or none at all).
 */
internal fun docsDemoAccount(
    demoStanding: Boolean,
    username: String?,
    localUser: String? = null,
): Boolean {
    val identities = listOf(username, localUser)
        .mapNotNull { it?.trim()?.takeIf { name -> name.isNotEmpty() } }
    return identities.none { !it.equals(DEMO_USERNAME, ignoreCase = true) } &&
        (demoStanding || identities.any { it.equals(DEMO_USERNAME, ignoreCase = true) })
}

private const val DEMO_USERNAME = "DEMO2026"

/**
 * The label's wording, kept as a constant so a test can pin it: Docs
 * holds no fictional sample bundle — in the demo account its files
 * are only ones the student imported, and those are real files, so
 * the label says that instead of calling them demo data. It also
 * makes no claim about ERP sync wiring (real login/sync exists now;
 * the demo account simply is not a real ERP account).
 */
internal const val DOCS_DEMO_LABEL_TEXT =
    "Demo account — this is not your ERP account. Files you import here are your real files, not demo data."

/**
 * Mock-honesty label (docs/PLAN.md section 3c: demo mode is labelled on every screen).
 * Shown only for the demo account (the guarded [docsDemoAccount]
 * judgement), so a real ERP account is never mislabelled. Features
 * cannot depend on each other, so each carries its own copy.
 */
@Composable
internal fun DemoDataLabel(modifier: Modifier = Modifier) {
    val account = AppStore.view.account
    if (!docsDemoAccount(account.demo, account.username, LocalUser.current)) return
    val tone = AppTheme.tones.warning
    // Measurements mirror design Callout (Vitap): shapes.large, Space.md padding, 18dp icon.
    Row(
        modifier.fillMaxWidth().background(tone.subtle, MaterialTheme.shapes.large)
            .padding(Space.md).testTag("docs.demo_label"),
        horizontalArrangement = Arrangement.spacedBy(Space.sm),
    ) {
        Icon(Lucide.Info, null, Modifier.padding(top = 1.dp).size(18.dp), tint = tone.base)
        Text(
            DOCS_DEMO_LABEL_TEXT,
            // Weighted so the label uniformly fills the width left
            // by the icon, matching the other DemoDataLabel copies.
            modifier = Modifier.weight(1f),
            style = MaterialTheme.typography.bodySmall,
            color = tone.onSubtle,
        )
    }
}
