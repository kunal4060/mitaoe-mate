package mitaoemate.features.admitcard

/** One Exam TT row as ERP prints it: Date, Slot, CCode, Course, Sem, Reg/Backlog. */
data class AdmitPaper(
    val date: String,
    val slot: String,
    val code: String,
    val course: String,
    val backlog: Boolean = false,
)

/**
 * Admit card summary mirroring printed fields only (docs/SCREENS.md, "Admit card") — never a
 * fabricated hall ticket. [identifier] carries ERP's own label once synced; the label is
 * unverified (PRN vs roll number), so the mock says "Student ID".
 */
data class AdmitCardData(
    val studentName: String,
    val identifier: String,
    val programme: String,
    val semester: String,
    val academicYear: String,
    val seatNumber: String,
    val registrationStatus: String,
    val papers: List<AdmitPaper>,
    /** True only for the fictional demo card; never shown to a non-demo account. */
    val isDemo: Boolean = false,
)

/**
 * Demo gate: the fictional card renders only on the demo account. A real account
 * gets its real ERP card (none until sync lands), never a mock card presented as
 * its own — labelled or not.
 */
internal fun AdmitCardData?.visibleAdmitCard(demoAccount: Boolean): AdmitCardData? =
    if (demoAccount || this?.isDemo != true) this else null

/** Semantic tone for the ERP-printed [AdmitCardData.registrationStatus]. */
internal enum class RegistrationTone { Success, Warning, Danger, Neutral }

/**
 * Classifies the free-text ERP status so the chip never claims success for a
 * pending or failed registration. Negations are checked before the positive
 * match ("NOT REGISTERED" contains "REGISTERED", "NOT APPROVED" contains
 * "APPROVED"); anything unrecognised — including blank — stays
 * [RegistrationTone.Neutral] rather than guessing.
 */
internal fun registrationTone(status: String): RegistrationTone {
    // Every separator spelling normalises to a space, so "NOT/REGISTERED"
    // and "NOT.REGISTERED" negate exactly like "NOT-REGISTERED". Matching
    // is per word/phrase, never substring: a substring scan reads
    // "DEREGISTERED" and "NONCONFIRMED" as success because they contain
    // "REGISTERED"/"CONFIRMED" — a deregistered student would get a
    // green chip. Negations are checked before the positive match;
    // anything unrecognised — including blank — stays Neutral.
    val words = status.uppercase().replace(Regex("[^A-Z0-9]+"), " ")
        .trim().split(" ").filter { it.isNotEmpty() }
    val padded = " " + words.joinToString(" ") + " "
    fun phrase(vararg phrases: String) = phrases.any { " $it " in padded }
    fun word(vararg tokens: String) = words.any { it in tokens }
    // A bare NOT anywhere before the success word negates it, however
    // many words intervene ("NOT FULLY REGISTERED", "FEES NOT PAID,
    // REGISTERED" must not render green); a NOT after it ("REGISTERED,
    // NOT BACKLOG") does not.
    val successIndex = words.indexOfFirst { it in setOf("REGISTERED", "CONFIRMED", "APPROVED") }
    // NEVER negates at any distance too: "NEVER BEEN REGISTERED" has no
    // adjacent "NEVER REGISTERED" phrase but must not render green.
    val negated = successIndex > 0 &&
        words.take(successIndex).any { it == "NOT" || it == "NEVER" }
    return when {
        negated || phrase(
            "NOT REGISTERED", "NON REGISTERED", "DE REGISTERED",
            "NOT APPROVED", "NOT CONFIRMED", "NON CONFIRMED",
            // Separated spellings of the fused negations below:
            // "NON-APPROVED" / "UN-REGISTERED" split into two words and
            // previously fell through to the success match.
            "NON APPROVED", "UN REGISTERED", "UN APPROVED", "UN CONFIRMED",
            "DE APPROVED", "DE CONFIRMED",
            "DIS REGISTERED", "DIS APPROVED", "DIS CONFIRMED",
            "NOT ELIGIBLE", "NOT YET", "YET TO BE",
            "TO BE REGISTERED", "TO BE APPROVED", "TO BE CONFIRMED",
            "NO LONGER REGISTERED", "NO LONGER APPROVED", "NO LONGER CONFIRMED",
            "NEVER REGISTERED", "NEVER APPROVED", "NEVER CONFIRMED",
        ) || word(
            "UNREGISTERED", "NONREGISTERED", "NOTREGISTERED", "DEREGISTERED",
            "UNAPPROVED", "NONAPPROVED", "NOTAPPROVED", "DISAPPROVED",
            "UNCONFIRMED", "NONCONFIRMED", "NOTCONFIRMED", "DISCONFIRMED",
            "INELIGIBLE", "REJECTED", "DENIED", "FAILED", "FAILURE",
            "ERROR", "ERRORS", "CANCELLED", "CANCELED", "DEBARRED",
            "REVOKED", "WITHHELD", "SUSPENDED", "DETAINED",
            "WITHDRAWN", "EXPIRED",
            // A success word beside one of these is not a live
            // registration: "REGISTERED - VOID" / "APPROVED BUT
            // DISQUALIFIED" must not render green.
            "VOID", "INVALID", "LAPSED", "DISQUALIFIED", "BARRED",
            "ANNULLED", "TERMINATED",
        ) -> RegistrationTone.Danger
        phrase(
            "IN PROGRESS", "UNDER REVIEW", "UNDER PROCESS", "PRE REGISTERED",
            "PRE APPROVED", "PRE CONFIRMED", "SUBJECT TO",
            // "APPROVED WITH CONDITIONS" / "REGISTERED, ON HOLD" are
            // qualified, not final success.
            "WITH CONDITIONS", "WITH CONDITION", "ON HOLD",
        ) ||
            word(
                "PENDING", "AWAITING", "AWAITED", "PROCESSING",
                "PARTIAL", "PARTIALLY", "INCOMPLETE", "PREREGISTERED",
                // Qualified success is not final success: a conditional,
                // provisional or temporary approval must not render green.
                "CONDITIONALLY", "PROVISIONALLY", "TEMPORARILY",
                // Adjective spellings qualify just as much:
                // "TEMPORARY REGISTERED" is not final success.
                "CONDITIONAL", "PROVISIONAL", "TEMPORARY",
                "TENTATIVE", "PRELIMINARY", "INTERIM",
            ) -> RegistrationTone.Warning
        word("REGISTERED", "CONFIRMED", "APPROVED") -> RegistrationTone.Success
        else -> RegistrationTone.Neutral
    }
}

