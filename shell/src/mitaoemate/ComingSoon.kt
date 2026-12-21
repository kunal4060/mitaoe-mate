package mitaoemate

import androidx.compose.foundation.layout.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import com.composables.icons.lucide.Construction
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.EmptyView
import mitaoemate.ui.appStrings

@Composable
fun ComingSoon(id: String) {
    val feature = featureById(id)
    // Localised label like More/NavBar; an unknown (stale or forged) route id is
    // never shown raw to the student.
    val label = appStrings.featureLabel(id) ?: feature?.label ?: "This screen"
    Box(Modifier.fillMaxSize(), Alignment.Center) {
        EmptyView(feature?.icon ?: Lucide.Construction, "Coming soon", message = "$label isn't available yet.")
    }
}
