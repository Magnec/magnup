package com.magnup.app

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Build

/**
 * After a reboot or an update of the app (4.2.1): with "always connected" on, the
 * connection service comes back by itself and starts the Flutter side without a screen
 * ([AppEngine.startDart]), so calls ring over the open connection even when no push
 * service can wake the phone. Before, nothing ran until the app was opened again.
 */
class BootReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        when (intent.action) {
            Intent.ACTION_BOOT_COMPLETED, Intent.ACTION_MY_PACKAGE_REPLACED -> {}
            else -> return
        }
        if (!AppEngine.keepConnected(context)) return
        val i = Intent(context, MagnupService::class.java).setAction(MagnupService.ACTION_RESTART)
        try {
            if (Build.VERSION.SDK_INT >= 26) context.startForegroundService(i) else context.startService(i)
        } catch (_: Exception) {
            // Not allowed here (some phones): the app starts it when it is opened.
        }
    }
}
