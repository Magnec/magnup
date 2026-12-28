package com.magnup.app

import android.Manifest
import android.app.PictureInPictureParams
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.os.Build
import android.os.Bundle
import android.os.PowerManager
import android.util.Rational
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
 *  - call.launch -> {action, type, call_id, from, from_name, video, server, account} | null: the
 *    app was opened by the incoming call notification (or Dart was started in the background
 *    for a declined call); asked once by the Flutter side at start. While it runs, a
 *    notification button calls `call.action {…}` back instead.
 *  - engine.headless -> bool: Dart runs without this activity (4.2.1, see AppEngine)
 *  - call.show {type, call_id, …, account?} / call.cancel {id, account?}: the incoming call notification
 *  - call.keys {keys: {account: call key}}: the call keys call pushes are checked with (4.1)
 *  - lockscreen {on}: show over the lock screen and turn the screen on (a call rings/runs)
 *  - proximity {on}: earpiece audio calls turn the screen off near the ear
 *  - fsi.allowed -> bool / fsi.ask: Android 14+ full-screen intent permission
 *  - pip.auto {on}: picture in picture when leaving the app during a call with pictures;
 *    calls back `pip.changed {on}` (4.2)
 *  - notif.state -> "ok" | "denied" | "channel" / notif.open: can an incoming call ring at
 *    all (notification permission, the "Incoming calls" category); opens their settings (4.2)
 *  - perm.media {camera} -> "granted" | "denied" | "blocked": the microphone (and camera)
 *    permission, answered once the person has decided (5.3.1); perm.mic -> granted, without
 *    asking; app.settings: Magnup's page in Android's settings
 *  - perm.bluetooth -> granted: asks for BLUETOOTH_CONNECT (headsets in calls, Android 12+)
 *  - task.back: back behind other apps (declined from the notification)
 *  - calls back `net.changed` when the phone's default network changes (Wi-Fi ↔ mobile)
 *
 * and `magnup/nearby` + `magnup/nearby/events`: Yakındakiler (karar 0051 §A, NearbyTransport).
 *
 * Since 4.2 the Flutter engine belongs to the process ([AppEngine]), not to this activity:
 * when the activity is destroyed (swiped away from the recent apps) Dart keeps running and
 * the channel keeps answering the methods that need no window ([AppEngine.common]).
 */
class MainActivity : FlutterActivity() {
    private var nearby: NearbyTransport? = null
    private var focus: AudioFocusRequest? = null
    private var channel: MethodChannel? = null
    private var proximity: PowerManager.WakeLock? = null

    /** A call with pictures runs: leaving the app shrinks it into a small window (4.2). */
    private var pipWanted = false

    private fun pipParams(): PictureInPictureParams? {
        if (Build.VERSION.SDK_INT < 26) return null
        val b = PictureInPictureParams.Builder().setAspectRatio(Rational(9, 16))
        // Android 12+: enters by itself when the person leaves (smooth, from the gesture).
        if (Build.VERSION.SDK_INT >= 31) b.setAutoEnterEnabled(pipWanted).setSeamlessResizeEnabled(true)
        return b.build()
    }

    private fun setPip(on: Boolean) {
        pipWanted = on
        if (Build.VERSION.SDK_INT >= 26 && packageManager.hasSystemFeature(PackageManager.FEATURE_PICTURE_IN_PICTURE)) {
            try {
                pipParams()?.let { setPictureInPictureParams(it) }
            } catch (_: Exception) {
            }
        }
    }

    /** Android 8–11: the person pressed home or switched apps during a call with pictures. */
    override fun onUserLeaveHint() {
        super.onUserLeaveHint()
        if (pipWanted && Build.VERSION.SDK_INT in 26..30 && packageManager.hasSystemFeature(PackageManager.FEATURE_PICTURE_IN_PICTURE)) {
            try {
                pipParams()?.let { enterPictureInPictureMode(it) }
            } catch (_: Exception) {
            }
        }
    }

    override fun onPictureInPictureModeChanged(isInPictureInPictureMode: Boolean, newConfig: Configuration) {
        super.onPictureInPictureModeChanged(isInPictureInPictureMode, newConfig)
        channel?.invokeMethod("pip.changed", mapOf("on" to isInPictureInPictureMode))
    }

    /** The process's engine (4.2): it outlives this activity, see [AppEngine]. */
    override fun provideFlutterEngine(context: Context): FlutterEngine = AppEngine.get(context)

    override fun onCreate(savedInstanceState: Bundle?) {
        // Dart starts only when the activity first shows the engine (onStart): if it is
        // already running, the app was open before (swiped away, or rotated) and asks for
        // no launch call; a notification button is then passed on at once.
        val wasRunning = AppEngine.running()
        super.onCreate(savedInstanceState)
        IncomingCall.fromIntent(this, intent)?.let { onCallIntent(it, running = wasRunning) }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        IncomingCall.fromIntent(this, intent)?.let { onCallIntent(it, running = true) }
    }

    /** Opened by the incoming call notification (or one of its buttons). */
    private fun onCallIntent(call: HashMap<String, String>, running: Boolean) {
        call["call_id"]?.let {
            if (call["action"] == "open") {
                // 4.2.1: the notification itself was tapped. It keeps ringing (with its
                // Answer button) until the Flutter side's ringing card takes over and
                // takes it away: a closed app needs seconds to start, and before, the call
                // went quiet with nothing on screen to answer it with.
                IncomingCallActivity.close(call["account"] ?: "", it)
            } else {
                IncomingCall.cancel(this, call["account"], it)
            }
        }
        showOverLock(true)
        // Only once: a later recreation of the activity must not answer again.
        intent?.removeExtra(IncomingCall.EXTRA_ACTION)
        val ch = channel
        if (running && ch != null) ch.invokeMethod("call.action", call) else AppEngine.keep(call)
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
        if (requestCode == MEDIA_REQUEST) {
            // Nothing in it: another permission window was up (Android shows one at a time), or
            // ours was interrupted. Asked again, for a minute.
            if (grantResults.isEmpty() && !isFinishing && ++mediaTries < 120) {
                window.decorView.postDelayed({ if (mediaAsked.isNotEmpty()) requestPermissions(mediaWanted, MEDIA_REQUEST) }, 500)
            } else {
                answerMedia()
            }
        }
    }

