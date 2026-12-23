package app.crmchat.android

import android.content.ContentResolver
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.OpenableColumns
import android.util.Base64
import android.util.Log
import androidx.core.content.IntentCompat
import java.io.IOException
import java.io.InputStream
import org.json.JSONArray
import org.json.JSONObject

/**
 * What another app shares into this one (web/src/shareIn.ts): a text, or
 * files. It waits here until the page asks, and the page asks the person
 * which chat it is for: nothing is sent by itself.
 */
object ShareIn {
  private const val LOG_TAG = "CrmChatShare"
  private const val CHUNK = 768 * 1024
  private const val MOST_FILES = 30

  private var text = ""
  private var files: List<Uri> = emptyList()
  private var waiting = false
  private var open: Pair<Int, InputStream>? = null

  /** Takes a share; false for any other intent. */
  @Synchronized
  fun note(context: Context, intent: Intent?): Boolean {
    if (intent == null) {
      return false
    }
    val uris =
      when (intent.action) {
        Intent.ACTION_SEND ->
          listOfNotNull(
            IntentCompat.getParcelableExtra(intent, Intent.EXTRA_STREAM, Uri::class.java),
          )
        Intent.ACTION_SEND_MULTIPLE ->
          IntentCompat
            .getParcelableArrayListExtra(intent, Intent.EXTRA_STREAM, Uri::class.java)
            .orEmpty()
        else -> return false
      }
    // Opened from the list of recent apps: the same share, a second time.
    if (intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) {
      return false
    }
    close()
    text = intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString().orEmpty()
    files = uris.filter { foreign(context, it) }.take(MOST_FILES)
    waiting = text.isNotEmpty() || files.isNotEmpty()
    return waiting
  }

  /**
   * Only what another app gives out. A `file:` address, or one of this
   * app's own provider, could name this app's own files: another app would
   * have the person send their sessions away.
   */
  private fun foreign(context: Context, uri: Uri): Boolean {
    val host = uri.authority.orEmpty().substringAfterLast('@')
    return uri.scheme == ContentResolver.SCHEME_CONTENT &&
      host.isNotEmpty() &&
      host != context.packageName &&
      !host.startsWith("${context.packageName}.")
  }

  /** The share as JSON, once; "" when there is none. */
  @Synchronized
  fun take(context: Context): String {
    if (!waiting) {
      return ""
    }
    waiting = false
    val list = JSONArray()
    for (uri in files) {
      list.put(describe(context, uri))
    }
    return JSONObject().put("text", text).put("files", list).toString()
  }

  private fun describe(context: Context, uri: Uri): JSONObject {
    var name = ""
    try {
      context.contentResolver
        .query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
        ?.use { row ->
          if (row.moveToFirst()) {
            name = row.getString(0).orEmpty()
          }
        }
    } catch (error: RuntimeException) {
      Log.w(LOG_TAG, "no name: ${error.javaClass.simpleName}")
    }
    val mime =
      try {
        context.contentResolver.getType(uri)
      } catch (error: RuntimeException) {
        null
      }
    return JSONObject()
      .put("name", name.ifEmpty { "file" })
      .put("mime", mime ?: "application/octet-stream")
  }

  /**
   * The next part of a file, base64; "" at its end, "!" when it cannot be
   * read. The page reads one file after the other, each from its start.
   */
  @Synchronized
  fun read(context: Context, index: Int): String {
    val uri = files.getOrNull(index) ?: return "!"
    return try {
      val stream =
        open?.takeIf { it.first == index }?.second
          ?: run {
            close()
            val fresh = context.contentResolver.openInputStream(uri) ?: return "!"
            open = index to fresh
            fresh
          }
      val part = ByteArray(CHUNK)
      var length = 0
      while (length < CHUNK) {
        val read = stream.read(part, length, CHUNK - length)
        if (read < 0) {
          break
        }
        length += read
      }
      if (length == 0) {
        close()
        ""
      } else {
        Base64.encodeToString(part, 0, length, Base64.NO_WRAP)
      }
    } catch (error: IOException) {
      failed(error)
    } catch (error: RuntimeException) {
      // The other app's provider: gone, or no longer lets this app in.
      failed(error)
    }
  }

  private fun failed(error: Exception): String {
    Log.w(LOG_TAG, "not read: ${error.javaClass.simpleName}")
    close()
    return "!"
  }

  private fun close() {
    try {
      open?.second?.close()
    } catch (error: IOException) {
      // Nothing more is read from it.
    }
    open = null
  }
}
