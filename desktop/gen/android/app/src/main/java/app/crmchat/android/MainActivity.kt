package app.crmchat.android

import android.Manifest
import android.app.AlertDialog
import android.content.ActivityNotFoundException
import android.content.ComponentName
import android.content.ContentValues
import android.content.Intent
import android.net.Uri
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.os.SystemClock
import android.provider.MediaStore
import android.telephony.TelephonyManager
import android.util.Log
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.webkit.JavascriptInterface
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebView
import java.io.File
import org.json.JSONObject
import androidx.activity.OnBackPressedCallback
import androidx.activity.enableEdgeToEdge
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.lifecycle.Lifecycle

class MainActivity : TauriActivity() {
  private var page: WebView? = null
  private lateinit var picker: MediaPicker
  private val contactPick = ContactPick(this) { contact -> tellPage("crm:contact", contact) }
  private val addressBook =
    PhoneContacts(this) { detail -> tellPage("crm:phone-contacts", detail) }
  private val contactWriter =
    PhoneContactWriter(this) { detail -> tellPage("crm:phone-contact", detail) }

  private val photoApps = PhotoApps(this) { tellPage("crm:picked", "null") }

  private val convert by lazy { MediaConvert(this, ::tellMade) }

  private val folderSave =
    FolderSave(this) { event, done -> tellPage(event, done.toString()) }
  private val fingerprint =
    Fingerprint(this) { passed -> tellPage("crm:fingerprint", passed.toString()) }

  override fun onCreate(savedInstanceState: Bundle?) {
    // The test build (debug, app.crmchat.android.test) lets the integration
    // scenarios drive the page over the WebView's DevTools socket. The
    // release app never enables this.
    if (applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0) {
      WebView.setWebContentsDebuggingEnabled(true)
    }
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    picker = MediaPicker(this)
    photoApps.restore()
    PlaybackService.onButton = ::tellMediaButton
    // Android draws the app edge to edge (enforced from Android 15 at this
    // targetSdk), and the page has no safe-area layout. Keep the web view
    // clear of the status and navigation bars, the display cutout and the
    // keyboard, so the composer stays above it.
    val content = findViewById<View>(android.R.id.content)
    ViewCompat.setOnApplyWindowInsetsListener(content) { view, insets ->
      val clear = insets.getInsets(
        WindowInsetsCompat.Type.systemBars() or
          WindowInsetsCompat.Type.displayCutout() or
          WindowInsetsCompat.Type.ime(),
      )
      view.setPadding(clear.left, clear.top, clear.right, clear.bottom)
      WindowInsetsCompat.CONSUMED
    }
    noteChat(intent)
    // Not again when Android makes the activity anew for the same share.
    // But when Android ended the whole app before the page was done with it.
    if (savedInstanceState == null) {
      ShareIn.note(this, intent)
    } else if (savedInstanceState.getBoolean(SHARE_WAITS) && !Incoming.has(Incoming.SHARE)) {
      ShareIn.note(this, intent, again = true)
    }
    askForNotifications()
    Pushes.setUp(this, ::sayNoDistributor)
    LiveShareService.stopped = { tellPage("crm:sharing-stopped", "null") }
    // In ghost mode the page keeps what was read (web/src/noticed.ts).
    PushWork.readHere = { runOnUiThread { tellPage("crm:read-here", "null") } }
  }

  override fun onSaveInstanceState(outState: Bundle) {
    super.onSaveInstanceState(outState)
    outState.putBoolean(SHARE_WAITS, Incoming.has(Incoming.SHARE))
  }

  /** Sends the page an event; `detail` is JSON. */
  private fun tellPage(event: String, detail: String) {
    page?.evaluateJavascript(
      "document.dispatchEvent(new CustomEvent('$event', { detail: $detail }))",
      null,
    )
  }

