package app.crmchat.android

import android.annotation.TargetApi
import android.app.Notification
import android.app.Person
import android.content.Context
import android.content.Intent
import android.content.pm.ShortcutInfo
import android.content.pm.ShortcutManager
import android.graphics.Bitmap
import android.graphics.drawable.Icon
import android.os.Build
import android.util.Log
import org.json.JSONObject

/**
 * Puts the chat's photo on its notification, and each writer's at their
 * message in a group: `face`, a file, and `who` of the groups Rust answers
 * (crates/share/src/faces.rs); without a photo their letter (ChatFace.kt).
 *
 * Android draws a conversation's picture in place of the app's icon, and
 * takes it from a shortcut of the app that the notification names. Android
 * keeps such a shortcut by itself from the moment the notification is
 * posted, so it is taken out of the app's list right after ([posted]): the
 * list is for the chats of the share sheet (ShareTargets.kt), and has room
 * for few.
 */
object NoticeFaces {
  private const val LOG_TAG = "CrmChatPush"

  /** Behind every chat of the share sheet. */
  private const val LAST = 10_000

  /**
   * `notification` with the photos of `group`. `target`: the chat's shortcut
   * in the share sheet, if it is there; `opens`: what opens the chat. `again`:
   * it is up, and only changes its looks. Whatever goes wrong, there is a notification.
   */
  fun on(
    context: Context,
    notification: Notification,
    group: JSONObject,
    target: String?,
    opens: Intent,
    again: Boolean = false,
  ): Notification =
    try {
      dress(context, notification, group, target, opens, again)
    } catch (error: RuntimeException) {
      Log.w(LOG_TAG, "crm-chat: a notification without its photo: ${error.javaClass.simpleName}")
      notification
    }

