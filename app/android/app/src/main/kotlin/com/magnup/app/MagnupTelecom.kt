package com.magnup.app

import android.content.ComponentName
import android.content.Context
import android.content.pm.PackageManager
import android.graphics.drawable.Icon
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.OutcomeReceiver
import android.telecom.CallAudioState
import android.telecom.CallEndpoint
import android.telecom.CallEndpointException
import android.telecom.Connection
import android.telecom.ConnectionRequest
import android.telecom.ConnectionService
import android.telecom.DisconnectCause
import android.telecom.PhoneAccount
import android.telecom.PhoneAccountHandle
import android.telecom.TelecomManager
import android.telecom.VideoProfile
import android.util.Log
import java.util.concurrent.Executor

/**
 * Magnup calls in Android's call system (Telecom), as a self-managed calling app (4.2.2,
 * docs/ANDROID-ARAMA.md), like WhatsApp and Telegram:
 *
 *  - a Bluetooth headset, a car or a watch can answer, decline and hang up a Magnup call;
 *  - a phone call that comes in during a Magnup call puts it on hold (and takes it off hold
 *    afterwards) instead of both fighting for the microphone, and the phone knows we are
 *    in a call (a cellular call rings as a call waiting, not over our sound);
 *  - the call's sound route (earpiece, loudspeaker, Bluetooth, wired headset) is shared
 *    with the system.
 *
 * The app's own call UI stays: the incoming call notification and [IncomingCallActivity]
 * ([IncomingCall.show]) are posted as before and also serve as the UI Telecom asks for
 * (`onShowIncomingCallUi`). Telecom is an addition: where it is missing (no
 * `android.software.connectionservice`), refuses (registration or a call fails) or behaves
 * oddly, every call works exactly as without it.
 *
 * Calls are keyed `account|call_id` like the notifications. What Dart last wanted for a
 * call (active, ended) is kept in [wanted], so a connection Telecom creates late (it does
 * so asynchronously) is brought to the right state at once.
 */
object MagnupTelecom {
    private const val TAG = "MagnupTelecom"
    private const val ACCOUNT_ID = "magnup"
    const val SCHEME = "magnup"

    private const val X_ACCOUNT = "magnup_account"
    private const val X_CALL = "magnup_call_id"
    private const val X_NAME = "magnup_name"
    private const val X_VIDEO = "magnup_video"
    private const val X_ACTIVE = "magnup_active"

    private val main = Handler(Looper.getMainLooper())

    /** Turned off for the rest of the process after Telecom refused us once. */
    @Volatile
    private var broken = false
    private var registered = false

    /** Live connections by `account|call_id`. */
    private val calls = HashMap<String, MagnupConnection>()

    /** What Dart wants for a call whose connection may not exist yet: "active" or "ended:<reason>". */
    private val wanted = HashMap<String, String>()

    /**
     * Calls handed to Telecom whose connection it has not made yet: the same call shown
     * twice in that moment (a push and the open connection, the app going to the background
     * and back) must not be added twice. The second connection replaced the first in
     * [calls], and the first then rang in Telecom with nothing left to end it.
     */
    private val requested = HashSet<String>()

    fun key(account: String?, callId: String) = "${account ?: ""}|$callId"

    private fun handle(ctx: Context) = PhoneAccountHandle(ComponentName(ctx, MagnupConnectionService::class.java), ACCOUNT_ID)

    private fun tm(ctx: Context): TelecomManager? = ctx.getSystemService(Context.TELECOM_SERVICE) as? TelecomManager

    private const val PREFS = "magnup_telecom"

    /** The person can turn Telecom off (Settings → Phone) if their phone misbehaves with it. */
    fun wanted(ctx: Context): Boolean =
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getBoolean("enabled", true)

    fun setWanted(ctx: Context, on: Boolean) {
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putBoolean("enabled", on).apply()
    }

