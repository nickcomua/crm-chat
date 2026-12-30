package app.crmchat.android

import android.annotation.TargetApi
import android.app.Notification
import android.app.NotificationManager
import android.content.Context
import android.os.Build

/**
 * Posts the chats' notifications and takes them down, one at a time, so that
 * one that only changes its looks ([change]) does not come back after it was
 * taken down. Android takes them down a moment after it is asked, and until
 * then says that they are up.
 */
object NoticePosts {
  /** Taken down by the app, and not shown again since. */
  private val down = HashSet<Pair<String?, Int>>()

  private fun manager(context: Context) = context.getSystemService(NotificationManager::class.java)

  /** Without the permission Android shows nothing. */
  @Synchronized
  fun show(context: Context, tag: String?, id: Int, notification: Notification) {
    down.remove(tag to id)
    manager(context).notify(tag, id, notification)
  }

  @Synchronized
  fun cancel(context: Context, tag: String?, id: Int) {
    down.add(tag to id)
    manager(context).cancel(tag, id)
  }

  /**
   * Puts what `make` makes of a notification in its place, if it is up and
   * still is once that is made: not taken down by the app or the person, and
   * not a newer one. `make` may take its time; none leaves it.
   */
  @TargetApi(Build.VERSION_CODES.M)
  fun change(context: Context, tag: String?, id: Int, make: (Notification) -> Notification?): Boolean {
    val before = up(context, tag, id) ?: return false
    val made = make(before.notification) ?: return false
    synchronized(this) {
      if ((tag to id) in down || up(context, tag, id)?.postTime != before.postTime) {
        return false
      }
      manager(context).notify(tag, id, made)
      return true
    }
  }

  @TargetApi(Build.VERSION_CODES.M)
  private fun up(context: Context, tag: String?, id: Int) =
    manager(context).activeNotifications.firstOrNull { it.tag == tag && it.id == id }
}
