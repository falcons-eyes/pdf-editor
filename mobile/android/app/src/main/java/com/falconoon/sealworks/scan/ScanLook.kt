package com.falconoon.sealworks.scan

/** How a flattened page looks. The codes match sw-ocr's page looks (nativeFlattenLook). */
internal enum class ScanLook(val code: Int) {
    ORIGINAL(0), COLOR(1), GRAY(2), BW(3);

    companion object {
        /** The saved look wins when it is 0..3; an old save only knew 문서 (now B&W) or not. */
        fun restore(look: Int?, oldClean: Boolean): ScanLook =
            entries.firstOrNull { it.code == look } ?: if (oldClean) BW else ORIGINAL
    }
}
