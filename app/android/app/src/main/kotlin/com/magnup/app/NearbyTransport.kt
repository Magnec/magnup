package com.magnup.app

import android.Manifest
import android.annotation.SuppressLint
import android.app.Activity
import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothManager
import android.bluetooth.BluetoothServerSocket
import android.bluetooth.BluetoothSocket
import android.bluetooth.le.AdvertiseCallback
import android.bluetooth.le.AdvertiseData
import android.bluetooth.le.AdvertiseSettings
import android.bluetooth.le.ScanCallback
import android.bluetooth.le.ScanFilter
import android.bluetooth.le.ScanResult
import android.bluetooth.le.ScanSettings
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.location.Location
import android.location.LocationManager
import android.net.wifi.WifiManager
import android.net.wifi.p2p.WifiP2pConfig
import android.net.wifi.p2p.WifiP2pDevice
import android.net.wifi.p2p.WifiP2pInfo
import android.net.wifi.p2p.WifiP2pManager
import android.net.wifi.p2p.nsd.WifiP2pDnsSdServiceInfo
import android.net.wifi.p2p.nsd.WifiP2pDnsSdServiceRequest
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.ParcelUuid
import android.util.Base64
import android.util.Log
import io.flutter.plugin.common.EventChannel
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import java.io.IOException
import java.security.SecureRandom
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicInteger

/**
 * Yakındakiler on Android (karar 0051 §A): the ways phones find and reach each other
 * without internet. Only Android's own APIs (no Google Play services, karar 0049).
 *
 * - **Bluetooth LE** (Android 10+): every phone advertises the Magnup service with the
 *   number (PSM) of its L2CAP channel and a random token; phones that see each other open
 *   an *insecure* L2CAP connection-oriented channel (no pairing; Magnup checks identities
 *   itself with signatures). The one with the smaller token dials; after 12 seconds the
 *   other one dials too. Bytes are passed to Dart unchanged; the Rust core frames them.
 * - **Wi-Fi Direct**: a DNS-SD service `_magnup._tcp` is announced and looked for; a phone
 *   that finds one invites it into a group (Android may ask the other person to accept).
 *   Once the group is formed, Dart is told the group owner's address and the Rust core
 *   dials it over TCP (port 47475), as on a normal Wi-Fi.
 * - **Same Wi-Fi**: the Rust core does the work; here only a multicast lock is held so
 *   the phone hears the UDP beacons.
 *
 * Channel `magnup/nearby`: start {bluetooth, wifiDirect, lan, active}, stop, duty {active},
 * write {link, data}, close {link}, permissions, location {precise}.
 * Events on `magnup/nearby/events`: open {link, transport, rssi}, data {link, data},
 * close {link}, rssi {link, rssi}, p2p {owner, address, port}, state {...}.
 */
class NearbyTransport(private val activity: Activity) : EventChannel.StreamHandler {
    companion object {
        private const val TAG = "MagnupNearby"
        /** The Magnup Yakındakiler service ("magnup-nearby01" as a UUID). */
        val SERVICE: UUID = UUID.fromString("6d61676e-7570-4e65-6172-627930303031")
        const val PERMISSION_REQUEST = 5101
        private const val DIAL_ANYWAY_MS = 12_000L
        /** Bluetooth channels at a time (accepted + dialled), per device, dials, addresses remembered. */
        private const val MAX_LINKS = 8
        private const val MAX_PER_DEVICE = 2
        private const val MAX_DIALS = 4
        private const val MAX_SEEN = 256
        private const val TCP_PORT = 47475
    }

    private val ctx: Context = activity.applicationContext
    private val main = Handler(Looper.getMainLooper())
    private var sink: EventChannel.EventSink? = null
    private val token = ByteArray(4).also { SecureRandom().nextBytes(it) }
    private val nextId = AtomicInteger(1)

    private var wantBluetooth = false
    private var wantWifiDirect = false
    private var wantLan = false
    private var active = true
    private var running = false