    // The microphone is asked for before a call is set up (5.3.1): WebRTC's audio device that
    // tried to record without the permission stays dead until the app is started again.
    private val mediaAsked = mutableListOf<MethodChannel.Result>()
    private var mediaWanted: Array<String> = emptyArray()
    private var mediaTries = 0

    private fun allowed(p: String) = checkSelfPermission(p) == PackageManager.PERMISSION_GRANTED

    private fun askMedia(camera: Boolean, result: MethodChannel.Result) {
        val want = listOfNotNull(Manifest.permission.RECORD_AUDIO, if (camera) Manifest.permission.CAMERA else null).filter { !allowed(it) }
        if (want.isEmpty()) {
            result.success("granted")
            return
        }
        mediaAsked.add(result)
        if (mediaAsked.size > 1) return // the window is up already
        mediaWanted = want.toTypedArray()
        mediaTries = 0
        // Answered over the lock screen: the window shows only once the phone is unlocked.
        if (Build.VERSION.SDK_INT >= 26) {
            val km = getSystemService(KEYGUARD_SERVICE) as android.app.KeyguardManager
            if (km.isKeyguardLocked) km.requestDismissKeyguard(this, null)
        }
        requestPermissions(mediaWanted, MEDIA_REQUEST)
    }

    private fun answerMedia() {
        val st = when {
            allowed(Manifest.permission.RECORD_AUDIO) -> "granted"
            shouldShowRequestPermissionRationale(Manifest.permission.RECORD_AUDIO) -> "denied"
            else -> "blocked"
        }
        val waiting = mediaAsked.toList()
        mediaAsked.clear()
        waiting.forEach { it.success(st) }
    }

    override fun onDestroy() {
        answerMedia()
        nearby?.stop()
        proximity?.let { if (it.isHeld) it.release() }
        proximity = null
        channel = null
        // A newer instance may already show the engine (4.2.1): then its channel handlers
        // stay as they are.
        val last = shown === this
        if (last) {
            shown = null
            AppEngine.attached = false
        }
        val engine = flutterEngine
        if (last) {
            engine?.let {
                MethodChannel(it.dartExecutor.binaryMessenger, "magnup/nearby").setMethodCallHandler(null)
                EventChannel(it.dartExecutor.binaryMessenger, "magnup/nearby/events").setStreamHandler(null)
            }
        }
        super.onDestroy()
        // The engine stays (the Dart side keeps the connections and rings incoming calls):
        // its channel now answers without this activity.
        if (last && engine != null && AppEngine.running()) AppEngine.headless(applicationContext, engine)
    }

    override fun configureFlutterEngine(engine: FlutterEngine) {
        super.configureFlutterEngine(engine)
        val n = NearbyTransport(this)
        nearby = n
        MethodChannel(engine.dartExecutor.binaryMessenger, "magnup/nearby").setMethodCallHandler { call, result -> n.handle(call, result) }
        EventChannel(engine.dartExecutor.binaryMessenger, "magnup/nearby/events").setStreamHandler(n)
        val channel = AppEngine.channel(engine)
        this.channel = channel
        AppEngine.attached = true
        shown = this
        AppEngine.watchNetwork(this, engine)
        MagnupService.onPttStop = { runOnUiThread { channel.invokeMethod("ptt.stop", null) } }
        channel.setMethodCallHandler { call, result ->
            if (AppEngine.common(this, call, result)) return@setMethodCallHandler
            when (call.method) {
                "pip.auto" -> {
                    setPip(call.argument<Boolean>("on") == true)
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
                "perm.media" -> askMedia(call.argument<Boolean>("camera") == true, result)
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
                // 4.2: "Add to calendar" opens the calendar app's new event screen, filled in.
                "calendar.insert" -> {
                    val i = Intent(Intent.ACTION_INSERT).setData(android.provider.CalendarContract.Events.CONTENT_URI)
                        .putExtra(android.provider.CalendarContract.EXTRA_EVENT_BEGIN_TIME, (call.argument<Number>("begin") ?: 0).toLong())
                        .putExtra(android.provider.CalendarContract.EXTRA_EVENT_END_TIME, (call.argument<Number>("end") ?: 0).toLong())
                        .putExtra(android.provider.CalendarContract.Events.TITLE, call.argument<String>("title") ?: "")
                        .putExtra(android.provider.CalendarContract.Events.DESCRIPTION, call.argument<String>("description") ?: "")
                        .putExtra(android.provider.CalendarContract.Events.EVENT_LOCATION, call.argument<String>("location") ?: "")
                    try {
                        startActivity(i)
                        result.success(true)
                    } catch (e: android.content.ActivityNotFoundException) {
                        result.success(false)
                    }
                }
                else -> result.notImplemented()
            }
        }
    }

    companion object {
        /** MainActivity is on screen: a call push then rings inside the app, not natively. */
        @Volatile
        var inFront = false

        /** The instance that shows the engine now (the last one configured). */
        private var shown: MainActivity? = null

        private const val BLUETOOTH_REQUEST = 7301
        private const val MEDIA_REQUEST = 7302
    }
}
