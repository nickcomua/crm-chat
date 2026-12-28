package app.crmchat.android

import android.content.Context

/**
 * The newest message each notification has sounded for, by tag and group. Kept
 * over the app's processes: a message shown by one, over the account's own
 * connection, may wake the next as a push, and is no news then.
 */
object Sounded {
  /** A notice's id, which goes up within a chat, and its time (Unix seconds). */
  data class Mark(val id: Int, val date: Long) {
    /**
     * Whether a notice came after this one. By its time too: Telegram counts
     * its ids anew after a new login.
     */
    fun isBefore(id: Int, date: Long): Boolean = id > this.id || date > this.date
  }

  private const val PREFERENCES = "sounded"

  /** Chats read elsewhere stay here; the oldest go. */
  private const val MOST = 400

  private fun preferences(context: Context) =
    context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)

  private fun mark(kept: Any?): Mark? {
    val (id, date) = (kept as? String)?.split(' ')?.takeIf { it.size == 2 } ?: return null
    return Mark(id.toIntOrNull() ?: return null, date.toLongOrNull() ?: return null)
  }

  fun of(context: Context, key: String): Mark? = mark(preferences(context).getString(key, null))

  fun keep(context: Context, key: String, mark: Mark) {
    val preferences = preferences(context)
    val edit = preferences.edit().putString(key, "${mark.id} ${mark.date}")
    val all = preferences.all
    if (all.size >= MOST) {
      all.entries.sortedBy { mark(it.value)?.date ?: 0 }.take(MOST / 2)
        .filter { it.key != key }.forEach { edit.remove(it.key) }
    }
    edit.apply()
  }

  fun forget(context: Context, key: String) {
    if (preferences(context).contains(key)) {
      preferences(context).edit().remove(key).apply()
    }
  }
}
