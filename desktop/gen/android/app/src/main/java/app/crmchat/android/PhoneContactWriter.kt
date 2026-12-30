package app.crmchat.android

import android.Manifest
import android.accounts.Account
import android.content.ContentProviderOperation
import android.content.ContentResolver
import android.content.ContentUris
import android.content.OperationApplicationException
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.RemoteException
import android.provider.ContactsContract
import android.provider.ContactsContract.AggregationExceptions
import android.provider.ContactsContract.CommonDataKinds.Email
import android.provider.ContactsContract.CommonDataKinds.Phone
import android.provider.ContactsContract.CommonDataKinds.StructuredName
import android.provider.ContactsContract.Contacts
import android.provider.ContactsContract.Data
import android.provider.ContactsContract.RawContacts
import androidx.activity.ComponentActivity
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.content.ContextCompat
import app.crmchat.android.ContactRules.Change
import app.crmchat.android.ContactRules.Entry
import app.crmchat.android.ContactRules.Kind
import app.crmchat.android.ContactRules.Raw
import app.crmchat.android.ContactRules.Step
import app.crmchat.android.ContactRules.Swap
import java.util.concurrent.Executors
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

/**
 * Writes what the person changed on a contact's page into the phone's own
 * contact (docs/plans/contacts.md): only that, all of it or nothing
 * (ContactRules.kt). Android asks for WRITE_CONTACTS at the first change.
 * Each call gets one answer: `{ id, state, key }`, `state` one of `saved`,
 * `notAllowed`, `gone` (or not shown to this app) and `failed`, `key` the
 * contact's lookup key now, which may change with its name.
 *
 * With GrapheneOS's Contact Scopes the app is told that it has the
 * permission, and every writing is blocked: so what is written is looked at
 * afterwards.
 *
 * Nothing of a contact goes to the log.
 */
