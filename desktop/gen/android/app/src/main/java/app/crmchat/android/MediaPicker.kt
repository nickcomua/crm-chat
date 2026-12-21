package app.crmchat.android

import android.Manifest
import android.content.ActivityNotFoundException
import android.content.pm.PackageManager
import android.net.Uri
import android.util.Log
import android.webkit.ValueCallback
import android.webkit.WebChromeClient.FileChooserParams
import androidx.activity.ComponentActivity
import androidx.activity.result.ActivityResultLauncher
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.result.contract.ActivityResultContracts.PickVisualMedia
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import java.io.File
import java.io.IOException
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/**
 * What the page's file inputs open (the attach menu, web/src/attachMenu.ts
 * and web/src/cameraView.ts), by what they accept:
 *
 * - photos and videos: Android's photo picker, which needs no permission
 *   and shows the phone's cloud library (Google Photos) where it has one.
 *   What was picked comes back in the order it was picked.
 * - with `capture`: the phone's camera app, for a photo or a video.
 *
 * Any other input keeps wry's own file picker. wry's camera support is not
 * used: it asks `resolveActivity` first, which is null from Android 11 on
 * unless the manifest names the intent, and then opens the file picker.
 *
 * The page gets `content:` files. It reads them a piece at a time as it
 * hands them to the network's client (web/src/upload.ts), so a long video is
 * never in memory whole.
 *
 * Made in the activity's `onCreate`: launchers must be registered before it
 * starts.
 */
class MediaPicker(private val activity: ComponentActivity) {
  // The input waiting for an answer. Every one gets an answer, or the page's
  // input never opens anything again.
  private var waiting: ValueCallback<Array<Uri>>? = null

  // The file the camera app is writing, and whether it is a video.
  private var capture: File? = null
  private var video = false

  private val pickOne = activity.registerForActivityResult(PickVisualMedia()) { uri ->
    answer(listOfNotNull(uri))
  }
  private val pickMany =
    activity.registerForActivityResult(ActivityResultContracts.PickMultipleVisualMedia()) { uris ->
      answer(uris)
    }
  private val takePhoto =
    activity.registerForActivityResult(ActivityResultContracts.TakePicture(), ::captured)
  private val takeVideo =
    activity.registerForActivityResult(ActivityResultContracts.CaptureVideo(), ::captured)

  // The manifest declares CAMERA (round video messages), and then Android
  // refuses the camera app's intents too until it is granted.
  private val askCamera =
    activity.registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
      if (granted) openCamera() else answer(emptyList())
    }

  init {
    // What was taken and since copied to the network's client.
    val old = System.currentTimeMillis() - KEEP_MS
    Thread { folder().listFiles()?.filter { it.lastModified() < old }?.forEach { it.delete() } }
      .start()
  }

  /** Answers a file input; false when it is not one for here. */
  fun open(params: FileChooserParams, callback: ValueCallback<Array<Uri>>): Boolean {
    val types = params.acceptTypes.flatMap { it.split(',') }.map { it.trim() }
      .filter { it.isNotEmpty() }
    val images = types.any { it.startsWith("image/") }
    val videos = types.any { it.startsWith("video/") }
    if (types.isEmpty() || types.any { !it.startsWith("image/") && !it.startsWith("video/") }) {
      return false
    }
    answer(emptyList())
    waiting = callback
    if (params.isCaptureEnabled) {
      video = videos && !images
      val granted = ContextCompat.checkSelfPermission(activity, Manifest.permission.CAMERA) ==
        PackageManager.PERMISSION_GRANTED
      if (granted) openCamera() else launch(askCamera, Manifest.permission.CAMERA)
      return true
    }
    val request = PickVisualMediaRequest.Builder()
      .setMediaType(
        when {
          images && videos -> PickVisualMedia.ImageAndVideo
          videos -> PickVisualMedia.VideoOnly
          else -> PickVisualMedia.ImageOnly
        },
      )
      .setOrderedSelection(true)
      .build()
    launch(if (params.mode == FileChooserParams.MODE_OPEN_MULTIPLE) pickMany else pickOne, request)
    return true
  }

  private fun openCamera() {
    try {
      val time = SimpleDateFormat("yyyyMMdd_HHmmss", Locale.US).format(Date())
      val file = File(folder().apply { mkdirs() }, if (video) "VID_$time.mp4" else "IMG_$time.jpg")
      capture = file
      val uri = FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", file)
      launch(if (video) takeVideo else takePhoto, uri)
    } catch (error: IOException) {
      answer(emptyList())
    } catch (error: IllegalArgumentException) {
      answer(emptyList())
    }
  }

  private fun captured(taken: Boolean) {
    val file = capture
    capture = null
    // Some camera apps say no after a video they did write.
    if (file == null || !(taken || video) || file.length() == 0L) {
      file?.delete()
      answer(emptyList())
      return
    }
    answer(listOf(FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", file)))
  }

  private fun <T> launch(launcher: ActivityResultLauncher<T>, input: T) {
    try {
      launcher.launch(input)
    } catch (error: ActivityNotFoundException) {
      Log.w(LOG_TAG, "crm-chat: the phone has no app to pick or take media with")
      answer(emptyList())
    }
  }

  private fun answer(uris: List<Uri>) {
    val callback = waiting ?: return
    waiting = null
    callback.onReceiveValue(if (uris.isEmpty()) null else uris.toTypedArray())
  }

  // Under the cache, which res/xml/file_paths.xml shares.
  private fun folder() = File(activity.cacheDir, "captures")

  private companion object {
    const val LOG_TAG = "CrmChatPage"
    const val KEEP_MS = 24 * 60 * 60 * 1000L
  }
}
