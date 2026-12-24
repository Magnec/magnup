package com.magnup.app

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Person
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.media.AudioAttributes
import android.media.RingtoneManager
import android.os.Build
import android.util.Base64
import java.security.MessageDigest
import java.security.SecureRandom
import javax.crypto.Mac
import javax.crypto.spec.SecretKeySpec

/**
 * The incoming call notification (karar 0053 §B.5): a call push
 * `{"type":"call","call_id","from","from_name","video","server"}` rings with a high
 * priority, full-screen notification (CallStyle on Android 12+), the phone's ringtone
 * repeating and vibration, shown on the lock screen. "Answer" and the notification itself
 * open MainActivity with the call's fields; the Flutter side then connects and sends
 * `call.accept`. Since 4.2.1 "Decline" is a broadcast ([CallActionReceiver]: no unlocking,
 * no screen; Dart sends `call.decline`, started in the background if needed) and the
 * full-screen intent opens [IncomingCallActivity], a native call screen with Answer and
 * Decline, instead of the app. Tapping the notification no longer takes it away: it rings
 * until the app's ringing card is up. `{"type":"call_end","call_id"}`, the app, or 45
 * seconds take it (and the call screen) away.
 *
 * MainActivity is exported (deep links, the launcher), so any app could send it an intent
 * with these extras. Each shown call therefore gets random tokens, one per action, kept in
 * the app's private preferences and put only into its own PendingIntents; [fromIntent]
 * accepts an intent only with the matching token and the matching CALL_* action. Since
 * 4.2 the "open" token (the notification itself and its full-screen intent) stays valid
 * while the call can ring, so the full-screen opening on a locked phone no longer spends
 * the token the "Answer" button needs; "answer" and "decline" are used once and take all
 * of the call's tokens with them.
 *
 * Notifications, tokens and PendingIntents are keyed by account and call id (4.2): two
 * servers may use the same call number.
 *
 * Since 4.1 a push rings (or takes a ring away) only when its `mac` checks under one of
 * the call keys the app gave its servers (PROTOCOL §36; the Flutter side keeps a copy here
 * through `call.keys`): the key that matches names the account, so one server cannot ring
 * or end a call in another server's name. Pushes without a valid mac (servers before 4.1
 * among them) do not ring here; the running app connects and waits for `call.ringing`.
 * A `call_end` takes away only a notification shown for the same account.
 *
 * Works without the Flutter engine: FCM pushes arrive in [CallPushReceiver], UnifiedPush
 * pushes in [MagnupPushService]; a call that arrives over the open connection while the
 * app is in the background comes through the `call.show` method of `magnup/android`.
 */
object IncomingCall {
    const val CHANNEL = "magnup_calls"

    /** The same call, silenced from the call screen (volume button), 4.2.1. */
    const val CHANNEL_SILENT = "magnup_calls_silent"

    /** What [show] showed, per call (to show it again silenced). */
    private val shown = HashMap<String, Map<String, String?>>()

    /** Intent extra on MainActivity: "open", "answer" or "decline". */
    const val EXTRA_ACTION = "magnup_call"

    /** Intent extra: the per-call, per-action token made by [show]. */
    private const val EXTRA_TOKEN = "magnup_call_token"

    /** Intent extra: the account the notification was shown for. */
    private const val EXTRA_ACCOUNT = "magnup_call_account"
    private const val PREFS = "magnup_call_tokens"
    private const val KEYS = "magnup_call_keys"
    private val ACTIONS = setOf("open", "answer", "decline")
    val FIELDS = listOf("type", "call_id", "from", "from_name", "video", "server", "mac")
    private const val B64 = Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP

    /** The accounts' call keys, as the Flutter side saved them (replaces the old set). */
    fun setKeys(ctx: Context, keys: Map<String, String>) {
        val ed = ctx.getSharedPreferences(KEYS, Context.MODE_PRIVATE).edit().clear()
        for ((acc, k) in keys) ed.putString(acc, k)
        ed.apply()
    }

    /** What `mac` covers: `magnup-call-v1|type|call_id|from|video|server`. */
    fun macMessage(d: Map<String, String?>): String {
        val type = d["type"] ?: ""
        val end = type == "call_end"
        val video = if (end) "" else if (d["video"] == "true" || d["video"] == "1") "true" else "false"
        val from = if (end) "" else d["from"] ?: ""
        return "magnup-call-v1|$type|${d["call_id"] ?: ""}|$from|$video|${d["server"] ?: ""}"
    }

