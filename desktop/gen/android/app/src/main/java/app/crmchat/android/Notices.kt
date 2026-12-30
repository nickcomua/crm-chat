package app.crmchat.android

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.app.Person
import androidx.core.app.RemoteInput
import org.json.JSONArray
import org.json.JSONObject

/**
 * The app's message notifications: one per chat, as TDLib's notification
 * groups stand (`NoticeGroup` in crates/telegram/src/push.rs). TDLib has
 * already left out muted chats. A group with no notices left (read
 * elsewhere, or deleted) takes its notification down.
 */
object Notices {
  const val CHANNEL = "messages"
  const val WORK_CHANNEL = "background"
  const val STAY_CHANNEL = "connected"
  private const val REMINDERS_CHANNEL = "reminders"

  /** Marks a notification that has no words to take out. */
  private const val IS_BARE = "app.crmchat.android.bare"

  /** Whose notification it is, and when its newest message was written. */
  private const val CHAT = "app.crmchat.android.chat"
  private const val NEWEST = "app.crmchat.android.newest"

  /** How long Android gets to take notifications down. */
  private const val GONE_MS = 300L

  /** At most this many messages in a notification (as desktop/src/notices.rs). */
  private const val SHOWN = 5

  /**
   * The tag of a notification for a group that several of one's own accounts
   * are in, whichever of them it opens as. No registration is called so.
   */
  const val ALL = "all"

  /**
   * When a push's own message was shown, by tag and group: the account's
   * chat list may not have it yet, which does not mean that it was read.
   */
  private val fromPush = java.util.concurrent.ConcurrentHashMap<String, Long>()
  private const val LISTED_MS = 60_000L

  private fun isListed(account: String, id: Int): Boolean {
    val shown = fromPush[key(account, id)] ?: return true
    return SystemClock.elapsedRealtime() - shown > LISTED_MS
  }

  /** One at a time for each network: what is asked last is shown last. */
  private val turns = HashMap<String, Any>()

  /** Brings the photos a notification was shown without. */
  private val photos = java.util.concurrent.Executors.newSingleThreadExecutor()

  /** Asks `network` what to show and shows it, while nobody else does. */
  fun turn(network: String, work: () -> Unit) {
    val turn = synchronized(turns) { turns.getOrPut(network) { Any() } }
    synchronized(turn) { work() }
  }

