package app.crmchat.android

import android.content.Context
import java.security.SecureRandom
import javax.crypto.Mac
import javax.crypto.spec.SecretKeySpec

/**
 * What Android and other apps (those that read notifications, the home
 * screen) know a chat or a person by. A chat's own id may be a phone number;
 * this one says nothing without the secret kept here. It stays the same, as
 * what the person sets for a conversation in Android goes by it.
 */
object ChatIds {
  private const val PREFERENCES = "chat-ids"
  private const val SECRET = "secret"

  @Synchronized
  private fun secret(context: Context): ByteArray {
    val preferences = context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)
    val kept = preferences.getString(SECRET, null) ?: hex(ByteArray(16).also(SecureRandom()::nextBytes))
      .also { preferences.edit().putString(SECRET, it).apply() }
    return kept.toByteArray()
  }

  fun of(context: Context, chat: String): String {
    val mac = Mac.getInstance("HmacSHA256")
    mac.init(SecretKeySpec(secret(context), "HmacSHA256"))
    return hex(mac.doFinal(chat.toByteArray()).copyOf(16))
  }

  private fun hex(bytes: ByteArray) = bytes.joinToString("") { "%02x".format(it) }
}
