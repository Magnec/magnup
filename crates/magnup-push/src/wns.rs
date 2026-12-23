//! Windows Push Notification Service (WNS) for the Windows app (karar 0058, docs/WINDOWS.md).
//!
//! The Windows app gets a *channel URI* from Windows (`https://*.notify.windows.com/...`)
//! and registers it with each Magnup server (`push.register {kind: "wns"}`). Servers send
//! `POST /v1/wake {"token": <channel URI>, "kind": "wns", ...}` here; only this gateway
//! holds the app's WNS credentials (Package SID and client secret from Partner Center,
//! `/etc/magnup-push/wns.json`).
//!
//! A packaged Win32 app cannot run code for a push while it is closed, so WNS gets
//! **toasts** that Windows shows by itself:
//!
//! - a message wake-up becomes a toast without content ("New message", in the account's
//!   language, with the server's name); clicking it opens the app (`magnup://open`);
//! - a call becomes an incoming-call toast (caller, voice or video, Answer / Decline);
//!   each launches the app with the call's fields and its `mac` (PROTOCOL §36) as a
//!   `magnup://call?...` link, and the app acts only when the mac checks;
//! - a call's end removes that toast (HTTP DELETE with `X-WNS-Match`).
//!
//! Every visible word comes from the table below, not from the server; only names
//! (caller, server) pass through, as they do for FCM. Channel URIs are checked to point
//! at WNS (`https://*.notify.windows.com`), so a server cannot make this gateway send
//! requests elsewhere, and redirects are not followed.

use reqwest::Url;
use serde_json::Value;
use std::time::{Duration, Instant};

/// WNS credentials (`/etc/magnup-push/wns.json`):
/// `{"package_sid": "ms-app://S-1-15-2-...", "client_secret": "...", "token_uri"?: "...", "scope"?: "..."}`.
/// `token_uri` and `scope` default to the classic WNS OAuth endpoint.
pub struct WnsAccount {
    pub sid: String,
    pub secret: String,
    pub token_uri: String,
    pub scope: String,
}

impl std::fmt::Debug for WnsAccount {
    // Never print the secret (logs, panics).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WnsAccount").field("sid", &self.sid).field("token_uri", &self.token_uri).finish_non_exhaustive()
    }
}

pub const DEFAULT_TOKEN_URI: &str = "https://login.live.com/accesstoken.srf";
pub const DEFAULT_SCOPE: &str = "notify.windows.com";

/// Reads the credentials. `Ok(None)`: the file is not there (WNS is off).
pub fn load(path: &str) -> Result<Option<WnsAccount>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{path}: {e}")),
    };
    // The parse error could quote the secret: say only where it failed.
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("{path}: geçersiz JSON (satır {})", e.line()))?;
    let get = |k: &str| v.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let sid = get("package_sid").ok_or(format!("{path}: 'package_sid' yok"))?;
    if !sid.starts_with("ms-app://") {
        return Err(format!("{path}: 'package_sid' ms-app:// ile başlamalı"));
    }
    let secret = get("client_secret").ok_or(format!("{path}: 'client_secret' yok"))?;
    let token_uri = get("token_uri").unwrap_or_else(|| DEFAULT_TOKEN_URI.into());
    if !token_uri.starts_with("https://") {
        return Err(format!("{path}: 'token_uri' https:// ile başlamalı"));
    }
    Ok(Some(WnsAccount { sid, secret, token_uri, scope: get("scope").unwrap_or_else(|| DEFAULT_SCOPE.into()) }))
}

/// Is `uri` a WNS channel URI? https, no user info, default port, a host name under
/// `notify.windows.com` (never an address).
pub fn channel_ok(uri: &str) -> bool {
    if uri.len() > 2048 {
        return false;
    }
    let Ok(u) = Url::parse(uri) else { return false };
    if u.scheme() != "https" || !u.username().is_empty() || u.password().is_some() || u.port().is_some() {
        return false;
    }
    match u.host() {
        Some(url::Host::Domain(h)) => {
            let h = h.to_ascii_lowercase();
            h.ends_with(".notify.windows.com") && h.len() > ".notify.windows.com".len()
        }
        _ => false,
    }
}

/// Where a request for `channel` goes: the channel itself, or (tests) the same path and
/// query on `base`.
pub fn target(channel: &str, base: Option<&str>) -> Option<Url> {
    let u = Url::parse(channel).ok()?;
    match base {
        None => Some(u),
        Some(b) => {
            let mut t = Url::parse(b).ok()?;
            t.set_path(u.path());
            t.set_query(u.query());
            Some(t)
        }
    }
}

/// The words of the toasts. Every language the server has (crates/magnupd/locales);
/// anything else falls back to English.
struct Words {
    new_message: &'static str,
    voice_call: &'static str,
    video_call: &'static str,
    answer: &'static str,
    decline: &'static str,
}