    fun macOk(key: String, d: Map<String, String?>): Boolean {
        val got = d["mac"]?.takeIf { it.isNotEmpty() } ?: return false
        return try {
            val m = Mac.getInstance("HmacSHA256")
            m.init(SecretKeySpec(Base64.decode(key, B64), "HmacSHA256"))
            val want = Base64.encodeToString(m.doFinal(macMessage(d).toByteArray(Charsets.UTF_8)), B64)
            MessageDigest.isEqual(want.toByteArray(), got.toByteArray())
        } catch (_: Exception) {
            false
        }
    }

    /** The account whose call key the push's mac checks under, or null. */
    private fun accountFor(ctx: Context, d: Map<String, String?>): String? {
        for ((acc, k) in ctx.getSharedPreferences(KEYS, Context.MODE_PRIVATE).all) {
            if (k is String && macOk(k, d)) return acc
        }
        return null
    }

    /** How long the server lets a call ring. */
    const val RING_MS = 45_000L

    /** The notification of `account`'s call `callId` (two servers may reuse a number). */
    private fun notifId(account: String, callId: String): Int = 0x4300 + ("$account|$callId".hashCode() and 0xFFFF)

    /** The preference key part for `account`'s call `callId`. */
    private fun callKey(account: String, callId: String) = "$account|$callId"

    /** A push's fields; returns true when it was about a call. */
    fun handlePush(ctx: Context, data: Map<String, String?>): Boolean {
        return when (data["type"]) {
            "call" -> {
                val acc = accountFor(ctx, data)
                // In front the app rings itself (its ringing card), so no second ring.
                // 4.2.2: nor a call whose end arrived first (pushes may overtake each other).
                val over = acc != null && isEnded(ctx, acc, data["call_id"] ?: "")
                if (acc != null && !MainActivity.inFront && !over) show(ctx, data, acc)
                true
            }
            "call_end" -> {
                val acc = accountFor(ctx, data)
                val id = data["call_id"]
                // Only the notification shown for the same account goes. 4.2.2: also the
                // call in Android's call system, and the call is remembered as over, so its
                // own ring push arriving late (pushes can overtake each other) stays quiet.
                if (acc != null && id != null) {
                    cancel(ctx, acc, id)
                    MagnupTelecom.end(ctx, acc, id, "missed")
                }
                true
            }
            else -> false
        }
    }

    // ---- calls that are over (4.2.2)

    private const val ENDED = "magnup_calls_ended"

    /**
     * `account`'s call `callId` is over: a ring push for it is ignored for a while. Short:
     * pushes overtake each other by seconds, and a server that restarts numbers its calls
     * from 1 again (a new call may reuse the number later).
     */
    fun markEnded(ctx: Context, account: String?, callId: String) {
        val prefs = ctx.getSharedPreferences(ENDED, Context.MODE_PRIVATE)
        val now = System.currentTimeMillis()
        val ed = prefs.edit()
        for ((k, v) in prefs.all) if (((v as? Long) ?: 0L) < now) ed.remove(k)
        ed.putLong(callKey(account ?: "", callId), now + 90_000L)
        ed.apply()
    }

    fun isEnded(ctx: Context, account: String?, callId: String): Boolean {
        val until = ctx.getSharedPreferences(ENDED, Context.MODE_PRIVATE).getLong(callKey(account ?: "", callId), 0L)
        return until >= System.currentTimeMillis()
    }

    /** The fields [show] was given for `account`'s call `callId`, while it rings. */
    fun shownData(account: String?, callId: String): Map<String, String?>? = synchronized(shown) { shown[callKey(account ?: "", callId)] }

