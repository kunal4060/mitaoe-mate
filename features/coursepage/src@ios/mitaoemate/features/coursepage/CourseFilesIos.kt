package mitaoemate.features.coursepage

import androidx.compose.runtime.Composable
import mitaoemate.core.Doc
import mitaoemate.core.FileLink
import mitaoemate.data.Docs
import mitaoemate.observability.Log
import mitaoemate.platform.Platform

@Composable
internal actual fun rememberCourseFilePlatform(): CourseFilePlatform = IosCourseFilePlatform

private object IosCourseFilePlatform : CourseFilePlatform {
    override suspend fun download(
        id: String,
        source: String,
        flow: String,
        reuse: Boolean,
        link: suspend () -> FileLink,
    ): Pair<Doc, Boolean> = Docs.download(id, source, flow, reuse, link)

    /** Quick Look, whose share button also reaches the apps that open the file. */
    override suspend fun openExternal(doc: Doc, flow: String): Boolean {
        val mime = Docs.mimeOf(doc.file)
        // Null while the doc is still moving to its folder: it is saved, so report
        // "no viewer" ("Saved to Docs") instead of failing a download that succeeded.
        val path = Docs.pathOf(doc) ?: run {
            Log.info("ui.coursepage", "not shareable yet", flow, mapOf("mime" to mime))
            return false
        }
        return Platform.actions.openFile(path, mime).also { opened ->
            if (!opened) Log.info("ui.coursepage", "no viewer", flow, mapOf("mime" to mime))
        }
    }
}
