package mitaoemate

import android.appwidget.AppWidgetProviderInfo
import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class WidgetRedactionTest {
    @Test
    fun keyguardInstanceIsAlwaysRedacted() {
        // Even a snapshot drawn while unlocked is what the lock screen later shows.
        assertTrue(redactWidget(AppWidgetProviderInfo.WIDGET_CATEGORY_KEYGUARD))
        assertTrue(
            redactWidget(
                AppWidgetProviderInfo.WIDGET_CATEGORY_HOME_SCREEN or AppWidgetProviderInfo.WIDGET_CATEGORY_KEYGUARD,
            ),
        )
    }

    @Test
    fun homeScreenInstanceStaysReadable() {
        assertFalse(redactWidget(AppWidgetProviderInfo.WIDGET_CATEGORY_HOME_SCREEN))
    }

    @Test
    fun unlabelledOrUnknownHostIsAlwaysRedacted() {
        // Fail-closed: an unidentified host may be a keyguard, and its snapshot
        // persists past locking, so unlocked renders redact too.
        assertTrue(redactWidget(0))
        assertTrue(redactWidget(-1))
        assertTrue(redactWidget(AppWidgetProviderInfo.WIDGET_CATEGORY_SEARCHBOX))
        // Home-screen bit set alongside any other host still redacts: only
        // the exact home-screen category is positively identified.
        assertTrue(
            redactWidget(
                AppWidgetProviderInfo.WIDGET_CATEGORY_HOME_SCREEN or AppWidgetProviderInfo.WIDGET_CATEGORY_SEARCHBOX,
            ),
        )
    }

    @Test
    fun onlyHomePreviewShowsDemoData() {
        assertTrue(previewRedacted(AppWidgetProviderInfo.WIDGET_CATEGORY_KEYGUARD))
        assertTrue(
            previewRedacted(
                AppWidgetProviderInfo.WIDGET_CATEGORY_HOME_SCREEN or AppWidgetProviderInfo.WIDGET_CATEGORY_KEYGUARD,
            ),
        )
        assertTrue(previewRedacted(0))
        assertTrue(previewRedacted(-1))
        assertTrue(previewRedacted(AppWidgetProviderInfo.WIDGET_CATEGORY_SEARCHBOX))
        assertTrue(
            previewRedacted(
                AppWidgetProviderInfo.WIDGET_CATEGORY_HOME_SCREEN or AppWidgetProviderInfo.WIDGET_CATEGORY_SEARCHBOX,
            ),
        )
        assertFalse(previewRedacted(AppWidgetProviderInfo.WIDGET_CATEGORY_HOME_SCREEN))
    }
}