fn words(lang: &str) -> &'static Words {
    const TR: Words = Words { new_message: "Yeni mesaj", voice_call: "Sesli arama", video_call: "Görüntülü arama", answer: "Yanıtla", decline: "Reddet" };
    const EN: Words = Words { new_message: "New message", voice_call: "Voice call", video_call: "Video call", answer: "Answer", decline: "Decline" };
    let primary = lang.split(['-', '_']).next().unwrap_or("").to_ascii_lowercase();
    match primary.as_str() {
        "tr" => &TR,
        _ => &EN,
    }
}

/// Text for XML content and attribute values. Control characters are dropped (XML 1.0
/// cannot carry them).
pub fn xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if (c as u32) < 0x20 && c != '\t' => {}
            c => out.push(c),
        }
    }
    out
}

/// A toast tag (WNS allows 16 characters): the first 16 hex digits of a hash, so the
/// same server (or the same call) always gets the same tag.
pub fn tag(prefix: &str, parts: &[&str]) -> String {
    use sha2::Digest;
    let mut h = sha2::Sha256::new();
    for p in parts {
        h.update(p.as_bytes());
        h.update([0u8]);
    }
    let d = h.finalize();
    let mut s = String::from(prefix);
    for b in d.iter() {
        if s.len() >= 16 {
            break;
        }
        s.push_str(&format!("{b:02x}"));
    }
    s.truncate(16);
    s
}

/// `magnup://<what>?k=v&...` (form-encoded values).
fn link(what: &str, pairs: &[(&str, &str)]) -> String {
    let mut u = Url::parse(&format!("magnup://{what}")).expect("static");
    {
        let mut q = u.query_pairs_mut();
        for (k, v) in pairs {
            if !v.is_empty() {
                q.append_pair(k, v);
            }
        }
    }
    u.to_string()
}

/// A message toast: no content, just "New message" and the server's name. Clicking it
/// opens the app.
pub fn message_toast(lang: &str, server: &str, server_name: &str) -> String {
    let w = words(lang);
    let title = if server_name.trim().is_empty() { "Magnup" } else { server_name.trim() };
    let launch = link("open", &[("server", server)]);
    format!(
        r#"<toast launch="{}" activationType="protocol"><visual><binding template="ToastGeneric"><text>{}</text><text>{}</text></binding></visual></toast>"#,
        xml(&launch),
        xml(title),
        xml(w.new_message)
    )
}

/// An incoming-call toast for a checked call message (`call` from [`super::call_data`]).
/// The buttons and the toast itself start the app with the call's fields and `mac`.
pub fn call_toast(lang: &str, call: &serde_json::Map<String, Value>) -> String {
    let w = words(lang);
    let f = |k: &str| call.get(k).and_then(Value::as_str).unwrap_or("");
    let name = if f("from_name").trim().is_empty() { f("from") } else { f("from_name").trim() };
    let video = f("video") == "true";
    let kind = if video { w.video_call } else { w.voice_call };
    let line = if f("server_name").trim().is_empty() { kind.to_string() } else { format!("{kind} · {}", f("server_name").trim()) };
    let fields = |action: &'static str| {
        link(
            "call",
            &[
                ("type", "call"),
                ("call_id", f("call_id")),
                ("from", f("from")),
                ("video", f("video")),
                ("server", f("server")),
                ("mac", f("mac")),
                ("action", action),
            ],
        )
    };
    format!(
        concat!(
            r#"<toast scenario="incomingCall" duration="long" launch="{}" activationType="protocol">"#,
            r#"<visual><binding template="ToastGeneric"><text>{}</text><text>{}</text></binding></visual>"#,
            r#"<audio src="ms-winsoundevent:Notification.Looping.Call" loop="true"/>"#,
            r#"<actions><action content="{}" arguments="{}" activationType="protocol"/><action content="{}" arguments="{}" activationType="protocol"/></actions>"#,
            r#"</toast>"#
        ),
        xml(&fields("open")),
        xml(name),
        xml(&line),
        xml(w.answer),
        xml(&fields("answer")),
        xml(w.decline),
        xml(&fields("decline")),
    )
}

/// The cached OAuth access token for WNS, valid until the instant.
pub type Access = Option<(String, Instant)>;

/// Gets an access token with the client credentials (Package SID + secret).
pub async fn fetch_token(http: &reqwest::Client, acc: &WnsAccount) -> Result<(String, Instant), String> {
    let r = http
        .post(&acc.token_uri)
        .form(&[("grant_type", "client_credentials"), ("client_id", acc.sid.as_str()), ("client_secret", acc.secret.as_str()), ("scope", acc.scope.as_str())])
        .send()
        .await
        .map_err(|e| format!("wns token: {}", e.without_url()))?;
    let status = r.status();
    let v: Value = r.json().await.unwrap_or(Value::Null);
    let Some(t) = v.get("access_token").and_then(Value::as_str) else {
        // Only the error code: the answer never holds the secret, but keep logs short.
        let code = v.get("error").and_then(Value::as_str).unwrap_or("");
        return Err(format!("wns token {status} {code}"));
    };
    let life = v.get("expires_in").and_then(|e| e.as_u64().or_else(|| e.as_str().and_then(|s| s.parse().ok()))).unwrap_or(3600);
    let life = life.saturating_sub(300).max(60);
    Ok((t.to_string(), Instant::now() + Duration::from_secs(life)))
}

