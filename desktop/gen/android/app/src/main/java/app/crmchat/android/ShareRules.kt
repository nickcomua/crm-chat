package app.crmchat.android

/** What to take of a share (ShareIn.kt), apart from Android's own classes. */
object ShareRules {
  /** As many files as one share brings; the page says how many were left. */
  const val MOST_FILES = 30

  /**
   * Only what another app gives out. A `file:` address, or one of this
   * app's own provider, could name this app's own files: another app would
   * have the person send their sessions away.
   */
  fun foreign(scheme: String?, authority: String?, own: String): Boolean {
    // `10@authority`: another user's or profile's.
    val host = authority.orEmpty().substringAfterLast('@')
    return scheme == "content" && host.isNotEmpty() && host != own && !host.startsWith("$own.")
  }

  /** What a share's addresses are for. */
  class Files<T>(val files: List<T>, val picture: T?, val over: Int)

  /**
   * `streams`: those of EXTRA_STREAM; `clip`: those of its ClipData, where
   * Android copies the former, and where some apps put their files alone.
   * Beside a text and no stream, a picture there only shows what the link
   * is of: the person says whether it goes too.
   */
  fun <T> files(streams: List<T>, clip: List<T>, text: Boolean, textType: Boolean): Files<T> {
    val found = streams.ifEmpty { clip }.distinct()
    if (streams.isEmpty() && text && textType) {
      return Files(emptyList(), found.firstOrNull(), 0)
    }
    return Files(found.take(MOST_FILES), null, maxOf(0, found.size - MOST_FILES))
  }

  /** The texts of a share as one: several notes, one below the other. */
  fun text(extra: List<String>, clip: List<String>): String =
    extra.filter { it.isNotBlank() }.ifEmpty { clip.filter { it.isNotBlank() } }
      .distinct()
      .joinToString("\n")
}
