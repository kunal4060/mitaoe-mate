package mitaoemate.features.mentor

import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.User
import mitaoemate.ui.Feature

/**
 * Mentor: the ERP Mentor-Mentee tab as generic titled sections of
 * label/value fields, read as printed and read-only — no mentor
 * messaging, cabin hours or contact action is assumed or offered
 * (docs/SCREENS.md, Mentor). Data comes through MentorPage: the
 * bridge record for a real account, the labelled demo bundle only
 * on the demo account.
 */
val mentorFeature = Feature(id = "mentor", label = "Mentor", icon = Lucide.User) { MentorPage() }