  fun channels(context: Context) {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) {
      return
    }
    val manager = context.getSystemService(NotificationManager::class.java)
    manager.createNotificationChannel(
      NotificationChannel(CHANNEL, Words.say(context, "Messages"), NotificationManager.IMPORTANCE_HIGH),
    )
    manager.createNotificationChannel(
      NotificationChannel(REMINDERS_CHANNEL, Words.say(context, "Reminders"), NotificationManager.IMPORTANCE_HIGH),
    )
    manager.createNotificationChannel(
      NotificationChannel(
        STAY_CHANNEL,
        Words.say(context, "Connected in the background"),
        NotificationManager.IMPORTANCE_MIN,
      ),
    )
    manager.createNotificationChannel(
      NotificationChannel(
        WORK_CHANNEL,
        Words.say(context, "Checking for messages"),
        NotificationManager.IMPORTANCE_MIN,
      ),
    )
  }

  /**
   * Applies `{"groups": [...]}` from `network`'s client; logs
   * `{"error": ...}`. With `complete`, a registration whose answer lists
   * every chat to show (the woken networks'), that registration's other
   * notifications are taken down, but for those in `keep`. Returns the
   * groups shown.
   */
  fun show(
    context: Context,
    answer: String,
    network: String,
    complete: String? = null,
    keep: Set<Int> = emptySet(),
    add: Boolean = false,
    again: Boolean = true,
  ): Set<Int> {
    val json = try {
      JSONObject(answer)
    } catch (error: Exception) {
      return emptySet()
    }
    if (json.has("error")) {
      // TDLib's error codes and our own words, never message contents.
      Log.e(Pushes.LOG_TAG, "crm-chat: push not shown: ${json.optString("error").take(120)}")
    }
    val groups = json.optJSONArray("groups") ?: return emptySet()
    channels(context)
    val shown = HashSet<Int>()
    for (index in 0 until groups.length()) {
      groups.optJSONObject(index)?.let {
        shown.add(it.optInt("group"))
        val key = key(Pushes.Instance(network, it.optString("account")).name, it.optInt("group"))
        if (add) {
          fromPush[key] = SystemClock.elapsedRealtime()
        } else {
          fromPush.remove(key)
        }
        show(context, it, network, add, again)
      }
    }
    if (complete != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
      val manager = context.getSystemService(NotificationManager::class.java)
      for (active in manager.activeNotifications) {
        if (active.tag == complete && active.id !in shown && active.id !in keep && isListed(complete, active.id)) {
          cancel(context, complete, active.id)
        }
      }
    }
    if (shown.isNotEmpty() && !AppLock.hidesWords(context)) {
      bringPhotos(context.applicationContext, network)
    }
    return shown
  }

  /**
   * The photos that were not on this device yet, or are others now: once
   * they are here the notifications that are up get them, without a sound.
   */
  private fun bringPhotos(context: Context, network: String) = photos.execute {
    try {
      val answer = JSONObject(TelegramPush.faces(context.applicationInfo.dataDir, network))
      val groups = answer.optJSONArray("groups") ?: JSONArray()
      for (index in 0 until groups.length()) {
        groups.optJSONObject(index)?.let { turn(network) { redraw(context, it, network) } }
      }
    } catch (error: Exception) {
      Log.w(Pushes.LOG_TAG, "crm-chat: no photos: ${error.javaClass.simpleName}")
    }
  }

  /** The app is left: the photos of the newest chats are kept for the
   *  notifications that come while it is closed. */
  fun keepPhotos(context: Context) = photos.execute {
    try {
      val accounts = JSONArray()
      for (name in Pushes.accounts(context)) {
        val one = Pushes.instance(name)
        accounts.put(JSONArray().put(one.network).put(one.account))
      }
      TelegramPush.facesAhead(context.applicationInfo.dataDir, accounts.toString())
    } catch (error: Exception) {
      Log.w(Pushes.LOG_TAG, "crm-chat: photos not kept: ${error.javaClass.simpleName}")
    }
  }

  private fun redraw(context: Context, group: JSONObject, network: String) {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M || AppLock.hidesWords(context)) {
      return
    }
    post(context, group) { target ->
      NoticePosts.change(context, tagOf(group, network), group.optInt("group")) { up ->
        if (up.extras.getBoolean(IS_BARE)) {
          null
        } else {
          NoticeFaces.on(context, up, group, target, opens(context, group.optString("chatId")), again = true)
        }
      }
    }
  }

  /** Posts a chat's notification, with the chat's place in the share sheet if
   *  it has one. */
  private fun post(context: Context, group: JSONObject, notify: (String?) -> Unit) = synchronized(ShareTargets) {
    val target = ShareTargets.idOf(context, group.optString("chatId"))
    notify(target)
    NoticeFaces.posted(context, group, target)
  }

  /** The notification's tag: the registration, which tells the networks'
   *  accounts apart. */
  private fun tagOf(group: JSONObject, network: String): String =
    if (group.optString("all").isNotEmpty()) {
      ALL
    } else {
      Pushes.Instance(network, group.optString("account")).name
    }

  /** Whether all of `notices` were shown before. */
  private fun isOld(context: Context, notices: JSONArray, account: String, id: Int): Boolean {
    val before = Sounded.of(context, key(account, id)) ?: return false
    return (0 until notices.length()).none {
      val notice = notices.optJSONObject(it)
      notice != null && before.isBefore(notice.optInt("id"), notice.optLong("date"))
    }
  }

  private fun isUp(context: Context, account: String, id: Int): Boolean =
    Build.VERSION.SDK_INT < Build.VERSION_CODES.M ||
      context.getSystemService(NotificationManager::class.java)
        .activeNotifications.any { it.tag == account && it.id == id }

  /**
   * With `add`, the notices join the messages the chat's notification shows.
   * Without `again`, one the person swiped away stays away until there is
   * something new.
   */
  private fun show(context: Context, group: JSONObject, network: String, add: Boolean, again: Boolean) {
    val all = group.optString("all").ifEmpty { null }
    val account = tagOf(group, network)
    val id = group.optInt("group")
    val notices = group.optJSONArray("notices")
    // A user added twice: the other account notifies.
    val silent = all == null && Pushes.isSilent(context, group.optString("account"))
    if (silent || notices == null || notices.length() == 0) {
      cancel(context, account, id)
      return
    }
    // Messages' ids are each account's own: with `all` the group says it.
    val old = if (all != null) group.optBoolean("old") else isOld(context, notices, account, id)
    if (!again && old && !isUp(context, account, id)) {
      return
    }
    val title = group.optString("title")
    val isGroup = group.optBoolean("isGroup")
    val me = Person.Builder().setName(Words.say(context, "You")).build()
    val style = NotificationCompat.MessagingStyle(me)
      .setGroupConversation(isGroup)
    if (isGroup) {
      style.setConversationTitle(title)
    }
    if (add) {
      // A pushed message: the ones already shown stay above it.
      earlier(context, account, id)?.let { old ->
        val newest = notices.optJSONObject(0)?.optLong("date")?.times(1000) ?: Long.MAX_VALUE
        old.messages.filter { it.timestamp < newest }.takeLast(SHOWN - 1).forEach { style.addMessage(it) }
      }
    }
    val before = Sounded.of(context, key(account, id))
    var newest = before ?: Sounded.Mark(0, 0)
    var loud = false
    var written = 0L
    for (index in 0 until notices.length()) {
      val notice = notices.optJSONObject(index) ?: continue
      val name = notice.optString("sender").ifEmpty { title }
      style.addMessage(
        notice.optString("text"),
        notice.optLong("date") * 1000,
        Person.Builder()
          .setName(name.ifEmpty { "Telegram" })
          .setKey(NoticeFaces.keyOf(context, notice.optString("who")))
          .build(),
      )
      val noticeId = notice.optInt("id")
      val date = notice.optLong("date")
      written = maxOf(written, date)
      newest = Sounded.Mark(maxOf(newest.id, noticeId), maxOf(newest.date, date))
      // Only a notice not shown before makes a sound, and not a silent one.
      val news = all != null || before?.isBefore(noticeId, date) != false
      if (news && !notice.optBoolean("silent")) {
        loud = true
      }
    }
    Sounded.keep(context, key(account, id), newest)
    val request = key(account, id).hashCode()
    val about = PushWork.About(
      Pushes.Instance(network, group.optString("account")).name,
      id,
      group.optString("chatId"),
      all,
    )
    val reply = NotificationCompat.Action.Builder(
      0,
      Words.say(context, "Reply"),
      PushWork.replyIntent(context, about, request),
    )
      .addRemoteInput(RemoteInput.Builder(PushWork.REPLY_KEY).setLabel(Words.say(context, "Message")).build())
      .setSemanticAction(NotificationCompat.Action.SEMANTIC_ACTION_REPLY)
      .setShowsUserInterface(false)
      .build()
    val read = NotificationCompat.Action.Builder(
      0,
      Words.say(context, "Mark read"),
      PushWork.readIntent(context, about, request),
    )
      .setSemanticAction(NotificationCompat.Action.SEMANTIC_ACTION_MARK_AS_READ)
      .setShowsUserInterface(false)
      .build()
    val opens = openChat(context, group.optString("chatId"), request)
    // For the moment when it is read on this device only (`takeDownSeen`).
    val known = Bundle().apply {
      putString(CHAT, group.optString("chatId"))
      putLong(NEWEST, written)
    }
    fun showBare() =
      NoticePosts.show(context, account, id, bare(context, false, opens, !loud).apply { extras.putAll(known) })
    if (AppLock.hidesWords(context)) {
      showBare()
      return
    }
    val notification = NotificationCompat.Builder(context, CHANNEL)
      .setSmallIcon(R.drawable.ic_notification)
      .setContentTitle(title)
      .setStyle(style)
      .setCategory(NotificationCompat.CATEGORY_MESSAGE)
      .setPriority(NotificationCompat.PRIORITY_HIGH)
      .setContentIntent(opens)
      .setAutoCancel(true)
      .setSilent(!loud)
      .addAction(reply)
      .addAction(read)
      .build()
    notification.extras.putAll(known)
    post(context, group) { target ->
      val pictured = NoticeFaces.on(context, notification, group, target, opens(context, group.optString("chatId")))
      // Locked while the picture was drawn.
      if (AppLock.hidesWords(context)) showBare() else NoticePosts.show(context, account, id, pictured)
    }
  }

  /**
   * A notification while the app is locked (AppLock.kt): that something
   * came, and no name, text, picture or answer. A tap opens the lock.
   */
  private fun bare(context: Context, reminder: Boolean, opens: PendingIntent?, silent: Boolean): Notification =
    NotificationCompat.Builder(context, if (reminder) REMINDERS_CHANNEL else CHANNEL)
      .setSmallIcon(R.drawable.ic_notification)
      .setContentTitle(Words.say(context, if (reminder) "Reminder" else "New message"))
      .setCategory(if (reminder) NotificationCompat.CATEGORY_REMINDER else NotificationCompat.CATEGORY_MESSAGE)
      .setPriority(NotificationCompat.PRIORITY_HIGH)
      .setContentIntent(opens)
      .setAutoCancel(true)
      .setSilent(silent)
      .addExtras(Bundle().apply { putBoolean(IS_BARE, true) })
      .build()

  /** Takes the words out of the notifications that are up: the app was locked. */
  fun hideWords(context: Context) {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M) {
      return
    }
    NoticeFaces.forget(context, ShareTargets.ids(context))
    val manager = context.getSystemService(NotificationManager::class.java)
    // Android takes about five updates of an app's notifications a second and
    // drops the rest, which would keep their words. Taking one down is never
    // dropped, so all go first and come back bare once they are gone.
    val taken = manager.activeNotifications.filter {
      val category = it.notification.category
      (category == NotificationCompat.CATEGORY_REMINDER || category == NotificationCompat.CATEGORY_MESSAGE) &&
        !it.notification.extras.getBoolean(IS_BARE)
    }
    taken.forEach { NoticePosts.cancel(context, it.tag, it.id) }
    if (taken.isEmpty()) {
      return
    }
    Handler(Looper.getMainLooper()).postDelayed({
      // One that was answered from does not go (`answered`): it is replaced.
      val up = manager.activeNotifications.filter { it.notification.extras.getBoolean(IS_BARE) }
        .map { it.tag to it.id }.toSet()
      for (one in taken.filter { (it.tag to it.id) !in up }) {
        val reminder = one.notification.category == NotificationCompat.CATEGORY_REMINDER
        try {
          val again = bare(context, reminder, one.notification.contentIntent, true)
          again.extras.putString(CHAT, one.notification.extras.getString(CHAT))
          again.extras.putLong(NEWEST, one.notification.extras.getLong(NEWEST))
          NoticePosts.show(context, one.tag, one.id, again)
        } catch (error: SecurityException) {
          // Notifications are not allowed.
        }
      }
    }, GONE_MS)
  }

  /** The messages the chat's notification shows now, if it is up. */
  private fun earlier(context: Context, account: String, group: Int): NotificationCompat.MessagingStyle? {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M) {
      return null
    }
    val manager = context.getSystemService(NotificationManager::class.java)
    val active = manager.activeNotifications.firstOrNull { it.tag == account && it.id == group } ?: return null
    return NotificationCompat.MessagingStyle.extractMessagingStyleFromNotification(active.notification)
  }

  fun cancel(context: Context, account: String, group: Int) {
    Sounded.forget(context, key(account, group))
    NoticePosts.cancel(context, account, group)
  }

  /**
   * Takes down the notifications of messages that were read on this device
   * only (ghost mode): the network counts them as unread and says nothing.
   */
  fun takeDownSeen(context: Context) {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M) {
      return
    }
    val up = context.getSystemService(NotificationManager::class.java).activeNotifications
      .filter { it.notification.extras.getLong(NEWEST) > 0 }
    if (up.isEmpty()) {
      return
    }
    val seen = try {
      JSONObject(TelegramPush.seen(context.applicationInfo.dataDir))
    } catch (error: Exception) {
      return
    }
    for (one in up) {
      val chat = one.notification.extras.getString(CHAT).orEmpty()
      if (seen.optLong(chat) >= one.notification.extras.getLong(NEWEST)) {
        cancel(context, one.tag.orEmpty(), one.id)
      }
    }
  }

  /**
   * Takes down a notification that was answered from. Since Android 15 one
   * with an answer stays, whoever cancels it, until its app has posted it
   * again; so it is, without a sound, and then it goes. Not on the main thread.
   */
  fun answered(context: Context, account: String, group: Int) {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.VANILLA_ICE_CREAM) {
      context.getSystemService(NotificationManager::class.java).activeNotifications
        .firstOrNull { it.tag == account && it.id == group }
        ?.let { up ->
          val again = Notification.Builder.recoverBuilder(context, up.notification)
            .setOnlyAlertOnce(true)
            .build()
          try {
            NotificationManagerCompat.from(context).notify(account, group, again)
            Thread.sleep(GONE_MS)
          } catch (error: SecurityException) {
            // Notifications are not allowed.
          }
        }
    }
    cancel(context, account, group)
  }

  /** Puts `line` in place of the chat's notification, for a reply that failed. */
  fun failed(context: Context, account: String, group: Int, line: String) {
    val notification = NotificationCompat.Builder(context, CHANNEL)
      .setSmallIcon(R.drawable.ic_notification)
      .setContentTitle(line)
      .setAutoCancel(true)
      .build()
    try {
      NotificationManagerCompat.from(context).notify(account, group, notification)
    } catch (error: SecurityException) {
      // Notifications are not allowed.
    }
  }

  private fun opens(context: Context, chatId: String) =
    Intent(context, MainActivity::class.java)
      .setAction(MainActivity.ACTION_OPEN_CHAT)
      .putExtra(MainActivity.EXTRA_CHAT, chatId)

  /** Opens the app on the chat (`takeChat` in MainActivity). */
  private fun openChat(context: Context, chatId: String, request: Int): PendingIntent {
    val intent = opens(context, chatId).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    return PendingIntent.getActivity(
      context,
      request,
      intent,
      PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
    )
  }

  /**
   * A reminder the person set (Reminders.kt). A tap opens what `opens`
   * names, `reminder:<id>`, as a chat's notification opens its chat.
   */
  fun remind(context: Context, opens: String, title: String, line: String) {
    channels(context)
    val tap = openChat(context, opens, opens.hashCode())
    val notification = if (AppLock.hidesWords(context)) bare(context, true, tap, false) else NotificationCompat.Builder(context, REMINDERS_CHANNEL)
      .setSmallIcon(R.drawable.ic_notification)
      .setContentTitle(title)
      .setContentText(line)
      .setStyle(NotificationCompat.BigTextStyle().bigText(line))
      .setCategory(NotificationCompat.CATEGORY_REMINDER)
      .setPriority(NotificationCompat.PRIORITY_HIGH)
      .setContentIntent(tap)
      .setAutoCancel(true)
      .build()
    try {
      NotificationManagerCompat.from(context).notify(opens, 0, notification)
    } catch (error: SecurityException) {
      // Notifications are not allowed; the page lists it as due.
    }
  }

  private fun key(account: String, group: Int) = "$account/$group"
}
