package mitaoemate

import androidx.annotation.RequiresApi
import androidx.appfunctions.AppFunctionDeclaration
import androidx.appfunctions.AppFunctionInvalidArgumentException
import androidx.appfunctions.AppFunctionPermissionRequiredException
import androidx.appfunctions.AppFunctionService
import androidx.appfunctions.AppFunctionServiceEntryPoint
import androidx.compose.runtime.*
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Sparkles
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import mitaoemate.core.AssistantAsk
import mitaoemate.core.SettingChange
import mitaoemate.data.AppCore
import mitaoemate.data.AppScope
import mitaoemate.data.Settings
import mitaoemate.observability.Log
import mitaoemate.observability.flow
import mitaoemate.observability.logAction
import mitaoemate.ui.GroupItem
import mitaoemate.ui.ItemSwitch
import mitaoemate.ui.ListGroup
import mitaoemate.ui.rememberHaptics

/**
 * App functions for Android's assistant (Android 16+, AppFunctions): the timetable, attendance,
 * exams, marks, grades and academic calendar the app has saved, read only and
 * never from the network, as JSON built by Rust (`rust/vmate-core/src/assistant.rs`). Dates are
 * YYYY-MM-DD and times HH:MM (24-hour), India time (IST). Off until the student turns on
 * Settings → Assistant. The compiler generates `MitaoemateFunctions` (the service in the manifest)
 * and `assets/mitaoemate_functions.xml`. Flows `assistant.*`.
 */
@RequiresApi(36)
@AppFunctionServiceEntryPoint(serviceName = "MitaoemateFunctions", appFunctionXmlFileName = "mitaoemate_functions")
abstract class AssistantFunctions : AppFunctionService() {
    /**
     * The student's class that is on now, or else their next one in the coming week, from their
     * MITAOE timetable, as JSON: {course, code (like "SWE3004"), date, start, end, room (like
     * "214 CB"; empty when ERP gives none), faculty, lab (true for a lab session)}; null when there is none.
     */
    @AppFunctionDeclaration(isDescribedByKDoc = true)
    suspend fun getNextClass(): String = read("next_class", AssistantAsk.NextClass)

    /**
     * The student's classes on one day of their MITAOE timetable, in start order, as a JSON array
     * of classes shaped as in getNextClass. Empty on a holiday or a day without classes.
     *
     * @param daysFromToday 0 for today, 1 for tomorrow, up to 7.
     */
    @AppFunctionDeclaration(isDescribedByKDoc = true)
    suspend fun getClasses(daysFromToday: Int): String {
        if (daysFromToday !in 0..7) throw AppFunctionInvalidArgumentException("daysFromToday must be from 0 to 7")
        return read("classes", AssistantAsk.Classes(daysFromToday))
    }

    /**
     * The student's attendance in every course of the current semester, as ERP last showed it,
     * as a JSON array of {course, code, lab (theory and lab are counted apart), attended (classes
     * attended), total (classes held), percent (as ERP shows it; null when no class is held yet
     * or ERP shows none; below 75 the student can be debarred from the next exam)}.
     */
    @AppFunctionDeclaration(isDescribedByKDoc = true)
    suspend fun getAttendance(): String = read("attendance", AssistantAsk.Attendance)

    /**
     * Per course, how many classes the student can still miss, or must attend, to finish at 75%
     * attendance when it is next checked: before the next exam (below 75% then debars them from it),
     * else at the semester's end. A JSON array of {course (empty when the saved attendance doesn't
     * list it), code, lab, until (the exam checked for, like "CAT-II" or "FAT"; empty for the
     * semester's end), untilDate (the day counting stops before), attended and held (as ERP's
     * percentage counts them), upcoming (classes still to come before untilDate), unposted (held
     * but not posted on ERP yet), canMiss (of the upcoming and unposted, how many can be missed and
     * still finish at 75%; null when skip advice is off in settings), mustAttend (how many must be attended; null when even all is not
     * enough), bestPercent (if every remaining class is attended), advice (like "Can skip 3",
     * "Attend 2 labs" or "Don't skip"; empty when unknown), debarred (ERP debarred the student in
     * this course)}. Empty when the app has no academic calendar saved.
     */
    @AppFunctionDeclaration(isDescribedByKDoc = true)
    suspend fun getAttendancePlan(): String = read("attendance_plan", AssistantAsk.AttendancePlan)

    /**
     * The student's exam papers this semester that are still to come (or not dated yet), soonest
     * first, as a JSON array of {exam (like "CAT-I", "CAT-II" or "FAT"), course, code, lab, date
     * (null until ERP dates it), start, end, reporting (when to report at the venue; each null
     * when not given), session ("FN" forenoon or "AN" afternoon; empty when not given), venue
     * (like "AB1-204"), seat (like "R6 · C6"; both empty until ERP gives them)}. Empty when none are scheduled.
     *
     * @param includePast Also the papers already over in the exam that is on now or next.
     */
    @AppFunctionDeclaration(isDescribedByKDoc = true)
    suspend fun getExams(includePast: Boolean): String = read("exams", AssistantAsk.Exams(includePast))

    /**
     * The student's marks this semester per course, as a JSON array of {course, code, lab (lab or
     * project part), weighted (weighted marks scored so far, out of maxWeighted), maxWeighted (the
     * weightage assessed so far, out of the course's 100), percent (weighted as a share of
     * maxWeighted; null before anything is assessed), assessments: [{title (like "CAT-I" or
     * "Quiz-1"), scored (null until posted), max, weightage (out of the course's 100; null when ERP
     * gives none), weighted (what it adds to the course's total; null until posted), status (like
     * "Present" or "Absent")}] in ERP's order}.
     */
    @AppFunctionDeclaration(isDescribedByKDoc = true)
    suspend fun getMarks(): String = read("marks", AssistantAsk.Marks)

