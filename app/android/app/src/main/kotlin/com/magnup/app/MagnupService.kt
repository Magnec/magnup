package com.magnup.app

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.PowerManager

/**
 * Keeps the app process (and so its connections) alive with a quiet, ongoing
 * notification. Started by the app when the user turned on "always connected"
 * (needed for IRC), while they are in a voice room (karar 0040) or while they listen to
 * a telsiz channel (karar 0051 §B: "Telsiz: #kanal" with a stop button, of type
 * "mediaPlayback" so clips keep playing with the screen off).
 */
class MagnupService : Service() {
    private var wake: PowerManager.WakeLock? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP_PTT) {
            // "Stop" on the telsiz notification: the app stops listening and then decides
            // what the notification becomes (nothing, or the plain connection one).
            onPttStop?.invoke()
            return START_STICKY
        }
        // 4.2.1: Android restarted the service after it killed the process (a null intent:
        // START_STICKY), or a reboot / an update did (BootReceiver). The Flutter side that
        // keeps the connections is gone with the old process: start it without a screen,
        // it reconnects and calls ring again. It then starts this service with its texts.
        val restarted = intent == null || intent.action == ACTION_RESTART
        val title = intent?.getStringExtra("title") ?: "Magnup"
        val text = intent?.getStringExtra("text") ?: ""
        val voice = intent?.getBooleanExtra("voice", false) ?: false
        val ptt = !voice && (intent?.getBooleanExtra("ptt", false) ?: false)
        // Sharing the screen (karar 0050 §H): Android 10+ wants a "mediaProjection" service
        // running before the capture starts, and the user's consent just before that.
        val screen = voice && (intent?.getBooleanExtra("screen", false) ?: false)
        // Yakındakiler (karar 0051 §A): Bluetooth and Wi-Fi Direct keep running in the
        // background as a "connectedDevice" service (Android 14+ wants the type, and the
        // Bluetooth permission granted).
        val nearby = intent?.getBooleanExtra("nearby", false) ?: false
        val btOk = Build.VERSION.SDK_INT < 31 || checkSelfPermission(Manifest.permission.BLUETOOTH_CONNECT) == PackageManager.PERMISSION_GRANTED
        val device = if (nearby && btOk && Build.VERSION.SDK_INT >= 29) ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE else 0
        val nm = getSystemService(NOTIFICATION_SERVICE) as NotificationManager
        val res = AppLocale.context(this)
        val chName = res.getString(R.string.service_channel_name)
        val chDesc = res.getString(R.string.service_channel_desc)
        val existing = nm.getNotificationChannel(CHANNEL)
        if (existing == null) {
            nm.createNotificationChannel(
                NotificationChannel(CHANNEL, chName, NotificationManager.IMPORTANCE_LOW).apply {
                    description = chDesc
                    setShowBadge(false)
                }
            )
        } else if (existing.name != chName || existing.description != chDesc) {
            // The language changed: rename the channel (its other settings stay).
            existing.name = chName
            existing.description = chDesc
            nm.createNotificationChannel(existing)
        }
        val open = PendingIntent.getActivity(
            this, 0,
            packageManager.getLaunchIntentForPackage(packageName),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )
        val builder = Notification.Builder(this, CHANNEL)
            .setContentTitle(title)
            .setContentText(text)
            .setSmallIcon(R.drawable.ic_stat_magnup)
            .setContentIntent(open)
            .setOngoing(true)
            .setCategory(if (voice) Notification.CATEGORY_CALL else if (ptt) Notification.CATEGORY_TRANSPORT else Notification.CATEGORY_SERVICE)
        if (ptt) {
            val stop = PendingIntent.getService(
                this, 1,
                Intent(this, MagnupService::class.java).setAction(ACTION_STOP_PTT),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
            )
            builder.addAction(Notification.Action.Builder(null, res.getString(R.string.ptt_stop), stop).build())
        }
        val n: Notification = builder.build()
        // "microphone" only with the permission granted; Android 14+ throws otherwise
        // (and also when the app is not in front). Then fall back to a plain connection.
        val micOk = checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED
        val mic = voice && micOk
        val projection = if (screen && Build.VERSION.SDK_INT >= 29) ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION else 0
        val playback = if (ptt && Build.VERSION.SDK_INT >= 29) ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK else 0
        try {
            if (Build.VERSION.SDK_INT >= 34) {
                startForeground(ID, n, projection or device or playback or if (mic) ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE else ServiceInfo.FOREGROUND_SERVICE_TYPE_REMOTE_MESSAGING)
            } else if (Build.VERSION.SDK_INT >= 29) {
                startForeground(ID, n, projection or device or playback or if (mic) ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE else 0)
            } else {
                startForeground(ID, n)
            }
        } catch (e: Exception) {
            try {
                if (Build.VERSION.SDK_INT >= 34) {
                    startForeground(ID, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_REMOTE_MESSAGING)
                } else {
                    startForeground(ID, n)
                }
            } catch (e2: Exception) {
                // Not allowed right now (e.g. started from the background): give up quietly.
                stopSelf()
                return START_NOT_STICKY
            }
        }
        if (restarted) AppEngine.startDart(applicationContext)
        // 4.2.2: "always connected" checks its connections now and then while the phone sleeps.
        if (AppEngine.keepConnected(this)) KeepAlive.schedule(this)
        if (!voice && !ptt) {
            wake?.let { if (it.isHeld) it.release() }
            wake = null
        } else if (wake == null) {
            val pm = getSystemService(POWER_SERVICE) as PowerManager
            // In a voice room or listening to a telsiz channel: keep the CPU (not the
            // screen) awake so audio flows.
            wake = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "magnup:connection").apply {
                setReferenceCounted(false)
                acquire()
            }
        }
        return START_STICKY
    }

    override fun onDestroy() {
        wake?.let { if (it.isHeld) it.release() }
        wake = null
        super.onDestroy()
    }

    companion object {
        const val CHANNEL = "magnup_connection"
        const val ID = 4201
        const val ACTION_STOP_PTT = "com.magnup.app.STOP_PTT"
        const val ACTION_RESTART = "com.magnup.app.RESTART"

        /** Set by MainActivity: tells the Flutter side to stop listening to the telsiz. */
        @Volatile
        var onPttStop: (() -> Unit)? = null
    }
}
