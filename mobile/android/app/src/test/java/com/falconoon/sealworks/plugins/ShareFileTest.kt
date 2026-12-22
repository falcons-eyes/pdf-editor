package com.falconoon.sealworks.plugins

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ShareFileTest {
    @Test fun onlyPdfsGoOut() {
        assertTrue(ShareFile.isPdf("계약서.pdf", "application/pdf"))
        assertTrue(ShareFile.isPdf("scan", "Application/PDF")) // a cloud provider's name without an extension
        assertTrue(ShareFile.isPdf("계약서.PDF", "application/octet-stream"))
        assertFalse(ShareFile.isPdf("library.json", null))
        assertFalse(ShareFile.isPdf("도장.png", "image/png"))
    }

    @Test fun thePageNamesALibraryCopy() = assertEquals("월세 계약서.pdf", ShareFile.displayName("월세 계약서.pdf", "k3f9a.pdf"))
    @Test fun withoutOneTheFilesOwnName() {
        assertEquals("계약서.pdf", ShareFile.displayName(null, "계약서.pdf"))
        assertEquals("계약서.pdf", ShareFile.displayName("  ", "계약서.pdf"))
        assertEquals("계약서.pdf", ShareFile.displayName("..", "계약서.PDF"))
    }
    @Test fun theExtensionIsAdded() = assertEquals("scan 2026.12.pdf", ShareFile.displayName(null, "scan 2026.12"))
    @Test fun noFoldersOrLineBreaks() = assertEquals(".._a_b_c.pdf", ShareFile.displayName("../a\\b\nc.pdf", "x.pdf"))
    @Test fun nothingUsable() = assertEquals("document.pdf", ShareFile.displayName(null, ".pdf"))
    @Test fun aLongNameIsCutWhole() {
        assertEquals("가".repeat(120) + ".pdf", ShareFile.displayName("가".repeat(300) + ".pdf", "x.pdf"))
        assertEquals("a".repeat(119) + ".pdf", ShareFile.displayName("a".repeat(119) + "\uD83D\uDE00.pdf", "x.pdf")) // never half a letter
    }
}
