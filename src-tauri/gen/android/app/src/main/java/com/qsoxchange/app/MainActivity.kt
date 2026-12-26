package com.qsoxchange.app

import android.content.Context
import android.net.wifi.WifiManager
import android.os.Bundle
import android.view.View
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  /** Wi-Fi drops multicast to save battery, and with it the main logger's answer when it's looked for by name
   * (mDNS) or by broadcast: held while QSOXchange is in front. */
  private var multicast: WifiManager.MulticastLock? = null

  override fun onResume() {
    super.onResume()
    if (multicast == null) {
      val wifi = applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
      multicast = wifi?.createMulticastLock("qsoxchange-find")?.apply { setReferenceCounted(false) }
    }
    multicast?.acquire()
  }

  override fun onPause() {
    multicast?.release()
    super.onPause()
  }

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    // The keyboard: drawn edge to edge, the page would carry on under it, with the box being typed in (and the
    // buttons at the foot) out of sight. The page is made shorter by the keyboard's height instead, so the web view
    // keeps what's focused in view. The status and gesture bars stay the page's to keep clear of.
    val content = findViewById<View>(android.R.id.content)
    ViewCompat.setOnApplyWindowInsetsListener(content) { view, insets ->
      view.setPadding(0, 0, 0, insets.getInsets(WindowInsetsCompat.Type.ime()).bottom)
      insets
    }
  }
}
