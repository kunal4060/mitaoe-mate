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
    override fun openExternal(doc: Doc, flow: String): Boolean {
        val path = Docs.pathOf(doc) ?: error("not saved")
        val mime = Docs.mimeOf(doc.file)
        return Platform.actions.openFile(path, mime).also { opened ->
            if (!opened) Log.info("ui.coursepage", "no viewer", flow, mapOf("mime" to mime))
        }
    }
}
