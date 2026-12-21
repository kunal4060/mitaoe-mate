package mitaoemate.data

/** The app's one download folder, where saved files (ERP downloads, course page files, outing passes) land for the student. */
expect object Downloads {
    /** The folder's name for Settings. */
    fun label(): String
}
