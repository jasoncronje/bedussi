package io.bedussi.hubtls

import android.content.Context
import com.facebook.react.modules.network.OkHttpClientFactory
import com.facebook.react.modules.network.OkHttpClientProvider
import java.lang.ref.WeakReference
import java.net.InetAddress
import java.net.Socket
import java.security.KeyStore
import java.security.MessageDigest
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import java.util.Locale
import javax.net.ssl.HostnameVerifier
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLSession
import javax.net.ssl.SSLSocketFactory
import javax.net.ssl.TrustManager
import javax.net.ssl.TrustManagerFactory
import javax.net.ssl.X509TrustManager
import okhttp3.OkHttpClient

// Certificate pinning for the paired hub, for every OkHttp client React
// Native networking makes (fetch, XMLHttpRequest, WebSocket, expo/fetch).
//
// The hub's certificate is self-signed, so a CA check would fail before any
// pin could be compared. Instead:
//
//   - For a connection to a pinned host:port, the TLS handshake uses a trust
//     manager that accepts the server if and only if SHA-256(DER of the leaf
//     certificate) equals the pinned fingerprint. No CA check, no hostname
//     check (the pin replaces them, as on iOS: docs/API.md "Pinning on iOS").
//     The hostname verifier checks the same fingerprint again on the
//     finished session.
//   - Every other host gets the system's default trust and OkHttp's default
//     hostname verification, unchanged.
//
// Pins live in memory only; the app sets them from secure storage at launch.

/** One pinned hub. */
internal class Pin(val host: String, val port: Int, val fingerprint: ByteArray) {
  /** A fresh context per pin, so no TLS session is resumed across pins. */
  val socketFactory: SSLSocketFactory =
    SSLContext.getInstance("TLS").also { it.init(null, arrayOf<TrustManager>(PinnedTrustManager(fingerprint)), null) }.socketFactory
}

internal object HubTls {
  private val lock = Any()
  private var pins: Map<String, Pin> = emptyMap()
  private val clients = mutableListOf<WeakReference<OkHttpClient>>()

  @Volatile
  var installed = false
    private set

  private fun key(host: String, port: Int): String = "${normalizeHost(host)}:$port"

  fun find(host: String?, port: Int): Pin? {
    if (host == null) return null
    return synchronized(lock) { pins[key(host, port)] }
  }

  fun setPin(host: String, port: Int, fingerprintHex: String) {
    val fp = parseFingerprint(fingerprintHex)
    synchronized(lock) { pins = pins + (key(host, port) to Pin(normalizeHost(host), port, fp)) }
    evictConnections()
  }

  fun clearPin(host: String, port: Int) {
    synchronized(lock) { pins = pins - key(host, port) }
    evictConnections()
  }

  fun clearAll() {
    synchronized(lock) { pins = emptyMap() }
    evictConnections()
  }

  /** Drops pooled connections, so none made under an old pin is reused. */
  private fun evictConnections() {
    val live = synchronized(lock) {
      clients.removeAll { it.get() == null }
      clients.mapNotNull { it.get() }
    }
    for (c in live) c.connectionPool.evictAll()
  }

  /** Installs the client factory. Call before React Native creates its networking module. */
  fun install(context: Context) {
    val app = context.applicationContext
    OkHttpClientProvider.setOkHttpClientFactory(
      OkHttpClientFactory {
        // createClientBuilder keeps React Native's cookie jar (expo/fetch
        // casts it to CookieJarContainer), timeouts and cache.
        val builder = OkHttpClientProvider.createClientBuilder(app)
        val system = systemTrustManager()
        val systemFactory =
          SSLContext.getInstance("TLS").also { it.init(null, arrayOf<TrustManager>(system), null) }.socketFactory
        val defaultVerifier = OkHttpClient.Builder().build().hostnameVerifier
        val client =
          builder
            .sslSocketFactory(PinningSocketFactory(systemFactory), system)
            .hostnameVerifier(PinningHostnameVerifier(defaultVerifier))
            .build()
        synchronized(lock) { clients.add(WeakReference(client)) }
        client
      },
    )
    installed = true
  }
}

