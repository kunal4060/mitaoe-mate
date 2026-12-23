package mitaoemate.features.studentdetail

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.*
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.*
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Space

@Composable
internal fun SectionTitle(text: String, modifier: Modifier = Modifier) = Text(
    text,
    modifier.padding(start = Space.lg, top = Space.md, bottom = Space.sm).semantics { heading() },
    style = MaterialTheme.typography.titleSmall,
    color = MaterialTheme.colorScheme.primary,
)

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun Segmented(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) = Column(
    modifier.fillMaxWidth().clip(MaterialTheme.shapes.extraLarge),
    verticalArrangement = Arrangement.spacedBy(ListItemDefaults.SegmentedGap),
    content = content,
)

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
internal val SegmentShape: Shape @Composable get() = ListItemDefaults.segmentedShapes(1, 3).shape

@Composable
internal fun Segment(modifier: Modifier = Modifier, color: Color = AppTheme.colors.card, content: @Composable ColumnScope.() -> Unit) = Column(
    modifier.fillMaxWidth().clip(SegmentShape).background(color).padding(horizontal = Space.lg, vertical = Space.md),
    content = content,
)
