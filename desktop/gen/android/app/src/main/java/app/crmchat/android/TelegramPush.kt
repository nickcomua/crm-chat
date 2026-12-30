package app.crmchat.android

/**
 * The Telegram client's push calls (desktop/src/push.rs). Each blocks until
 * TDLib answers, so call them off the main thread. `dataDir` is the app's
 * data directory, which holds TDLib's (`tdlib/<account>`).
 */
object TelegramPush {
  init {
    System.loadLibrary("crm_chat_desktop_lib")
  }

  /** A decrypted push: `{"groups": [...]}` or `{"error": "..."}`. */
  @JvmStatic external fun process(dataDir: String, account: String, payload: String): String

  /** Notification groups that changed since the last call, as [process]. */
  @JvmStatic external fun notices(dataDir: String): String

  /**
   * The photos missing on the network's notifications answered so far: as
   * [process], those that have others now. It may take some seconds.
   */
  @JvmStatic external fun faces(dataDir: String, network: String): String

  /**
   * Keeps the photos of the accounts' newest chats for when the app is
   * closed; `accounts`: `[[network, account]]`. It may take some seconds.
   */
  @JvmStatic external fun facesAhead(dataDir: String, accounts: String)

  /** The FCM sender Telegram sends this app's pushes from, "" when none. */
  @JvmStatic external fun fcmSender(dataDir: String): String

  /**
   * The reminders to show now, each given once: `{"due": [{opens, title,
   * line}], "next": seconds}`, `next` left out when none is set, or
   * `{"error": ...}`.
   */
  @JvmStatic external fun dueReminders(dataDir: String): String

  /** The account's pushes go to an FCM token for `sender`; an empty token forgets it. "" or an error. */
  @JvmStatic external fun fcmToken(dataDir: String, account: String, token: String, sender: String): String

  /** An FCM push from Telegram, its data as JSON: as [process], for the account it names. */
  @JvmStatic external fun fcmPush(dataDir: String, payload: String): String

  /** Where the account's pushes go; an empty endpoint forgets it. "" or an error. */
  @JvmStatic external fun address(
    dataDir: String,
    account: String,
    endpoint: String,
    p256dh: String,
    auth: String,
  ): String

  /** Sends `text` to the notification's chat and marks it read. "" or an error. */
  @JvmStatic external fun reply(dataDir: String, account: String, group: Int, text: String): String

  /** Marks the messages of the notification `group`, shown of `chatId`, read. "" or an error. */
  @JvmStatic external fun read(dataDir: String, account: String, group: Int, chatId: String): String

  /** The chats read on this device only, by id, each up to a time in Unix seconds. */
  @JvmStatic external fun seen(dataDir: String): String

  /**
   * The app came on screen, or left it: WhatsApp accounts show online only
   * while it is there. Returns at once, so any thread may call it.
   */
  @JvmStatic external fun shown(shown: Boolean)

  // WhatsApp, Messenger and Instagram (`network` is the app data folder's
  // name for them): a push wakes the account. Instagram's push is first
  // shown as it says.

  /**
   * Wakes the account and answers what came since `since` (Unix seconds, 0:
   * nobody knows), as [unread] does.
   */
  @JvmStatic external fun wake(dataDir: String, network: String, account: String, since: Long): String

  /**
   * Waits up to `waitSeconds` for something to happen in an account of any
   * network since `seen`, an earlier answer ("{}": answers at once), and says
   * what to pass next: a count for each network, as JSON.
   */
  @JvmStatic external fun heard(dataDir: String, seen: String, waitSeconds: Int): String

  /** Telegram's client still holds notifications back: they come within half a minute. */
  @JvmStatic external fun holds(): Boolean

  /**
   * The account's unread chats: as [process], the groups of those with a
   * message at `since` (Unix seconds) or later, whose newest is `newest`,
   * and the group of every one in `unread`. `catchUp` connects first. With
   * `onScreen` the page shows what came: only what comes down is in the groups.
   */
  @JvmStatic external fun unread(
    dataDir: String,
    network: String,
    account: String,
    since: Long,
    catchUp: Boolean,
    onScreen: Boolean,
  ): String

  /** The phone moved to another network: the account connects again at once. */
  @JvmStatic external fun networkBack(dataDir: String, network: String, account: String)

  /**
   * The push's message as a notification, from the push and the chat list
   * the app keeps, without connecting: as [process], with no groups when
   * the push cannot be shown so.
   */
  @JvmStatic external fun networkPushed(dataDir: String, network: String, account: String, payload: String): String

  /** The key the network's push addresses are made for, "" when they need none. */
  @JvmStatic external fun pushKey(dataDir: String, network: String): String

  /** Where the account's pushes go; an empty endpoint forgets it. "" or an error. */
  @JvmStatic external fun networkAddress(
    dataDir: String,
    network: String,
    account: String,
    endpoint: String,
    p256dh: String,
    auth: String,
  ): String

  /** Sends `text` to the chat and marks it read. "" or an error. */
  @JvmStatic external fun networkReply(
    dataDir: String,
    network: String,
    account: String,
    chatId: String,
    text: String,
  ): String

  /** Marks the chat read. "" or an error. */
  @JvmStatic external fun networkRead(dataDir: String, network: String, account: String, chatId: String): String

  // A group that several of one's own accounts are in has one notification
  // (crates/share/src/own_chats.rs). `all` is its name for all of them.

  /** Sends `text` as the account the group is written as, and marks it read as [allRead]. "" or an error. */
  @JvmStatic external fun allReply(dataDir: String, network: String, all: String, text: String): String

  /** Marks the group read in each of the accounts. "" or an error. */
  @JvmStatic external fun allRead(dataDir: String, network: String, all: String): String
}