    /** Can this phone take self-managed calls at all? */
    fun supported(ctx: Context): Boolean {
        if (broken || !wanted(ctx)) {
            Log.i(TAG, "not used (broken=$broken, wanted=${wanted(ctx)})")
            return false
        }
        return try {
            // Android 13 replaced the old feature name with `android.software.telecom`
            // (FEATURE_TELECOM); newer phones and the emulator declare only that one, and
            // asking for the old one alone turned Telecom off on them (4.2.3).
            val pm = ctx.packageManager
            val feature = pm.hasSystemFeature("android.software.connectionservice") ||
                (Build.VERSION.SDK_INT >= 33 && pm.hasSystemFeature(PackageManager.FEATURE_TELECOM))
            val perm = ctx.checkSelfPermission(android.Manifest.permission.MANAGE_OWN_CALLS) == PackageManager.PERMISSION_GRANTED
            if (!feature || !perm) Log.i(TAG, "not supported on this phone (connectionservice=$feature, MANAGE_OWN_CALLS=$perm)")
            feature && perm
        } catch (_: Exception) {
            false
        }
    }

    /** Registers (or refreshes) Magnup's phone account; false when Telecom cannot be used. */
    fun register(ctx: Context): Boolean {
        if (registered) return true
        if (!supported(ctx)) return false
        return try {
            val res = AppLocale.context(ctx)
            // Deprecated in the newest SDK in favour of TelecomManager.addCall (API 34+), but it
            // is the only way back to Android 8 and still works everywhere.
            @Suppress("DEPRECATION")
            val acc = PhoneAccount.builder(handle(ctx), res.getString(R.string.telecom_label))
                .setCapabilities(
                    PhoneAccount.CAPABILITY_SELF_MANAGED or
                        PhoneAccount.CAPABILITY_VIDEO_CALLING or
                        PhoneAccount.CAPABILITY_SUPPORTS_VIDEO_CALLING
                )
                .setIcon(Icon.createWithResource(ctx, R.drawable.ic_stat_magnup))
                .setShortDescription(res.getString(R.string.telecom_label))
                .addSupportedUriScheme(SCHEME)
                .build()
            tm(ctx)?.registerPhoneAccount(acc) ?: return false
            Log.i(TAG, "phone account registered")
            registered = true
            true
        } catch (e: Exception) {
            Log.w(TAG, "registerPhoneAccount: $e")
            broken = true
            false
        }
    }

    /**
     * An incoming call rings here ([IncomingCall.show], with or without Dart). Telecom
     * creates its connection a moment later ([MagnupConnectionService]). `active`: the call
     * was answered in the app before Telecom knew of it.
     */
    fun incoming(ctx: Context, account: String?, callId: String, name: String, from: String, video: Boolean, active: Boolean = false) {
        val k = key(account, callId)
        synchronized(calls) {
            if (active) wanted[k] = "active"
            if (calls.containsKey(k) || !requested.add(k)) return
        }
        if (!register(ctx)) {
            synchronized(calls) { requested.remove(k) }
            return
        }
        // Telecom never made it (no callback at all): the call may be added again later.
        main.postDelayed({ synchronized(calls) { if (!calls.containsKey(k)) requested.remove(k) } }, 10_000L)
        val extras = Bundle().apply {
            putString(X_ACCOUNT, account ?: "")
            putString(X_CALL, callId)
            putString(X_NAME, name)
            putBoolean(X_VIDEO, video)
            putBoolean(X_ACTIVE, active)
        }
        val b = Bundle().apply {
            putParcelable(TelecomManager.EXTRA_INCOMING_CALL_ADDRESS, Uri.fromParts(SCHEME, from.ifEmpty { name }, null))
            putBundle(TelecomManager.EXTRA_INCOMING_CALL_EXTRAS, extras)
            if (video) putInt(TelecomManager.EXTRA_INCOMING_VIDEO_STATE, VideoProfile.STATE_BIDIRECTIONAL)
        }
        Log.i(TAG, "incoming $k active=$active")
        try {
            tm(ctx)?.addNewIncomingCall(handle(ctx), b)
        } catch (e: Exception) {
            Log.w(TAG, "addNewIncomingCall: $e")
        }
    }

