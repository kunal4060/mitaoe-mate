package mitaoemate.data

import java.io.File
import mitaoemate.core.Doc
import mitaoemate.core.MessTable

actual fun messTables(doc: Doc): List<MessTable> = Docs.withFile(doc, ::readSpreadsheet).map { (name, rows) -> MessTable(name, rows) }

fun messTables(file: File): List<MessTable>? = attempt { readSpreadsheet(file) }.getOrNull()?.map { (name, rows) -> MessTable(name, rows) }
