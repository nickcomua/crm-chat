package app.crmchat.android

import android.graphics.Bitmap
import android.net.Uri
import android.os.Build
import android.view.View
import android.webkit.ConsoleMessage
import android.webkit.GeolocationPermissions
import android.webkit.JsPromptResult
import android.webkit.JsResult
import android.webkit.PermissionRequest
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebView
import androidx.annotation.RequiresApi

/**
 * wry's WebChromeClient (RustWebChromeClient, a final class) with the page's
 * file inputs answered by [MediaPicker] where they are for photos, videos or
 * the camera. Everything wry overrides goes to it unchanged, as [RenderGuard]
 * does for its WebViewClient.
 */
@RequiresApi(Build.VERSION_CODES.O)
class PickerClient(private val wry: WebChromeClient, private val picker: MediaPicker) :
  WebChromeClient() {
  override fun onShowFileChooser(
    webView: WebView,
    filePathCallback: ValueCallback<Array<Uri>>,
    fileChooserParams: FileChooserParams,
  ): Boolean =
    picker.open(fileChooserParams, filePathCallback) ||
      wry.onShowFileChooser(webView, filePathCallback, fileChooserParams)

  override fun onShowCustomView(view: View, callback: CustomViewCallback) =
    wry.onShowCustomView(view, callback)

  override fun onHideCustomView() = wry.onHideCustomView()

  override fun onPermissionRequest(request: PermissionRequest) = wry.onPermissionRequest(request)

  override fun getDefaultVideoPoster(): Bitmap? = wry.defaultVideoPoster

  override fun onJsAlert(view: WebView, url: String, message: String, result: JsResult) =
    wry.onJsAlert(view, url, message, result)

  override fun onJsConfirm(view: WebView, url: String, message: String, result: JsResult) =
    wry.onJsConfirm(view, url, message, result)

  override fun onJsPrompt(
    view: WebView,
    url: String,
    message: String,
    defaultValue: String,
    result: JsPromptResult,
  ) = wry.onJsPrompt(view, url, message, defaultValue, result)

  override fun onGeolocationPermissionsShowPrompt(
    origin: String,
    callback: GeolocationPermissions.Callback,
  ) = wry.onGeolocationPermissionsShowPrompt(origin, callback)

  override fun onConsoleMessage(consoleMessage: ConsoleMessage) =
    wry.onConsoleMessage(consoleMessage)

  override fun onReceivedTitle(view: WebView, title: String) = wry.onReceivedTitle(view, title)
}