private fun collapseWhitespace(value: String): String =
    value.trim().replace(Regex("\\s+"), " ")

/** Student name as printed, whitespace collapsed; blank is stated, never an empty hero. */
internal fun AdmitCardData.displayName(): String =
    collapseWhitespace(studentName).ifBlank { "Name not printed in ERP" }

/** Registration status as printed, whitespace collapsed; blank is stated, never an empty chip. */
internal fun AdmitCardData.displayStatus(): String =
    collapseWhitespace(registrationStatus).ifBlank { "Status not printed" }

/** Seat number as printed, whitespace collapsed; blank must not read as an assigned seat. */
internal fun AdmitCardData.displaySeat(): String =
    collapseWhitespace(seatNumber).ifBlank { "Not printed" }

/** Paper headline: course, else code, else stated — whitespace collapsed like the hero fields. */
internal fun AdmitPaper.displayCourse(): String =
    collapseWhitespace(course).ifBlank { collapseWhitespace(code).ifBlank { "Paper" } }

/** Paper subline from whichever of date/slot/code ERP printed, whitespace collapsed. */
internal fun AdmitPaper.displaySupporting(): String =
    listOf(date, slot, code).map { collapseWhitespace(it) }
        .filter { it.isNotEmpty() }.joinToString(" · ")
        .ifBlank { "Date not printed in ERP" }

private val ADMIT_MONTHS = mapOf(
    "jan" to 1, "january" to 1, "feb" to 2, "february" to 2,
    "mar" to 3, "march" to 3, "apr" to 4, "april" to 4, "may" to 5,
    "jun" to 6, "june" to 6, "jul" to 7, "july" to 7, "aug" to 8,
    "august" to 8, "sep" to 9, "sept" to 9, "september" to 9,
    "oct" to 10, "october" to 10, "nov" to 11, "november" to 11,
    "dec" to 12, "december" to 12,
)

private fun admitDaysInMonth(year: Int, month: Int): Int = when (month) {
    1, 3, 5, 7, 8, 10, 12 -> 31
    4, 6, 9, 11 -> 30
    else -> if (year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)) 29 else 28
}