    // ---- Bluetooth
    private var server: BluetoothServerSocket? = null
    private var psm = 0
    private var advertising = false
    private var scanning = false
    /** When scans were started (Android allows 5 in 30 s per app). */
    private val scanStarts = ArrayDeque<Long>()
    private val restartLater = Runnable { if (running) restartRadio() }
    private val scanStopLater = Runnable { adapter()?.let { stopScan(it) } }
    private val scanAgainLater = Runnable { if (running) adapter()?.let { scanCycle(it) } }
    private val links = ConcurrentHashMap<String, BluetoothSocket>()
    private val writers = ConcurrentHashMap<String, java.util.concurrent.ExecutorService>()
    /** Bluetooth address → link id, and when each address was first seen. */
    private val byAddress = ConcurrentHashMap<String, String>()
    private val firstSeen = ConcurrentHashMap<String, Long>()
    private val dialing = ConcurrentHashMap.newKeySet<String>()

    // ---- Wi-Fi Direct
    private var p2p: WifiP2pManager? = null
    private var p2pChannel: WifiP2pManager.Channel? = null
    private var p2pReceiver: BroadcastReceiver? = null
    private var inGroup = false

    // ---- same Wi-Fi
    private var multicast: WifiManager.MulticastLock? = null

    private var pendingPermission: MethodChannel.Result? = null

    override fun onListen(arguments: Any?, events: EventChannel.EventSink?) {
        sink = events
    }

    override fun onCancel(arguments: Any?) {
        sink = null
    }

    private fun emit(map: Map<String, Any?>) {
        main.post { sink?.success(map) }
    }

    fun handle(call: MethodCall, result: MethodChannel.Result) {
        when (call.method) {
            "start" -> {
                wantBluetooth = call.argument<Boolean>("bluetooth") ?: true
                wantWifiDirect = call.argument<Boolean>("wifiDirect") ?: true
                wantLan = call.argument<Boolean>("lan") ?: true
                active = call.argument<Boolean>("active") ?: true
                result.success(start())
            }
            "stop" -> {
                stop()
                result.success(true)
            }
            "duty" -> {
                val now = call.argument<Boolean>("active") ?: false
                // Screen on/off can flip quickly; Android refuses more than 5 scan starts in
                // 30 s, so the radio restarts once things settle, and only on a real change.
                if (now != active) {
                    active = now
                    main.removeCallbacks(restartLater)
                    if (running) main.postDelayed(restartLater, 1500)
                }
                result.success(true)
            }
            "write" -> {
                val link = call.argument<String>("link") ?: ""
                val data = Base64.decode(call.argument<String>("data") ?: "", Base64.NO_WRAP)
                write(link, data)
                result.success(true)
            }
            "close" -> {
                closeLink(call.argument<String>("link") ?: "", false)
                result.success(true)
            }
            "permissions" -> requestPermissions(result)
            "location" -> result.success(location(call.argument<Boolean>("precise") ?: false))
            else -> result.notImplemented()
        }
    }

    // ---------------------------------------------------------------- permissions

    /** What Bluetooth and Wi-Fi Direct need on this Android version. */
    private fun needed(): List<String> {
        val out = mutableListOf<String>()
        if (wantBluetooth) {
            if (Build.VERSION.SDK_INT >= 31) {
                out += listOf(Manifest.permission.BLUETOOTH_SCAN, Manifest.permission.BLUETOOTH_ADVERTISE, Manifest.permission.BLUETOOTH_CONNECT)
            } else {
                out += Manifest.permission.ACCESS_FINE_LOCATION
            }
        }
        if (wantWifiDirect) {
            if (Build.VERSION.SDK_INT >= 33) out += Manifest.permission.NEARBY_WIFI_DEVICES
            else out += Manifest.permission.ACCESS_FINE_LOCATION
        }
        return out.distinct()
    }

    private fun missing(): List<String> = needed().filter { ctx.checkSelfPermission(it) != PackageManager.PERMISSION_GRANTED }

    private fun has(p: String) = ctx.checkSelfPermission(p) == PackageManager.PERMISSION_GRANTED

    private fun requestPermissions(result: MethodChannel.Result) {
        val m = missing()
        if (m.isEmpty()) {
            result.success(mapOf("missing" to emptyList<String>()))
            return
        }
        pendingPermission = result
        activity.requestPermissions(m.toTypedArray(), PERMISSION_REQUEST)
    }

