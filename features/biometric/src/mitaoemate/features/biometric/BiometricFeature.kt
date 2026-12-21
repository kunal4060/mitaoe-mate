package mitaoemate.features.biometric

import com.composables.icons.lucide.FingerprintPattern
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.Feature

val biometricFeature = Feature("biometric", "Biometric", Lucide.FingerprintPattern) { BiometricScreen() }
