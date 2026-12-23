package com.magnup.app

import android.Manifest
import android.app.NotificationManager
import android.content.Intent
import android.content.pm.PackageManager
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.net.ConnectivityManager
import android.net.Network
import android.os.Build
import android.os.Bundle
import android.os.PowerManager
import android.view.WindowManager
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.EventChannel
import io.flutter.plugin.common.MethodChannel

/**
 * The Flutter screen, plus the `magnup/android` channel:
 *  - service.start {title, text, voice} / service.stop: the foreground service that keeps
 *    the connection (karar 0040: "always connected" or while in a voice room)
 *  - battery.ask: opens the "ignore battery optimisation" screen for this app
 *  - service.start {…, screen}: also of type "mediaProjection" while the screen is shared
 *  - screenAudio.start / screenAudio.stop / screenAudio.mic {open}: the phone's sound with
 *    the screen share (Android 10+, karar 0050 §H, see ScreenAudio)
 *  - service.start {…, nearby}: also of type "connectedDevice" while Yakındakiler is on
 *  - service.start {…, ptt}: "Telsiz: #kanal" with a stop button (karar 0051 §B); the
 *    button calls `ptt.stop` back on this channel
 *  - audio.focus {on} -> granted: while a telsiz clip plays, other apps lower their sound
 *    (transient focus, "may duck"); a refused request is not kept; losing the focus (a call)
 *    calls `ptt.focusLost {transient}` back and getting it back `ptt.focusGained`
 *  - locale {tag}: the language chosen in Settings (null: the device's), for the texts the
 *    Android side shows on its own (AppLocale)
 *
 * Calls (karar 0053 §B, see IncomingCall):
 *  - call.launch -> {action, type, call_id, from, from_name, video, server} | null: the app was
 *    opened by the incoming call notification; asked once by the Flutter side at start.
 *    While it runs, a notification button calls `call.action {…}` back instead.
 *  - call.show {type, call_id, …, account?} / call.cancel {id}: the incoming call notification
 *  - call.keys {keys: {account: call key}}: the call keys call pushes are checked with (4.1)
 *  - lockscreen {on}: show over the lock screen and turn the screen on (a call rings/runs)
 *  - proximity {on}: earpiece audio calls turn the screen off near the ear
 *  - fsi.allowed -> bool / fsi.ask: Android 14+ full-screen intent permission
 *  - perm.bluetooth -> granted: asks for BLUETOOTH_CONNECT (headsets in calls, Android 12+)
 *  - task.back: back behind other apps (declined from the notification)
 *  - calls back `net.changed` when the phone's default network changes (Wi-Fi ↔ mobile)
 *
 * and `magnup/nearby` + `magnup/nearby/events`: Yakındakiler (karar 0051 §A, NearbyTransport).
 */
