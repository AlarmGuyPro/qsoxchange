package com.qsoxchange.app

import android.app.Activity
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.hardware.usb.UsbDevice
import android.hardware.usb.UsbManager
import android.os.Build
import android.util.Base64
import androidx.core.content.ContextCompat
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import com.hoho.android.usbserial.driver.UsbSerialDriver
import com.hoho.android.usbserial.driver.UsbSerialPort
import com.hoho.android.usbserial.driver.UsbSerialProber
import com.hoho.android.usbserial.util.SerialInputOutputManager
import java.io.ByteArrayOutputStream

@InvokeArg
class UsbOpenArgs {
  /** The radio's USB vendor and product IDs, as "10c4:ea60". */
  lateinit var device: String
  var baud: Int = 19200
}

@InvokeArg
class UsbWriteArgs {
  /** The bytes, base64. */
  lateinit var data: String
}

/** A radio on the phone's USB port (a USB-C cable, or an OTG adapter): its USB serial chip (Silicon Labs CP210x on
 * Icom and Yaesu radios; FTDI and CH340 too), through usb-serial-for-android. Found, opened at a baud rate, and its
 * bytes written and read, as BlePlugin does for Bluetooth: the Rust side (rig/usb.rs, rig/icom.rs) speaks CI-V. */
@TauriPlugin
class UsbSerialPlugin(private val activity: Activity) : Plugin(activity) {
  companion object {
    const val PERMISSION = "com.qsoxchange.app.USB_PERMISSION"
    const val WRITE_TIMEOUT_MS = 1000
  }

  private val manager
    get() = activity.getSystemService(Context.USB_SERVICE) as UsbManager

  private var port: UsbSerialPort? = null
  private var io: SerialInputOutputManager? = null
  private val inbox = ByteArrayOutputStream()
  @Volatile private var connected = false
  /** Why the link ended, for the next read to say. */
  @Volatile private var lost: String? = null

  private fun key(d: UsbDevice) = "%04x:%04x".format(d.vendorId, d.productId)

  /** A device's name as it gives it, which Android may not tell before permission's been given. */
  private fun nameOf(d: UsbDevice): String =
    try {
      listOfNotNull(d.manufacturerName, d.productName).joinToString(" ").ifBlank { "USB serial (${key(d)})" }
    } catch (_: SecurityException) {
      "USB serial (${key(d)})"
    }

  /** The USB serial devices plugged in. */
  @Command
  fun list(invoke: Invoke) {
    val found = JSArray()
    for (driver in UsbSerialProber.getDefaultProber().findAllDrivers(manager)) {
      val d = driver.device
      found.put(JSObject().put("id", key(d)).put("name", nameOf(d)).put("ports", driver.ports.size))
    }
    invoke.resolve(JSObject().put("devices", found))
  }

  /** Open the device `device` (its first port: a CP2105's Enhanced one, where a Yaesu's CAT is) at `baud`, 8N1, with
   * DTR and RTS off, so a radio set to key from them doesn't transmit. Android asks for permission the first time. */
  @Command
  fun open(invoke: Invoke) {
    val args = invoke.parseArgs(UsbOpenArgs::class.java)
    val driver = UsbSerialProber.getDefaultProber().findAllDrivers(manager).firstOrNull { key(it.device) == args.device }
      ?: return invoke.reject("The radio isn't plugged in by USB (or its cable is a charging-only one)")
    if (manager.hasPermission(driver.device)) {
      openNow(invoke, driver, args.baud)
      return
    }
    // Asked once; Android remembers a yes for as long as the radio stays plugged in (or for good, if ticked).
    val receiver = object : BroadcastReceiver() {
      override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != PERMISSION) return
        try {
          activity.unregisterReceiver(this)
        } catch (_: Exception) {
        }
        if (manager.hasPermission(driver.device)) openNow(invoke, driver, args.baud)
        else invoke.reject("QSOXchange wasn't allowed to use the radio's USB: plug it in again and tap OK")
      }
    }
    ContextCompat.registerReceiver(activity, receiver, IntentFilter(PERMISSION), ContextCompat.RECEIVER_NOT_EXPORTED)
    val flags = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0
    val asked = PendingIntent.getBroadcast(activity, 0, Intent(PERMISSION).setPackage(activity.packageName), flags)
    manager.requestPermission(driver.device, asked)
  }

  private fun openNow(invoke: Invoke, driver: UsbSerialDriver, baud: Int) {
    close()
    val link = manager.openDevice(driver.device) ?: return invoke.reject("Android wouldn't open the radio's USB")
    val p = driver.ports.first()
    try {
      p.open(link)
      p.setParameters(baud, 8, UsbSerialPort.STOPBITS_1, UsbSerialPort.PARITY_NONE)
      try {
        p.dtr = false
        p.rts = false
      } catch (_: Exception) {
        // Not every chip has them.
      }
    } catch (e: Exception) {
      try {
        p.close()
      } catch (_: Exception) {
      }
      return invoke.reject("Couldn't open the radio's USB: ${e.message}")
    }
    synchronized(inbox) { inbox.reset() }
    lost = null
    port = p
    connected = true
    io = SerialInputOutputManager(p, object : SerialInputOutputManager.Listener {
      override fun onNewData(data: ByteArray) {
        synchronized(inbox) { inbox.write(data) }
      }

      override fun onRunError(e: Exception) {
        // Unplugged, or the radio switched off.
        connected = false
        lost = e.message
      }
    }).also { it.start() }
    invoke.resolve(JSObject().put("name", nameOf(driver.device)))
  }

  @Command
  fun write(invoke: Invoke) {
    val args = invoke.parseArgs(UsbWriteArgs::class.java)
    val p = port
    if (p == null || !connected) return invoke.reject("The radio isn't connected by USB")
    try {
      p.write(Base64.decode(args.data, Base64.DEFAULT), WRITE_TIMEOUT_MS)
      invoke.resolve()
    } catch (e: Exception) {
      connected = false
      lost = e.message
      invoke.reject("The radio's USB stopped: ${e.message}")
    }
  }

  /** What the radio has sent since the last read (base64), and whether it's still connected. */
  @Command
  fun read(invoke: Invoke) {
    val data = synchronized(inbox) {
      val b = inbox.toByteArray()
      inbox.reset()
      b
    }
    invoke.resolve(JSObject().put("data", Base64.encodeToString(data, Base64.NO_WRAP)).put("connected", connected))
  }

  @Command
  fun close(invoke: Invoke) {
    close()
    invoke.resolve()
  }

  private fun close() {
    connected = false
    io?.let {
      try {
        it.stop()
      } catch (_: Exception) {
      }
    }
    io = null
    port?.let {
      try {
        it.close()
      } catch (_: Exception) {
      }
    }
    port = null
  }
}
