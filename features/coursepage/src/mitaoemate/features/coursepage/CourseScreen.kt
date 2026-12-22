package mitaoemate.features.coursepage

import androidx.compose.animation.*
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.*
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.BookOpen
import com.composables.icons.lucide.Download
import com.composables.icons.lucide.FileText
import com.composables.icons.lucide.FolderArchive
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Sheet
import kotlinx.coroutines.launch
import mitaoemate.core.Core
import mitaoemate.core.CoursePlan
import mitaoemate.core.CourseView
import mitaoemate.core.Lecture
import mitaoemate.core.FileLink
import mitaoemate.core.PageId
import mitaoemate.data.AppStore
import mitaoemate.data.PageState
import mitaoemate.data.SemesterChoice
import mitaoemate.data.Settings
import mitaoemate.data.demo
import mitaoemate.data.istDay
import mitaoemate.data.rememberPage
import mitaoemate.observability.StateRegistry
import mitaoemate.observability.logAction
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Button
import mitaoemate.ui.ButtonVariant
import mitaoemate.ui.ConnectedChoice
import mitaoemate.ui.EmptyView
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.LocalOpenDetail
import mitaoemate.ui.PageScaffold
import mitaoemate.ui.SectionHeader
import mitaoemate.ui.SkeletonList
import mitaoemate.ui.Space
import mitaoemate.ui.UpdatedFooter
import mitaoemate.ui.rememberNow
import mitaoemate.ui.tappable

private const val UPCOMING_SHOWN = 3

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun CourseScreen(courseId: String) {
    var picked by rememberSaveable(courseId, SemesterChoice.selected) { mutableStateOf<String?>(null) }
    val insights = Settings.current.calculatedInsights
    val page = rememberPage<CourseView>(
        PageId.CoursePageCourse(courseId = courseId, classId = picked, insights = insights),
    )
    var sheet by remember { mutableStateOf(false) }
    // A refresh that empties the sections uncomposes the sheet but left this
    // true, so the sheet reopened by itself when sections came back.
    val sectionsGone = (page.state as? PageState.Ready)?.data?.sections?.isEmpty() == true
    LaunchedEffect(sectionsGone) { if (sectionsGone) sheet = false }
    val scope = rememberCoroutineScope()
    val pick: (String, String) -> Unit = { classId, by ->
        picked = classId
        sheet = false
        scope.logAction("coursepage.section", "ui.coursepage", "section picked ($by)", mapOf("by" to by))
    }
    PageScaffold(
        page.state,
        { page.refresh("pull") },
        isEmpty = { it.sections.isEmpty() },
        // Empty replaces the content (and its demo label), so the empty state
        // carries the label itself: on the demo account "no sections" is not
        // an ERP fact (as in AttendanceScreen's empty state).
        empty = {
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                DemoDataLabel(Modifier.padding(start = Space.sm, end = Space.sm, top = Space.xs, bottom = Space.xs))
                EmptyView(Lucide.BookOpen, "No sections listed", Modifier.testTag("coursepage.course.empty"))
            }
        },
        loading = { SkeletonList(Modifier.padding(Space.md), count = 6, height = 80.dp) },
    ) { view ->
        val plan = view.plan
        if (view.selected == null || plan == null) SectionPicker(view) { pick(it, "list") }
        else Plan(view, plan, onSwitch = { sheet = true })
        if (sheet) SectionSheet(view.sections, view.selected, onPick = { if (it == view.selected) sheet = false else pick(it, "sheet") }, onDismiss = { sheet = false })
    }
}

