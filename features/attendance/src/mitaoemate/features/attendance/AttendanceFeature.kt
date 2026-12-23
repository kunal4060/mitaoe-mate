package mitaoemate.features.attendance

import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.UserCheck
import mitaoemate.ui.Feature

val attendanceFeature = Feature(
    "attendance",
    "Attendance",
    Lucide.UserCheck,
    detail = { item -> if (item == ATTENDANCE_GUIDE) AttendanceGuide() else AttendanceDetailPage(item) },
) { AttendancePage() }
