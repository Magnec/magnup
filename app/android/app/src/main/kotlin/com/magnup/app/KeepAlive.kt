package com.magnup.app

import android.app.AlarmManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.PowerManager
import android.os.SystemClock

/**
 * "Always connected" on a sleeping phone (4.2.2, docs/ANDROID-ARAMA.md).
 *
 * The background service keeps the process and Android lets a foreground service use the
 * network in Doze, but the CPU sleeps: a connection that died meanwhile (the network
 * changed, a router dropped the idle link) is only noticed by the core after 75 s without
 * a word from the server, and while it is dead no call can ring. So every [EVERY] ms an
 * alarm that is allowed in Doze wakes the phone for a few seconds and asks Dart to check
 * its connections (`keepalive` on `magnup/android`: a `ping`, and a reconnect at once when
 * it gets no answer). When Dart is not running (the process was restarted) it is started.
 *
 * Inexact on purpose: Doze lets such alarms through at most every ~9 minutes, and the
 * system batches them with others to save the battery.
 */
object KeepAlive {
    private const val EVERY = 10 * 60_000L
    private const val ACTION = "com.magnup.app.KEEPALIVE"

    private fun intent(ctx: Context): PendingIntent = PendingIntent.getBroadcast(
        ctx, 4202,
        Intent(ctx, KeepAliveReceiver::class.java).setAction(ACTION),
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
    )

    fun schedule(ctx: Context) {
        val am = ctx.getSystemService(Context.ALARM_SERVICE) as AlarmManager
        try {
            am.setAndAllowWhileIdle(AlarmManager.ELAPSED_REALTIME_WAKEUP, SystemClock.elapsedRealtime() + EVERY, intent(ctx))
        } catch (_: Exception) {
        }
    }

    fun cancel(ctx: Context) {
        val am = ctx.getSystemService(Context.ALARM_SERVICE) as AlarmManager
        try {
            am.cancel(intent(ctx))
        } catch (_: Exception) {
        }
    }

    /** Keeps the CPU awake for `ms` (released by itself). */
    fun hold(ctx: Context, ms: Long) {
        try {
            val pm = ctx.getSystemService(Context.POWER_SERVICE) as PowerManager
            pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "magnup:keepalive").apply {
                setReferenceCounted(false)
                acquire(ms)
            }
        } catch (_: Exception) {
        }
    }

    internal fun fired(ctx: Context) {
        // Only while the plain "always connected" service runs; stopping it cancels us.
        if (!AppEngine.keepConnected(ctx)) return
        hold(ctx, 15_000L)
        AppEngine.keepAlive(ctx.applicationContext)
        schedule(ctx)
    }
}

class KeepAliveReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        KeepAlive.fired(context)
    }
}
