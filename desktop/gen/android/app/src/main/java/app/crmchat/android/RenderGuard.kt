package app.crmchat.android

import android.graphics.Bitmap
import android.net.http.SslError
import android.os.Build
import android.os.Message
import android.view.KeyEvent
import android.webkit.ClientCertRequest
import android.webkit.HttpAuthHandler
import android.webkit.RenderProcessGoneDetail
import android.webkit.SafeBrowsingResponse
import android.webkit.SslErrorHandler
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.annotation.RequiresApi

/**
 * wry's WebViewClient with the one callback it lacks: [gone] handles the
 * renderer's death (see `guardRenderer` in MainActivity.kt). Every other
 * callback goes to [inner] as the WebView made it, so wry's requests, page
 * loads and IPC origin work as before. The deprecated overloads are not
 * passed on: the WebView calls the current ones, and [inner]'s own base
 * class turns those into the deprecated ones where it needs to.
 */
@RequiresApi(Build.VERSION_CODES.O)
class RenderGuard(
  private val inner: WebViewClient,
  private val gone: (WebView, RenderProcessGoneDetail) -> Boolean,
) : WebViewClient() {
  override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean =
    inner.onRenderProcessGone(view, detail) || gone(view, detail)

  override fun shouldOverrideUrlLoading(view: WebView?, request: WebResourceRequest?): Boolean =
    inner.shouldOverrideUrlLoading(view, request)

  override fun shouldInterceptRequest(
    view: WebView?,
    request: WebResourceRequest?,
  ): WebResourceResponse? = inner.shouldInterceptRequest(view, request)

  override fun onPageStarted(view: WebView?, url: String?, favicon: Bitmap?) =
    inner.onPageStarted(view, url, favicon)

  override fun onPageFinished(view: WebView?, url: String?) = inner.onPageFinished(view, url)

  override fun onPageCommitVisible(view: WebView?, url: String?) =
    inner.onPageCommitVisible(view, url)

  override fun onLoadResource(view: WebView?, url: String?) = inner.onLoadResource(view, url)

  override fun doUpdateVisitedHistory(view: WebView?, url: String?, isReload: Boolean) =
    inner.doUpdateVisitedHistory(view, url, isReload)

  override fun onReceivedError(
    view: WebView?,
    request: WebResourceRequest?,
    error: WebResourceError?,
  ) = inner.onReceivedError(view, request, error)

  override fun onReceivedHttpError(
    view: WebView?,
    request: WebResourceRequest?,
    errorResponse: WebResourceResponse?,
  ) = inner.onReceivedHttpError(view, request, errorResponse)

  override fun onReceivedSslError(view: WebView?, handler: SslErrorHandler?, error: SslError?) =
    inner.onReceivedSslError(view, handler, error)

  override fun onReceivedClientCertRequest(view: WebView?, request: ClientCertRequest?) =
    inner.onReceivedClientCertRequest(view, request)

  override fun onReceivedHttpAuthRequest(
    view: WebView?,
    handler: HttpAuthHandler?,
    host: String?,
    realm: String?,
  ) = inner.onReceivedHttpAuthRequest(view, handler, host, realm)

  override fun onReceivedLoginRequest(
    view: WebView?,
    realm: String?,
    account: String?,
    args: String?,
  ) = inner.onReceivedLoginRequest(view, realm, account, args)

  override fun onFormResubmission(view: WebView?, dontResend: Message?, resend: Message?) =
    inner.onFormResubmission(view, dontResend, resend)

  override fun shouldOverrideKeyEvent(view: WebView?, event: KeyEvent?): Boolean =
    inner.shouldOverrideKeyEvent(view, event)

  override fun onUnhandledKeyEvent(view: WebView?, event: KeyEvent?) =
    inner.onUnhandledKeyEvent(view, event)

  override fun onScaleChanged(view: WebView?, oldScale: Float, newScale: Float) =
    inner.onScaleChanged(view, oldScale, newScale)

  @RequiresApi(Build.VERSION_CODES.O_MR1)
  override fun onSafeBrowsingHit(
    view: WebView?,
    request: WebResourceRequest?,
    threatType: Int,
    callback: SafeBrowsingResponse?,
  ) = inner.onSafeBrowsingHit(view, request, threatType, callback)
}
