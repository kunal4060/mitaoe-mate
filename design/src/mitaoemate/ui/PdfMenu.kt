package mitaoemate.ui

import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import com.composables.icons.lucide.FileText
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Printer
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import mitaoemate.data.AppScope
import mitaoemate.data.attempt
import mitaoemate.observability.Log
import mitaoemate.observability.flow
import mitaoemate.platform.Platform
import mitaoemate.platform.isMissingPlatformApi

// Process-wide, not remembered: the export runs on AppScope past this menu's
// disposal (leaving for a feature with no PDF removes PdfMenu), and a fresh
// menu's remembered busy=false let a second export race the first's sheet.
private var pdfExportBusy by mutableStateOf(false)

@Composable
fun PdfMenu(feature: String, open: Boolean, onDismiss: () -> Unit, build: suspend (flow: String) -> String?) {
    // Building can take a while and the menu can be reopened meanwhile: one export
    // at a time, or two share/print sheets race each other.
    val busy = pdfExportBusy
    fun export(print: Boolean) {
        onDismiss()
        if (pdfExportBusy) return
        pdfExportBusy = true
        // AppScope, not the composition scope: leaving the screen mid-build cancelled
        // the export the student had just asked for, silently (no share sheet, no toast).
        AppScope.launch {
            // Which stage a platform Error came from: the outer catch used to
            // blame share/print (and toast "Couldn't open that") even when the
            // build itself hit the missing API.
            var stage = "build"
            try {
                flow("$feature.pdf") { f ->
                    val path = attempt {
                        withContext(Dispatchers.IO) { build(f) }
                    }.getOrElse { e ->
                        Log.warn("ui.$feature", "pdf failed: ${e::class.simpleName}", f)
                        return@flow showToast("Couldn't make the PDF", "Please try again.")
                    }
                    if (path == null) return@flow showToast("Nothing to export yet", "Try again once the page has loaded.")
                    // The size is only a log field: its failure must not kill the export.
                    // A measured 0 is different: the file is missing, empty, or
                    // outside the staged root, and share/print then refuse it
                    // silently (Unit, no sheet, no error) — say so instead.
                    val measured = attempt { Platform.pdf.fileSize(path) }.getOrNull()
                    if (measured == 0L) return@flow showToast("Couldn't make the PDF", "Please try again.")
                    val bytes = measured ?: 0L
                    Log.info("ui.$feature", "pdf", f, mapOf("how" to if (print) "print" else "share", "bytes" to "$bytes"))
                    stage = if (print) "print" else "share"
                    attempt { if (print) Platform.pdf.print(path) else Platform.pdf.share(path) }.onFailure {
                        Log.warn("ui.$feature", "pdf ${if (print) "print" else "share"} failed: ${it::class.simpleName}", f)
                        showToast("Couldn't open that", "Please try again.")
                    }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                // attempt() above already toasted ordinary Exceptions; what reaches
                // here is a platform Error (an OEM-missing build/share/print API) — say so
                // instead of vanishing into AppScope's uncaught-error log.
                if (!e.isMissingPlatformApi()) throw e
                Log.warn("ui.$feature", "pdf $stage unavailable: ${e::class.simpleName}")
                if (stage == "build") showToast("Couldn't make the PDF", "Please try again.")
                else showToast("Couldn't open that", "Please try again.")
            } finally {
                pdfExportBusy = false
            }
        }
    }
    DropdownMenu(open, onDismiss, Modifier.testTag("$feature.pdf")) {
        DropdownMenuItem({ Text("Share as PDF") }, { export(false) }, Modifier.testTag("$feature.pdf.share"), leadingIcon = { Icon(Lucide.FileText, null) }, enabled = !busy)
        DropdownMenuItem({ Text("Print") }, { export(true) }, Modifier.testTag("$feature.pdf.print"), leadingIcon = { Icon(Lucide.Printer, null) }, enabled = !busy)
    }
}
