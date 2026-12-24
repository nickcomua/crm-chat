package app.crmchat.android

import android.annotation.SuppressLint
import android.app.Activity
import android.content.Context
import android.net.Uri
import android.util.Log
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.webkit.ConsoleMessage
import android.webkit.CookieManager
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.LinearLayout
import android.widget.TextView
import androidx.activity.ComponentDialog
import androidx.activity.OnBackPressedCallback
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.webkit.CookieManagerCompat
import androidx.webkit.ProfileStore
import androidx.webkit.UserAgentMetadata
import androidx.webkit.WebSettingsCompat
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import app.tauri.plugin.PluginManager

@InvokeArg
class OpenArgs {
  lateinit var label: String
  lateinit var title: String
  lateinit var url: String
  lateinit var sites: List<String>
  /** Whether to ask for the site's desktop pages, as a desktop browser. */
  var desktopSite: Boolean = true
  /** `Set-Cookie` lines of the browser an account logs in again from. */
  var cookies: List<String> = emptyList()
}

@InvokeArg
class WindowArgs {
  lateinit var label: String
}

@InvokeArg
class CookiesArgs {
  lateinit var label: String
  lateinit var url: String
}

@InvokeArg
class AskArgs {
  lateinit var label: String
  lateinit var script: String
}

/**
 * A network's own login page, over the app's page (`login_window.rs`, which
 * is the only caller: the page's capability does not name this plugin).
 *
 * The login's WebView has none of the app's bridges, goes to the network's
 * sites only, and has a profile of its own: its cookies and storage are not
 * the app page's, nor another login's. A profile cannot be deleted while the
 * process that used it lives, so a closed login's is emptied at once and
 * deleted at the next start.
 */
@TauriPlugin
class LoginPlugin(private val host: Activity) : Plugin(host) {
  private class Login(
    val owner: AppCompatActivity,
    val dialog: ComponentDialog,
    val webView: WebView,
    val cookies: CookieManager,
  )

  private val logins = HashMap<String, Login>()

  init {
    if (WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) {
      val store = ProfileStore.getInstance()
      for (name in store.allProfileNames.filter { it.contains(LOGIN) }) {
        try {
          store.deleteProfile(name)
        } catch (error: IllegalStateException) {
          // Still in use: the next start deletes it.
        }
      }
    }
  }

  /** Shows `url` in a login window, or leaves the one it has on screen. */
  @Command
  fun open(invoke: Invoke) {
    val args = invoke.parseArgs(OpenArgs::class.java)
    if (logins.containsKey(args.label)) {
      invoke.resolve()
      return
    }
    val owner = PluginManager.activity
    if (owner == null || owner.isFinishing || owner.isDestroyed) {
      invoke.reject(Words.say(host, "The app is not on screen."))
      return
    }
    if (!WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) {
      invoke.reject(
        Words.say(owner, "Update Android System WebView (or Chrome) in the Play Store to log in here."),
      )
      return
    }
    show(owner, args)
    invoke.resolve()
  }

  /** The page a login window shows: `url` is absent once it is closed. */
  @Command
  fun state(invoke: Invoke) {
    val login = logins[invoke.parseArgs(WindowArgs::class.java).label]
    val answer = JSObject()
    if (login != null) {
      answer.put("url", login.webView.url ?: "about:blank")
    }
    invoke.resolve(answer)
  }

  /**
   * The cookies the window would send to `url`, as `Set-Cookie` writes them
   * (with their domain and expiry where this WebView tells).
   */
  @Command
  fun cookies(invoke: Invoke) {
    val args = invoke.parseArgs(CookiesArgs::class.java)
    val login = logins[args.label]
    val found = when {
      login == null -> emptyList()
      WebViewFeature.isFeatureSupported(WebViewFeature.GET_COOKIE_INFO) ->
        CookieManagerCompat.getCookieInfo(login.cookies, args.url)
      else -> login.cookies.getCookie(args.url)?.split("; ") ?: emptyList()
    }
    val cookies = JSArray()
    found.forEach { cookies.put(it) }
    invoke.resolve(JSObject().put("cookies", cookies))
  }

  /** What `script` evaluates to in the window's page, as JSON. */
  @Command
  fun ask(invoke: Invoke) {
    val args = invoke.parseArgs(AskArgs::class.java)
    val login = logins[args.label]
    if (login == null) {
      invoke.resolve(JSObject())
      return
    }
    login.webView.evaluateJavascript(args.script) { json ->
      invoke.resolve(JSObject().put("answer", json))
    }
  }

  @Command
  fun close(invoke: Invoke) {
    logins[invoke.parseArgs(WindowArgs::class.java).label]?.dialog?.dismiss()
    invoke.resolve()
  }