  private fun dress(
    context: Context,
    notification: Notification,
    group: JSONObject,
    target: String?,
    opens: Intent,
    again: Boolean,
  ): Notification {
    val title = group.optString("title")
    val isGroup = group.optBoolean("isGroup")
    val photo = group.optString("face").ifEmpty { null }?.let(ChatFace::round)
    val face = photo ?: ChatFace.letter(title, isGroup)
    val builder = Notification.Builder.recoverBuilder(context, notification)
      .setLargeIcon(Icon.createWithBitmap(face))
    if (again) {
      builder.setOnlyAlertOnce(true)
    }
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
      messages(context, notification, group, face)?.let(builder::setStyle)
      shortcut(context, group.optString("chatId"), title, face, photo != null, target, opens)
        ?.let(builder::setShortcutId)
    }
    return builder.build()
  }

  /** What a writer in `group` (`who`) is known by in the notification. */
  fun keyOf(context: Context, who: String): String? =
    who.ifEmpty { null }?.let { ChatIds.of(context, "who:$it") }

  @TargetApi(Build.VERSION_CODES.R)
  @Suppress("DEPRECATION")
  private fun messages(
    context: Context,
    notification: Notification,
    group: JSONObject,
    face: Bitmap,
  ): Notification.MessagingStyle? {
    val extras = notification.extras
    val me = extras.getParcelable<Person>(Notification.EXTRA_MESSAGING_PERSON) ?: return null
    val isGroup = extras.getBoolean(Notification.EXTRA_IS_GROUP_CONVERSATION)
    val style = Notification.MessagingStyle(me)
      .setConversationTitle(extras.getCharSequence(Notification.EXTRA_CONVERSATION_TITLE))
      .setGroupConversation(isGroup)
    val photos = HashMap<String, String>()
    val notices = group.optJSONArray("notices")
    for (index in 0 until (notices?.length() ?: 0)) {
      val notice = notices?.optJSONObject(index) ?: continue
      val key = keyOf(context, notice.optString("who")) ?: continue
      notice.optString("face").ifEmpty { null }?.let { photos[key] = it }
    }
    // One picture for all of a writer's messages.
    val drawn = HashMap<String, Icon>()
    val said = Notification.MessagingStyle.Message.getMessagesFromBundleArray(
      extras.getParcelableArray(Notification.EXTRA_MESSAGES),
    )
    for (message in said) {
      val writer = message.senderPerson
      if (writer == null) {
        style.addMessage(message)
        continue
      }
      val name = writer.name?.toString().orEmpty()
      val photo = writer.key?.let(photos::get)
      val icon = when {
        !isGroup -> drawn.getOrPut("") { Icon.createWithBitmap(face) }
        // From an earlier message, which had their photo.
        photo == null && writer.icon != null -> writer.icon
        else -> drawn.getOrPut("${writer.key}\n$name") { Icon.createWithBitmap(ChatFace.of(photo, name, false)) }
      }
      val again = Notification.MessagingStyle.Message(
        message.text,
        message.timestamp,
        writer.toBuilder().setIcon(icon).build(),
      )
      message.dataMimeType?.let { again.setData(it, message.dataUri) }
      style.addMessage(again)
    }
    return style
  }

  /**
   * The id of the chat's shortcut, there for the notification to name; none
   * where Android takes none now. One of the share sheet stays as it is but
   * for its picture.
   */
  @TargetApi(Build.VERSION_CODES.R)
  private fun shortcut(
    context: Context,
    chat: String,
    title: String,
    face: Bitmap,
    isPhoto: Boolean,
    target: String?,
    opens: Intent,
  ): String? {
    if (chat.isEmpty()) {
      return null
    }
    try {
      val manager = context.getSystemService(ShortcutManager::class.java) ?: return null
      val published = manager.dynamicShortcuts
      val shared = target?.let { id -> published.firstOrNull { it.id == id } }
      // The page's picture may be newer than none here.
      if (shared != null && !isPhoto) {
        return shared.id
      }
      // Another would push the last one of the share sheet out.
      if (shared == null && published.size >= manager.maxShortcutCountPerActivity) {
        return null
      }
      val label = title.ifBlank { Words.say(context, "Chat") }
      val icon = Icon.createWithAdaptiveBitmap(ChatFace.adaptive(face))
      val shortcut = ShortcutInfo.Builder(context, shared?.id ?: ChatIds.of(context, chat))
        .setShortLabel(shared?.shortLabel ?: label.take(30))
        .setLongLabel(shared?.longLabel ?: label.take(60))
        .setIcon(icon)
        .setRank(shared?.rank ?: LAST)
        .setLongLived(true)
        .setPerson(Person.Builder().setName(label).setIcon(icon).build())
        .setIntent(opens)
      shared?.categories?.let(shortcut::setCategories)
      val made = shortcut.build()
      manager.pushDynamicShortcut(made)
      return made.id
    } catch (error: RuntimeException) {
      // The phone is locked since its start, or its launcher refuses.
      Log.w(LOG_TAG, "crm-chat: no conversation: ${error.javaClass.simpleName}")
      return null
    }
  }

  /** The notification is posted: its shortcut leaves the app's list, but for
   *  one of the share sheet. */
  fun posted(context: Context, group: JSONObject, target: String?) {
    val chat = group.optString("chatId")
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R || chat.isEmpty()) {
      return
    }
    val id = ChatIds.of(context, chat)
    if (id == target) {
      return
    }
    try {
      context.getSystemService(ShortcutManager::class.java)?.removeDynamicShortcuts(listOf(id))
    } catch (error: RuntimeException) {
      Log.w(LOG_TAG, "crm-chat: a conversation stays: ${error.javaClass.simpleName}")
    }
  }

  /** Android forgets the names and pictures of the chats, but for those of
   *  the share sheet: the app was locked. */
  fun forget(context: Context, targets: Set<String>) {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) {
      return
    }
    try {
      val manager = context.getSystemService(ShortcutManager::class.java) ?: return
      val kept = manager.getShortcuts(ShortcutManager.FLAG_MATCH_CACHED or ShortcutManager.FLAG_MATCH_DYNAMIC)
        .map { it.id }.filter { it !in targets }
      if (kept.isNotEmpty()) {
        manager.removeLongLivedShortcuts(kept)
        manager.removeDynamicShortcuts(kept)
      }
    } catch (error: RuntimeException) {
      Log.w(LOG_TAG, "crm-chat: conversations stay: ${error.javaClass.simpleName}")
    }
  }
}
