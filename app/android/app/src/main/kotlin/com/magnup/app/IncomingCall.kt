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
 * repeating and vibration, shown on the lock screen. "Answer" / "Decline" and the
 * notification itself open MainActivity with the call's fields; the Flutter side then
 * connects and sends `call.accept` / `call.decline`. `{"type":"call_end","call_id"}`, the
 * app, or 45 seconds take it away.
 *
 * MainActivity is exported (deep links, the launcher), so any app could send it an intent
 * with these extras. Each shown call therefore gets a random token, kept in the app's
 * private preferences and put only into its own PendingIntents; [fromIntent] accepts an
 * intent only with the matching token (used once) and the matching CALL_* action.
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

    /** Intent extra on MainActivity: "open", "answer" or "decline". */
    const val EXTRA_ACTION = "magnup_call"

    /** Intent extra: the per-call token made by [show]. */
    private const val EXTRA_TOKEN = "magnup_call_token"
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
    private const val RING_MS = 45_000L

    private fun notifId(callId: String): Int = 0x4300 + ((callId.toLongOrNull() ?: callId.hashCode().toLong()) and 0xFFFF).toInt()

    /** A push's fields; returns true when it was about a call. */
    fun handlePush(ctx: Context, data: Map<String, String?>): Boolean {
        return when (data["type"]) {
            "call" -> {
                val acc = accountFor(ctx, data)
                // In front the app rings itself (its ringing card), so no second ring.
                if (acc != null && !MainActivity.inFront) show(ctx, data, acc)
                true
            }
            "call_end" -> {
                val acc = accountFor(ctx, data)
                val id = data["call_id"]
                if (acc != null && id != null) {
                    val owner = owner(ctx, id)
                    if (owner == null || owner == acc) cancel(ctx, id)
                }
                true
            }
            else -> false
        }
    }

    /** The account a shown call notification belongs to (null: not recorded). */
    private fun owner(ctx: Context, callId: String): String? {
        val v = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString("o_$callId", null) ?: return null
        return v.substringBeforeLast('|')
    }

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

    /** A fresh token for `callId`, valid while the call can ring (plus a margin). */
    private fun newToken(ctx: Context, callId: String): String {
        val b = ByteArray(16)
        SecureRandom().nextBytes(b)
        val token = b.joinToString("") { "%02x".format(it) }
        val prefs = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        val now = System.currentTimeMillis()
        val ed = prefs.edit()
        // Old calls' tokens are not needed any more.
        for ((k, v) in prefs.all) {
            val until = (v as? String)?.substringAfterLast('|', "")?.toLongOrNull() ?: 0L
            if (until < now) ed.remove(k)
        }
        ed.putString("t_$callId", "$token|${now + RING_MS + 120_000L}").apply()
        return token
    }

    /** Is `token` the live token of `callId`? Used once: a match removes it. */
    private fun takeToken(ctx: Context, callId: String, token: String?): Boolean {
        if (token.isNullOrEmpty()) return false
        val prefs = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        val saved = prefs.getString("t_$callId", null) ?: return false
        val want = saved.substringBefore('|')
        val until = saved.substringAfterLast('|', "").toLongOrNull() ?: 0L
        val ok = MessageDigest.isEqual(want.toByteArray(), token.toByteArray()) && until >= System.currentTimeMillis()
        if (ok) prefs.edit().remove("t_$callId").commit()
        return ok
    }

    private fun intentFor(ctx: Context, action: String, data: Map<String, String?>, code: Int, token: String): PendingIntent {
        val i = Intent(ctx, MainActivity::class.java)
            .setAction(actionName(action))
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
            .putExtra(EXTRA_ACTION, action)
            .putExtra(EXTRA_TOKEN, token)
        for (k in FIELDS) i.putExtra("call_$k", data[k] ?: "")
        return PendingIntent.getActivity(ctx, code, i, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
    }

    fun show(ctx: Context, data: Map<String, String?>, account: String? = null) {
        // Call ids are numbers; anything else is not a call this app can take.
        val id = data["call_id"]?.takeIf { it.isNotEmpty() && it.length <= 18 && it.all(Char::isDigit) } ?: return
        if (Build.VERSION.SDK_INT >= 33 &&
            ctx.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) return
        val nm = ctx.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        val res = AppLocale.context(ctx)
        ensureChannel(nm, res)
        val nid = notifId(id)
        val name = data["from_name"]?.takeIf { it.isNotBlank() } ?: data["from"]?.takeIf { it.isNotBlank() } ?: "Magnup"
        val video = data["video"] == "true" || data["video"] == "1"
        val token = newToken(ctx, id)
        if (account != null) {
            ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit()
                .putString("o_$id", "$account|${System.currentTimeMillis() + RING_MS + 120_000L}").apply()
        }
        val open = intentFor(ctx, "open", data, nid * 4, token)
        val answer = intentFor(ctx, "answer", data, nid * 4 + 1, token)
        val decline = intentFor(ctx, "decline", data, nid * 4 + 2, token)

        fun base(): Notification.Builder = Notification.Builder(ctx, CHANNEL)
            .setSmallIcon(R.drawable.ic_stat_magnup)
            .setContentTitle(name)
            .setContentText(res.getString(if (video) R.string.call_video else R.string.call_voice))
            .setCategory(Notification.CATEGORY_CALL)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setContentIntent(open)
            // Fills the screen when the phone is locked or idle; a heads-up otherwise.
            // Android 14+ needs USE_FULL_SCREEN_INTENT granted (Settings → Notifications).
            .setFullScreenIntent(open, true)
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
        n.flags = n.flags or Notification.FLAG_INSISTENT
        try {
            nm.notify(nid, n)
        } catch (e: Exception) {
            // A CallStyle the system refused (no full-screen permission on some builds).
            n = plain()
            n.flags = n.flags or Notification.FLAG_INSISTENT
            try {
                nm.notify(nid, n)
            } catch (_: Exception) {
            }
        }
    }

    fun cancel(ctx: Context, callId: String) {
        val nm = ctx.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        nm.cancel(notifId(callId))
    }

    /**
     * The call fields (and "action") of an intent made by [intentFor], or null. Intents
     * from elsewhere (another app, a web page's intent: link) lack the call's live token
     * and are ignored, so they cannot answer a call or show the app over the lock screen.
     */
    fun fromIntent(ctx: Context, i: Intent?): HashMap<String, String>? {
        val action = i?.getStringExtra(EXTRA_ACTION) ?: return null
        if (action !in ACTIONS || i.action != actionName(action)) return null
        val callId = i.getStringExtra("call_call_id") ?: return null
        if (callId.isEmpty() || !callId.all(Char::isDigit)) return null
        if (!takeToken(ctx, callId, i.getStringExtra(EXTRA_TOKEN))) return null
        val m = HashMap<String, String>()
        m["action"] = action
        for (k in FIELDS) m[k] = i.getStringExtra("call_$k") ?: ""
        return m
    }
}
