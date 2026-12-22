package mitaoemate.features.notices

import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class NoticeReadStateTest {
    // NoticeReadState is a process-wide object, so each test uses its own account
    // names to stay isolated from the others.
    private fun notice(id: String, unread: Boolean = true, isDemo: Boolean = false) = Notice(
        id = id,
        title = "Title",
        source = "Source",
        date = "21 Dec 2026",
        group = "Today",
        category = "General",
        body = listOf("Body"),
        unread = unread,
        isDemo = isDemo,
    )

    @Test
    fun demoReadDoesNotSuppressSameIdForAnotherAccount() {
        val demo = notice("n1", isDemo = true)
        NoticeReadState.markRead("demo-read-scope", demo.id)
        assertFalse(NoticeReadState.isUnread("demo-read-scope", demo))
        // A real notice reusing the demo-read ID stays unread after an account switch.
        val real = notice("n1")
        assertTrue(NoticeReadState.isUnread("real-read-scope", real))
        // Switching back keeps the first account's read state.
        assertFalse(NoticeReadState.isUnread("demo-read-scope", demo))
    }

    @Test
    fun markAllReadIsScopedToItsAccount() {
        val notices = listOf(notice("a1"), notice("a2"))
        NoticeReadState.markAllRead("mark-all-scope", notices)
        assertTrue(notices.none { NoticeReadState.isUnread("mark-all-scope", it) })
        assertTrue(notices.all { NoticeReadState.isUnread("mark-all-other", it) })
    }

    @Test
    fun signedOutNeitherInheritsNorSeedsReadState() {
        val notice = notice("s1")
        NoticeReadState.markRead("signed-out-scope", notice.id)
        assertTrue(NoticeReadState.isUnread(null, notice))
        NoticeReadState.markRead(null, "s2")
        NoticeReadState.markAllRead(null, listOf(notice("s3")))
        assertTrue(NoticeReadState.isUnread("signed-out-scope", notice("s2")))
        assertTrue(NoticeReadState.isUnread("signed-out-scope", notice("s3")))
    }

    @Test
    fun usernameIdentityIsCaseInsensitive() {
        val notice = notice("c1")
        NoticeReadState.markRead("CaseScope", notice.id)
        assertFalse(NoticeReadState.isUnread("casescope", notice))
        assertTrue(NoticeReadState.isUnread("casescope-other", notice))
    }

    @Test
    fun alreadyReadNoticeIsNeverUnread() {
        assertFalse(NoticeReadState.isUnread("never-unread-scope", notice("r1", unread = false)))
        assertFalse(NoticeReadState.isUnread(null, notice("r1", unread = false)))
    }

    @Test
    fun markAllReadDoesNotSeedAlreadyReadIds() {
        // Seeding read state for an already-read notice's id would
        // suppress a later, genuinely unread notice reusing that id.
        NoticeReadState.markAllRead("seed-scope", listOf(notice("seed1", unread = false)))
        assertTrue(NoticeReadState.isUnread("seed-scope", notice("seed1", unread = true)))
    }
}
