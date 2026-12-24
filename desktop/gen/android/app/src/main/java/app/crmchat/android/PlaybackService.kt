package app.crmchat.android

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.drawable.Icon
import android.media.AudioManager
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Build
import android.os.IBinder
import android.util.Base64
import android.util.Log
import androidx.core.content.ContextCompat
import org.json.JSONObject

/**
 * What the page's player plays (web/src/nowPlaying.ts), as Android's media
 * controls: a notification, the lock screen and a headset's buttons. The
 * page plays the sound; this foreground service keeps the app running for it
 * while another app is on screen, and hands the buttons back to the page
 * ([onButton], MainActivity.kt). It starts with the first song and stops when
 * the player closes.
 */
class PlaybackService : Service() {
  private var session: MediaSession? = null

  // Headphones pulled out: pause, as every player does.
  private val unplugged = object : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
      press("pause")
    }
  }

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onCreate() {
    super.onCreate()
    session = MediaSession(this, "crm-chat").apply {
      setCallback(object : MediaSession.Callback() {
        override fun onPlay() = press("play")
        override fun onPause() = press("pause")
        override fun onSkipToNext() = press("next")
        override fun onSkipToPrevious() = press("previous")
        override fun onStop() = press("stop")
        override fun onSeekTo(position: Long) = press("seek", position / 1000.0)
      })
      isActive = true
    }
    registerReceiver(unplugged, IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY))
  }

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    intent?.getStringExtra(EXTRA_BUTTON)?.let { press(it) }
    // Every start must be answered with a notification, even one that comes
    // after the player closed.
    show()
    // Only now may it be stopped: Android ends an app whose service stops
    // before its first notification.
    running = this
    if (current == null) {
      stopSelf()
    }
    return START_NOT_STICKY
  }

  /** The app was swiped away, and the page that plays with it. */
  override fun onTaskRemoved(rootIntent: Intent?) {
    current = null
    stopSelf()
  }

  override fun onDestroy() {
    running = null
    unregisterReceiver(unplugged)
    session?.isActive = false
    session?.release()
    session = null
    super.onDestroy()
  }

  private fun show() {
    val session = session ?: return
    val playing = current ?: Playing.NONE
    session.setMetadata(
      MediaMetadata.Builder()
        .putString(MediaMetadata.METADATA_KEY_TITLE, playing.title)
        .putString(MediaMetadata.METADATA_KEY_ARTIST, playing.artist)
        .putLong(MediaMetadata.METADATA_KEY_DURATION, playing.durationMs)
        .apply { playing.cover?.let { putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, it) } }
        .build(),
    )
    var actions = PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or
      PlaybackState.ACTION_PLAY_PAUSE or PlaybackState.ACTION_STOP
    if (playing.durationMs > 0) actions = actions or PlaybackState.ACTION_SEEK_TO
    if (playing.previous) actions = actions or PlaybackState.ACTION_SKIP_TO_PREVIOUS
    if (playing.next) actions = actions or PlaybackState.ACTION_SKIP_TO_NEXT
    session.setPlaybackState(
      PlaybackState.Builder()
        .setActions(actions)
        .setState(
          if (playing.playing) PlaybackState.STATE_PLAYING else PlaybackState.STATE_PAUSED,
          playing.timeMs,
          if (playing.playing) playing.rate else 0f,
        )
        .build(),
    )
    val notification = notification(session, playing)
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
      startForeground(ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)
    } else {
      startForeground(ID, notification)
    }
  }

  private fun notification(session: MediaSession, playing: Playing): Notification {
    val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
      getSystemService(NotificationManager::class.java).createNotificationChannel(
        NotificationChannel(CHANNEL, Words.say(this, "Playback"), NotificationManager.IMPORTANCE_LOW),
      )
      Notification.Builder(this, CHANNEL)
    } else {
      @Suppress("DEPRECATION")
      Notification.Builder(this)
    }
    val buttons = buildList {
      if (playing.previous) {
        add(action(android.R.drawable.ic_media_previous, Words.say(this@PlaybackService, "Previous"), "previous"))
      }
      add(
        if (playing.playing) {
          action(android.R.drawable.ic_media_pause, Words.say(this@PlaybackService, "Pause"), "pause")
        } else {
          action(android.R.drawable.ic_media_play, Words.say(this@PlaybackService, "Play"), "play")
        },
      )
      if (playing.next) {
        add(action(android.R.drawable.ic_media_next, Words.say(this@PlaybackService, "Next"), "next"))
      }
    }
    buttons.forEach { builder.addAction(it) }
    val open = Intent(this, MainActivity::class.java)
      .setFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP)
    return builder
      .setSmallIcon(R.drawable.ic_notification)
      .setContentTitle(playing.title)
      .setContentText(playing.artist)
      .setLargeIcon(playing.cover)
      .setOngoing(playing.playing)
      .setShowWhen(false)
      .setVisibility(Notification.VISIBILITY_PUBLIC)
      .setContentIntent(
        PendingIntent.getActivity(this, 0, open, PendingIntent.FLAG_IMMUTABLE),
      )
      // Swiped away while paused: the player closes.
      .setDeleteIntent(button("stop"))
      .setStyle(
        Notification.MediaStyle()
          .setMediaSession(session.sessionToken)
          .setShowActionsInCompactView(*buttons.indices.toList().toIntArray()),
      )
      .build()
  }

  private fun action(icon: Int, label: String, name: String): Notification.Action =
    Notification.Action.Builder(Icon.createWithResource(this, icon), label, button(name)).build()

  private fun button(name: String): PendingIntent =
    PendingIntent.getService(
      this,
      name.hashCode(),
      Intent(this, PlaybackService::class.java).putExtra(EXTRA_BUTTON, name),
      PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

  private class Playing(
    val title: String,
    val artist: String,
    val cover: Bitmap?,
    val playing: Boolean,
    val timeMs: Long,
    val durationMs: Long,
    val rate: Float,
    val previous: Boolean,
    val next: Boolean,
  ) {
    companion object {
      val NONE = Playing("", "", null, false, 0, 0, 1f, previous = false, next = false)
    }
  }

  companion object {
    private const val TAG = "CrmChatPlayback"
    private const val ID = 7201
    private const val CHANNEL = "playback"
    private const val EXTRA_BUTTON = "button"

    /** Hands a button to the page: its name, and where to for "seek". */
    var onButton: ((String, Double?) -> Unit)? = null

    private var running: PlaybackService? = null
    private var current: Playing? = null

    // The cover is decoded once per song, not at every change.
    private var coverText = ""
    private var cover: Bitmap? = null

    /** Whether the page is playing sound now. */
    val isPlaying: Boolean
      get() = current?.playing == true

    private fun press(name: String, to: Double? = null) {
      onButton?.invoke(name, to)
    }

    /** The page's player as it is now (`Playing` in web/src/nowPlaying.ts). */
    fun update(context: Context, json: String) {
      val said = JSONObject(json)
      val text = said.optString("cover")
      if (text != coverText) {
        coverText = text
        cover = decode(text)
      }
      current = Playing(
        title = said.optString("title"),
        artist = said.optString("artist"),
        cover = cover,
        playing = said.optBoolean("playing"),
        timeMs = (said.optDouble("time", 0.0) * 1000).toLong(),
        durationMs = (said.optDouble("duration", 0.0) * 1000).toLong(),
        rate = said.optDouble("rate", 1.0).toFloat(),
        previous = said.optBoolean("previous"),
        next = said.optBoolean("next"),
      )
      val service = running
      if (service != null) {
        service.show()
        return
      }
      // Nothing to keep running for until something plays.
      if (!isPlaying) {
        return
      }
      try {
        ContextCompat.startForegroundService(
          context,
          Intent(context, PlaybackService::class.java),
        )
      } catch (error: IllegalStateException) {
        // Android lets no service start while the app is away: the sound
        // plays on as long as the system leaves the app running.
        Log.w(TAG, "crm-chat: no playback service: ${error.javaClass.simpleName}")
      }
    }

    /** The player closed. */
    fun close(context: Context) {
      current = null
      if (running != null) {
        context.stopService(Intent(context, PlaybackService::class.java))
      }
    }

    private fun decode(dataUrl: String): Bitmap? =
      try {
        val bytes = Base64.decode(dataUrl.substringAfter("base64,", ""), Base64.DEFAULT)
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size)
      } catch (error: IllegalArgumentException) {
        null
      }
  }
}
