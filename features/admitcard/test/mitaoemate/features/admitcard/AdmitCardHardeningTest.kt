package mitaoemate.features.admitcard

import kotlin.test.Test
import kotlin.test.assertEquals

class AdmitCardHardeningTest {
    @Test
    fun negatedAndFutureStatusesNeverReadAsSuccess() {
        // Each contains a success substring; none may render green.
        for (status in listOf(
            "UNCONFIRMED",
            "DISCONFIRMED",
            "NON-REGISTERED",
            "NOT YET REGISTERED",
            "YET TO BE APPROVED",
            "TO BE CONFIRMED",
            "NOT/REGISTERED",
            "NOT.REGISTERED",
            "NOT ELIGIBLE",
            "REGISTRATION REVOKED",
        )) {
            assertEquals(RegistrationTone.Danger, registrationTone(status), status)
        }
        assertEquals(RegistrationTone.Warning, registrationTone("PARTIALLY APPROVED"))
        assertEquals(RegistrationTone.Warning, registrationTone("APPROVAL AWAITED"))
        assertEquals(RegistrationTone.Success, registrationTone("REGISTERED"))
    }

    @Test
    fun blankFieldsAreStatedNotRenderedEmpty() {
        val card = mockAdmitCard.copy(studentName = " ", registrationStatus = "", seatNumber = "")
        assertEquals("Name not printed in ERP", card.displayName())
        assertEquals("Status not printed", card.displayStatus())
        assertEquals("Not printed", card.displaySeat())
        assertEquals(RegistrationTone.Neutral, registrationTone(card.registrationStatus))
    }

    @Test
    fun papersSortChronologicallyAndDedupe() {
        val papers = listOf(
            AdmitPaper("7 Jan 2027", "Morning", "CS302", "DBMS"),
            AdmitPaper("5 Jan 2027", "Afternoon", "CS303", "OS"),
            AdmitPaper("5 Jan 2027", "Morning", "CS301", "DSA"),
            AdmitPaper("5 Jan 2027", "Morning", "CS301", "DSA"),
            AdmitPaper("TBD", "Morning", "XX101", "Unscheduled"),
        )
        assertEquals(
            listOf("CS301", "CS303", "CS302", "XX101"),
            papers.sortedAdmitPapers().map { it.code },
        )
    }
    @Test
    fun deregisteredAndSeparatorlessNegationsNeverReadAsSuccess() {
        // Each contains a success word as a substring; word matching
        // must keep every one out of the green chip.
        for (status in listOf(
            "DEREGISTERED",
            "NONCONFIRMED",
            "NONREGISTERED",
            "NOTREGISTERED",
            "DE-REGISTERED",
        )) {
            assertEquals(RegistrationTone.Danger, registrationTone(status), status)
        }
        assertEquals(RegistrationTone.Warning, registrationTone("PRE-REGISTERED"))
        assertEquals(RegistrationTone.Warning, registrationTone("REGISTRATION INCOMPLETE"))
        // Intervening words do not launder a negation, and a withdrawn
        // or expired registration is not a green chip either.
        for (status in listOf(
            "NOT FULLY REGISTERED",
            "NO LONGER REGISTERED",
            "NEVER REGISTERED",
            "REGISTRATION WITHDRAWN",
            "REGISTRATION EXPIRED",
        )) {
            assertEquals(RegistrationTone.Danger, registrationTone(status), status)
        }
        // Qualified success is not final success.
        for (status in listOf(
            "CONDITIONALLY APPROVED",
            "PROVISIONALLY REGISTERED",
            "PRE-APPROVED",
            "APPROVED SUBJECT TO VERIFICATION",
        )) {
            assertEquals(RegistrationTone.Warning, registrationTone(status), status)
        }
        // A NOT after the success word does not negate it.
        assertEquals(RegistrationTone.Success, registrationTone("REGISTERED, NOT BACKLOG"))
        // Innocent words carrying a danger substring stay neutral.
        assertEquals(RegistrationTone.Neutral, registrationTone("TERROR DRILL"))
        // Separated negations and a distant NEVER are not success.
        for (status in listOf(
            "NON-APPROVED", "UN-REGISTERED", "DE-CONFIRMED",
            "DIS-APPROVED", "NEVER BEEN REGISTERED",
        )) {
            assertEquals(RegistrationTone.Danger, registrationTone(status), status)
        }
        // Adjective-qualified success is not final success.
        for (status in listOf(
            "TEMPORARY REGISTERED", "CONDITIONAL APPROVED",
            "PROVISIONAL CONFIRMED", "TENTATIVE REGISTERED",
        )) {
            assertEquals(RegistrationTone.Warning, registrationTone(status), status)
        }
        // A success word beside a voiding word is not live, and a
        // conditions/hold qualifier is not final success either.
        for (status in listOf(
            "REGISTERED - VOID", "APPROVED BUT DISQUALIFIED",
            "CONFIRMED, REGISTRATION LAPSED", "REGISTERED BUT INVALID",
        )) {
            assertEquals(RegistrationTone.Danger, registrationTone(status), status)
        }
        for (status in listOf(
            "APPROVED WITH CONDITIONS", "REGISTERED, ON HOLD",
        )) {
            assertEquals(RegistrationTone.Warning, registrationTone(status), status)
        }
    }