    fun onPermissionResult(requestCode: Int) {
        if (requestCode != PERMISSION_REQUEST) return
        pendingPermission?.success(mapOf("missing" to missing()))
        pendingPermission = null
    }

    // ---------------------------------------------------------------- start / stop

    private fun start(): Map<String, Any?> {
        stop()
        running = true
        val state = mutableMapOf<String, Any?>("missing" to missing())
        if (wantLan || wantWifiDirect) {
            val wm = ctx.getSystemService(Context.WIFI_SERVICE) as WifiManager
            multicast = wm.createMulticastLock("magnup-nearby").apply {
                setReferenceCounted(false)
                try { acquire() } catch (e: Exception) { Log.w(TAG, "multicast lock: $e") }
            }
        }
        if (wantBluetooth) {
            if (Build.VERSION.SDK_INT < 29) {
                state["bluetooth_unsupported"] = true
            } else {
                val adapter = adapter()
                if (adapter == null) state["bluetooth_unsupported"] = true
                else if (!adapter.isEnabled) state["bluetooth_off"] = true
                else if (missing().isEmpty()) startBluetooth(adapter)
            }
        }
        if (wantWifiDirect && missing().isEmpty()) startWifiDirect(state)
        return state
    }

    fun stop() {
        running = false
        main.removeCallbacksAndMessages(null)
        stopBluetooth()
        stopWifiDirect()
        multicast?.let { try { if (it.isHeld) it.release() } catch (_: Exception) {} }
        multicast = null
    }

    private fun restartRadio() {
        val a = adapter() ?: return
        if (wantBluetooth && Build.VERSION.SDK_INT >= 29 && a.isEnabled && missing().isEmpty()) {
            stopScan(a)
            stopAdvertising(a)
            advertise(a)
            scanCycle(a)
        }
        if (wantWifiDirect && !inGroup) main.post { discoverP2p() }
    }

    private fun adapter(): BluetoothAdapter? = (ctx.getSystemService(Context.BLUETOOTH_SERVICE) as? BluetoothManager)?.adapter

    // ---------------------------------------------------------------- Bluetooth LE + L2CAP

    @SuppressLint("MissingPermission", "NewApi")
    private fun startBluetooth(a: BluetoothAdapter) {
        try {
            val s = a.listenUsingInsecureL2capChannel()
            server = s
            psm = s.psm
            Thread({
                while (running && server === s) {
                    val sock = try { s.accept() } catch (e: IOException) { break }
                    attach(sock, "bluetooth", null)
                }
            }, "magnup-l2cap-accept").start()
        } catch (e: Exception) {
            Log.w(TAG, "L2CAP: $e")
            emit(mapOf("type" to "state", "bluetooth_error" to (e.message ?: "l2cap")))
            return
        }
        advertise(a)
        scanCycle(a)
    }

    private val advertiseCallback = object : AdvertiseCallback() {
        override fun onStartFailure(errorCode: Int) {
            advertising = false
            emit(mapOf("type" to "state", "advertise_error" to errorCode))
        }
    }

    @SuppressLint("MissingPermission")
    private fun advertise(a: BluetoothAdapter) {
        val adv = a.bluetoothLeAdvertiser ?: return
        // 2 bytes PSM + 4 bytes token, as service data under the Magnup UUID: fits the
        // 31-byte legacy advertisement without the name.
        val data = byteArrayOf((psm shr 8).toByte(), psm.toByte()) + token
        val settings = AdvertiseSettings.Builder()
            .setAdvertiseMode(if (active) AdvertiseSettings.ADVERTISE_MODE_BALANCED else AdvertiseSettings.ADVERTISE_MODE_LOW_POWER)
            .setTxPowerLevel(AdvertiseSettings.ADVERTISE_TX_POWER_HIGH)
            .setConnectable(false)
            .build()
        val ad = AdvertiseData.Builder().setIncludeDeviceName(false).setIncludeTxPowerLevel(false)
            .addServiceData(ParcelUuid(SERVICE), data).build()
        try {
            adv.startAdvertising(settings, ad, advertiseCallback)
            advertising = true
        } catch (e: Exception) {
            Log.w(TAG, "advertise: $e")
        }
    }

