package com.qsoxchange.app

import android.Manifest
import android.app.Activity
import android.view.WindowManager
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.Permission
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

@InvokeArg
class AwakeArgs {
  var on: Boolean = true
}

/** The phone itself: the screen kept on through an activation (while QSOXchange is in front), its font size, and the
 * microphone, asked for before a voice message is recorded (requestPermissions, from Tauri's Plugin, with
 * "microphone"). */
@TauriPlugin(
  permissions = [
    Permission(strings = [Manifest.permission.RECORD_AUDIO], alias = "microphone"),
    // Devices on your own network, from Android 17 (asked for only there: before, there's no such permission).
    Permission(strings = ["android.permission.ACCESS_LOCAL_NETWORK"], alias = "localNetwork"),
  ],
)
class DevicePlugin(private val activity: Activity) : Plugin(activity) {
  /** The phone's own font size (Settings › Display › Font size), as a scale: 1 is the standard size. */
  @Command
  fun fontScale(invoke: Invoke) {
    invoke.resolve(JSObject().put("scale", activity.resources.configuration.fontScale.toDouble()))
  }

  /** QSOXchange behind the other apps, as Home does: Back with nothing open to close (lib/backstack.ts), rather than
   * closing it mid-activation. */
  @Command
  fun toBack(invoke: Invoke) {
    activity.moveTaskToBack(true)
    invoke.resolve()
  }

  /** Android's version (its API level): 37 is Android 17, the first to ask before an app reaches the home network. */
  @Command
  fun sdk(invoke: Invoke) {
    invoke.resolve(JSObject().put("sdk", android.os.Build.VERSION.SDK_INT))
  }

  @Command
  fun keepAwake(invoke: Invoke) {
    val args = invoke.parseArgs(AwakeArgs::class.java)
    activity.runOnUiThread {
      if (args.on) {
        activity.window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
      } else {
        activity.window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
      }
    }
    invoke.resolve()
  }
}
