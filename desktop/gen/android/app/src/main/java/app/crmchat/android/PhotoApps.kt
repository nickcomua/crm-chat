package app.crmchat.android

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ResolveInfo
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.drawable.Drawable
import android.net.Uri
import android.os.Bundle
import android.util.Base64
import android.util.Log
import androidx.activity.ComponentActivity
import androidx.activity.result.contract.ActivityResultContracts
import java.io.ByteArrayOutputStream
import org.json.JSONArray
import org.json.JSONObject

/**
 * Photos and videos picked in another app (web/src/photoApps.ts): Google
 * Photos straight away, whose cloud Android's own picker ([MediaPicker])
 * shows only where the system knows that app, or any other through Android's
 * list. The person picks there; this app may read what they picked, and
 * nothing else. No Google login, no permission to the phone's photos.
 *
 * What was picked waits in [Incoming]: a photo that is only in the cloud is
 * fetched while it is read.
 */
class PhotoApps(private val activity: ComponentActivity, private val picked: () -> Unit) {
  // What the page picks for, and gets back with the files. Kept with the
  // activity: Android may end the app while the other one is open.
  private var purpose = ""

  private val picker =
    activity.registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
      val wanted = purpose
      purpose = ""
      if (result.resultCode == Activity.RESULT_OK && wanted.isNotEmpty()) {
        keep(wanted, addresses(result.data))
      }
    }

  /** In the activity's `onCreate`, once it has its state back. */
  fun restore() {
    val registry = activity.savedStateRegistry
    purpose = registry.consumeRestoredStateForKey(STATE)?.getString(PURPOSE) ?: purpose
    registry.registerSavedStateProvider(STATE) {
      Bundle().apply { putString(PURPOSE, purpose) }
    }
  }

  /** Opens `component`'s picker, or with "" Android's list of such apps. */
  fun open(component: String, many: Boolean, videos: Boolean, wanted: String) {
    val pick = asking(videos).putExtra(Intent.EXTRA_ALLOW_MULTIPLE, many)
    val target = ComponentName.unflattenFromString(component)
    val intent =
      if (target == null) Intent.createChooser(pick, null) else pick.setComponent(target)
    purpose = wanted
    try {
      picker.launch(intent)
    } catch (error: ActivityNotFoundException) {
      refused(wanted)
    } catch (error: SecurityException) {
      refused(wanted)
    }
  }

  private fun refused(wanted: String) {
    Log.w(LOG_TAG, "crm-chat: the photo app does not open")
    purpose = ""
    keep(wanted, emptyList())
  }

  private fun keep(wanted: String, all: List<Uri>) {
    val files =
      all.filter { ShareRules.foreign(it.scheme, it.authority, activity.packageName) }
    val about =
      JSONObject()
        .put("purpose", wanted)
        .put("over", maxOf(0, files.size - ShareRules.MOST_FILES))
        .put("refused", all.size - files.size)
    Incoming.add(Incoming.Batch(Incoming.PICK, files.take(ShareRules.MOST_FILES), about))
    picked()
  }

  /** In the order that app gives them. */
  private fun addresses(data: Intent?): List<Uri> {
    val clip = data?.clipData
    val several = (0 until (clip?.itemCount ?: 0)).mapNotNull { clip?.getItemAt(it)?.uri }
    return several.ifEmpty { listOfNotNull(data?.data) }.distinct()
  }

  companion object {
    private const val LOG_TAG = "CrmChatPage"
    private const val STATE = "photo-apps"
    private const val PURPOSE = "purpose"
    private const val ICON = 96

    private fun asking(videos: Boolean): Intent {
      val pick = Intent(Intent.ACTION_GET_CONTENT)
        .addCategory(Intent.CATEGORY_OPENABLE)
        .setType("image/*")
      if (videos) {
        pick.putExtra(Intent.EXTRA_MIME_TYPES, arrayOf("image/*", "video/*"))
      }
      return pick
    }

    /**
     * As JSON: `apps`, those of Google Photos (`component`, `name`, `icon`),
     * and whether there are `others` besides Android's own pickers.
     */
    fun list(context: Context): String {
      val packages = context.packageManager
      val all =
        try {
          @Suppress("DEPRECATION")
          packages.queryIntentActivities(asking(false), PackageManager.MATCH_DEFAULT_ONLY)
        } catch (error: RuntimeException) {
          emptyList<ResolveInfo>()
        }.mapNotNull { it.activityInfo }.filter { it.exported }
      val (google, rest) =
        all.partition { PhotoAppRules.isGooglePhotos(it.packageName, it.name) }
      val apps = JSONArray()
      google.distinctBy { it.packageName }.forEach {
        apps.put(
          JSONObject()
            .put("component", ComponentName(it.packageName, it.name).flattenToString())
            .put("name", it.applicationInfo.loadLabel(packages).toString())
            .put("icon", png(it.applicationInfo.loadIcon(packages))),
        )
      }
      val others = rest.any { PhotoAppRules.isAnother(it.packageName, context.packageName) }
      return JSONObject().put("apps", apps).put("others", others).toString()
    }

    private fun png(icon: Drawable): String {
      val bitmap = Bitmap.createBitmap(ICON, ICON, Bitmap.Config.ARGB_8888)
      icon.setBounds(0, 0, ICON, ICON)
      icon.draw(Canvas(bitmap))
      val bytes = ByteArrayOutputStream()
      bitmap.compress(Bitmap.CompressFormat.PNG, 100, bytes)
      return "data:image/png;base64," + Base64.encodeToString(bytes.toByteArray(), Base64.NO_WRAP)
    }
  }
}

/** Which apps they are, apart from Android's own classes. */
object PhotoAppRules {
  /** Google Photos, or that app packed anew under another name. */
  fun isGooglePhotos(packageName: String, activity: String): Boolean =
    packageName == "com.google.android.apps.photos" ||
      activity.startsWith("com.google.android.apps.photos.picker.")

  // Android's file and photo pickers: the page's usual entries open those.
  private val SYSTEM = listOf(
    "com.android.documentsui",
    "com.google.android.documentsui",
    "com.android.providers.media",
    "com.google.android.providers.media",
    "com.android.photopicker",
    "com.google.android.photopicker",
  )

  fun isAnother(packageName: String, own: String): Boolean =
    packageName != own && SYSTEM.none { packageName == it || packageName.startsWith("$it.") }
}
