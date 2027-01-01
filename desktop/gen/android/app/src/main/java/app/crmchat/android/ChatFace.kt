package app.crmchat.android

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.BitmapShader
import android.graphics.Canvas
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.Shader
import android.graphics.Typeface
import java.util.Locale

/**
 * A chat's or a person's round picture where the page draws none: their
 * photo, or the first letter of their name on the colour the chat list has
 * for it (`avatar` in web/src/mediaView.ts).
 */
object ChatFace {
  const val SIZE = 192

  // --tg-tint-person and --tg-tint-group in web/src/styles.css.
  const val PERSON = 0xFF5288C1.toInt()
  const val GROUP = 0xFF3E9E6A.toInt()

  // An adaptive icon's middle, which every phone shows, is two thirds of it.
  private const val ICON = SIZE * 3 / 2
  private const val EDGE = ICON / 6

  fun of(photo: String?, name: String, isGroup: Boolean): Bitmap =
    photo?.let(::round) ?: letter(name, isGroup)

  /** The photo in a file, round; none if it is no picture. */
  fun round(path: String): Bitmap? {
    val about = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeFile(path, about)
    val side = minOf(about.outWidth, about.outHeight)
    if (side <= 0) {
      return null
    }
    val options = BitmapFactory.Options().apply {
      inSampleSize = Integer.highestOneBit(maxOf(1, side / SIZE))
    }
    val photo = BitmapFactory.decodeFile(path, options) ?: return null
    val scale = SIZE / minOf(photo.width, photo.height).toFloat()
    val middle = Matrix().apply {
      setScale(scale, scale)
      postTranslate((SIZE - photo.width * scale) / 2, (SIZE - photo.height * scale) / 2)
    }
    return circle(
      Paint(Paint.FILTER_BITMAP_FLAG or Paint.ANTI_ALIAS_FLAG).apply {
        shader = BitmapShader(photo, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP)
          .apply { setLocalMatrix(middle) }
      },
    )
  }

  fun letter(name: String, isGroup: Boolean): Bitmap {
    val face = circle(Paint(Paint.ANTI_ALIAS_FLAG).apply { color = if (isGroup) GROUP else PERSON })
    val pen = Paint(Paint.ANTI_ALIAS_FLAG).apply {
      color = -1
      textAlign = Paint.Align.CENTER
      textSize = SIZE * 0.42f
      typeface = Typeface.create(Typeface.DEFAULT, Typeface.BOLD)
    }
    val middle = SIZE / 2f
    Canvas(face).drawText(mark(name), middle, middle - (pen.ascent() + pen.descent()) / 2, pen)
    return face
  }

  /** The first letter, or sign, of a name. */
  fun mark(name: String): String {
    val said = name.trim()
    return if (said.isEmpty()) "" else said.substring(0, said.offsetByCodePoints(0, 1)).uppercase(Locale.ROOT)
  }

  /** The picture in the middle, and behind it itself again, larger: what a
   *  phone with another shape of icons shows of the edge. */
  fun adaptive(face: Bitmap): Bitmap {
    val icon = Bitmap.createBitmap(ICON, ICON, Bitmap.Config.ARGB_8888)
    val paint = Paint(Paint.FILTER_BITMAP_FLAG or Paint.ANTI_ALIAS_FLAG)
    Canvas(icon).apply {
      drawBitmap(face, null, Rect(-EDGE, -EDGE, ICON + EDGE, ICON + EDGE), paint)
      drawBitmap(face, null, Rect(EDGE, EDGE, ICON - EDGE, ICON - EDGE), paint)
    }
    return icon
  }

  private fun circle(paint: Paint): Bitmap {
    val face = Bitmap.createBitmap(SIZE, SIZE, Bitmap.Config.ARGB_8888)
    Canvas(face).drawCircle(SIZE / 2f, SIZE / 2f, SIZE / 2f, paint)
    return face
  }
}