@Composable
private fun SectionPicker(view: CourseView, onPick: (String) -> Unit) {
    LaunchedEffect(view) { StateRegistry.report("ui.coursepage.course", mapOf("code" to view.course.code, "sections" to view.sections.size, "selected" to view.selected)) }
    val rowKeys = remember(view.sections) { sectionRowKeys(view.sections) }
    // Once, not per row inside itemsIndexed (that was O(n^2) on every recomposition, as in SectionSheet).
    val selectedIndex = remember(view.sections, view.selected) { view.sections.indexOfFirst { it.classId == view.selected } }
    LazyColumn(
        Modifier.fillMaxSize().testTag("coursepage.sections"),
        contentPadding = PaddingValues(start = Space.sm, top = Space.sm, end = Space.sm, bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg),
        verticalArrangement = Arrangement.spacedBy(Space.sm),
    ) {
        if (AppStore.view.account.demo) item("demo_label") { DemoDataLabel() } // empty item would still take its spacedBy gap
        item("title") { CourseTitle(view.course, large = true) }
        item("header") { SectionHeader("Sections", trailing = { Text("${view.sections.size}") }) }
        itemsIndexed(view.sections, key = { i, _ -> rowKeys[i] }) { i, section ->
            // First row with the selected id only, as in SectionSheet/ClassHeader:
            // a drifted duplicate class id must not also render as selected.
            SectionRow(section, selected = i == selectedIndex, onPress = { onPick(section.classId) }, Modifier.animateItem())
        }
        item("updated") { UpdatedFooter() }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Plan(view: CourseView, plan: CoursePlan, onSwitch: () -> Unit) {
    val opener = LocalOpenDetail.current
    val openFile = rememberCourseFileOpener(opener)
    val scope = rememberCoroutineScope()
    val now by rememberNow()
    // Lecture days are ERP (IST) civil dates, so "today" is the IST epoch day — not the
    // phone-local day, which is off by one near midnight on a phone set to another zone.
    val today = istDay(now)
    // Keyed by course too: a blank (or reused) class id alone carried the
    // filter/expansion into another course's plan.
    var withMaterialOnly by rememberSaveable(view.course.id, plan.classId, SemesterChoice.selected) { mutableStateOf(false) }
    var showAll by rememberSaveable(view.course.id, plan.classId, SemesterChoice.selected) { mutableStateOf(false) }
    var busy by remember { mutableStateOf(setOf<String>()) }
    // Busy keys are section-scoped: switching section mid-download must neither spin the
    // new section's same-named tile nor let the old download clear the new one's flag.
    // The class id is length-prefixed (scopedBusyKey): a plain "$classId:" prefix would
    // also match a section whose id extends this one past a colon ("A" vs "A:material").
    // Course-scoped as well as section-scoped: a blank class id (a plan can
    // carry one) is shared by every such course, so class id alone let one
    // course's download spin/block another's tile — and the Docs id below
    // collided the same way, replacing the other course's kept file.
    val sectionKey = scopedBusyKey(view.course.id, plan.classId)
    val busyHere = busyKeysHere(busy, sectionKey)
    // Material busy keys carry their own namespace (materialBusyKey): a material
    // whose ERP path is literally "syllabus"/"plan"/"general"/"all" must neither
    // spin that file tile nor block its download (and vice versa).
    val busyMaterials = busyMaterialPaths(busyHere)
    // The busy key and the Docs id are separate: a kept file is reused by id, so
    // the id must name the file itself (the syllabus by its path, a material by
    // its path under its own namespace), not just the tile — a fixed "syllabus"
    // id kept serving the first copy after ERP replaced the syllabus, and a
    // material whose path happened to equal a tile key shared that tile's doc.
    val download: (key: String, docId: String, kind: String, keep: Boolean, fetch: suspend (Core, String) -> FileLink) -> Unit = { key, docId, kind, keep, fetch ->
        val scoped = scopedBusyKey(sectionKey, key)
        if (scoped !in busy) {
            busy = busy + scoped
            scope.launch {
                try {
                    openFile(scopedBusyKey(sectionKey, docId), kind, keep, fetch)
                } finally {
                    busy = busy - scoped
                }
            }
        }
    }
    val insights = Settings.current.calculatedInsights
    // Remembered: the minute tick (rememberNow) and every busy flip recompose
    // Plan, and re-filtering/re-sorting the whole plan each time is waste.
    val lectures = remember(plan, withMaterialOnly) {
        plan.lectures.filter { !withMaterialOnly || it.materials.any { m -> m.path.isNotBlank() } }
    }
    // An undated lecture (ERP gave no parseable date) is neither covered nor planned:
    // it gets its own group below instead of inflating "Covered". Dated groups are
    // sorted by day (stable, so VTOP's order holds within a day) so NEXT is the
    // earliest upcoming lecture even if the plan lists a rescheduled one first.
    val upcoming = remember(lectures, today, insights) {
        if (insights) lectures.filter { (it.day ?: Int.MIN_VALUE) >= today }.sortedBy { it.day ?: Int.MAX_VALUE } else emptyList()
    }
    val covered = remember(lectures, today, insights) {
        if (insights) lectures.filter { (it.day ?: Int.MAX_VALUE) < today }.sortedByDescending { it.day ?: Int.MIN_VALUE } else emptyList()
    }
    val undated = remember(lectures, insights) {
        if (insights) lectures.filter { it.day == null } else emptyList()
    }
    // An expansion left true while the toggle was gone (filter narrowed the
    // list) re-expanded by itself when the list grew back.
    LaunchedEffect(upcoming.size) { if (upcoming.size <= UPCOMING_SHOWN) showAll = false }
    val next = upcoming.firstOrNull()
    val withMaterial = plan.lectures.count { it.materials.any { m -> m.path.isNotBlank() } }
    LaunchedEffect(view, withMaterialOnly, showAll, today) {
        StateRegistry.report(
            "ui.coursepage.course",
            mapOf(
                "code" to view.course.code,
                "part" to view.course.label,
                "sections" to view.sections.size,
                "mine" to (view.sections.firstOrNull { it.classId == view.selected }?.mine == true),
                "lectures" to plan.lectures.size,
                "withMaterial" to withMaterial,
                "upcoming" to upcoming.size,
                "covered" to covered.size,
                "undated" to undated.size,
                "filter" to if (withMaterialOnly) "material" else "all",
                "showAll" to showAll,
                "files" to listOf("syllabus" to plan.syllabusPath.isNotBlank(), "plan" to plan.hasCoursePlan, "general" to plan.generalMaterialsPath.isNotBlank(), "all" to plan.allMaterialsPath.isNotBlank())
                    .filter { it.second }.map { it.first },
            ),
        )
    }
    val list = rememberLazyListState()
    LazyColumn(
        Modifier.fillMaxSize().testTag("coursepage.plan"),
        list,
        contentPadding = PaddingValues(start = Space.sm, top = Space.sm, end = Space.sm, bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg),
        verticalArrangement = Arrangement.spacedBy(Space.sm),
    ) {
        if (AppStore.view.account.demo) item("demo_label") { DemoDataLabel() } // empty item would still take its spacedBy gap
        item("header") {
            ClassHeader(view, today, onSwitch = onSwitch.takeIf { view.sections.size > 1 })
        }
        val files = buildList {
            if (plan.syllabusPath.isNotBlank()) add(FileAction("syllabus", Lucide.FileText, "Syllabus", true, "syllabus:${plan.syllabusPath}") { c, f -> c.courseFileLink(f, plan.syllabusPath) })
            if (plan.hasCoursePlan) add(FileAction("plan", Lucide.Sheet, "Course plan", false, "plan") { c, f -> c.coursePlanLink(f, plan.classId) })
            if (plan.generalMaterialsPath.isNotBlank()) add(FileAction("general", Lucide.FolderArchive, "General material", false, "general") { c, f -> c.courseFileLink(f, plan.generalMaterialsPath) })
            if (plan.allMaterialsPath.isNotBlank()) add(FileAction("all", Lucide.Download, "All material (zip)", false, "all") { c, f -> c.courseFileLink(f, plan.allMaterialsPath) })
        }
        if (files.isNotEmpty()) item("files") {
            val motion = MaterialTheme.motionScheme
            val accent = AppTheme.tones.accentTone
            Column(
                Modifier.fillMaxWidth().padding(top = Space.xs).clip(AppTheme.shapes.extraLarge).testTag("coursepage.files"),
                verticalArrangement = Arrangement.spacedBy(ListItemDefaults.SegmentedGap),
            ) {
                files.chunked(2).forEach { row ->
                    Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(ListItemDefaults.SegmentedGap)) {
                        row.forEach { file ->
                            Row(
                                Modifier.weight(1f).fillMaxHeight().heightIn(min = 60.dp)
                                    .background(AppTheme.colors.card, ListItemDefaults.segmentedShapes(1, 3).shape)
                                    .tappable({ download(file.key, file.docId, file.key, file.keep, file.fetch) }, if (file.key in busyHere) "${file.label}, downloading" else file.label, Role.Button, haptic = true)
                                    .testTag("coursepage.file.${file.key}")
                                    .padding(horizontal = 14.dp, vertical = Space.md),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Box(Modifier.size(36.dp).background(accent.subtle, AppTheme.shapes.medium), Alignment.Center) {
                                    AnimatedContent(file.key in busyHere, transitionSpec = { (fadeIn(motion.fastEffectsSpec()) + scaleIn(motion.fastSpatialSpec())) togetherWith fadeOut(motion.fastEffectsSpec()) }, label = "file-tile") { loading ->
                                        if (loading) LoadingIndicator(Modifier.size(20.dp))
                                        else Icon(file.icon, null, Modifier.size(18.dp), tint = accent.base)
                                    }
                                }
                                Text(
                                    file.label,
                                    Modifier.padding(start = 10.dp),
                                    style = MaterialTheme.typography.labelLarge,
                                    maxLines = 2,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                        }
                    }
                }
            }
        }
        item("filter") {
            ConnectedChoice(
                listOf(false, true),
                withMaterialOnly,
                onSelect = { only ->
                    withMaterialOnly = only
                    val filter = if (only) "material" else "all"
                    scope.logAction("coursepage.filter", "ui.coursepage", "filter $filter", mapOf("filter" to filter))
                },
                tag = "coursepage.filter",
                key = { if (it) "material" else "all" },
                label = { if (it) "With material ($withMaterial)" else "All lectures (${plan.lectures.size})" },
                modifier = Modifier.padding(top = Space.sm),
            )
        }
        if (lectures.isEmpty()) item("empty") {
            EmptyView(
                Lucide.BookOpen,
                if (withMaterialOnly && plan.lectures.isNotEmpty()) "No lectures with material yet" else "Nothing here yet",
                Modifier.fillMaxWidth().testTag("coursepage.lectures.empty"),
            )
        }
        val onMaterial: (String) -> Unit = { path -> download(materialBusyKey(path), "material:$path", "material", true) { c, f -> c.courseFileLink(f, path) } }
        if (!insights && lectures.isNotEmpty()) {
            item("lectures.header") { SectionHeader("Lectures", Modifier.animateItem(), trailing = { Text("${lectures.size}") }) }
            item("lectures") { JoinedBlock(Modifier.animateItem()) { lectures.forEach { LectureItem(it, null, today, planned = false, busyMaterials, onMaterial) } } }
        }
        if (upcoming.isNotEmpty()) {
            item("upcoming.header") { SectionHeader("Coming up", Modifier.animateItem(), trailing = { Text("${upcoming.size} planned") }) }
            next?.let { item("upcoming.next") { LectureItem(it, next, today, planned = true, busyMaterials, onMaterial, AppTheme.shapes.extraLarge, Modifier.animateItem()) } }
            if (upcoming.size > 1) item("upcoming.rest") {
                JoinedBlock(Modifier.animateItem()) {
                    upcoming.take(UPCOMING_SHOWN).drop(1).forEach { LectureItem(it, next, today, planned = true, busyMaterials, onMaterial) }
                    if (upcoming.size > UPCOMING_SHOWN) {
                        AnimatedVisibility(showAll, enter = expandVertically(MaterialTheme.motionScheme.defaultSpatialSpec()) + fadeIn(), exit = shrinkVertically(MaterialTheme.motionScheme.fastSpatialSpec()) + fadeOut()) {
                            JoinedBlock(clip = false) {
                                upcoming.drop(UPCOMING_SHOWN).forEach { LectureItem(it, next, today, planned = true, busyMaterials, onMaterial) }
                            }
                        }
                    }
                }
            }
            if (upcoming.size > UPCOMING_SHOWN) item("upcoming.toggle") {
                Button(
                    {
                        showAll = !showAll
                        scope.logAction("coursepage.planned", "ui.coursepage", if (showAll) "show all planned" else "show fewer planned")
                    },
                    Modifier.fillMaxWidth().animateItem().testTag("coursepage.upcoming.toggle"),
                    variant = ButtonVariant.Ghost,
                ) { Text(if (showAll) "Show fewer" else "Show all ${upcoming.size} planned") }
            }
        }
        if (covered.isNotEmpty()) {
            item("covered.header") { SectionHeader("Covered", Modifier.animateItem(), trailing = { Text("${covered.size}") }) }
            item("covered") { JoinedBlock(Modifier.animateItem()) { covered.forEach { LectureItem(it, next, today, planned = false, busyMaterials, onMaterial) } } }
        }
        if (undated.isNotEmpty()) {
            item("undated.header") { SectionHeader("No date given", Modifier.animateItem(), trailing = { Text("${undated.size}") }) }
            item("undated") { JoinedBlock(Modifier.animateItem()) { undated.forEach { LectureItem(it, next, today, planned = false, busyMaterials, onMaterial) } } }
        }
        item("updated") { UpdatedFooter() }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun LectureItem(
    lecture: Lecture,
    next: Lecture?,
    today: Int,
    planned: Boolean,
    busy: Set<String>,
    onMaterial: (String) -> Unit,
    shape: Shape = ListItemDefaults.segmentedShapes(1, 3).shape,
    modifier: Modifier = Modifier,
) = LectureCard(lecture, today, planned, lecture === next, busy, onMaterial, shape, modifier.testTag("coursepage.lecture.${lecture.serial}"))

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun JoinedBlock(modifier: Modifier = Modifier, clip: Boolean = true, content: @Composable () -> Unit) = Column(
    modifier.fillMaxWidth().then(if (clip) Modifier.clip(AppTheme.shapes.extraLarge) else Modifier),
    verticalArrangement = Arrangement.spacedBy(ListItemDefaults.SegmentedGap),
) { content() }

private class FileAction(
    val key: String,
    val icon: ImageVector,
    val label: String,
    val keep: Boolean,
    val docId: String,
    val fetch: suspend (Core, String) -> FileLink,
)

/** Section-scoped busy key; the length prefix makes the class-id boundary unambiguous. */
internal fun scopedBusyKey(classId: String, key: String): String = "${classId.length}:$classId:$key"

/** This section's busy keys, decoded from the section-scoped set. */
internal fun busyKeysHere(busy: Set<String>, classId: String): Set<String> {
    val prefix = "${classId.length}:$classId:"
    return busy.filter { it.startsWith(prefix) }.map { it.removePrefix(prefix) }.toSet()
}

/** Busy key for a lecture material, namespaced away from the fixed file-tile keys. */
internal fun materialBusyKey(path: String): String = "material:$path"

/** The material paths currently downloading, decoded from this section's busy keys. */
internal fun busyMaterialPaths(busyHere: Set<String>): Set<String> =
    busyHere.mapNotNull { it.removePrefix("material:").takeIf { path -> path != it } }.toSet()
