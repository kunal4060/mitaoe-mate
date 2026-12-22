package mitaoemate.features.exams

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import mitaoemate.core.ExamGroup
import mitaoemate.core.ScheduledPaper
import mitaoemate.ui.AppTheme
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.SectionCard
import mitaoemate.ui.SectionHeader
import mitaoemate.ui.Space
import mitaoemate.ui.UpdatedFooter

@Composable
private fun joinedShape(above: Boolean, below: Boolean): Shape {
    val outer = AppTheme.shapes.cornerRadius(16.dp)
    val inner = AppTheme.shapes.cornerRadius(4.dp)
    val top = if (above) inner else outer
    val bottom = if (below) inner else outer
    return RoundedCornerShape(topStart = top, topEnd = top, bottomEnd = bottom, bottomStart = bottom)
}

private sealed interface Line {
    val key: String

    data class Header(val day: Int, val count: Int) : Line { override val key = "day.$day" }
    data class Gap(val day: Int, val days: Int) : Line { override val key = "gap.$day" }
    data class Paper(val paper: ScheduledPaper, val next: Boolean, val occurrence: Int = 0) : Line {
        // Occurrence keeps LazyColumn keys unique if ERP prints the same course twice
        // (e.g. regular + backlog rows sharing a key).
        override val key = "paper.$occurrence.${paper.key}"
    }
}

private fun lines(papers: List<ScheduledPaper>, today: Int, done: Set<ScheduledPaper>, showGaps: Boolean): List<Line> {
    // Chronological regardless of parser row order: "next" and within-day order are
    // by day, then start time (untimed last), then code for stability.
    val dated = papers.filter { it.day != null }
        .sortedWith(compareBy({ it.day }, { it.start ?: Int.MAX_VALUE }, { it.code }, { it.key }))
    // By index, not equality: two identical rows (regular + backlog)
    // must not both claim "Next". Occurrence below counts in dated
    // order, so it is the dated index.
    val nextIndex = dated.indexOfFirst { it !in done }
    val days = dated.mapNotNull { it.day }.distinct()
    val out = mutableListOf<Line>()
    var occurrence = 0
    days.forEachIndexed { i, day ->
        if (day >= today) {
            val prev = days.getOrNull(i - 1)
            // Long diff, capped for GapRow's Int: Int subtraction wraps for
            // corrupt extreme days (prev near MIN, day near MAX), which
            // dropped the gap row instead of showing it.
            val gap = if (prev != null) day.toLong() - prev.toLong() - 1 else 0L
            if (showGaps && prev != null && prev >= today && gap >= 1) {
                out += Line.Gap(day, gap.coerceAtMost(Int.MAX_VALUE.toLong()).toInt())
            }
            out += Line.Header(day, dated.count { it.day == day })
        }
        dated.filter { it.day == day }.forEach {
            out += Line.Paper(it, occurrence == nextIndex, occurrence)
            occurrence++
        }
    }
    return out
}

@Composable
internal fun ExamTimeline(
    group: ExamGroup,
    state: LazyListState,
    today: Int,
    minute: Int,
    done: Set<ScheduledPaper>,
    expanded: List<String>,
    showGaps: Boolean = true,
    onToggle: (ScheduledPaper, Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    val lines = remember(group.papers, today, done, showGaps) { lines(group.papers, today, done, showGaps) }
    val undated = remember(group.papers) {
        group.papers.filter { it.day == null }.sortedWith(compareBy({ it.code }, { it.name }, { it.key }))
    }
    LazyColumn(
        modifier.fillMaxSize(),
        state,
        contentPadding = PaddingValues(
            start = Space.sm,
            top = Space.xs,
            end = Space.sm,
            bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg,
        ),
    ) {
        val folded = lines.map {
            it is Line.Paper && it.paper in done &&
                "${group.name}/${it.occurrence}/${it.paper.key}" !in expanded
        }
        itemsIndexed(lines, key = { _, l -> l.key }) { i, line ->
            val joinedAbove = folded[i] && folded.getOrElse(i - 1) { false }
            val joinedBelow = folded[i] && folded.getOrElse(i + 1) { false }
            val item = Modifier.animateItem().padding(top = if (i == 0) 0.dp else if (joinedAbove) 2.dp else Space.sm)
            when (line) {
                is Line.Header -> DayHeader(line.day, today, line.count, item)
                is Line.Gap -> GapRow(line.days, item)
                is Line.Paper -> {
                    val paper = line.paper
                    val written = paper in done
                    ExamCard(
                        paper,
                        today,
                        minute,
                        written,
                        line.next,
                        open = !written || "${group.name}/${line.occurrence}/${paper.key}" in expanded,
                        onToggle = { onToggle(paper, line.occurrence) },
                        // Occurrence included, like the LazyColumn key and
                        // CourseLine's tag: a duplicated course row (regular
                        // + backlog sharing a key) otherwise carries the
                        // same test tag twice.
                        item.testTag("exams.paper.${group.name.tagKey()}.${line.occurrence}.${paper.key}"),
                        shape = joinedShape(joinedAbove, joinedBelow),
                    )
                }
            }
        }
        if (group.papers.isEmpty()) {
            item("empty") {
                Text(
                    "No papers in this schedule yet.",
                    Modifier.fillMaxWidth().padding(vertical = Space.lg).testTag("exams.group_empty"),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    textAlign = androidx.compose.ui.text.style.TextAlign.Center,
                )
            }
        }
        if (undated.isNotEmpty()) {
            item("undated") {
                Column(Modifier.animateItem().padding(top = Space.sm).testTag("exams.undated")) {
                    SectionHeader("Date not announced", trailing = { Text("${undated.size} ${if (undated.size == 1) "course" else "courses"}") })
                    SectionCard {
                        undated.forEachIndexed { i, paper ->
                            if (i > 0) HorizontalDivider(Modifier.padding(vertical = Space.md), color = MaterialTheme.colorScheme.outlineVariant)
                            CourseLine(paper, occurrence = i)
                        }
                    }
                }
            }
        }
        item("updated") {
            Spacer(Modifier.height(Space.xs + Space.sm))
            UpdatedFooter()
        }
    }
}
