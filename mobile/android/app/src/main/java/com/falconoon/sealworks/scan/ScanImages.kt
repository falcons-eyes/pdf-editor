package com.falconoon.sealworks.scan

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.ImageDecoder
import android.graphics.Matrix
import android.media.ExifInterface
import android.os.Build
import java.io.ByteArrayOutputStream
import java.io.File

/**
 * Bitmaps for the screen only: a 12–50 MP photo is never decoded whole on the Java heap. Rust reads the full photo
 * itself (from its bytes) to find and flatten.
 */
internal object ScanImages {
    /** the long side of the photo as the screen holds it (the magnifier zooms into this copy) */
    const val SHOWN_SIDE = 2048
    /** the long side a picked picture keeps when it has to be written again as a JPEG */
    private const val PICKED_SIDE = 6000

    /** how much to subsample a [w] × [h] picture (a power of two) so its long side is at most [side] */
    fun sampleFor(w: Int, h: Int, side: Int): Int {
        var s = 1
        while (maxOf(w, h) / s > side) s *= 2
        return s
    }

    /** [f] decoded at most [side] on its long side and turned upright by its EXIF orientation; null if it isn't a picture */
    fun shown(f: File, side: Int = SHOWN_SIDE): Bitmap? {
        val o = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(f.path, o)
        if (o.outWidth <= 0 || o.outHeight <= 0) return null
        val bmp = BitmapFactory.decodeFile(f.path, BitmapFactory.Options().apply { inSampleSize = sampleFor(o.outWidth, o.outHeight, side) }) ?: return null
        val orientation = orientation(f)
        val m = Matrix()
        when (orientation) {
            ExifInterface.ORIENTATION_FLIP_HORIZONTAL -> m.setScale(-1f, 1f)
            ExifInterface.ORIENTATION_ROTATE_180 -> m.setRotate(180f)
            ExifInterface.ORIENTATION_FLIP_VERTICAL -> m.setScale(1f, -1f)
            ExifInterface.ORIENTATION_TRANSPOSE -> { m.setRotate(90f); m.postScale(-1f, 1f) }
            ExifInterface.ORIENTATION_ROTATE_90 -> m.setRotate(90f)
            ExifInterface.ORIENTATION_TRANSVERSE -> { m.setRotate(-90f); m.postScale(-1f, 1f) }
            ExifInterface.ORIENTATION_ROTATE_270 -> m.setRotate(-90f)
            else -> return bmp
        }
        return Bitmap.createBitmap(bmp, 0, 0, bmp.width, bmp.height, m, true).also { if (it !== bmp) bmp.recycle() }
    }

    private fun orientation(f: File): Int =
        try { ExifInterface(f.path).getAttributeInt(ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_NORMAL) } catch (e: Exception) { ExifInterface.ORIENTATION_NORMAL }

    /** [f]'s size once turned upright by its EXIF orientation, without decoding it; (0, 0) if it isn't a picture */
    fun uprightSize(f: File): Pair<Int, Int> {
        val o = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(f.path, o)
        if (o.outWidth <= 0 || o.outHeight <= 0) return 0 to 0
        // the values from 5 on lie on their side
        return if (orientation(f) >= ExifInterface.ORIENTATION_TRANSPOSE) o.outHeight to o.outWidth else o.outWidth to o.outHeight
    }

    /** a picture sw-ocr reads as it is (JPEG or PNG), by its first bytes */
    fun plain(head: ByteArray): Boolean =
        (head.size >= 3 && head[0] == 0xFF.toByte() && head[1] == 0xD8.toByte() && head[2] == 0xFF.toByte()) ||
            (head.size >= 4 && head[0] == 0x89.toByte() && head[1] == 'P'.code.toByte() && head[2] == 'N'.code.toByte() && head[3] == 'G'.code.toByte())

    /** [f], a picture the person picked, as one sw-ocr reads: a HEIC photo (or WebP …) is written over as a JPEG, upright. False if it isn't a picture. */
    fun makePlain(f: File): Boolean {
        val head = ByteArray(4)
        val n = f.inputStream().use { it.read(head) }
        if (n == 4 && plain(head)) return true
        val b = try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) ImageDecoder.decodeBitmap(ImageDecoder.createSource(f)) { d, info, _ ->
                d.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
                d.setTargetSampleSize(sampleFor(info.size.width, info.size.height, PICKED_SIDE))
            } else shown(f, PICKED_SIDE)
        } catch (e: java.io.IOException) { null } ?: return false
        f.writeBytes(jpeg(b, 93))
        b.recycle()
        return true
    }

    /** [b] turned [turns] quarter turns clockwise (b itself for none) */
    fun turned(b: Bitmap, turns: Int): Bitmap {
        val t = ((turns % 4) + 4) % 4
        if (t == 0) return b
        return Bitmap.createBitmap(b, 0, 0, b.width, b.height, Matrix().apply { setRotate(90f * t) }, true)
    }

    fun jpeg(b: Bitmap, quality: Int): ByteArray = ByteArrayOutputStream().also { b.compress(Bitmap.CompressFormat.JPEG, quality, it) }.toByteArray()

    /** a JPEG's size without decoding it */
    fun size(bytes: ByteArray): Pair<Int, Int> {
        val o = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, o)
        return o.outWidth to o.outHeight
    }

    /** a small copy of a photo or a page, for the pages' button and the flight to it */
    fun thumb(f: File, side: Int = 240): Bitmap? = shown(f, side)
}
