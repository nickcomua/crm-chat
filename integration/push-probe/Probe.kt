// See run.sh.
import java.io.File
import java.net.URI
import java.net.http.HttpClient
import java.net.http.WebSocket
import java.security.KeyPairGenerator
import java.security.SecureRandom
import java.security.interfaces.ECPrivateKey
import java.security.interfaces.ECPublicKey
import java.security.spec.ECGenParameterSpec
import java.util.Base64
import java.util.UUID
import java.util.concurrent.CompletionStage
import java.util.concurrent.CountDownLatch

// A Web Push receiver on Mozilla's push service (what Sunup does on the phone).
// Writes the address to OUT/address.json and each decrypted push to OUT/push-N.json.
fun main(args: Array<String>) {
  val out = File(args[0]); out.mkdirs()
  val gen = KeyPairGenerator.getInstance("EC"); gen.initialize(ECGenParameterSpec("secp256r1"))
  val pair = gen.generateKeyPair()
  val pub = pair.public as ECPublicKey
  fun fixed(b: java.math.BigInteger): ByteArray { val r = b.toByteArray(); return if (r.size == 32) r else if (r.size > 32) r.copyOfRange(r.size - 32, r.size) else ByteArray(32 - r.size) + r }
  val raw = byteArrayOf(4) + fixed(pub.w.affineX) + fixed(pub.w.affineY)
  val auth = ByteArray(16).also { SecureRandom().nextBytes(it) }
  val b64 = Base64.getUrlEncoder().withoutPadding()
  val channel = UUID.randomUUID().toString()
  var count = 0
  val done = CountDownLatch(1)
  val text = StringBuilder()
  val listener = object : WebSocket.Listener {
    override fun onOpen(ws: WebSocket) { ws.sendText("""{"messageType":"hello","use_webpush":true,"broadcasts":{}}""", true); ws.request(1) }
    override fun onText(ws: WebSocket, data: CharSequence, last: Boolean): CompletionStage<*>? {
      text.append(data)
      if (last) {
        val msg = org.json.JSONObject(text.toString()); text.setLength(0)
        when (msg.optString("messageType")) {
          "hello" -> ws.sendText("""{"messageType":"register","channelID":"$channel"}""", true)
          "register" -> {
            val a = org.json.JSONObject().put("endpoint", msg.getString("pushEndpoint")).put("p256dh", b64.encodeToString(raw)).put("auth", b64.encodeToString(auth))
            File(out, "address.json").writeText(a.toString())
            System.err.println("probe: address ready")
          }
          "notification" -> {
            val body = Base64.getUrlDecoder().decode(msg.optString("data").trimEnd('='))
            val h = msg.optJSONObject("headers") ?: org.json.JSONObject()
            val sealed = if (h.optString("encoding") == "aesgcm")
              ("aesgcm\nEncryption: " + h.optString("encryption") + "\nCrypto-Key: " + h.optString("crypto_key") + "\n").toByteArray() + body
            else body
            val t0 = System.nanoTime()
            val plain = try {
              String(if (Aesgcm.isFramed(sealed)) Aesgcm.decrypt(sealed, pair.private as ECPrivateKey, raw, auth) else Aesgcm.decrypt128(sealed, pair.private as ECPrivateKey, raw, auth))
            } catch (e: Exception) { "DECRYPT FAILED: $e" }
            count++
            File(out, "push-$count.txt").writeText("encoding=${h.optString("encoding")} at=${System.currentTimeMillis()} decrypt_ms=${(System.nanoTime()-t0)/1e6}\n$plain\n")
            System.err.println("probe: push $count (${body.size} bytes, ${h.optString("encoding")})")
            ws.sendText("""{"messageType":"ack","updates":[{"channelID":"${msg.optString("channelID")}","version":"${msg.optString("version")}","code":100}]}""", true)
          }
        }
      }
      ws.request(1); return null
    }
    override fun onClose(ws: WebSocket, code: Int, reason: String): CompletionStage<*>? { System.err.println("probe: closed $code"); done.countDown(); return null }
    override fun onError(ws: WebSocket, error: Throwable) { System.err.println("probe: error $error"); done.countDown() }
  }
  val ws = HttpClient.newHttpClient().newWebSocketBuilder().buildAsync(URI("wss://push.services.mozilla.com/"), listener).join()
  Thread { while (true) { Thread.sleep(60_000); ws.sendText("{}", true) } }.apply { isDaemon = true }.start()
  done.await()
}
