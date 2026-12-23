package mitaoemate.features.studentdetail

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import com.composables.icons.lucide.FileText
import com.composables.icons.lucide.Lucide
import mitaoemate.observability.StateRegistry
import mitaoemate.ui.EmptyView
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.Space
import mitaoemate.ui.UpdatedFooter

/**
 * Student detail, the bridge record rendered as printed
 * ([StudentDetailRecord]): each ERP identity tab as a titled
 * section of label/value rows, in printed order, on the Profile
 * screen's section pattern (`ProfileScreen.kt`). [data] comes from
 * StudentDetailPage: the bridge record over the page watch for a
 * real account, the labelled demo bundle only on the explicit demo
 * account. Blank sections and blank fields draw no row — a field
 * the ERP did not print is absent, never invented — and a section
 * with a printed title but no printed fields still shows its title
 * with an honest no-fields row rather than vanishing.
 *
 * Privacy: this is the signed-in student's own identity record,
 * shown only on this screen. There is deliberately no share,
 * export, copy or PDF action here, and nothing but section/field
 * counts is reported to the state registry — never a title, label
 * or value.
 */
@Composable
internal fun StudentDetailScreen(data: StudentDetailRecord, isDemo: Boolean) {
    // Counts only: never a section title, field label or value.
    LaunchedEffect(data) {
        StateRegistry.report(
            "ui.student-detail",
            mapOf(
                "sections" to data.sections.size,
                "fields" to data.sections.sumOf { it.fields.size },
            ),
        )
    }
    val sections = data.sections.filter { section ->
        section.title.isNotBlank() ||
            section.fields.any { it.label.isNotBlank() || it.value.isNotBlank() }
    }
    Column(Modifier.fillMaxSize()) {
        if (isDemo) {
            DemoDataLabel(
                Modifier.padding(start = Space.sm, end = Space.sm, top = Space.xs, bottom = Space.xs),
            )
        }
        if (sections.isEmpty()) {
            EmptyView(
                Lucide.FileText,
                "No student detail yet",
                Modifier.testTag("student-detail.empty"),
                message = if (isDemo) {
                    "This is the demo account — a fictional student detail would appear here."
                } else {
                    "Your student detail from ERP will appear here once it syncs."
                },
            )
            return@Column
        }
        LazyColumn(
            Modifier.fillMaxSize().testTag("student-detail.list"),
            contentPadding = PaddingValues(
                start = Space.sm,
                end = Space.sm,
                top = Space.xs,
                bottom = LocalContentPadding.current.calculateBottomPadding() + Space.xl,
            ),
        ) {
            sections.forEachIndexed { index, section ->
                // Index included: two tabs can share a printed title,
                // and duplicate keys would make the sections clash.
                item("section.$index") {
                    if (section.title.isNotBlank()) {
                        SectionTitle(section.title)
                    }
                    val fields = section.fields.filter {
                        it.label.isNotBlank() || it.value.isNotBlank()
                    }
                    Segmented {
                        if (fields.isEmpty()) {
                            Segment {
                                Text(
                                    "No fields printed in ERP",
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                        }
                        fields.forEach { field ->
                            Segment {
                                if (field.label.isNotBlank()) {
                                    Text(
                                        field.label,
                                        style = MaterialTheme.typography.labelMedium,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                }
                                if (field.value.isNotBlank()) {
                                    Text(field.value, style = MaterialTheme.typography.bodyMedium)
                                }
                            }
                        }
                    }
                }
            }
            item("updated") { UpdatedFooter() }
        }
    }
}
