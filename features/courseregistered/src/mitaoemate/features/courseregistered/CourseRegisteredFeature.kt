package mitaoemate.features.courseregistered

import com.composables.icons.lucide.BookOpen
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.Feature

/**
 * Registered courses, read-only display of the ERP Course Registered
 * page as printed: there is no register/submit button, form or
 * payment path here, and the Registration Slip is an affordance
 * flag only — no slip URL or download target exists on the record,
 * so nothing here opens or downloads it. Data comes through
 * CourseRegisteredPage: the bridge record for a real account, the
 * labelled demo bundle only on the demo account.
 */
val courseRegisteredFeature = Feature(
    id = "course-registered",
    label = "Registered courses",
    icon = Lucide.BookOpen,
) { CourseRegisteredPage() }
