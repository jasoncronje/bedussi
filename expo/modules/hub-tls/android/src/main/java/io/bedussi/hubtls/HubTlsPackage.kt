package io.bedussi.hubtls

import android.app.Application
import android.content.Context
import expo.modules.core.interfaces.ApplicationLifecycleListener
import expo.modules.core.interfaces.Package

// Installs the pinning OkHttp factory in Application.onCreate, before React
// Native creates its networking module (which builds its client once).
class HubTlsPackage : Package {
  override fun createApplicationLifecycleListeners(context: Context?): List<ApplicationLifecycleListener> =
    listOf(
      object : ApplicationLifecycleListener {
        override fun onCreate(application: Application) {
          HubTls.install(application)
        }
      },
    )
}
