package com.falconoon.sealworks.scan

import android.content.Intent

/** What brought MainActivity forward, read off its newest intent. */
internal enum class ScanCame {
    /** the home screen's icon */
    Launcher,
    /** a PDF opened or shared from another app */
    File,
    /** nothing new: an old intent seen again, the recent apps, coming back from another screen */
    Nothing;

    companion object {
        /** [handled]: the intent was marked as done with (a file's always is by now: SealworksFiles sees it first); [history]: from the recent apps */
        fun of(action: String?, handled: Boolean, history: Boolean): ScanCame = when {
            history -> Nothing
            action == Intent.ACTION_VIEW || action == Intent.ACTION_SEND || action == Intent.ACTION_SEND_MULTIPLE -> File
            action == Intent.ACTION_MAIN && !handled -> Launcher
            else -> Nothing
        }
    }
}

/**
 * MainActivity is singleTask: the launcher's icon, or a PDF from another app, closes the scan screen above it with the
 * pages taken so far still on disk (ScanFiles.interrupted). What becomes of that scan as MainActivity comes forward:
 */
internal enum class ScanReturn {
    /** the person is put back in it */
    Reopen,
    /** it waits: for the icon, or for the next scan started from the page */
    Keep;

    companion object {
        /** [cut]: the scan screen was closed just now, by [came] */
        fun of(cut: Boolean, came: ScanCame): ScanReturn = when (came) {
            ScanCame.Launcher -> Reopen
            ScanCame.File -> Keep // what was opened is what the person wants to see
            ScanCame.Nothing -> if (cut) Reopen else Keep
        }
    }
}
