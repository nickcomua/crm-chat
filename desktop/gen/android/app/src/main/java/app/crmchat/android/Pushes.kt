package app.crmchat.android

import android.app.Activity
import android.content.Context
import android.util.Log
import java.io.File
import java.util.concurrent.Executors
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
  private const val SILENT = "silent-accounts"

  /**
   * Picks the distributor (the one installed, or the one picked before) and
   * registers the accounts. `none` runs when the phone has no distributor
   * and the person has not been told so yet.
   */
  fun setUp(activity: Activity, none: () -> Unit) {
    // FCM needs no distributor.
    syncNative(activity)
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
    // An account on FCM has no UnifiedPush registration: its address would
    // replace the token with Telegram.
    val native = nativeInstances(context)
    for (account in now - native) {
      val network = instance(account).network
      UnifiedPush.register(context, account, label(network), pushKey(context, network), keys)
    }
    for (gone in before - now) {
      UnifiedPush.unregister(context, gone, keys)
      // Still on the phone, but silent: its network forgets the address, also
      // where the distributor does not say that it is gone.
      if (isSilent(context, instance(gone).account)) {
        PushWork.address(context, gone, "", "", "")
      }
    }
    preferences.edit().putStringSet(INSTANCES, now - native).apply()
    syncNative(context)
  }

  // Native notifications (docs/plans/android-native-push.md): the setting,
  // the accounts whose pushes come through FCM now, and the sender each
  // network's token was minted for.
  private const val NATIVE = "native"
  private const val NATIVE_INSTANCES = "native-instances"
  private const val NATIVE_SENDER = "native-sender-"

  /** One native sync at a time, off the main thread: tokens take a while. */
  private val nativeWork = Executors.newSingleThreadExecutor()

  /** Whether the person picked native notifications (the page's Settings). */
  fun isNative(context: Context): Boolean =
    context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE).getBoolean(NATIVE, false)

  /** The setting changed: accounts move between FCM and UnifiedPush. */
  fun setNative(context: Context, on: Boolean) {
    val preferences = context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)
    if (preferences.getBoolean(NATIVE, false) == on) {
      return
    }
    preferences.edit().putBoolean(NATIVE, on).apply()
    syncNative(context)
  }

  /** The registrations whose pushes come through FCM now. */
  fun nativeInstances(context: Context): Set<String> =
    context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)
      .getStringSet(NATIVE_INSTANCES, emptySet())?.toSet() ?: emptySet()

  /** The sender `network`'s FCM token was minted for, "" when none. */
  fun nativeSender(context: Context, network: String): String =
    context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)
      .getString(NATIVE_SENDER + network, "").orEmpty()

  /**
   * Moves Telegram's accounts to FCM when the setting is on, Play Services
   * mints a token for Telegram's sender and Telegram takes it; every other
   * account, and every account when the setting is off, has UnifiedPush.
   * Only Telegram sends FCM to this app so far (`fcm_sender` on the Rust
   * side answers for the others: none).
   */
  fun syncNative(context: Context) {
    val app = context.applicationContext
    nativeWork.execute {
      try {
        moveTelegram(app)
      } catch (error: Exception) {
        Log.e(LOG_TAG, "crm-chat: native notifications: ${error.javaClass.simpleName}")
      }
    }
  }

  private fun moveTelegram(context: Context) {
    val preferences = context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)
    val data = context.applicationInfo.dataDir
    val telegram = accounts(context).filter { instance(it).network == TELEGRAM }.toSet()
    val before = nativeInstances(context)
    val sender = if (isNative(context)) TelegramPush.fcmSender(data) else ""
    val token = if (sender.isEmpty()) null else FcmTokens.token(context, sender)
    val now = mutableSetOf<String>()
    if (token != null) {
      preferences.edit().putString(NATIVE_SENDER + TELEGRAM, sender).apply()
      for (name in telegram) {
        val error = TelegramPush.fcmToken(data, instance(name).account, token, sender)
        if (error.isEmpty()) {
          now.add(name)
          Log.i(LOG_TAG, "crm-chat: Telegram account $name on FCM")
        } else {
          Log.e(LOG_TAG, "crm-chat: Telegram did not take the FCM token for account $name: ${error.take(120)}")
        }
      }
    } else if (sender.isNotEmpty()) {
      Log.i(LOG_TAG, "crm-chat: no FCM token; Telegram stays on UnifiedPush")
    }
    // Before UnifiedPush hears of it, so its answer (unregistered) does not
    // forget the token.
    preferences.edit().putStringSet(NATIVE_INSTANCES, now).apply()
    val keys = PushKeys(context)
    val hasDistributor = UnifiedPush.getSavedDistributor(context) != null
    for (name in now - before) {
      if (hasDistributor) {
        UnifiedPush.unregister(context, name, keys)
      }
    }
    // An account silenced since: Telegram forgets its token.
    for (name in before - telegram) {
      if (isSilent(context, instance(name).account)) {
        TelegramPush.fcmToken(data, instance(name).account, "", nativeSender(context, TELEGRAM))
      }
    }
    // Back to UnifiedPush: the token is forgotten, and the distributor's
    // address (onNewEndpoint) goes to Telegram in its place.
    val oldSender = nativeSender(context, TELEGRAM)
    for (name in (before - now).filter { it in telegram }) {
      TelegramPush.fcmToken(data, instance(name).account, "", oldSender)
      if (hasDistributor) {
        UnifiedPush.register(context, name, label(TELEGRAM), null, keys)
      }
    }
    Log.i(LOG_TAG, "crm-chat: ${now.size} Telegram account(s) on FCM")
  }

  /**
   * The accounts that get no pushes: a user added twice would be notified
   * twice, so the page names the one it does not use (duplicates.ts), and
   * those whose notifications the person turned off on this phone
   * (accountPushes.ts). Kept for the pushes that come while the app is closed.
   */
  fun silence(context: Context, accounts: Set<String>) {
    val preferences = context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)
    if (silent(context) == accounts) {
      return
    }
    preferences.edit().putStringSet(SILENT, accounts).apply()
    sync(context)
    // Without a distributor `sync` does nothing; FCM needs none.
    syncNative(context)
  }

  private fun silent(context: Context): Set<String> =
    context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)
      .getStringSet(SILENT, emptySet())?.toSet() ?: emptySet()

  /** Whether `account` (its id) gets no pushes. */
  fun isSilent(context: Context, account: String): Boolean = account in silent(context)

  /** The key only whose owner may push to the network's addresses, if it has one. */
  private fun pushKey(context: Context, network: String): String? =
    if (network == TELEGRAM) {
      null
    } else {
      TelegramPush.pushKey(context.applicationInfo.dataDir, network).ifEmpty { null }
    }

  /** What the distributor may show for a registration. */
  private fun label(network: String): String = when (network) {
    "whatsapp" -> "WhatsApp"
    "messenger" -> "Messenger"
    "instagram" -> "Instagram"
    "googlemessages" -> "Google Messages"
    else -> "Telegram"
  }

  const val TELEGRAM = "telegram"

  /** The other networks with notifications, by their folder in the app's data. */
  val WOKEN = listOf("whatsapp", "messenger", "instagram", "googlemessages")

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

  /** The accounts in a folder of the app's data, as `folder:account`. */
  fun folders(context: Context, network: String): Set<String> =
    File(context.applicationInfo.dataDir, network)
      .listFiles()
      .orEmpty()
      .filter { it.isDirectory && it.name.matches(Regex("[A-Za-z0-9_-]{1,80}")) }
      .map { Instance(network, it.name).name }
      .toSet()

  /**
   * Every account on the phone that gets pushes, by registration name:
   * Telegram's folders
   * under `tdlib` (`database_root` in crates/telegram), the others' under
   * their network's folder.
   */
  fun accounts(context: Context): Set<String> {
    val telegram = folders(context, "tdlib").map { instance(it).account }
    val others = WOKEN.flatMap { folders(context, it) }
    val silent = silent(context)
    return (telegram + others).filter { instance(it).account !in silent }.toSet()
  }
}