  // The app's page is being rebuilt (RenderGuard) or the app ends.
  override fun onDestroy(activity: AppCompatActivity) {
    logins.values.filter { it.owner === activity }.forEach { it.dialog.dismiss() }
  }

  @SuppressLint("SetJavaScriptEnabled")
  private fun show(owner: AppCompatActivity, args: OpenArgs) {
    val dialog = ComponentDialog(owner, R.style.Theme_crm_chat_desktop)
    val webView = WebView(dialog.context)
    // Before anything else is asked of the WebView.
    WebViewCompat.setProfile(webView, args.label)
    val profile = WebViewCompat.getProfile(webView)
    val cookies = profile.cookieManager
    // The network's checks sit in frames from its other site.
    cookies.setAcceptThirdPartyCookies(webView, true)

    webView.settings.apply {
      javaScriptEnabled = true
      domStorageEnabled = true
      allowFileAccess = false
      allowContentAccess = false
      useWideViewPort = true
      loadWithOverviewMode = true
      setSupportZoom(true)
      builtInZoomControls = true
      displayZoomControls = false
      if (args.desktopSite) desktopSite(this)
    }

    val site = TextView(dialog.context).apply {
      setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
      alpha = 0.7f
      maxLines = 1
    }
    webView.webChromeClient = object : WebChromeClient() {
      // Why a check of the page does not go on. True: logged here, not as it is.
      override fun onConsoleMessage(message: ConsoleMessage): Boolean {
        if (message.messageLevel() == ConsoleMessage.MessageLevel.ERROR) console(message)
        return true
      }
    }
    webView.webViewClient = object : WebViewClient() {
      // The window itself shows the network's sites only. A frame in its page may
      // be another site's, as a captcha's is.
      override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
        val loads =
          if (request.isForMainFrame) allows(request.url, args.sites) else frames(request.url)
        if (!loads) {
          refused(request.url)
          if (request.isForMainFrame) site.text = notHere(site.context, request.url)
        }
        return !loads
      }

      // A posted form does not ask shouldOverrideUrlLoading.
      override fun onPageStarted(view: WebView, url: String, favicon: android.graphics.Bitmap?) {
        val uri = Uri.parse(url)
        if (!allows(uri, args.sites)) {
          refused(uri)
          site.text = notHere(site.context, uri)
          view.stopLoading()
          return
        }
        site.text = uri.host ?: ""
      }

      // Why a button of the page does nothing: the request behind it failed.
      override fun onReceivedError(
        view: WebView,
        request: WebResourceRequest,
        error: WebResourceError,
      ) = failed(request, "error ${error.errorCode}")

      override fun onReceivedHttpError(
        view: WebView,
        request: WebResourceRequest,
        answer: WebResourceResponse,
      ) = failed(request, "HTTP ${answer.statusCode}")

      // Unhandled, a dead renderer ends the app (RenderGuard.kt).
      override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
        dialog.dismiss()
        return true
      }
    }

    dialog.setContentView(layout(dialog, args.title, site, webView))
    dialog.onBackPressedDispatcher.addCallback(
      dialog,
      object : OnBackPressedCallback(true) {
        override fun handleOnBackPressed() {
          if (webView.canGoBack()) webView.goBack() else dialog.dismiss()
        }
      },
    )
    dialog.setOnDismissListener {
      logins.remove(args.label)
      webView.stopLoading()
      webView.clearCache(true)
      (webView.parent as? ViewGroup)?.removeView(webView)
      webView.destroy()
      cookies.removeAllCookies(null)
      cookies.flush()
      profile.webStorage.deleteAllData()
    }
    dialog.window?.let { window ->
      window.setLayout(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
      WindowCompat.setDecorFitsSystemWindows(window, false)
      // Streamer mode hides the app's window from screenshots: this one too.
      val secure = WindowManager.LayoutParams.FLAG_SECURE
      window.addFlags(owner.window.attributes.flags and secure)
    }
    logins[args.label] = Login(owner, dialog, webView, cookies)
    dialog.show()
    args.cookies.forEach { cookies.setCookie(args.url, it) }
    webView.loadUrl(args.url)
  }

  /** A close button, whose login this is and the site on screen, then the page. */
  private fun layout(dialog: ComponentDialog, title: String, site: TextView, webView: WebView): View {
    val context = dialog.context
    fun dp(value: Int) = (value * context.resources.displayMetrics.density).toInt()
    val close = TextView(context).apply {
      text = "✕"
      contentDescription = Words.say(context, "Cancel")
      gravity = Gravity.CENTER
      setTextSize(TypedValue.COMPLEX_UNIT_SP, 20f)
      isClickable = true
      isFocusable = true
      setOnClickListener { dialog.dismiss() }
    }
    val names = LinearLayout(context).apply {
      orientation = LinearLayout.VERTICAL
      addView(
        TextView(context).apply {
          text = title
          setTextSize(TypedValue.COMPLEX_UNIT_SP, 17f)
          maxLines = 1
        },
      )
      addView(site)
    }
    val header = LinearLayout(context).apply {
      gravity = Gravity.CENTER_VERTICAL
      addView(close, LinearLayout.LayoutParams(dp(56), dp(56)))
      addView(names, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
    }
    val root = LinearLayout(context).apply {
      orientation = LinearLayout.VERTICAL
      addView(
        header,
        LinearLayout.LayoutParams(
          ViewGroup.LayoutParams.MATCH_PARENT,
          ViewGroup.LayoutParams.WRAP_CONTENT,
        ),
      )
      addView(webView, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))
    }
    // Clear of the bars, the cutout and the keyboard, as the app's page.
    ViewCompat.setOnApplyWindowInsetsListener(root) { view, insets ->
      val clear = insets.getInsets(
        WindowInsetsCompat.Type.systemBars() or
          WindowInsetsCompat.Type.displayCutout() or
          WindowInsetsCompat.Type.ime(),
      )
      view.setPadding(clear.left, clear.top, clear.right, clear.bottom)
      WindowInsetsCompat.CONSUMED
    }
    return root
  }

  /**
   * Asks for a site's desktop pages, as Chrome's "Desktop site" does. The
   * networks' clients speak the desktop site's protocols with the identity
   * the login had, and on a phone's Facebook sends the login to its mobile
   * site.
   */
  private fun desktopSite(settings: WebSettings) {
    val major = Regex("Chrome/(\\d+)").find(settings.userAgentString)?.groupValues?.get(1) ?: return
    settings.userAgentString =
      "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) " +
        "Chrome/$major.0.0.0 Safari/537.36"
    if (WebViewFeature.isFeatureSupported(WebViewFeature.USER_AGENT_METADATA)) {
      val own = WebSettingsCompat.getUserAgentMetadata(settings)
      WebSettingsCompat.setUserAgentMetadata(
        settings,
        UserAgentMetadata.Builder(own)
          .setBrandVersionList(own.brandVersionList.filter { it.brand != "Android WebView" })
          .setMobile(false)
          .setModel("")
          .setPlatform("Linux")
          .setPlatformVersion("")
          .setArchitecture("x86")
          .setBitness(64)
          .build(),
      )
    }
  }

  private companion object {
    /** In every login window's label (`login_window.rs`), and so its profile's name. */
    const val LOGIN = "-login-"

    /** Logs a request that failed: its site and the start of its path, nothing it carried. */
    fun failed(request: WebResourceRequest, why: String) {
      val path = request.url.pathSegments.take(2).joinToString("/").replace(SECRET, "[…]")
      Log.w("crm-chat", "login window: ${request.method} ${request.url.host}/$path: $why")
    }

    /** What the header says when a page is not the network's, so that a button which does nothing is explained. */
    fun notHere(context: Context, url: Uri): String =
      url.host?.let { Words.say(context, "{} cannot be opened here").replace("{}", it) }
        ?: Words.say(context, "That page cannot be opened here")

    /** Logs a page the window did not go to: its site only. */
    fun refused(url: Uri) {
      Log.w("crm-chat", "login window: did not go to ${url.host ?: url.scheme}")
    }

    /** Logs an error of the page: the site of its script, and its text without what may be secret. */
    fun console(message: ConsoleMessage) {
      val site = Uri.parse(message.sourceId() ?: "").host ?: "the page"
      Log.w("crm-chat", "login window: console, $site: ${harmless(message.message() ?: "")}")
    }

    private val ADDRESS = Regex("""\b[a-z][a-z0-9+.-]*:[^\s"'<>]+""", RegexOption.IGNORE_CASE)
    private val EMAIL = Regex("""\S+@\S+""")
    private val SECRET = Regex("""[\w%+=~-]{16,}|\d{4,}""")

    /** A page's text, short, without addresses but their site, e-mails, numbers and tokens. */
    fun harmless(text: String): String =
      text.take(2000)
        .replace(ADDRESS) { found -> Uri.parse(found.value).host?.let { "[$it]" } ?: "[address]" }
        .replace(Regex("""\?\S*"""), "?")
        .replace(EMAIL, "[e-mail]")
        .replace(SECRET, "[…]")
        .replace(Regex("""\s+"""), " ")
        .take(200)

    /** Whether a frame may load `url`: a web page, or what a page writes itself; not an app's link. */
    fun frames(url: Uri) = url.scheme in setOf("https", "about", "blob", "data")

    fun allows(url: Uri, sites: List<String>): Boolean {
      if (url.scheme == "about") {
        return true
      }
      val host = url.host?.lowercase() ?: return false
      return url.scheme == "https" && sites.any { host == it || host.endsWith(".$it") }
    }
  }
}
