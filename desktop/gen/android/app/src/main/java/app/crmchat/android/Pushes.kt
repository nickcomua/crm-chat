package app.crmchat.android

import android.app.Activity
import android.content.Context
import android.util.Log
import java.io.File
import org.unifiedpush.android.connector.UnifiedPush

/**
 * Registers each Telegram account with the UnifiedPush distributor
 * (Sunup), one registration per account: the instance is the account's
 * folder under TDLib's directory. The address the distributor answers with
 * goes to Telegram (PushReceiver, then desktop/src/push.rs).
 */
object Pushes {
  const val LOG_TAG = "CrmChatPush"
  private const val PREFERENCES = "push"
  private const val INSTANCES = "instances"
  private const val TOLD_NONE = "told-no-distributor"

  /**
   * Picks the distributor (the one installed, or the one picked before) and
   * registers the accounts. `none` runs when the phone has no distributor
   * and the person has not been told so yet.
   */
  fun setUp(activity: Activity, none: () -> Unit) {
    UnifiedPush.tryUseCurrentOrDefaultDistributor(activity) { found ->
      if (found) {
        sync(activity)
        return@tryUseCurrentOrDefaultDistributor
      }
      Log.i(LOG_TAG, "crm-chat: no UnifiedPush distributor")
      val preferences = activity.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)
      if (UnifiedPush.getDistributors(activity).isEmpty() &&
        !preferences.getBoolean(TOLD_NONE, false)
      ) {
        preferences.edit().putBoolean(TOLD_NONE, true).apply()
        none()
      }
    }
  }

  /**
   * One registration per account on the phone: new accounts are registered
   * (again, every time: the distributor answers with the same address), and
   * those logged out are unregistered.
   */
  fun sync(context: Context) {
    if (UnifiedPush.getSavedDistributor(context) == null) {
      return
    }
    val preferences = context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)
    val before = preferences.getStringSet(INSTANCES, emptySet()) ?: emptySet()
    val now = accounts(context)
    // The app's keys (PushKeys): a registration made with the connector's
    // gets new ones here, and the networks are given them.
    val keys = PushKeys(context)
    for (account in now) {
      UnifiedPush.register(context, account, label(instance(account).network), null, keys)
    }
    for (gone in before - now) {
      UnifiedPush.unregister(context, gone, keys)
    }
    preferences.edit().putStringSet(INSTANCES, now).apply()
  }

  /** What the distributor may show for a registration. */
  private fun label(network: String): String = when (network) {
    "whatsapp" -> "WhatsApp"
    "messenger" -> "Messenger"
    "instagram" -> "Instagram"
    else -> "Telegram"
  }

  const val TELEGRAM = "telegram"

  /** The other networks with notifications, by their folder in the app's data. */
  val WOKEN = listOf("whatsapp", "messenger", "instagram")

  /** A registration's network and account. */
  data class Instance(val network: String, val account: String) {
    /** Telegram's are the account id alone, as they were first. */
    val name: String get() = if (network == TELEGRAM) account else "$network:$account"
  }

  fun instance(name: String): Instance {
    val colon = name.indexOf(':')
    return if (colon < 0) {
      Instance(TELEGRAM, name)
    } else {
      Instance(name.substring(0, colon), name.substring(colon + 1))
    }
  }

  /**
   * Every account on the phone, by registration name: Telegram's folders
   * under `tdlib` (`database_root` in crates/telegram), the others' under
   * their network's folder.
   */
  private fun accounts(context: Context): Set<String> {
    val data = context.applicationInfo.dataDir
    val folders = { folder: String ->
      File(data, folder)
        .listFiles()
        .orEmpty()
        .filter { it.isDirectory && it.name.matches(Regex("[A-Za-z0-9_-]{1,80}")) }
        .map { it.name }
    }
    val telegram = folders("tdlib").map { Instance(TELEGRAM, it).name }
    val others = WOKEN.flatMap { network -> folders(network).map { Instance(network, it).name } }
    return (telegram + others).toSet()
  }
}
