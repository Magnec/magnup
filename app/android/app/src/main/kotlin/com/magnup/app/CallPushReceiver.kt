package com.magnup.app

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent

/**
 * FCM data messages, next to firebase_messaging's own receiver (Android delivers the
 * broadcast to both). A call push (karar 0053 §B.5) rings natively at once, even with the
 * app closed and without starting Flutter; every other message is left to the plugin
 * (which wakes the app to fetch waiting messages).
 */
class CallPushReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val extras = intent.extras ?: return
        val type = extras.getString("type") ?: return
        if (type != "call" && type != "call_end") return
        val data = IncomingCall.FIELDS.associateWith { extras.getString(it) }
        IncomingCall.handlePush(context, data)
    }
}
