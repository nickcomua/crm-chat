package app.crmchat.android

import android.annotation.SuppressLint
import android.app.AlarmManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.ConnectivityManager
import android.net.Network
import android.net.Uri
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.os.SystemClock
import android.provider.Settings
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat
import java.util.concurrent.Executors
import org.json.JSONObject

/**
 * Keeps WhatsApp connected while the app is closed, because WhatsApp sends
 * this app no pushes (docs/plans/android-native-push.md, "WhatsApp in the
 * background"): a foreground service, so Android leaves the process alive,
 * whose thread waits for something to happen (`TelegramPush.news`) and
 * shows what is unread since the app was last on screen.
 *
 * Android may still cut the network off while the phone sleeps (Doze),
 * unless the person lets the app run without battery limits, which
 * [askOnce] asks. An alarm every [LOOK_EVERY_MS] looks all the same, and
 * starts the service again if Android ended it; with the setting off, the
 * alarm is all there is.
 */
class StayConnected : Service() {
  @Volatile private var ended = false
  private var network: ConnectivityManager.NetworkCallback? = null

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    if (!goForeground()) {
      stopSelf()
      return START_NOT_STICKY
    }
    if (!isOn(this) || accounts(this).isEmpty()) {
      stopSelf()
      return START_NOT_STICKY
    }
    if (network == null) {
      watchNetwork()
      Thread(::stay, "crm-chat-stay").start()
      Log.i(Pushes.LOG_TAG, "crm-chat: WhatsApp stays connected")
    }
    return START_STICKY
  }

  override fun onDestroy() {
    ended = true
    network?.let { getSystemService(ConnectivityManager::class.java)?.unregisterNetworkCallback(it) }
    network = null
    super.onDestroy()
  }

  private fun goForeground(): Boolean {
    Notices.channels(this)
    val open = PendingIntent.getActivity(
      this,
      0,
      Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
      PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
    )
    val notification = NotificationCompat.Builder(this, Notices.STAY_CHANNEL)
      .setSmallIcon(R.drawable.ic_notification)
      .setContentTitle(Words.say(this, "Connected to WhatsApp"))
      .setContentText(Words.say(this, "To show new messages at once"))
      .setContentIntent(open)
      .setPriority(NotificationCompat.PRIORITY_MIN)
      .setCategory(NotificationCompat.CATEGORY_SERVICE)
      .setOngoing(true)
      .setSilent(true)
      .build()
    val type = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
      ServiceInfo.FOREGROUND_SERVICE_TYPE_REMOTE_MESSAGING
    } else {
      0
    }
    return try {
      ServiceCompat.startForeground(this, NOTIFICATION, notification, type)
      true
    } catch (error: Exception) {
      Log.e(Pushes.LOG_TAG, "crm-chat: could not stay connected: ${error.javaClass.simpleName}")
      false
    }
  }

  /** Another network (Wi-Fi to mobile data): the old connection is dead. */
  private fun watchNetwork() {
    val manager = getSystemService(ConnectivityManager::class.java) ?: return
    val callback = object : ConnectivityManager.NetworkCallback() {
      private var last: Network? = null

      override fun onAvailable(network: Network) {
        // The first is the one the accounts connected over.
        if (last != null && last != network) {
          worker.execute { reconnect(this@StayConnected) }
        }
        last = network
      }
    }
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
      manager.registerDefaultNetworkCallback(callback)
    } else {
      manager.registerNetworkCallback(android.net.NetworkRequest.Builder().build(), callback)
    }
    network = callback
  }

  private fun stay() {
    val data = applicationInfo.dataDir
    var seen = TelegramPush.news(data, WHATSAPP, 0, 0)
    look(this, catchUp = true)
    while (!ended) {
      val now = TelegramPush.news(data, WHATSAPP, seen, WAIT_SECONDS)
      if (ended || now == seen) {
        continue
      }
      // A message is several events: take them together, and stay awake
      // until its notification is up.
      awake(this) {
        Thread.sleep(SETTLE_MS)
        seen = TelegramPush.news(data, WHATSAPP, 0, 0)
        look(this, catchUp = false)
      }
    }
  }

  companion object {
    private const val WHATSAPP = "whatsapp"
    private const val PREFERENCES = "stay"
    private const val ON = "on"
    private const val SHOW_SINCE = "show-since"

    /** A message may come after a newer one: this much older still shows. */
    private const val LATE_S = 120L
    private const val ASKED = "asked-battery"
    private const val NOTIFICATION = 3
    private const val WAIT_SECONDS = 60
    private const val SETTLE_MS = 300L
    private const val AWAKE_MS = 20_000L
    private const val LOOK_EVERY_MS = 15 * 60 * 1000L

    private val worker = Executors.newSingleThreadExecutor()

    /** The app is on screen: the page shows the messages itself. */
    @Volatile private var shown = false

    private fun preferences(context: Context) =
      context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)

    /** The page's setting (on unless turned off). */
    private fun isOn(context: Context) = preferences(context).getBoolean(ON, true)

    /** The WhatsApp accounts on the phone, as registrations. */
    private fun accounts(context: Context): List<String> =
      Pushes.accounts(context).filter { Pushes.instance(it).network == WHATSAPP }

    fun set(context: Context, on: Boolean) {
      if (isOn(context) != on) {
        preferences(context).edit().putBoolean(ON, on).apply()
      }
      sync(context)
    }

    private fun seconds() = System.currentTimeMillis() / 1000

    /** The app came on screen or left it. */
    fun shown(context: Context, now: Boolean) {
      shown = now
      if (!now) {
        preferences(context).edit().putLong(SHOW_SINCE, seconds()).apply()
        Notified.left(context)
      }
      sync(context)
    }

    /** Starts the service or ends it, and sets the next look. */
    fun sync(context: Context) {
      val app = context.applicationContext
      val any = accounts(app).isNotEmpty()
      alarm(app, any)
      val intent = Intent(app, StayConnected::class.java)
      if (!any || !isOn(app)) {
        app.stopService(intent)
        return
      }
      try {
        ContextCompat.startForegroundService(app, intent)
      } catch (error: Exception) {
        // From the background without the battery exemption: at the next
        // look, or when the app opens.
        Log.e(Pushes.LOG_TAG, "crm-chat: could not stay connected now: ${error.javaClass.simpleName}")
      }
    }

    /**
     * Shows each account's chats that are unread since the app left the
     * screen, and takes down those read meanwhile. `catchUp` connects first.
     * One at a time: the alarm may look while the service does.
     */
    @Synchronized
    private fun look(context: Context, catchUp: Boolean) {
      val since = preferences(context).getLong(SHOW_SINCE, 0)
      if (since == 0L) {
        // Never on screen since this came with an update: from now on.
        preferences(context).edit().putLong(SHOW_SINCE, seconds()).apply()
        return
      }
      var newest = 0L
      for (name in accounts(context)) {
        val account = Pushes.instance(name).account
        val answer = TelegramPush.unread(context.applicationInfo.dataDir, WHATSAPP, account, since, catchUp)
        val json = try {
          JSONObject(answer)
        } catch (error: Exception) {
          JSONObject()
        }
        val unread = json.optJSONArray("unread")
        if (unread == null) {
          // An error says nothing about what is read: leave what is up.
          Notices.show(context, answer, WHATSAPP)
          continue
        }
        val keep = (0 until unread.length()).map { unread.optInt(it) }.toSet()
        // On screen the page shows them; only what was read comes down.
        val fresh = if (shown) "{\"groups\":[]}" else answer
        Notices.show(context, fresh, WHATSAPP, complete = name, keep = keep, again = false)
        newest = maxOf(newest, json.optLong("newest"))
      }
      // So that a new process does not sound again for what was shown.
      if (!shown && newest - LATE_S > since) {
        preferences(context).edit().putLong(SHOW_SINCE, newest - LATE_S).apply()
      }
    }

    /** The alarm: whatever became of the connection, look what is unread. */
    fun alarmed(context: Context, done: () -> Unit) {
      val app = context.applicationContext
      sync(app)
      worker.execute {
        try {
          if (accounts(app).isNotEmpty() && !shown) {
            // Doze had the network off: the connection only looks alive.
            if (!unlimited(app) && isIdle(app)) {
              reconnect(app)
            }
            look(app, catchUp = true)
          }
        } finally {
          done()
        }
      }
    }

    private fun reconnect(context: Context) {
      for (name in accounts(context)) {
        TelegramPush.networkBack(context.applicationInfo.dataDir, WHATSAPP, Pushes.instance(name).account)
      }
    }

    private fun alarm(context: Context, on: Boolean) {
      val alarms = context.getSystemService(AlarmManager::class.java) ?: return
      val pending = PendingIntent.getBroadcast(
        context,
        0,
        Intent(context, StayReceiver::class.java),
        PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
      )
      if (!on) {
        alarms.cancel(pending)
        return
      }
      val at = SystemClock.elapsedRealtime() + LOOK_EVERY_MS
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
        alarms.setAndAllowWhileIdle(AlarmManager.ELAPSED_REALTIME_WAKEUP, at, pending)
      } else {
        alarms.set(AlarmManager.ELAPSED_REALTIME_WAKEUP, at, pending)
      }
    }

    private fun power(context: Context) = context.getSystemService(PowerManager::class.java)

    private fun isIdle(context: Context) =
      Build.VERSION.SDK_INT >= Build.VERSION_CODES.M && power(context)?.isDeviceIdleMode == true

    /** Whether the person lets the app run without battery limits. */
    private fun unlimited(context: Context) =
      Build.VERSION.SDK_INT < Build.VERSION_CODES.M ||
        power(context)?.isIgnoringBatteryOptimizations(context.packageName) == true

    private fun awake(context: Context, work: () -> Unit) {
      val lock = power(context)?.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "crm-chat:whatsapp")
      lock?.acquire(AWAKE_MS)
      try {
        work()
      } finally {
        if (lock?.isHeld == true) {
          lock.release()
        }
      }
    }

    /**
     * Android's own question whether the app may run without battery limits,
     * once, when there is a WhatsApp account to stay connected for. Not a
     * store app, so the store's rule against asking does not apply.
     */
    @SuppressLint("BatteryLife")
    fun askOnce(context: Context) {
      if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M || !isOn(context) || unlimited(context) ||
        preferences(context).getBoolean(ASKED, false) || accounts(context).isEmpty()
      ) {
        return
      }
      preferences(context).edit().putBoolean(ASKED, true).apply()
      try {
        context.startActivity(
          Intent(
            Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS,
            Uri.parse("package:${context.packageName}"),
          ),
        )
      } catch (error: Exception) {
        Log.e(Pushes.LOG_TAG, "crm-chat: no question about the battery: ${error.javaClass.simpleName}")
      }
    }
  }
}

/** The 15-minute look, and the phone's start or the app's update, which end the service. */
class StayReceiver : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    val result = goAsync()
    StayConnected.alarmed(context) { result.finish() }
  }
}
