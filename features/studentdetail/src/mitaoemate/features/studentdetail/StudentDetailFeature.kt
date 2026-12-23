package mitaoemate.features.studentdetail

import com.composables.icons.lucide.FileText
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.Feature

/**
 * Student detail: the ERP Student Complete Detail tabs as generic
 * titled sections of label/value fields, display-only. This is
 * privacy-sensitive identity data for the signed-in account only —
 * the feature deliberately offers no share, export or PDF action
 * ([Feature.pdf] stays null), so nothing here can send the record
 * off the device. Data comes through StudentDetailPage: the bridge
 * record for a real account, the labelled demo bundle only on the
 * demo account.
 */
val studentDetailFeature = Feature(
    id = "student-detail",
    label = "Student detail",
    icon = Lucide.FileText,
) { StudentDetailPage() }
