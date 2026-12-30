package app.crmchat.android

import android.app.Notification
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.SystemClock
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.RemoteInput
import androidx.core.app.ServiceCompat
import java.util.concurrent.Executors
import org.json.JSONObject

/**
 * Runs what a push or a notification's button asks of the networks'
 * clients, one at a time. A client may have to open the account and reach
 * its network first, which takes seconds, so this is a foreground service
 * while it works: otherwise Android may freeze the app's process as soon as
 * the distributor lets go of it. The distributor raises the app to the
 * foreground for a push (UnifiedPush's RaiseToForegroundService), which is
 * what allows starting it then; a button is a tap.
 *
 * Work names an account by its registration ([Pushes.Instance]): the
 * Telegram account's id, or `network:account` for the others.
 */
class PushWork : Service() {
  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    goForeground()
    LiveNotices.start(this)
    val job = intent?.let { job(this, it) }
    worker.execute {
      try {
        job?.run()
      } finally {
        end(startId)
      }
    }
    return START_NOT_STICKY
  }

  /**
   * The work is done: the app may stop, once Telegram's client has let go of
   * what it holds back. It waits half a minute with a notification while the
   * account is online in another app, which may show the message itself.
   */
  private fun end(startId: Int) {
    if (!holds()) {
      stopSelfResult(startId)
      return
    }
    val app = applicationContext
    Thread {
      try {
        val until = SystemClock.elapsedRealtime() + HELD_MS
        while (holds() && SystemClock.elapsedRealtime() < until) {
          Thread.sleep(500)
        }
        telegram(app)
      } finally {
        stopSelfResult(startId)
      }
    }.start()
  }

  /** Whether Telegram has notifications to come; not a reason to open it. */
  private fun holds(): Boolean = TelegramPush.holds()

  private fun goForeground() {
    Notices.channels(this)
    val notification: Notification = NotificationCompat.Builder(this, Notices.WORK_CHANNEL)
      .setSmallIcon(R.drawable.ic_notification)
      .setContentTitle(Words.say(this, "Checking for messages"))
      .setPriority(NotificationCompat.PRIORITY_MIN)
      .setSilent(true)
      .build()
    val type = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
      ServiceInfo.FOREGROUND_SERVICE_TYPE_REMOTE_MESSAGING
    } else {
      0
    }
    try {
      ServiceCompat.startForeground(this, WORK_NOTIFICATION, notification, type)
    } catch (error: Exception) {
      // Not allowed now: the work runs anyway, for as long as Android lets it.
      Log.e(Pushes.LOG_TAG, "crm-chat: could not run in the foreground: ${error.javaClass.simpleName}")
    }
  }

  /**
   * What a notification's buttons are for: a chat of the registration
   * `instance`. `all`, where several of one's own accounts have the chat, is
   * its name for all of them.
   */
  class About(val instance: String, val group: Int, val chat: String, val all: String?)

  companion object {
    /** Told after a reply or "mark read" went through (MainActivity). */
    @Volatile var readHere: (() -> Unit)? = null

    private const val ACTION_PUSH = "app.crmchat.android.PUSH"
    private const val ACTION_FCM = "app.crmchat.android.FCM"
    private const val ACTION_REPLY = "app.crmchat.android.REPLY"
    private const val ACTION_READ = "app.crmchat.android.READ"
    private const val EXTRA_INSTANCE = "account"
    private const val EXTRA_PAYLOAD = "payload"
    private const val EXTRA_GROUP = "group"
    private const val EXTRA_CHAT = "chat"
    private const val EXTRA_ALL = "all"
    const val REPLY_KEY = "text"
    private const val WORK_NOTIFICATION = 1

    /** Telegram holds a notification back for 30 seconds at most. */
    private const val HELD_MS = 45_000L

    /** Shows what changed in Telegram's notifications. */
    private fun telegram(context: Context) = Notices.turn(Pushes.TELEGRAM) {
      Notices.show(context, TelegramPush.notices(context.applicationInfo.dataDir), Pushes.TELEGRAM)
    }

    /** One at a time, in the order they came. */
    private val worker = Executors.newSingleThreadExecutor()

    private fun dataDir(context: Context): String = context.applicationInfo.dataDir

    /**
     * A push for the registration `instance`: its decrypted payload, or ""
     * (not decrypted) to wake the account and see what came.
     */
    fun push(context: Context, instance: String, payload: String) {
      val intent = Intent(context, PushWork::class.java)
        .setAction(ACTION_PUSH)
        .putExtra(EXTRA_INSTANCE, instance)
        .putExtra(EXTRA_PAYLOAD, payload)
      try {
        androidx.core.content.ContextCompat.startForegroundService(context, intent)
      } catch (error: Exception) {
        // Android refused a foreground start: do it here, while it lets us.
        Log.e(Pushes.LOG_TAG, "crm-chat: push work in the background: ${error.javaClass.simpleName}")
        job(context, intent)?.let { worker.execute(it) }
      }
    }

    /**
     * An FCM push from Telegram, its data as JSON: TDLib finds the account
     * it is for. Play Services lets a high-priority push start this
     * foreground service.
     */
    fun fcm(context: Context, payload: String) {
      val intent = Intent(context, PushWork::class.java)
        .setAction(ACTION_FCM)
        .putExtra(EXTRA_PAYLOAD, payload)
      try {
        androidx.core.content.ContextCompat.startForegroundService(context, intent)
      } catch (error: Exception) {
        Log.e(Pushes.LOG_TAG, "crm-chat: FCM push work in the background: ${error.javaClass.simpleName}")
        job(context, intent)?.let { worker.execute(it) }
      }
    }

    /** Where the registration's pushes go now ("" when the distributor dropped it). */
    fun address(context: Context, instance: String, endpoint: String, p256dh: String, auth: String) {
      val data = dataDir(context)
      val (network, account) = Pushes.instance(instance)
      worker.execute {
        val error = if (network == Pushes.TELEGRAM) {
          TelegramPush.address(data, account, endpoint, p256dh, auth)
        } else {
          TelegramPush.networkAddress(data, network, account, endpoint, p256dh, auth)
        }
        val what = if (endpoint.isEmpty()) "removed" else "saved"
        if (error.isNotEmpty()) {
          Log.e(Pushes.LOG_TAG, "crm-chat: $network push address not $what: $error")
        } else {
          Log.i(Pushes.LOG_TAG, "crm-chat: $network push address $what")
        }
      }
    }

    /** Shows what changed while the app was open: messages read there, say. */
    fun refresh(context: Context) {
      val app = context.applicationContext
      worker.execute {
        telegram(app)
        Notices.takeDownSeen(app)
      }
    }

    /** The page read chats on this device only: no network says so. */
    fun seen(context: Context) {
      val app = context.applicationContext
      worker.execute { Notices.takeDownSeen(app) }
    }

    /** The Reply button's intent; the text comes through RemoteInput. */
    fun replyIntent(context: Context, about: About, request: Int): PendingIntent =
      buttonIntent(context, ACTION_REPLY, about, request, mutable = true)

    fun readIntent(context: Context, about: About, request: Int): PendingIntent =
      buttonIntent(context, ACTION_READ, about, request, mutable = false)

    private fun buttonIntent(
      context: Context,
      action: String,
      about: About,
      request: Int,
      mutable: Boolean,
    ): PendingIntent {
      val intent = Intent(context, PushWork::class.java)
        .setAction(action)
        .putExtra(EXTRA_INSTANCE, about.instance)
        .putExtra(EXTRA_GROUP, about.group)
        .putExtra(EXTRA_CHAT, about.chat)
        .putExtra(EXTRA_ALL, about.all)
      // RemoteInput fills the reply into the intent, so that one is mutable.
      val flags = PendingIntent.FLAG_UPDATE_CURRENT or
        if (mutable && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
          PendingIntent.FLAG_MUTABLE
        } else if (mutable) {
          0
        } else {
          PendingIntent.FLAG_IMMUTABLE
        }
      return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
        PendingIntent.getForegroundService(context, request, intent, flags)
      } else {
        PendingIntent.getService(context, request, intent, flags)
      }
    }

    /** A push for a network other than Telegram: shows it, then what came. */
    private fun woken(
      context: Context,
      network: String,
      account: String,
      instance: String,
      payload: String,
      started: Long,
    ) {
      if (Pushes.isSilent(context, account)) {
        return
      }
      val data = dataDir(context)
      // What the push says shows now, before the account connects.
      val pushed = if (payload.isEmpty()) {
        emptySet()
      } else {
        Notices.show(context, TelegramPush.networkPushed(data, network, account, payload), network, add = true, again = false)
      }
      if (pushed.isNotEmpty()) {
        Log.i(Pushes.LOG_TAG, "crm-chat: $network push shown in ${System.currentTimeMillis() - started} ms")
      }
      // What came since the app was on screen, or last notified: a
      // chat left unread before that is not news. What is read by now
      // goes, but not one just shown (the network may not count it yet).
      val since = Notified.since(context, instance)
      val answer = TelegramPush.wake(data, network, account, since)
      val told = try {
        JSONObject(answer)
      } catch (error: Exception) {
        JSONObject()
      }
      val unread = told.optJSONArray("unread")
      if (unread == null) {
        // An error says nothing about what is read: leave what is up.
        Notices.show(context, answer, network)
      } else {
        val keep = pushed + (0 until unread.length()).map { unread.optInt(it) }
        Notices.show(context, answer, network, instance, keep, again = false)
        Notified.until(context, instance, told.optLong("newest"))
      }
    }

    /** What an intent asks for, as work for [worker]. */
    private fun job(context: Context, intent: Intent): Runnable? {
      val app = context.applicationContext
      val data = dataDir(app)
      if (intent.action == ACTION_FCM) {
        val payload = intent.getStringExtra(EXTRA_PAYLOAD) ?: return null
        return Runnable {
          val started = System.currentTimeMillis()
          Notices.turn(Pushes.TELEGRAM) {
            Notices.show(app, TelegramPush.fcmPush(data, payload), Pushes.TELEGRAM)
          }
          Log.i(Pushes.LOG_TAG, "crm-chat: telegram FCM push handled in ${System.currentTimeMillis() - started} ms")
        }
      }
      val instance = intent.getStringExtra(EXTRA_INSTANCE) ?: return null
      val (network, account) = Pushes.instance(instance)
      val telegram = network == Pushes.TELEGRAM
      val group = intent.getIntExtra(EXTRA_GROUP, 0)
      val chat = intent.getStringExtra(EXTRA_CHAT).orEmpty()
      val all = intent.getStringExtra(EXTRA_ALL)
      val tag = if (all != null) Notices.ALL else instance
      return when (intent.action) {
        ACTION_PUSH -> {
          val payload = intent.getStringExtra(EXTRA_PAYLOAD) ?: return null
          Runnable {
            val started = System.currentTimeMillis()
            Notices.turn(network) {
              if (telegram) {
                Notices.show(app, TelegramPush.process(data, account, payload), network)
              } else {
                woken(app, network, account, instance, payload, started)
              }
            }
            Log.i(Pushes.LOG_TAG, "crm-chat: $network push handled in ${System.currentTimeMillis() - started} ms")
          }
        }
        ACTION_REPLY -> {
          val text = RemoteInput.getResultsFromIntent(intent)
            ?.getCharSequence(REPLY_KEY)?.toString().orEmpty()
          Runnable {
            if (text.isBlank()) {
              return@Runnable
            }
            val error = if (all != null) {
              TelegramPush.allReply(data, network, all, text)
            } else if (telegram) {
              TelegramPush.reply(data, account, group, text)
            } else {
              TelegramPush.networkReply(data, network, account, chat, text)
            }
            if (error.isEmpty()) {
              Notices.answered(app, tag, group)
              readHere?.invoke()
            } else {
              Log.e(Pushes.LOG_TAG, "crm-chat: the $network reply was not sent: $error")
              Notices.failed(app, tag, group, Words.say(app, "Could not send your reply"))
            }
            if (telegram) {
              telegram(app)
            }
          }
        }
        ACTION_READ -> {
          Runnable {
            val error = if (all != null) {
              TelegramPush.allRead(data, network, all)
            } else if (telegram) {
              TelegramPush.read(data, account, group, chat)
            } else {
              TelegramPush.networkRead(data, network, account, chat)
            }
            if (error.isEmpty()) {
              Notices.cancel(app, tag, group)
              readHere?.invoke()
            } else {
              Log.e(Pushes.LOG_TAG, "crm-chat: could not mark the $network chat read: $error")
            }
            if (telegram) {
              telegram(app)
            }
          }
        }
        else -> null
      }
    }
  }
}
