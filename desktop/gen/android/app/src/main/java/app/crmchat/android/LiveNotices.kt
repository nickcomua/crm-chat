package app.crmchat.android

import android.content.Context
import android.os.PowerManager
import android.util.Log
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import org.json.JSONObject

/**
 * While the app's process lives and the app is not on screen, a message that
 * comes over an account's own connection makes its notification here, on every
 * network, without a push. The same message may come as a push as well, before
 * or after: [Notices] shows and sounds for it once.
 *
 * Android stops a process that has nothing to do about a minute after the app
 * is left. What keeps it alive longer is [StayConnected]; otherwise pushes
 * wake it.
 */
object LiveNotices {
  /** How long one wait lasts. Telegram, opened meanwhile, is heard from the next on. */
  private const val WAIT_SECONDS = 60
  private const val SETTLE_MS = 300L
  private const val AWAKE_MS = 20_000L

  private var started = false

  /** Looks at one network do not wait for another's. */
  private val workers = HashMap<String, ExecutorService>()

  /** The app is on screen: the page shows the messages itself. */
  @Volatile var onScreen = false

  /** Listens from now on, once in a process. */
  @Synchronized
  fun start(context: Context) {
    if (started) {
      return
    }
    started = true
    val app = context.applicationContext
    Thread({ listen(app) }, "crm-chat-live").apply { isDaemon = true }.start()
  }

  private fun listen(context: Context) {
    val data = context.applicationInfo.dataDir
    var seen = TelegramPush.heard(data, "{}", 0)
    while (true) {
      val now = TelegramPush.heard(data, seen, WAIT_SECONDS)
      if (now == seen) {
        continue
      }
      // A message is several events: take them together, and stay awake
      // until its notification is up.
      val lock = context.getSystemService(PowerManager::class.java)
        ?.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "crm-chat:live")
      lock?.acquire(AWAKE_MS)
      Thread.sleep(SETTLE_MS)
      // Read before the look: what comes during it is looked at again.
      val before = counts(seen)
      seen = TelegramPush.heard(data, "{}", 0)
      val news = counts(seen).filter { (network, count) -> before[network] != count }.keys
      val left = java.util.concurrent.atomic.AtomicInteger(news.size)
      for (network in news) {
        worker(network).execute {
          try {
            look(context, network)
          } catch (error: Exception) {
            Log.e(Pushes.LOG_TAG, "crm-chat: $network not looked at: ${error.javaClass.simpleName}")
          } finally {
            if (left.decrementAndGet() == 0 && lock?.isHeld == true) {
              lock.release()
            }
          }
        }
      }
    }
  }

  private fun counts(heard: String): Map<String, Long> = try {
    JSONObject(heard).let { json -> json.keys().asSequence().associateWith { json.optLong(it) } }
  } catch (error: Exception) {
    emptyMap()
  }

  @Synchronized
  private fun worker(network: String): ExecutorService =
    workers.getOrPut(network) { Executors.newSingleThreadExecutor() }

  private fun look(context: Context, network: String) {
    if (network == Pushes.TELEGRAM) {
      // TDLib makes the notifications itself; on screen they wait, and
      // those still unread show once the app is left (PushWork.refresh).
      if (!onScreen) {
        Notices.turn(network) { Notices.show(context, TelegramPush.notices(context.applicationInfo.dataDir), network) }
      }
      return
    }
    for (name in Pushes.folders(context, network)) {
      look(context, name, catchUp = false)
    }
  }

  /**
   * Shows the account's chats with a message since the person last had them,
   * on screen or as notifications, and takes down those read meanwhile.
   * `catchUp` opens the account first and waits for it to connect; without,
   * one that is not open is left alone.
   */
  fun look(context: Context, name: String, catchUp: Boolean) {
    val (network, account) = Pushes.instance(name)
    if (Pushes.isSilent(context, account)) {
      return
    }
    Notices.turn(network) {
      val since = Notified.since(context, name, LATE_S)
      if (since == 0L) {
        // Never on screen since this came with an update: from now on.
        Notified.left(context)
        return@turn
      }
      val there = onScreen
      val answer = TelegramPush.unread(context.applicationInfo.dataDir, network, account, since, catchUp, there)
      val json = try {
        JSONObject(answer)
      } catch (error: Exception) {
        JSONObject()
      }
      val unread = json.optJSONArray("unread")
      if (unread == null) {
        // An error says nothing about what is read: leave what is up.
        if (catchUp) {
          Notices.show(context, answer, network)
        }
        return@turn
      }
      val keep = (0 until unread.length()).map { unread.optInt(it) }.toSet()
      // On screen the page shows them; only what was read comes down.
      Notices.show(context, answer, network, complete = name, keep = keep, again = false)
      if (!there) {
        Notified.until(context, name, json.optLong("newest"))
      }
    }
  }

  /** A message may come after a newer one: this much older still shows. */
  private const val LATE_S = 120L
}
