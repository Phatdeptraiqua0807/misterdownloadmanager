package com.misterdownloadmanager.android

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** What the start-up error screen hands over keeps where it failed and loses whose links they were. */
class LogRedactionTest {
    private fun redact(s: String) = LogRedaction.redact(s)

    @Test
    fun `an address keeps its server and loses its path, query and login`() {
        assertEquals(
            "GET https://cdn.example.com/… failed",
            redact("GET https://cdn.example.com/files/a.zip?token=abc123&expires=99 failed"),
        )
        assertEquals("ftp://files.example.org/…", redact("ftp://me:hunter2@files.example.org/pub/x.iso"))
        assertEquals("http://127.0.0.1:8080/", redact("http://127.0.0.1:8080/"))
        assertEquals("see https://example.com.", redact("see https://example.com."))
    }

    @Test
    fun `a magnet link loses its hash, trackers and name`() {
        assertEquals(
            "added magnet:?… to the list",
            redact("added magnet:?xt=urn:btih:0123456789abcdef&dn=Holiday&tr=udp://t.example:80 to the list"),
        )
    }

    @Test
    fun `named secrets and credentials lose their values`() {
        val out = redact(
            """password=hunter2 token: abc.def "api_key": "k-123" Authorization: Bearer abcdefghijkl cookie=sid=1""",
        )
        for (secret in listOf("hunter2", "abc.def", "k-123", "abcdefghijkl", "sid=1")) {
            assertFalse("$secret in: $out", out.contains(secret))
        }
        assertTrue(out, out.contains("password=…"))
    }

    @Test
    fun `what says where a start stopped stays as it was`() {
        val line = "2026-12-06 10:00:01 ERROR mdm_app::android: the app stopped: the data folder is in use"
        assertEquals(line, redact(line))
        val path = "crash in crates/app/src/android.rs:734 under /data/user/0/com.example/files/mdm"
        assertEquals(path, redact(path))
    }
}
