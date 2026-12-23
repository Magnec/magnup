package com.magnup.app

import org.json.JSONObject
import org.unifiedpush.android.connector.data.PushMessage
import org.unifiedpush.flutter.connector.UnifiedPushService

/**
 * UnifiedPush messages (replaces the plugin's service in the manifest, as its
 * documentation describes). A call push (karar 0053 §B.5, a JSON body) rings natively at
 * once; then every message goes on to the Flutter side as before.
 */
class MagnupPushService : UnifiedPushService() {
    override fun onMessage(message: PushMessage, instance: String) {
        try {
            val text = String(message.content, Charsets.UTF_8).trim()
            // Only a body the server encrypted with this phone's Web Push keys can ring: a
            // plain one could come from anyone who learned the endpoint address.
            if (message.decrypted && text.startsWith("{")) {
                val j = JSONObject(text)
                val data = IncomingCall.FIELDS.associateWith { k ->
                    if (j.has(k) && !j.isNull(k)) j.get(k).toString() else null
                }
                IncomingCall.handlePush(this, data)
            }
        } catch (_: Exception) {
            // Not JSON: an ordinary wake-up ("magnup").
        }
        super.onMessage(message, instance)
    }
}
