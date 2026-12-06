package com.misterdownloadmanager.android

/**
 * The "open in app" redirect services (#2608): the link services apps use to send a phone from
 * a web page into their app, AppsFlyer OneLink, Branch, Firebase Dynamic Links, Adjust and
 * Singular. A site that moves the tab to one by itself (TikTok's mobile site, to
 * `snssdk1233.onelink.me`) leaves the person on a page whose only work is to open an app, which
 * the browser opens only for a tap; so, as Chrome does, the tab stays where it was
 * ([BrowserTab]'s `shouldOverrideUrlLoading`). A link to one that the person taps still goes.
 *
 * The one list of them. Plain Kotlin (no Android class), so it can be checked on a computer's
 * JVM.
 */
object AppRedirects {
    /** Hosts that are such a service as they are. */
    private val HOSTS = setOf("onelink.me", "app.link", "app.adjust.com")

    /** Domains whose every subdomain is one (an app's own `<name>.onelink.me`, `<name>.page.link`). */
    private val DOMAINS = listOf("onelink.me", "app.link", "test-app.link", "page.link", "adj.st", "sng.link")

    /** Whether an address with this `host` and `path` is an app-redirect service's link. */
    fun isRedirect(host: String?, path: String?): Boolean {
        val h = host?.lowercase()?.trimEnd('.')?.takeIf { it.isNotEmpty() } ?: return false
        if (h in HOSTS) return true
        if (DOMAINS.any { h.endsWith(".$it") }) return true
        // Adjust's links on its own domain (adjust.com/<token>), not the site's front page.
        return h == "adjust.com" && !path.isNullOrEmpty() && path.trim('/').isNotEmpty()
    }
}