/// Shortens a channel URI for logs (its token is a secret of the device).
pub fn redact(channel: &str) -> String {
    match Url::parse(channel) {
        Ok(u) => format!("https://{}/…", u.host_str().unwrap_or("?")),
        Err(_) => "?".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_wns_channels() {
        assert!(channel_ok("https://wns2-db5p.notify.windows.com/w/?token=AwYAAAB%2bAbc"));
        assert!(channel_ok("https://DB5P.Notify.Windows.com/?token=x"));
        for bad in [
            "http://db5p.notify.windows.com/?token=x",
            "https://notify.windows.com/?token=x",
            "https://db5p.notify.windows.com.evil.example/?token=x",
            "https://evilnotify.windows.com/?token=x",
            "https://user@db5p.notify.windows.com/?token=x",
            "https://db5p.notify.windows.com:8443/?token=x",
            "https://127.0.0.1/?token=x",
            "https://[::1]/x",
            "ftp://db5p.notify.windows.com/x",
            "notify.windows.com",
            "",
        ] {
            assert!(!channel_ok(bad), "{bad}");
        }
        assert!(!channel_ok(&format!("https://a.notify.windows.com/?token={}", "x".repeat(2100))));
    }

    #[test]
    fn toasts_carry_fixed_words_and_escaped_names() {
        let t = message_toast("tr-TR", "https://chat.example.org", "Örnek <b>&");
        assert!(t.contains("<text>Yeni mesaj</text>"), "{t}");
        assert!(t.contains("<text>Örnek &lt;b&gt;&amp;</text>"), "{t}");
        assert!(t.contains(r#"launch="magnup://open?server=https%3A%2F%2Fchat.example.org""#), "{t}");
        assert!(message_toast("de", "", "").contains("<text>New message</text><"));

        let call = json!({"type": "call", "call_id": "42", "from": "ayse", "from_name": "Ayşe \"A\"", "video": "true",
            "server": "https://chat.example.org", "server_name": "Örnek", "mac": "fUA-yBLZ5WuUnk8nmSBCRkI3vCldkj7pnaROXoQBrew"});
        let t = call_toast("en", call.as_object().unwrap());
        assert!(t.starts_with(r#"<toast scenario="incomingCall""#), "{t}");
        assert!(t.contains("<text>Ayşe &quot;A&quot;</text><text>Video call · Örnek</text>"), "{t}");
        assert!(t.contains(r#"content="Answer""#) && t.contains(r#"content="Decline""#));
        // The link is form-encoded, then escaped for the attribute (& → &amp;).
        assert!(t.contains("magnup://call?type=call&amp;call_id=42&amp;from=ayse&amp;video=true&amp;server=https%3A%2F%2Fchat.example.org&amp;mac=fUA-yBLZ5WuUnk8nmSBCRkI3vCldkj7pnaROXoQBrew&amp;action=answer"), "{t}");
        assert!(t.contains("action=decline") && t.contains("action=open"));
        // XML-hostile control characters are dropped.
        assert_eq!(xml("a\u{1}b\tc"), "ab\tc");
    }

    #[test]
    fn tags_fit_wns() {
        let a = tag("c", &["https://x", "42"]);
        assert_eq!(a.len(), 16);
        assert!(a.starts_with('c'));
        assert_eq!(a, tag("c", &["https://x", "42"]));
        assert_ne!(a, tag("c", &["https://x", "43"]));
        assert_ne!(tag("c", &["ab", "c"]), tag("c", &["a", "bc"]));
    }

    #[test]
    fn credentials_file() {
        let dir = std::env::temp_dir().join(format!("magnup-push-wns-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("wns.json");
        let ps = p.to_str().unwrap();
        assert!(load(ps).unwrap().is_none(), "no file: WNS off");
        std::fs::write(&p, r#"{"package_sid": "ms-app://S-1-15-2-1", "client_secret": "gizli-deger"}"#).unwrap();
        let a = load(ps).unwrap().unwrap();
        assert_eq!(a.token_uri, DEFAULT_TOKEN_URI);
        assert_eq!(a.scope, DEFAULT_SCOPE);
        assert!(!format!("{a:?}").contains("gizli"), "the secret is never printed");
        std::fs::write(&p, r#"{"package_sid": "S-1-15-2-1", "client_secret": "x"}"#).unwrap();
        assert!(load(ps).is_err());
        std::fs::write(&p, r#"{"package_sid": "ms-app://S-1", "client_secret": "gizli-deger""#).unwrap();
        let e = load(ps).unwrap_err();
        assert!(!e.contains("gizli"), "{e}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn test_base_keeps_path_and_query() {
        let t = target("https://db5p.notify.windows.com/w/?token=abc", Some("http://127.0.0.1:9")).unwrap();
        assert_eq!(t.as_str(), "http://127.0.0.1:9/w/?token=abc");
        assert_eq!(redact("https://db5p.notify.windows.com/w/?token=abc"), "https://db5p.notify.windows.com/…");
    }
}
