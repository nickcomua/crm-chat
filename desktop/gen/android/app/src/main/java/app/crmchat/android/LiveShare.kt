package app.crmchat.android

/** The live locations' calls into the networks' clients (desktop/src/live_share.rs). */
object LiveShare {
  init {
    System.loadLibrary("crm_chat_desktop_lib")
  }

  /**
   * Moves every live location `account` of `network` shares. Answers with
   * when the last of them ends, in Unix seconds: 0 when it shares none any
   * more, -1 when the client could not say.
   */
  @JvmStatic external fun move(
    dataDir: String,
    network: String,
    account: String,
    latitude: Double,
    longitude: Double,
    accuracy: Int,
    heading: Int,
  ): Long

  /** The same without moving them. */
  @JvmStatic external fun until(dataDir: String, network: String, account: String): Long

  /** Stops them all; "" when it worked, else the error. */
  @JvmStatic external fun stop(dataDir: String, network: String, account: String): String
}
