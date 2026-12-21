package mitaoemate.features.admitcard

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

class AdmitCardGateTest {
    @Test
    fun demoCardIsGatedToDemoAccount() {
        assertEquals(mockAdmitCard, mockAdmitCard.visibleAdmitCard(demoAccount = true))
        assertNull(mockAdmitCard.visibleAdmitCard(demoAccount = false))
        val real = mockAdmitCard.copy(isDemo = false)
        assertEquals(real, real.visibleAdmitCard(demoAccount = false))
        assertNull((null as AdmitCardData?).visibleAdmitCard(demoAccount = false))
    }
}