    @SuppressLint("MissingPermission")
    private fun stopAdvertising(a: BluetoothAdapter) {
        if (!advertising) return
        try { a.bluetoothLeAdvertiser?.stopAdvertising(advertiseCallback) } catch (_: Exception) {}
        advertising = false
    }

    private val scanCallback = object : ScanCallback() {
        override fun onScanResult(callbackType: Int, result: ScanResult) = seen(result)
        override fun onBatchScanResults(results: MutableList<ScanResult>) = results.forEach { seen(it) }
        override fun onScanFailed(errorCode: Int) {
            scanning = false
            emit(mapOf("type" to "state", "scan_error" to errorCode))
        }
    }

    /** Scans all the time while the screen is open; otherwise 10 s every minute (battery). */
    @SuppressLint("MissingPermission")
    private fun scanCycle(a: BluetoothAdapter) {
        if (!running) return
        // One cycle at a time: an earlier one's pending stop/restart is dropped.
        main.removeCallbacks(scanStopLater)
        main.removeCallbacks(scanAgainLater)
        val now = android.os.SystemClock.elapsedRealtime()
        while (scanStarts.isNotEmpty() && now - scanStarts.first() > 30_000) scanStarts.removeFirst()
        if (scanStarts.size >= 4) {
            // Close to Android's limit: try again when the oldest start is 30 s old.
            main.postDelayed(scanAgainLater, 30_000 - (now - scanStarts.first()) + 500)
            return
        }
        val scanner = a.bluetoothLeScanner ?: return
        val filters = listOf(ScanFilter.Builder().setServiceData(ParcelUuid(SERVICE), byteArrayOf()).build())
        val settings = ScanSettings.Builder()
            .setScanMode(if (active) ScanSettings.SCAN_MODE_LOW_LATENCY else ScanSettings.SCAN_MODE_LOW_POWER)
            .build()
        try {
            if (scanning) stopScan(a)
            scanner.startScan(filters, settings, scanCallback)
            scanStarts.addLast(now)
            scanning = true
        } catch (e: Exception) {
            Log.w(TAG, "scan: $e")
            return
        }
        if (!active) {
            main.postDelayed(scanStopLater, 10_000)
            main.postDelayed(scanAgainLater, 60_000)
        }
    }

    @SuppressLint("MissingPermission")
    private fun stopScan(a: BluetoothAdapter) {
        if (!scanning) return
        try { a.bluetoothLeScanner?.stopScan(scanCallback) } catch (_: Exception) {}
        scanning = false
    }

    @SuppressLint("MissingPermission", "NewApi")
    private fun seen(r: ScanResult) {
        val data = r.scanRecord?.getServiceData(ParcelUuid(SERVICE)) ?: return
        if (data.size < 6) return
        val addr = r.device.address
        byAddress[addr]?.let { link ->
            emit(mapOf("type" to "rssi", "link" to link, "rssi" to r.rssi))
            return
        }
        val theirPsm = ((data[0].toInt() and 0xff) shl 8) or (data[1].toInt() and 0xff)
        val theirs = data.copyOfRange(2, 6)
        if (theirs.contentEquals(token)) return
        val now = System.currentTimeMillis()
        // Spoofed advertisements from many addresses must not grow this without bound.
        if (firstSeen.size > MAX_SEEN && !firstSeen.containsKey(addr)) firstSeen.clear()
        val first = firstSeen.getOrPut(addr) { now }
        val iDial = compare(token, theirs) < 0 || now - first > DIAL_ANYWAY_MS
        // A few links and dials at a time: each holds a thread and a Bluetooth channel.
        if (!iDial || dialing.size >= MAX_DIALS || links.size + dialing.size >= MAX_LINKS || !dialing.add(addr)) return
        Thread({
            var sock: BluetoothSocket? = null
            try {
                sock = r.device.createInsecureL2capChannel(theirPsm)
                sock.connect()
                attach(sock, "bluetooth", r.rssi)
            } catch (e: Exception) {
                Log.i(TAG, "dial $addr: $e")
                // A failed connect leaves the socket open (and its file descriptor held).
                try { sock?.close() } catch (_: Exception) {}
            } finally {
                main.postDelayed({ dialing.remove(addr) }, 3000)
            }
        }, "magnup-l2cap-dial").start()
    }

