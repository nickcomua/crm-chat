package app.crmchat.android

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.os.SystemClock

/**
 * The app lock (web/src/appLock.ts) as notifications see it: [hidesWords]
 * is all they ask. The page says how it stands; without the page the app is
 * locked, as it opens shut. Android stops the page's clock when the app is
 * left, so the minutes until it locks itself are counted here too.
 */
object AppLock {
  private const val PREFERENCES = "app-lock"
  private const val HIDES = "hides-words"

  private val main = Handler(Looper.getMainLooper())

  /** The page is there and unlocked. */
  private var open = false

  /** The lock's minutes; 0: as soon as the app is left, -1: never by itself. */
  private var idle = -1

  /** When the app was left, while it is away. */
  private var leftAt: Long? = null

  /** Whether a notification may say no name and no text now. */
  @Synchronized
  fun hidesWords(context: Context): Boolean =
    preferences(context).getBoolean(HIDES, false) && (!open || overdue())

  private fun overdue(): Boolean {
    val since = leftAt ?: return false
    return idle >= 0 && SystemClock.elapsedRealtime() - since >= idle * 60_000L
  }

  /** The page's word. */
  fun told(context: Context, hides: Boolean, locked: Boolean, minutes: Int) {
    synchronized(this) {
      preferences(context).edit().putBoolean(HIDES, hides).apply()
      open = !locked
      idle = minutes
    }
    hideShown(context)
  }

  fun left(context: Context) {
    val wait = synchronized(this) {
      leftAt = SystemClock.elapsedRealtime()
      idle
    }
    if (wait >= 0) {
      main.postDelayed({ hideShown(context) }, wait * 60_000L + 1)
    }
  }

  @Synchronized
  fun back() {
    // The page looks at its own clock, and says when it is locked.
    leftAt = null
  }

  /** The page is gone. */
  fun closed(context: Context) {
    synchronized(this) { open = false }
    hideShown(context)
  }

  /** What is up already loses its words once the app is locked. */
  private fun hideShown(context: Context) {
    if (hidesWords(context)) {
      Notices.hideWords(context)
    }
  }

  private fun preferences(context: Context) =
    context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)
}
