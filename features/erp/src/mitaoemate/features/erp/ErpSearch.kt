package mitaoemate.features.erp

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.text.input.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.*
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.text.style.TextAlign
import com.composables.icons.lucide.ChevronRight
import com.composables.icons.lucide.History
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Search
import com.composables.icons.lucide.X
import mitaoemate.ui.AppSheet
import mitaoemate.ui.AppTheme
import mitaoemate.ui.IconAction
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import mitaoemate.ui.Space
import mitaoemate.ui.autoMirrored
import mitaoemate.ui.labelSmallSemiBold
import mitaoemate.ui.occurrenceKeys

@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun ErpSearch(pages: List<ErpPage>?, recent: List<ErpPage>, onSelect: (ErpPage) -> Unit, onDismiss: () -> Unit) {
    val field = rememberTextFieldState()
    val query = field.text.toString()
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { runCatching { focus.requestFocus() } }
    // Payment pages are never listed or offered as recents, whatever the caller hands over.
    // The two lists are judged together: a URL that is a payment page in the menu must not
    // be offered from recents under an innocent title recorded earlier (or the reverse).
    // Duplicated URLs are dropped too: the list keys rows by URL, and a duplicate key
    // crashes the lazy list instead of merely showing the page twice.
    val blockedUrls = blockedErpPageUrls(pages.orEmpty(), recent)
    // A menu item that is not a menu page at all (a javascript:/off-ERP
    // data-url, a blank title) is never listed either, whatever the caller
    // hands over: iOS's page list judged only length and title, so such an
    // item was offered here and clickable there while Android refused it.
    fun List<ErpPage>.offerable() =
        filter {
            it.url !in blockedUrls && it.title.isNotBlank() && isSafeErpMenuUrl(it.url) &&
                !isErpDownloadMenuUrl(it.url)
        }.distinctBy { it.url }
    val all = pages.orEmpty().offerable()
    val recentShown = recent.offerable()
    // A whitespace-only section is no section: shown under "Other", found by "other".
    fun sectionOf(page: ErpPage) = page.section.trim().ifEmpty { "Other" }
    // Punctuation is a word break on both sides, so "fee-details", "fee_details"
    // and "feesdetails" all find "Fees Details".
    fun spaced(text: String) =
        text.lowercase().map { if (it.isLetterOrDigit()) it else ' ' }.joinToString("")
    val words = spaced(query).split(' ').filter { it.isNotEmpty() }
    // Recents are searchable too, menu loaded or not: a recent page the menu no
    // longer lists was offered empty-query but unfindable by name, and a query
    // matching only a recent spun on the loading indicator instead. A recent
    // and its current menu item are one page (label + safe route; the recent's
    // url has no enc segment to exact-match), so a query never lists it twice:
    // the menu item, first here, is the one offered.
    val searchable = erpSearchablePages(all, recentShown)
    val matches = searchable.filter { p ->
        val haystack = spaced("${p.title} ${sectionOf(p)}")
        words.all(haystack::contains) ||
            haystack.filter { it != ' ' }.contains(words.joinToString(""))
    }.sortedBy { if (words.isNotEmpty() && spaced(it.title).contains(words.first())) 0 else 1 }
    // Sectionless pages join a real "Other" section instead of replacing it.
    val sections = all.groupBy(::sectionOf)
    AppSheet(onDismiss, "erp.search") {
        Column(Modifier.fillMaxHeight(0.88f)) {
            SearchBarDefaults.InputField(
                textFieldState = field,
                searchBarState = rememberSearchBarState(SearchBarValue.Expanded),
                // Keyboard search opens the only match; with several, the list stays.
                // Only once the menu has answered: while it loads, matches are
                // recents alone and the one match may not be the only page.
                onSearch = { if (pages != null && matches.size == 1) onSelect(matches.single()) },
                // Placeholder is not a label: it leaves the semantics tree once
                // text is entered, and the field then announces only its value.
                modifier = Modifier.fillMaxWidth().padding(horizontal = Space.page).clip(AppTheme.shapes.pill)
                    .background(MaterialTheme.colorScheme.surfaceContainerHigh).focusRequester(focus)
                    .semantics { contentDescription = "Search ERP pages" }.testTag("erp.search.field"),
                placeholder = { Text("Search ERP pages") },
                leadingIcon = { Icon(Lucide.Search, null, Modifier.size(20.dp)) },
                trailingIcon = {
                    if (query.isNotEmpty()) IconAction(Lucide.X, { field.clearText() }, "Clear search", Modifier.testTag("erp.search.clear"))
                },
            )
            LazyColumn(Modifier.fillMaxWidth().testTag("erp.search.list")) {
                fun group(title: String, list: List<ErpPage>, tag: String, showSection: Boolean, recentIcon: Boolean = false) {
                    item(key = "h:$tag") {
                        Text(
                            title.uppercase(),
                            Modifier.padding(start = Space.page + Space.xs, top = Space.lg, bottom = Space.xs)
                                .semantics { heading() },
                            style = MaterialTheme.typography.labelSmallSemiBold,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    // Occurrence keys as a belt over the dedup above: a
                    // repeated URL in one group must never duplicate the
                    // LazyColumn key and crash the sheet.
                    val keys = list.occurrenceKeys { "$tag:${it.url}" }
                    itemsIndexed(list, key = { i, _ -> keys[i] }) { i, p ->
                        val big = AppTheme.shapes.cornerRadius(20.dp)
                        val small = AppTheme.shapes.cornerRadius(4.dp)
                        val shape = RoundedCornerShape(
                            topStart = if (i == 0) big else small, topEnd = if (i == 0) big else small,
                            bottomStart = if (i == list.lastIndex) big else small, bottomEnd = if (i == list.lastIndex) big else small,
                        )
                        ListItem(
                            supportingContent = if (showSection && p.section.isNotBlank()) ({ Text(p.section.trim()) }) else null,
                            leadingContent = if (recentIcon) ({ Icon(Lucide.History.autoMirrored(), null, Modifier.padding(end = 4.dp).size(18.dp)) }) else null,
                            trailingContent = { Icon(Lucide.ChevronRight.autoMirrored(), null, Modifier.padding(start = 4.dp).size(18.dp)) },
                            shapes = ListItemDefaults.shapes(RectangleShape),
                            colors = ListItemDefaults.colors(containerColor = MaterialTheme.colorScheme.surfaceContainerLow),
                            elevation = ListItemDefaults.elevation(0.dp),
                            contentPadding = PaddingValues(horizontal = 16.dp, vertical = 8.dp),
                            modifier = Modifier.padding(horizontal = Space.page, vertical = 1.dp).clip(shape)
                                .clickable(onClickLabel = p.title.trim(), role = Role.Button) { onSelect(p) }.testTag("erp.search.page"),
                        ) { Text(p.title.trim()) }
                    }
                }
                when {
                    // Still loading is not "no match": the page list has not answered yet.
                    words.isNotEmpty() && matches.isEmpty() && pages == null ->
                        item { Box(Modifier.fillMaxWidth().padding(Space.xl), Alignment.Center) { LoadingIndicator() } }
                    words.isNotEmpty() && matches.isEmpty() -> item { Message("No ERP page matches \"${query.trim()}\".") }
                    words.isNotEmpty() -> group(if (matches.size == 1) "1 page" else "${matches.size} pages", matches, "match", showSection = true)
                    else -> {
                        if (recentShown.isNotEmpty()) group("Recent", recentShown, "recent", showSection = true, recentIcon = true)
                        sections.forEach { (section, list) -> group(section, list, "s:$section", showSection = false) }
                        if (pages == null) item { Box(Modifier.fillMaxWidth().padding(Space.xl), Alignment.Center) { LoadingIndicator() } }
                        else if (all.isEmpty() && recentShown.isEmpty()) item { Message("No ERP pages are available yet. They appear once ERP has finished loading.") }
                    }
                }
            }
        }
    }
}

/**
 * Menu pages plus recents as one searchable list, each page once. A recent
 * and its current menu item are one page (label + safe route; the recent's
 * url has no enc segment to exact-match), so the menu item, first here, is
 * the one offered. The exact URL dedups too: the same URL under a different
 * recorded title survives the label+route judgement, and listing it twice
 * duplicated the row key (`match:<url>`) and crashed the lazy list.
 */
internal fun erpSearchablePages(all: List<ErpPage>, recent: List<ErpPage>): List<ErpPage> =
    (all + recent)
        .distinctBy { normalizeErpLabel(it.title) + "\n" + erpSafeRoute(it.url).ifEmpty { it.url } }
        .distinctBy { it.url }

@Composable
private fun Message(text: String) = Text(
    text,
    // Announced when it appears: a query with no match must not be silent
    // for a screen-reader user typing in the field above.
    Modifier.fillMaxWidth().padding(Space.xl).testTag("erp.search.empty")
        .semantics {
            contentDescription = text
            liveRegion = LiveRegionMode.Polite
        },
    style = MaterialTheme.typography.bodyMedium,
    color = MaterialTheme.colorScheme.onSurfaceVariant,
    textAlign = TextAlign.Center,
)
