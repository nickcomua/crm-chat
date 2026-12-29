package app.crmchat.android

import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import android.util.Log
import androidx.core.app.Person
import androidx.core.content.pm.ShortcutInfoCompat
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.core.graphics.drawable.IconCompat
import java.util.UUID
import org.json.JSONArray
import org.json.JSONException

/**
 * Chats in Android's own share sheet (res/xml/shortcuts.xml), as the page
 * says which (web/src/shareTargets.ts). Android keeps their names and
 * pictures itself, for the sheet and the app's icon, so those that are no
 * longer said are taken away at once.
 *
 * Android tells them apart by an id that other apps may see: a random one,
 * as a chat's own may be a phone number.
 */
object ShareTargets {
  private const val LOG_TAG = "CrmChatShare"
  private const val PREFERENCES = "share-targets"
  private const val CATEGORY = "app.crmchat.android.category.CHAT"

  // An adaptive icon's middle, which every phone shows, is two thirds of it.
  private const val ICON = 288
  private const val EDGE = ICON / 6

  /** The chats, first to last, in place of those before. False: Android took
   *  none for now (it limits how often an app away from the screen asks). */
  @Synchronized
  fun publish(context: Context, chats: String): Boolean {
    val wanted = read(chats)
    val known = idsOf(context)
    val most = ShortcutManagerCompat.getMaxShortcutCountPerActivity(context)
    val shown = wanted.take(most)
    Log.i(LOG_TAG, "share targets: ${shown.size} of ${wanted.size}, at most $most")
    val ids = shown.associate { it.chat to (known[it.chat] ?: UUID.randomUUID().toString()) }
    return try {
      remove(context, known.filterKeys { it !in ids }.values.toList())
      val edit = preferences(context).edit()
      ids.forEach { (chat, id) -> edit.putString(id, chat) }
      edit.apply()
      if (shown.isEmpty()) {
        ShortcutManagerCompat.removeAllDynamicShortcuts(context)
        return true
      }
      ShortcutManagerCompat.setDynamicShortcuts(
        context,
        shown.mapIndexed { rank, chat -> shortcut(context, ids.getValue(chat.chat), chat, rank) },
      )
    } catch (error: RuntimeException) {
      // The phone is locked since its start, or its launcher refuses.
      Log.w(LOG_TAG, "no share targets: ${error.javaClass.simpleName}")
      false
    }
  }

  /** Takes away the chats that are not among these. */
  @Synchronized
  fun keep(context: Context, chats: String) {
    val kept =
      try {
        val list = JSONArray(chats)
        (0 until list.length()).map { list.getString(it) }.toSet()
      } catch (error: JSONException) {
        emptySet()
      }
    try {
      remove(context, idsOf(context).filterKeys { it !in kept }.values.toList())
    } catch (error: RuntimeException) {
      Log.w(LOG_TAG, "share targets stay: ${error.javaClass.simpleName}")
    }
  }

  /** Published ids by chat. */
  private fun idsOf(context: Context): Map<String, String> =
    preferences(context).all.mapNotNull { (id, chat) -> (chat as? String)?.let { it to id } }
      .toMap()

  private fun remove(context: Context, ids: List<String>) {
    if (ids.isEmpty()) {
      return
    }
    ShortcutManagerCompat.removeLongLivedShortcuts(context, ids)
    ShortcutManagerCompat.removeDynamicShortcuts(context, ids)
    // Forgotten only then: what could not be taken away is tried again.
    preferences(context).edit().apply { ids.forEach(::remove) }.apply()
  }

  /** The chat a target stands for; none for one that was taken away. */
  fun chatOf(context: Context, id: String): String? = preferences(context).getString(id, null)

  private class Chat(val chat: String, val title: String, val picture: String)

  private fun read(chats: String): List<Chat> =
    try {
      val list = JSONArray(chats)
      (0 until list.length()).map {
        val chat = list.getJSONObject(it)
        Chat(chat.getString("chat"), chat.getString("title"), chat.optString("picture"))
      }.distinctBy { it.chat }
    } catch (error: JSONException) {
      emptyList()
    }

  private fun shortcut(
    context: Context,
    id: String,
    chat: Chat,
    rank: Int,
  ): ShortcutInfoCompat {
    val label = chat.title.ifBlank { Words.say(context, "Chat") }
    val icon =
      Shortcuts.face(chat.picture)?.let { IconCompat.createWithAdaptiveBitmap(adaptive(it)) }
        ?: IconCompat.createWithResource(context, R.mipmap.ic_launcher)
    return ShortcutInfoCompat.Builder(context, id)
      .setShortLabel(label.take(30))
      .setLongLabel(label.take(60))
      .setIcon(icon)
      .setRank(rank)
      .setLongLived(true)
      .setCategories(setOf(CATEGORY))
      .setPerson(Person.Builder().setName(label).setIcon(icon).build())
      .setIntent(
        Intent(context, MainActivity::class.java)
          .setAction(MainActivity.ACTION_OPEN_CHAT)
          .putExtra(MainActivity.EXTRA_CHAT, chat.chat),
      )
      .build()
  }

  /** The picture in the middle, and behind it itself again, larger: what a
   *  phone with another shape of icons shows of the edge. */
  private fun adaptive(face: Bitmap): Bitmap {
    val icon = Bitmap.createBitmap(ICON, ICON, Bitmap.Config.ARGB_8888)
    val paint = Paint(Paint.FILTER_BITMAP_FLAG or Paint.ANTI_ALIAS_FLAG)
    Canvas(icon).apply {
      drawBitmap(face, null, Rect(-EDGE, -EDGE, ICON + EDGE, ICON + EDGE), paint)
      drawBitmap(face, null, Rect(EDGE, EDGE, ICON - EDGE, ICON - EDGE), paint)
    }
    return icon
  }

  private fun preferences(context: Context) =
    context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)
}
