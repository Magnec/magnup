package com.magnup.app

import android.app.Activity
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.KeyEvent
import android.view.View
import android.view.WindowManager
import android.widget.TextView
import java.lang.ref.WeakReference

/**
 * The full-screen incoming call screen (4.2.1): the notification's full-screen intent on a
 * locked or sleeping phone. A small native screen with the caller and big "Answer" and
 * "Decline" buttons, shown over the lock screen at once, without waiting for Flutter (a
 * closed app takes seconds to start, and before 4.2.1 the opening took the ringing
 * notification away while the app was still starting: nothing to answer with).
 *
 * The notification keeps ringing behind it. "Answer" opens MainActivity with the call's
 * answer token (it joins the call over the lock screen); "Decline" declines in the
 * background ([IncomingCall.decline]). The screen closes when the call stops ringing
 * (answered elsewhere, ended, declined, timed out: [IncomingCall.cancel] / [close]).
 * Not exported: only the app's own full-screen PendingIntent opens it, and
 * [IncomingCall.fromIntent] still checks the call's token.
 */
class IncomingCallActivity : Activity() {
    private var call: HashMap<String, String>? = null
    private var silenced = false
    private val handler = Handler(Looper.getMainLooper())
    private val timeout = Runnable { finishCall() }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        overLock()
        val c = IncomingCall.fromIntent(this, intent)
        if (c == null || c["action"] != "open") {
            finish()
            return
        }
        setContentView(R.layout.incoming_call)
        findViewById<View>(R.id.call_answer).setOnClickListener { answer() }
        findViewById<View>(R.id.call_decline).setOnClickListener { decline() }
        bind(c)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        val c = IncomingCall.fromIntent(this, intent) ?: return
        if (c["action"] == "open") {
            setIntent(intent)
            bind(c)
        }
    }

    private fun bind(c: HashMap<String, String>) {
        if (call?.get("call_id") != c["call_id"] || call?.get("account") != c["account"]) silenced = false
        call = c
        current = WeakReference(this)
        val res = AppLocale.context(this)
        val video = c["video"] == "true" || c["video"] == "1"
        val name = c["from_name"]?.takeIf { it.isNotBlank() } ?: c["from"]?.takeIf { it.isNotBlank() } ?: "Magnup"
        findViewById<TextView>(R.id.call_name).text = name
        findViewById<TextView>(R.id.call_kind).text = res.getString(if (video) R.string.call_video else R.string.call_voice)
        findViewById<TextView>(R.id.call_answer_label).text = res.getString(R.string.call_answer)
        findViewById<TextView>(R.id.call_decline_label).text = res.getString(R.string.call_decline)
        findViewById<View>(R.id.call_answer).contentDescription = res.getString(R.string.call_answer)
        findViewById<View>(R.id.call_decline).contentDescription = res.getString(R.string.call_decline)
        handler.removeCallbacks(timeout)
        handler.postDelayed(timeout, IncomingCall.RING_MS)
    }

    override fun onResume() {
        super.onResume()
        // It may have stopped ringing while this screen was hidden.
        val c = call ?: return
        if (!IncomingCall.ringing(this, c["account"], c["call_id"] ?: "")) finishCall()
    }

    private fun overLock() {
        if (Build.VERSION.SDK_INT >= 27) {
            setShowWhenLocked(true)
            setTurnScreenOn(true)
        } else {
            @Suppress("DEPRECATION")
            window.addFlags(WindowManager.LayoutParams.FLAG_SHOW_WHEN_LOCKED or WindowManager.LayoutParams.FLAG_TURN_SCREEN_ON)
        }
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
    }

    private fun answer() {
        val c = call ?: return finishCall()
        val i = IncomingCall.answerIntent(this, c)
        if (i != null) {
            try {
                startActivity(i)
            } catch (_: Exception) {
            }
        }
        finishCall()
    }

    private fun decline() {
        val c = call ?: return finishCall()
        IncomingCall.decline(this, c, checked = false)
        finishCall()
    }

    private fun finishCall() {
        handler.removeCallbacks(timeout)
        if (current?.get() === this) current = null
        if (!isFinishing) finish()
    }

    override fun onDestroy() {
        handler.removeCallbacks(timeout)
        if (current?.get() === this) current = null
        super.onDestroy()
    }

    /** A volume button silences the ringing (the call keeps ringing on screen). */
    override fun onKeyDown(keyCode: Int, event: KeyEvent?): Boolean {
        when (keyCode) {
            KeyEvent.KEYCODE_VOLUME_UP, KeyEvent.KEYCODE_VOLUME_DOWN, KeyEvent.KEYCODE_VOLUME_MUTE -> {
                val c = call
                if (c != null && !silenced) {
                    silenced = true
                    IncomingCall.silence(this, c["account"], c["call_id"] ?: "")
                }
                return true
            }
        }
        return super.onKeyDown(keyCode, event)
    }

    /** Back: the screen goes, the notification keeps ringing (answer from there). */
    @Deprecated("Activity.onBackPressed")
    override fun onBackPressed() {
        finishCall()
    }

    companion object {
        private var current: WeakReference<IncomingCallActivity>? = null

        /**
         * Answers from this screen when it shows `account`'s call `callId` (4.2.2: Telecom's
         * answer from a headset or car while it is up; an activity on screen may open
         * MainActivity). Returns whether it did.
         */
        fun answerShown(account: String, callId: String): Boolean {
            val a = current?.get() ?: return false
            val c = a.call ?: return false
            if ((c["account"] ?: "") != account || c["call_id"] != callId || a.isFinishing) return false
            Handler(Looper.getMainLooper()).post { a.answer() }
            return true
        }

        /** Closes the screen when it shows `account`'s call `callId`. */
        fun close(account: String, callId: String) {
            Handler(Looper.getMainLooper()).post {
                val a = current?.get() ?: return@post
                val c = a.call ?: return@post
                if ((c["account"] ?: "") == account && c["call_id"] == callId) a.finishCall()
            }
        }
    }
}
