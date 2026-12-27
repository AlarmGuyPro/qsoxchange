package com.qsoxchange.app

import android.Manifest
import android.annotation.SuppressLint
import android.app.Activity
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothGatt
import android.bluetooth.BluetoothGattCallback
import android.bluetooth.BluetoothGattCharacteristic
import android.bluetooth.BluetoothGattDescriptor
import android.bluetooth.BluetoothManager
import android.bluetooth.BluetoothProfile
import android.bluetooth.le.ScanCallback
import android.bluetooth.le.ScanFilter
import android.bluetooth.le.ScanResult
import android.bluetooth.le.ScanSettings
import android.content.Context
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.ParcelUuid
import android.util.Base64
import app.tauri.PermissionState
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.Permission
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.ByteArrayOutputStream
import java.util.UUID

@InvokeArg
class ScanArgs {
  var seconds: Int = 6
}

@InvokeArg
class ConnectArgs {
  lateinit var address: String
}

@InvokeArg
class WriteArgs {
  /** The bytes, base64. */
  lateinit var data: String
}

/** A radio over Bluetooth Low Energy: Icom's serial service (the IC-705's CI-V), found by scanning, connected, and
 * its bytes written and read. What the radio sends is kept until `read` takes it: the Rust side (rig/icom.rs) asks
 * as it needs, and speaks CI-V itself. */
@SuppressLint("MissingPermission")
@TauriPlugin(
  permissions = [
    Permission(strings = [Manifest.permission.BLUETOOTH_SCAN, Manifest.permission.BLUETOOTH_CONNECT], alias = "bluetooth"),
  ],
)
class BlePlugin(private val activity: Activity) : Plugin(activity) {
  companion object {
    val SERVICE: UUID = UUID.fromString("14cf8001-1ec2-d408-1b04-2eb270f14203")
    val CHARACTERISTIC: UUID = UUID.fromString("14cf8002-1ec2-d408-1b04-2eb270f14203")
    val NOTIFICATIONS: UUID = UUID.fromString("00002902-0000-1000-8000-00805f9b34fb")
    const val CONNECT_TIMEOUT_MS = 15_000L
  }

  private val main = Handler(Looper.getMainLooper())
  private var gatt: BluetoothGatt? = null
  private var characteristic: BluetoothGattCharacteristic? = null
  private var pendingConnect: Invoke? = null
  private val inbox = ByteArrayOutputStream()
  private val outbox = ArrayDeque<ByteArray>()
  private var writing = false
  /** Tries of the piece at the head of the queue that Android turned down (busy): it's tried again, a few times. */
  private var refused = 0
  private var mtu = 23
  @Volatile private var connected = false
  /** The radio being connected, and the tries so far: Android's first try often fails (status 133), the next works. */
  private var connecting: BluetoothDevice? = null
  private var tries = 0

  private val adapter
    get() = (activity.getSystemService(Context.BLUETOOTH_SERVICE) as? BluetoothManager)?.adapter

  /** Whether Bluetooth may be used (Android 12 on asks for "nearby devices"; before, the manifest's permissions and
   * location are enough) and is turned on. */
  @Command
  fun ready(invoke: Invoke) {
    val granted = Build.VERSION.SDK_INT < Build.VERSION_CODES.S || getPermissionState("bluetooth") == PermissionState.GRANTED
    invoke.resolve(JSObject().put("granted", granted).put("enabled", adapter?.isEnabled == true))
  }

