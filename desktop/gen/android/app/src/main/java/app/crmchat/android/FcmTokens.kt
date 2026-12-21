package app.crmchat.android

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.HandlerThread
import android.os.IBinder
import android.os.Message
import android.os.Messenger
import android.os.Parcel
import android.util.Base64
import android.util.Log
import java.security.SecureRandom
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicReference

/**
 * FCM registration tokens from Play Services, for a network's own sender
 * (docs/plans/android-native-push.md, route (a)). No Firebase SDK: the
 * Firebase SDK asks only for the app's own project, and a network sends
 * from its project. Play Services registers the app's real package and
 * certificate for that sender.
 *
 * This is the request the Firebase SDK makes underneath
 * (`com.google.android.gms.cloudmessaging.Rpc` and its MessengerIpcClient,
 * which Play Services 12.0.0 and later answer only so): the app binds to
 * Play Services' `c2dm.intent.REGISTER` service and sends it a Message,
 * `what` 1 (a request with an answer), `arg1` the request's id, `replyTo`
 * the app's Messenger, and as data `{pkg, oneWay: false, data: {sender,
 * subtype, scope, appid, ...}}`. Play Services answers on `replyTo` with
 * the same `arg1` and `{data: {registration_id}}` or `{data: {error}}`
 * (microG's PushRegisterService serves the same).
 *
 * [token] answers null when there is no token, and the networks keep their
 * UnifiedPush address.
 */
object FcmTokens {
  private const val GMS = "com.google.android.gms"
  private const val REGISTER = "com.google.android.c2dm.intent.REGISTER"
  private const val MESSENGER_COMPAT = "com.google.android.gms.iid.IMessengerCompat"
  private const val RPC_REQUEST = 1
  private const val WAIT_SECONDS = 30L
  private const val PREFERENCES = "push"
  private const val INSTANCE_ID = "fcm-iid"

  private val requests = AtomicInteger((System.nanoTime() and 0xffff).toInt())

  /** The last error Play Services gave, or why there was no answer: for the log and Settings. */
  @Volatile var lastError: String = ""
    private set

  /** Whether Play Services is on the phone. */
  fun available(context: Context): Boolean = try {
    context.packageManager.getPackageInfo(GMS, 0)
    true
  } catch (error: PackageManager.NameNotFoundException) {
    false
  }

  /**
   * A token for `sender`, or null (no Play Services, an error, or no answer
   * within half a minute). Blocks: call it off the main thread.
   */
  fun token(context: Context, sender: String): String? {
    val gmsVersion = gmsVersion(context)
    if (gmsVersion == null) {
      lastError = "no Play Services"
      return null
    }
    // Which request Play Services answers with a token. With a Firebase
    // installation id as `appid` it wants that installation's auth token
    // (FIS_AUTH_ERROR), which only the sender's own Firebase project can
    // give. So: an instance id of the older kind (as FirebaseInstanceId
    // made them, before installations), then none, then the sender alone
    // (as GoogleCloudMessaging.register asked).
    val errors = mutableListOf<String>()
    for (kind in Kind.values()) {
      val request = Bundle().apply {
        putString("sender", sender)
        if (kind == Kind.GCM) {
          return@apply
        }
        putString("subtype", sender)
        putString("scope", "*")
        if (kind == Kind.INSTANCE_ID) {
          putString("appid", instanceId(context))
          putString("cliv", "fiid-21.1.0")
        }
        putString("gmsv", gmsVersion.toString())
        putString("osv", Build.VERSION.SDK_INT.toString())
        appVersion(context)?.let { (code, name) ->
          putString("app_ver", code)
          putString("app_ver_name", name)
        }
      }
      val answer = call(context, request)
      if (answer == null) {
        errors.add("${kind.name.lowercase()}: $lastError")
        continue
      }
      val token = answer.getString("registration_id")
      if (!token.isNullOrEmpty()) {
        Log.i(Pushes.LOG_TAG, "crm-chat: an FCM token for sender $sender (${kind.name.lowercase()})")
        lastError = ""
        return token
      }
      val error = answer.getString("error")
        ?: "an answer without a token (${answer.keySet().sorted().joinToString()})"
      Log.e(Pushes.LOG_TAG, "crm-chat: FCM registration refused for sender $sender (${kind.name.lowercase()}): ${error.take(120)}")
      errors.add("${kind.name.lowercase()}: $error")
    }
    lastError = errors.joinToString("; ")
    return null
  }

  /** What a registration names the app instance with. */
  private enum class Kind { INSTANCE_ID, NONE, GCM }

