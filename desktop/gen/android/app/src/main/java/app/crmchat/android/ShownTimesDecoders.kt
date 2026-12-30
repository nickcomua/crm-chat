package app.crmchat.android

import android.content.Context
import android.media.MediaCodec
import android.media.metrics.LogSessionId
import android.view.Surface
import androidx.annotation.OptIn
import androidx.media3.common.Format
import androidx.media3.common.util.UnstableApi
import androidx.media3.decoder.DecoderInputBuffer
import androidx.media3.transformer.Codec
import androidx.media3.transformer.DefaultDecoderFactory

/** Media3's own decoders, with the pictures' times put right by [ShownTimes]. */
@OptIn(UnstableApi::class)
class ShownTimesDecoders(context: Context) : Codec.DecoderFactory {
  private val usual = DefaultDecoderFactory.Builder(context).build()

  override fun createForAudioDecoding(format: Format, logSessionId: LogSessionId?): Codec =
    usual.createForAudioDecoding(format, logSessionId)

  override fun createForVideoDecoding(
    format: Format,
    outputSurface: Surface,
    requestSdrToneMapping: Boolean,
    logSessionId: LogSessionId?,
  ): Codec =
    ShownTimesCodec(
      usual.createForVideoDecoding(format, outputSurface, requestSdrToneMapping, logSessionId)
    )
}

@OptIn(UnstableApi::class)
private class ShownTimesCodec(private val codec: Codec) : Codec by codec {
  private val times = ShownTimes()
  /** The picture waiting at the decoder's way out, until it is released. */
  private var next: MediaCodec.BufferInfo? = null

  // A default method of a Java interface: `by` does not pass it on.
  override fun getMaxPendingFrameCount(): Int = codec.maxPendingFrameCount

  override fun queueInputBuffer(inputBuffer: DecoderInputBuffer) {
    if (!inputBuffer.isEndOfStream) {
      times.given(inputBuffer.timeUs, inputBuffer.isKeyFrame)
    }
    codec.queueInputBuffer(inputBuffer)
  }

  override fun getOutputBufferInfo(): MediaCodec.BufferInfo? {
    next?.let { return it }
    val info = codec.outputBufferInfo ?: return null
    return MediaCodec.BufferInfo()
      .apply { set(info.offset, info.size, times.shown(info.presentationTimeUs), info.flags) }
      .also { next = it }
  }

  override fun releaseOutputBuffer(render: Boolean) {
    next = null
    codec.releaseOutputBuffer(render)
  }

  override fun releaseOutputBuffer(renderPresentationTimeUs: Long) {
    next = null
    codec.releaseOutputBuffer(renderPresentationTimeUs)
  }
}
