package mitaoemate.features.docs

import com.composables.icons.lucide.Files
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.Feature

/** Docs: files the student saved from ERP or imported, kept on this phone. */
val docsFeature = Feature("docs", "Docs", Lucide.Files, detail = { DocViewer(it) }) { DocsScreen() }
