package app.crmchat.android

import java.io.IOException
import java.io.InputStream
import java.util.concurrent.ArrayBlockingQueue
import java.util.concurrent.TimeUnit

/**
 * Reads another app's file on a thread of its own, a part at a time, so that
 * the page is never held up: a photo that is only in Google's cloud is
 * fetched by that app while it is read, and may take minutes or fail.
 *
 * Two parts at most wait to be taken: a long video is never in memory whole.
 */
class PartReader(
  private val size: Int = PART,
  private val open: () -> InputStream?,
) {
  /** What comes next: a part, or why there is none (yet). */
  sealed class Next {
    class Part(val bytes: ByteArray) : Next()
    object Coming : Next()
    object End : Next()
    object Failed : Next()
  }

  private val parts = ArrayBlockingQueue<Next>(2)
  @Volatile private var closed = false
  @Volatile private var stream: InputStream? = null

  private val thread = Thread({ run() }, "incoming-file").apply { isDaemon = true }

  fun start(): PartReader {
    thread.start()
    return this
  }

  /** The next part, waited for a moment only. */
  fun next(waitMs: Long): Next = parts.poll(waitMs, TimeUnit.MILLISECONDS) ?: Next.Coming

  /** Nobody wants the rest. */
  fun close() {
    closed = true
    thread.interrupt()
    // A read that hangs in the other app ends with its stream; closing may
    // itself wait for it, so not on the caller's thread.
    stream?.let { Thread { quietly(it) }.start() }
  }

  private fun run() {
    var end: Next = Next.Failed
    try {
      val source = open()
      stream = source
      if (source != null) {
        while (!closed) {
          val part = fill(source)
          if (part.isEmpty()) {
            end = Next.End
            break
          }
          parts.put(Next.Part(part))
        }
      }
    } catch (error: IOException) {
      end = Next.Failed
    } catch (error: RuntimeException) {
      // The other app's provider: gone, or no longer lets this app in.
      end = Next.Failed
    } catch (error: InterruptedException) {
      closed = true
    } finally {
      stream?.let(::quietly)
    }
    if (!closed) {
      try {
        parts.put(end)
      } catch (error: InterruptedException) {
        // Closed meanwhile.
      }
    }
  }

  private fun fill(source: InputStream): ByteArray {
    val part = ByteArray(size)
    var length = 0
    while (length < size) {
      val read = source.read(part, length, size - length)
      if (read < 0) {
        break
      }
      length += read
    }
    return if (length == size) part else part.copyOf(length)
  }

  private fun quietly(source: InputStream) {
    try {
      source.close()
    } catch (error: IOException) {
      // Nothing more is read from it.
    } catch (error: RuntimeException) {
      // As above.
    }
  }

  companion object {
    /** Whole threes of bytes: their base64 joins without padding. */
    const val PART = 768 * 1024
  }
}
