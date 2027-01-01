package app.crmchat.android

import android.content.Context
import android.util.Log
import org.unifiedpush.android.connector.FailedReason
import org.unifiedpush.android.connector.MessagingReceiver
import org.unifiedpush.android.connector.data.PushEndpoint
import org.unifiedpush.android.connector.data.PushMessage
import org.unifiedpush.android.connector.keys.KeyManager

/**
 * What the UnifiedPush distributor (Sunup) tells the app. Each account is a
 * registration of its own (Pushes.sync).
 *
 * A receiver of the app's own rather than the connector's PushService, so
 * that pushes are decrypted with the app's keys ([PushKeys]), which also
 * read the older "aesgcm" format. The work goes to [PushWork].
 */
class PushReceiver : MessagingReceiver() {
  override fun getKeyManager(context: Context): KeyManager = PushKeys(context)

  override fun onNewEndpoint(context: Context, endpoint: PushEndpoint, instance: String) {
    if (instance in Pushes.nativeInstances(context)) {
      // On FCM: the address would replace the token.
      return
    }
    Log.i(Pushes.LOG_TAG, "crm-chat: a push address from the distributor for ${Pushes.instance(instance).network}")
    val keys = endpoint.pubKeySet
    if (keys == null) {
      // The keys are the app's; without them no network can encrypt.
      Log.e(Pushes.LOG_TAG, "crm-chat: push address without keys")
      return
    }
    PushWork.address(context, instance, endpoint.url, keys.pubKey, keys.auth)
  }

  override fun onMessage(context: Context, message: PushMessage, instance: String) {
    // A push the app cannot read (a distributor that drops the "aesgcm"
    // headers, or keys from before) still says the account has news: it
    // wakes the account, which catches up (an empty payload).
    Log.i(
      Pushes.LOG_TAG,
      "crm-chat: a ${Pushes.instance(instance).network} push (${message.content.size} bytes, decrypted: ${message.decrypted})",
    )
    if (!message.decrypted) {
      Log.i(Pushes.LOG_TAG, "crm-chat: a push not decrypted (${message.content.size} bytes); waking the account")
      PushWork.push(context, instance, "")
      return
    }
    // Telegram's push is TDLib's to read (`processPushNotification`);
    // Instagram's is shown as it says, then the account catches up; the
    // others' wake the account (`networkPushed` and `wake` in
    // desktop/src/push.rs).
    PushWork.push(context, instance, String(message.content, Charsets.UTF_8))
  }

  override fun onRegistrationFailed(context: Context, reason: FailedReason, instance: String) {
    Log.e(Pushes.LOG_TAG, "crm-chat: ${Pushes.instance(instance).network} push registration failed: $reason")
  }

  override fun onUnregistered(context: Context, instance: String) {
    Log.i(Pushes.LOG_TAG, "crm-chat: the distributor dropped the ${Pushes.instance(instance).network} registration")
    if (instance in Pushes.nativeInstances(context)) {
      // Moved to FCM: forgetting the address would forget the token.
      return
    }
    PushWork.address(context, instance, "", "", "")
  }
}