    @Test
    fun paperDatesRejectImpossibleDaysAndAcceptFullMonths() {
        assertEquals(Int.MIN_VALUE, admitDateKey("31 Feb 2027"))
        assertEquals(Int.MIN_VALUE, admitDateKey("29 Feb 2027"))
        assertEquals(20240229, admitDateKey("29 February 2024"))
        assertEquals(admitDateKey("5 Jan 2027"), admitDateKey("5th January 2027"))
        // Unambiguous spelling variants are the same day, so a paper
        // repeated in one of them dedupes/sorts with the plain spelling.
        for (spelling in listOf(
            "5 Jan, 2027", "Jan 5, 2027", "January 5th, 2027",
            "5-Jan-2027", "05-Jan-2027", "2027-Jan-05",
        )) {
            assertEquals(admitDateKey("5 Jan 2027"), admitDateKey(spelling), spelling)
        }
        // A numeric year-last order is a guessed day/month order: no key.
        assertEquals(Int.MIN_VALUE, admitDateKey("05-01-2027"))
        assertEquals(Int.MIN_VALUE, admitDateKey("31-Feb-2027"))
    }

    @Test
    fun clockTimeSlotsSortWithinTheDayAndPaddedDuplicatesCollapse() {
        val papers = listOf(
            AdmitPaper("5 Jan 2027", "2:00 PM", "CS302", "DBMS"),
            AdmitPaper("5 Jan 2027", "9:00 AM", "CS301", "DSA"),
            AdmitPaper(" 5 Jan 2027 ", " 9:00 AM ", " cs301 ", " DSA "),
            AdmitPaper("5 Jan 2027", "14:00", "CS303", "OS"),
        )
        assertEquals(
            listOf("CS301", "CS302", "CS303"),
            papers.sortedAdmitPapers().map { it.code.trim() },
        )
    }

    @Test
    fun rangeAndLabelledSlotsSortByTheirRealStart() {
        // "1:30-3:30 PM" starts at 13:30 (bare reading sorted it
        // before the 9 AM paper); "11:00-1:00 PM" crosses noon;
        // "Slot 2 - 8:00 AM" is a label plus an 8 AM start, not 2 AM;
        // "Afternoon 2:00" is 14:00, after a 1:00 PM paper.
        val papers = listOf(
            AdmitPaper("5 Jan 2027", "1:30-3:30 PM", "CS305", "Afternoon range"),
            AdmitPaper("5 Jan 2027", "Afternoon 2:00", "CS306", "Keyword bare time"),
            AdmitPaper("5 Jan 2027", "1:00 PM", "CS304", "One PM"),
            AdmitPaper("5 Jan 2027", "11:00-1:00 PM", "CS303", "Noon range"),
            AdmitPaper("5 Jan 2027", "9-11 AM", "CS302", "Bare range"),
            AdmitPaper("5 Jan 2027", "Slot 2 - 8:00 AM", "CS301", "Labelled"),
        )
        assertEquals(
            listOf("CS301", "CS302", "CS303", "CS304", "CS305", "CS306"),
            papers.sortedAdmitPapers().map { it.code },
        )
    }

