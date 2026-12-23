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
 */
object AppEngine {
    private var engine: FlutterEngine? = null
    private var net: ConnectivityManager.NetworkCallback? = null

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
                    "call.launch" -> result.success(null)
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
            // Can an incoming call notification be shown at all (4.2)? The Flutter side
            // warns in Settings when it cannot.
            "notif.state" -> result.success(IncomingCall.state(ctx))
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
                try {
                    if (Build.VERSION.SDK_INT >= 26) ctx.startForegroundService(i) else ctx.startService(i)
                    result.success(true)
                } catch (e: Exception) {
                    result.success(false)
                }
            }
            "service.stop" -> {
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
