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
 * Keeps the networks in [STAYS] connected while the app is closed: WhatsApp
 * sends this app no pushes, and Messenger none for its encrypted chats
 * (docs/plans/android-native-push.md, "WhatsApp in the background" and
 * "Messenger in the background"). A foreground service, so Android leaves the
 * process alive; what comes then [LiveNotices] shows.
 *
 * Android may still cut the network off while the phone sleeps (Doze),
 * unless the person lets the app run without battery limits, which
 * [askOnce] asks. An alarm every [LOOK_EVERY_MS] looks all the same, and
 * starts the service again if Android ended it; with WhatsApp's setting off,
 * the alarm is all there is for it.
 */
class StayConnected : Service() {
  private var network: ConnectivityManager.NetworkCallback? = null

  /** The accounts the service was last started for. */
  private var stay = emptySet<String>()

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    if (!goForeground()) {
      stopSelf()
      return START_NOT_STICKY
    }
    if (staying(this).isEmpty()) {
      stopSelf()
      return START_NOT_STICKY
    }
    if (network == null) {
      watchNetwork()
      LiveNotices.start(this)
    }
    // Those switched on since are opened too.
    val now = staying(this)
    if (now != stay) {
      stay = now
      worker.execute { look(applicationContext, now) }
      Log.i(Pushes.LOG_TAG, "crm-chat: ${networks(now).joinToString()} stays connected")
    }
    return START_STICKY
  }

  override fun onDestroy() {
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
      .setContentTitle(Words.say(this, title(networks(staying(this)))))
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
          val app = applicationContext
          worker.execute { reconnect(app, staying(app)) }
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

  companion object {
    private const val WHATSAPP = "whatsapp"

    /** The networks that can stay connected, and whether they do unless told. */
    private val STAYS = mapOf(WHATSAPP to true, "messenger" to false)
    private const val PREFERENCES = "stay"

    /** WhatsApp's switch; the others' are `on-<network>`. */
    private const val ON = "on"
    private const val ASKED = "asked-battery"
    private const val NOTIFICATION = 3
    private const val LOOK_EVERY_MS = 15 * 60 * 1000L

    private val worker = Executors.newSingleThreadExecutor()

    private fun preferences(context: Context) =
      context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)

    private fun key(network: String) = if (network == WHATSAPP) ON else "$ON-$network"

    /** The page's setting for `network`. */
    private fun isOn(context: Context, network: String) =
      preferences(context).getBoolean(key(network), STAYS[network] == true)

    private fun networks(accounts: Set<String>): Set<String> =
      accounts.map { Pushes.instance(it).network }.toSet()

    /** The accounts that stay connected, as registrations. */
    private fun staying(context: Context): Set<String> =
      Pushes.accounts(context).filter {
        val network = Pushes.instance(it).network
        network in STAYS && isOn(context, network)
      }.toSet()

    /**
     * The accounts the alarm looks at: those that stay connected, and
     * WhatsApp's in any case, which nothing else wakes.
     */
    private fun lookedAt(context: Context): Set<String> =
      staying(context) + Pushes.accounts(context).filter { Pushes.instance(it).network == WHATSAPP }

    /** The service's notification says which networks it is for. */
    private fun title(networks: Set<String>): String = when {
      networks.size > 1 -> "Connected to WhatsApp and Messenger"
      WHATSAPP in networks -> "Connected to WhatsApp"
      networks.isNotEmpty() -> "Connected to Messenger"
      else -> "Connected in the background"
    }

    fun set(context: Context, network: String, on: Boolean) {
      if (network !in STAYS) {
        return
      }
      if (isOn(context, network) != on) {
        preferences(context).edit().putBoolean(key(network), on).apply()
      }
      sync(context)
    }

    /** The app came on screen or left it. */
    fun shown(context: Context, now: Boolean) {
      LiveNotices.onScreen = now
      if (!now) {
        Notified.left(context)
      }
      sync(context)
    }

    /** Starts the service or ends it, and sets the next look. */
    fun sync(context: Context) {
      val app = context.applicationContext
      alarm(app, lookedAt(app).isNotEmpty())
      val intent = Intent(app, StayConnected::class.java)
      if (staying(app).isEmpty()) {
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

    /** Connects the accounts if they are not, and shows what came. */
    private fun look(context: Context, accounts: Set<String>) {
      for (name in accounts) {
        LiveNotices.look(context, name, catchUp = true)
      }
    }

    /** The alarm: whatever became of the connection, look what is unread. */
    fun alarmed(context: Context, done: () -> Unit) {
      val app = context.applicationContext
      sync(app)
      worker.execute {
        try {
          val accounts = lookedAt(app)
          if (accounts.isNotEmpty() && !LiveNotices.onScreen) {
            // Doze had the network off: the connection only looks alive.
            if (!unlimited(app) && isIdle(app)) {
              reconnect(app, accounts)
            }
            look(app, accounts)
          }
        } finally {
          done()
        }
      }
    }

    private fun reconnect(context: Context, accounts: Set<String>) {
      for (name in accounts) {
        val (network, account) = Pushes.instance(name)
        TelegramPush.networkBack(context.applicationInfo.dataDir, network, account)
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

    /**
     * Android's own question whether the app may run without battery limits,
     * once, when there is an account to stay connected for. Not a
     * store app, so the store's rule against asking does not apply.
     */
    @SuppressLint("BatteryLife")
    fun askOnce(context: Context) {
      if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M || unlimited(context) ||
        preferences(context).getBoolean(ASKED, false) || staying(context).isEmpty()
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
