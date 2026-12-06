package com.misterdownloadmanager.android

/**
 * A tab's "open in app" bounce (#2621): a site's own redirect page, reached by a redirect or a
 * navigation the page made by itself, tries to open an app with no tap and no web fallback. The
 * browser rightly doesn't open it, so, as Chrome does, the tab goes back to the page the person
 * was on. A page that tries the app as it loads, with no bounce behind it, stays.
 *
 * At most one back per page load, and never twice from the same site until the person taps a
 * link: a page that keeps trying (or that the page before sends the tab to again) gets one back,
 * then stays. Plain Kotlin (no Android class), so it can be checked on a computer's JVM.
 */
class AppLinkBack(private val window: Long = WINDOW_MS) {
    /** The main-frame address being gone to without a tap (or by a redirect), until it starts. */
    private var pending: String? = null

    /** When [pending] was let go. */
    private var pendingAt = 0L

    /** When the page shown started, if it was reached that way; null otherwise. */
    private var arrived: Long? = null

    /** This page load went back already. */
    private var wentBack = false

    /** The site the tab last went back from; cleared by a tap. */
    private var backFrom: String? = null

    /** A main-frame http(s) navigation the tab lets go (a tap, a page's own, or a redirect), at `now`. */
    fun navigation(url: String, gesture: Boolean, redirect: Boolean, now: Long) {
        if (gesture && !redirect) {
            pending = null
            backFrom = null
        } else {
            pending = url
            pendingAt = now
        }
    }

    /**
     * A page started (onPageStarted), at `now` (ms, a monotonic clock). WebView reports a page's
     * start after it has already asked about the navigation that page makes as it is read (a
     * redirect page's `location.replace`), so a bounce to another address stays on its way.
     */
    fun pageStarted(url: String, now: Long) {
        arrived = if (pending == url) now else null
        if (pending == url) pending = null
        wentBack = false
    }

    /**
     * The page (`host`) tried an app by itself, at `now`, with no web fallback: whether the tab
     * goes back. True once at most per page load, and only for a page reached by a redirect or
     * a page's own navigation less than [window] ms ago. WebView may ask before it reports that
     * page's start (a page that tries the app as it is read), so a bounce on its way counts too.
     */
    fun back(host: String?, now: Long): Boolean {
        val at = if (pending != null) pendingAt else arrived
        if (wentBack || at == null || now - at > window) return false
        val h = host?.lowercase()
        if (h == null || h == backFrom) return false
        // The page on its way doesn't count as a bounce again when its start is reported.
        pending = null
        arrived = null
        wentBack = true
        backFrom = h
        return true
    }

    companion object {
        /** How soon after a bounce a page's try at an app counts as the bounce's (ms). */
        const val WINDOW_MS = 5_000L
    }
}
