package io.bedussi.hubtls

import expo.modules.kotlin.Promise
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition
import java.io.ByteArrayOutputStream
import java.net.InetSocketAddress
import java.net.Socket
import java.security.cert.X509Certificate
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLSocket
import javax.net.ssl.TrustManager
import javax.net.ssl.X509TrustManager

private const val PROBE_TIMEOUT_MS = 8_000
private const val PROBE_MAX_BYTES = 64 * 1024

class HubTlsModule : Module() {
  override fun definition() = ModuleDefinition {
    Name("HubTls")

    /** Whether the pinning factory is installed for React Native networking. */
    Function("isActive") { HubTls.installed }

    /** Pins `fp` (SHA-256 of the leaf certificate DER, 64 hex) for host:port. */
    Function("setPin") { host: String, port: Int, fp: String ->
      HubTls.setPin(host, port, fp)
    }

    Function("clearPin") { host: String, port: Int ->
      HubTls.clearPin(host, port)
    }

    Function("clearAllPins") { HubTls.clearAll() }

    /**
     * Connects without a pin, on its own socket (never through React
     * Native's client), and returns the leaf certificate's SHA-256 plus
     * the body of GET /v1/health read over that same TLS session, so the
     * name shown belongs to the certificate the user checks.
     */
    AsyncFunction("probe") { host: String, port: Int, promise: Promise ->
      Thread {
        try {
          promise.resolve(probe(host, port))
        } catch (e: Exception) {
          promise.reject("ERR_HUB_PROBE", e.message ?: e.javaClass.simpleName, e)
        }
      }.start()
    }
  }
}

/** Records the leaf; accepts anything. Used only for the one probe socket. */
private class CapturingTrustManager : X509TrustManager {
  @Volatile var leaf: X509Certificate? = null

  override fun checkServerTrusted(chain: Array<out X509Certificate>?, authType: String?) {
    leaf = chain?.firstOrNull()
  }

  override fun checkClientTrusted(chain: Array<out X509Certificate>?, authType: String?) {
    throw java.security.cert.CertificateException("client certificates are not accepted")
  }

  override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
}

private fun probe(host: String, port: Int): Map<String, Any?> {
  val bareHost = host.trim().removePrefix("[").removeSuffix("]")
  val tm = CapturingTrustManager()
  val ctx = SSLContext.getInstance("TLS").also { it.init(null, arrayOf<TrustManager>(tm), null) }
  val raw = Socket()
  val tlsSocket = try {
    raw.connect(InetSocketAddress(bareHost, port), PROBE_TIMEOUT_MS)
    raw.soTimeout = PROBE_TIMEOUT_MS
    ctx.socketFactory.createSocket(raw, bareHost, port, true) as SSLSocket
  } catch (e: Exception) {
    raw.close()
    throw e
  }
  tlsSocket.use { tls ->
    tls.startHandshake()
    val leaf = (tls.session.peerCertificates.firstOrNull() as? X509Certificate) ?: tm.leaf
      ?: throw IllegalStateException("the hub sent no certificate")
    val fingerprint = hex(sha256(leaf.encoded))

    // The hub answers HTTP/1.1 with Content-Length and closes the connection.
    val hostHeader = if (bareHost.contains(':')) "[$bareHost]:$port" else "$bareHost:$port"
    val request = "GET /v1/health HTTP/1.1\r\nHost: $hostHeader\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    var status: Int? = null
    var body: String? = null
    try {
      tls.outputStream.apply {
        write(request.toByteArray(Charsets.US_ASCII))
        flush()
      }
      val out = ByteArrayOutputStream()
      val buf = ByteArray(4096)
      val input = tls.inputStream
      while (out.size() < PROBE_MAX_BYTES) {
        val n = input.read(buf)
        if (n < 0) break
        out.write(buf, 0, n)
      }
      val text = out.toString("UTF-8")
      val split = text.indexOf("\r\n\r\n")
      if (split > 0) {
        status = Regex("^HTTP/1\\.[01] (\\d{3})").find(text)?.groupValues?.get(1)?.toIntOrNull()
        body = text.substring(split + 4)
      }
    } catch (e: Exception) {
      // The fingerprint is still useful; the caller shows the hub unnamed.
    }
    return mapOf("fingerprint" to fingerprint, "status" to status, "health" to body)
  }
}
