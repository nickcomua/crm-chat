package app.crmchat.android

import android.content.Context
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.util.Log
import androidx.annotation.OptIn
import androidx.media3.common.MediaItem
import androidx.media3.common.MimeTypes
import androidx.media3.common.util.UnstableApi
import androidx.media3.transformer.Composition
import androidx.media3.transformer.EditedMediaItem
import androidx.media3.transformer.ExportException
import androidx.media3.transformer.ExportResult
import androidx.media3.transformer.ProgressHolder
import androidx.media3.transformer.Transformer
import java.io.File
import java.security.MessageDigest

/**
 * A file the WebView has no player for (an AVI, a camera's MTS, an AMR
 * recording), made into an MP4 it plays: `convert` in web/src/telegram.ts.
 * Media3 reads the file and the phone's own decoders do the work. Tracks an
 * MP4 can hold as they are (H.264, AAC) are copied, which takes seconds; the
 * rest are encoded anew.
 *
 * One at a time, and only while someone waits for it. What was made is kept
 * in the app's cache, up to [LIMIT], for the next Play. All on the main
 * thread: Media3 works on threads of its own.
 */
@OptIn(UnstableApi::class)
class MediaConvert(
  private val context: Context,
  /** How far it is (0 to 100), then the file's name in [folder], or "". */
  private val tell: (ticket: String, percent: Int, name: String?) -> Unit,
) {
  private class Work(val ticket: String, val transformer: Transformer, val part: File)

  private val main = Handler(Looper.getMainLooper())
  private var work: Work? = null
  private val folder = File(context.cacheDir, FOLDER)

  fun start(source: File, ticket: String) {
    stop()
    folder.mkdirs()
    // What a closed app left half made.
    folder.listFiles()?.filter { it.name.endsWith(PART) }?.forEach { it.delete() }
    val made = File(folder, nameFor(source))
    if (made.isFile) {
      made.setLastModified(System.currentTimeMillis())
      tell(ticket, 100, made.name)
      return
    }
    run(source, made, ticket, sound = true)
  }

  /** Nobody waits for it any more. */
  fun stop() {
    val left = work ?: return
    work = null
    left.transformer.cancel()
    left.part.delete()
    tell(left.ticket, 0, "")
  }

  private fun run(source: File, made: File, ticket: String, sound: Boolean) {
    val part = File(folder, made.name + PART)
    val transformer =
      Transformer.Builder(context)
        .setVideoMimeType(MimeTypes.VIDEO_H264)
        .setAudioMimeType(MimeTypes.AUDIO_AAC)
        .addListener(
          object : Transformer.Listener {
            override fun onCompleted(composition: Composition, exportResult: ExportResult) {
              if (work?.part != part) {
                return
              }
              work = null
              val done = part.renameTo(made)
              clear(made)
              tell(ticket, 100, if (done) made.name else "")
            }

            override fun onError(
              composition: Composition,
              exportResult: ExportResult,
              exportException: ExportException,
            ) {
              if (work?.part != part) {
                return
              }
              work = null
              part.delete()
              Log.w(TAG, "crm-chat: could not convert: ${exportException.errorCodeName}")
              // The phone may lack only the sound's decoder (AC-3).
              if (sound && exportException.errorCode in NO_DECODER) {
                run(source, made, ticket, sound = false)
              } else {
                tell(ticket, 0, "")
              }
            }
          },
        )
        .build()
    work = Work(ticket, transformer, part)
    try {
      val item =
        EditedMediaItem.Builder(MediaItem.fromUri(Uri.fromFile(source)))
          .setRemoveAudio(!sound)
          .build()
      transformer.start(item, part.path)
    } catch (error: RuntimeException) {
      Log.w(TAG, "crm-chat: could not convert: ${error.javaClass.simpleName}")
      work = null
      part.delete()
      tell(ticket, 0, "")
      return
    }
    report(ticket)
  }

  private fun report(ticket: String) {
    val now = work?.takeIf { it.ticket == ticket } ?: return
    val holder = ProgressHolder()
    if (now.transformer.getProgress(holder) == Transformer.PROGRESS_STATE_AVAILABLE) {
      tell(ticket, holder.progress.coerceIn(0, 99), null)
    }
    main.postDelayed({ if (work === now) report(ticket) }, REPORT_EVERY_MS)
  }

  /** The least lately played go first, down to [LIMIT]; `kept` stays. */
  private fun clear(kept: File) {
    var size = 0L
    folder.listFiles()?.sortedByDescending { it.lastModified() }?.forEach { file ->
      size += file.length()
      if (size > LIMIT && file != kept) {
        file.delete()
      }
    }
  }

  private fun nameFor(source: File): String {
    val about = "${source.path}\n${source.length()}\n${source.lastModified()}"
    val digest = MessageDigest.getInstance("SHA-256").digest(about.toByteArray())
    return digest.joinToString("") { "%02x".format(it) } + ".mp4"
  }

  private companion object {
    const val TAG = "crm-chat"
    /** In the app's cache; `files::made` (desktop/src/files.rs) serves it. */
    const val FOLDER = "playable"
    const val PART = ".part"
    const val LIMIT = 512L * 1024 * 1024
    const val REPORT_EVERY_MS = 500L
    val NO_DECODER =
      setOf(
        ExportException.ERROR_CODE_DECODER_INIT_FAILED,
        ExportException.ERROR_CODE_DECODING_FAILED,
        ExportException.ERROR_CODE_DECODING_FORMAT_UNSUPPORTED,
      )
  }
}
