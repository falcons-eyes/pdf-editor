package com.falconoon.sealworks.plugins

/** What the share sheet ([SealworksFilesPlugin.shareFile]) decides without Android: what may go out, and under which name. */
internal object ShareFile {
    private const val MAX_NAME = 120

    /** Only PDFs go out: by the provider's type, or by the name when it gives none worth trusting. */
    fun isPdf(name: String, type: String?): Boolean =
        type.equals("application/pdf", ignoreCase = true) || name.endsWith(".pdf", ignoreCase = true)

    /**
     * The name the receiving app shows: the page's ([asked], a library copy is stored under an id) or the file's
     * [own]. One line, no folders, ".pdf" at the end, short enough for any file system.
     */
    fun displayName(asked: String?, own: String): String {
        val base = sequenceOf(asked, own).mapNotNull { clean(it) }.firstOrNull() ?: "document"
        var end = minOf(base.length, MAX_NAME)
        if (end < base.length && base[end - 1].isHighSurrogate()) end--
        return base.substring(0, end).trimEnd() + ".pdf"
    }

    private fun clean(n: String?): String? = (n ?: "")
        .map { if (it == '/' || it == '\\' || it.isISOControl()) '_' else it }.joinToString("").trim()
        .let { if (it.endsWith(".pdf", ignoreCase = true)) it.dropLast(4).trimEnd() else it }
        .takeIf { s -> s.any { it != '.' && it != '_' && !it.isWhitespace() } }
}
