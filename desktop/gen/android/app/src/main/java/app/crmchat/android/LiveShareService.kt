package app.crmchat.android

import android.Manifest
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.location.Location
import android.location.LocationListener
import android.location.LocationManager
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat
import java.util.concurrent.Executors
import kotlin.math.roundToInt

/**
 * Moves the live locations the person shares, also while the app is in the
 * background: a foreground service of type `location`, so Android shows its
 * notification for as long as it runs, with a Stop button.
 *
 * Only the page starts it, once a live location the person asked for was
 * sent (`shareLocation`, web/src/placesCalls.ts). It ends when no account
 * shares one any more: their time ended, they were stopped (here, in the
 * page or on another device), or the account was logged out. It is not
 * started again by Android ([START_NOT_STICKY]) nor at boot.
 */
class LiveShareService : Service(), LocationListener {
  private val main = Handler(Looper.getMainLooper())
  private var lastMove = 0L
  private var lastStart = 0
  private var ended = false

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    lastStart = startId
    if (!goForeground()) {
      end()
      return START_NOT_STICKY
    }
    when (intent?.action) {
      ACTION_STOP -> stopAll()
      ACTION_SHARE -> {
        val network = intent.getStringExtra(EXTRA_NETWORK).orEmpty()
        val account = intent.getStringExtra(EXTRA_ACCOUNT).orEmpty()
        synchronized(sharing) { sharing[network to account] = seconds() + UNKNOWN_FOR_S }
        listen()
        check()
      }
      ACTION_FORGET -> {
        val account = intent.getStringExtra(EXTRA_ACCOUNT).orEmpty()
        synchronized(sharing) { sharing.keys.removeAll { it.second == account } }
        endWhenDone()
        check()
      }
      else -> check()
    }
    return START_NOT_STICKY
  }

  override fun onDestroy() {
    ended = true
    running = false
    main.removeCallbacksAndMessages(null)
    getSystemService(LocationManager::class.java)?.removeUpdates(this)
    synchronized(sharing) { sharing.clear() }
    super.onDestroy()
  }

  private fun goForeground(): Boolean {
    channel(this)
    val stop = PendingIntent.getService(
      this,
      0,
      Intent(this, LiveShareService::class.java).setAction(ACTION_STOP),
      PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
    )
    val open = PendingIntent.getActivity(
      this,
      0,
      Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
      PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
    )
    val notification = NotificationCompat.Builder(this, CHANNEL)
      .setSmallIcon(R.drawable.ic_notification)
      .setContentTitle(Words.say(this, "Sharing your live location"))
      .setContentText(Words.say(this, "Until its time ends, or you stop it"))
      .setContentIntent(open)
      .setOngoing(true)
      .setSilent(true)
      .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
      .addAction(0, Words.say(this, "Stop sharing"), stop)
      .build()
    val type = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
      ServiceInfo.FOREGROUND_SERVICE_TYPE_LOCATION
    } else {
      0
    }
    return try {
      ServiceCompat.startForeground(this, NOTIFICATION, notification, type)
      true
    } catch (error: Exception) {
      // No permission any more, or not allowed now.
      Log.e(LOG_TAG, "crm-chat: cannot share the location: ${error.javaClass.simpleName}")
      false
    }
  }

  /** Asks Android for the phone's position, from whatever it has. */
  private fun listen() {
    if (!mayLocate(this)) {
      return
    }
    val manager = getSystemService(LocationManager::class.java) ?: return
    manager.removeUpdates(this)
    val wanted = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S &&
      manager.hasProvider(LocationManager.FUSED_PROVIDER)
    ) {
      listOf(LocationManager.FUSED_PROVIDER)
    } else {
      listOf(LocationManager.GPS_PROVIDER, LocationManager.NETWORK_PROVIDER)
    }
    for (provider in wanted) {
      try {
        manager.requestLocationUpdates(provider, MOVE_EVERY_MS, MOVE_METRES, this, Looper.getMainLooper())
      } catch (error: SecurityException) {
        // This one needs the precise position, which was not allowed.
      } catch (error: IllegalArgumentException) {
        // The phone has no such provider.
      }
    }
  }

  override fun onLocationChanged(location: Location) {
    val now = System.currentTimeMillis()
    if (ended || now - lastMove < MOVE_EVERY_MS) {
      return
    }
    lastMove = now
    val accuracy = if (location.hasAccuracy()) location.accuracy.roundToInt() else 0
    // 1 to 360, as the networks take it; 0 when it does not move.
    val heading = if (location.hasBearing()) location.bearing.roundToInt().coerceIn(1, 360) else 0
    val data = applicationInfo.dataDir
    each { network, account ->
      LiveShare.move(data, network, account, location.latitude, location.longitude, accuracy, heading)
    }
  }

  // Before Android 11 these have no default of their own.
  override fun onProviderEnabled(provider: String) = Unit
  override fun onProviderDisabled(provider: String) = Unit

  @Deprecated("Called before Android 10")
  override fun onStatusChanged(provider: String?, status: Int, extras: Bundle?) = Unit

  /** Looks what is still shared: now, and again by the time it ends. */
  private fun check() {
    val data = applicationInfo.dataDir
    each { network, account -> LiveShare.until(data, network, account) }
    main.removeCallbacks(again)
    main.postDelayed(again, CHECK_EVERY_MS)
  }

  private val again = Runnable { check() }

  /**
   * Runs `ask` for each account that shares, off the main thread, and drops
   * those that share nothing now. With none left the service ends.
   */
  private fun each(ask: (String, String) -> Long) {
    val accounts = synchronized(sharing) { sharing.keys.toList() }
    worker.execute {
      for (pair in accounts) {
        val until = ask(pair.first, pair.second)
        synchronized(sharing) {
          val known = sharing[pair]
          when {
            known == null -> Unit
            until > 0L -> sharing[pair] = until
            // Nothing shared, or the client cannot say (-1) past the time
            // it last gave: never read the position longer than was asked.
            until == 0L || seconds() > known -> sharing.remove(pair)
          }
        }
      }
      main.post(::endWhenDone)
    }
  }

  private fun endWhenDone() {
    if (!ended && synchronized(sharing) { sharing.isEmpty() }) {
      end()
    }
  }

  private fun stopAll() {
    val data = applicationInfo.dataDir
    val accounts = synchronized(sharing) { sharing.keys.toList() }
    // The position is not read any more, whatever the networks answer.
    getSystemService(LocationManager::class.java)?.removeUpdates(this)
    worker.execute {
      for ((network, account) in accounts) {
        val error = LiveShare.stop(data, network, account)
        if (error.isNotEmpty()) {
          Log.e(LOG_TAG, "crm-chat: a live location was not stopped: ${error.take(120)}")
        }
      }
      main.post {
        stopped?.invoke()
        end()
      }
    }
  }

  private fun end() {
    // Started again meanwhile: that start decides.
    if (!stopSelfResult(lastStart)) {
      return
    }
    ended = true
    running = false
    getSystemService(LocationManager::class.java)?.removeUpdates(this)
    ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
  }

  companion object {
    private const val ACTION_SHARE = "app.crmchat.android.SHARE_LOCATION"
    private const val ACTION_CHECK = "app.crmchat.android.CHECK_SHARES"
    private const val ACTION_FORGET = "app.crmchat.android.FORGET_SHARES"
    private const val ACTION_STOP = "app.crmchat.android.STOP_SHARING"
    private const val EXTRA_NETWORK = "network"
    private const val EXTRA_ACCOUNT = "account"
    private const val CHANNEL = "live-location"
    private const val NOTIFICATION = 2
    private const val LOG_TAG = "CrmChatLive"
    private const val MOVE_EVERY_MS = 10_000L
    private const val MOVE_METRES = 5f
    private const val CHECK_EVERY_MS = 30_000L
    // How long an account is kept whose client never said when it ends.
    private const val UNKNOWN_FOR_S = 120L

    /** Accounts that share, as network and account, and when that ends. */
    private val sharing = LinkedHashMap<Pair<String, String>, Long>()
    private val worker = Executors.newSingleThreadExecutor()

    @Volatile private var running = false

    /** Told when the notification's button stopped sharing (MainActivity). */
    var stopped: (() -> Unit)? = null

    fun mayLocate(context: Context): Boolean =
      listOf(Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION).any {
        ContextCompat.checkSelfPermission(context, it) == PackageManager.PERMISSION_GRANTED
      }

    /** The account shares a live location now: go on moving it. */
    fun share(context: Context, network: String, account: String) {
      if (!mayLocate(context)) {
        return
      }
      start(
        context,
        Intent(context, LiveShareService::class.java)
          .setAction(ACTION_SHARE)
          .putExtra(EXTRA_NETWORK, network)
          .putExtra(EXTRA_ACCOUNT, account),
      )
    }

    private fun seconds() = System.currentTimeMillis() / 1000

    /** The account was logged out: nothing of it is shared any more. */
    fun forget(context: Context, account: String) {
      if (running) {
        start(
          context,
          Intent(context, LiveShareService::class.java)
            .setAction(ACTION_FORGET)
            .putExtra(EXTRA_ACCOUNT, account),
        )
      }
    }

    /** Something stopped: look again, if it runs. */
    fun changed(context: Context) {
      if (running) {
        start(context, Intent(context, LiveShareService::class.java).setAction(ACTION_CHECK))
      }
    }

    private fun start(context: Context, intent: Intent) {
      try {
        ContextCompat.startForegroundService(context, intent)
        running = true
      } catch (error: Exception) {
        Log.e(LOG_TAG, "crm-chat: sharing could not start: ${error.javaClass.simpleName}")
      }
    }

    private fun channel(context: Context) {
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
        context.getSystemService(NotificationManager::class.java).createNotificationChannel(
          NotificationChannel(CHANNEL, Words.say(context, "Live location"), NotificationManager.IMPORTANCE_LOW),
        )
      }
    }
  }
}
