package app.crmchat.android

import android.app.AlarmManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.util.Log
import java.util.concurrent.Executors
import org.json.JSONObject

/**
 * Reminders (desktop/src/later.rs): shows the due ones and sets an alarm
 * for the next. The alarm fires with the app closed; it needs no
 * permission, so Android may hold it back (`check` says how long). While
 * the app is open the page asks at the exact time (`checkReminders`), and
 * one missed altogether shows at the next start.
 */
object Reminders {
  private const val LATE_AT_MOST_MS = 10 * 60 * 1000L
  private const val ALARM = 1
  private const val ALARM_IDLE = 2

  private val worker = Executors.newSingleThreadExecutor()

  /**
   * Shows what is due and sets the alarms for the next one: one that comes
   * within 10 minutes of its time on a phone in use, and one that also
   * comes while the phone sleeps (Doze), up to an hour late. Then `done`.
   */
  fun check(context: Context, done: () -> Unit = {}) {
    val app = context.applicationContext
    worker.execute {
      try {
        val answer = JSONObject(TelegramPush.dueReminders(app.applicationInfo.dataDir))
        if (answer.has("error")) {
          Log.e(Pushes.LOG_TAG, "crm-chat: reminders: ${answer.optString("error").take(120)}")
          return@execute
        }
        val due = answer.optJSONArray("due")
        for (index in 0 until (due?.length() ?: 0)) {
          val reminder = due?.optJSONObject(index) ?: continue
          Notices.remind(
            app,
            reminder.optString("opens"),
            reminder.optString("title"),
            reminder.optString("line"),
          )
        }
        alarm(app, answer.optLong("next", 0))
      } catch (error: Exception) {
        Log.e(Pushes.LOG_TAG, "crm-chat: reminders: ${error.javaClass.simpleName}")
      } finally {
        done()
      }
    }
  }

  /** Sets the alarms for `next` (Unix seconds); 0 takes them down. */
  private fun alarm(context: Context, next: Long) {
    val alarms = context.getSystemService(AlarmManager::class.java) ?: return
    val soon = pending(context, ALARM)
    val idle = pending(context, ALARM_IDLE)
    if (next == 0L) {
      alarms.cancel(soon)
      alarms.cancel(idle)
      return
    }
    val at = next * 1000
    alarms.setWindow(AlarmManager.RTC_WAKEUP, at, LATE_AT_MOST_MS, soon)
    if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.M) {
      alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, idle)
    }
  }

  private fun pending(context: Context, request: Int): PendingIntent =
    PendingIntent.getBroadcast(
      context,
      request,
      Intent(context, ReminderReceiver::class.java),
      PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
    )
}

/** A reminder's alarm, or the phone started: alarms do not outlive that. */
class ReminderReceiver : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    val result = goAsync()
    Reminders.check(context) { result.finish() }
  }
}