    @Test
    fun formatVariantDuplicatesCollapseAndDisplayWhitespaceCollapses() {
        // Same sitting repeated in ISO/24h spelling is one paper.
        val papers = listOf(
            AdmitPaper("5 Jan 2027", "Morning", "CS301", "Data Structures"),
            AdmitPaper("2027-01-05", "9:00 AM", "cs301", "data  structures"),
            AdmitPaper("2027-01-05", "Afternoon", "CS302", "DBMS"),
            AdmitPaper("5 Jan 2027", "14:00", "CS302", "DBMS"),
        )
        assertEquals(
            listOf("CS301", "CS302"),
            papers.sortedAdmitPapers().map { it.code },
        )
        val card = mockAdmitCard.copy(
            studentName = "Aarav\n  Deshmukh",
            registrationStatus = "NOT\n REGISTERED",
            seatNumber = " A-214 ",
        )
        assertEquals("Aarav Deshmukh", card.displayName())
        assertEquals("NOT REGISTERED", card.displayStatus())
        assertEquals("A-214", card.displaySeat())
    }

    @Test
    fun dotTimesAndNoonSlotsSortByTheirRealStart() {
        val papers = listOf(
            AdmitPaper("5 Jan 2027", "2.00 PM", "CS303", "Afternoon dot time"),
            AdmitPaper("5 Jan 2027", "12 noon", "CS302", "Noon"),
            AdmitPaper("5 Jan 2027", "12:00 noon", "CS302", "Noon"),
            AdmitPaper("5 Jan 2027", "9.00 AM", "CS301", "Morning dot time"),
            AdmitPaper("5 Jan 2027", "Afternoon", "CS304", "Afternoon word"),
        )
        // "12 noon" and "12:00 noon" are one sitting; the bare
        // "Afternoon" word keeps its representative 14:00 start, tied
        // with the 2.00 PM paper in printed order after dedupe.
        assertEquals(
            listOf("CS301", "CS302", "CS303", "CS304"),
            papers.sortedAdmitPapers().map { it.code },
        )
        val paper = AdmitPaper(" 5  Jan 2027 ", " Morning ", " CS301 ", " Data   Structures ")
        assertEquals("Data Structures", paper.displayCourse())
        assertEquals("5 Jan 2027 · Morning · CS301", paper.displaySupporting())
    }


    @Test
    fun dottedMeridiemSecondsAndLabelledBareSlotsSortByRealStart() {
        val papers = listOf(
            AdmitPaper("5 Jan 2027", "2:00 p.m.", "CS305", "Dotted meridiem"),
            AdmitPaper("5 Jan 2027", "1:00:00 PM", "CS304", "Seconds"),
            AdmitPaper("5 Jan 2027", "Slot 2 - 12 noon", "CS303", "Labelled noon"),
            AdmitPaper("5 Jan 2027", "9-11:00 AM", "CS302", "Bare to colon range"),
            AdmitPaper("5 Jan 2027", "Slot 1 - 8 AM", "CS301", "Labelled bare"),
            AdmitPaper("5 Jan 2027", "Forenoon", "CS300", "Forenoon word"),
        )
        // Forenoon keeps the morning representative 9:00, tied with the
        // 9-11:00 range start in printed order after it.
        assertEquals(
            listOf("CS301", "CS302", "CS300", "CS303", "CS304", "CS305"),
            papers.sortedAdmitPapers().map { it.code },
        )
    }

    @Test
    fun gluedAndHyphenatedSlotLabelsAreNotRangeStarts() {
        // "Slot-2"/"Slot2" ids previously read as a 2 AM range start,
        // sorting the 8 AM paper before a genuine 7 AM one.
        val papers = listOf(
            AdmitPaper("5 Jan 2027", "Slot-2 - 8:00 AM", "CS302", "Hyphen label"),
            AdmitPaper("5 Jan 2027", "7:00 AM", "CS301", "Seven AM"),
            AdmitPaper("5 Jan 2027", "Slot3 - 10:00 AM", "CS303", "Glued label"),
        )
        assertEquals(
            listOf("CS301", "CS302", "CS303"),
            papers.sortedAdmitPapers().map { it.code },
        )
    }
}
