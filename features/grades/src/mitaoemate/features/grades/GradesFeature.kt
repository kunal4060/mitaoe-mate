package mitaoemate.features.grades

import com.composables.icons.lucide.GraduationCap
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.Feature

val gradesFeature = Feature("grades", "Grades", Lucide.GraduationCap, pdf = ::gradesPdf) { GradesScreen() }
