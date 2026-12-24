package app.crmchat.android

import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.Base64
import androidx.core.content.pm.ShortcutInfoCompat
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.core.graphics.drawable.IconCompat

/** A chat's icon on the home screen (web/src/shareIn.ts), which opens it. */
object Shortcuts {
  /**
   * Asks Android to put it there; Android asks the person. False where the
   * home screen takes none.
   */
  fun add(context: Context, chat: String, title: String, picture: String): Boolean {
    val label = title.ifBlank { Words.say(context, "Chat") }
    val shortcut =
      ShortcutInfoCompat.Builder(context, "chat:$chat")
        .setShortLabel(label.take(30))
        .setLongLabel(label.take(60))
        .setIcon(
          face(picture)?.let(IconCompat::createWithBitmap)
            ?: IconCompat.createWithResource(context, R.mipmap.ic_launcher),
        )
        .setIntent(
          Intent(context, MainActivity::class.java)
            .setAction(MainActivity.ACTION_OPEN_CHAT)
            .putExtra(MainActivity.EXTRA_CHAT, chat),
        )
        .build()
    return ShortcutManagerCompat.requestPinShortcut(context, shortcut, null)
  }

  /** The page's PNG, as a data address; none if it is no picture. */
  private fun face(picture: String): Bitmap? =
    try {
      val bytes = Base64.decode(picture.substringAfter("base64,", ""), Base64.DEFAULT)
      BitmapFactory.decodeByteArray(bytes, 0, bytes.size)
    } catch (error: IllegalArgumentException) {
      null
    }
}
