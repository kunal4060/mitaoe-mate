package mitaoemate.features.profile

import androidx.compose.animation.*
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.*
import androidx.compose.ui.draw.*
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.*
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.*
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.ChevronDown
import com.composables.icons.lucide.Copy
import com.composables.icons.lucide.Eye
import com.composables.icons.lucide.EyeOff
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Mail
import com.composables.icons.lucide.MessageCircle
import com.composables.icons.lucide.Phone
import mitaoemate.core.Contact
import mitaoemate.core.ContactKind
import mitaoemate.core.Field
import kotlinx.coroutines.delay
import mitaoemate.core.FieldGroup
import mitaoemate.platform.Platform
import mitaoemate.platform.isSafeContactUrl
import mitaoemate.data.AppStore
import mitaoemate.data.Foreground
import mitaoemate.data.username
import mitaoemate.ui.AppTheme
import mitaoemate.ui.IconAction
import mitaoemate.ui.Space
import mitaoemate.ui.copyable
import mitaoemate.ui.rememberCopy
import mitaoemate.ui.Tone
import mitaoemate.ui.nums
import mitaoemate.ui.tappable

@Composable
internal fun ContactRow(contact: Contact, modifier: Modifier = Modifier, tone: Tone = AppTheme.tones.accentTone) {
    val icon = when (contact.kind) {
        ContactKind.EMAIL -> Lucide.Mail
        ContactKind.WHATS_APP -> Lucide.MessageCircle
        ContactKind.PHONE -> Lucide.Phone
    }
    // ERP-supplied values are never interpolated into a URI unchecked: a
    // crafted email could smuggle "?cc=...&body=..." into the mailto, and a
    // phone extension merged into the digits dials a wrong number. An invalid
    // value simply gets no tap action (copy still works).
    // A password-labelled contact (the Rust secret classifier has no
    // password label, so the flag cannot be trusted alone here) is never
    // shown, copied, or opened: masked, inert.
    val password = isPasswordLabel(contact.label)
    val link = if (password) null else contactLink(contact.kind, contact.value)
    // Opened through the platform gates, never Compose's UriHandler: mailto:/tel:
    // via the strictly-parsed contact opener, https (wa.me) via the confined
    // generic opener (never payment-like) — every egress passes the same gate.
    InfoRow(icon, tone, contact.value.trim().takeIf { !password }, modifier, copyLabel = contact.label.trim().takeIf { it.isNotEmpty() }?.let { "Copy $it" } ?: "Copy", onTap = link?.let { target ->
        {
            if (target.startsWith("https://")) Platform.actions.openUrl(target)
            else Platform.actions.openContactUrl(target)
            Unit
        }
    }) {
        Text(if (password) maskedSecret(contact.value.trim()) else contact.value.trim(), style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (contact.label.isNotBlank()) {
            Text(contact.label.trim(), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

/**
 * True when [label] names a credential (password/passcode/OTP). Such a value
 * is never shown or copied in this feature, whatever the secret flag says:
 * the Rust classifier (is_secret) covers PAN/Aadhaar/bank/DOB but no
 * password label, so a mentor/profile password field would otherwise render
 * in plain text with long-press copy. "PIN" is deliberately excluded —
 * "Pin code" is an address field, not a credential.
 */
internal fun isPasswordLabel(label: String): Boolean {
    val words = label.lowercase().split(Regex("[^a-z0-9]+")).filter { it.isNotEmpty() }
    if (words.any { it in setOf("password", "passwd", "pwd", "passcode", "passphrase", "otp") }) return true
    // One-word spellings ("MentorPassword") split into no word above.
    val squashed = words.joinToString("")
    return "password" in squashed || "passcode" in squashed || "passphrase" in squashed
}

/** The URI a contact row opens, or null when the ERP value is not a usable address/number. */
internal fun contactLink(kind: ContactKind, rawValue: String): String? {
    val value = rawValue.trim()
    return when (kind) {
        ContactKind.EMAIL -> {
            // Judge the finished URI by the platform gate that will open it:
            // this check used to be looser (a@b..in, a@-b.in, a=b@c.in,
            // a@b.local all built a link), so the row looked tappable and
            // the tap silently did nothing when the gate refused it.
            "mailto:$value".takeIf(::isSafeContactUrl)
        }
        ContactKind.PHONE -> {
            val main = mainNumber(value) ?: return null
            val digits = main.filter(Char::isDigit)
            val link = when {
                // "+0091…" is neither form: a '+' already means the country
                // code follows, so a 00 after it dials a wrong number.
                main.startsWith('+') && digits.startsWith("00") -> null
                // No country code starts with 0: "+0…" and "00044…" (00
                // stripped leaving a 0) dialled a wrong number through the
                // gate, which only refuses the "+00"/"00" spellings.
                main.startsWith('+') -> dropTrunkZero(digits).takeIf { !it.startsWith('0') }?.let { "tel:+$it" }
                digits.startsWith("00") -> dropTrunkZero(digits.drop(2)).takeIf { !it.startsWith('0') }?.let { "tel:+$it" }
                else -> "tel:$digits"
            }
            // Final length is judged after the 00 strip ("00123" used to
            // become tel:+123), and by the same gate that opens it.
            link?.takeIf { it.filter(Char::isDigit).length in 5..15 && isSafeContactUrl(it) }
        }
        // wa.me takes the number with its country code, no trunk 0, no '+'.
        ContactKind.WHATS_APP -> {
            val main = mainNumber(value) ?: return null
            val international = main.startsWith('+') || main.filter(Char::isDigit).startsWith("00")
            var digits = main.filter(Char::isDigit)
            if (main.startsWith('+') && digits.startsWith("00")) return null
            if (digits.startsWith("00")) digits = digits.drop(2)
            digits = when {
                international -> digits
                digits.length == 10 && !digits.startsWith('0') -> "91$digits"
                digits.length == 11 && digits.startsWith('0') -> "91${digits.drop(1)}"
                else -> digits
            }
            digits = dropTrunkZero(digits)
            // A bare 7–9 digit value has no country code to open wa.me
            // with; only an explicitly international one may be that
            // short (small-country numbers). Bare longer values are taken
            // as already carrying their country code.
            val usable = !digits.startsWith('0') &&
                if (international) digits.length in 7..15 else digits.length in 11..15
            if (usable) "https://wa.me/$digits" else null
        }
    }
}

/**
 * [digits] without an Indian trunk 0 kept after the country code:
 * "+91 098765 43210" is how ERP rows write it, but tel:+910… and
 * wa.me/910… reach nobody — the 0 is national-dialling only.
 */
private fun dropTrunkZero(digits: String): String =
    if (digits.length == 13 && digits.startsWith("910")) "91" + digits.drop(3) else digits

/**
 * [value] as a diallable number, or null when it carries anything but digits,
 * separators and one leading '+'. Extracting digits from arbitrary ERP text
 * merged whatever numbers it contained ("call 98765 or 43210" dialled the
 * concatenation); letters other than an extension marker now refuse the link
 * (the row stays copyable).
 */
private fun mainNumber(value: String): String? {
    // ERP rows can carry non-ASCII decimal digits (Devanagari, fullwidth):
    // Char.isDigit accepts them, so they used to survive into tel:/wa.me
    // URIs the platform gate (ASCII-only) then refused or wa.me mangled.
    // Normalise to ASCII digits so the link is the number that was printed.
    // "(+91) …" is the same international number with the '+' parenthesised;
    // refusing it left a common ERP format copy-only.
    val unwrapped = stripExtension(value).let { if (it.startsWith("(+")) it.drop(1) else it }
    val main = unwrapped.map { ch ->
        if (ch.isDigit()) '0' + ch.digitToInt() else ch
    }.joinToString("")
    val usable = main.isNotEmpty() &&
        main.count { it == '+' } == (if (main.startsWith('+')) 1 else 0) &&
        main.all { it in '0'..'9' || it in " +-()." }
    return main.takeIf { usable }
}

/** [value] without a trailing extension ("... ext 123", "... x123", ";ext=123"), which is not part of the number. */
private fun stripExtension(value: String): String {
    val lower = value.lowercase()
    var cut = listOf("ext", ";", " x").map(lower::indexOf).filter { it >= 0 }.minOrNull() ?: value.length
    // "…43210x123": the extension marker glued to the digits is the same
    // marker; without this the letters refused the whole link.
    for (i in 1 until lower.length - 1) {
        if (lower[i] == 'x' && lower[i - 1].isDigit() && lower[i + 1].isDigit()) {
            if (i < cut) cut = i
            break
        }
    }
    return value.substring(0, cut).trim()
}

@Composable
internal fun InfoRow(icon: ImageVector, tone: Tone, copy: String?, modifier: Modifier = Modifier, copyLabel: String = "Copy", onTap: (() -> Unit)? = null, text: @Composable ColumnScope.() -> Unit) {
    val copier = rememberCopy()
    // A blank value (e.g. an address whose fields were all filtered out) is
    // not copyable: no copy button, no long-press copying "".
    val copyText = copy?.takeIf { it.isNotBlank() }
    val action = when {
        copyText != null -> Modifier.copyable(copyText, onTap)
        onTap != null -> Modifier.tappable(onTap, role = Role.Button)
        else -> Modifier
    }
    Row(
        modifier.fillMaxWidth().heightIn(min = 64.dp).clip(SegmentShape).background(AppTheme.colors.card)
            .then(action)
            .padding(start = Space.lg, end = if (copyText != null) Space.xs else Space.lg, top = Space.md, bottom = Space.md),
        horizontalArrangement = Arrangement.spacedBy(14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconCircle(icon, tone)
        Column(Modifier.weight(1f), content = text)
        if (copyText != null) {
            IconAction({ copier(copyText) }, copyLabel) { Icon(Lucide.Copy, null, Modifier.size(18.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant) }
        }
    }
}

@Composable
internal fun FieldRow(field: Field, modifier: Modifier = Modifier) {
    val scheme = MaterialTheme.colorScheme
    // Deliberately NOT rememberSaveable: a revealed secret must not survive
    // process death, and keying on the whole field (not just its label) means
    // an account switch to a different value under the same label starts masked.
    // Keying on Foreground.resumes re-masks after the app leaves and returns,
    // so a revealed secret is not still on screen (or in the recents
    // thumbnail's next frame) when the phone is picked up again.
    // A credential label is secret even when the flag missed it, and unlike
    // a PAN it is never revealable at all: no tap shows a password.
    val neverShow = isPasswordLabel(field.label)
    val secret = field.secret || neverShow
    var revealed by remember(field.label, field.value, field.raw, secret, Foreground.resumes) { mutableStateOf(!secret) }
    // Mask as the app leaves, not only when it returns: resumes bumps after
    // a Rust round-trip on the way back, so the revealed value sat in the
    // recents thumbnail for the whole time away. Only a shown→hidden
    // transition counts — a platform that never reports shown (iOS today)
    // must not make the secret unrevealable.
    val appShown by Foreground.shownFlow.collectAsState()
    var seenShown by remember { mutableStateOf(false) }
    LaunchedEffect(appShown) {
        if (appShown) seenShown = true else if (seenShown) revealed = false
    }
    // And it re-masks itself after 30s even if the screen never leaves.
    LaunchedEffect(revealed, secret) {
        if (secret && revealed) {
            delay(30_000)
            revealed = false
        }
    }
    val value = if (neverShow) maskedSecret(field.raw.ifBlank { field.value })
        else fieldShownValue(field.value, field.raw, secret, revealed)
    val label = @Composable { Text(field.label, style = MaterialTheme.typography.bodyMedium, color = scheme.onSurfaceVariant) }
    val shown = @Composable {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(value, style = MaterialTheme.typography.bodyMedium, color = scheme.onSurface)
            if (secret && !neverShow) {
                Spacer(Modifier.width(6.dp))
                Icon(if (revealed) Lucide.EyeOff else Lucide.Eye, if (revealed) "Hide" else "Show", Modifier.size(14.dp), tint = scheme.onSurfaceVariant)
            }
        }
    }
    val tap = if (secret && !neverShow) ({ revealed = !revealed }) else null
    // Secret fields are never copyable: copyable's long-press would put field.raw
    // on the clipboard, defeating the mask.
    // Tap still toggles reveal; long-press does nothing.
    // Copy falls back to the shown value: a value-only field (raw blank)
    // rendered copyable-looking but copied nothing.
    val copyText = field.raw.ifBlank { field.value }
    val row = when {
        neverShow -> Modifier.semantics { contentDescription = "${field.label.trim()}: hidden" }
        secret -> Modifier.tappable(tap, "${if (revealed) "Hide" else "Show"} ${field.label}", Role.Button)
        copyText.isNotBlank() -> Modifier.copyable(copyText, tap)
        else -> Modifier
    }
    // The secret toggle is a real control: give it the 48dp minimum target
    // instead of the ~32dp the text alone makes.
    val sized = modifier.fillMaxWidth().heightIn(min = if (secret) 48.dp else 0.dp).then(row)
    if (field.label.isBlank()) {
        // No label: the two-column row left an empty weighted column
        // pushing the value to the far edge.
        Column(sized.padding(vertical = 6.dp)) { shown() }
    } else if (value.length > 22) {
        Column(sized.padding(vertical = 6.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            label()
            shown()
        }
    } else {
        Row(sized.padding(vertical = 6.dp), verticalAlignment = Alignment.Top) {
            Column(Modifier.weight(1f)) { label() }
            Spacer(Modifier.width(Space.md))
            shown()
        }
    }
}

@Composable
internal fun Fields(groups: List<FieldGroup>) {
    groups.forEachIndexed { i, group ->
        // A field with no label and no value is a hollow row; a group of
        // only those must not leave its title standing alone either.
        // A label with no value either side is a hollow row, not a field.
        val fields = group.fields.filter { it.value.isNotBlank() || it.raw.isNotBlank() }
        if (fields.isEmpty()) return@forEachIndexed
        if (group.title.isNotBlank()) {
            Text(
                group.title,
                Modifier.padding(top = if (i == 0) 0.dp else Space.md, bottom = 2.dp),
                style = MaterialTheme.typography.labelMedium,
                color = AppTheme.tones.accent,
            )
        }
        fields.forEach { FieldRow(it) }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun Expandable(label: String, tag: String, count: Int? = null, header: Boolean = true, accent: Color = AppTheme.tones.accent, content: @Composable () -> Unit) {
    // Keyed on the account too: an expanded section (details, a parent's
    // "More") opened for one student must not stand open for the next
    // account signed in under this same composition.
    var open by rememberSaveable(tag, label, AppStore.view.account.username) { mutableStateOf(false) }
    val motion = MaterialTheme.motionScheme
    val chevron by animateFloatAsState(if (open) 180f else 0f, motion.defaultSpatialSpec())
    val scheme = MaterialTheme.colorScheme
    Column {
        Row(
            Modifier.fillMaxWidth().heightIn(min = if (header) 56.dp else 48.dp).clip(SegmentShape).background(AppTheme.colors.card)
                .tappable({ open = !open }, label, Role.Button)
                .semantics { stateDescription = if (open) "Expanded" else "Collapsed" }
                .padding(horizontal = Space.lg, vertical = Space.sm).testTag(tag),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                label,
                Modifier.weight(1f),
                style = if (header) MaterialTheme.typography.titleMedium else MaterialTheme.typography.labelLarge,
                color = if (header) scheme.onSurface else accent,
            )
            if (count != null && count > 0 && !open) {
                Text(
                    "$count",
                    Modifier.background(scheme.surfaceContainerHigh, AppTheme.shapes.pill).widthIn(min = 26.dp).padding(horizontal = Space.sm, vertical = 2.dp),
                    style = MaterialTheme.typography.labelMediumEmphasized.nums(),
                    color = scheme.onSurface,
                    textAlign = TextAlign.Center,
                )
            }
            Spacer(Modifier.width(Space.sm))
            Icon(Lucide.ChevronDown, null, Modifier.size(18.dp).rotate(chevron), tint = if (header) scheme.onSurfaceVariant else accent)
        }
        AnimatedVisibility(
            open,
            enter = expandVertically(motion.defaultSpatialSpec()) + fadeIn(motion.defaultEffectsSpec()),
            exit = shrinkVertically(motion.fastSpatialSpec()) + fadeOut(motion.fastEffectsSpec()),
        ) { Segment(Modifier.padding(top = ListItemDefaults.SegmentedGap)) { content() } }
    }
}

/**
 * What a field row shows. A secret shows its [raw] value, never the
 * display-cased [value]: title-casing turned a PAN "ABCDE1234F" into
 * "Abcde1234f" on reveal while the mask's last 4 came from raw, so the
 * revealed identifier was not the one on the document. Blank sides fall
 * back to the other, so a value-only or raw-only field still shows.
 */
internal fun fieldShownValue(value: String, raw: String, secret: Boolean, revealed: Boolean): String =
    if (secret) {
        val source = raw.ifBlank { value }
        if (revealed) source else maskedSecret(source)
    } else {
        value.ifBlank { raw }
    }

/**
 * Short secrets are masked in full: the last 4 of a 5–8 char value (a short
 * passport or account number) is half or more of it. Only a 9+ char value
 * exposes its last 4, and the bullet run is capped — repeating it per
 * character leaked the exact length and let a huge ERP value blow up the row.
 */
internal fun maskedSecret(value: String): String {
    // Count and cut by code point, not UTF-16 unit: takeLast(4) on a value
    // ending in surrogate pairs exposed a lone half-surrogate (and judged
    // "short" by units, so a 5-code-point secret could show its last 4).
    val points = mutableListOf<String>()
    var i = 0
    while (i < value.length) {
        val pair = value[i].isHighSurrogate() && i + 1 < value.length && value[i + 1].isLowSurrogate()
        points += value.substring(i, if (pair) i + 2 else i + 1)
        i += if (pair) 2 else 1
    }
    return if (points.size < 9) "•".repeat(minOf(points.size, 8))
    else "•".repeat(minOf(points.size - 4, 8)) + points.takeLast(4).joinToString("")
}