/**
 * Sortable key for a paper date in any unambiguous spelling ERP might
 * print: "d MMM yyyy" / "MMM d, yyyy" (any month spelling or case,
 * ordinal suffix and commas allowed), hyphenated "d-MMM-yyyy" /
 * "yyyy-MMM-d", or ISO "yyyy-MM-dd"; unparseable sorts last. Numeric
 * day/month orders ("05/01/2027") stay unparseable rather than guessed.
 * Impossible dates ("31 Feb 2027", "29 Feb 2027") are unparseable too —
 * accepting them would sort a non-existent paper day into the timeline
 * as if ERP had printed a real one (same rule as OD's odDateKey).
 */
internal fun admitDateKey(date: String): Int {
    // Commas are punctuation, not fields: "5 Jan, 2027" and
    // "Jan 5, 2027" are the same day as their comma-free spellings.
    val text = date.trim().replace(",", " ")
    fun dayOf(token: String): Int? = token.lowercase()
        .removeSuffix("st").removeSuffix("nd")
        .removeSuffix("rd").removeSuffix("th").toIntOrNull()
    fun monthOf(token: String): Int? =
        token.toIntOrNull() ?: ADMIT_MONTHS[token.trimEnd('.').lowercase()]
    val hyphen = text.split("-").map { it.trim() }
    val (day, month, year) = if (hyphen.size == 3) {
        // Year first ("2027-01-05", "2027-Jan-05") or year last with a
        // named month ("5-Jan-2027"); a numeric year-last hyphen date
        // would be a guessed day/month order, so it stays unparseable.
        if (hyphen[0].length == 4) {
            Triple(
                dayOf(hyphen[2]) ?: return Int.MIN_VALUE,
                monthOf(hyphen[1]) ?: return Int.MIN_VALUE,
                hyphen[0].toIntOrNull() ?: return Int.MIN_VALUE,
            )
        } else if (hyphen[2].length == 4 &&
            ADMIT_MONTHS.containsKey(hyphen[1].trimEnd('.').lowercase())
        ) {
            Triple(
                dayOf(hyphen[0]) ?: return Int.MIN_VALUE,
                monthOf(hyphen[1]) ?: return Int.MIN_VALUE,
                hyphen[2].toIntOrNull() ?: return Int.MIN_VALUE,
            )
        } else {
            return Int.MIN_VALUE
        }
    } else {
        val parts = text.split(Regex("\\s+")).filter { it.isNotEmpty() }
        if (parts.size != 3) return Int.MIN_VALUE
        val firstMonth = ADMIT_MONTHS[parts[0].trimEnd('.').lowercase()]
        if (firstMonth != null) {
            Triple(
                dayOf(parts[1]) ?: return Int.MIN_VALUE,
                firstMonth,
                parts[2].toIntOrNull() ?: return Int.MIN_VALUE,
            )
        } else {
            Triple(
                dayOf(parts[0]) ?: return Int.MIN_VALUE,
                ADMIT_MONTHS[parts[1].trimEnd('.').lowercase()]
                    ?: return Int.MIN_VALUE,
                parts[2].toIntOrNull() ?: return Int.MIN_VALUE,
            )
        }
    }
    if (year !in 1970..2100 || month !in 1..12 || day !in 1..admitDaysInMonth(year, month)) {
        return Int.MIN_VALUE
    }
    return year * 10_000 + month * 100 + day
}

/**
 * Slot order within one day as (period, minutes): morning < afternoon <
 * evening, then the printed start time. ERP may print a period word
 * ("Morning"), a clock time ("9:00 AM", "14:00"), a range
 * ("1:00-3:00 PM", "9-11 AM"), or a label plus a time
 * ("Slot 2 - 9:00 AM"); a keyword-only rank would leave two clock-time
 * papers in printed order, so an afternoon paper listed first would
 * stay first. An unrecognised slot sorts after every recognised one,
 * keeping printed order among peers.
 */
