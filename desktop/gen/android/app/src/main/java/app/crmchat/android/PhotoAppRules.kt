package app.crmchat.android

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