/** Lower case, without IPv6 brackets. */
internal fun normalizeHost(host: String): String =
  host.trim().removePrefix("[").removeSuffix("]").lowercase(Locale.ROOT)

internal fun parseFingerprint(hex: String): ByteArray {
  val clean = hex.trim().lowercase(Locale.ROOT)
  require(clean.length == 64 && clean.all { it in '0'..'9' || it in 'a'..'f' }) {
    "fingerprint must be 64 hex characters"
  }
  return ByteArray(32) { i -> clean.substring(i * 2, i * 2 + 2).toInt(16).toByte() }
}

internal fun sha256(bytes: ByteArray): ByteArray = MessageDigest.getInstance("SHA-256").digest(bytes)

internal fun hex(bytes: ByteArray): String = bytes.joinToString("") { "%02x".format(it) }

internal fun systemTrustManager(): X509TrustManager {
  val tmf = TrustManagerFactory.getInstance(TrustManagerFactory.getDefaultAlgorithm())
  tmf.init(null as KeyStore?)
  return tmf.trustManagers.filterIsInstance<X509TrustManager>().first()
}

/** Accepts exactly one leaf certificate, by the SHA-256 of its DER. */
internal class PinnedTrustManager(private val fingerprint: ByteArray) : X509TrustManager {
  override fun checkServerTrusted(chain: Array<out X509Certificate>?, authType: String?) {
    val leaf = chain?.firstOrNull() ?: throw CertificateException("the hub sent no certificate")
    if (!MessageDigest.isEqual(sha256(leaf.encoded), fingerprint)) {
      throw CertificateException("the hub's certificate does not match the paired one")
    }
  }

  override fun checkClientTrusted(chain: Array<out X509Certificate>?, authType: String?) {
    throw CertificateException("client certificates are not accepted")
  }

  override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
}

/**
 * Picks the TLS context per connection: the pin's for a pinned host:port,
 * the system's otherwise. OkHttp creates TLS sockets with
 * createSocket(socket, host, port, autoClose), which carries the host and port.
 */
internal class PinningSocketFactory(private val system: SSLSocketFactory) : SSLSocketFactory() {
  private fun pick(host: String?, port: Int): SSLSocketFactory = HubTls.find(host, port)?.socketFactory ?: system

  override fun createSocket(s: Socket?, host: String?, port: Int, autoClose: Boolean): Socket =
    pick(host, port).createSocket(s, host, port, autoClose)

  override fun createSocket(host: String?, port: Int): Socket = pick(host, port).createSocket(host, port)

  override fun createSocket(host: String?, port: Int, localHost: InetAddress?, localPort: Int): Socket =
    pick(host, port).createSocket(host, port, localHost, localPort)

  override fun createSocket(host: InetAddress?, port: Int): Socket =
    pick(host?.hostAddress, port).createSocket(host, port)

  override fun createSocket(address: InetAddress?, port: Int, localAddress: InetAddress?, localPort: Int): Socket =
    pick(address?.hostAddress, port).createSocket(address, port, localAddress, localPort)

  override fun createSocket(): Socket = system.createSocket()

  override fun getDefaultCipherSuites(): Array<String> = system.defaultCipherSuites

  override fun getSupportedCipherSuites(): Array<String> = system.supportedCipherSuites
}

/**
 * For a pinned host:port, the session's leaf must match the pin (checked
 * again here, so a session from any other context can't pass). For every
 * other host, OkHttp's default hostname verification.
 */
internal class PinningHostnameVerifier(private val fallback: HostnameVerifier) : HostnameVerifier {
  override fun verify(hostname: String?, session: SSLSession?): Boolean {
    if (session == null) return false
    val pin = HubTls.find(hostname, session.peerPort) ?: return fallback.verify(hostname, session)
    val leaf = try {
      session.peerCertificates.firstOrNull()
    } catch (e: Exception) {
      null
    } ?: return false
    return MessageDigest.isEqual(sha256(leaf.encoded), pin.fingerprint)
  }
}
