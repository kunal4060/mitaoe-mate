package mitaoemate.features.grades

import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.listSaver
import mitaoemate.core.PlanCourse

internal data class PlanRow(val id: Int, val credits: Double = 4.0, val grade: String = "A", val code: String = "", val name: String = "")

@Stable
internal class Planner {
    val rows = mutableStateListOf(PlanRow(1))
    private var nextId by mutableIntStateOf(2)
    var cgpa by mutableStateOf("")
    var completed by mutableStateOf("")
    var target by mutableStateOf<Double?>(null)
    var editBase by mutableStateOf(false)
    var semester by mutableStateOf<List<PlanCourse>>(emptyList())
    // The last values history prefilled, so a later history can
    // refresh a base the user has not edited (a first history
    // with a blank CGPA must not block the real one), while any
    // value the user typed is theirs and stays.
    var prefilledCgpa: String? = null
    var prefilledCompleted: String? = null
    var autoLoaded = false
    // Which semester [semester] was loaded for, so courses from the
    // previous pick are never offered as the current semester's after
    // the selection changes (or its fetch fails).
    var semesterFor: String? = null

    val untouched get() = rows.size == 1 && rows[0].code.isEmpty() && rows[0] == PlanRow(rows[0].id)

    fun add() {
        // Bounded: every row is a card, a planGpa input and saved-state
        // bytes; an unbounded Add tap-loop must not grow all three.
        if (rows.size >= MAX_ROWS) return
        if (nextId == Int.MAX_VALUE) {
            // Restored near the ceiling (or a very long session):
            // nextId++ would wrap negative and later resurrect a
            // duplicate row key. Renumber, keeping the plan.
            repeat(rows.size) { i -> rows[i] = rows[i].copy(id = i + 1) }
            nextId = rows.size + 1
        }
        rows += PlanRow(nextId++)
    }

    fun loadSemester() {
        if (semester.isEmpty()) return
        // A manual load counts as loaded too: with autoLoaded still
        // false, a later fetch (retry/selection) auto-loaded over a
        // plan the user had loaded by hand and then edited back to a
        // single default row.
        autoLoaded = true
        // Same ceiling as add(): a restore can leave nextId within
        // MAX_LOADED_ROWS of it, so a second load would wrap ids
        // negative. The rows are being replaced, so restart at 1.
        if (nextId > Int.MAX_VALUE - MAX_LOADED_ROWS) nextId = 1
        rows.clear()
        // Capped at what the saver restores: a drift timetable with
        // more courses than that loaded whole, then process death
        // rejected the bundle and the whole plan reset.
        semester.take(MAX_LOADED_ROWS).forEach {
            // A non-finite credit sum (ERP drift) would leave the row's
            // steppers dead and the plan unweighted; land it on the cap
            // the minus stepper can walk down from. Finite credits over
            // the cap stay as loaded. Negative credits are corrupt, not
            // a weight (the saver restore already lands them on the
            // stepper floor; loading must not resurrect a "-4 cr" row
            // the plan silently excludes until process death fixes it).
            val credits = when {
                !it.credits.isFinite() -> MAX_CREDITS
                it.credits < 0.0 -> 0.5
                else -> it.credits
            }
            // Truncated to what the saver keeps, so a drift-length
            // code/name does not change identity across process death
            // or bloat every picker semantics label on the row.
            rows += PlanRow(nextId++, credits, code = it.code.take(64), name = it.name.take(200))
        }
    }

    fun update(id: Int, change: (PlanRow) -> PlanRow) {
        val at = rows.indexOfFirst { it.id == id }
        if (at >= 0) rows[at] = change(rows[at])
    }

    companion object {
        const val MAX_ROWS = 60
        const val MAX_LOADED_ROWS = 500
        const val MAX_CREDITS = 30.0

        /**
         * Flat-string saver for process death. The fetched [semester]
         * courses are not saved (they refetch); everything the user
         * typed or picked is. Restore validates shape and numbers, so
         * a stale/corrupt bundle falls back to a fresh planner instead
         * of crashing or resurrecting duplicate row keys.
         */
        val saver = listSaver<Planner, String>(
            save = { p ->
                // Truncated to what restore keeps, so a drift-length
                // prefill or course name cannot bloat the bundle past
                // the saved-state limit and lose the whole plan.
                buildList {
                    add(p.cgpa.take(16)); add(p.completed.take(320)); add(p.target?.toString().orEmpty())
                    add(if (p.editBase) "1" else "0"); add(if (p.autoLoaded) "1" else "0")
                    add(p.nextId.toString())
                    add(if (p.prefilledCgpa == null) "0" else "1"); add(p.prefilledCgpa.orEmpty().take(16))
                    add(if (p.prefilledCompleted == null) "0" else "1"); add(p.prefilledCompleted.orEmpty().take(320))
                    add(p.rows.size.toString())
                    p.rows.forEach { r ->
                        add(r.id.toString()); add(r.credits.toString()); add(r.grade.take(4)); add(r.code.take(64)); add(r.name.take(200))
                    }
                }
            },
            restore = { saved ->
                runCatching {
                    require(saved.size >= 11)
                    val count = saved[10].toInt()
                    // Loaded semesters may exceed the Add cap; allow them back.
                    require(count in 1..MAX_LOADED_ROWS && saved.size == 11 + count * 5)
                    val planner = Planner()
                    planner.cgpa = saved[0].take(16)
                    // 320, not 16: a prefill saved by an older build
                    // can be a 309-digit drift total, and truncating
                    // it here silently reweights the projection.
                    planner.completed = saved[1].take(320)
                    planner.target = saved[2].toDoubleOrNull()?.takeIf { it.isFinite() }?.coerceIn(0.0, 10.0)
                    planner.editBase = saved[3] == "1"
                    planner.autoLoaded = saved[4] == "1"
                    planner.prefilledCgpa = if (saved[6] == "1") saved[7].take(16) else null
                    planner.prefilledCompleted = if (saved[8] == "1") saved[9].take(320) else null
                    planner.rows.clear()
                    repeat(count) { i ->
                        val at = 11 + i * 5
                        planner.rows += PlanRow(
                            id = saved[at].toInt(),
                            // Negative credits are corrupt, not a
                            // weight: the plan excludes them and the
                            // minus stepper is dead, so land on the
                            // stepper floor. An off-picker grade
                            // selects nothing and weighs nothing;
                            // fall back to the default row grade.
                            credits = saved[at + 1].toDouble().let { if (it.isFinite() && it >= 0.0) it else if (it.isFinite()) 0.5 else MAX_CREDITS },
                            grade = saved[at + 2].take(4).takeIf { it in setOf("S", "A", "B", "C", "D", "E", "F") } ?: "A",
                            code = saved[at + 3].take(64),
                            name = saved[at + 4].take(200),
                        )
                    }
                    require(planner.rows.map { it.id }.distinct().size == count)
                    val savedNext = saved[5].toInt()
                    val maxId = planner.rows.maxOf { it.id }
                    if (maxId >= Int.MAX_VALUE - MAX_LOADED_ROWS || savedNext >= Int.MAX_VALUE - MAX_LOADED_ROWS) {
                        // Ids at the Int ceiling: maxId + 1 wraps and
                        // the next Add resurrects a duplicate row key.
                        // Renumber, keeping the plan itself.
                        repeat(count) { i -> planner.rows[i] = planner.rows[i].copy(id = i + 1) }
                        planner.nextId = count + 1
                    } else {
                        planner.nextId = maxOf(savedNext, maxId + 1)
                    }
                    planner
                }.getOrElse { Planner() }
            },
        )
    }
}
