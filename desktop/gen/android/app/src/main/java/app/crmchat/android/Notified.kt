package app.crmchat.android

import android.content.Context

/**
 * Up to when the person has had a registration's messages, on screen or as
 * notifications (Unix seconds). A push wakes the account, and what is unread
 * from before this is not news (`woke` in desktop/src/notifier.rs): a chat
 * nobody opened for years would come up again with every push.
 */
object Notified {
  private const val PREFERENCES = "notified"
  private const val LEFT = "left"

  private fun preferences(context: Context) =
    context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)

  /** The app left the screen, where the page shows the messages itself. */
  fun left(context: Context) {
    preferences(context).edit().putLong(LEFT, System.currentTimeMillis() / 1000).apply()
  }

  /**
   * The later of the two; 0 when the app was never on screen since this came.
   * `late` seconds before the newest notification still count as after it: a
   * message may come after a newer one.
   */
  fun since(context: Context, instance: String, late: Long = 0): Long =
    maxOf(preferences(context).getLong(LEFT, 0), preferences(context).getLong(instance, 0) - late)

  /** Notifications were shown for messages up to `newest` (0: for none). */
  fun until(context: Context, instance: String, newest: Long) {
    if (newest > preferences(context).getLong(instance, 0)) {
      preferences(context).edit().putLong(instance, newest).apply()
    }
  }
}
