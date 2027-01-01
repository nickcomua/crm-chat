package app.crmchat.android

import android.app.Activity
import android.content.Intent
import android.os.Bundle

/**
 * Where other apps' shares come in, and "Send in CRM chat" over a text
 * selected in one. Such an app may start it for a result, as the menu over a
 * selected text always does. Android then makes the activity in that app's
 * own task, `singleTask` or not: it would be a second MainActivity, with a
 * page of its own. So this one, which shows nothing, takes the intent and
 * hands it to the MainActivity there is (`onNewIntent`), or starts it.
 */
class ShareEntry : Activity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    super.onCreate(savedInstanceState)
    if (ShareIn.isShare(intent)) {
      // The right to read the files goes along, if it came.
      val reading = intent.flags and Intent.FLAG_GRANT_READ_URI_PERMISSION
      try {
        startActivity(handedOn(reading))
      } catch (_: SecurityException) {
        // Not ours to hand on: what cannot be read is then said (Incoming.kt).
        startActivity(handedOn(0))
      }
    }
    finish()
  }

  /** The same share, for MainActivity in the app's own task. */
  private fun handedOn(reading: Int): Intent =
    Intent(intent)
      .setClass(this, MainActivity::class.java)
      .setPackage(null)
      .setFlags(Intent.FLAG_ACTIVITY_NEW_TASK or reading)
}
