package com.misterdownloadmanager.android

/**
 * What the start-up error screen shows, and what Copy and Share hand over (Startup.kt), with the
 * parts of a log that can carry a secret taken out: a signed link's query, a user name and
 * password in an address, a magnet's trackers and name, and the values of `token=`, `password:`,
 * `Authorization` and their kind. Where it failed and why stays; whose links they were doesn't.
 *
 * Pure Kotlin, no Android: `LogRedactionTest` checks it on the JVM.
 */
object LogRedaction {
    /** `scheme://[user[:password]@]host[:port][/path][?query][#fragment]`, any scheme. */
    private val ADDRESS = Regex(
        """\b([a-zA-Z][a-zA-Z0-9+.\-]{1,15}://)(?:[^\s/?#@]*@)?([^\s/?#"'<>()\[\]]*)([^\s"'<>()\[\]]*)""",
    )

    /** A magnet link: its info hash, trackers and name are all its query. */
    private val MAGNET = Regex("""\bmagnet:\?[^\s"'<>]*""", RegexOption.IGNORE_CASE)

    /** `name=value`, `name: value` and `"name": "value"` for names that say a secret follows. */
    private val SECRET = Regex(
        """(?i)\b((?:access[_-]?|refresh[_-]?|id[_-]?|auth[_-]?|api[_-]?|session[_-]?)?token|password|passwd|pwd|secret|api[_-]?key|apikey|authorization|cookie|set-cookie|session|sid|signature|sig)("?\s*[:=]\s*)("[^"]*"|'[^']*'|[^\s,;&]+)""",
    )

    /** An `Authorization` header's scheme and credentials (`Bearer abc`, `Basic dXNlcg==`). */
    private val CREDENTIALS = Regex("""(?i)\b(Bearer|Basic|Digest)\s+[A-Za-z0-9._~+/=\-]{8,}""")

    fun redact(text: String): String {
        var out = MAGNET.replace(text) { "magnet:?…" }
        out = ADDRESS.replace(out) { m ->
            val (scheme, host, rest) = m.destructured
            // The scheme and the server say what it was talking to; the rest is whose it was.
            scheme + host + if (rest.isEmpty() || rest == "/") rest else "/…"
        }
        // Credentials before names: `Authorization: Bearer abc` keeps neither the scheme's value
        // nor, once SECRET has taken the scheme as the value, the token after it.
        out = CREDENTIALS.replace(out) { m -> m.groupValues[1] + " …" }
        out = SECRET.replace(out) { m -> m.groupValues[1] + m.groupValues[2] + "…" }
        return out
    }
}
