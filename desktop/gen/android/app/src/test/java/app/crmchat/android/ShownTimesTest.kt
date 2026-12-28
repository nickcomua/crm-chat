package app.crmchat.android

import org.junit.Assert.assertEquals
import org.junit.Test

class ShownTimesTest {
  /** The decoder's order: what goes in (`+3`, a key frame `*0`) and what comes out (`-3`). */
  private fun shown(steps: String): List<Long> {
    val times = ShownTimes()
    return steps.split(" ").mapNotNull { step ->
      val time = step.drop(1).toLong()
      when (step[0]) {
        '-' -> times.shown(time)
        else -> null.also { times.given(time, key = step[0] == '*') }
      }
    }
  }

  @Test
  fun withoutBFramesNothingChanges() {
    assertEquals(listOf(0L, 1L, 2L, 3L), shown("*0 -0 +1 -1 +2 +3 -2 -3"))
  }

  @Test
  fun bFramesTakeTheirPlaceBeforeTheFrameTheyNeed() {
    // Shown I B B B P, twice; the middle B is needed by the other two.
    assertEquals(
      (0L..8L).toList(),
      shown("*0 -0 +1 +2 +3 -3 -2 +4 -4 -1 +5 +6 +7 -7 -6 +8 -8 -5"),
    )
  }

  @Test
  fun bFramesShownBeforeALaterKeyFrame() {
    assertEquals((0L..4L).toList(), shown("*0 -0 +1 -1 *2 +3 -3 +4 -4 -2"))
  }

  @Test
  fun aSkippedPictureDelaysNothingAfterTheNextKeyFrame() {
    assertEquals(listOf(0L, 1L, 3L, 4L), shown("*0 -0 +1 +2 -2 *3 -3 +4 -4"))
  }
}