class PhoneContactWriter(
  private val activity: ComponentActivity,
  private val tell: (String) -> Unit,
) {
  private enum class State { saved, notAllowed, gone, failed }

  private class Answer(val state: State, val key: String = "")

  private class Job(val id: String, val work: () -> Answer)

  private val writer = Executors.newSingleThreadExecutor()
  private val main = Handler(Looper.getMainLooper())
  // Asked for at each use: MainActivity makes this before Android gives it a context.
  private val resolver: ContentResolver
    get() = activity.contentResolver
  private val waiting = ArrayDeque<Job>()

  private val asking =
    activity.registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
      val jobs = waiting.toList()
      waiting.clear()
      jobs.forEach { if (granted) run(it) else answer(it.id, Answer(State.notAllowed)) }
    }

  /** `change`: `{ key, name?, phones?, emails? }`; no `key` for a new contact. */
  fun save(id: String, change: String) {
    val (key, wanted) =
      try {
        val given = JSONObject(change)
        given.optString("key") to
          Change(
            if (given.isNull("name")) null else given.getString("name"),
            swaps(given.optJSONArray("phones")),
            swaps(given.optJSONArray("emails")),
          )
      } catch (error: JSONException) {
        return answer(id, Answer(State.failed))
      }
    start(Job(id) { if (key.isEmpty()) create(wanted) else change(key, wanted) })
  }

  /** The whole contact, from every account: only after a question of its own. */
  fun delete(id: String, key: String) {
    if (key.isEmpty()) return answer(id, Answer(State.failed))
    start(
      Job(id) {
        val contact = contactOf(key)
        when {
          contact == null -> Answer(State.gone)
          resolver.delete(contact.uri, null, null) > 0 && contactOf(contact.key) == null ->
            Answer(State.saved)
          else -> Answer(State.notAllowed, contact.key)
        }
      },
    )
  }

  fun close() {
    writer.shutdown()
  }

  private fun swaps(given: JSONArray?): List<Swap> =
    (0 until (given?.length() ?: 0)).mapNotNull { given?.getJSONObject(it) }.map {
      Swap(
        if (it.isNull("from")) null else it.getString("from"),
        if (it.isNull("to")) null else it.getString("to"),
      )
    }

  private fun start(job: Job) {
    val allowed =
      ContextCompat.checkSelfPermission(activity, Manifest.permission.WRITE_CONTACTS) ==
        PackageManager.PERMISSION_GRANTED
    when {
      allowed -> run(job)
      // Android's question is up already.
      waiting.isNotEmpty() -> waiting.add(job)
      else -> {
        waiting.add(job)
        asking.launch(Manifest.permission.WRITE_CONTACTS)
      }
    }
  }

  private fun run(job: Job) {
    writer.execute {
      val answer =
        try {
          job.work()
        } catch (error: SecurityException) {
          Answer(State.notAllowed)
        } catch (error: RemoteException) {
          Answer(State.failed)
        } catch (error: RuntimeException) {
          // The provider's own: a full disk, an account it does not take.
          Answer(State.failed)
        }
      answer(job.id, answer)
    }
  }

  private fun answer(id: String, answer: Answer) {
    val detail =
      JSONObject().put("id", id).put("state", answer.state.name).put("key", answer.key).toString()
    main.post { tell(detail) }
  }

  private class Contact(val id: Long, val key: String, val nameRaw: Long?) {
    val uri: Uri
      get() = Contacts.getLookupUri(id, key)
  }

  private fun contactOf(key: String): Contact? =
    contactAt(Uri.withAppendedPath(Contacts.CONTENT_LOOKUP_URI, key))

  private fun contactAt(uri: Uri): Contact? {
    val columns = arrayOf(Contacts._ID, Contacts.LOOKUP_KEY, Contacts.NAME_RAW_CONTACT_ID)
    return resolver.query(uri, columns, null, null, null)?.use { row ->
      if (row.moveToFirst()) {
        Contact(row.getLong(0), row.getString(1), if (row.isNull(2)) null else row.getLong(2))
      } else {
        null
      }
    }
  }

  private fun change(key: String, wanted: Change): Answer {
    val contact = contactOf(key) ?: return Answer(State.gone)
    val raws = rawsOf(contact)
    val before = entriesOf(contact)
    val steps =
      ContactRules.steps(wanted, raws, before, contact.nameRaw)
        ?: return Answer(State.failed, contact.key)
    if (steps.isEmpty()) return Answer(State.saved, contact.key)
    try {
      apply(steps, raws)
    } catch (error: OperationApplicationException) {
      // Changed by another meanwhile; or it stands as it was, and only this
      // app's writing is not taken.
      val blocked = entriesOf(contact) == before
      return Answer(if (blocked) State.notAllowed else State.failed, contact.key)
    }
    // Joining may give it another number, and a new name another key.
    val now =
      raws.firstNotNullOfOrNull {
        RawContacts.getContactLookupUri(
          resolver,
          ContentUris.withAppendedId(RawContacts.CONTENT_URI, it.id),
        )
      }?.let(::contactAt) ?: return Answer(State.failed)
    val entries = entriesOf(now)
    if (entries == before) return Answer(State.notAllowed, now.key)
    val rawsNow = rawsOf(now)
    val left = ContactRules.steps(wanted, rawsNow, entries, now.nameRaw).orEmpty()
    if (left.isNotEmpty()) {
      // All of it is there but that the new name leads: where another raw
      // contact led, joining takes the mark from both.
      try {
        apply(left, rawsNow)
      } catch (error: OperationApplicationException) {
        // It is written, and another app's name is shown first.
      }
    }
    return Answer(State.saved, (contactAt(now.uri) ?: now).key)
  }

  /** One transaction: the provider ends it only where a yield is allowed. */
  private fun apply(steps: List<Step>, raws: List<Raw>) {
    val batch = arrayListOf<ContentProviderOperation>()
    val fresh = steps.any { it is Step.Add && it.raw == null }
    // First, as the steps refer back to it.
    if (fresh) batch += newRaw()
    batch += steps.map(::operation)
    if (fresh) {
      // One contact with the others, as the phone's own app does it: last,
      // when the new one has its lines.
      batch +=
        raws.map {
          ContentProviderOperation.newUpdate(AggregationExceptions.CONTENT_URI)
            .withValue(AggregationExceptions.TYPE, AggregationExceptions.TYPE_KEEP_TOGETHER)
            .withValue(AggregationExceptions.RAW_CONTACT_ID1, it.id)
            .withValueBackReference(AggregationExceptions.RAW_CONTACT_ID2, 0)
            .build()
        }
    }
    resolver.applyBatch(ContactsContract.AUTHORITY, batch)
  }

  private fun create(wanted: Change): Answer {
    val steps = ContactRules.fresh(wanted) ?: return Answer(State.failed)
    val batch = arrayListOf(newRaw())
    batch += steps.map(::operation)
    val made =
      try {
        resolver.applyBatch(ContactsContract.AUTHORITY, batch).firstOrNull()?.uri
      } catch (error: OperationApplicationException) {
        return Answer(State.failed)
      } ?: return Answer(State.notAllowed)
    return try {
      val contact =
        RawContacts.getContactLookupUri(resolver, made)?.let(::contactAt)
          ?: return Answer(State.notAllowed)
      Answer(State.saved, contact.key)
    } catch (error: SecurityException) {
      // May write and not read: it is there, without its key.
      Answer(State.saved)
    }
  }

  private fun operation(step: Step): ContentProviderOperation =
    when (step) {
      is Step.Put ->
        ContentProviderOperation.newUpdate(rowOf(step.entry))
          // Only as it was read: not over what another wrote meanwhile.
          .withSelection("${Data.DATA1} = ?", arrayOf(step.entry.value))
          .withExpectedCount(1)
          .also { written(it, step.entry.kind, step.value, step.leads) }
          .build()
      is Step.Drop ->
        // By a selection alone: at the address of one line the provider
        // takes none, and would delete it whatever it says by now.
        ContentProviderOperation.newDelete(Data.CONTENT_URI)
          .withSelection(
            "${Data._ID} = ? AND ${Data.DATA1} = ?",
            arrayOf(step.entry.id.toString(), step.entry.value),
          )
          .withExpectedCount(1)
          .build()
      is Step.Add ->
        ContentProviderOperation.newInsert(Data.CONTENT_URI)
          .also {
            if (step.raw == null) {
              it.withValueBackReference(Data.RAW_CONTACT_ID, 0)
            } else {
              it.withValue(Data.RAW_CONTACT_ID, step.raw)
            }
            when (step.kind) {
              Kind.NAME -> it.withValue(Data.MIMETYPE, StructuredName.CONTENT_ITEM_TYPE)
              Kind.PHONE ->
                it.withValue(Data.MIMETYPE, Phone.CONTENT_ITEM_TYPE)
                  .withValue(Phone.TYPE, Phone.TYPE_MOBILE)
              Kind.EMAIL ->
                it.withValue(Data.MIMETYPE, Email.CONTENT_ITEM_TYPE)
                  .withValue(Email.TYPE, Email.TYPE_HOME)
            }
            written(it, step.kind, step.value, step.leads)
          }
          .build()
    }

  private fun written(
    row: ContentProviderOperation.Builder,
    kind: Kind,
    value: String,
    leads: Boolean,
  ) {
    if (kind != Kind.NAME) {
      row.withValue(Data.DATA1, value)
      return
    }
    // Android takes the whole name apart itself, when no part is given.
    row.withValue(StructuredName.DISPLAY_NAME, value)
    for (part in NAME_PARTS) row.withValue(part, null)
    if (leads) row.withValue(Data.IS_SUPER_PRIMARY, 1).withValue(Data.IS_PRIMARY, 1)
  }

  private fun rowOf(entry: Entry): Uri = ContentUris.withAppendedId(Data.CONTENT_URI, entry.id)

  /** A raw contact where the phone puts new ones. */
  private fun newRaw(): ContentProviderOperation {
    val account = defaultAccount()
    return ContentProviderOperation.newInsert(RawContacts.CONTENT_URI)
      // What it is anyway: Android fails on a new line with no value at all.
      .withValue(RawContacts.AGGREGATION_MODE, RawContacts.AGGREGATION_MODE_DEFAULT)
      .also {
        // Left out, Android 16 takes its own default; an empty one asks for
        // "on the phone", which it refuses where contacts go to an account.
        if (account != null) {
          it.withValue(RawContacts.ACCOUNT_TYPE, account.type)
            .withValue(RawContacts.ACCOUNT_NAME, account.name)
        }
      }
      .build()
  }

  /** The person's choice in the phone's contacts app; null is on the phone. */
  private fun defaultAccount(): Account? =
    try {
      when {
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.BAKLAVA ->
          RawContacts.DefaultAccount.getDefaultAccountForNewContacts(resolver).account
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU ->
          ContactsContract.Settings.getDefaultAccount(resolver)
        else -> null
      }
    } catch (error: RuntimeException) {
      // Not told to this app.
      null
    }

  private fun rawsOf(contact: Contact): List<Raw> {
    // As the provider itself has it: the phone's own, and the accounts that
    // take changes. The others are an app's, which only it changes. Android
    // tells only of apps this one may see (`queries` in the manifest).
    val open =
      ContentResolver.getSyncAdapterTypes()
        .filter { it.authority == ContactsContract.AUTHORITY && it.supportsUploading() }
        .map { it.accountType }
        .toMutableSet<String?>()
    open += null
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
      open += RawContacts.getLocalAccountType(activity)
    }
    val raws = mutableListOf<Raw>()
    resolver.query(
      RawContacts.CONTENT_URI,
      arrayOf(RawContacts._ID, RawContacts.ACCOUNT_TYPE_AND_DATA_SET),
      "${RawContacts.CONTACT_ID} = ? AND ${RawContacts.DELETED} = 0",
      arrayOf(contact.id.toString()),
      RawContacts._ID,
    )?.use { row ->
      while (row.moveToNext()) raws += Raw(row.getLong(0), row.getString(1) in open)
    }
    return raws
  }

  private fun entriesOf(contact: Contact): List<Entry> {
    val closed = closedOf(contact)
    val entries = mutableListOf<Entry>()
    resolver.query(
      Data.CONTENT_URI,
      arrayOf(Data._ID, Data.RAW_CONTACT_ID, Data.MIMETYPE, Data.DATA1),
      "${Data.CONTACT_ID} = ? AND ${Data.MIMETYPE} IN (?, ?, ?)",
      arrayOf(
        contact.id.toString(),
        StructuredName.CONTENT_ITEM_TYPE,
        Phone.CONTENT_ITEM_TYPE,
        Email.CONTENT_ITEM_TYPE,
      ),
      Data._ID,
    )?.use { row ->
      while (row.moveToNext()) {
        val kind =
          when (row.getString(2)) {
            StructuredName.CONTENT_ITEM_TYPE -> Kind.NAME
            Phone.CONTENT_ITEM_TYPE -> Kind.PHONE
            else -> Kind.EMAIL
          }
        val value = row.getString(3) ?: continue
        entries += Entry(row.getLong(0), row.getLong(1), kind, value, row.getLong(0) !in closed)
      }
    }
    return entries
  }

  /**
   * Single lines the provider would not let this app change: it passes over
   * them, and says nothing. The column may be asked by, not for.
   */
  private fun closedOf(contact: Contact): Set<Long> {
    val closed = mutableSetOf<Long>()
    try {
      resolver.query(
        Data.CONTENT_URI,
        arrayOf(Data._ID),
        "${Data.CONTACT_ID} = ? AND ${Data.IS_READ_ONLY} != 0",
        arrayOf(contact.id.toString()),
        null,
      )?.use { row -> while (row.moveToNext()) closed += row.getLong(0) }
    } catch (error: RuntimeException) {
      // Not answered: such a line then fails when it is written, and with it
      // the whole change.
    }
    return closed
  }

  private companion object {
    val NAME_PARTS =
      listOf(
        StructuredName.PREFIX,
        StructuredName.GIVEN_NAME,
        StructuredName.MIDDLE_NAME,
        StructuredName.FAMILY_NAME,
        StructuredName.SUFFIX,
      )
  }
}
