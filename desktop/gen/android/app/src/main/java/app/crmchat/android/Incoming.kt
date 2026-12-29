package app.crmchat.android

import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import android.util.Base64
import android.util.Log
import org.json.JSONArray
import org.json.JSONObject

/**
 * What came from another app and waits for the page (web/src/incoming.ts):
 * shares (ShareIn.kt), and photos picked in another app (PhotoApps.kt).
 *
 * Each stays here until the page says it is done with it, so a page that had
 * to be loaded again is given it again, and a share that comes while an
 * earlier one waits only goes before it.
 */
object Incoming {
  private const val LOG_TAG = "CrmChatShare"
  private const val WAIT_MS = 5L
  private const val MOST_WAITING = 8

  // A share the page's renderer dies of is not given to it for ever.
  private const val MOST_TRIES = 6

  /** @param about what the page is told of it besides the files. */
  class Batch(val kind: String, val files: List<Uri>, val about: JSONObject) {
    var id = ""
    var tries = 0
  }

  const val SHARE = "share"
  const val PICK = "pick"

  private val waiting = ArrayDeque<Batch>()
  private var made = 0
  private var reading: Triple<String, Int, PartReader>? = null

  @Synchronized
  fun add(batch: Batch) {
    made += 1
    batch.id = made.toString()
    waiting.addLast(batch)
    while (waiting.size > MOST_WAITING) {
      waiting.removeFirst()
    }
  }

  @Synchronized
  fun has(kind: String): Boolean = waiting.any { it.kind == kind }

  /** The newest of a kind as JSON; "" when there is none. */
  fun take(context: Context, kind: String): String {
    val batch =
      synchronized(this) {
        waiting.removeAll { it.kind == kind && it.tries >= MOST_TRIES }
        waiting.lastOrNull { it.kind == kind }?.also { it.tries += 1 }
      } ?: return ""
    val list = JSONArray()
    // Outside the lock: the other app answers in its own time.
    batch.files.forEach { list.put(describe(context, it)) }
    return JSONObject(batch.about.toString()).put("id", batch.id).put("files", list).toString()
  }

  private fun describe(context: Context, uri: Uri): JSONObject {
    var name = ""
    var size = -1L
    try {
      context.contentResolver.query(uri, null, null, null, null)?.use { row ->
        if (row.moveToFirst()) {
          val named = row.getColumnIndex(OpenableColumns.DISPLAY_NAME)
          val sized = row.getColumnIndex(OpenableColumns.SIZE)
          if (named >= 0) {
            name = row.getString(named).orEmpty()
          }
          if (sized >= 0 && !row.isNull(sized)) {
            size = row.getLong(sized)
          }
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
    val about = JSONObject()
      .put("name", name)
      .put("mime", mime ?: "application/octet-stream")
    // Many apps do not know it, or say 0.
    if (size > 0) {
      about.put("size", size)
    }
    return about
  }

  /**
   * The next part of a file, base64: "" at its end, "!" when it cannot be
   * read, "." while it is still coming. The page reads one file after the
   * other; after an end or a failure, the same file starts anew.
   */
  fun read(context: Context, id: String, index: Int): String {
    val reader = readerOf(context, id, index) ?: return "!"
    return when (val next = reader.next(WAIT_MS)) {
      is PartReader.Next.Part -> Base64.encodeToString(next.bytes, Base64.NO_WRAP)
      PartReader.Next.Coming -> "."
      PartReader.Next.End -> ended("")
      PartReader.Next.Failed -> {
        Log.w(LOG_TAG, "a file could not be read")
        ended("!")
      }
    }
  }

  @Synchronized
  private fun readerOf(context: Context, id: String, index: Int): PartReader? {
    reading?.takeIf { it.first == id && it.second == index }?.let { return it.third }
    val uri = waiting.firstOrNull { it.id == id }?.files?.getOrNull(index) ?: return null
    reading?.third?.close()
    val resolver = context.applicationContext.contentResolver
    val reader = PartReader { resolver.openInputStream(uri) }.start()
    reading = Triple(id, index, reader)
    return reader
  }

  @Synchronized
  private fun ended(answer: String): String {
    reading = null
    return answer
  }

  /** The page has all it wants of it. */
  @Synchronized
  fun done(id: String) {
    waiting.removeAll { it.id == id }
    if (reading?.first == id) {
      reading?.third?.close()
      reading = null
    }
  }
}
