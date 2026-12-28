package com.magnup.app

import android.app.NotificationManager
import android.content.Context
import android.content.Intent
import android.net.ConnectivityManager
import android.net.Network
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.embedding.engine.dart.DartExecutor
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel

/**
 * One Flutter engine for the whole process (4.2, karar 0061 §A.3).
 *
 * Before 4.2 the engine belonged to MainActivity and died with it. Swiping the app away
 * from the recent apps destroys the activity, but with "always connected" (or in a call)
 * the foreground service keeps the process, and the Rust core in it keeps its server
 * connections open. The server then saw the phone online, so it sent no call push, and
 * delivered `call.ringing` into the core's queue, which no Dart code read any more:
 * nothing rang, and message notifications stopped too.
 *
 * Now the engine outlives the activity: MainActivity takes it from here, and when the
 * activity goes, the Dart side keeps running (as long as the process lives) and the
 * `magnup/android` channel answers the calls that need no activity ([headless]):
 * the incoming call notification, call keys, the background service, the language.
 *
 * Since 4.2.1 Dart can also start without any activity ([startDart]): when Android
 * restarts the background service after it killed the process (or after a reboot or an
 * update, see [BootReceiver]), so "always connected" really stays connected, and when a
 * call is declined from its notification while the app is not running.
 */
object AppEngine {
    private var engine: FlutterEngine? = null
    private var net: ConnectivityManager.NetworkCallback? = null

    /** MainActivity shows the engine now (false: Dart runs without a screen). */
    @Volatile
    var attached = false

    /**
     * A call action (fields of [IncomingCall.fromIntent]) waiting for the Flutter side,
     * which asks for it once at start (`call.launch`).
     */
    private var pending: HashMap<String, String>? = null

    private const val PREFS = "magnup_engine"

    /** The service was last started for "always connected" (restarted after a reboot). */
    private const val KEEP = "keep_connected"

    fun keepConnected(ctx: Context): Boolean = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getBoolean(KEEP, false)

    private fun setKeepConnected(ctx: Context, on: Boolean) {
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putBoolean(KEEP, on).apply()
    }

    /**
     * Hands a call action to the Flutter side: at once when Dart runs, otherwise kept for
     * `call.launch` and Dart is started (in the background when no activity shows it).
     */
    fun deliver(ctx: Context, call: HashMap<String, String>) {
        val e = engine
        if (e != null && running()) {
            main.post { channel(e).invokeMethod("call.action", call) }
        } else {
            pending = call
            main.post { startDart(ctx) }
        }
    }

    /** A Telecom event for Dart (4.2.2, [MagnupTelecom]); dropped when Dart does not run. */
    fun telecomEvent(ctx: Context, args: HashMap<String, Any?>) {
        val e = engine ?: return
        if (!running()) return
        main.post { channel(e).invokeMethod("telecom.action", args) }
    }

    /** The keep-alive alarm went off (4.2.2, [KeepAlive]): Dart checks its connections. */
    fun keepAlive(ctx: Context) {
        val e = engine
        if (e != null && running()) {
            main.post { channel(e).invokeMethod("keepalive", null) }
        } else {
            main.post { startDart(ctx) }
        }
    }

    /** Keeps `call` for the Flutter side that is about to start (MainActivity opened). */
    fun keep(call: HashMap<String, String>) {
        pending = call
    }

    /**
     * Starts Dart in the process's engine without an activity (nothing on screen). The
     * Flutter side sees no activity (`engine.headless`) and behaves as in the background:
     * calls ring with the notification, connections follow "always connected".
     */
    fun startDart(ctx: Context) {
        if (running()) return
        try {
            val app = ctx.applicationContext
            val e = get(app)
            if (e.dartExecutor.isExecutingDart) return
            if (!attached) headless(app, e)
            watchNetwork(app, e)
            e.dartExecutor.executeDartEntrypoint(DartExecutor.DartEntrypoint.createDefault())
        } catch (_: Exception) {
            // Flutter could not start here; the next opening of the app starts it.
        }
    }

    /** The process's engine; made on first use (Dart starts when an activity shows it). */
    fun get(ctx: Context): FlutterEngine {
        engine?.let { return it }
        val e = FlutterEngine(ctx.applicationContext)
        engine = e
        e.addEngineLifecycleListener(object : FlutterEngine.EngineLifecycleListener {
            override fun onPreEngineRestart() {}

            override fun onEngineWillDestroy() {
                if (engine === e) engine = null
                stopWatching(ctx.applicationContext)
            }
        })
        return e
    }