    private fun compare(a: ByteArray, b: ByteArray): Int {
        for (i in a.indices) {
            val d = (a[i].toInt() and 0xff) - (b[i].toInt() and 0xff)
            if (d != 0) return d
        }
        return 0
    }

    /** A connected channel: register it with Dart and pump its bytes. */
    @SuppressLint("MissingPermission")
    private fun attach(sock: BluetoothSocket, transport: String, rssi: Int?) {
        val addr = try { sock.remoteDevice.address } catch (_: Exception) { "" }
        // Before the peer is known (the core checks who it is), only a few channels in all
        // and per device: nearby strangers cannot use up threads and Bluetooth channels.
        val fromSame = links.values.count { l -> try { l.remoteDevice.address == addr } catch (_: Exception) { false } }
        if (links.size >= MAX_LINKS || (addr.isNotEmpty() && fromSame >= MAX_PER_DEVICE)) {
            try { sock.close() } catch (_: Exception) {}
            return
        }
        val id = "bt-${nextId.getAndIncrement()}"
        links[id] = sock
        if (addr.isNotEmpty()) byAddress[addr] = id
        writers[id] = Executors.newSingleThreadExecutor()
        emit(mapOf("type" to "open", "link" to id, "transport" to transport, "rssi" to rssi))
        Thread({
            val buf = ByteArray(8192)
            try {
                val input = sock.inputStream
                while (true) {
                    val n = input.read(buf)
                    if (n < 0) break
                    if (n > 0) emit(mapOf("type" to "data", "link" to id, "data" to Base64.encodeToString(buf, 0, n, Base64.NO_WRAP)))
                }
            } catch (_: IOException) {
            }
            closeLink(id, true)
        }, "magnup-l2cap-read").start()
    }

    private fun write(link: String, data: ByteArray) {
        val sock = links[link] ?: return
        writers[link]?.execute {
            try {
                sock.outputStream.write(data)
                sock.outputStream.flush()
            } catch (_: IOException) {
                closeLink(link, true)
            }
        }
    }

    private fun closeLink(link: String, tell: Boolean) {
        val sock = links.remove(link) ?: return
        byAddress.entries.removeIf { it.value == link }
        writers.remove(link)?.shutdown()
        try { sock.close() } catch (_: Exception) {}
        if (tell) emit(mapOf("type" to "close", "link" to link))
    }

    private fun stopBluetooth() {
        val a = adapter()
        if (a != null) {
            stopScan(a)
            stopAdvertising(a)
        }
        try { server?.close() } catch (_: Exception) {}
        server = null
        for (id in links.keys.toList()) closeLink(id, true)
        firstSeen.clear()
        dialing.clear()
    }

    // ---------------------------------------------------------------- Wi-Fi Direct