    /** Our outgoing call rings at the other end. */
    fun outgoing(ctx: Context, account: String?, callId: String, peer: String, video: Boolean) {
        val k = key(account, callId)
        synchronized(calls) { if (calls.containsKey(k) || !requested.add(k)) return }
        if (!register(ctx)) {
            synchronized(calls) { requested.remove(k) }
            return
        }
        main.postDelayed({ synchronized(calls) { if (!calls.containsKey(k)) requested.remove(k) } }, 10_000L)
        val extras = Bundle().apply {
            putString(X_ACCOUNT, account ?: "")
            putString(X_CALL, callId)
            putString(X_NAME, peer)
            putBoolean(X_VIDEO, video)
        }
        val b = Bundle().apply {
            putParcelable(TelecomManager.EXTRA_PHONE_ACCOUNT_HANDLE, handle(ctx))
            putBundle(TelecomManager.EXTRA_OUTGOING_CALL_EXTRAS, extras)
            putInt(TelecomManager.EXTRA_START_CALL_WITH_VIDEO_STATE, if (video) VideoProfile.STATE_BIDIRECTIONAL else VideoProfile.STATE_AUDIO_ONLY)
        }
        Log.i(TAG, "outgoing $k")
        try {
            tm(ctx)?.placeCall(Uri.fromParts(SCHEME, peer, null), b)
        } catch (e: Exception) {
            Log.w(TAG, "placeCall: $e")
        }
    }

    /** The call talks now (answered, either direction). */
    fun active(ctx: Context, account: String?, callId: String, peer: String, video: Boolean, incoming: Boolean) {
        val k = key(account, callId)
        val c = synchronized(calls) {
            wanted[k] = "active"
            calls[k]
        }
        Log.i(TAG, "active $k (connection ${if (c != null) "known" else "not yet"})")
        if (c != null) {
            main.post { c.talk() }
            return
        }
        // Not known to Telecom yet: answered in the app while it was in front (no call
        // notification, so no ringing connection), or Telecom has not made it yet.
        if (incoming) incoming(ctx, account, callId, peer, peer, video, active = true)
        else outgoing(ctx, account, callId, peer, video)
    }

    /**
     * The call is over: `reason` local, remote, missed, rejected, elsewhere, error. Also
     * remembered by [IncomingCall] so a late push for it cannot ring again.
     */
    fun end(ctx: Context, account: String?, callId: String, reason: String) {
        val k = key(account, callId)
        IncomingCall.markEnded(ctx, account, callId)
        val c = synchronized(calls) {
            wanted[k] = "ended:$reason"
            calls.remove(k)
        }
        // Forget the wish after a while (a connection that never came).
        main.postDelayed({ synchronized(calls) { if (wanted[k]?.startsWith("ended") == true) wanted.remove(k) } }, 60_000L)
        if (c != null) main.post { c.finish(reason) }
    }

    /** The app chose an output for the call's sound. */
    fun route(route: String) {
        val list = synchronized(calls) { calls.values.toList() }
        main.post { for (c in list) c.route(route) }
    }

    /**
     * 4.2.3, call diagnostics (Dart `telecomInfo`): whether Telecom is used and what the
     * phone's audio is doing. Read only; nothing is logged or changed.
     */
    fun info(ctx: Context): Map<String, Any?> {
        val pm = ctx.packageManager
        val feature = try {
            pm.hasSystemFeature("android.software.connectionservice") ||
                (Build.VERSION.SDK_INT >= 33 && pm.hasSystemFeature(PackageManager.FEATURE_TELECOM))
        } catch (_: Exception) {
            false
        }
        val perm = ctx.checkSelfPermission(android.Manifest.permission.MANAGE_OWN_CALLS) == PackageManager.PERMISSION_GRANTED
        val states = synchronized(calls) { calls.values.map { Connection.stateToString(it.state) } }
        val out = HashMap<String, Any?>()
        out["wanted"] = wanted(ctx)
        out["feature"] = feature
        out["permission"] = perm
        out["broken"] = broken
        out["registered"] = registered
        out["calls"] = states.joinToString(",")
        try {
            val am = ctx.getSystemService(Context.AUDIO_SERVICE) as android.media.AudioManager
            out["audioMode"] = when (am.mode) {
                android.media.AudioManager.MODE_NORMAL -> "normal"
                android.media.AudioManager.MODE_RINGTONE -> "ringtone"
                android.media.AudioManager.MODE_IN_CALL -> "in_call"
                android.media.AudioManager.MODE_IN_COMMUNICATION -> "in_communication"
                else -> "${am.mode}"
            }
            out["micMuted"] = am.isMicrophoneMute
            out["speakerphone"] = am.isSpeakerphoneOn
            if (Build.VERSION.SDK_INT >= 31) out["communicationDevice"] = am.communicationDevice?.type
        } catch (_: Exception) {
        }
        out["sdk"] = Build.VERSION.SDK_INT
        out["device"] = "${Build.MANUFACTURER} ${Build.MODEL}"
        return out
    }

