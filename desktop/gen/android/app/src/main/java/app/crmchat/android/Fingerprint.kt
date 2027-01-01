package app.crmchat.android

import android.app.Activity
import android.hardware.biometrics.BiometricManager
import android.hardware.biometrics.BiometricPrompt
import android.os.Build
import android.os.CancellationSignal
import androidx.annotation.RequiresApi

/**
 * The phone's fingerprint or face question for the app lock
 * (web/src/appLock.ts). Android says only yes or no: the app never sees the
 * print. From Android 10 on; the PIN always works beside it.
 */
class Fingerprint(private val activity: Activity, private val tell: (Boolean) -> Unit) {
  private var asking: CancellationSignal? = null

  /** Whether the phone has one set up. */
  fun ready(): Boolean {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
      return false
    }
    val manager = activity.getSystemService(BiometricManager::class.java) ?: return false
    val can =
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
        manager.canAuthenticate(BiometricManager.Authenticators.BIOMETRIC_WEAK)
      } else {
        @Suppress("DEPRECATION") manager.canAuthenticate()
      }
    return can == BiometricManager.BIOMETRIC_SUCCESS
  }

  /** Asks; a question already open stays. */
  fun ask() {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q || !ready()) {
      tell(false)
    } else if (asking == null) {
      show()
    }
  }

  @RequiresApi(Build.VERSION_CODES.Q)
  private fun show() {
    val cancel = CancellationSignal()
    asking = cancel
    val executor = activity.mainExecutor
    BiometricPrompt.Builder(activity)
      .setTitle(activity.getString(R.string.app_name))
      .setNegativeButton(activity.getString(R.string.use_pin), executor) { _, _ -> done(false) }
      .build()
      .authenticate(
        cancel,
        executor,
        object : BiometricPrompt.AuthenticationCallback() {
          override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult?) =
            done(true)

          // Closed, too many tries, or no sensor: the PIN is there. A print
          // that is not known (onAuthenticationFailed) may be tried again.
          override fun onAuthenticationError(code: Int, message: CharSequence?) = done(false)
        },
      )
  }

  private fun done(passed: Boolean) {
    asking = null
    tell(passed)
  }
}
