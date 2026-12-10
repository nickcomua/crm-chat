package app.crmchat.android

import android.content.pm.ApplicationInfo
import android.os.Bundle
import android.view.View
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    // The test build (debug, app.crmchat.android.test) lets the integration
    // scenarios drive the page over the WebView's DevTools socket. The
    // release app never enables this.
    if (applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0) {
      WebView.setWebContentsDebuggingEnabled(true)
    }
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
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
  }

  /**
   * Back goes to the page first. The page closes the topmost thing open (the
   * media viewer, a menu, the open chat: `backMessage` in web/src/main.ts) and
   * cancels the event. When it has nothing to close, Back does what it does
   * in any app.
   */
  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    onBackPressedDispatcher.addCallback(
      this,
      object : OnBackPressedCallback(true) {
        override fun handleOnBackPressed() {
          webView.evaluateJavascript(ASK_PAGE) { handled ->
            if (handled != "true") {
              isEnabled = false
              onBackPressedDispatcher.onBackPressed()
              isEnabled = true
            }
          }
        }
      },
    )
  }

  private companion object {
    // BACK_EVENT in web/src/main.ts. Its result is "true" when the page
    // cancelled the event; before the page loads it is "false" or "null".
    const val ASK_PAGE =
      "(() => { const back = new CustomEvent('crm:back', { cancelable: true });" +
        " document.dispatchEvent(back); return back.defaultPrevented })()"
  }
}