    fun isRinging(account: String?, callId: String): Boolean = synchronized(calls) { calls[key(account, callId)]?.state == Connection.STATE_RINGING }

    // ---- MagnupConnectionService

    internal fun created(ctx: Context, request: ConnectionRequest?, incoming: Boolean): Connection {
        val x = (if (incoming) request?.extras?.getBundle(TelecomManager.EXTRA_INCOMING_CALL_EXTRAS) else null)
            ?: request?.extras?.getBundle(TelecomManager.EXTRA_OUTGOING_CALL_EXTRAS)
            ?: request?.extras
            ?: Bundle()
        val account = x.getString(X_ACCOUNT) ?: ""
        val callId = x.getString(X_CALL) ?: ""
        val name = x.getString(X_NAME) ?: ""
        val video = x.getBoolean(X_VIDEO, false)
        val k = key(account, callId)
        val c = MagnupConnection(ctx.applicationContext, account, callId, incoming)
        c.setConnectionProperties(Connection.PROPERTY_SELF_MANAGED)
        c.connectionCapabilities = Connection.CAPABILITY_HOLD or Connection.CAPABILITY_SUPPORT_HOLD or Connection.CAPABILITY_MUTE
        c.setAudioModeIsVoip(true)
        c.videoState = if (video) VideoProfile.STATE_BIDIRECTIONAL else VideoProfile.STATE_AUDIO_ONLY
        val addr = request?.address ?: Uri.fromParts(SCHEME, name, null)
        c.setAddress(addr, TelecomManager.PRESENTATION_ALLOWED)
        if (name.isNotEmpty()) c.setCallerDisplayName(name, TelecomManager.PRESENTATION_ALLOWED)
        val (want, twice) = synchronized(calls) {
            requested.remove(k)
            val old = calls[k]
            if (old == null) calls[k] = c
            Pair(wanted[k], old != null)
        }
        Log.i(TAG, "connection created $k incoming=$incoming want=$want")
        if (twice) {
            // Telecom made a second connection for a call it already has: gone at once.
            main.post { c.finish("local") }
            return c
        }
        when {
            want?.startsWith("ended") == true -> main.post { c.finish(want.substringAfter(':')) }
            want == "active" -> c.setActive()
            incoming -> {
                c.setRinging()
                // The server lets a call ring this long; Telecom must not keep it for ever.
                main.postDelayed({ if (c.state == Connection.STATE_RINGING) end(ctx, account, callId, "missed") }, IncomingCall.RING_MS + 5_000L)
            }
            else -> c.setDialing()
        }
        return c
    }

    internal fun failed(ctx: Context, request: ConnectionRequest?, incoming: Boolean) {
        // Telecom would not take it (an emergency call, another app's call it cannot hold).
        // The app's own notification and screen still work, so nothing more is done.
        Log.w(TAG, "connection refused (incoming=$incoming)")
        val x = (if (incoming) request?.extras?.getBundle(TelecomManager.EXTRA_INCOMING_CALL_EXTRAS) else null)
            ?: request?.extras?.getBundle(TelecomManager.EXTRA_OUTGOING_CALL_EXTRAS)
            ?: request?.extras
        val callId = x?.getString(X_CALL) ?: return
        synchronized(calls) { requested.remove(key(x.getString(X_ACCOUNT), callId)) }
    }

    internal fun gone(c: MagnupConnection) {
        synchronized(calls) {
            val k = key(c.account, c.callId)
            if (calls[k] === c) calls.remove(k)
        }
    }

    /** Tells Dart (if it runs) about a Telecom event of `c`. */
    internal fun toDart(ctx: Context, c: MagnupConnection, action: String, extra: Map<String, Any?> = emptyMap()) {
        AppEngine.telecomEvent(ctx, HashMap<String, Any?>(extra).apply {
            put("action", action)
            put("account", c.account)
            put("call_id", c.callId)
        })
    }

    /** Telecom's names for the routes, as flutter_webrtc names them. */
    internal fun routeName(r: Int): String = when (r) {
        CallAudioState.ROUTE_SPEAKER -> "speaker"
        CallAudioState.ROUTE_BLUETOOTH -> "bluetooth"
        CallAudioState.ROUTE_WIRED_HEADSET -> "wired-headset"
        CallAudioState.ROUTE_EARPIECE -> "earpiece"
        else -> ""
    }

