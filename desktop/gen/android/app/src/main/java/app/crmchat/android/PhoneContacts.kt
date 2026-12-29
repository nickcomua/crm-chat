package app.crmchat.android

import android.Manifest
import android.content.pm.PackageManager
import android.database.ContentObserver
import android.os.Handler
import android.os.Looper
import android.provider.ContactsContract
import androidx.activity.ComponentActivity
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.content.ContextCompat
import java.util.concurrent.Executors
import org.json.JSONArray
import org.json.JSONObject

/**
 * The phone's address book, for Settings → Contacts (web/src/people.ts).
 * Android asks for READ_CONTACTS only when the person taps "Import phone
 * contacts" (`ask`); after that the app reads the names, numbers and
 * addresses, and again whenever they change, while it is allowed to. Each
 * reading goes to the page as `crm:phone-contacts`: `{ allowed, cards }`,
 * `cards` as the page's `Card` (`name`, `phones`, `emails`), and `key`, by
 * which PhoneContactWriter.kt finds the contact again, and `contact`, its
 * number, which stays when a new name changes the key. Nothing is
 * sent anywhere from here.
 *
 * Made with the activity, as Android wants its result handlers.
 */
class PhoneContacts(
  private val activity: ComponentActivity,
  private val tell: (String) -> Unit,
) {
  private val reader = Executors.newSingleThreadExecutor()
  private val main = Handler(Looper.getMainLooper())
  private var observing = false

  private val asking =
    activity.registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
      if (granted) read() else tell(refused())
    }

  /** A change in the address book: read it again, once it has settled. */
  private val changes =
    object : ContentObserver(main) {
      override fun onChange(selfChange: Boolean) {
        main.removeCallbacks(again)
        main.postDelayed(again, SETTLE_MS)
      }
    }
  private val again = Runnable { read() }

  private fun allowed(): Boolean =
    ContextCompat.checkSelfPermission(activity, Manifest.permission.READ_CONTACTS) ==
      PackageManager.PERMISSION_GRANTED

  /** "Import phone contacts": Android's question first, unless allowed. */
  fun ask() {
    if (allowed()) read() else asking.launch(Manifest.permission.READ_CONTACTS)
  }

  /** The page starts: read again if allowed, and never ask. */
  fun refresh() {
    if (allowed()) read() else tell(refused())
  }

  private fun refused(): String {
    stopObserving()
    return JSONObject().put("allowed", false).toString()
  }

  private fun read() {
    if (!observing) {
      activity.contentResolver.registerContentObserver(
        ContactsContract.Contacts.CONTENT_URI,
        true,
        changes,
      )
      observing = true
    }
    reader.execute {
      val detail =
        try {
          JSONObject().put("allowed", true).put("cards", cards()).toString()
        } catch (error: SecurityException) {
          // Taken back in the system's settings meanwhile.
          null
        }
      main.post { tell(detail ?: refused()) }
    }
  }

  private fun stopObserving() {
    if (observing) {
      activity.contentResolver.unregisterContentObserver(changes)
      observing = false
    }
  }

  fun close() {
    stopObserving()
    main.removeCallbacks(again)
    reader.shutdown()
  }

  /** Every contact with a number or an address, each once. */
  private fun cards(): JSONArray {
    val phone = ContactsContract.CommonDataKinds.Phone.CONTENT_ITEM_TYPE
    val email = ContactsContract.CommonDataKinds.Email.CONTENT_ITEM_TYPE
    val columns = arrayOf(
      ContactsContract.Data.CONTACT_ID,
      ContactsContract.Data.DISPLAY_NAME,
      ContactsContract.Data.MIMETYPE,
      ContactsContract.Data.DATA1,
      ContactsContract.Data.LOOKUP_KEY,
    )
    val keys = HashMap<Long, String>()
    val byContact = LinkedHashMap<Long, Triple<String, LinkedHashSet<String>, LinkedHashSet<String>>>()
    activity.contentResolver.query(
      ContactsContract.Data.CONTENT_URI,
      columns,
      "${ContactsContract.Data.MIMETYPE} IN (?, ?)",
      arrayOf(phone, email),
      "${ContactsContract.Data.DISPLAY_NAME} ASC",
    )?.use { row ->
      while (row.moveToNext()) {
        val value = row.getString(3)?.trim().orEmpty()
        if (value.isEmpty()) continue
        row.getString(4)?.let { keys[row.getLong(0)] = it }
        val card = byContact.getOrPut(row.getLong(0)) {
          Triple(row.getString(1).orEmpty(), LinkedHashSet(), LinkedHashSet())
        }
        if (row.getString(2) == phone) card.second.add(value) else card.third.add(value)
      }
    }
    val cards = JSONArray()
    for ((id, found) in byContact) {
      val (name, phones, emails) = found
      cards.put(
        JSONObject()
          .put("name", name.ifEmpty { phones.firstOrNull() ?: emails.firstOrNull().orEmpty() })
          .put("key", keys[id].orEmpty())
          .put("contact", id)
          .put("phones", JSONArray(phones.toList()))
          .put("emails", JSONArray(emails.toList())),
      )
    }
    return cards
  }

  private companion object {
    /** A sync writes many rows at once: one reading after it. */
    const val SETTLE_MS = 2_000L
  }
}
