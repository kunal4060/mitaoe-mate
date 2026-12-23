package mitaoemate

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.*
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.ChevronRight
import com.composables.icons.lucide.Info
import com.composables.icons.lucide.Lucide
import mitaoemate.core.Core
import mitaoemate.core.WrappedReport
import mitaoemate.data.Activity
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.SemesterChoice
import mitaoemate.data.Settings
import mitaoemate.data.username
import mitaoemate.data.coreFlow
import mitaoemate.features.wrapped.wrappedFeature
import mitaoemate.observability.Log
import mitaoemate.ui.AppTheme
import mitaoemate.ui.autoMirrored
import mitaoemate.ui.LocalNav
import mitaoemate.ui.LocalUser
import mitaoemate.ui.Route
import mitaoemate.ui.formatDay
import mitaoemate.ui.heroCookie
import mitaoemate.ui.tappable
import kotlin.coroutines.cancellation.CancellationException
import androidx.compose.ui.text.style.TextOverflow

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun WrappedCard(modifier: Modifier = Modifier) {
    val nav = LocalNav.current
    val cookie9 = MaterialShapes.Cookie9Sided.toShape()
    val sunny = MaterialShapes.Sunny.toShape()
    // Read again after each ERP run (a calendar that arrives while More is open), like the
    // Changes count; Settings.wrappedSeen is state, so opening Wrapped turns the card into the row.
    // Keyed on the run's id, not its flow name: two runs of the same flow in a row are two
    // arrivals, and the second must re-read too.
    val selected = SemesterChoice.selected
    val user = AppStore.view.account.username
    val localUser = LocalUser.current
    val lastRun = Activity.latestFinished?.id
    // The report is paired with the account+semester it was read for. produceState keeps
    // the old value while a keyed re-read runs, so without the pair a semester (or account)
    // switch would keep showing — and opening — the previous semester's card until the new
    // read lands; with it, that card hides at once, while a same-semester ERP re-read still
    // shows the old report instead of flickering out.
    val loaded by produceState<Pair<Pair<String?, String?>, WrappedReport?>?>(null, selected, user, lastRun) {
        value = (user to selected) to try {
            coreFlow("more.wrapped", Core::cachedWrapped)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Throwable) {
            // A failed read (a Rust panic, not just an Exception) means no card, never a
            // crash; the flow logged its error.
            Log.warn("ui.more", "wrapped card read failed", fields = mapOf("error" to (e::class.simpleName ?: "Throwable")))
            null
        }
    }
    val r = loaded?.takeIf { it.first == (user to selected) }?.second ?: return
    val tones = AppTheme.tones
    // Same gate as the Wrapped screen's badge (DemoDataLabel.kt): only the demo account
    // is labelled, so a real ERP account is never mislabelled once sync lands. This build
    // is demo-only, so the label shows; the card itself stays (Kunal's ship decision).
    // Guarded multi-identity, standing only when nobody is named: DEMO2026 named
    // before its standing flips must still be labelled fictional, and any real
    // identity (account or shell slice) must never be labelled demo on a stale
    // standing.
    val demo = wrappedCardDemo(user, AppStore.view.account.demo, localUser)
    val demoSuffix = if (demo) ", demo data, fictional" else ""
    val semesterName = wrappedSemesterName(r.semesterName)
    val open = { nav.push(Route.Screen(wrappedFeature.id)) }
    val outer = modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp)
    if (r.semesterId in Settings.current.wrappedSeen) {
        Row(
            outer.heightIn(min = 60.dp).clip(CircleShape).background(tones.accentTone.subtle).heroCookie()
                .tappable(open, "$semesterName wrapped$demoSuffix", Role.Button)
                .padding(start = 10.dp, end = 18.dp, top = 10.dp, bottom = 10.dp).testTag("more.wrapped_row"),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(Modifier.size(40.dp).background(tones.accentTone.base, cookie9))
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text("$semesterName wrapped", style = MaterialTheme.typography.titleMediumEmphasized, color = MaterialTheme.colorScheme.onSurface, maxLines = 1, overflow = TextOverflow.Ellipsis)
                if (demo) WrappedDemoLabel()
            }
            Icon(Lucide.ChevronRight.autoMirrored(), null, tint = tones.accentTone.onSubtle)
        }
        return
    }
    val dates = "${formatDay(r.firstDay, "d MMM")} – ${formatDay(r.lastDay, "d MMM")}"
    Box(
        outer.heightIn(min = 168.dp).clip(MaterialTheme.shapes.extraLarge).background(tones.accentTone.subtle)
            .tappable(open, "Your $semesterName, wrapped, $dates$demoSuffix", Role.Button).testTag("more.wrapped_card"),
    ) {
        Box(Modifier.align(Alignment.TopEnd).offset(38.dp, 38.dp).size(170.dp).background(tones.accentTone.base, cookie9))
        Box(Modifier.align(Alignment.TopEnd).offset((-90).dp, 16.dp).size(70.dp).background(tones.success.base, sunny))
        Box(Modifier.align(Alignment.TopEnd).offset((-30).dp, 122.dp).rotate(-16f).size(84.dp, 32.dp).background(tones.warning.base, CircleShape))
        // A column, so a long semester name grows the card instead of running into the dates.
        Column(Modifier.padding(start = 20.dp, top = 22.dp, bottom = 18.dp).widthIn(max = 190.dp).heightIn(min = 128.dp), verticalArrangement = Arrangement.SpaceBetween) {
            if (demo) WrappedDemoLabel(Modifier.padding(bottom = 12.dp))
            Text("Your $semesterName, wrapped", style = MaterialTheme.typography.headlineSmallEmphasized, color = MaterialTheme.colorScheme.onSurface)
            Text("$dates · tap to see", Modifier.padding(top = 12.dp), style = MaterialTheme.typography.labelLarge, color = tones.accentTone.onSubtle)
        }
    }
}