    internal fun routeOf(name: String): Int = when (name) {
        "speaker" -> CallAudioState.ROUTE_SPEAKER
        "bluetooth" -> CallAudioState.ROUTE_BLUETOOTH
        "wired-headset" -> CallAudioState.ROUTE_WIRED_HEADSET
        "earpiece" -> CallAudioState.ROUTE_EARPIECE
        else -> 0
    }

    internal fun endpointName(type: Int): String = if (Build.VERSION.SDK_INT >= 34) when (type) {
        CallEndpoint.TYPE_SPEAKER -> "speaker"
        CallEndpoint.TYPE_BLUETOOTH -> "bluetooth"
        CallEndpoint.TYPE_WIRED_HEADSET -> "wired-headset"
        CallEndpoint.TYPE_EARPIECE -> "earpiece"
        else -> ""
    } else ""

    internal val mainExecutor = Executor { main.post(it) }
}

/** One Magnup call in Telecom. */
class MagnupConnection(
    private val ctx: Context,
    val account: String,
    val callId: String,
    private val incoming: Boolean,
) : Connection() {
    private var lastRoute = ""
    private var lastMuted: Boolean? = null
    private var endpoints: List<CallEndpoint> = emptyList()
    private var done = false

    private fun callMap(action: String): HashMap<String, String>? {
        val data = IncomingCall.shownData(account, callId) ?: return null
        val m = HashMap<String, String>()
        for (k in IncomingCall.FIELDS) m[k] = data[k] ?: ""
        m["account"] = account
        m["action"] = action
        return m
    }

    /** Telecom (the system's controls, a Bluetooth headset, a car) answered. */
    override fun onAnswer(videoState: Int) {
        val m = callMap("answer")
        if (m == null) {
            // No notification: the app is in front and rings with its own card (it took the
            // notification away), or the ringing is gone already. The app answers if it
            // still rings (before, a headset's answer did nothing while the app was open).
            MagnupTelecom.toDart(ctx, this, "answer")
            setActive()
            return
        }
        // The same as Answer on the notification: MainActivity over the lock screen. When
        // the full-screen call screen shows, it opens MainActivity itself (an activity on
        // screen may start another one); the call is also handed to Dart, in case Android
        // does not let us bring MainActivity up from here (the app in the background).
        if (!IncomingCallActivity.answerShown(account, callId)) {
            IncomingCall.answerIntent(ctx, m)?.let {
                try {
                    ctx.startActivity(it)
                } catch (_: Exception) {
                }
            }
            IncomingCall.cancel(ctx, account, callId)
            AppEngine.deliver(ctx, m)
        }
        setActive()
    }

    override fun onAnswer() = onAnswer(VideoProfile.STATE_AUDIO_ONLY)

    override fun onReject() {
        val m = callMap("decline")
        if (m != null) {
            IncomingCall.decline(ctx, m, checked = false)
        } else {
            // The app's own ringing card (app in front): the app declines.
            IncomingCall.cancel(ctx, account, callId)
            MagnupTelecom.toDart(ctx, this, "hangup")
        }
        finish("rejected")
    }

    override fun onDisconnect() {
        if (state == STATE_RINGING && incoming) return onReject()
        MagnupTelecom.toDart(ctx, this, "hangup")
        finish("local")
    }

    override fun onAbort() = onDisconnect()

    override fun onShowIncomingCallUi() {
        // The call notification (and on a locked phone the call screen) is posted by
        // IncomingCall.show before Telecom asks; shown again only if it went missing.
        if (!IncomingCall.ringing(ctx, account, callId)) {
            IncomingCall.shownData(account, callId)?.let { IncomingCall.show(ctx, it, account, telecom = false) }
        }
    }

    override fun onSilence() {
        IncomingCall.silence(ctx, account, callId)
    }

    override fun onHold() {
        Log.i("MagnupTelecom", "hold $account|$callId")
        setOnHold()
        MagnupTelecom.toDart(ctx, this, "hold")
    }

    override fun onUnhold() {
        setActive()
        MagnupTelecom.toDart(ctx, this, "unhold")
    }

    @Deprecated("Deprecated in API 34")
    override fun onCallAudioStateChanged(state: CallAudioState?) {
        if (state == null || Build.VERSION.SDK_INT >= 34) return
        report(MagnupTelecom.routeName(state.route), state.isMuted)
    }

    override fun onCallEndpointChanged(callEndpoint: CallEndpoint) {
        if (Build.VERSION.SDK_INT >= 34) report(MagnupTelecom.endpointName(callEndpoint.endpointType), lastMuted ?: false)
    }

    override fun onAvailableCallEndpointsChanged(availableEndpoints: MutableList<CallEndpoint>) {
        endpoints = availableEndpoints.toList()
    }

    override fun onMuteStateChanged(isMuted: Boolean) {
        Log.i("MagnupTelecom", "mute state $isMuted")
        report(lastRoute, isMuted)
    }

    private fun report(route: String, muted: Boolean) {
        if (route.isNotEmpty() && route != lastRoute) {
            lastRoute = route
            if (state == STATE_ACTIVE) MagnupTelecom.toDart(ctx, this, "route", mapOf("route" to route))
        }
        val before = lastMuted
        lastMuted = muted
        if (before != null && before != muted && state == STATE_ACTIVE) MagnupTelecom.toDart(ctx, this, "mute", mapOf("muted" to muted))
    }

    /** Dart says the call talks. */
    fun talk() {
        if (done) return
        // Also off hold: the person resumed the call in the app.
        if (state != STATE_ACTIVE) setActive()
    }

    /** The app picked an output. */
    fun route(name: String) {
        if (done || name.isEmpty() || name == lastRoute) return
        try {
            if (Build.VERSION.SDK_INT >= 34) {
                val type = when (name) {
                    "speaker" -> CallEndpoint.TYPE_SPEAKER
                    "bluetooth" -> CallEndpoint.TYPE_BLUETOOTH
                    "wired-headset" -> CallEndpoint.TYPE_WIRED_HEADSET
                    "earpiece" -> CallEndpoint.TYPE_EARPIECE
                    else -> return
                }
                val ep = endpoints.firstOrNull { it.endpointType == type } ?: return
                requestCallEndpointChange(ep, MagnupTelecom.mainExecutor, object : OutcomeReceiver<Void, CallEndpointException> {
                    override fun onResult(result: Void?) {}
                    override fun onError(error: CallEndpointException) {}
                })
            } else {
                val r = MagnupTelecom.routeOf(name)
                @Suppress("DEPRECATION")
                if (r != 0) setAudioRoute(r)
            }
            lastRoute = name
        } catch (_: Exception) {
        }
    }

    /** Ends the connection with `reason` and tells Telecom it is gone. */
    fun finish(reason: String) {
        if (done) return
        done = true
        Log.i("MagnupTelecom", "finish $account|$callId $reason (state $state)")
        val cause = when (reason) {
            "remote" -> DisconnectCause.REMOTE
            "missed" -> DisconnectCause.MISSED
            "rejected" -> DisconnectCause.REJECTED
            "elsewhere" -> DisconnectCause.ANSWERED_ELSEWHERE
            "error" -> DisconnectCause.ERROR
            else -> DisconnectCause.LOCAL
        }
        try {
            setDisconnected(DisconnectCause(cause))
            destroy()
        } catch (_: Exception) {
        }
        MagnupTelecom.gone(this)
    }
}

/** Telecom's entry point for Magnup's self-managed calls (see [MagnupTelecom]). */
class MagnupConnectionService : ConnectionService() {
    override fun onCreateIncomingConnection(connectionManagerPhoneAccount: PhoneAccountHandle?, request: ConnectionRequest?): Connection =
        MagnupTelecom.created(this, request, incoming = true)

    override fun onCreateOutgoingConnection(connectionManagerPhoneAccount: PhoneAccountHandle?, request: ConnectionRequest?): Connection =
        MagnupTelecom.created(this, request, incoming = false)

    override fun onCreateIncomingConnectionFailed(connectionManagerPhoneAccount: PhoneAccountHandle?, request: ConnectionRequest?) =
        MagnupTelecom.failed(this, request, incoming = true)

    override fun onCreateOutgoingConnectionFailed(connectionManagerPhoneAccount: PhoneAccountHandle?, request: ConnectionRequest?) =
        MagnupTelecom.failed(this, request, incoming = false)
}