    /** Is Dart already running in the process's engine (the app was open before)? */
    fun running(): Boolean = engine?.dartExecutor?.isExecutingDart == true

    fun channel(e: FlutterEngine) = MethodChannel(e.dartExecutor.binaryMessenger, "magnup/android")

    private val main = Handler(Looper.getMainLooper())

    /**
     * The phone's default network changed (Wi-Fi ↔ mobile): the Flutter side repairs a
     * call at once. Watched for the engine's lifetime, with or without an activity.
     */
    fun watchNetwork(ctx: Context, e: FlutterEngine) {
        if (net != null) return
        val cm = ctx.applicationContext.getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
        val ch = channel(e)
        val cb = object : ConnectivityManager.NetworkCallback() {
            private var current: Network? = null
            private var first = true

            override fun onAvailable(network: Network) {
                val changed = !first && network != current
                first = false
                current = network
                if (changed) main.post { ch.invokeMethod("net.changed", null) }
            }

            override fun onLost(network: Network) {
                if (network == current) {
                    current = null
                    main.post { ch.invokeMethod("net.changed", null) }
                }
            }
        }
        try {
            cm.registerDefaultNetworkCallback(cb)
            net = cb
        } catch (_: Exception) {
        }
    }

    private fun stopWatching(ctx: Context) {
        val cb = net ?: return
        net = null
        try {
            (ctx.getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager).unregisterNetworkCallback(cb)
        } catch (_: Exception) {
        }
    }

    /** The activity is gone but the engine stays: answer what needs no activity. */
    fun headless(ctx: Context, e: FlutterEngine) {
        val app = ctx.applicationContext
        val ch = channel(e)
        MagnupService.onPttStop = { main.post { ch.invokeMethod("ptt.stop", null) } }
        ch.setMethodCallHandler { call, result ->
            if (!common(app, call, result)) {
                when (call.method) {
                    // Need a window: nothing to do without one.
                    "lockscreen", "proximity", "task.back" -> result.success(false)
                    else -> result.notImplemented()
                }
            }
        }
    }