    @SuppressLint("MissingPermission")
    private fun startWifiDirect(state: MutableMap<String, Any?>) {
        val m = ctx.getSystemService(Context.WIFI_P2P_SERVICE) as? WifiP2pManager
        if (m == null) {
            state["wifi_direct_unsupported"] = true
            return
        }
        p2p = m
        val ch = m.initialize(ctx, Looper.getMainLooper(), null)
        p2pChannel = ch
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(c: Context, i: Intent) {
                if (i.action == WifiP2pManager.WIFI_P2P_CONNECTION_CHANGED_ACTION) {
                    m.requestConnectionInfo(ch) { info: WifiP2pInfo? -> onGroup(info) }
                }
            }
        }
        p2pReceiver = receiver
        val filter = IntentFilter(WifiP2pManager.WIFI_P2P_CONNECTION_CHANGED_ACTION)
        if (Build.VERSION.SDK_INT >= 33) ctx.registerReceiver(receiver, filter, Context.RECEIVER_NOT_EXPORTED)
        else ctx.registerReceiver(receiver, filter)
        // Announce Magnup, then look for others.
        val info = WifiP2pDnsSdServiceInfo.newInstance("magnup", "_magnup._tcp", mapOf("v" to "1", "t" to Base64.encodeToString(token, Base64.NO_WRAP)))
        try {
            m.addLocalService(ch, info, null)
        } catch (e: Exception) {
            Log.w(TAG, "p2p service: $e")
        }
        m.setDnsSdResponseListeners(ch, null) { domain, record, device ->
            if (domain.contains("_magnup._tcp")) found(device, record["t"])
        }
        discoverP2p()
    }

    @SuppressLint("MissingPermission")
    private fun discoverP2p() {
        val m = p2p ?: return
        val ch = p2pChannel ?: return
        if (!running || inGroup) return
        try {
            m.clearServiceRequests(ch, null)
            m.addServiceRequest(ch, WifiP2pDnsSdServiceRequest.newInstance(), null)
            m.discoverServices(ch, null)
        } catch (e: Exception) {
            Log.w(TAG, "p2p discover: $e")
        }
        // Again in a while (20 s on screen, 2 minutes otherwise).
        main.postDelayed({ discoverP2p() }, if (active) 20_000 else 120_000)
    }

    @SuppressLint("MissingPermission")
    private fun found(device: WifiP2pDevice, theirToken: String?) {
        val m = p2p ?: return
        val ch = p2pChannel ?: return
        if (inGroup || device.status == WifiP2pDevice.CONNECTED || device.status == WifiP2pDevice.INVITED) return
        // Only one side invites: the smaller token (both would otherwise ask the people).
        val theirs = try { Base64.decode(theirToken ?: "", Base64.NO_WRAP) } catch (_: Exception) { ByteArray(0) }
        if (theirs.size == 4 && compare(token, theirs) > 0) return
        val config = WifiP2pConfig().apply { deviceAddress = device.deviceAddress }
        try {
            m.connect(ch, config, null)
        } catch (e: Exception) {
            Log.w(TAG, "p2p connect: $e")
        }
    }

    private fun onGroup(info: WifiP2pInfo?) {
        if (info == null || !info.groupFormed) {
            inGroup = false
            return
        }
        inGroup = true
        emit(mapOf("type" to "p2p", "owner" to info.isGroupOwner, "address" to info.groupOwnerAddress?.hostAddress, "port" to TCP_PORT))
    }

    @SuppressLint("MissingPermission")
    private fun stopWifiDirect() {
        val m = p2p
        val ch = p2pChannel
        if (m != null && ch != null) {
            try { m.clearLocalServices(ch, null) } catch (_: Exception) {}
            try { m.clearServiceRequests(ch, null) } catch (_: Exception) {}
            try { m.stopPeerDiscovery(ch, null) } catch (_: Exception) {}
            if (inGroup) try { m.removeGroup(ch, null) } catch (_: Exception) {}
        }
        p2pReceiver?.let { try { ctx.unregisterReceiver(it) } catch (_: Exception) {} }
        p2pReceiver = null
        p2p = null
        p2pChannel = null
        inGroup = false
    }

    // ---------------------------------------------------------------- location (Güvendeyim)

    /** The last known position, if the person allowed location. Null otherwise. */
    @SuppressLint("MissingPermission")
    private fun location(precise: Boolean): Map<String, Any?>? {
        val fine = has(Manifest.permission.ACCESS_FINE_LOCATION)
        val coarse = has(Manifest.permission.ACCESS_COARSE_LOCATION)
        if (!fine && !coarse) {
            activity.requestPermissions(
                if (precise) arrayOf(Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION)
                else arrayOf(Manifest.permission.ACCESS_COARSE_LOCATION),
                PERMISSION_REQUEST + 1,
            )
            return null
        }
        val lm = ctx.getSystemService(Context.LOCATION_SERVICE) as LocationManager
        var best: Location? = null
        for (p in lm.getProviders(true)) {
            val l = try { lm.getLastKnownLocation(p) } catch (_: Exception) { null } ?: continue
            if (best == null || l.time > best.time) best = l
        }
        val l = best ?: return null
        return mapOf("lat" to l.latitude, "lon" to l.longitude, "acc" to l.accuracy.toInt())
    }
}
