package mitaoemate.features.feedback

import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.MessageCircle
import mitaoemate.ui.Feature

/**
 * Feedback history, read-only: the Student Feedback Form table's read
 * side as ERP prints it. There is deliberately no submit path here —
 * no button, no form — submitting feedback is a write action and
 * stays with the write hub's separate, disabled seam. Data comes
 * through FeedbackPage: the bridge record for a real account, the
 * labelled demo bundle only on the demo account.
 */
val feedbackFeature = Feature(
    id = "feedback",
    label = "Feedback",
    icon = Lucide.MessageCircle,
) { FeedbackPage() }
