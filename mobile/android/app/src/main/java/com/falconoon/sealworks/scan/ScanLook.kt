package com.falconoon.sealworks.scan

/** How a flattened page looks. The codes match sw-ocr's page looks (nativeFlattenLook). */
internal enum class ScanLook(val code: Int) {
    ORIGINAL(0), COLOR(1), GRAY(2), BW(3);

    companion object {
        /** the look remembered from the last scan; 컬러 문서 when there is none */
        fun of(code: Int?): ScanLook = entries.firstOrNull { it.code == code } ?: COLOR
    }
}
