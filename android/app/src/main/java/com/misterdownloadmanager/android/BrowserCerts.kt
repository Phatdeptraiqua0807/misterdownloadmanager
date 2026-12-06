package com.misterdownloadmanager.android

import android.net.http.SslCertificate
import android.os.Build
import android.util.Log
import java.net.InetSocketAddress
import java.net.Socket
import java.security.MessageDigest
import java.security.cert.CertificateFactory
import java.security.cert.X509Certificate
import javax.net.ssl.HttpsURLConnection
import javax.net.ssl.SSLSocket
import javax.net.ssl.SSLSocketFactory

/**
 * What the lock's sheet says about a page's connection: the certificate WebView checked the
 * page with (its `SslCertificate`, or the one of the error that stopped it), and what WebView
 * doesn't tell (the connection's protocol, the whole chain), read from a check of the site's
 * own, asked for when the sheet opens.
 */
object BrowserCerts {
    /** One certificate as the sheet shows it. */
    data class Cert(
        val subject: String,
        val issuer: String,
        val from: java.util.Date?,
        val until: java.util.Date?,
        /** Its SHA-256 fingerprint ("AB:CD:…"), null when its encoding couldn't be read. */
        val sha256: String?,
    )

    /** The site's own answer to the check: its TLS version and cipher, and its chain, the site's certificate first. */
    data class Probe(val protocol: String, val cipher: String, val chain: List<Cert>)

    /** `c`, WebView's certificate, as the sheet shows it. */
    fun of(c: SslCertificate): Cert = Cert(
        subject = name(c.issuedTo),
        issuer = name(c.issuedBy),
        from = c.validNotBeforeDate,
        until = c.validNotAfterDate,
        sha256 = x509(c)?.let { sha256(it) },
    )

    /** `x` as the sheet shows it. */
    fun of(x: X509Certificate): Cert {
        val ssl = SslCertificate(x)
        return Cert(name(ssl.issuedTo), name(ssl.issuedBy), x.notBefore, x.notAfter, sha256(x))
    }

    /** A distinguished name as people read it: its common name, then its organisation. */
    private fun name(d: SslCertificate.DName?): String {
        if (d == null) return ""
        val parts = listOf(d.cName, d.oName, d.uName).map { it.orEmpty().trim() }.filter { it.isNotEmpty() }.distinct()
        return parts.joinToString(" · ").ifEmpty { d.dName.orEmpty() }
    }

    /** The X.509 certificate under WebView's (Android 10 has it; before, from its saved state). */
    private fun x509(c: SslCertificate): X509Certificate? = try {
        if (Build.VERSION.SDK_INT >= 29) {
            c.x509Certificate
        } else {
            SslCertificate.saveState(c).getByteArray("x509-certificate")?.let {
                CertificateFactory.getInstance("X.509").generateCertificate(it.inputStream()) as X509Certificate
            }
        }
    } catch (e: Exception) {
        Log.w(Browser.TAG, "a certificate's encoding", e)
        null
    }

    /** `x`'s SHA-256 fingerprint, its bytes in hexadecimal, colon-separated. */
    fun sha256(x: X509Certificate): String =
        MessageDigest.getInstance("SHA-256").digest(x.encoded).joinToString(":") { "%02X".format(it) }

    /**
     * The site at `host`:`port` asked for its certificates in a TLS handshake of the app's own
     * (WebView tells neither its protocol nor the chain), checked as any connection is: the
     * phone's trusted authorities and the host's name. `done` gets the answer on a thread of its
     * own (null: no answer, or a certificate that doesn't pass, which the page's own check would
     * have stopped already). Nothing is sent after the handshake.
     */
    fun probe(host: String, port: Int, done: (Probe?) -> Unit) {
        Thread({
            val answer = try {
                Socket().use { plain ->
                    plain.connect(InetSocketAddress(host, port), 10_000)
                    plain.soTimeout = 10_000
                    // Layered over the connected socket, with the host's name (SNI).
                    val factory = SSLSocketFactory.getDefault() as SSLSocketFactory
                    (factory.createSocket(plain, host, port, true) as SSLSocket).use { tls ->
                        tls.startHandshake()
                        val session = tls.session
                        if (!HttpsURLConnection.getDefaultHostnameVerifier().verify(host, session)) {
                            throw javax.net.ssl.SSLPeerUnverifiedException("the certificate isn't for $host")
                        }
                        Probe(
                            session.protocol,
                            session.cipherSuite,
                            session.peerCertificates.filterIsInstance<X509Certificate>().map { of(it) },
                        )
                    }
                }
            } catch (e: Exception) {
                // Not the site's name: the log never tells where someone browsed.
                Log.i(Browser.TAG, "a certificate check failed: ${e.javaClass.simpleName}")
                null
            }
            done(answer)
        }, "mdm-cert-check").start()
    }
}
