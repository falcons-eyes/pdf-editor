package com.falconoon.sealworks.scan

import java.nio.ByteBuffer

/**
 * Finding the paper in a photo and flattening it: sw-ocr's rectify through libsw_ocr_jni.so (rust/crates/sw-ocr-jni,
 * docs/superpowers/specs/2026-12-16-scan-camera-design.md). Input is a JPEG or PNG; EXIF orientation is applied first,
 * so sizes and corners are in the upright photo. Errors are RuntimeExceptions whose message starts with "failed: ".
 * A library that didn't load is kept in [loadError], never thrown at class load.
 */
object ScanNative {
    val loadError: Throwable? = try { System.loadLibrary("sw_ocr_jni"); null } catch (e: Throwable) { e }
    val available: Boolean get() = loadError == null

    /** `{"width":W,"height":H,"quad":[[x,y]×4]|null}` (corners clockwise from the top-left, upright pixels) */
    @JvmStatic external fun nativeFindPaper(img: ByteArray): String

    /** the quad (x0, y0, … x3, y3) warped flat, long side at most [maxSide], as a JPEG; [clean] gives the document look */
    @JvmStatic external fun nativeFlatten(img: ByteArray, quad: FloatArray, clean: Boolean, maxSide: Int): ByteArray

    /** [nativeFlatten] with a look (0 original, 1 colour, 2 grey, 3 black and white), [bright] and [contrast] each -50..50 */
    @JvmStatic external fun nativeFlattenLook(img: ByteArray, quad: FloatArray, look: Int, bright: Int, contrast: Int, maxSide: Int): ByteArray

    /**
     * One camera preview frame (an open YUV_420_888 Image's planes, direct buffers at position 0), [turns] quarter turns
     * clockwise from upright: `[light]` when no paper is seen, else `[light, x0, y0 … x3, y3]`. light is the mean
     * brightness 0..1; the corners are in shares 0..1 of the upright frame, clockwise from the top-left. Tens of
     * milliseconds: call it on a thread of its own, with the Image kept open until it returns.
     */
    @JvmStatic external fun nativeSee(y: ByteBuffer, u: ByteBuffer, v: ByteBuffer, w: Int, h: Int, yStride: Int, uvStride: Int, uvStep: Int, turns: Int): FloatArray

    /** the flattened pages' long side, everywhere (as the page's pictureOf) */
    const val MAX_SIDE = 2400
}
