package mitaoemate.data

import mitaoemate.core.Doc
import mitaoemate.core.MessTable

// shortcut: iOS doesn't unzip spreadsheets; port Spreadsheet.kt (zlib, NSXMLParser) when the mess menu comes to iOS.
actual fun messTables(doc: Doc): List<MessTable> = throw UnsupportedOperationException("spreadsheets can't be read on iOS yet")