  /** The radios offering Icom's service nearby, after looking for `seconds`. */
  @Command
  fun scan(invoke: Invoke) {
    val args = invoke.parseArgs(ScanArgs::class.java)
    val scanner = adapter?.bluetoothLeScanner ?: return invoke.reject("Bluetooth is off: turn it on, then try again")
    val found = LinkedHashMap<String, String>()
    val callback = object : ScanCallback() {
      override fun onScanResult(callbackType: Int, result: ScanResult) {
        val name = result.scanRecord?.deviceName ?: result.device.name ?: ""
        synchronized(found) { found[result.device.address] = name }
      }
    }
    val filters = listOf(ScanFilter.Builder().setServiceUuid(ParcelUuid(SERVICE)).build())
    val settings = ScanSettings.Builder().setScanMode(ScanSettings.SCAN_MODE_LOW_LATENCY).build()
    try {
      scanner.startScan(filters, settings, callback)
    } catch (e: Exception) {
      return invoke.reject("Couldn't look for radios: ${e.message}")
    }
    main.postDelayed({
      try {
        scanner.stopScan(callback)
      } catch (_: Exception) {
      }
      val list = JSArray()
      // Radios paired before are offered too: a radio connected to another device isn't advertising.
      adapter?.bondedDevices?.forEach { d -> synchronized(found) { found.putIfAbsent(d.address, d.name ?: "") } }
      synchronized(found) { found.forEach { (address, name) -> list.put(JSObject().put("address", address).put("name", name)) } }
      invoke.resolve(JSObject().put("devices", list))
    }, args.seconds.coerceIn(1, 20) * 1000L)
  }

  /** Connect to the radio at `address`: its service found, notifications on. Resolved once it's ready for bytes. */
  @Command
  fun connect(invoke: Invoke) {
    val args = invoke.parseArgs(ConnectArgs::class.java)
    val device: BluetoothDevice = try {
      adapter?.getRemoteDevice(args.address) ?: return invoke.reject("Bluetooth is off: turn it on, then try again")
    } catch (e: IllegalArgumentException) {
      return invoke.reject("${args.address} isn't a Bluetooth address")
    }
    // A connect still under way is given up for this one, and told so: left pending, its caller waited for ever.
    pendingConnect?.let {
      pendingConnect = null
      it.reject("Connecting again")
    }
    close()
    pendingConnect = invoke
    connecting = device
    tries = 1
    // This connect's own timeout: one made since (choosing the radio again, after Forget) has its own. Checking only
    // that a connect was pending, an earlier one's timer closed the later connection mid-way.
    main.postDelayed({
      if (pendingConnect === invoke) {
        pendingConnect = null
        close()
        invoke.reject("The radio didn't answer over Bluetooth: is its Bluetooth on, and in range?")
      }
    }, CONNECT_TIMEOUT_MS)
    gatt = device.connectGatt(activity, false, callback, BluetoothDevice.TRANSPORT_LE)
  }

  /** Bytes for the radio, sent in turn (each write waits for the last), in pieces the connection takes. */
  @Command
  fun write(invoke: Invoke) {
    val args = invoke.parseArgs(WriteArgs::class.java)
    if (!connected) return invoke.reject("The radio isn't connected over Bluetooth")
    val bytes = Base64.decode(args.data, Base64.DEFAULT)
    val piece = (mtu - 3).coerceAtLeast(20)
    synchronized(outbox) {
      var i = 0
      while (i < bytes.size) {
        outbox.addLast(bytes.copyOfRange(i, minOf(i + piece, bytes.size)))
        i += piece
      }
    }
    pump()
    invoke.resolve()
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
  fun disconnect(invoke: Invoke) {
    close()
    invoke.resolve()
  }

  private fun close() {
    connected = false
    characteristic = null
    synchronized(outbox) {
      outbox.clear()
      writing = false
      refused = 0
    }
    gatt?.let {
      try {
        it.disconnect()
        it.close()
      } catch (_: Exception) {
      }
    }
    gatt = null
  }

  private fun pump() {
    val g = gatt ?: return
    val c = characteristic ?: return
    val next = synchronized(outbox) {
      if (writing) return
      outbox.removeFirstOrNull()?.also { writing = true }
    } ?: return
    val type =
      if (c.properties and BluetoothGattCharacteristic.PROPERTY_WRITE != 0) BluetoothGattCharacteristic.WRITE_TYPE_DEFAULT
      else BluetoothGattCharacteristic.WRITE_TYPE_NO_RESPONSE
    val ok = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
      g.writeCharacteristic(c, next, type) == BluetoothGatt.GATT_SUCCESS
    } else {
      @Suppress("DEPRECATION")
      c.writeType = type
      @Suppress("DEPRECATION")
      c.value = next
      @Suppress("DEPRECATION")
      g.writeCharacteristic(c)
    }
    if (!ok) {
      // Android was busy (a write or a read still going): the piece goes back to the head of the queue and is tried
      // again shortly. Dropped, a CI-V command lost its bytes and the radio never answered it.
      synchronized(outbox) {
        writing = false
        if (refused++ < 20) outbox.addFirst(next) else refused = 0
      }
      if (refused > 0) main.postDelayed({ pump() }, 15)
    } else if (type == BluetoothGattCharacteristic.WRITE_TYPE_NO_RESPONSE && Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) {
      // Without a response there's no onCharacteristicWrite on older versions: the next goes now.
      synchronized(outbox) {
        writing = false
        refused = 0
      }
      main.post { pump() }
    }
  }

