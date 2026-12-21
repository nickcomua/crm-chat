package app.crmchat.android

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import android.provider.ContactsContract
import androidx.activity.ComponentActivity
import androidx.activity.result.contract.ActivityResultContracts
import org.json.JSONArray
import org.json.JSONObject

/**
 * One contact out of the phone's own list, through the system's picker. It
 * lets the app read the one number that was tapped and nothing else, so it
 * needs no contacts permission (only Settings → Contacts asks for one:
 * PhoneContacts.kt). Made with the activity, as Android
 * wants its result handlers. `picked` gets the contact as the page reads
 * it (`Contact` in web/src/places.ts), or `null`.
 */
class ContactPick(private val activity: ComponentActivity, private val picked: (String) -> Unit) {
  private val picker =
    activity.registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
      val uri = result.data?.data?.takeIf { result.resultCode == Activity.RESULT_OK }
      picked(uri?.let(::read)?.toString() ?: "null")
    }

  fun open() {
    try {
      picker.launch(
        Intent(Intent.ACTION_PICK, ContactsContract.CommonDataKinds.Phone.CONTENT_URI),
      )
    } catch (error: ActivityNotFoundException) {
      picked("null")
    }
  }

  /** The phone's "new contact" form, filled in: the person saves it there. */
  fun save(name: String, phone: String) {
    val form = Intent(ContactsContract.Intents.Insert.ACTION)
      .setType(ContactsContract.RawContacts.CONTENT_TYPE)
      .putExtra(ContactsContract.Intents.Insert.NAME, name)
      .putExtra(ContactsContract.Intents.Insert.PHONE, phone)
    try {
      activity.startActivity(form)
    } catch (error: ActivityNotFoundException) {
      // The phone has no contacts app.
    }
  }

  private fun read(uri: Uri): JSONObject? {
    val columns = arrayOf(
      ContactsContract.CommonDataKinds.Phone.DISPLAY_NAME,
      ContactsContract.CommonDataKinds.Phone.NUMBER,
    )
    return try {
      activity.contentResolver.query(uri, columns, null, null, null)?.use { row ->
        if (row.moveToFirst()) {
          JSONObject()
            .put("name", row.getString(0).orEmpty())
            .put("phones", JSONArray().put(row.getString(1).orEmpty()))
        } else {
          null
        }
      }
    } catch (error: SecurityException) {
      null
    }
  }
}