/** The Wrapped screen's demo badge (DemoDataLabel.kt), copied for the shell card: same
 *  wording, warning tone and icon, so the More card never presents fictional figures as
 *  the student's own semester. Callers gate it on the demo account. */
@Composable
private fun WrappedDemoLabel(modifier: Modifier = Modifier) {
    val tone = AppTheme.tones.warning
    Row(
        modifier.background(tone.subtle, MaterialTheme.shapes.large)
            .padding(horizontal = 10.dp, vertical = 5.dp)
            .testTag("more.wrapped_demo_label")
            // Merged, like the Wrapped screen's badge: TalkBack otherwise reads the
            // badge text and this description as two stops.
            .semantics(mergeDescendants = true) { contentDescription = "Demo data, fictional, not your ERP data" },
        horizontalArrangement = Arrangement.spacedBy(5.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Lucide.Info, null, Modifier.size(13.dp), tint = tone.onSubtle)
        Text("Demo data · fictional", color = tone.onSubtle, style = MaterialTheme.typography.labelSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/**
 * The card's demo gate, matching the Wrapped screen's badge exactly: guarded
 * multi-identity, standing only when nobody is named. DEMO2026 (trimmed, any
 * case) in either slice — [user] from the account, [localUser] from the shell —
 * is demo before its standing flips, but any real identity named anywhere wins
 * over a stale Demo standing. A blank name in both slices is nobody named, not
 * a real account — judging it as one suppressed the fictional label on the card
 * while the Wrapped screen (which trims) still showed it.
 */
internal fun wrappedCardDemo(user: String?, standingDemo: Boolean, localUser: String? = null): Boolean {
    val identities = listOf(user, localUser)
        .mapNotNull { it?.trim()?.takeIf { name -> name.isNotEmpty() } }
    return identities.none { !it.equals(DEMO_USERNAME, ignoreCase = true) } &&
        (standingDemo || identities.any { it.equals(DEMO_USERNAME, ignoreCase = true) })
}

private const val DEMO_USERNAME = "DEMO2026"

/**
 * Untrusted display text (an ERP semester name, the manifest version name) with its
 * invisible marks removed and whitespace collapsed to single spaces. Stripping only
 * the bidi overrides/isolates left the other direction marks (LRM/RLM, ALM) and the
 * zero-width family (ZWSP/ZWNJ/ZWJ, word joiner, soft hyphen, BOM, Mongolian vowel
 * separator) in place: a name of only ZWSPs is not blank to `isEmpty`/`trim`, so it
 * rendered as an invisible name, and "unspecified" plus a ZWSP slipped past the
 * version placeholder check. The remaining invisible format family goes too: the
 * invisible operators (U+2061–U+2064), the deprecated format controls
 * (U+206A–U+206F), combining grapheme joiner, Hangul/Khmer fillers, braille blank,
 * variation selectors, the specials block, and — behind surrogate pairs — the tag
 * characters, supplementary variation selectors and musical format controls, any of
 * which alone rendered as an invisible name or smuggled a placeholder past its check.
 * The same held for the marks that list still missed: the Arabic prepended
 * concatenation marks (U+0600–U+0605), the Mongolian free variation selectors
 * (U+180B–U+180D, U+180F; only U+180E was stripped), the unassigned default-ignorable
 * U+2065, and behind surrogate pairs the Egyptian hieroglyph format controls
 * (U+13430–U+13438), the shorthand format controls (U+1BCA0–U+1BCA3) and the rest
 * of the tags/variation-selector plane (U+E0000–U+E0FFF, of which only the assigned
 * tag and selector ranges were stripped — U+E0000 alone was an invisible name).
 * The Unicode spaces `\s` misses (NBSP and friends — a
 * name of only NBSPs rendered as "Your \u00A0, wrapped") count as whitespace here,
 * as do control characters, and unpaired surrogates are dropped (a real pair stays).
 * Shared by [wrappedSemesterName] and More's version label so the two cannot drift.
 */
internal fun collapseDisplayText(raw: String): String {
    val out = StringBuilder(raw.length)
    var i = 0
    while (i < raw.length) {
        val ch = raw[i]
        when {
            ch.isHighSurrogate() -> {
                if (i + 1 < raw.length && raw[i + 1].isLowSurrogate()) {
                    val codePoint = 0x10000 + ((ch - '\uD800') shl 10) + (raw[i + 1] - '\uDC00')
                    val invisible = codePoint in 0xE0000..0xE0FFF ||
                        codePoint in 0x13430..0x13438 || codePoint in 0x1BCA0..0x1BCA3 ||
                        codePoint in 0x1D173..0x1D182
                    if (!invisible) out.append(ch).append(raw[i + 1])
                    i += 2
                } else {
                    i++
                }
            }
            ch.isLowSurrogate() || ch in '\u202A'..'\u202E' || ch in '\u2066'..'\u2069' ||
                ch in '\u200B'..'\u200F' || ch in '\u0600'..'\u0605' || ch == '\u061C' ||
                ch == '\u00AD' || ch in '\u180B'..'\u180F' || ch == '\u2060' ||
                ch == '\u2065' || ch == '\uFEFF' ||
                ch in '\u2061'..'\u2064' || ch in '\u206A'..'\u206F' ||
                ch in '\uFE00'..'\uFE0F' || ch in '\uFFF0'..'\uFFFB' ||
                ch == '\u034F' || ch == '\u115F' || ch == '\u1160' ||
                ch == '\u17B4' || ch == '\u17B5' || ch == '\u2800' ||
                ch == '\u3164' || ch == '\uFFA0' -> i++
            ch.isWhitespace() || ch.isISOControl() || ch == '\u00A0' || ch == '\u1680' ||
                ch in '\u2000'..'\u200A' || ch == '\u2028' || ch == '\u2029' ||
                ch == '\u202F' || ch == '\u205F' || ch == '\u3000' -> {
                out.append(' ')
                i++
            }
            else -> {
                out.append(ch)
                i++
            }
        }
    }
    return out.toString().replace(Regex("\\s+"), " ").trim()
}

/**
 * The card's semester name: ERP/demo data can carry a blank or whitespace-broken name
 * (Rust passes "" when the pick is not in the semester list), which rendered as
 * "Your , wrapped". Collapse whitespace (see [collapseDisplayText]) and fall back to
 * a plain noun, and cap the length: the unseen card's headline has no line limit, so
 * an unbounded name grew the card without bound.
 */
internal fun wrappedSemesterName(raw: String): String {
    val cleaned = collapseDisplayText(raw)
    if (cleaned.isEmpty()) return "Semester"
    if (cleaned.length <= 48) return cleaned
    // One combined trim: trimming spaces first, then a cut surrogate pair's high half,
    // left the space before that pair in place ("Winter \u2026").
    return cleaned.take(47).trimEnd { it == ' ' || it.isHighSurrogate() } + "\u2026"
}
