package app.crmchat.android

import android.app.Notification
import android.app.NotificationManager
import android.app.Person
import android.content.Context
import android.content.Intent
import android.content.pm.ShortcutInfo
import android.content.pm.ShortcutManager
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.drawable.BitmapDrawable
import android.graphics.drawable.Icon
import java.io.File
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** A notification's pictures (NoticeFaces.kt), with Android's own classes. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [37])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class NoticeFacesTest {
  private lateinit var context: Context
  private lateinit var shortcuts: ShortcutManager
  private val open = Intent("open")

  @Before
  fun start() {
    context = RuntimeEnvironment.getApplication()
    shortcuts = context.getSystemService(ShortcutManager::class.java)
  }

  /** A photo of one colour, as a file. */
  private fun photo(color: Int): String {
    val file = File.createTempFile("face", ".png", context.cacheDir)
    val bitmap = Bitmap.createBitmap(300, 200, Bitmap.Config.ARGB_8888)
    bitmap.eraseColor(color)
    file.outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
    return file.path
  }

  private fun notice(sender: String, who: String = "", face: String? = null) =
    JSONObject().put("sender", sender).put("who", who).put("face", face)

  private fun group(isGroup: Boolean, face: String?, vararg notices: JSONObject) =
    JSONObject()
      .put("title", if (isGroup) "Garden" else "Ann")
      .put("chatId", "tg:+15550001111")
      .put("isGroup", isGroup)
      .put("face", face)
      .put("notices", JSONArray(notices.toList()))

  /** The notification as Notices.kt makes it, before its pictures. */
  private fun plain(group: JSONObject): Notification {
    val isGroup = group.getBoolean("isGroup")
    val style = Notification.MessagingStyle(Person.Builder().setName("You").build())
      .setGroupConversation(isGroup)
    if (isGroup) {
      style.setConversationTitle(group.getString("title"))
    }
    val notices = group.getJSONArray("notices")
    for (index in 0 until notices.length()) {
      val one = notices.getJSONObject(index)
      val who = Person.Builder().setName(one.getString("sender"))
        .setKey(NoticeFaces.keyOf(context, one.getString("who")))
      style.addMessage("hello $index", 1000L + index, who.build())
    }
    return Notification.Builder(context, "messages")
      .setSmallIcon(android.R.drawable.ic_dialog_email)
      .setContentTitle(group.getString("title"))
      .setStyle(style)
      .build()
  }

  private fun middle(icon: Icon?): Int {
    val bitmap = (icon!!.loadDrawable(context) as BitmapDrawable).bitmap
    // Beside the letter, which is in the middle.
    return bitmap.getPixel(bitmap.width / 2, bitmap.height / 8)
  }

  @Suppress("DEPRECATION")
  private fun said(notification: Notification) =
    Notification.MessagingStyle.Message.getMessagesFromBundleArray(
      notification.extras.getParcelableArray(Notification.EXTRA_MESSAGES),
    )

  private fun shared(id: String, rank: Int) =
    ShortcutInfo.Builder(context, id).setShortLabel(id).setLongLived(true).setRank(rank)
      .setCategories(setOf("chat"))
      .setIntent(open)
      .build()

  @Test
  fun aPersonsPhotoIsOnTheNotificationAndItsConversation() {
    val group = group(false, photo(Color.RED), notice("Ann"))
    val shown = NoticeFaces.on(context, plain(group), group, null, open)
    assertEquals(Color.RED, middle(shown.getLargeIcon()))
    assertEquals(Color.RED, middle(said(shown).single().senderPerson?.icon))
    assertEquals("hello 0", said(shown).single().text)
    // Android draws the shortcut's picture in place of the app's icon.
    val conversation = shortcuts.dynamicShortcuts.single()
    assertEquals(conversation.id, shown.shortcutId)
    assertTrue(conversation.isLongLived)
    assertEquals("Ann", conversation.shortLabel)
    assertFalse("other apps see it", conversation.id.contains("555"))
    assertEquals(0, shown.flags and Notification.FLAG_ONLY_ALERT_ONCE)
  }

  @Test
  fun withoutAPhotoThereIsTheLetterOnTheChatListsColour() {
    val one = group(false, null, notice("Ann"))
    assertEquals(ChatFace.PERSON, middle(NoticeFaces.on(context, plain(one), one, null, open).getLargeIcon()))
    val broken = File.createTempFile("face", ".png", context.cacheDir).apply { writeText("no picture") }
    val many = group(true, broken.path, notice("Bob", "b"))
    val shown = NoticeFaces.on(context, plain(many), many, null, open)
    assertEquals(ChatFace.GROUP, middle(shown.getLargeIcon()))
    assertEquals(ChatFace.PERSON, middle(said(shown).single().senderPerson?.icon))
    assertNotNull(shown.shortcutId)
    assertEquals("A", ChatFace.mark(" ann lee"))
    assertEquals("Ї", ChatFace.mark("їжак"))
    assertEquals("😀", ChatFace.mark("😀 Bob"))
    assertEquals("", ChatFace.mark(" "))
  }

  @Test
  fun inAGroupEachWriterHasTheirOwn() {
    val group = group(
      true,
      photo(Color.RED),
      notice("Bob", "b", photo(Color.GREEN)),
      // Two may have the same name.
      notice("Bob", "c", photo(Color.BLUE)),
      notice("Dan", "d"),
    )
    val shown = NoticeFaces.on(context, plain(group), group, null, open)
    assertEquals(Color.RED, middle(shown.getLargeIcon()))
    assertEquals(
      listOf(Color.GREEN, Color.BLUE, ChatFace.PERSON),
      said(shown).map { middle(it.senderPerson?.icon) },
    )
    assertEquals("Garden", shown.extras.getCharSequence(Notification.EXTRA_CONVERSATION_TITLE))
    assertTrue(shown.extras.getBoolean(Notification.EXTRA_IS_GROUP_CONVERSATION))
  }

  @Test
  fun aPhotoThatComesLaterChangesTheLooksAlone() {
    val before = group(true, null, notice("Bob", "b"), notice("Dan", "d", photo(Color.BLUE)))
    val first = NoticeFaces.on(context, plain(before), before, null, open)
    // Only what came with this answer: Dan's was there.
    val after = group(true, photo(Color.RED), notice("Bob", "b", photo(Color.GREEN)))
    val then = NoticeFaces.on(context, first, after, null, open, again = true)
    assertNotEquals(0, then.flags and Notification.FLAG_ONLY_ALERT_ONCE)
    assertEquals(Color.RED, middle(then.getLargeIcon()))
    assertEquals(listOf(Color.GREEN, Color.BLUE), said(then).map { middle(it.senderPerson?.icon) })
    assertEquals(said(first).map { it.text to it.timestamp }, said(then).map { it.text to it.timestamp })
    assertEquals(first.shortcutId, then.shortcutId)
  }

  @Test
  fun whatIsKnownOfTheNotificationStays() {
    val group = group(false, null, notice("Ann"))
    val plain = plain(group)
    plain.extras.putString("chat", "tg:1")
    plain.extras.putLong("newest", 7)
    val first = NoticeFaces.on(context, plain, group, null, open)
    val then = NoticeFaces.on(context, first, group, null, open, again = true)
    for (shown in listOf(first, then)) {
      assertEquals("tg:1", shown.extras.getString("chat"))
      assertEquals(7, shown.extras.getLong("newest"))
    }
  }

  @Test
  fun aNotificationTakenAwayMeanwhileStaysAway() {
    val manager = context.getSystemService(NotificationManager::class.java)
    val group = group(false, null, notice("Ann"))
    val plain = plain(group)
    fun up() = manager.activeNotifications.map { it.tag to it.id }
    val change = { meanwhile: () -> Unit ->
      NoticePosts.change(context, "tg", 1) { meanwhile(); plain }
    }
    assertFalse("nothing is up", change {})
    NoticePosts.show(context, "tg", 1, plain)
    assertTrue(change {})
    assertFalse("the person swiped it", change { manager.cancel("tg", 1) })
    assertEquals(emptyList<Any>(), up())
    NoticePosts.show(context, "tg", 1, plain)
    assertFalse("it was read", change { NoticePosts.cancel(context, "tg", 1) })
    assertEquals(emptyList<Any>(), up())
    // Android still says that it is up for a moment.
    manager.notify("tg", 1, plain)
    assertFalse(change {})
    // A new message brings it back.
    NoticePosts.show(context, "tg", 1, plain)
    assertTrue(change {})
  }

  @Test
  fun theShareSheetsChatsStay() {
    val most = shortcuts.maxShortcutCountPerActivity
    val sheet = (0 until most).map { shared("sheet-$it", it) }
    shortcuts.dynamicShortcuts = sheet.dropLast(1)
    val group = group(false, photo(Color.RED), notice("Ann"))
    fun ids() = shortcuts.dynamicShortcuts.map { it.id }.toSet()

    // One more goes in for the moment of posting, and leaves.
    val shown = NoticeFaces.on(context, plain(group), group, null, open)
    assertTrue(shown.shortcutId in ids())
    NoticeFaces.posted(context, group, null)
    assertEquals(sheet.dropLast(1).map { it.id }.toSet(), ids())

    // Full: none is pushed out, and the photo is there all the same.
    shortcuts.dynamicShortcuts = sheet
    val full = NoticeFaces.on(context, plain(group), group, null, open)
    assertNull(full.shortcutId)
    assertEquals(Color.RED, middle(full.getLargeIcon()))
    assertEquals(sheet.map { it.id }.toSet(), ids())

    // A chat of the sheet is named by its own place there, which it keeps.
    val known = NoticeFaces.on(context, plain(group), group, "sheet-2", open)
    NoticeFaces.posted(context, group, "sheet-2")
    assertEquals("sheet-2", known.shortcutId)
    assertEquals(sheet.map { it.id }.toSet(), ids())
    val own = shortcuts.dynamicShortcuts.single { it.id == "sheet-2" }
    assertEquals(setOf("chat"), own.categories)
    assertEquals("sheet-2", own.shortLabel)
  }

  @Test
  fun aLockedAppLeavesNoNamesWithAndroid() {
    shortcuts.dynamicShortcuts = listOf(shared("sheet-0", 0))
    val group = group(false, null, notice("Ann"))
    NoticeFaces.on(context, plain(group), group, null, open)
    NoticeFaces.forget(context, setOf("sheet-0"))
    assertEquals(listOf("sheet-0"), shortcuts.dynamicShortcuts.map { it.id })
  }

  @Test
  fun aChatIsKnownByTheSameWordThatSaysNothing() {
    val id = ChatIds.of(context, "tg:+15550001111")
    assertEquals(id, ChatIds.of(context, "tg:+15550001111"))
    assertNotEquals(id, ChatIds.of(context, "tg:+15550002222"))
    assertTrue(id.matches(Regex("[0-9a-f]{32}")))
  }
}
