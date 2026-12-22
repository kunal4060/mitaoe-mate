package mitaoemate.features.notices

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class NoticesFilterTest {
    private fun notice(id: String, category: String) = Notice(
        id = id,
        title = "Title $id",
        source = "Source",
        date = "21 Dec 2026",
        group = "Today",
        category = category,
        body = listOf("Body"),
    )

    @Test
    fun sentinelAndVariantCategoriesGetNoDuplicateChips() {
        val notices = listOf(
            notice("1", "Exams"),
            notice("2", " exams "),
            notice("3", "Unread"),
            notice("4", "all"),
            notice("5", ""),
            notice("6", "Fees"),
        )
        // "Unread"/"all" would collide with the sentinel chips and their
        // keys; the Exams variants merge into one chip.
        assertEquals(
            listOf("All", "Unread", "Exams", "Fees"),
            noticeFilterOptions(notices, "All", "Unread"),
        )
        // The merged chip still matches every spelling variant.
        assertTrue(notices[1].inCategory("Exams"))
        assertFalse(notices[5].inCategory("Exams"))
    }

    @Test
    fun duplicateIdsCollapseButBlankIdsAreKept() {
        val notices = listOf(
            notice("n1", "Exams"),
            notice("n1", "Fees"),
            notice("", "Exams"),
            notice("", "Fees"),
        )
        assertEquals(
            listOf<String?>("Exams", "Exams", "Fees"),
            notices.visibleNotices(demoAccount = true).map { it.category },
        )
    }

    @Test
    fun attachmentChipClaimsPdfOnlyWhenNamed() {
        assertEquals("PDF", attachmentChipLabel("Exam timetable (PDF)"))
        assertEquals("PDF", attachmentChipLabel("timetable.pdf"))
        assertEquals("File", attachmentChipLabel("View Attachment"))
        assertEquals("File", attachmentChipLabel("poster.png"))
    }

    @Test
    fun metaUsesOnlyPrintedFields() {
        assertEquals("Exams · 21 Dec 2026", noticeMeta("Exams", "21 Dec 2026"))
        assertEquals("Exams", noticeMeta(" Exams ", ""))
        assertNull(noticeMeta("", " "))
    }

    @Test
    fun blankAccountNeitherInheritsNorSeedsReadState() {
        val notice = notice("blank-scope-1", "Exams").copy(unread = true)
        NoticeReadState.markRead("blank-scope", notice.id)
        assertTrue(NoticeReadState.isUnread("", notice))
        assertTrue(NoticeReadState.isUnread("   ", notice))
        NoticeReadState.markRead("", "blank-scope-2")
        assertTrue(NoticeReadState.isUnread("blank-scope", notice("blank-scope-2", "Exams").copy(unread = true)))
        // Surrounding whitespace is the same account, not a second bucket.
        assertFalse(NoticeReadState.isUnread(" blank-scope ", notice))
    }
    @Test
    fun blankIdsGetDistinctRoutableIdsAndExactDuplicatesCollapse() {
        val a = notice("", "Exams").copy(title = "First", unread = true)
        val b = notice("", "Fees").copy(title = "Second", unread = true)
        val visible = listOf(a, b, a).visibleNotices(demoAccount = true)
        assertEquals(listOf("First", "Second"), visible.map { it.title })
        assertEquals(2, visible.map { it.id }.distinct().size)
        // Stable across list/detail derivation from the same content.
        assertEquals(visible.map { it.id }, listOf(a, b).visibleNotices(true).map { it.id })
        // Opening the first must not mark the second read.
        NoticeReadState.markRead("blank-id-scope", visible[0].id)
        assertFalse(NoticeReadState.isUnread("blank-id-scope", visible[0]))
        assertTrue(NoticeReadState.isUnread("blank-id-scope", visible[1]))
        // A raw blank id marks nothing at all.
        NoticeReadState.markRead("blank-id-scope", "")
        assertTrue(NoticeReadState.isUnread("blank-id-scope", b))
    }

    @Test
    fun categoryWhitespaceVariantsShareOneChip() {
        val notices = listOf(
            notice("1", "Exam  Section"),
            notice("2", " exam\tsection "),
        )
        assertEquals(
            listOf("All", "Unread", "Exam Section"),
            noticeFilterOptions(notices, "All", "Unread"),
        )
        assertTrue(notices[1].inCategory("Exam Section"))
    }

    @Test
    fun attachmentChipPdfOnlyAsTrailingLabel() {
        assertEquals("File", attachmentChipLabel("form.docx (pdf version on request)"))
        assertEquals("PDF", attachmentChipLabel("Exam timetable (PDF)"))
        assertEquals("Untitled notice", notice("x", "Exams").copy(title = "  ").displayTitle())
    }

    @Test
    fun noticesSortNewestFirstAndPaddedIdsCollapse() {
        // ERP order is not trusted: an oldest-first payload must not
        // bury today's notice at the bottom, and a padded duplicate
        // id (" n1 ") is the same row as "n1", not a second notice.
        val notices = listOf(
            notice("old", "General").copy(date = "28 Nov 2026"),
            notice(" n1 ", "Exams").copy(date = "21 Dec 2026"),
            notice("n1", "Exams").copy(date = "21 Dec 2026"),
            notice("mid", "General").copy(date = "2026-12-10"),
            notice("undated", "General").copy(date = "someday"),
        )
        assertEquals(
            listOf("n1", "mid", "old", "undated"),
            notices.visibleNotices(demoAccount = true).map { it.id },
        )
        assertEquals(Int.MIN_VALUE, noticeDateKey("31 Feb 2026"))
    }

    @Test
    fun gatedDemoMatchesSyntheticAndPaddedIds() {
        // The detail route carries the transformed id; the gated
        // check must recognise it or a blank-id demo notice opened
        // on a real account reads "not found", not "isn't synced".
        val blankDemo = notice("", "Exams").copy(title = "Demo", isDemo = true)
        val routed = listOf(blankDemo).visibleNotices(demoAccount = true).single().id
        assertTrue(listOf(blankDemo).isGatedDemoNotice(routed))
        val paddedDemo = notice(" n9 ", "Exams").copy(isDemo = true)
        assertTrue(listOf(paddedDemo).isGatedDemoNotice("n9"))
        assertFalse(listOf(paddedDemo).isGatedDemoNotice("other"))
    }

    @Test
    fun blankIdIdentityIgnoresPaddingAndDateSpellingButNotFieldBoundaries() {
        // A padded duplicate with the ISO date spelling and a case-flipped
        // category is the same blank-id notice, not a second row.
        val a = notice("", "Exams").copy(
            title = " Exam  notice ", date = "21 Dec 2026", expiresOn = "31 Jan 2027",
        )
        val b = notice("", "exams").copy(
            title = "Exam notice", date = "2026-12-21", expiresOn = "2027-01-31",
        )
        assertEquals(1, listOf(a, b).visibleNotices(demoAccount = true).size)
        // Field boundaries are part of the identity: shifting a NUL from
        // title to source is a different notice and must not collapse.
        val c = notice("", "Exams").copy(title = "a\u0000b", source = "c")
        val d = notice("", "Exams").copy(title = "a", source = "b\u0000c")
        assertEquals(2, listOf(c, d).visibleNotices(demoAccount = true).size)
    }

    @Test
    fun groupsMergeCaseVariantsButNeverReorderAcrossDays() {
        val notices = listOf(
            notice("1", "Exams").copy(group = "Today"),
            notice("2", "Exams").copy(group = " today "),
            notice("3", "Exams").copy(group = "Yesterday"),
            notice("4", "Exams").copy(group = "TODAY"),
            notice("5", "Exams").copy(group = " "),
            notice("6", "Exams").copy(group = "undated"),
        )
        assertEquals(
            listOf("Today" to 2, "Yesterday" to 1, "TODAY" to 1, "Undated" to 2),
            noticeGroups(notices).map { it.first to it.second.size },
        )
    }

    @Test
    fun adapterKeepsAbsentFieldsAbsent() {
        val record = NoticesRecord(
            notices = listOf(
                NoticeRecord(
                    id = null,
                    title = "Library hours",
                    date = null,
                    category = null,
                    body = null,
                    source = null,
                    expiresOn = null,
                    hasAttachment = false,
                    attachmentLabel = "Ignored label",
                    attachmentUrl = "https://example.edu/ignored.pdf",
                ),
            ),
            fetchedAtUnix = 0uL,
        )
        val notice = record.toNotices().single()
        assertEquals("", notice.id) // synthetic id is visibleNotices' job
        assertNull(notice.date)
        assertEquals("Undated", notice.group)
        assertNull(notice.category) // no chip, never keyword-bucketed
        assertEquals(emptyList(), notice.body)
        assertNull(notice.source)
        assertNull(notice.expiresOn)
        assertNull(notice.attachment)
        // No attachment printed: its URL is dropped like its label,
        // never retained for a later open.
        assertNull(notice.attachmentUrl)
        assertFalse(notice.unread)
        assertEquals(
            listOf("All", "Unread"),
            noticeFilterOptions(listOf(notice), "All", "Unread"),
        )
        assertFalse(notice.inCategory("General"))
    }

    @Test
    fun adapterSplitsBodyLabelsDatesAndDropsSessionHrefs() {
        val record = NoticesRecord(
            notices = listOf(
                NoticeRecord(
                    id = " n1 ",
                    title = "Exam timetable",
                    date = "2026-12-21",
                    category = " Exams ",
                    body = "First para.\r\n\r\nSecond para.\n\n\nThird para.",
                    source = " Examination Section ",
                    expiresOn = "2027-01-31",
                    hasAttachment = true,
                    attachmentLabel = null,
                    attachmentUrl = "/erp/session/download?id=7",
                ),
                NoticeRecord(
                    id = "n2",
                    title = "Public circular",
                    date = "21 Dec 2026",
                    category = " ",
                    body = "Body",
                    source = null,
                    expiresOn = "someday",
                    hasAttachment = true,
                    attachmentLabel = "Circular (PDF)",
                    attachmentUrl = "https://example.edu/circular.pdf",
                ),
            ),
            fetchedAtUnix = 0uL,
        )
        val (first, second) = record.toNotices(unreadIds = setOf("n1"))
        assertEquals("n1", first.id)
        assertEquals("21 Dec 2026", first.date)
        assertEquals("21 Dec 2026", first.group)
        assertEquals("Exams", first.category)
        assertEquals(listOf("First para.", "Second para.", "Third para."), first.body)
        assertEquals("Examination Section", first.source)
        assertEquals("31 Jan 2027", first.expiresOn)
        // Attachment affordance without a printed label; the session
        // href is dropped, never kept for rendering or opening.
        assertEquals("View Attachment", first.attachment)
        assertNull(first.attachmentUrl)
        assertTrue(first.unread)
        // Raw printed dates/expiry stay as printed; blank category is absent.
        assertEquals("21 Dec 2026", second.date)
        assertEquals("someday", second.expiresOn)
        assertNull(second.category)
        assertEquals("https://example.edu/circular.pdf", second.attachmentUrl)
        assertFalse(second.unread)
    }
    @Test
    fun adapterDropsCredentialedAndHostlessAttachmentUrls() {
        fun urlOf(url: String) = NoticesRecord(
            notices = listOf(
                NoticeRecord(
                    id = "n1", title = "T", date = null, category = null,
                    body = null, source = null, expiresOn = null,
                    hasAttachment = true, attachmentLabel = "File",
                    attachmentUrl = url,
                ),
            ),
            fetchedAtUnix = 0uL,
        ).toNotices().single().attachmentUrl
        assertNull(urlOf("https://user:pass@example.edu/f.pdf"))
        assertNull(urlOf("https:///f.pdf"))
        assertNull(urlOf("https://example.edu\\@evil.example/f.pdf"))
        assertEquals("https://example.edu/f.pdf", urlOf("https://example.edu/f.pdf"))
    }

    @Test
    fun datesOutside1970To2100StillLabelAndSortByValue() {
        // A printed 2101 expiry is a real date: it labels like any
        // other and sorts after 2026, not last as unparseable.
        assertEquals("21 Dec 2101", noticeDateLabel("2101-12-21"))
        assertTrue(noticeDateKey("21 Dec 2101") > noticeDateKey("21 Dec 2026"))
        assertEquals("21 Dec 1969", noticeDateLabel("1969-12-21"))
    }

    @Test
    fun erpTextIsSanitisedAgainstBidiAndControlSpoofing() {
        val record = NoticesRecord(
            notices = listOf(
                NoticeRecord(
                    id = "n\u202E1",
                    title = "Fees\u202Efdp.exe\u2066 due\u0007",
                    date = "2026-12-21",
                    category = "Fees\u00A0Section",
                    body = "Pay\u202E now\rSecond para\uFEFF here",
                    source = "Accounts\u200E Section",
                    expiresOn = null,
                    hasAttachment = true,
                    attachmentLabel = "notice.pdf\u202Eexe",
                    attachmentUrl = "https://example.edu/notice.pdf",
                ),
            ),
            fetchedAtUnix = 0uL,
        )
        val notice = record.toNotices().single()
        assertEquals("n1", notice.id)
        assertEquals("Feesfdp.exe due", notice.displayTitle())
        assertEquals("Fees Section", notice.category)
        assertEquals("Accounts Section", notice.source)
        assertEquals(listOf("Pay now\nSecond para here"), notice.body)
        // The override gone, the label no longer reads as a PDF either.
        assertEquals("notice.pdfexe", notice.attachment)
        assertEquals("File", attachmentChipLabel(notice.attachment!!))
        // A directly-constructed notice cannot bypass the gate either,
        // and an attachment URL with no attachment is dropped with it.
        val direct = notice.copy(
            id = "d1", title = "Hi\u2066 there", attachment = null,
            attachmentUrl = "https://example.edu/f.pdf?sessionid=abc",
        )
        val visible = listOf(direct).visibleNotices(demoAccount = true).single()
        assertEquals("Hi there", visible.displayTitle())
        assertNull(visible.attachmentUrl)
    }

    @Test
    fun adapterDropsSessionSignedAndNonPublicAttachmentUrls() {
        fun urlOf(url: String) = NoticesRecord(
            notices = listOf(
                NoticeRecord(
                    id = "n1", title = "T", date = null, category = null,
                    body = null, source = null, expiresOn = null,
                    hasAttachment = true, attachmentLabel = "File",
                    attachmentUrl = url,
                ),
            ),
            fetchedAtUnix = 0uL,
        ).toNotices().single().attachmentUrl
        // Session/signed material is a live credential on any host.
        assertNull(urlOf("https://example.edu/f.pdf?sessionid=abc"))
        assertNull(urlOf("https://example.edu/f.pdf?%73essionid=abc"))
        assertNull(urlOf("https://example.edu/f.pdf#access_token=abc"))
        assertNull(urlOf("https://example.edu/f.pdf?sig=abc"))
        assertNull(urlOf("https://example.edu/f.pdf?d=eyJhbGciOiJIUzI1NiJ9.eyJ9"))
        assertNull(urlOf("https://example.edu/f.pdf;jsessionid=abc"))
        // Non-public or malformed authorities are not plain public links.
        assertNull(urlOf("https://localhost/f.pdf"))
        assertNull(urlOf("https://127.0.0.1/f.pdf"))
        assertNull(urlOf("https://10.0.0.5/f.pdf"))
        assertNull(urlOf("https://[::1]/f.pdf"))
        assertNull(urlOf("https://erp/f.pdf"))
        assertNull(urlOf("https://example.edu:99999/f.pdf"))
        assertNull(urlOf("https://example.edu:0/f.pdf"))
        assertNull(urlOf("https://-evil.example/f.pdf"))
        assertNull(urlOf("https://example..edu/f.pdf"))
        assertNull(urlOf("https://exämple.edu/f.pdf"))
        assertNull(urlOf("https://example.edu/f\u202Epdf"))
        // Plain public links still pass, port and innocuous query included.
        assertEquals("https://example.edu/f.pdf?id=7", urlOf("https://example.edu/f.pdf?id=7"))
        assertEquals(
            "https://sub.example.edu:8443/f.pdf",
            urlOf("https://sub.example.edu:8443/f.pdf"),
        )
    }

    @Test
    fun blankIdDemoAndRealNoticesDoNotCollapse() {
        // Identical content, different provenance: collapsing them kept
        // whichever came first, demo-labelled even though a real notice
        // exists (or the reverse, hiding the demo label).
        val demo = notice("", "Exams").copy(title = "Same", isDemo = true)
        val real = notice("", "Exams").copy(title = "Same", isDemo = false)
        val visible = listOf(demo, real).visibleNotices(demoAccount = true)
        assertEquals(2, visible.size)
        assertEquals(2, visible.map { it.id }.distinct().size)
    }
}
