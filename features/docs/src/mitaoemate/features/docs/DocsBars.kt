package mitaoemate.features.docs

import androidx.compose.foundation.lazy.*
import androidx.compose.material3.*
import com.composables.icons.lucide.CheckCheck
import com.composables.icons.lucide.EllipsisVertical
import com.composables.icons.lucide.Share2
import com.composables.icons.lucide.SquareCheckBig
import com.composables.icons.lucide.Trash2
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.ArrowUpDown
import com.composables.icons.lucide.Check
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Search
import com.composables.icons.lucide.X
import mitaoemate.core.DocKind
import mitaoemate.core.DocSort
import mitaoemate.data.Docs
import mitaoemate.observability.logAction
import mitaoemate.ui.AppTheme
import mitaoemate.ui.ChoiceChip
import mitaoemate.ui.IconAction
import mitaoemate.ui.Space

@Composable
internal fun SelectionBar(count: Int, allShown: Boolean, onClear: () -> Unit, onAll: () -> Unit, onShare: () -> Unit, onDelete: () -> Unit, onMore: (() -> Unit)?) {
    val danger = AppTheme.tones.danger
    Row(
        Modifier.fillMaxWidth().clip(AppTheme.shapes.pill).background(MaterialTheme.colorScheme.secondaryContainer).padding(4.dp).testTag("docs.selection"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconAction(onClear, "Stop selecting", Modifier.testTag("docs.selection.clear")) { Icon(Lucide.X, null) }
        Text("$count selected", Modifier.weight(1f), style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.onSecondaryContainer, maxLines = 1, overflow = TextOverflow.Ellipsis)
        IconAction(onAll, if (allShown) "Select none" else "Select all", Modifier.testTag("docs.selection.all")) { Icon(if (allShown) Lucide.SquareCheckBig else Lucide.CheckCheck, null) }
        IconAction(onShare, "Share", Modifier.testTag("docs.selection.share")) { Icon(Lucide.Share2, null) }
        IconAction(onDelete, "Delete", Modifier.testTag("docs.selection.delete")) { Icon(Lucide.Trash2, null, tint = danger.base) }
        if (onMore != null) IconAction(onMore, "More", Modifier.testTag("docs.selection.more")) { Icon(Lucide.EllipsisVertical, null) }
    }
}

@Composable
internal fun KindChips(kinds: List<DocKind>, picked: DocKind?, onPick: (DocKind?) -> Unit) {
    LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.padding(bottom = Space.xs).testTag("docs.kinds")) {
        item { ChoiceChip(picked == null, { onPick(null) }, "All", Modifier.testTag("docs.kind.all")) }
        items(kinds) { k ->
            ChoiceChip(picked == k, { onPick(if (picked == k) null else k) }, kindsLabel(k), Modifier.testTag("docs.kind.${k.name.lowercase()}"))
        }
    }
}

private fun kindsLabel(kind: DocKind) = when (kind) {
    DocKind.PDF -> "PDFs"
    DocKind.IMAGE -> "Images"
    DocKind.SPREADSHEET -> "Sheets"
    DocKind.TEXT -> "Text"
    DocKind.FILE -> "Other"
}

@Composable
internal fun SearchRow(query: String, onQuery: (String) -> Unit, sort: DocSort) {
    var menu by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    Row(Modifier.padding(bottom = Space.xs), verticalAlignment = Alignment.CenterVertically) {
        TextField(
            mitaoemate.ui.rememberSyncedTextFieldState(query, onQuery),
            // Placeholder is not a label: it leaves the semantics tree once text
            // is entered, and the field then announces only its value.
            Modifier.weight(1f).semantics { contentDescription = "Search documents" }.testTag("docs.search"),
            placeholder = { Text("Search documents") },
            leadingIcon = { Icon(Lucide.Search, null, Modifier.size(18.dp)) },
            trailingIcon = { if (query.isNotEmpty()) IconAction(Lucide.X, { onQuery("") }, "Clear search") },
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
            lineLimits = TextFieldLineLimits.SingleLine,
            shape = AppTheme.shapes.pill,
            colors = TextFieldDefaults.colors(focusedIndicatorColor = Color.Transparent, unfocusedIndicatorColor = Color.Transparent),
        )
        Box {
            IconAction({ menu = true }, "Sort", Modifier.testTag("docs.sort")) { Icon(Lucide.ArrowUpDown, null) }
            DropdownMenu(menu, { menu = false }, Modifier.testTag("docs.sort.menu")) {
                DocSort.entries.forEach { option ->
                    val picked = option == sort
                    DropdownMenuItem(
                        text = { Text(option.label(), fontWeight = if (picked) FontWeight.SemiBold else null) },
                        onClick = {
                            menu = false
                            Docs.sort = option
                            scope.logAction("docs.sort", SRC, "sort ${option.name}")
                        },
                        leadingIcon = { Icon(if (picked) Lucide.Check else Lucide.ArrowUpDown, null, Modifier.size(18.dp)) },
                        modifier = Modifier.padding(horizontal = 6.dp).clip(AppTheme.shapes.tile)
                            .semantics { selected = picked }
                            .background(if (picked) MaterialTheme.colorScheme.primaryContainer else Color.Transparent)
                            .testTag("docs.sort.${option.name.lowercase()}"),
                        colors = if (picked) MenuDefaults.itemColors(
                            textColor = MaterialTheme.colorScheme.onPrimaryContainer,
                            leadingIconColor = MaterialTheme.colorScheme.onPrimaryContainer,
                        ) else MenuDefaults.itemColors(),
                    )
                }
            }
        }
    }
}
