package app.crmchat.android

import android.content.Context
import java.io.File

/**
 * What the Android side itself says, in the language the person chose for the
 * app (docs/plans/languages.md). The page's choice is kept by
 * desktop/src/language.rs in a file that is here without the page too: a push
 * may start the app without one. What is missing is said in English.
 * The page says the same things in the same words (web/src/languages).
 */
object Words {
  private val UKRAINIAN = mapOf(
    "New message" to "Нове повідомлення",
    "Messages" to "Повідомлення",
    "Reminders" to "Нагадування",
    "Reminder" to "Нагадування",
    "Connected in the background" to "З’єднання у фоні",
    "Checking for messages" to "Перевірка повідомлень",
    "You" to "Ви",
    "Reply" to "Відповісти",
    "Message" to "Повідомлення",
    "Mark read" to "Позначити прочитаним",
    "Could not send your reply" to "Не вдалося надіслати відповідь",
    "Connected to WhatsApp" to "З’єднано з WhatsApp",
    "Connected to Messenger" to "З’єднано з Messenger",
    "Connected to WhatsApp and Messenger" to "З’єднано з WhatsApp і Messenger",
    "To show new messages at once" to "Щоб одразу показувати нові повідомлення",
    "Sharing your live location" to "Транслюється ваша геопозиція",
    "Until its time ends, or you stop it" to "Доки не мине час або ви не зупините",
    "Stop sharing" to "Припинити трансляцію",
    "Live location" to "Геопозиція наживо",
    "Playback" to "Відтворення",
    "Previous" to "Попереднє",
    "Pause" to "Призупинити",
    "Play" to "Відтворити",
    "Next" to "Далі",
    "Cancel" to "Скасувати",
    "No notifications yet" to "Сповіщень поки що немає",
    "New messages show as notifications through a UnifiedPush app, such as " +
      "Sunup. Install one, then open this app again." to
      "Нові повідомлення надходять як сповіщення через програму UnifiedPush, наприклад Sunup. Установіть її та знову відкрийте цю програму.",
    "Chat" to "Чат",
    "The app is not on screen." to "Програми немає на екрані.",
    "Update Android System WebView (or Chrome) in the Play Store to log in here." to
      "Щоб увійти тут, оновіть Android System WebView (або Chrome) у Play Store.",
    "{} cannot be opened here" to "{} тут не відкривається",
    "That page cannot be opened here" to "Ця сторінка тут не відкривається",
  )

  /** `english` in the app's language. */
  fun say(context: Context, english: String): String =
    if (language(context) == "uk") UKRAINIAN[english] ?: english else english

  /** As desktop/src/language.rs keeps it. */
  private fun language(context: Context): String =
    try {
      File(context.applicationInfo.dataDir, "language").readText().trim()
    } catch (error: Exception) {
      "en"
    }
}
