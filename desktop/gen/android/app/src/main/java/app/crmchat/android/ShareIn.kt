package app.crmchat.android

import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.text.Html
import android.text.Spanned
import android.text.style.CharacterStyle
import android.text.style.ParagraphStyle
import androidx.core.content.IntentCompat
import androidx.core.content.pm.ShortcutManagerCompat
import org.json.JSONObject

/**
 * What another app shares into this one (web/src/shareIn.ts): a text, files,
 * or both, or a text selected there. It waits in [Incoming] until the page
 * asks, and the page asks the person: nothing is sent by itself.
 */
object ShareIn {
  /** Takes a share; false for any other intent. `again`: this one was taken
   *  before, by a process Android has since ended. */
  fun note(context: Context, intent: Intent?, again: Boolean = false): Boolean {
    if (intent == null || !isShare(intent)) {
      return false
    }
    // Opened from the list of recent apps: the same share, a second time.
    if (!again && intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) {
      return false
    }
    val batch =
      try {
        read(context, intent)
      } catch (error: RuntimeException) {
        // Another app's parcel: anything may be in it.
        null
      } ?: return false
    Incoming.add(batch)
    return true
  }

  fun isShare(intent: Intent): Boolean =
    intent.action == Intent.ACTION_SEND ||
      intent.action == Intent.ACTION_SEND_MULTIPLE ||
      intent.action == Intent.ACTION_PROCESS_TEXT

  private fun read(context: Context, intent: Intent): Incoming.Batch? {
    val clip = intent.clipData
    val items = (0 until (clip?.itemCount ?: 0)).mapNotNull { clip?.getItemAt(it) }
    val written = writtenIn(intent)
    val text = ShareRules.text(written.map { it.toString() }, clipTexts(items))
    val html =
      intent.getStringExtra(Intent.EXTRA_HTML_TEXT)
        ?: written.singleOrNull()?.let(::styled)
        ?: items.firstNotNullOfOrNull { it.htmlText }
        ?: ""
    val streams = streamsOf(intent)
    val all =
      ShareRules.files(
        streams,
        items.mapNotNull { it.uri },
        text = text.isNotEmpty() || html.isNotEmpty(),
        textType = intent.type?.startsWith("text/") == true,
      )
    val own = context.packageName
    val files = all.files.filter { ShareRules.foreign(it.scheme, it.authority, own) }
    val picture = all.picture?.takeIf {
      ShareRules.foreign(it.scheme, it.authority, own) && isPicture(context, it)
    }
    val refused = all.files.size - files.size
    if (text.isEmpty() && html.isEmpty() && files.isEmpty() && refused == 0) {
      return null
    }
    val about =
      JSONObject()
        .put("text", text)
        .put("html", html)
        .put("title", titleOf(intent))
        .put("chat", chatOf(context, intent))
        // The last of the files is then the link's picture.
        .put("picture", picture != null)
        .put("over", all.over)
        .put("refused", refused)
    return Incoming.Batch(Incoming.SHARE, files + listOfNotNull(picture), about)
  }

  private fun titleOf(intent: Intent): String =
    (intent.getCharSequenceExtra(Intent.EXTRA_SUBJECT)
      ?: intent.getCharSequenceExtra(Intent.EXTRA_TITLE))?.toString()?.trim().orEmpty()

  /** The chat picked in the share sheet itself (ShareTargets.kt). */
  private fun chatOf(context: Context, intent: Intent): String =
    intent.getStringExtra(ShortcutManagerCompat.EXTRA_SHORTCUT_ID)
      ?.let { ShareTargets.chatOf(context, it) }
      .orEmpty()

  private fun writtenIn(intent: Intent): List<CharSequence> {
    if (intent.action == Intent.ACTION_PROCESS_TEXT) {
      return listOfNotNull(intent.getCharSequenceExtra(Intent.EXTRA_PROCESS_TEXT))
    }
    return intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.let { listOf(it) }
      ?: intent.getCharSequenceArrayListExtra(Intent.EXTRA_TEXT).orEmpty().filterNotNull()
  }

  private fun clipTexts(items: List<ClipData.Item>): List<String> =
    items.mapNotNull { item -> item.text?.toString() ?: item.intent?.dataString }

  /** A text with looks of its own, as HTML; none for a plain one. */
  private fun styled(text: CharSequence): String? {
    val spans = (text as? Spanned) ?: return null
    val looks =
      spans.getSpans(0, spans.length, CharacterStyle::class.java).size +
        spans.getSpans(0, spans.length, ParagraphStyle::class.java).size
    return if (looks == 0) null else Html.toHtml(spans, Html.TO_HTML_PARAGRAPH_LINES_CONSECUTIVE)
  }

  /** One or several, whichever the action promised. */
  private fun streamsOf(intent: Intent): List<Uri> {
    val several =
      if (intent.action == Intent.ACTION_SEND_MULTIPLE) list(intent) else emptyList()
    return several.ifEmpty {
      listOfNotNull(IntentCompat.getParcelableExtra(intent, Intent.EXTRA_STREAM, Uri::class.java))
        .ifEmpty { list(intent) }
    }
  }

  private fun list(intent: Intent): List<Uri> =
    IntentCompat.getParcelableArrayListExtra(intent, Intent.EXTRA_STREAM, Uri::class.java)
      .orEmpty()
      .filterNotNull()

  private fun isPicture(context: Context, uri: Uri): Boolean =
    try {
      context.contentResolver.getType(uri)?.startsWith("image/") == true
    } catch (error: RuntimeException) {
      false
    }
}
