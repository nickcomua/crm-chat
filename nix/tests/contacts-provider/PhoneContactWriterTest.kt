package app.crmchat.android

import android.accounts.Account
import android.accounts.AccountManager
import android.content.ContentProviderOperation
import android.content.ContentResolver
import android.content.ContentUris
import android.content.ContentValues
import android.content.SyncAdapterType
import android.content.pm.ProviderInfo
import android.net.Uri
import android.os.Looper
import android.provider.ContactsContract
import android.provider.ContactsContract.AggregationExceptions
import android.provider.ContactsContract.CommonDataKinds.Email
import android.provider.ContactsContract.CommonDataKinds.Phone
import android.provider.ContactsContract.CommonDataKinds.StructuredName
import android.provider.ContactsContract.Contacts
import android.provider.ContactsContract.Data
import android.provider.ContactsContract.RawContacts
import androidx.activity.ComponentActivity
import com.android.providers.contacts.ContactsProvider2
import java.lang.reflect.Proxy
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.TimeUnit
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowContentResolver

/** PhoneContactWriter against Android's own contacts provider: see README.md. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [37])
class PhoneContactWriterTest {
  // Not in the companion: that is made before Robolectric has its Android.
  private val cloud = Account("me@example.org", "com.google")
  private val chat = Account("chat", "org.example.chat")
  private val answers = ConcurrentHashMap<String, JSONObject>()
  private lateinit var activity: ComponentActivity
  private lateinit var writer: PhoneContactWriter
  private val resolver
    get() = activity.contentResolver

  @Before
  fun start() {
    val app = RuntimeEnvironment.getApplication()
    shadowOf(app)
      .grantPermissions(
        "android.permission.READ_CONTACTS",
        "android.permission.WRITE_CONTACTS",
      )
    // Before the provider starts, which keeps it.
    syncAdapters()
    Robolectric.buildContentProvider(ContactsProvider2::class.java)
      .create(
        ProviderInfo().apply {
          authority = "contacts;com.android.contacts"
          name = "ContactsProvider2"
          packageName = app.packageName
          exported = true
          grantUriPermissions = true
          applicationInfo = app.applicationInfo
        }
      )
    activity = Robolectric.buildActivity(ComponentActivity::class.java).create().get()
    writer =
      PhoneContactWriter(activity) { JSONObject(it).let { a -> answers[a.getString("id")] = a } }
  }

  @Test
  fun aContactIsMadeChangedAndDeleted() {
    val before = contacts() to raws()
    val made =
      save("name" to NAME, phones = listOf(null to ONE, null to TWO), emails = listOf(null to MAIL))
    assertEquals("saved", made.state)
    assertEquals(listOf(NAME, ONE, TWO, MAIL), held(made.key))

    // A new name is taken apart, and may give the contact another key.
    val named = save("key" to made.key, "name" to "Dr. Crm Changed Yyy")
    assertEquals("saved", named.state)
    assertEquals(listOf("Dr. Crm Changed Yyy", ONE, TWO, MAIL), held(named.key))
    // The page may still have the old one.
    assertEquals(held(named.key), held(made.key))

    val changed =
      save(
        "key" to named.key,
        phones = listOf("(202) 555-0143" to THREE, null to FOUR),
        emails = listOf(MAIL.uppercase() to null),
      )
    assertEquals("saved", changed.state)
    assertEquals(listOf("Dr. Crm Changed Yyy", THREE, FOUR, TWO), held(changed.key))

    assertEquals("saved", delete(changed.key))
    assertNull(held(changed.key))
    assertEquals("gone", delete(changed.key))
    assertEquals(before, contacts() to raws())
  }

  @Test
  fun anotherAppsContactGetsARawContactOfOurs() {
    accounts()
    val key = keyOf(planted(chat, "Chat Name", ONE))
    val before = contacts() to raws()
    val changed = save("key" to key, "name" to "My Name", phones = listOf(null to TWO))
    assertEquals("saved", changed.state)
    assertEquals(listOf("My Name", ONE, TWO), held(changed.key))
    assertEquals(before.first to before.second + 1, contacts() to raws())

    // The other app's own line stays, and nothing else is written.
    assertEquals(
      "failed",
      save("key" to changed.key, "name" to "Third", phones = listOf(ONE to THREE)).state,
    )
    assertEquals(listOf("My Name", ONE, TWO), held(changed.key))
  }

  @Test
  fun theNewNameLeadsOverAnotherApps() {
    accounts()
    val ours = planted(cloud, "One Name", ONE)
    val theirs = planted(chat, "Other Name", ONE)
    resolver.update(
      AggregationExceptions.CONTENT_URI,
      ContentValues().apply {
        put(AggregationExceptions.TYPE, AggregationExceptions.TYPE_KEEP_TOGETHER)
        put(AggregationExceptions.RAW_CONTACT_ID1, ours)
        put(AggregationExceptions.RAW_CONTACT_ID2, theirs)
      },
      null,
      null,
    )
    assertEquals(keyOf(ours), keyOf(theirs))
    val changed = save("key" to keyOf(ours), "name" to "New Name", emails = listOf(null to MAIL))
    assertEquals("saved", changed.state)
    assertEquals(listOf("New Name", ONE, ONE, MAIL), held(changed.key))
  }

  @Test
  fun aNewContactGoesToTheChosenAccount() {
    accounts()
    // Hidden from apps: the phone's own contacts app sets it.
    val chosen =
      Class.forName(
        "android.provider.ContactsContract\$RawContacts\$DefaultAccount\$DefaultAccountAndState"
      )
    RawContacts.DefaultAccount::class
      .java
      .getMethod("setDefaultAccountForNewContacts", ContentResolver::class.java, chosen)
      .invoke(null, resolver, chosen.getMethod("ofCloud", Account::class.java).invoke(null, cloud))
    val made = save("name" to NAME)
    assertEquals("saved", made.state)
    assertEquals(
      1,
      count(RawContacts.CONTENT_URI, "account_type = '${cloud.type}' AND deleted = 0"),
    )
    assertEquals("saved", delete(made.key))
  }

  private class Answer(val state: String, val key: String)

  private fun save(
    vararg texts: Pair<String, String>,
    phones: List<Pair<String?, String?>> = emptyList(),
    emails: List<Pair<String?, String?>> = emptyList(),
  ): Answer {
    fun swaps(lines: List<Pair<String?, String?>>) =
      JSONArray(lines.map { (from, to) -> JSONObject().putOpt("from", from).putOpt("to", to) })
    val change = JSONObject(texts.toMap()).put("phones", swaps(phones)).put("emails", swaps(emails))
    writer.save("save", change.toString())
    return answer("save")
  }

  private fun delete(key: String): String {
    writer.delete("delete", key)
    return answer("delete").state
  }

  /** The writer works on a thread of its own, and answers on the main one. */
  private fun answer(id: String): Answer {
    val end = System.nanoTime() + TimeUnit.MINUTES.toNanos(1)
    while (System.nanoTime() < end) {
      shadowOf(Looper.getMainLooper()).idle()
      answers.remove(id)?.let {
        return Answer(it.getString("state"), it.getString("key"))
      }
      Thread.sleep(10)
    }
    error("no answer to $id")
  }

  /**
   * The contact's name, its numbers and then its addresses, each in order; null when it is gone.
   */
  private fun held(key: String): List<String>? {
    val uri = Uri.withAppendedPath(Contacts.CONTENT_LOOKUP_URI, key)
    val (id, name) =
      rows(uri, null, Contacts._ID, Contacts.DISPLAY_NAME).singleOrNull() ?: return null
    // With the id, or the provider makes one of equal lines.
    fun lines(type: String) =
      rows(Data.CONTENT_URI, "contact_id = $id AND mimetype = '$type'", Data.DATA1, Data._ID)
        .map { it.first() }
        .sorted()
    return listOf(name) + lines(Phone.CONTENT_ITEM_TYPE) + lines(Email.CONTENT_ITEM_TYPE)
  }

  private fun rows(uri: Uri, where: String?, vararg columns: String): List<List<String>> =
    resolver.query(uri, columns, where, null, null)!!.use { row ->
      buildList { while (row.moveToNext()) add(columns.indices.map(row::getString)) }
    }

  private fun count(uri: Uri, where: String?) = rows(uri, where, "_id").size

  private fun contacts() = count(Contacts.CONTENT_URI, null)

  private fun raws() = count(RawContacts.CONTENT_URI, "deleted = 0")

  private fun keyOf(raw: Long): String {
    val uri = ContentUris.withAppendedId(RawContacts.CONTENT_URI, raw)
    return RawContacts.getContactLookupUri(resolver, uri)!!.pathSegments[2]
  }

  /** A contact as another app or a cloud account puts it there. */
  private fun planted(account: Account, name: String, phone: String): Long {
    fun line(type: String, value: String) =
      ContentProviderOperation.newInsert(Data.CONTENT_URI)
        .withValueBackReference(Data.RAW_CONTACT_ID, 0)
        .withValue(Data.MIMETYPE, type)
        .withValue(Data.DATA1, value)
    val asAdapter =
      RawContacts.CONTENT_URI.buildUpon()
        .appendQueryParameter(ContactsContract.CALLER_IS_SYNCADAPTER, "true")
        .build()
    val made =
      resolver.applyBatch(
        ContactsContract.AUTHORITY,
        arrayListOf(
          ContentProviderOperation.newInsert(asAdapter)
            .withValue(RawContacts.ACCOUNT_TYPE, account.type)
            .withValue(RawContacts.ACCOUNT_NAME, account.name)
            .build(),
          line(StructuredName.CONTENT_ITEM_TYPE, name).build(),
          line(Phone.CONTENT_ITEM_TYPE, phone).withValue(Phone.TYPE, Phone.TYPE_MOBILE).build(),
        ),
      )
    return ContentUris.parseId(made[0].uri!!)
  }

  private fun accounts() {
    val manager = shadowOf(AccountManager.get(activity))
    manager.addAccount(cloud)
    manager.addAccount(chat)
  }

  /** What the system says of the accounts' apps: Robolectric has no such service. */
  private fun syncAdapters() {
    val types =
      arrayOf(
        SyncAdapterType(cloud.type, ContactsContract.AUTHORITY, true, true),
        // A messenger's: it writes its own contacts and takes no changes.
        SyncAdapterType(chat.type, ContactsContract.AUTHORITY, true, false),
      )
    ShadowContentResolver.setSyncAdapterTypes(types)
    val service = Class.forName("android.content.IContentService")
    val said =
      Proxy.newProxyInstance(service.classLoader, arrayOf(service)) { _, asked, given ->
        when {
          asked.name.startsWith("getSyncAdapterTypes") -> types
          asked.name.startsWith("getIsSyncable") ->
            if (types.any { it.accountType == (given[0] as Account?)?.type }) 1 else 0
          asked.returnType == Int::class.java -> 0
          asked.returnType == Long::class.java -> 0L
          asked.returnType == Boolean::class.java -> false
          else -> null
        }
      }
    ContentResolver::class
      .java
      .getDeclaredField("sContentService")
      .apply { isAccessible = true }
      .set(null, said)
  }

  private companion object {
    const val NAME = "Crm Test Zzz"
    // From the range kept for made-up numbers.
    const val ONE = "+1 202 555 0143"
    const val TWO = "+1 202 555 0146"
    const val THREE = "+1 202 555 0144"
    const val FOUR = "+1 202 555 0145"
    const val MAIL = "zzz@example.org"
  }
}