    /**
     * The methods of `magnup/android` that work with or without an activity. Returns
     * false when `call` is not one of them.
     */
    fun common(ctx: Context, call: MethodCall, result: MethodChannel.Result): Boolean {
        when (call.method) {
            // The call action the app was started for (a notification button), once.
            "call.launch" -> {
                result.success(pending)
                pending = null
            }
            // 4.2.1: Dart runs without a screen (started by the background service or a
            // declined call): the Flutter side then counts as in the background.
            "engine.headless" -> result.success(!attached)
            "call.show" -> {
                val m = HashMap<String, String?>()
                for (k in IncomingCall.FIELDS) m[k] = call.argument<Any>(k)?.toString()
                result.success(IncomingCall.show(ctx, m, call.argument<String>("account")))
            }
            "call.keys" -> {
                val keys = HashMap<String, String>()
                (call.argument<Map<*, *>>("keys") ?: emptyMap<Any, Any>()).forEach { (k, v) ->
                    if (k is String && v is String) keys[k] = v
                }
                IncomingCall.setKeys(ctx, keys)
                result.success(true)
            }
            "call.cancel" -> {
                call.argument<Any>("id")?.let { IncomingCall.cancel(ctx, call.argument<String>("account"), it.toString()) }
                result.success(true)
            }
            // 4.2.2: Android's call system (MagnupTelecom).
            "telecom.outgoing" -> {
                val id = call.argument<String>("call_id")
                if (id != null) MagnupTelecom.outgoing(ctx, call.argument<String>("account"), id, call.argument<String>("peer") ?: "", call.argument<Boolean>("video") == true)
                result.success(true)
            }
            "telecom.active" -> {
                val id = call.argument<String>("call_id")
                if (id != null) {
                    MagnupTelecom.active(ctx, call.argument<String>("account"), id, call.argument<String>("peer") ?: "", call.argument<Boolean>("video") == true, call.argument<Boolean>("incoming") == true)
                }
                result.success(true)
            }
            "telecom.end" -> {
                val id = call.argument<String>("call_id")
                if (id != null) MagnupTelecom.end(ctx, call.argument<String>("account"), id, call.argument<String>("reason") ?: "local")
                result.success(true)
            }
            "telecom.enable" -> {
                MagnupTelecom.setWanted(ctx, call.argument<Boolean>("on") ?: true)
                result.success(true)
            }
            "telecom.info" -> result.success(MagnupTelecom.info(ctx))
            "telecom.route" -> {
                MagnupTelecom.route(call.argument<String>("route") ?: "")
                result.success(true)
            }
            // 4.2.2: the phone's microphone mute is system-wide and outlives the app that
            // set it; a muted microphone records zeros. Returns whether it was muted.
            "audio.unmute" -> {
                val am = ctx.getSystemService(Context.AUDIO_SERVICE) as android.media.AudioManager
                val was = try {
                    am.isMicrophoneMute
                } catch (_: Exception) {
                    false
                }
                if (was) {
                    try {
                        am.isMicrophoneMute = false
                    } catch (_: Exception) {
                    }
                }
                result.success(was)
            }
            "wake.hold" -> {
                val secs = (call.argument<Number>("seconds") ?: 10).toLong().coerceIn(1, 60)
                KeepAlive.hold(ctx, secs * 1000)
                result.success(true)
            }
            // Can an incoming call notification be shown at all (4.2)? The Flutter side
            // warns in Settings when it cannot.
            "notif.state" -> result.success(IncomingCall.state(ctx))
            "perm.mic" -> result.success(ctx.checkSelfPermission(android.Manifest.permission.RECORD_AUDIO) == android.content.pm.PackageManager.PERMISSION_GRANTED)
            "app.settings" -> {
                try {
                    ctx.startActivity(
                        Intent(android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS, android.net.Uri.parse("package:${ctx.packageName}"))
                            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    )
                    result.success(true)
                } catch (e: Exception) {
                    result.success(false)
                }
            }
            "notif.open" -> {
                // The app's notification settings, where the permission and the
                // "Incoming calls" category are switched on.
                try {
                    ctx.startActivity(
                        Intent(android.provider.Settings.ACTION_APP_NOTIFICATION_SETTINGS)
                            .putExtra(android.provider.Settings.EXTRA_APP_PACKAGE, ctx.packageName)
                            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    )
                    result.success(true)
                } catch (e: Exception) {
                    result.success(false)
                }
            }
            "fsi.allowed" -> {
                val nm = ctx.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
                result.success(if (Build.VERSION.SDK_INT >= 34) nm.canUseFullScreenIntent() else true)
            }
            "service.start" -> {
                val i = Intent(ctx, MagnupService::class.java)
                    .putExtra("title", call.argument<String>("title") ?: "Magnup")
                    .putExtra("text", call.argument<String>("text") ?: "")
                    .putExtra("voice", call.argument<Boolean>("voice") ?: false)
                    .putExtra("screen", call.argument<Boolean>("screen") ?: false)
                    .putExtra("nearby", call.argument<Boolean>("nearby") ?: false)
                    .putExtra("ptt", call.argument<Boolean>("ptt") ?: false)
                // Only the plain connection service ("always connected", no call, telsiz,
                // screen or Yakındakiler) is brought back after a reboot or an update.
                // Since 4.2.2 the app says whether "always connected" is on (`keep`): before,
                // a start for Yakındakiler or a call left the last value standing, so the
                // keep-alive alarm and the restart after a reboot went on after the person
                // turned "always connected" off while Yakındakiler ran.
                val keep = call.argument<Boolean>("keep")
                if (keep != null) {
                    setKeepConnected(ctx, keep)
                    if (!keep) KeepAlive.cancel(ctx)
                } else if (i.getBooleanExtra("voice", false).not() && !i.getBooleanExtra("ptt", false) && !i.getBooleanExtra("nearby", false)) {
                    setKeepConnected(ctx, true)
                }
                try {
                    if (Build.VERSION.SDK_INT >= 26) ctx.startForegroundService(i) else ctx.startService(i)
                    result.success(true)
                } catch (e: Exception) {
                    result.success(false)
                }
            }
            "service.stop" -> {
                setKeepConnected(ctx, false)
                KeepAlive.cancel(ctx)
                ctx.stopService(Intent(ctx, MagnupService::class.java))
                result.success(true)
            }
            "sdk" -> result.success(Build.VERSION.SDK_INT)
            "locale" -> {
                AppLocale.set(ctx, call.argument<String>("tag"))
                result.success(true)
            }
            "battery.ignored" -> {
                val pm = ctx.getSystemService(Context.POWER_SERVICE) as PowerManager
                result.success(pm.isIgnoringBatteryOptimizations(ctx.packageName))
            }
            else -> return false
        }
        return true
    }
}
