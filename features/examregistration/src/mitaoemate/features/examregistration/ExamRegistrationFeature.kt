package mitaoemate.features.examregistration

import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.SquareCheckBig
import mitaoemate.ui.Feature

/**
 * Exam registration is read-only display of the ERP grid as printed:
 * there is no register/submit button, form or payment path here or
 * anywhere in the app; registering stays on the ERP itself.
 */
val examRegistrationFeature =
    Feature("exam-registration", "Exam registration", Lucide.SquareCheckBig) {
        ExamRegistrationPage()
    }
