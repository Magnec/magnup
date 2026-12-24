package com.magnup.app

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Handler
import android.os.Looper

/**
 * The "Decline" button of the incoming call notification (4.2.1). A broadcast rather than
 * an activity: Android asks to unlock the phone before a notification button opens an
 * activity, and declining needs no screen. The ringing stops here at once; the Flutter
 * side then sends `call.decline` (started in the background if it is not running, see
 * [AppEngine.deliver]). Not exported: only the app's own PendingIntents reach it, and
 * [IncomingCall.fromIntent] still checks the call's one-time token.
 */
class CallActionReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val call = IncomingCall.fromIntent(context, intent) ?: return
        if (call["action"] != "decline") return
        val started = AppEngine.running()
        IncomingCall.decline(context, call, checked = true)
        if (!started) {
            // The Flutter side was just started for this: keep the process in front of the
            // system's queue for a few seconds, long enough to connect and say no.
            val done = goAsync()
            Handler(Looper.getMainLooper()).postDelayed({ done.finish() }, 9_000L)
        }
    }
}