class MainActivity : FlutterActivity() {
    private var nearby: NearbyTransport? = null
    private var focus: AudioFocusRequest? = null
    private var channel: MethodChannel? = null
    private var launchCall: HashMap<String, String>? = null
    private var proximity: PowerManager.WakeLock? = null
    private var netCallback: ConnectivityManager.NetworkCallback? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        IncomingCall.fromIntent(this, intent)?.let { onCallIntent(it, running = false) }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        IncomingCall.fromIntent(this, intent)?.let { onCallIntent(it, running = true) }
    }

    /** Opened by the incoming call notification (or one of its buttons). */
    private fun onCallIntent(call: HashMap<String, String>, running: Boolean) {
        call["call_id"]?.let { IncomingCall.cancel(this, it) }
        showOverLock(true)
        // Only once: a later recreation of the activity must not answer again.
        intent?.removeExtra(IncomingCall.EXTRA_ACTION)
        val ch = channel
        if (running && ch != null) ch.invokeMethod("call.action", call) else launchCall = call
    }

    private fun showOverLock(on: Boolean) {
        if (Build.VERSION.SDK_INT >= 27) {
            setShowWhenLocked(on)
            setTurnScreenOn(on)
        } else {
            @Suppress("DEPRECATION")
            val flags = WindowManager.LayoutParams.FLAG_SHOW_WHEN_LOCKED or WindowManager.LayoutParams.FLAG_TURN_SCREEN_ON
            if (on) window.addFlags(flags) else window.clearFlags(flags)
        }
    }

    override fun onResume() {
        super.onResume()
        inFront = true
    }

    override fun onPause() {
        inFront = false
        super.onPause()
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        nearby?.onPermissionResult(requestCode)
    }

    override fun onDestroy() {
        nearby?.stop()
        proximity?.let { if (it.isHeld) it.release() }
        proximity = null
        netCallback?.let {
            try {
                (getSystemService(CONNECTIVITY_SERVICE) as ConnectivityManager).unregisterNetworkCallback(it)
            } catch (_: Exception) {
            }
        }
        netCallback = null
        channel = null
        super.onDestroy()
    }

    /** Tells the Flutter side when the default network changes, so a call repairs itself. */
    private fun watchNetwork(ch: MethodChannel) {
        val cm = getSystemService(CONNECTIVITY_SERVICE) as ConnectivityManager
        val cb = object : ConnectivityManager.NetworkCallback() {
            private var current: Network? = null
            private var first = true

            override fun onAvailable(network: Network) {
                val changed = !first && network != current
                first = false
                current = network
                if (changed) runOnUiThread { ch.invokeMethod("net.changed", null) }
            }

            override fun onLost(network: Network) {
                if (network == current) {
                    current = null
                    runOnUiThread { ch.invokeMethod("net.changed", null) }
                }
            }
        }
        try {
            cm.registerDefaultNetworkCallback(cb)
            netCallback = cb
        } catch (_: Exception) {
        }
    }

    override fun configureFlutterEngine(engine: FlutterEngine) {
        super.configureFlutterEngine(engine)
        val n = NearbyTransport(this)
        nearby = n
        MethodChannel(engine.dartExecutor.binaryMessenger, "magnup/nearby").setMethodCallHandler { call, result -> n.handle(call, result) }
        EventChannel(engine.dartExecutor.binaryMessenger, "magnup/nearby/events").setStreamHandler(n)
        val channel = MethodChannel(engine.dartExecutor.binaryMessenger, "magnup/android")
        this.channel = channel
        watchNetwork(channel)
        MagnupService.onPttStop = { runOnUiThread { channel.invokeMethod("ptt.stop", null) } }
        channel.setMethodCallHandler { call, result ->
            when (call.method) {
                "call.launch" -> {
                    result.success(launchCall)
                    launchCall = null
                }
                "call.show" -> {
                    val m = HashMap<String, String?>()
                    for (k in IncomingCall.FIELDS) m[k] = call.argument<Any>(k)?.toString()
                    IncomingCall.show(this, m, call.argument<String>("account"))
                    result.success(true)
                }
                "call.keys" -> {
                    val keys = HashMap<String, String>()
                    (call.argument<Map<*, *>>("keys") ?: emptyMap<Any, Any>()).forEach { (k, v) ->
                        if (k is String && v is String) keys[k] = v
                    }
                    IncomingCall.setKeys(this, keys)
                    result.success(true)
                }
                "call.cancel" -> {
                    call.argument<Any>("id")?.let { IncomingCall.cancel(this, it.toString()) }
                    result.success(true)
                }
                "lockscreen" -> {
                    showOverLock(call.argument<Boolean>("on") == true)
                    result.success(true)
                }
                "proximity" -> {
                    val pm = getSystemService(POWER_SERVICE) as PowerManager
                    if (call.argument<Boolean>("on") == true) {
                        if (proximity == null && pm.isWakeLockLevelSupported(PowerManager.PROXIMITY_SCREEN_OFF_WAKE_LOCK)) {
                            proximity = pm.newWakeLock(PowerManager.PROXIMITY_SCREEN_OFF_WAKE_LOCK, "magnup:proximity").apply {
                                setReferenceCounted(false)
                                acquire(4 * 60 * 60 * 1000L)
                            }
                        }
                    } else {
                        // The screen comes back once the phone leaves the ear.
                        proximity?.let { if (it.isHeld) it.release(PowerManager.RELEASE_FLAG_WAIT_FOR_NO_PROXIMITY) }
                        proximity = null
                    }
                    result.success(true)
                }
                "fsi.allowed" -> {
                    val nm = getSystemService(NOTIFICATION_SERVICE) as NotificationManager
                    result.success(if (Build.VERSION.SDK_INT >= 34) nm.canUseFullScreenIntent() else true)
                }
                "fsi.ask" -> {
                    try {
                        if (Build.VERSION.SDK_INT >= 34) {
                            startActivity(
                                Intent(android.provider.Settings.ACTION_MANAGE_APP_USE_FULL_SCREEN_INTENT)
                                    .setData(android.net.Uri.parse("package:$packageName"))
                            )
                        }
                        result.success(true)
                    } catch (e: Exception) {
                        result.success(false)
                    }
                }
                "perm.bluetooth" -> {
                    if (Build.VERSION.SDK_INT < 31) {
                        result.success(true)
                    } else if (checkSelfPermission(Manifest.permission.BLUETOOTH_CONNECT) == PackageManager.PERMISSION_GRANTED) {
                        result.success(true)
                    } else {
                        requestPermissions(arrayOf(Manifest.permission.BLUETOOTH_CONNECT), BLUETOOTH_REQUEST)
                        result.success(false)
                    }
                }
                "task.back" -> {
                    showOverLock(false)
                    moveTaskToBack(true)
                    result.success(true)
                }
                "service.start" -> {
                    val i = Intent(this, MagnupService::class.java)
                        .putExtra("title", call.argument<String>("title") ?: "Magnup")
                        .putExtra("text", call.argument<String>("text") ?: "")
                        .putExtra("voice", call.argument<Boolean>("voice") ?: false)
                        .putExtra("screen", call.argument<Boolean>("screen") ?: false)
                        .putExtra("nearby", call.argument<Boolean>("nearby") ?: false)
                        .putExtra("ptt", call.argument<Boolean>("ptt") ?: false)
                    try {
                        if (Build.VERSION.SDK_INT >= 26) startForegroundService(i) else startService(i)
                        result.success(true)
                    } catch (e: Exception) {
                        result.success(false)
                    }
                }
                "service.stop" -> {
                    stopService(Intent(this, MagnupService::class.java))
                    result.success(true)
                }
                "battery.ask" -> {
                    try {
                        startActivity(
                            Intent(android.provider.Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS)
                                .setData(android.net.Uri.parse("package:$packageName"))
                        )
                        result.success(true)
                    } catch (e: Exception) {
                        result.success(false)
                    }
                }
                "sdk" -> result.success(Build.VERSION.SDK_INT)
                "locale" -> {
                    AppLocale.set(this, call.argument<String>("tag"))
                    result.success(true)
                }
                "screenAudio.start" -> {
                    if (Build.VERSION.SDK_INT < 29) result.success("api") else result.success(ScreenAudio.start(this))
                }
                "screenAudio.stop" -> {
                    if (Build.VERSION.SDK_INT >= 29) ScreenAudio.stop()
                    result.success(true)
                }
                "screenAudio.mic" -> {
                    if (Build.VERSION.SDK_INT >= 29) ScreenAudio.micOpen = call.argument<Boolean>("open") ?: true
                    result.success(true)
                }
                "audio.focus" -> {
                    val am = getSystemService(AUDIO_SERVICE) as AudioManager
                    if (call.argument<Boolean>("on") == true) {
                        if (focus != null) {
                            result.success(true)
                        } else {
                            val req = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT_MAY_DUCK)
                                .setAudioAttributes(
                                    AudioAttributes.Builder()
                                        .setUsage(AudioAttributes.USAGE_MEDIA)
                                        .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
                                        .build()
                                )
                                .setOnAudioFocusChangeListener { change ->
                                    when (change) {
                                        // A call or another app: stop. After a transient loss the
                                        // request is kept, so the system tells us when it is back.
                                        AudioManager.AUDIOFOCUS_LOSS, AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> {
                                            val transient = change == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT
                                            runOnUiThread { channel.invokeMethod("ptt.focusLost", mapOf("transient" to transient)) }
                                        }
                                        AudioManager.AUDIOFOCUS_GAIN -> runOnUiThread { channel.invokeMethod("ptt.focusGained", null) }
                                    }
                                }
                                .build()
                            // Refused (for example during a call): nothing is kept, the app waits.
                            val granted = am.requestAudioFocus(req) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED
                            if (granted) focus = req
                            result.success(granted)
                        }
                    } else {
                        focus?.let { am.abandonAudioFocusRequest(it) }
                        focus = null
                        result.success(true)
                    }
                }
                "battery.ignored" -> {
                    val pm = getSystemService(POWER_SERVICE) as android.os.PowerManager
                    result.success(pm.isIgnoringBatteryOptimizations(packageName))
                }
                else -> result.notImplemented()
            }
        }
    }

    companion object {
        /** MainActivity is on screen: a call push then rings inside the app, not natively. */
        @Volatile
        var inFront = false

        private const val BLUETOOTH_REQUEST = 7301
    }
}
