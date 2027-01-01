package app.crmchat.android

import java.util.PriorityQueue

/**
 * When each picture is to be shown, for a file that does not say. An AVI has
 * its pictures in the order they are decoded, and Media3 gives them rising
 * times in that order. With B-frames a decoder hands them out in another one,
 * the order they are shown in, so their times jump back and forth and Media3
 * drops each one that seems late: half the video. The order is right and the
 * times are a complete set, so each picture takes the earliest one left.
 */
class ShownTimes {
  private val left = PriorityQueue<Long>()
  private val keys = HashSet<Long>()

  /** A picture goes into the decoder. */
  fun given(time: Long, key: Boolean) {
    left.add(time)
    if (key) {
      keys.add(time)
    }
  }

  /** The picture given with `time` comes out: when to show it. */
  fun shown(time: Long): Long {
    // Nothing given before a key frame comes after it: times still left from
    // then are of pictures the decoder skipped.
    if (keys.remove(time)) {
      while (left.isNotEmpty() && left.peek()!! < time) {
        left.poll()
      }
    }
    return left.poll() ?: time
  }
}
