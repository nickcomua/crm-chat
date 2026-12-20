package app.crmchat.android

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Handler
import android.os.Looper
import android.os.Message
import android.os.Messenger
import android.util.Log
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicReference

/**
 * FCM registration tokens from Play Services, for a network's own sender
 * (docs/plans/android-native-push.md, route (a)). No Firebase SDK: the
 * Firebase SDK asks only for the app's own project, and a network sends
 * from its project. This is Play Services' GCM registration, as the
 * Firebase SDK itself makes it underneath. Play Services registers the
 * app's real package and certificate for that sender.
 *
 * Whether Play Services still answers this for another project's sender
 * is what the first live check finds out; if it does not, [token] answers
 * null and the networks keep their UnifiedPush address.
 */
object FcmTokens {
  private const val GMS = "com.google.android.gms"
  private const val REGISTER = "com.google.android.c2dm.intent.REGISTER"
  private const val WAIT_SECONDS = 30L

  /** `|ID|<request>|:<token>` (or without the colon), as Play Services answers. */
  private val ANSWER = Regex("""\|ID\|([^|]+)\|:?(.*)""")

  private val requests = AtomicInteger()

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
    if (!available(context)) {
      return null
    }
    val request = requests.incrementAndGet().toString()
    val answer = AtomicReference<String?>(null)
    val done = CountDownLatch(1)
    val handler = object : Handler(Looper.getMainLooper()) {
      override fun handleMessage(message: Message) {
        val intent = message.obj as? Intent ?: return
        answer.set(read(intent, request))
        done.countDown()
      }
    }
    val intent = Intent(REGISTER)
      .setPackage(GMS)
      .putExtra("sender", sender)
      .putExtra("subtype", sender)
      .putExtra("scope", "*")
      .putExtra("kid", "|ID|$request|")
      .putExtra("google.messenger", Messenger(handler))
      // Play Services reads the caller's package from this.
      .putExtra(
        "app",
        PendingIntent.getBroadcast(
          context,
          0,
          Intent().setPackage("com.google.example.invalidpackage"),
          PendingIntent.FLAG_IMMUTABLE,
        ),
      )
    try {
      context.startService(intent)
    } catch (error: Exception) {
      Log.e(Pushes.LOG_TAG, "crm-chat: FCM registration not started: ${error.javaClass.simpleName}")
      return null
    }
    if (!done.await(WAIT_SECONDS, TimeUnit.SECONDS)) {
      Log.e(Pushes.LOG_TAG, "crm-chat: no FCM token from Play Services")
      return null
    }
    return answer.get()
  }

  /** The token in Play Services' answer to `request`, if it holds one. */
  private fun read(intent: Intent, request: String): String? {
    val error = intent.getStringExtra("error")
    if (error != null) {
      Log.e(Pushes.LOG_TAG, "crm-chat: FCM registration refused: ${error.take(60)}")
      return null
    }
    val id = intent.getStringExtra("registration_id") ?: return null
    val match = ANSWER.matchEntire(id) ?: return id.takeIf { it.isNotEmpty() }
    return match.groupValues[2].takeIf { match.groupValues[1] == request && it.isNotEmpty() }
  }
}