private fun admitSlotOrder(slot: String): Pair<Int, Int> {
    val text = slot.lowercase()
    // Word-bounded: "afternoon" contains "noon" but is not the noon
    // slot. Earliest period word wins, as before.
    val keywordMatch = listOf(
        "morning" to 0, "afternoon" to 1, "evening" to 2, "noon" to 1, "midnight" to 0,
        // "forenoon"/"pre-noon" are morning; the bare "noon" inside
        // "pre-noon" would otherwise rank it afternoon. Earliest match
        // wins, so the longer word at position 0 beats "noon" inside it.
        "forenoon" to 0, "pre-noon" to 0, "post-noon" to 1,
    ).mapNotNull { (word, period) ->
        Regex("\\b$word\\b").find(text)?.range?.first?.let { it to (word to period) }
    }.minByOrNull { it.first }?.second
    val keyword = keywordMatch?.second
    fun periodOf(minutes: Int): Int = when {
        minutes < 12 * 60 -> 0
        minutes < 17 * 60 -> 1
        else -> 2
    }
    fun meridiemMinutes(hour: Int, minute: Int, meridiem: String): Int =
        (hour % 12 + if (meridiem == "pm") 12 else 0) * 60 + minute
    // Every number in the slot, not just the first: a label number
    // ("Slot 2 - 9:00 AM") is not a start time, and the real start
    // follows it. A bare hour counts only as a range start whose end
    // carries the meridiem ("9-11 AM"); alone it is a label.
    // Dot-separated clock times ("9.00 AM", "9.00-11.00 AM") are the
    // same start as their colon spelling; without the dot alternative
    // they matched as two bare label hours and sorted as unrecognised.
    // Colon minutes may be one digit ("9:5 AM"), dot minutes stay two
    // ("9.00 AM"); optional seconds ("2:00:00 PM") and dotted meridiems
    // ("2:00 p.m.") are the same start as their plain spelling — without
    // them the meridiem detached and an afternoon paper sorted as 02:00.
    val matches = Regex(
        "(\\d{1,2})(?:(?::(\\d{1,2}))|(?:\\.(\\d{2})))?(?::\\d{2})?\\s*(a\\.?m\\.?|p\\.?m\\.?)?",
    ).findAll(text).toList()
    fun meridiemOf(match: MatchResult): String = when {
        match.groupValues[4].startsWith("p") -> "pm"
        match.groupValues[4].startsWith("a") -> "am"
        else -> ""
    }
    fun minuteTextOf(match: MatchResult): String =
        match.groupValues[2].ifEmpty { match.groupValues[3] }
    for ((index, match) in matches.withIndex()) {
        val hour = match.groupValues[1].toInt()
        val minuteText = minuteTextOf(match)
        val hasMinutes = minuteText.isNotEmpty()
        val minute = minuteText.toIntOrNull() ?: 0
        if (minute !in 0..59) continue
        val meridiem = meridiemOf(match)
        // A bare number right after a label word is the label's id, not
        // a start time: "Slot 2 - 9 AM" starts at 9, and reading the 2
        // as a range start sorted it at 2 AM. The id may be glued or
        // hyphen/hash-joined ("Slot2", "Slot-2", "Slot #2") — those
        // spellings previously read the id as a 2 AM range start.
        // ("Slot: 9-11 AM" keeps its range start — the colon separates
        // label from time.)
        if (!hasMinutes && meridiem.isEmpty() &&
            Regex(
                "\\b(slot|session|shift|batch|group|section|period|sitting|round)" +
                    "(?:\\s+|\\s*[-#]\\s*)?(#\\s*)?$",
            ).containsMatchIn(text.substring(0, match.range.first))
        ) continue
        if (meridiem.isNotEmpty()) {
            if (hour !in 1..12) continue
            // An explicit meridiem is precise; it beats a period word
            // that contradicts it ("Morning 2:00 PM" is an afternoon
            // paper, whatever the label claims).
            val minutes = meridiemMinutes(hour, minute, meridiem)
            return periodOf(minutes) to minutes
        }
        if (!hasMinutes && hour !in 1..12) continue
        if (hasMinutes && hour !in 0..23) continue
        // Range end carrying the meridiem the start omits
        // ("1:00-3:00 PM" starts at 13:00, not 01:00 — reading the
        // start bare sorted it before the 9 AM paper). The start
        // takes the end's meridiem only when that still starts
        // before the end: "11:00-1:00 PM" crosses noon, so its
        // start stays AM.
        val rangeEnd = matches.drop(index + 1).firstOrNull { later ->
            meridiemOf(later).isNotEmpty() &&
                later.groupValues[1].toInt() in 1..12 &&
                // Any start spelling ranges to the meridiem end
                // ("9-11 AM", "9-11:00 AM", "9:00-11 AM"); labelled
                // ids ("Slot 2 - 9:00 AM") are skipped above, so they
                // cannot be misread as a range start here.
                text.substring(match.range.last + 1, later.range.first)
                    .let { between ->
                        '-' in between || '–' in between ||
                            Regex("\\bto\\b").containsMatchIn(between)
                    }
        }
        if (rangeEnd != null && hour in 1..12) {
            val endMeridiem = meridiemOf(rangeEnd)
            val end = meridiemMinutes(
                rangeEnd.groupValues[1].toInt(),
                minuteTextOf(rangeEnd).toIntOrNull() ?: 0,
                endMeridiem,
            )
            val preferred = meridiemMinutes(hour, minute, endMeridiem)
            val other = meridiemMinutes(
                hour,
                minute,
                if (endMeridiem == "pm") "am" else "pm",
            )
            val minutes = if (preferred < end) preferred else other
            return periodOf(minutes) to minutes
        }
        if (!hasMinutes) continue // bare label hour
        if (keyword != null && hour in 1..12) {
            // The period word disambiguates a bare 12-hour time:
            // "Afternoon 2:00" is 14:00 — keeping 02:00 as its minutes
            // sorted it before a 1:00 PM paper in the same period.
            val minutes = (hour % 12 + if (keyword == 0) 0 else 12) * 60 + minute
            return keyword to minutes
        }
        val minutes = hour * 60 + minute
        return periodOf(minutes) to minutes
    }
    val period = keyword ?: 3
    return period to when (keywordMatch?.first) {
        // A bare "12 noon" / "12 midnight" is that exact hour, not the
        // period's representative start.
        "noon" -> 12 * 60
        "midnight" -> 0
        else -> when (period) {
            0 -> 9 * 60
            1 -> 14 * 60
            2 -> 17 * 60
            else -> Int.MAX_VALUE
        }
    }
}

