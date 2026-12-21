package app.crmchat.android

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.util.Log
import org.json.JSONObject

/**
 * FCM pushes from Play Services (docs/plans/android-native-push.md): a
 * network's data message for a token [FcmTokens] minted. Play Services
 * sends them only with its own permission (the manifest), so no other app
 * can. A push goes to [PushWork] as its data, a JSON object of the fields
 * the network sent: TDLib reads Telegram's (`processPushNotification`).
 */
class FcmReceiver : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    if (intent.action != RECEIVE) {
      return
    }
    val from = intent.getStringExtra("from").orEmpty()
    Log.i(Pushes.LOG_TAG, "crm-chat: an FCM message from $from (${intent.extras?.size() ?: 0} fields)")
    if (from != Pushes.nativeSender(context, Pushes.TELEGRAM)) {
      // Google's own messages, or a sender no longer used.
      Log.i(Pushes.LOG_TAG, "crm-chat: an FCM message not for us")
      return
    }
    val data = JSONObject()
    val extras = intent.extras ?: return
    for (key in extras.keySet()) {
      // Every field the network sent, and Google's `google.sent_time`,
      // which TDLib wants too.
      @Suppress("DEPRECATION")
      val value = extras.get(key)
      when (value) {
        is String -> data.put(key, value)
        is Long, is Int -> data.put(key, value)
        else -> {}
      }
    }
    PushWork.fcm(context, data.toString())
  }

  companion object {
    const val RECEIVE = "com.google.android.c2dm.intent.RECEIVE"
  }
}