  /**
   * A tapped notification opens the app on its chat: the page takes the
   * chat (`takeChat`) once its accounts are back, or now if they are.
   */
  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    if (ShareIn.note(this, intent)) {
      setIntent(intent)
      tellPage("crm:shared", "null")
    }
    if (noteChat(intent)) {
      page?.evaluateJavascript(
        "document.dispatchEvent(new CustomEvent('crm:notified-chat'))",
        null,
      )
    }
  }

  private fun noteChat(intent: Intent?): Boolean {
    val chat = intent?.takeIf { it.action == ACTION_OPEN_CHAT }?.getStringExtra(EXTRA_CHAT)
    if (chat.isNullOrEmpty()) {
      return false
    }
    synchronized(Companion) { notifiedChat = chat }
    return true
  }

  /** Android 13 and later show notifications only once allowed. */
  private fun askForNotifications() {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
      ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) !=
      PackageManager.PERMISSION_GRANTED
    ) {
      ActivityCompat.requestPermissions(this, arrayOf(Manifest.permission.POST_NOTIFICATIONS), 0)
    }
  }

  /**
   * Notifications come through a UnifiedPush distributor, and the phone has
   * none: said once.
   */
  private fun sayNoDistributor() {
    AlertDialog.Builder(this)
      .setTitle(Words.say(this, "No notifications yet"))
      .setMessage(
        Words.say(
          this,
          "New messages show as notifications through a UnifiedPush app, such as " +
            "Sunup. Install one, then open this app again.",
        ),
      )
      .setPositiveButton("OK", null)
      .show()
  }

  /**
   * Back goes to the page first. The page closes the topmost thing open (the
   * media viewer, a menu, the open chat: `backMessage` in web/src/main.ts) and
   * cancels the event. When it has nothing to close, the app goes to the
   * background, as Android itself does with an app started from the launcher.
   * It would finish one started in another way, by a notification or a
   * shortcut, and the Rust side ends with its last window: the next start,
   * a moment later, would meet a process that is ending.
   */
  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    page = webView
    webView.addJavascriptInterface(Bridge(), "CrmAndroid")
    onBackPressedDispatcher.addCallback(
      this,
      object : OnBackPressedCallback(true) {
        override fun handleOnBackPressed() {
          webView.evaluateJavascript(ASK_PAGE) { handled ->
            if (handled != "true") {
              moveTaskToBack(true)
            }
          }
        }
      },
    )
    // wry sets its WebViewClient after this hook, in the same main-thread
    // task: wrap it once that has run.
    webView.post {
      guardRenderer(webView)
      pickMedia(webView)
    }
  }

  /**
   * A dead renderer must not take the app down. When a WebView's renderer
   * crashes or Android kills it for memory, Chromium aborts the whole app
   * unless the WebViewClient handles `onRenderProcessGone`, and wry's
   * (RustWebViewClient) does not. So the app wraps wry's client in
   * [RenderGuard], which passes every other callback to it unchanged. Before
   * Android 8.0 the renderer runs in the app's own process: nothing to catch.
   */
  private fun guardRenderer(webView: WebView) {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) {
      return
    }
    val client = webView.webViewClient
    if (client !is RenderGuard) {
      webView.webViewClient = RenderGuard(client, ::renderProcessGone)
    }
  }

  /**
   * The page's photo, video and camera inputs open Android's photo picker
   * and camera ([MediaPicker]). Before Android 8.0 a WebView does not hand
   * out its client, and wry's own file picker stays.
   */
  private fun pickMedia(webView: WebView) {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) {
      return
    }
    val client = webView.webChromeClient
    if (client != null && client !is PickerClient) {
      webView.webChromeClient = PickerClient(client, picker)
    }
  }

  /**
   * The page's renderer is gone: the WebView cannot be used again, so it is
   * taken out and destroyed, and the activity is recreated. wry treats that
   * as a configuration change: it keeps its state and builds a new WebView
   * that loads the page again, while the Telegram client (and an upload it
   * was sending) runs on. The line goes to logcat with the page's own.
   */
  private fun renderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
    val cause = if (detail.didCrash()) "crashed" else "was killed for memory"
    Log.e(LOG_TAG, "crm-chat: the page's renderer $cause; reloading the page")
    (view.parent as? ViewGroup)?.removeView(view)
    view.destroy()
    if (view === page) {
      page = null
      reloadPage()
    }
    return true
  }

  // The renderer died while the app was away.
  private var reloadOnStart = false

  /**
   * Brings the page back after its renderer died: at once while the app is
   * on screen, else once it comes back (Android kills a background app's
   * renderer for memory, and reloading there would only be killed again).
   * A renderer that dies over and over is left dead after a few tries.
   */
  private fun reloadPage() {
    if (!lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)) {
      reloadOnStart = true
      return
    }
    val now = SystemClock.elapsedRealtime()
    while (restarts.isNotEmpty() && now - restarts.first() > RESTART_WINDOW_MS) {
      restarts.removeFirst()
    }
    if (restarts.size >= MAX_RESTARTS) {
      Log.e(LOG_TAG, "crm-chat: the page's renderer keeps dying; not reloading it again")
      return
    }
    restarts.addLast(now)
    recreate()
  }

  /**
   * The WebView keeps the page "visible" while the app is in the background
   * (no `visibilitychange`), so the app tells the page when it goes and
   * comes back (APP_EVENT in web/src/main.ts): the account's online status
   * and the page's reconnecting after a while away follow it. WhatsApp's
   * client is told directly too, as a page that is loading, frozen or dead
   * does not hear it.
   */
  override fun onStart() {
    super.onStart()
    TelegramPush.shown(true)
    LiveNotices.start(this)
    AppLock.back()
    StayConnected.shown(this, true)
    if (reloadOnStart) {
      reloadOnStart = false
      reloadPage()
      return
    }
    tellPage(true)
    PushWork.refresh(this)
    Reminders.check(this)
    StayConnected.askOnce(this)
  }

  override fun onStop() {
    tellPage(false)
    TelegramPush.shown(false)
    AppLock.left(applicationContext)
    Notices.keepPhotos(applicationContext)
    // Accounts added or logged out while the app was open.
    Pushes.sync(this)
    PushWork.refresh(this)
    StayConnected.shown(this, false)
    super.onStop()
  }

  /**
   * wry pauses the WebView with the activity, which would stop the page's
   * player; while it plays, the page goes on (PlaybackService.kt keeps the
   * app running for it).
   */
  override fun onPause() {
    super.onPause()
    if (PlaybackService.isPlaying) {
      page?.onResume()
    }
  }

  override fun onDestroy() {
    AppLock.closed(applicationContext)
    // Nobody waits for a file being made playable.
    convert.stop()
    // The page and its player go with the activity.
    if (isFinishing) {
      addressBook.close()
      contactWriter.close()
      PlaybackService.onButton = null
      PlaybackService.close(this)
    }
    super.onDestroy()
  }

  /** A media button (the notification, the lock screen, a headset). */
  private fun tellMediaButton(action: String, to: Double?) {
    val detail = JSONObject().put("action", action)
    if (to != null) {
      detail.put("to", to)
    }
    runOnUiThread {
      page?.evaluateJavascript(
        "document.dispatchEvent(new CustomEvent('crm:media', { detail: $detail }))",
        null,
      )
    }
  }

  private fun tellPage(visible: Boolean) {
    page?.evaluateJavascript(
      "document.dispatchEvent(new CustomEvent('crm:app', { detail: $visible }))",
      null,
    )
  }

  /**
   * What the page asks of the app (`CrmAndroid` in web/src/telegram.ts).
   * A WebView ignores a page's download links, so Save copies the file
   * TDLib downloaded into Downloads itself.
   */
  inner class Bridge {
    /**
     * Copies a file from the app's own data (TDLib's directory) to
     * Downloads under `name`, on a thread of its own: a call from the page
     * holds up its script, and every call to the app, until it returns, so
     * a big file would freeze the page. The page then gets a `crm:saved`
     * event with `ticket` and where the file went ("" when it could not).
     */
    @JavascriptInterface
    fun saveLater(path: String, name: String, mime: String, ticket: String) {
      Thread {
        val where = save(path, name, mime)
        runOnUiThread { tellSaved(ticket, where) }
      }.start()
    }

    /**
     * Makes a sound or video the WebView has no player for into an MP4 it
     * plays (MediaConvert.kt). The page hears of it by `crm:made` events
     * with `ticket`: how far it is, then the file's name ("" when it could
     * not be made). One at a time: another ends the one before.
     */
    @JavascriptInterface
    fun makePlayable(path: String, ticket: String) {
      runOnUiThread {
        val source = ownFile(path)
        if (source == null) {
          tellMade(ticket, 0, "")
        } else {
          convert.start(source, ticket)
        }
      }
    }

    /** Nobody waits for it any more. */
    @JavascriptInterface
    fun stopMaking() {
      runOnUiThread { convert.stop() }
    }

    /**
     * Opens a sound or video of the app's own in another app on the phone, a
     * copy of it under `name`. The page gets a `crm:opened` event with
     * `ticket` and whether one opened it.
     */
    @JavascriptInterface
    fun openLater(path: String, name: String, mime: String, ticket: String) {
      Thread {
        val copy = if (isMedia(mime)) copyToOpen(path, name) else null
        runOnUiThread { tellOpened(ticket, copy != null && openElsewhere(copy, mime)) }
      }.start()
    }

    /**
     * A timing line from the page (`diag` in web/src/diag.ts), for the log
     * beside the client's own: a release WebView keeps the page's console
     * out of logcat.
     */
    @JavascriptInterface
    fun log(line: String) {
      Log.i(LOG_TAG, line.take(500))
    }

    /**
     * Opens a link from a message in the phone's browser, mail or phone app
     * (`openLink` in web/src/telegram.ts), or a point in its maps app
     * (`geo:`). Only web, mail and phone links besides.
     */
    @JavascriptInterface
    fun openUrl(url: String) {
      val uri = Uri.parse(url)
      if (uri.scheme?.lowercase() !in setOf("http", "https", "mailto", "tel", "geo")) {
        return
      }
      runOnUiThread {
        try {
          startActivity(Intent(Intent.ACTION_VIEW, uri))
        } catch (error: ActivityNotFoundException) {
          // Nothing on the phone opens it.
        }
      }
    }

    /**
     * What the menu says this build is (web/src/build.ts): the APK's
     * assets/crm-chat-build.txt, which the Nix build adds last so a new
     * commit does not rebuild the app (nix/android-app.nix). "" without it.
     */
    @JavascriptInterface
    fun build(): String = buildStamp

    /**
     * The country of the SIM, or of the network without one, as "vn": the
     * phone number form begins with it (web/src/phoneForm.ts). It needs no
     * permission. "" when the phone does not say.
     */
    @JavascriptInterface
    fun simCountry(): String {
      val phone = getSystemService(TelephonyManager::class.java) ?: return ""
      return phone.simCountryIso.orEmpty().ifEmpty { phone.networkCountryIso.orEmpty() }
    }

    /**
     * The chat a tapped notification opens, once (`TakeNotifiedChat` in
     * web/src/commands.ts); "" when there is none.
     */
    @JavascriptInterface
    fun takeChat(): String = synchronized(Companion) {
      val chat = notifiedChat
      notifiedChat = ""
      chat
    }

    /** Chats were read on this device only (web/src/noticed.ts). */
    @JavascriptInterface
    fun seenHere() {
      PushWork.seen(applicationContext)
    }

    /**
     * Native notifications on or off (the page's Settings): accounts move
     * between FCM and UnifiedPush (Pushes.setNative).
     */
    @JavascriptInterface
    fun setPushMode(native: Boolean) {
      Pushes.setNative(applicationContext, native)
    }

    /** Whether `network` stays connected while the app is closed (StayConnected.kt). */
    @JavascriptInterface
    fun setStayConnected(network: String, on: Boolean) {
      StayConnected.set(applicationContext, network, on)
    }

    /** One contact from the phone's list (ContactPick.kt), as `crm:contact`. */
    @JavascriptInterface
    fun pickContact() {
      runOnUiThread { contactPick.open() }
    }

    /** "Import phone contacts": Android asks first (PhoneContacts.kt). */
    @JavascriptInterface
    fun importPhoneContacts() {
      runOnUiThread { addressBook.ask() }
    }

    /** The address book again, if the app may still read it; never asks. */
    @JavascriptInterface
    fun phoneContacts() {
      runOnUiThread { addressBook.refresh() }
    }

    /**
     * What the person changed on a contact's page goes to the phone's own
     * contact, or makes a new one (PhoneContactWriter.kt). Answered as
     * `crm:phone-contact`, with the same `id`.
     */
    @JavascriptInterface
    fun savePhoneContact(id: String, change: String) {
      runOnUiThread { contactWriter.save(id, change) }
    }

    /** Takes the contact off the phone; answered in the same way. */
    @JavascriptInterface
    fun deletePhoneContact(id: String, key: String) {
      runOnUiThread { contactWriter.delete(id, key) }
    }

    /** The phone's "new contact" form, filled in. */
    @JavascriptInterface
    fun saveContact(name: String, phone: String) {
      runOnUiThread { contactPick.save(name, phone) }
    }

    /** The account shares a live location: LiveShareService moves it. */
    @JavascriptInterface
    fun shareLocation(network: String, account: String) {
      runOnUiThread { LiveShareService.share(applicationContext, network, account) }
    }

    /** The account was logged out: its live locations are over. */
    @JavascriptInterface
    fun forgetShares(account: String) {
      runOnUiThread { LiveShareService.forget(applicationContext, account) }
    }

    /** A live location was stopped. */
    @JavascriptInterface
    fun sharesChanged() {
      runOnUiThread { LiveShareService.changed(applicationContext) }
    }

    /** An account has a new session: its pushes are registered again. */
    @JavascriptInterface
    fun syncPushes() {
      Pushes.syncNative(applicationContext)
    }

    /** A reminder was set or forgotten, or is due now (web/src/later.ts). */
    @JavascriptInterface
    fun checkReminders() {
      Reminders.check(applicationContext)
    }

    /**
     * The accounts that get no notifications (ids, by spaces): each is a
     * user added twice, whose other account has them (duplicates.ts), or one
     * the person turned them off for (accountPushes.ts).
     */
    @JavascriptInterface
    fun silenceAccounts(accounts: String) {
      Pushes.silence(applicationContext, accounts.split(' ').filter { it.isNotEmpty() }.toSet())
    }

    /**
     * Opens the keyboard on the page's focused field (web/src/composerFocus.ts):
     * a message was chosen to answer or edit.
     */
    @JavascriptInterface
    fun showKeyboard() {
      runOnUiThread { showKeyboard(KEYBOARD_TRIES) }
    }

    /**
     * What the page's player plays, for Android's media controls
     * (web/src/nowPlaying.ts, PlaybackService.kt).
     */
    @JavascriptInterface
    fun nowPlaying(playing: String) {
      runOnUiThread { PlaybackService.update(applicationContext, playing) }
    }

    /** The page's player closed. */
    @JavascriptInterface
    fun nothingPlaying() {
      runOnUiThread { PlaybackService.close(applicationContext) }
    }

    /** A video on the whole screen: the phone's own bars go, or are back. */
    @JavascriptInterface
    fun fullScreen(full: Boolean) {
      runOnUiThread {
        val bars = WindowCompat.getInsetsController(window, window.decorView)
        if (full) {
          bars.systemBarsBehavior =
            WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
          bars.hide(WindowInsetsCompat.Type.systemBars())
        } else {
          bars.show(WindowInsetsCompat.Type.systemBars())
        }
      }
    }

    /**
     * Text to another app, through the phone's share sheet (shareOut.ts). This
     * app is left out: it has its own way into a chat.
     */
    @JavascriptInterface
    fun shareText(text: String) {
      runOnUiThread {
        val send =
          Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text)
        val sheet =
          Intent.createChooser(send, null)
            .putExtra(
              Intent.EXTRA_EXCLUDE_COMPONENTS,
              arrayOf(ComponentName(this@MainActivity, ShareEntry::class.java)),
            )
        startActivity(sheet)
      }
    }

    /**
     * The newest of what another app shared (ShareIn.kt), as JSON; "" when
     * nothing waits. The same again until `doneIncoming`.
     */
    @JavascriptInterface
    fun takeShared(): String = Incoming.take(applicationContext, Incoming.SHARE)

    /** As `takeShared`, what was picked in a photo app (PhotoApps.kt). */
    @JavascriptInterface
    fun takePicked(): String = Incoming.take(applicationContext, Incoming.PICK)

    /** The next part of a file of either (Incoming.read). */
    @JavascriptInterface
    fun readIncoming(id: String, index: Int): String =
      Incoming.read(applicationContext, id, index)

    /** The page is done with it. */
    @JavascriptInterface
    fun doneIncoming(id: String) {
      Incoming.done(id)
    }

    /** The photo apps on the phone (PhotoApps.list). */
    @JavascriptInterface
    fun photoApps(): String = PhotoApps.list(applicationContext)

    /** Opens one; `crm:picked` tells when something was picked. */
    @JavascriptInterface
    fun openPhotoApp(component: String, many: Boolean, videos: Boolean, purpose: String) {
      runOnUiThread { photoApps.open(component, many, videos, purpose) }
    }

    /** The chats in Android's share sheet (ShareTargets.kt), as JSON. */
    @JavascriptInterface
    fun setShareTargets(chats: String): Boolean =
      ShareTargets.publish(applicationContext, chats)

    /** Takes away all but these, at once: their ids, as JSON. */
    @JavascriptInterface
    fun keepShareTargets(chats: String) {
      ShareTargets.keep(applicationContext, chats)
    }

    /** Asks for a chat's icon on the home screen (Shortcuts.kt). */
    @JavascriptInterface
    fun addShortcut(chat: String, title: String, picture: String): Boolean =
      Shortcuts.add(this@MainActivity, chat, title, picture)

    /** Asks for the folder a chat is saved in (FolderSave.kt). */
    @JavascriptInterface
    fun pickFolder() {
      runOnUiThread { folderSave.pick() }
    }

    /** Moves the saved chat there. */
    @JavascriptInterface
    fun saveFolder(path: String) {
      folderSave.save(path)
    }

    /** Whether the app lock can ask for a fingerprint (Fingerprint.kt). */
    @JavascriptInterface
    fun fingerprintReady(): Boolean = fingerprint.ready()

    /** Asks for it; the answer comes as `crm:fingerprint`. */
    @JavascriptInterface
    fun askFingerprint() {
      runOnUiThread { fingerprint.ask() }
    }

    /** How the app lock stands, for notifications (AppLock.kt). */
    @JavascriptInterface
    fun lockState(hides: Boolean, locked: Boolean, idle: Int) {
      AppLock.told(applicationContext, hides, locked, idle)
    }

    /** With an app lock, the list of recent apps has no picture of the page. */
    @JavascriptInterface
    fun coverRecents(cover: Boolean) {
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
        runOnUiThread { setRecentsScreenshotEnabled(!cover) }
      }
    }

    /** Streamer mode: hides the app from screenshots and screen capture. */
    @JavascriptInterface
    fun setSecure(secure: Boolean) {
      runOnUiThread {
        if (secure) {
          window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        } else {
          window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
        }
      }
    }
  }

  /**
   * The WebView opens the keyboard only for a focus Chromium counts as part
   * of a tap, and the system ignores a request made before the page's field
   * has reached the WebView's input connection (the renderer is another
   * process). So: ask, look a moment later, and ask again a few times.
   */
  private fun showKeyboard(tries: Int) {
    val view = page ?: return
    if (tries <= 0 || !lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED)) {
      return
    }
    val insets = ViewCompat.getRootWindowInsets(view)
    if (insets?.isVisible(WindowInsetsCompat.Type.ime()) == true) {
      return
    }
    view.requestFocus()
    WindowCompat.getInsetsController(window, view).show(WindowInsetsCompat.Type.ime())
    view.postDelayed({ showKeyboard(tries - 1) }, KEYBOARD_RETRY_MS)
  }

  /**
   * The file at `path`, if the page may name it: only the app's own files,
   * and none of TDLib's databases (its binlog holds the account's key).
   */
  private fun ownFile(path: String): File? =
    try {
      val source = File(path).canonicalFile
      val data = File(applicationInfo.dataDir).canonicalPath + File.separator
      val database = source.name.endsWith(".binlog") || source.name.contains(".sqlite")
      source.takeIf { it.path.startsWith(data) && it.isFile && !database }
    } catch (error: java.io.IOException) {
      null
    }

  private fun isMedia(mime: String): Boolean =
    mime.startsWith("video/") || mime.startsWith("audio/") || mime == "image/gif"

  /** A copy another app may read, in the cache; the one before it goes. */
  private fun copyToOpen(path: String, name: String): File? =
    try {
      ownFile(path)?.let { source ->
        val folder = File(cacheDir, OPENED_FOLDER)
        folder.deleteRecursively()
        folder.mkdirs()
        source.copyTo(File(folder, safeName(name)))
      }
    } catch (error: Exception) {
      Log.e(LOG_TAG, "crm-chat: could not open a file: ${error.javaClass.simpleName}")
      null
    }

  private fun openElsewhere(file: File, mime: String): Boolean =
    try {
      val uri = FileProvider.getUriForFile(this, "$packageName.fileprovider", file)
      startActivity(
        Intent(Intent.ACTION_VIEW)
          .setDataAndType(uri, mime)
          .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION),
      )
      true
    } catch (error: ActivityNotFoundException) {
      false
    }

  private fun tellOpened(ticket: String, opened: Boolean) {
    tellPage(
      "crm:opened",
      JSONObject().put("ticket", ticket).put("opened", opened).toString(),
    )
  }

  private fun tellMade(ticket: String, percent: Int, name: String?) {
    val detail = JSONObject().put("ticket", ticket).put("percent", percent)
    if (name != null) {
      detail.put("name", name)
    }
    tellPage("crm:made", detail.toString())
  }

  /** Where `path` went in Downloads, or "" when it could not go. */
  private fun save(path: String, name: String, mime: String): String =
    try {
      val source = ownFile(path)
      if (source == null) "" else saveToDownloads(source, safeName(name), mime)
    } catch (error: Exception) {
      Log.e(LOG_TAG, "crm-chat: could not save a file: ${error.javaClass.simpleName}")
      ""
    }

  private val buildStamp: String by lazy {
    try {
      assets.open(BUILD_ASSET).bufferedReader().use { it.readText().trim() }
    } catch (error: java.io.IOException) {
      ""
    }
  }

  private fun tellSaved(ticket: String, where: String) {
    val detail = JSONObject().put("ticket", ticket).put("where", where)
    page?.evaluateJavascript(
      "document.dispatchEvent(new CustomEvent('crm:saved', { detail: $detail }))",
      null,
    )
  }

  private fun safeName(name: String): String {
    val cleaned = name.replace(Regex("[\\\\/:*?\"<>|\\u0000-\\u001f]"), "_").trim().take(120)
    return if (cleaned.isEmpty() || cleaned.startsWith(".")) "file$cleaned" else cleaned
  }

  private fun saveToDownloads(source: File, name: String, mime: String): String {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
      val values = ContentValues().apply {
        put(MediaStore.MediaColumns.DISPLAY_NAME, name)
        put(MediaStore.MediaColumns.MIME_TYPE, mime.ifEmpty { "application/octet-stream" })
        put(MediaStore.MediaColumns.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS)
        // Hidden from other apps until it is all there.
        put(MediaStore.MediaColumns.IS_PENDING, 1)
      }
      val uri = contentResolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values) ?: return ""
      try {
        contentResolver.openOutputStream(uri)?.use { out ->
          source.inputStream().use { it.copyTo(out) }
        } ?: throw java.io.IOException("no output stream")
        contentResolver.update(
          uri,
          ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) },
          null,
          null,
        )
      } catch (error: Exception) {
        // No half-copied file left in Downloads.
        contentResolver.delete(uri, null, null)
        throw error
      }
      return "${Environment.DIRECTORY_DOWNLOADS}/$name"
    }
    // Before Android 10 the shared Downloads needs a storage permission;
    // the app's own Downloads folder does not. A file there already keeps
    // its name: this one is numbered, "name (1).ext".
    val dir = getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS) ?: return ""
    dir.mkdirs()
    val target = freeFile(dir, name)
    try {
      source.copyTo(target, overwrite = false)
    } catch (error: Exception) {
      target.delete()
      throw error
    }
    return target.path
  }

  private fun freeFile(dir: File, name: String): File {
    val dot = name.lastIndexOf('.').takeIf { it > 0 } ?: name.length
    val stem = name.substring(0, dot)
    val extension = name.substring(dot)
    var candidate = File(dir, name)
    var number = 1
    while (candidate.exists()) {
      candidate = File(dir, "$stem ($number)$extension")
      number += 1
    }
    return candidate
  }

  companion object {
    const val ACTION_OPEN_CHAT = "app.crmchat.android.OPEN_CHAT"
    const val EXTRA_CHAT = "chat"

    // The chat a tapped notification opens, until the page takes it.
    private var notifiedChat = ""

    private const val LOG_TAG = "CrmChatPage"
    private const val SHARE_WAITS = "share-waits"
    // In the cache: the copy another app was given last.
    private const val OPENED_FOLDER = "opened"
    private const val BUILD_ASSET = "crm-chat-build.txt"

    // At most this many reloads of the page within the window. The times
    // outlive the activity, which each reload makes anew.
    private const val MAX_RESTARTS = 3

    private const val KEYBOARD_TRIES = 5
    private const val KEYBOARD_RETRY_MS = 120L
    private const val RESTART_WINDOW_MS = 60_000L
    private val restarts = ArrayDeque<Long>()

    // BACK_EVENT in web/src/main.ts. Its result is "true" when the page
    // cancelled the event; before the page loads it is "false" or "null".
    private const val ASK_PAGE =
      "(() => { const back = new CustomEvent('crm:back', { cancelable: true });" +
        " document.dispatchEvent(back); return back.defaultPrevented })()"
  }
}