/**
 * Papers as a chronological mini-timeline (morning before afternoon on one
 * day), duplicate rows collapsed. Duplicates are recognised after
 * whitespace/case normalisation — a sync row repeated with padded fields
 * is the same paper, not a second sitting — and across date/slot
 * spellings of the same sitting ("5 Jan 2027"/"Morning" repeated as
 * "2027-01-05"/"9:00 AM" is one paper, not two rows). Stable: papers with
 * unparseable dates keep their printed relative order at the end rather
 * than jumping ahead of dated papers.
 */
internal fun List<AdmitPaper>.sortedAdmitPapers(): List<AdmitPaper> =
    distinctBy { paper ->
        fun normalized(value: String) =
            value.trim().replace(Regex("\\s+"), " ").lowercase()
        val dateKey = admitDateKey(paper.date)
        val slotOrder = admitSlotOrder(paper.slot)
        listOf(
            if (dateKey == Int.MIN_VALUE) normalized(paper.date) else "date:$dateKey",
            if (slotOrder.first == 3) {
                normalized(paper.slot)
            } else {
                "slot:${slotOrder.first}:${slotOrder.second}"
            },
            normalized(paper.code),
            normalized(paper.course),
            paper.backlog.toString(),
        )
    }.sortedWith(
        compareBy<AdmitPaper> { admitDateKey(it.date) == Int.MIN_VALUE }
            .thenBy { admitDateKey(it.date) }
            .thenBy { admitSlotOrder(it.slot).first }
            .thenBy { admitSlotOrder(it.slot).second },
    )

/** Obviously fictional demo admit card until the ERP parser lands. */
val mockAdmitCard = AdmitCardData(
    studentName = "Aarav Deshmukh",
    identifier = "2026DEMO001",
    programme = "B.Tech Computer Engineering",
    semester = "Semester 3",
    academicYear = "2026–27",
    seatNumber = "A-214",
    registrationStatus = "REGISTERED",
    papers = listOf(
        AdmitPaper("5 Jan 2027", "Morning", "CS301", "Data Structures"),
        AdmitPaper("7 Jan 2027", "Morning", "CS302", "Database Management Systems"),
        AdmitPaper("9 Jan 2027", "Morning", "CS303", "Operating Systems"),
        AdmitPaper("12 Jan 2027", "Morning", "MA301", "Probability and Statistics"),
        AdmitPaper("14 Jan 2027", "Afternoon", "CS201", "Discrete Mathematics", backlog = true),
    ),
    isDemo = true,
)