    private fun ensureChannel(nm: NotificationManager, res: Context) {
        val name = res.getString(R.string.call_channel_name)
        val desc = res.getString(R.string.call_channel_desc)
        nm.getNotificationChannel(CHANNEL)?.let {
            // Created earlier: only its name and description follow a language change.
            if (it.name != name || it.description != desc) {
                it.name = name
                it.description = desc
                nm.createNotificationChannel(it)
            }
            return
        }
        val ring = RingtoneManager.getDefaultUri(RingtoneManager.TYPE_RINGTONE)
        val attrs = AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_NOTIFICATION_RINGTONE)
            .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
            .build()
        nm.createNotificationChannel(
            NotificationChannel(CHANNEL, name, NotificationManager.IMPORTANCE_HIGH).apply {
                description = desc
                setSound(ring, attrs)
                enableVibration(true)
                vibrationPattern = longArrayOf(0, 800, 700, 800, 700)
                lockscreenVisibility = Notification.VISIBILITY_PUBLIC
            }
        )
    }

    private fun actionName(action: String) = "com.magnup.app.CALL_" + action.uppercase()

    private fun tokenKey(action: String, account: String, callId: String) = "t_$action|${callKey(account, callId)}"

    /**
     * Fresh tokens for `account`'s call `callId`, one per action, valid while the call can
     * ring (plus a margin).
     */
    private fun newTokens(ctx: Context, account: String, callId: String): Map<String, String> {
        val rnd = SecureRandom()
        val prefs = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        val now = System.currentTimeMillis()
        val ed = prefs.edit()
        // Old calls' tokens are not needed any more.
        for ((k, v) in prefs.all) {
            val until = (v as? String)?.substringAfterLast('|', "")?.toLongOrNull() ?: 0L
            if (until < now) ed.remove(k)
        }
        val out = HashMap<String, String>()
        for (action in ACTIONS) {
            val b = ByteArray(16)
            rnd.nextBytes(b)
            val token = b.joinToString("") { "%02x".format(it) }
            ed.putString(tokenKey(action, account, callId), "$token|${now + RING_MS + 120_000L}")
            out[action] = token
        }
        ed.apply()
        return out
    }

    /**
     * Is `token` the live `action` token of `account`'s call `callId`? "open" may be used
     * again while the call rings; "answer" and "decline" once, and they end the call's
     * tokens (nothing more is done with a call that was answered or declined).
     */
    private fun takeToken(ctx: Context, action: String, account: String, callId: String, token: String?): Boolean {
        if (token.isNullOrEmpty()) return false
        val prefs = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        val saved = prefs.getString(tokenKey(action, account, callId), null) ?: return false
        val want = saved.substringBefore('|')
        val until = saved.substringAfterLast('|', "").toLongOrNull() ?: 0L
        val ok = MessageDigest.isEqual(want.toByteArray(), token.toByteArray()) && until >= System.currentTimeMillis()
        if (ok && action != "open") {
            val ed = prefs.edit()
            for (a in ACTIONS) ed.remove(tokenKey(a, account, callId))
            ed.commit()
        }
        return ok
    }

    /** The intent of one call action, for `target` (an activity, or [CallActionReceiver]). */
    private fun callIntent(ctx: Context, target: Class<*>, action: String, data: Map<String, String?>, token: String, account: String): Intent {
        val i = Intent(ctx, target)
            .setAction(actionName(action))
            .putExtra(EXTRA_ACTION, action)
            .putExtra(EXTRA_TOKEN, token)
            .putExtra(EXTRA_ACCOUNT, account)
        if (target != CallActionReceiver::class.java) i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        for (k in FIELDS) i.putExtra("call_$k", data[k] ?: "")
        return i
    }

    private fun intentFor(ctx: Context, action: String, data: Map<String, String?>, code: Int, token: String, account: String, target: Class<*> = MainActivity::class.java): PendingIntent {
        val i = callIntent(ctx, target, action, data, token, account)
        val flags = PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        return if (target == CallActionReceiver::class.java) {
            PendingIntent.getBroadcast(ctx, code, i, flags)
        } else {
            PendingIntent.getActivity(ctx, code, i, flags)
        }
    }

    /**
     * The intent that answers `call` (fields of [fromIntent]) in MainActivity, made in this
     * process for the full-screen call screen ([IncomingCallActivity]) with the call's live
     * "answer" token; null when the call cannot be answered any more.
     */
    fun answerIntent(ctx: Context, call: Map<String, String>): Intent? {
        val account = call["account"] ?: ""
        val callId = call["call_id"] ?: return null
        val saved = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(tokenKey("answer", account, callId), null) ?: return null
        val until = saved.substringAfterLast('|', "").toLongOrNull() ?: 0L
        if (until < System.currentTimeMillis()) return null
        return callIntent(ctx, MainActivity::class.java, "answer", call, saved.substringBefore('|'), account)
    }

    /**
     * `call` is declined here (the full-screen call screen's button, or the notification's
     * through [CallActionReceiver]): the ringing stops at once, and the Flutter side sends
     * `call.decline` without opening the app's screen ([AppEngine.deliver] starts it in the
     * background when it is not running). `checked`: the call's decline token was already
     * taken (an intent checked by [fromIntent]).
     */
    fun decline(ctx: Context, call: Map<String, String>, checked: Boolean) {
        val account = call["account"] ?: ""
        val callId = call["call_id"] ?: return
        if (!checked) {
            val saved = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(tokenKey("decline", account, callId), null) ?: run {
                cancel(ctx, account, callId)
                return
            }
            if (!takeToken(ctx, "decline", account, callId, saved.substringBefore('|'))) {
                cancel(ctx, account, callId)
                return
            }
        }
        cancel(ctx, account, callId)
        MagnupTelecom.end(ctx, account, callId, "rejected")
        val m = HashMap(call)
        m["action"] = "decline"
        AppEngine.deliver(ctx, m)
    }

    /** Is `account`'s call `callId` still ringing here (its notification is up)? */
    fun ringing(ctx: Context, account: String?, callId: String): Boolean {
        val nm = ctx.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        val nid = notifId(account ?: "", callId)
        return try {
            nm.activeNotifications.any { it.id == nid }
        } catch (_: Exception) {
            true
        }
    }

    /**
     * Whether an incoming call can ring here: "ok", "denied" (notifications are off for the
     * app, or Android 13+ was not given the permission) or "channel" (the "Incoming calls"
     * category was switched off in the system settings).
     */
    fun state(ctx: Context): String {
        val nm = ctx.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        if (Build.VERSION.SDK_INT >= 33 &&
            ctx.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) return "denied"
        if (!nm.areNotificationsEnabled()) return "denied"
        val ch = nm.getNotificationChannel(CHANNEL)
        if (ch != null && ch.importance == NotificationManager.IMPORTANCE_NONE) return "channel"
        return "ok"
    }

    /**
     * Shows the incoming call notification; false when Android does not let it ring.
     * `telecom`: also hand the call to Android's call system (4.2.2, [MagnupTelecom]).
     */
    fun show(ctx: Context, data: Map<String, String?>, account: String? = null, silent: Boolean = false, telecom: Boolean = true): Boolean {
        // Call ids are numbers; anything else is not a call this app can take.
        val id = data["call_id"]?.takeIf { it.isNotEmpty() && it.length <= 18 && it.all(Char::isDigit) } ?: return false
        // The phone may be asleep: keep the CPU up long enough for the ring to start and for
        // the Flutter side to follow up (a few seconds, released by itself).
        wakeBriefly(ctx)
        if (Build.VERSION.SDK_INT >= 33 &&
            ctx.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) return false
        val nm = ctx.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        val res = AppLocale.context(ctx)
        ensureChannel(nm, res)
        if (silent) ensureSilentChannel(nm, res)
        val acc = account ?: ""
        val nid = notifId(acc, id)
        val name = data["from_name"]?.takeIf { it.isNotBlank() } ?: data["from"]?.takeIf { it.isNotBlank() } ?: "Magnup"
        val video = data["video"] == "true" || data["video"] == "1"
        val tokens = newTokens(ctx, acc, id)
        synchronized(shown) { shown[callKey(acc, id)] = HashMap(data) }
        val open = intentFor(ctx, "open", data, nid * 4, tokens.getValue("open"), acc)
        val answer = intentFor(ctx, "answer", data, nid * 4 + 1, tokens.getValue("answer"), acc)
        // 4.2.1: "Decline" is a broadcast, not an activity: on the lock screen Android asks
        // to unlock before it opens an activity from a notification button, and declining
        // needs no screen (the Flutter side sends call.decline in the background).
        val decline = intentFor(ctx, "decline", data, nid * 4 + 2, tokens.getValue("decline"), acc, CallActionReceiver::class.java)
        // 4.2.1: on a locked or sleeping phone the call fills the screen with its own small
        // native screen (Answer / Decline at once, also while Flutter is still starting),
        // not with the app.
        val full = intentFor(ctx, "open", data, nid * 4 + 3, tokens.getValue("open"), acc, IncomingCallActivity::class.java)

        fun base(): Notification.Builder = Notification.Builder(ctx, if (silent) CHANNEL_SILENT else CHANNEL)
            .setSmallIcon(R.drawable.ic_stat_magnup)
            .setContentTitle(name)
            .setContentText(res.getString(if (video) R.string.call_video else R.string.call_voice))
            .setCategory(Notification.CATEGORY_CALL)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setContentIntent(open)
            // Fills the screen when the phone is locked or idle; a heads-up otherwise.
            // Android 14+ needs USE_FULL_SCREEN_INTENT granted (Settings → Notifications).
            .setFullScreenIntent(full, true)
            .setOngoing(true)
            .setAutoCancel(false)
            .setTimeoutAfter(RING_MS)
            .setColor(0xFFFF6640.toInt())

        fun plain(): Notification = base()
            .addAction(Notification.Action.Builder(null, res.getString(R.string.call_decline), decline).build())
            .addAction(Notification.Action.Builder(null, res.getString(R.string.call_answer), answer).build())
            .build()

        var n: Notification = if (Build.VERSION.SDK_INT >= 31) {
            try {
                val person = Person.Builder().setName(name).setImportant(true).build()
                base().setStyle(Notification.CallStyle.forIncomingCall(person, decline, answer)).build()
            } catch (e: Exception) {
                plain()
            }
        } else {
            plain()
        }
        // The ringtone repeats until answered, declined or timed out.
        if (!silent) n.flags = n.flags or Notification.FLAG_INSISTENT
        if (telecom && !silent) MagnupTelecom.incoming(ctx, acc, id, name, data["from"] ?: "", video)
        try {
            nm.notify(nid, n)
        } catch (e: Exception) {
            // A CallStyle the system refused (no full-screen permission on some builds).
            n = plain()
            if (!silent) n.flags = n.flags or Notification.FLAG_INSISTENT
            try {
                nm.notify(nid, n)
            } catch (_: Exception) {
                return false
            }
        }
        return state(ctx) == "ok"
    }

    /**
     * Stops the ringtone and vibration of `account`'s call `callId` and keeps it on screen
     * (the call screen's volume buttons, 4.2.1): the same notification, moved to a channel
     * without sound, which makes Android stop what the old one plays.
     */
    fun silence(ctx: Context, account: String?, callId: String) {
        val acc = account ?: ""
        val data = synchronized(shown) { shown[callKey(acc, callId)] } ?: return
        if (!ringing(ctx, acc, callId)) return
        show(ctx, data, acc, silent = true, telecom = false)
    }

    private fun wakeBriefly(ctx: Context) {
        try {
            val pm = ctx.getSystemService(Context.POWER_SERVICE) as android.os.PowerManager
            pm.newWakeLock(android.os.PowerManager.PARTIAL_WAKE_LOCK, "magnup:ring").apply {
                setReferenceCounted(false)
                acquire(10_000L)
            }
        } catch (_: Exception) {
        }
    }

    private fun ensureSilentChannel(nm: NotificationManager, res: Context) {
        val name = res.getString(R.string.call_channel_silent_name)
        val desc = res.getString(R.string.call_channel_silent_desc)
        nm.getNotificationChannel(CHANNEL_SILENT)?.let {
            if (it.name != name || it.description != desc) {
                it.name = name
                it.description = desc
                nm.createNotificationChannel(it)
            }
            return
        }
        nm.createNotificationChannel(
            NotificationChannel(CHANNEL_SILENT, name, NotificationManager.IMPORTANCE_HIGH).apply {
                description = desc
                setSound(null, null)
                enableVibration(false)
                lockscreenVisibility = Notification.VISIBILITY_PUBLIC
            }
        )
    }

    /** Takes away the notification of `account`'s call `callId` (null: shown without one). */
    fun cancel(ctx: Context, account: String?, callId: String) {
        val nm = ctx.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        nm.cancel(notifId(account ?: "", callId))
        synchronized(shown) { shown.remove(callKey(account ?: "", callId)) }
        // The full-screen call screen of the same call goes with it.
        IncomingCallActivity.close(account ?: "", callId)
    }

    /**
     * The call fields (and "action", and "account": the account it was shown for) of an
     * intent made by [intentFor], or null. Intents from elsewhere (another app, a web
     * page's intent: link) lack the call's live token and are ignored, so they cannot
     * answer a call or show the app over the lock screen.
     */
    fun fromIntent(ctx: Context, i: Intent?): HashMap<String, String>? {
        val action = i?.getStringExtra(EXTRA_ACTION) ?: return null
        if (action !in ACTIONS || i.action != actionName(action)) return null
        val callId = i.getStringExtra("call_call_id") ?: return null
        if (callId.isEmpty() || !callId.all(Char::isDigit)) return null
        val account = i.getStringExtra(EXTRA_ACCOUNT) ?: ""
        if (!takeToken(ctx, action, account, callId, i.getStringExtra(EXTRA_TOKEN))) return null
        val m = HashMap<String, String>()
        m["action"] = action
        m["account"] = account
        for (k in FIELDS) m[k] = i.getStringExtra("call_$k") ?: ""
        return m
    }
}