  private fun received(value: ByteArray) {
    synchronized(inbox) { inbox.write(value) }
  }

  private fun fail(message: String) {
    pendingConnect?.let {
      pendingConnect = null
      it.reject(message)
    }
    close()
  }

  private val callback = object : BluetoothGattCallback() {
    override fun onConnectionStateChange(g: BluetoothGatt, status: Int, newState: Int) {
      if (newState == BluetoothProfile.STATE_CONNECTED) {
        // Quick answers from the radio while it's in use, then a bigger packet, so a whole CI-V message goes in one,
        // then the service.
        g.requestConnectionPriority(BluetoothGatt.CONNECTION_PRIORITY_HIGH)
        if (!g.requestMtu(185)) g.discoverServices()
      } else if (newState == BluetoothProfile.STATE_DISCONNECTED) {
        connected = false
        val device = connecting
        // Still connecting, and dropped before it was ready (status 133 and the like): closed and tried again, twice.
        if (pendingConnect != null && device != null && tries < 3) {
          main.post {
            try {
              g.close()
            } catch (_: Exception) {
            }
            if (gatt === g) gatt = null
            main.postDelayed({
              if (pendingConnect != null) {
                tries++
                gatt = device.connectGatt(activity, false, this, BluetoothDevice.TRANSPORT_LE)
              }
            }, 700)
          }
        } else {
          main.post { fail("The radio disconnected (Bluetooth status $status)") }
        }
      }
    }

    override fun onMtuChanged(g: BluetoothGatt, newMtu: Int, status: Int) {
      if (status == BluetoothGatt.GATT_SUCCESS) mtu = newMtu
      g.discoverServices()
    }

    override fun onServicesDiscovered(g: BluetoothGatt, status: Int) {
      val c = g.getService(SERVICE)?.getCharacteristic(CHARACTERISTIC)
      if (c == null) {
        main.post { fail("That isn't an Icom radio's Bluetooth: its serial service wasn't there") }
        return
      }
      characteristic = c
      g.setCharacteristicNotification(c, true)
      val d = c.getDescriptor(NOTIFICATIONS)
      if (d == null) {
        ready()
        return
      }
      val on = BluetoothGattDescriptor.ENABLE_NOTIFICATION_VALUE
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
        g.writeDescriptor(d, on)
      } else {
        @Suppress("DEPRECATION")
        d.value = on
        @Suppress("DEPRECATION")
        g.writeDescriptor(d)
      }
    }

    override fun onDescriptorWrite(g: BluetoothGatt, d: BluetoothGattDescriptor, status: Int) {
      if (d.uuid == NOTIFICATIONS) ready()
    }

    override fun onCharacteristicWrite(g: BluetoothGatt, c: BluetoothGattCharacteristic, status: Int) {
      synchronized(outbox) {
        writing = false
        refused = 0
      }
      main.post { pump() }
    }

    override fun onCharacteristicChanged(g: BluetoothGatt, c: BluetoothGattCharacteristic, value: ByteArray) {
      if (c.uuid == CHARACTERISTIC) received(value)
    }

    @Deprecated("Before Android 13")
    override fun onCharacteristicChanged(g: BluetoothGatt, c: BluetoothGattCharacteristic) {
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) return
      @Suppress("DEPRECATION")
      if (c.uuid == CHARACTERISTIC) c.value?.let { received(it) }
    }
  }

  private fun ready() {
    connected = true
    main.post {
      pendingConnect?.let {
        pendingConnect = null
        it.resolve(JSObject().put("mtu", mtu))
      }
    }
  }
}
