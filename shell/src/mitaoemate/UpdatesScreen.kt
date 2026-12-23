package mitaoemate

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.*
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.style.*
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.ChevronDown
import com.composables.icons.lucide.ChevronUp
import com.composables.icons.lucide.ChevronsDown
import com.composables.icons.lucide.Github
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Sparkles
import mitaoemate.ui.AppTheme
import mitaoemate.ui.ConnectedChoice
import mitaoemate.ui.GroupSegment
import mitaoemate.ui.ListGroup
import mitaoemate.ui.Page
import mitaoemate.ui.ProblemView
import mitaoemate.ui.StatusChip
import mitaoemate.ui.Tile
import mitaoemate.ui.ToastTone
import mitaoemate.ui.UPDATES
import mitaoemate.ui.heroCookie
import mitaoemate.ui.rememberGuide
import mitaoemate.ui.showToast
import mitaoemate.core.GuideRelease
import mitaoemate.core.GuideSection
import mitaoemate.platform.Platform
import mitaoemate.ui.tappable

private const val GITHUB = "https://github.com/kunal4060/mitaoe-mate"

private const val NOTES_SHOWN = 3

private const val NOTES_PER_SECTION = 2

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun UpdatesScreen() {
    val host = LocalHostAppActions.current
    val version = rememberAppVersion()
    val code = host.appVersionCode
    val loaded = rememberGuide(code, { it.cachedUpdatesGuide(code) }) { c, f -> c.fetchUpdatesGuide(f, code) }
    Page("About", UPDATES) { padding ->
        LazyColumn(contentPadding = padding) {
            item("hero") { Hero(version) }
            val updates = loaded.value
            if (updates == null) item("loading") {
                Box(Modifier.fillMaxWidth().padding(24.dp), Alignment.Center) {
                    loaded.problem?.let { ProblemView(it, loaded.retry.takeIf { _ -> it.retryable }) } ?: LoadingIndicator()
                }
            }
            // Guide data is remote: duplicate versions would collide as LazyColumn keys
            // and crash, so first occurrence wins (same rule as ThemeRegistry).
            val releases = updates?.releases?.distinctBy { it.version }.orEmpty()
            // Prefixed: a remote version literally named "hero"/"credits" must not
            // collide with this column's own item keys and crash the LazyColumn.
            releases.firstOrNull()?.let { release -> item("release.${release.version}") { LatestRelease(release) } }
            val earlier = releases.drop(1)
            if (earlier.isNotEmpty()) item("earlier") { EarlierReleases(earlier) }
            if (updates != null && updates.features.isNotEmpty()) item("features") { FeatureSections(updates.features) }
            item("credits") { Credits() }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Hero(version: String?) {
    val scheme = MaterialTheme.colorScheme
    val tones = AppTheme.tones
    val host = LocalHostAppActions.current
    Column(
        Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp).clip(MaterialTheme.shapes.extraLarge)
            .background(tones.accentTone.subtle).heroCookie().padding(horizontal = 18.dp, vertical = 22.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(Modifier.size(96.dp).background(scheme.primary, MaterialShapes.Cookie12Sided.toShape()), Alignment.Center) {
            host.AppBrandIcon(Modifier.size(48.dp), scheme.onPrimary)
        }
        Text("MITAOE Mate", Modifier.padding(top = 14.dp), style = MaterialTheme.typography.headlineLargeEmphasized, color = scheme.onSurface)
        Text("Unofficial ERP companion app for MITAOE.", style = MaterialTheme.typography.bodyMedium, color = tones.accentTone.onSubtle, textAlign = TextAlign.Center)
        Row(Modifier.padding(top = 14.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            StatusChip(
                version?.let { "Version $it" } ?: "Version",
                tones.accentTone,
                // Null in release: the chip is plain text there, not a clickable
                // no-op. In debug it is a real button for accessibility services,
                // with the 48dp minimum target the bare chip (~26dp tall) missed.
                Modifier.clip(MaterialTheme.shapes.small)
                    .then(rememberDeveloperTaps()?.let { taps -> Modifier.minimumInteractiveComponentSize().clickable(onClick = taps, role = Role.Button) } ?: Modifier)
                    .testTag("updates.version"),
                Lucide.Sparkles,
                solid = true,
            )
            HeroLink("Source code", "updates.hero.github", Lucide.Github) { openLink(GITHUB) }
        }
    }
}

@Composable
private fun HeroLink(label: String, tag: String, icon: ImageVector, onClick: () -> Unit) =
    // 48dp touch target (was 40dp, DESIGN-REVIEW P1).
    Box(
        Modifier.size(48.dp).clip(CircleShape).background(AppTheme.colors.card)
            .tappable(onClick, label, Role.Button)
            .semantics { contentDescription = label }.testTag(tag),
        Alignment.Center,
    ) {
        Icon(icon, null, Modifier.size(18.dp), tint = MaterialTheme.colorScheme.onSurface)
    }

/**
 * First sentence as the headline, the remainder as the expandable rest. Remote
 * guide text: a leading ". " is not a sentence (it rendered a lone "." headline),
 * and an abbreviation's dot ("e.g. Fixed…") does not end the first sentence.
 */
internal fun releaseHeadline(rawSummary: String, version: String): Pair<String, String?> {
    val summary = rawSummary.trim()
    if (summary.isBlank()) return "Version $version" to null
    var cut = summary.indexOf(". ")
    while (cut > 0) {
        // Single letter before the dot, itself preceded by a dot/space/start:
        // an abbreviation initial, not a sentence end.
        val abbreviation = summary[cut - 1].isLetter() &&
            (cut < 2 || summary[cut - 2] == '.' || summary[cut - 2].isWhitespace())
        if (!abbreviation) break
        cut = summary.indexOf(". ", cut + 2)
    }
    if (cut <= 0) return summary to null
    return summary.substring(0, cut + 1) to summary.substring(cut + 2).takeIf { it.isNotBlank() }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun LatestRelease(release: GuideRelease) {
    val scheme = MaterialTheme.colorScheme
    // Keyed by version: a newer release must not inherit the old one's picked
    // section / expanded summary / show-all state.
    var picked by rememberSaveable(release.version) { mutableStateOf<String?>(null) }
    var expanded by rememberSaveable(release.version) { mutableStateOf(false) }
    var allNotes by rememberSaveable(release.version) { mutableStateOf(false) }
    // Duplicate section titles would collide as ConnectedChoice keys; first wins.
    val sections = release.sections.distinctBy { it.title }
    // A release may ship with no note sections; section stays null and only the summary shows.
    val section = picked?.takeIf { p -> sections.any { it.title == p } } ?: sections.firstOrNull()?.title
    val (headline, rest) = releaseHeadline(release.summary, release.version)
    Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp)) {
        GroupTitle("What's new in ${release.version}")
        Column(
            Modifier.fillMaxWidth().clip(MaterialTheme.shapes.extraLarge).background(AppTheme.colors.card)
                .testTag("updates.release.${release.version}").padding(16.dp),
        ) {
            Text(headline, style = MaterialTheme.typography.titleMediumEmphasized, color = scheme.onSurface)
            if (rest != null) {
                var clipped by remember(release.version, rest) { mutableStateOf(false) }
                Text(
                    rest,
                    Modifier.padding(top = 6.dp),
                    style = MaterialTheme.typography.bodyMedium,
                    color = scheme.onSurfaceVariant,
                    maxLines = if (expanded) Int.MAX_VALUE else 2,
                    overflow = TextOverflow.Ellipsis,
                    onTextLayout = { if (!expanded) clipped = it.hasVisualOverflow },
                )
                if (clipped || expanded) MoreButton(if (expanded) "Show less" else "Read more", expanded, "updates.summary") { expanded = !expanded }
            }
        }
        if (section == null) {
            Text(
                "No detailed notes for this release.",
                Modifier.padding(top = 10.dp).testTag("updates.release.empty"),
                style = MaterialTheme.typography.bodyMedium,
                color = scheme.onSurfaceVariant,
            )
        } else {
            ConnectedChoice(
                sections.map { it.title },
                section,
                { picked = it; allNotes = false },
                tag = "updates.section",
                key = { it },
                label = { title -> "$title · ${sections.first { it.title == title }.items.size}" },
                modifier = Modifier.padding(top = 10.dp),
            )
            NoteSegments(sections.first { it.title == section }.items, Modifier.padding(top = 10.dp), if (allNotes) null else NOTES_SHOWN) { allNotes = true }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun EarlierReleases(releases: List<GuideRelease>) {
    var open by rememberSaveable(releases.map { it.version }) { mutableStateOf<String?>(null) }
    var all by rememberSaveable(releases.map { it.version }) { mutableStateOf(false) }
    val shapes = listOf(MaterialShapes.Clover4Leaf, MaterialShapes.Cookie7Sided, MaterialShapes.Pill, MaterialShapes.Sunny)
    ListGroup("Earlier versions") {
        releases.forEachIndexed { i, release ->
            ReleaseRow(
                release,
                shapes[i % shapes.size].toShape(),
                open = release.version == open,
                all = all,
                onToggle = { open = if (open == release.version) null else release.version; all = false },
                onShowAll = { all = true },
            )
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun ReleaseRow(release: GuideRelease, shape: Shape, open: Boolean, all: Boolean, onToggle: () -> Unit, onShowAll: () -> Unit) {
    val scheme = MaterialTheme.colorScheme
    GroupSegment(Modifier.testTag("updates.release.${release.version}")) {
        Row(
            Modifier.fillMaxWidth().clip(MaterialTheme.shapes.medium).tappable(onToggle, if (open) "${release.version}, open" else release.version, Role.Button),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(Modifier.size(48.dp).background(if (open) scheme.primary else scheme.secondaryContainer, shape), Alignment.Center) {
                Text(
                    release.version.substringBeforeLast('.').ifBlank { "—" },
                    // Remote version text in a fixed 48dp badge: a long one
                    // wrapped and overflowed the shape instead of ellipsising.
                    Modifier.padding(horizontal = 4.dp),
                    style = MaterialTheme.typography.labelLargeEmphasized,
                    color = if (open) scheme.onPrimary else scheme.onSecondaryContainer,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            Column(Modifier.weight(1f)) {
                Text(release.version, style = MaterialTheme.typography.titleMedium, color = scheme.onSurface)
                if (!open) Text(release.summary, style = MaterialTheme.typography.bodySmall, color = scheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
                FlowRow(
                    Modifier.padding(top = 6.dp),
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    release.sections.distinctBy { it.title }
                        .forEach { (title, notes) -> StatusChip("${notes.size} ${title.lowercase()}", AppTheme.tones.accentTone) }
                }
            }
            Icon(if (open) Lucide.ChevronUp else Lucide.ChevronDown, null, tint = scheme.onSurfaceVariant)
        }
        AnimatedVisibility(open) {
            Column {
                Text(release.summary, Modifier.padding(top = 12.dp), style = MaterialTheme.typography.bodyMedium, color = scheme.onSurfaceVariant)
                release.sections.distinctBy { it.title }.forEach { (title, notes) ->
                    Row(Modifier.padding(top = 12.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text(title, style = MaterialTheme.typography.titleSmall, color = scheme.primary)
                        Text("${notes.size}", style = MaterialTheme.typography.labelMedium, color = scheme.onSurfaceVariant)
                    }
                    (if (all) notes else notes.take(NOTES_PER_SECTION)).forEach { NoteLine(it, Modifier.padding(top = 8.dp)) }
                }
                // Distinct, like the sections actually shown above: counting a
                // duplicate-titled section's notes promises notes that never appear.
                val total = release.sections.distinctBy { it.title }.sumOf { it.items.size }
                if (!all && release.sections.distinctBy { it.title }.any { it.items.size > NOTES_PER_SECTION }) {
                    MoreButton("Show all $total notes", false, "updates.release.${release.version}.all", onShowAll)
                }
            }
        }
    }
}

@Composable
private fun FeatureSections(rawFeatures: List<GuideSection>) {
    // Duplicate titles would collide as tile tags/keys and first{} would shadow them.
    val features = rawFeatures.distinctBy { it.title }
    var picked by rememberSaveable(features.map { it.title }) { mutableStateOf<String?>(null) }
    var all by rememberSaveable(features.map { it.title }) { mutableStateOf(false) }
    if (features.isEmpty()) return
    val feature = picked?.takeIf { p -> features.any { it.title == p } } ?: features.first().title
    Column(Modifier.fillMaxWidth().padding(vertical = 12.dp)) {
        GroupTitle("What's in the app", Modifier.padding(horizontal = 16.dp))
        LazyRow(contentPadding = PaddingValues(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            itemsIndexed(features, key = { _, section -> section.title }) { i, (title, notes) ->
                val icon = featureGroups.firstOrNull { it.first == title }?.second?.firstOrNull()?.icon ?: Lucide.Sparkles
                SectionTile(title, notes.size, icon, sectionShape(i), title == feature) { picked = title; all = false }
            }
        }
        NoteSegments(
            features.first { it.title == feature }.items,
            Modifier.padding(start = 16.dp, top = 10.dp, end = 16.dp).testTag("updates.features.$feature"),
            if (all) null else NOTES_SHOWN,
        ) { all = true }
    }
}

@Composable
private fun SectionTile(title: String, count: Int, icon: ImageVector, shape: Shape, on: Boolean, onClick: () -> Unit) {
    val scheme = MaterialTheme.colorScheme
    Column(
        Modifier.width(96.dp).clip(MaterialTheme.shapes.extraLarge).background(if (on) scheme.primaryContainer else AppTheme.colors.card)
            .tappable(onClick, if (on) "$title, shown" else title, Role.Tab)
            .semantics { selected = on }
            .testTag("updates.feature_chip.$title")
            .padding(start = 6.dp, top = 12.dp, end = 6.dp, bottom = 10.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(Modifier.size(48.dp).background(if (on) scheme.primary else scheme.secondaryContainer, shape), Alignment.Center) {
            Icon(icon, null, Modifier.size(21.dp), tint = if (on) scheme.onPrimary else scheme.onSecondaryContainer)
        }
        Text(
            title,
            Modifier.padding(top = 8.dp),
            style = MaterialTheme.typography.labelLarge,
            color = if (on) scheme.onPrimaryContainer else scheme.onSurface,
            textAlign = TextAlign.Center,
            minLines = 2,
            maxLines = 2,
        )
        Text("$count", style = MaterialTheme.typography.labelMedium, color = if (on) scheme.onPrimaryContainer else scheme.onSurfaceVariant)
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
// Through the confined generic opener (https, public host, never payment-like),
// never Compose's UriHandler: every egress in the app passes the same gate, so a
// future remote-fed link here cannot become an unguarded hand-off.
private fun openLink(url: String) {
    if (!Platform.actions.openUrl(url)) {
        showToast("Couldn't open the link", "No app on this phone can open it.", tone = ToastTone.Error)
    }
}

/**
 * Open-source licences for what ships today (PLAN F17). Coordinates are the
 * 22 external dependencies across the module.yaml files, plus the 24 direct
 * Rust crates shipped in the native library; grouped by licence so the list
 * stays readable. The bundled font's licence joins this list when the font
 * swap lands — no font is bundled yet.
 */
private val LICENCES = listOf(
    "MITAOE Mate — MIT License" to
        "Copyright (c) 2026 vitapmate contributors\n" +
        "Copyright (c) 2026 mitaoemate contributors\n" +
        "Copyright (c) 2026 Kunal Ugale (MITAOE Mate)\n" +
        "Permission is granted, free of charge, to use, copy, modify, merge, publish, " +
        "distribute, sublicense and sell copies, provided the copyright and permission " +
        "notices are included in all copies. Provided \"as is\", without warranty.",
    "Vitap Mate — MIT License" to
        "Copyright (c) 2026 vitapmate contributors\n" +
        "Architecture and design based on Vitap Mate by itsAster0 and contributors. " +
        "Permission is granted, free of charge, to use, copy, modify, merge, publish, " +
        "distribute, sublicense and sell copies, provided the copyright and permission " +
        "notices are included in all copies. Provided \"as is\", without warranty.",
    "Lucide icons — ISC License" to
        "com.composables:icons-lucide-cmp. Permission to use, copy, modify and distribute " +
        "for any purpose, with or without fee, provided the copyright and permission " +
        "notices appear in all copies. Icons derived from Feather are under the MIT " +
        "License (Copyright (c) Cole Bemis). Provided \"as is\", without warranty.",
    "Apache License 2.0" to
        "androidx.activity:activity-compose, androidx.annotation:annotation, " +
        "androidx.appfunctions:appfunctions, androidx.appfunctions:appfunctions-compiler " +
        "(build-time only), androidx.collection:collection, " +
        "androidx.compose.material3:material3-android, androidx.core:core-ktx, " +
        "androidx.glance:glance-appwidget, androidx.graphics:graphics-shapes, " +
        "androidx.navigation3:navigation3-runtime, androidx.tracing:tracing, " +
        "androidx.webkit:webkit, androidx.work:work-runtime-ktx, " +
        "org.jetbrains.androidx.lifecycle:lifecycle-runtime-compose, " +
        "org.jetbrains.androidx.navigation3:navigation3-ui, " +
        "org.jetbrains.compose.material3:material3, " +
        "org.jetbrains.kotlinx:kotlinx-coroutines-android, " +
        "org.jetbrains.kotlinx:kotlinx-coroutines-core. " +
        "Licensed under the Apache License, Version 2.0; you may obtain a copy at " +
        "https://www.apache.org/licenses/LICENSE-2.0. Unless required by applicable law, " +
        "distributed on an \"as is\" basis, without warranties or conditions of any kind.",
    "MaterialKolor — MIT License" to
        "com.materialkolor:material-kolor. Its material-color-utilities code is under " +
        "the Apache License, Version 2.0 (Google).",
    "Google Play in-app updates — Play Core SDK Terms" to
        "com.google.android.play:app-update, under the Play Core Software Development " +
        "Kit Terms of Service.",
    "Google Play services tasks — Android SDK License" to
        "com.google.android.gms:play-services-tasks, under the Android Software " +
        "Development Kit License Agreement.",
    "Rust crates — MIT OR Apache-2.0" to
        "aes-gcm, android_log-sys, async-channel, async-executor, async-lock, " +
        "async-trait, base64, futures, futures-lite, getrandom, hex, hkdf, " +
        "httpdate, log, serde, serde_json, sha2, thiserror. Each crate is " +
        "dual-licensed under the MIT License and the Apache License, Version 2.0, " +
        "at your option; you may obtain a copy of the Apache License at " +
        "https://www.apache.org/licenses/LICENSE-2.0. Provided \"as is\", " +
        "without warranty.",
    "Rust crates — MIT License" to
        "boltffi, tracing, tracing-log, tracing-subscriber. Permission is " +
        "granted, free of charge, to use, copy, modify, merge, publish, " +
        "distribute, sublicense and sell copies, provided the copyright and " +
        "permission notices are included in all copies. Provided \"as is\", " +
        "without warranty.",
    "Rust crates — BSD-3-Clause" to
        "ed25519-dalek, x25519-dalek. Redistribution and use in source and " +
        "binary forms, with or without modification, are permitted provided " +
        "the copyright notice, conditions and disclaimer are retained in " +
        "redistributions, and neither the names of the copyright holders nor " +
        "of contributors are used to endorse or promote derived products " +
        "without specific prior written permission. Provided \"as is\", " +
        "without warranty.",
)

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Credits() {
    fun open(url: String) = openLink(url)
    var licencesOpen by rememberSaveable { mutableStateOf(false) }
    ListGroup(
        "Credits",
        footer = "Architecture and design based on Vitap Mate by itsAster0 and contributors (MIT licensed). " +
            "MITAOE Mate is unofficial and not affiliated with MITAOE or MasterSoft.",
    ) {
        Row(Modifier.height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(ListItemDefaults.SegmentedGap)) {
            Tile("Source code", "updates.github", Lucide.Github, MaterialShapes.Clover4Leaf.toShape(), "kunal4060/mitaoe-mate", false, Modifier.weight(1f), onClick = { open(GITHUB) })
        }
        MoreButton(
            if (licencesOpen) "Hide open-source licences" else "Open-source licences",
            licencesOpen,
            "updates.licences",
        ) { licencesOpen = !licencesOpen }
        AnimatedVisibility(licencesOpen) {
            Column(Modifier.padding(horizontal = 16.dp, vertical = 4.dp).testTag("updates.licences.list")) {
                LICENCES.forEach { (title, body) ->
                    Text(title, Modifier.padding(top = 12.dp), style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.onSurface)
                    Text(body, Modifier.padding(top = 4.dp), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                Text(
                    "The full MIT licence text for MITAOE Mate and Vitap Mate is in the LICENSE " +
                        "file in the source repository; the other licences above are summarised here.",
                    Modifier.padding(top = 12.dp),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
    }
}

@Composable
private fun GroupTitle(text: String, modifier: Modifier = Modifier) = Text(
    text,
    modifier.padding(start = 16.dp, end = 16.dp, bottom = 8.dp).semantics { heading() },
    style = MaterialTheme.typography.titleSmall,
    color = MaterialTheme.colorScheme.primary,
)

@Composable
private fun MoreButton(label: String, expanded: Boolean, tag: String, onClick: () -> Unit) = Row(
    Modifier.padding(top = 6.dp).minimumInteractiveComponentSize().clip(MaterialTheme.shapes.small)
        .tappable(onClick, label, Role.Button).testTag(tag).padding(vertical = 6.dp),
    horizontalArrangement = Arrangement.spacedBy(4.dp),
    verticalAlignment = Alignment.CenterVertically,
) {
    Text(label, style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary)
    Icon(if (expanded) Lucide.ChevronUp else Lucide.ChevronDown, null, Modifier.size(16.dp), tint = MaterialTheme.colorScheme.primary)
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun NoteLine(note: String, modifier: Modifier = Modifier) = Row(modifier, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
    Box(Modifier.padding(top = 6.dp).size(8.dp).background(AppTheme.tones.accent, MaterialShapes.Sunny.toShape()))
    Text(note, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun NoteSegments(notes: List<String>, modifier: Modifier = Modifier, limit: Int? = null, onShowAll: () -> Unit = {}) {
    val hidden = if (limit == null) 0 else (notes.size - limit).coerceAtLeast(0)
    Column(modifier.clip(MaterialTheme.shapes.extraLarge), verticalArrangement = Arrangement.spacedBy(ListItemDefaults.SegmentedGap)) {
        notes.take(notes.size - hidden).forEach { GroupSegment { NoteLine(it) } }
        if (hidden > 0) {
            GroupSegment(Modifier.tappable(onShowAll, "Show $hidden more", Role.Button).testTag("updates.notes.more")) {
                Row(Modifier.fillMaxWidth(), Arrangement.Center, Alignment.CenterVertically) {
                    Icon(Lucide.ChevronsDown, null, Modifier.size(16.dp), tint = MaterialTheme.colorScheme.primary)
                    Text("Show $hidden more", Modifier.padding(start = 6.dp), style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary)
                }
            }
        }
    }
}
