package mitaoemate.features.attendance

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.ClipboardList
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.AppTheme
import mitaoemate.ui.EmptyView
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.SectionCard
import mitaoemate.ui.Space
import mitaoemate.ui.StatusChip
import mitaoemate.ui.Tone
import mitaoemate.ui.UpdatedFooter
import mitaoemate.ui.connected
import mitaoemate.ui.flashOnChange
import mitaoemate.ui.neutralTone
import mitaoemate.ui.system.SurfaceRole

/**
 * One course's class-by-class history on the bridge record:
 * header (course name, code), the bridge's Present / Absent / OD
 * counts (Other only when there is one), then the entries in the
 * ERP's printed order — date verbatim, slot · session type where
 * printed, and the ERP's own status label on the chip.
 *
 * Nothing is derived here: no percent, no streak, no skip/attend
 * plan. MITAOE's threshold and OD-counting rule are unmeasured,
 * so this screen reports the classes ERP printed and stops
 * there, exactly like the course list above it.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun AttendanceDetailScreen(record: AttendanceDetailRecord, demo: Boolean) {
    Column(Modifier.fillMaxSize().testTag("screen.attendance.detail")) {
        if (demo) {
            DemoDataLabel(
                Modifier.padding(start = Space.sm, end = Space.sm, top = Space.xs, bottom = Space.xs),
            )
        }
        LazyColumn(
            Modifier.fillMaxSize().testTag("attendance.detail.list"),
            contentPadding = PaddingValues(
                start = Space.sm,
                top = Space.xs,
                end = Space.sm,
                bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg,
            ),
            // Entries are one connected group (SegmentedGap hairline,
            // as ClassHistory rows group in Vitap); the 12dp section
            // gap is restored around header/empty/footer below.
            verticalArrangement = Arrangement.spacedBy(ListItemDefaults.SegmentedGap),
        ) {
            item("header") {
                Column(Modifier.animateItem().padding(bottom = Space.md - ListItemDefaults.SegmentedGap)) {
                    DetailHeader(record)
                }
            }
            if (record.entries.isEmpty()) {
                item("empty") {
                    EmptyView(
                        Lucide.ClipboardList,
                        "No classes in this history yet",
                        Modifier
                            .animateItem()
                            .fillMaxWidth()
                            .padding(bottom = Space.md - ListItemDefaults.SegmentedGap)
                            .testTag("attendance.detail.empty"),
                        message = if (demo) {
                            "This demo course has no class-by-class entries in the demo data."
                        } else {
                            "ERP returned no date-wise classes for this course yet. " +
                                "Pull down to check again."
                        },
                    )
                }
            } else {
                // Index in the key: ERP can print duplicate rows
                // (same date, slot and status), and duplicate
                // LazyColumn keys crash the screen.
                itemsIndexed(
                    record.entries,
                    key = { index, entry ->
                        "$index-${entry.date}-${entry.slot.orEmpty()}-" +
                            "${entry.sessionType.orEmpty()}-${entry.status}"
                    },
                ) { index, entry ->
                    DetailEntryRow(entry, index, record.entries.size, Modifier.animateItem())
                }
            }
            item("updated") {
                // Padding on the footer itself: it renders nothing
                // when there is no update line, and a wrapper would
                // leave the padding behind as dead space.
                UpdatedFooter(Modifier.animateItem().padding(top = Space.md - ListItemDefaults.SegmentedGap))
            }
        }
    }
}

@Composable
private fun DetailHeader(record: AttendanceDetailRecord) {
    val title = record.courseName?.takeIf { it.isNotBlank() }
        ?: record.courseCode.takeIf { it.isNotBlank() }
        ?: "Class history"
    val code = record.courseCode.takeIf { it.isNotBlank() && it != title }
    SectionCard(
        Modifier
            .fillMaxWidth()
            // Glow when a refresh posts new classes into the history.
            .flashOnChange(
                listOf(record.presentCount, record.absentCount, record.odCount, record.otherCount, record.entries.size),
                AppTheme.shapes.extraLargeIncreased,
                AppTheme.tones.accentTone.base,
            )
            .testTag("attendance.detail.header"),
        shape = AppTheme.shapes.extraLargeIncreased,
    ) {
        Text(
            title,
            style = MaterialTheme.typography.titleMedium,
            fontWeight = FontWeight.SemiBold,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
        if (code != null) {
            Text(
                code,
                Modifier.padding(top = Space.xs),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        StatCells(
            detailCountCells(record),
            Modifier.padding(top = Space.sm).testTag("attendance.detail.counts"),
        )
    }
}

/**
 * One history entry as a connected row, not a standalone card:
 * outer corners 22dp, inner 6dp (the connected-card measurements),
 * SegmentedGap hairline between rows, padded 16dp x 12dp, date
 * titleSmall SemiBold over slot/type bodySmall muted, status chip
 * trailing. Entries stay individual LazyColumn items so a long
 * history still recycles.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun DetailEntryRow(entry: AttendanceDetailEntryRecord, index: Int, count: Int, modifier: Modifier = Modifier) {
    val design = AppTheme.design
    design.surface.Container(
        role = SurfaceRole.Card,
        modifier = modifier.fillMaxWidth().testTag("attendance.detail.entry"),
        shape = design.surface.containerShape(
            SurfaceRole.Card,
            connected(
                index,
                count,
                AppTheme.shapes.cornerRadius(22.dp),
                AppTheme.shapes.cornerRadius(6.dp),
                vertical = true,
            ),
        ),
        fill = AppTheme.colors.card,
        borderColor = null,
        onClick = null,
        padding = PaddingValues(horizontal = Space.lg, vertical = Space.md),
    ) {
        Row(
            Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(Space.md),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(Space.xs)) {
                // The date exactly as the record carries it (ISO
                // when parseable, raw ERP text otherwise); a blank
                // date is unknown, read as "–", never invented.
                Text(
                    entry.date.ifBlank { "–" },
                    style = MaterialTheme.typography.titleSmall,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                detailEntryMeta(entry)?.let { meta ->
                    Text(
                        meta,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            StatusChip(detailStatusLabel(entry), detailStatusTone(entry.status))
        }
    }
}

@Composable
private fun detailStatusTone(status: AttendanceDetailStatus): Tone {
    val tones = AppTheme.tones
    return when (status) {
        AttendanceDetailStatus.Present -> tones.success
        AttendanceDetailStatus.Absent -> tones.danger
        AttendanceDetailStatus.Od -> tones.accentTone
        AttendanceDetailStatus.Other -> neutralTone
    }
}

/**
 * The header counts, bridge figures as given: Present / Absent /
 * OD always (a printed zero is data), Other only when the ERP
 * printed a status it did not define — an always-present
 * "Other 0" box would claim a category the history never used.
 */