  /** Sends `request` to Play Services and waits for its answer's `data`. */
  private fun call(context: Context, request: Bundle): Bundle? {
    val id = requests.incrementAndGet()
    val answer = AtomicReference<Bundle?>(null)
    val answered = CountDownLatch(1)
    val thread = HandlerThread("crm-chat-fcm").apply { start() }
    val replies = Messenger(object : Handler(thread.looper) {
      override fun handleMessage(message: Message) {
        if (message.arg1 != id) {
          return
        }
        val data = message.data
        if (data.getBoolean("unsupported", false)) {
          lastError = "Play Services does not support the request"
          answer.set(null)
        } else {
          answer.set(data.getBundle("data") ?: Bundle())
        }
        answered.countDown()
      }
    })
    val binder = AtomicReference<IBinder?>(null)
    val connected = CountDownLatch(1)
    val connection = object : ServiceConnection {
      override fun onServiceConnected(name: ComponentName, service: IBinder) {
        binder.set(service)
        connected.countDown()
      }

      override fun onServiceDisconnected(name: ComponentName) {
        binder.set(null)
      }

      override fun onNullBinding(name: ComponentName) {
        connected.countDown()
      }
    }
    try {
      val bound = try {
        context.bindService(Intent(REGISTER).setPackage(GMS), connection, Context.BIND_AUTO_CREATE)
      } catch (error: SecurityException) {
        false
      }
      if (!bound) {
        lastError = "Play Services' registration service would not bind"
        Log.e(Pushes.LOG_TAG, "crm-chat: $lastError")
        return null
      }
      if (!connected.await(WAIT_SECONDS, TimeUnit.SECONDS) || binder.get() == null) {
        lastError = "Play Services' registration service did not connect"
        Log.e(Pushes.LOG_TAG, "crm-chat: $lastError")
        return null
      }
      val message = Message.obtain().apply {
        what = RPC_REQUEST
        arg1 = id
        replyTo = replies
        data = Bundle().apply {
          putString("pkg", context.packageName)
          putBoolean("oneWay", false)
          putBundle("data", request)
        }
      }
      send(binder.get()!!, message)
      if (!answered.await(WAIT_SECONDS, TimeUnit.SECONDS)) {
        lastError = "no answer from Play Services"
        Log.e(Pushes.LOG_TAG, "crm-chat: no FCM token from Play Services: $lastError")
        return null
      }
      return answer.get()
    } catch (error: Exception) {
      lastError = "${error.javaClass.simpleName}: ${error.message.orEmpty().take(80)}"
      Log.e(Pushes.LOG_TAG, "crm-chat: FCM registration failed: $lastError")
      return null
    } finally {
      try {
        context.unbindService(connection)
      } catch (error: IllegalArgumentException) {
        // Never bound.
      }
      thread.quitSafely()
    }
  }

  /**
   * Play Services' service is an `android.os.IMessenger`, or on some
   * versions its own `IMessengerCompat` with the same one-way `send`.
   */
  private fun send(binder: IBinder, message: Message) {
    if (binder.interfaceDescriptor != MESSENGER_COMPAT) {
      Messenger(binder).send(message)
      return
    }
    val parcel = Parcel.obtain()
    try {
      parcel.writeInterfaceToken(MESSENGER_COMPAT)
      parcel.writeInt(1)
      message.writeToParcel(parcel, 0)
      binder.transact(IBinder.FIRST_CALL_TRANSACTION, parcel, null, IBinder.FLAG_ONEWAY)
    } finally {
      parcel.recycle()
    }
  }

  private fun gmsVersion(context: Context): Long? = try {
    val info = context.packageManager.getPackageInfo(GMS, 0)
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
      info.longVersionCode
    } else {
      @Suppress("DEPRECATION")
      info.versionCode.toLong()
    }
  } catch (error: PackageManager.NameNotFoundException) {
    null
  }

  private fun appVersion(context: Context): Pair<String, String>? = try {
    val info = context.packageManager.getPackageInfo(context.packageName, 0)
    val code = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
      info.longVersionCode
    } else {
      @Suppress("DEPRECATION")
      info.versionCode.toLong()
    }
    code.toString() to info.versionName.orEmpty()
  } catch (error: PackageManager.NameNotFoundException) {
    null
  }

  /**
   * The app instance's id, made once and kept: 8 random bytes whose first
   * four bits are 0111, as 11 characters of URL-safe base64, as the older
   * instance ids (FirebaseInstanceId, GCM's InstanceID) were.
   */
  private fun instanceId(context: Context): String {
    val preferences = context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)
    preferences.getString(INSTANCE_ID, null)?.let { return it }
    val bytes = ByteArray(8).also { SecureRandom().nextBytes(it) }
    bytes[0] = (0x70 or (bytes[0].toInt() and 0x0f)).toByte()
    val id = Base64.encodeToString(bytes, Base64.URL_SAFE or Base64.NO_WRAP or Base64.NO_PADDING)
    preferences.edit().putString(INSTANCE_ID, id).apply()
    return id
  }
}
