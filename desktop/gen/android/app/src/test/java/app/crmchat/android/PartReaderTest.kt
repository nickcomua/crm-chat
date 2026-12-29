package app.crmchat.android

import java.io.ByteArrayInputStream
import java.io.IOException
import java.io.InputStream
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class PartReaderTest {
  /** All that comes, as text; "!" at the end when it failed. */
  private fun all(reader: PartReader): List<String> {
    val got = mutableListOf<String>()
    repeat(1000) {
      when (val next = reader.next(50)) {
        is PartReader.Next.Part -> got += String(next.bytes)
        PartReader.Next.Coming -> Unit
        PartReader.Next.End -> return got
        PartReader.Next.Failed -> return got + "!"
      }
    }
    throw AssertionError("no end")
  }

  @Test
  fun partsAreWholeThoughTheStreamGivesLittle() {
    val slow = object : ByteArrayInputStream("abcdefgh".toByteArray()) {
      override fun read(b: ByteArray, off: Int, len: Int): Int = super.read(b, off, minOf(len, 2))
    }
    assertEquals(listOf("abc", "def", "gh"), all(PartReader(3) { slow }.start()))
  }

  @Test
  fun anEmptyFileEndsAtOnce() {
    assertEquals(emptyList<String>(), all(PartReader(3) { ByteArrayInputStream(ByteArray(0)) }.start()))
  }

  @Test
  fun whatBreaksOffSaysSo() {
    val broken = object : InputStream() {
      private var given = 0
      override fun read(): Int = if (given++ < 3) 'a'.code else throw IOException("offline")
      override fun read(b: ByteArray, off: Int, len: Int): Int {
        b[off] = read().toByte()
        return 1
      }
    }
    assertEquals(listOf("aaa", "!"), all(PartReader(3) { broken }.start()))
    assertEquals(listOf("!"), all(PartReader(3) { null }.start()))
    assertEquals(listOf("!"), all(PartReader(3) { throw SecurityException("gone") }.start()))
  }

  @Test(timeout = 10_000)
  fun aHangingFileHoldsNobodyUpAndIsLetGo() {
    val closed = CountDownLatch(1)
    val hanging = object : InputStream() {
      override fun read(): Int {
        closed.await()
        throw IOException("closed")
      }
      override fun read(b: ByteArray, off: Int, len: Int): Int = read()
      override fun close() = closed.countDown()
    }
    val reader = PartReader(3) { hanging }.start()
    assertEquals(PartReader.Next.Coming, reader.next(100))
    reader.close()
    assertTrue(closed.await(5, TimeUnit.SECONDS))
  }
}