internal fun detailCountCells(record: AttendanceDetailRecord): List<SummaryCell> = buildList {
    add(SummaryCell("Present", record.presentCount.toString()))
    add(SummaryCell("Absent", record.absentCount.toString()))
    add(SummaryCell("OD", record.odCount.toString()))
    if (record.otherCount > 0u) {
        add(SummaryCell("Other", record.otherCount.toString()))
    }
}

/**
 * The chip word: the ERP's own status label verbatim where it
 * printed one (`PRESENT`, `LEAVE`, …), else the canonical word
 * for the classified status — never a guessed label for an
 * [AttendanceDetailStatus.Other] row beyond "Other" itself.
 */
internal fun detailStatusLabel(entry: AttendanceDetailEntryRecord): String =
    entry.label?.takeIf { it.isNotBlank() } ?: when (entry.status) {
        AttendanceDetailStatus.Present -> "Present"
        AttendanceDetailStatus.Absent -> "Absent"
        AttendanceDetailStatus.Od -> "OD"
        AttendanceDetailStatus.Other -> "Other"
    }

/** Slot · session type where printed; null when ERP printed neither. */
internal fun detailEntryMeta(entry: AttendanceDetailEntryRecord): String? =
    listOfNotNull(
        entry.slot?.takeIf { it.isNotBlank() },
        entry.sessionType?.takeIf { it.isNotBlank() },
    ).joinToString(" · ").takeIf { it.isNotEmpty() }