    /**
     * The student's grade history as JSON: {cgpa (out of 10, like "9.12"), creditsEarned,
     * creditsRegistered, semesters: [{session (like "Jan 2025", or "Other"), gpa (credit-weighted,
     * out of 10; null without graded courses), courses: [{code, title, credits (null when ERP
     * gives none), grade (S, A, B, C, D, E or F, grade points 10 to 5 and F 0, or P/N for pass/fail
     * courses)}]}] in ERP's order}; null when the app has no grade history saved.
     */
    @AppFunctionDeclaration(isDescribedByKDoc = true)
    suspend fun getGrades(): String = read("grades", AssistantAsk.Grades)

    /**
     * The days MITAOE's academic calendar lists (holidays, exams, Lab FATs, days without classes,
     * class days), in date order, as a JSON array of {date, mark ("exam" (no classes), "lab_fat"
     * (lab exams in that day's lab slots, theory as usual), "holiday", "no_classes", "special" or
     * "classes"), title (like "Deepavali", "CAT-II" or "No instructional day")}. A day it doesn't
     * list follows the usual timetable (Sundays are off). Empty when the app has no calendar saved.
     *
     * @param fromDaysFromToday The first day: 0 for today, negative for past days, from -180 to 180.
     * @param days How many days, from 1 to 120.
     */
    @AppFunctionDeclaration(isDescribedByKDoc = true)
    suspend fun getAcademicCalendar(fromDaysFromToday: Int, days: Int): String {
        if (fromDaysFromToday !in -180..180) throw AppFunctionInvalidArgumentException("fromDaysFromToday must be from -180 to 180")
        if (days !in 1..120) throw AppFunctionInvalidArgumentException("days must be from 1 to 120")
        return read("calendar", AssistantAsk.Calendar(fromDaysFromToday, days))
    }

    private suspend fun read(name: String, ask: AssistantAsk): String = read(name) { ask }

    /** Rust's answer to [ask] (none: "null") from the app's cache, off the main thread; refused while the setting is off. */
    private suspend fun read(name: String, ask: suspend () -> AssistantAsk?): String = flow("assistant.$name") { f ->
        // ensureLoaded, not the synchronous load(): load blocks on the gate's init
        // lock with no bound when a detached load is already in flight (a hung
        // initializer then hangs the assistant call forever), and rethrows a
        // poisoned load's Error raw. ensureLoaded is bounded by the gate's 15 s;
        // a failure is a plain error to the assistant, never a permission refusal
        // (the setting's real value is unknown) and never the default-off guess.
        try {
            Settings.ensureLoaded(applicationContext)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Throwable) {
            Log.warn("assistant", "settings unavailable: ${e::class.simpleName}", f)
            error("MITAOE Mate settings unavailable")
        }
        if (!Settings.current.assistant) {
            Log.info("assistant", "refused: off", f)
            throw AppFunctionPermissionRequiredException("Turn on Assistant in MITAOE Mate settings first.")
        }
        AppCore.start(applicationContext)
        withContext(Dispatchers.IO) {
            val question = ask() ?: return@withContext "null"
            val core = AppCore.await()
            // Re-check after the boot wait, and again before answering: the
            // student may turn Assistant off while the core starts or Rust
            // reads, and the check above alone would still hand their data
            // to the assistant after they revoked it.
            if (!Settings.current.assistant) {
                Log.info("assistant", "refused: turned off", f)
                throw AppFunctionPermissionRequiredException("Turn on Assistant in MITAOE Mate settings first.")
            }
            val answer = core.assistant(f, question)
            if (!Settings.current.assistant) {
                Log.info("assistant", "refused: turned off", f)
                throw AppFunctionPermissionRequiredException("Turn on Assistant in MITAOE Mate settings first.")
            }
            answer
        }.also { Log.info("assistant", name, f) }
    }
}

/** Settings → Assistant (Android 16+ only): lets Android's assistant read the saved classes, attendance, exams, marks, grades and calendar; off by default. */
@Composable
fun AssistantSetting() {
    if (android.os.Build.VERSION.SDK_INT < 36) return
    val haptics = rememberHaptics()
    // Pending tap shown at once (CalendarSync's pattern): the write is async,
    // so without it a quick second tap read the pre-toggle value and repeated
    // the first tap instead of toggling back — for a consent switch, that
    // could leave Assistant on after the student tapped it off. Cleared when
    // the saved value catches up, or at once if the write fails / already
    // holds the target (saved then never changes to clear it).
    var pending by remember { mutableStateOf<Boolean?>(null) }
    val saved = Settings.current.assistant
    LaunchedEffect(saved) { if (pending == saved) pending = null }
    val onNow = pending ?: saved
    val set = { on: Boolean ->
        haptics.toggle(on)
        pending = on
        AppScope.launch {
            if (!Settings.apply(SettingChange.Assistant(on))) {
                if (pending == on) pending = null
                Log.warn("assistant", "toggle write failed: setting unchanged")
                return@launch
            }
            if (pending == on && Settings.current.assistant == on) pending = null
            AppScope.logAction("settings.assistant", "ui.settings", "assistant ${if (on) "on" else "off"}")
        }
    }
    ListGroup("Assistant", footer = "Uses only data saved on your phone and can't change anything on ERP. Works with supported assistants like Gemini.") {
        GroupItem(
            "Answer from my timetable",
            "settings.assistant",
            Lucide.Sparkles,
            "Gemini can ask for your classes, attendance, exams, marks, grades and calendar",
            onClick = { set(!onNow) },
            trailing = { ItemSwitch(onNow, { set(it) }) },
            on = onNow,
        )
    }
}
