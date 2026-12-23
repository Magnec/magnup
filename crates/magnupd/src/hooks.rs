//! Incoming webhook bodies (karar 0047): Magnup `{text}`, Discord `{content, embeds}`,
//! Slack `{text, attachments, blocks}` and AzuraCast's "now playing" JSON all become a
//! message text plus optional cards (`extra.embeds`).

use std::collections::HashMap;
use std::sync::Mutex;

use serde_json::{json, Value};

use crate::embeds;

/// What a webhook call posts.
#[derive(Debug, PartialEq)]
pub enum Hook {
    /// `card_only`: the text only repeats the card (apps show just the card; the text is for
    /// notifications, search and IRC).
    Post { text: String, embeds: Vec<Value>, card_only: bool },
    /// Understood, but nothing new to say (the same song again, a station going quiet).
    Skip(&'static str),
}

/// The last AzuraCast song (or live show) each webhook announced.
static LAST: Mutex<Option<HashMap<i64, String>>> = Mutex::new(None);

pub const FORMATS: &str = "Send JSON: Magnup {\"text\": \"…\"}, Discord {\"content\": \"…\", \"embeds\": […]}, Slack {\"text\": \"…\", \"attachments\": […]} or an AzuraCast \"now playing\" web hook";

/// Turns a body into a post. `hook` is the webhook id (for AzuraCast's repeat check).
pub fn parse(hook: i64, body: &[u8]) -> Result<Hook, String> {
    let v: Value = serde_json::from_slice(body).map_err(|_| FORMATS.to_string())?;
    if !v.is_object() {
        return Err(FORMATS.into());
    }
    if let Some(np) = azuracast(&v) {
        return Ok(now_playing(hook, np));
    }
    let mut embeds = Vec::new();
    // Discord (and Magnup) cards.
    if let Some(e) = v.get("embeds") {
        embeds = embeds::sanitize(e)?;
    }
    // Slack attachments become cards too.
    if let Some(Value::Array(atts)) = v.get("attachments") {
        let cards: Vec<Value> = atts.iter().map(slack_attachment).collect();
        embeds.extend(embeds::sanitize(&Value::Array(cards))?);
        if embeds.len() > embeds::MAX_EMBEDS {
            return Err(format!("at most {} embeds per message", embeds::MAX_EMBEDS));
        }
    }
    let mut text = v.get("text").or(v.get("content")).and_then(Value::as_str).map(|s| slack_links(s.trim())).unwrap_or_default();
    // Slack blocks: the section texts, one per line.
    if text.is_empty() {
        if let Some(Value::Array(blocks)) = v.get("blocks") {
            let lines: Vec<String> = blocks
                .iter()
                .filter_map(|b| b["text"]["text"].as_str().or(b["text"].as_str()))
                .map(|s| slack_links(s.trim()))
                .filter(|s| !s.is_empty())
                .collect();
            text = lines.join("\n");
        }
    }
    if text.is_empty() && embeds.is_empty() {
        return Err(format!("`text` is required. {FORMATS}"));
    }
    if text.is_empty() {
        text = embeds::summary(&embeds);
    }
    Ok(Hook::Post { text, embeds, card_only: false })
}

/// AzuraCast's NowPlaying object, wherever the body keeps it.
fn azuracast(v: &Value) -> Option<&Value> {
    let looks = |x: &Value| x.get("now_playing").is_some_and(|n| n.get("song").is_some()) && x.get("station").is_some();
    if looks(v) {
        return Some(v);
    }
    // Some versions wrap it: {"np": {...}} or {"np": {"App\\Entity\\...": {...}}}.
    let np = v.get("np")?;
    if looks(np) {
        return Some(np);
    }
    np.as_object()?.values().find(|x| looks(x))
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).map(str::trim).unwrap_or("")
}

fn now_playing(hook: i64, np: &Value) -> Hook {
    let station = &np["station"];
    let name = s(station, "name");
    if np.get("is_online").and_then(Value::as_bool) == Some(false) {
        return Hook::Skip("station offline");
    }
    let live = &np["live"];
    let is_live = live.get("is_live").and_then(Value::as_bool).unwrap_or(false);
    let cur = &np["now_playing"];
    let song = &cur["song"];
    let (artist, title) = (s(song, "artist"), s(song, "title"));
    // Songs without tags carry everything in "text" (" - ghoultown under the phantom moon").
    let raw = s(song, "text").trim_start_matches(['-', ' ']).trim();
    let track = match (artist.is_empty(), title.is_empty()) {
        (false, false) => format!("{artist} – {title}"),
        (true, false) => title.to_string(),
        _ => raw.to_string(),
    };
    let key = if is_live { format!("live:{}", s(live, "streamer_name")) } else { format!("song:{}", cur.get("sh_id").map(|x| x.to_string()).unwrap_or_else(|| track.clone())) };
    {
        let mut last = LAST.lock().unwrap();
        let map = last.get_or_insert_with(HashMap::new);
        if map.get(&hook) == Some(&key) {
            return Hook::Skip("same song");
        }
        map.insert(hook, key);
    }
    let listeners = np["listeners"]["current"].as_i64().or(np["listeners"]["total"].as_i64());
    let player = s(station, "public_player_url");
    let mut footer = name.to_string();
    if let Some(n) = listeners {
        footer.push_str(&format!(" · {}", tx!("hook.radio.listeners", n = n)));
    }
    let art = s(song, "art");
    let mut card = json!({ "color": "#FF643D", "footer": {"text": footer} });
    if is_live {
        let who = s(live, "streamer_name");
        let text = if who.is_empty() { tx!("hook.radio.live_started", station = name) } else { tx!("hook.radio.live", who = who, station = name) };
        card["title"] = json!(if who.is_empty() { tx!("hook.radio.live_title") } else { who.to_string() });
        if !track.is_empty() {
            card["description"] = json!(track);
        }
        if let Some(a) = s(live, "art").strip_prefix("https://").map(|r| format!("https://{r}")) {
            card["thumbnail"] = json!(a);
        }
        if player.starts_with("http") {
            card["url"] = json!(player);
        }
        return post(text, card);
    }
    if track.is_empty() {
        return Hook::Skip("no song");
    }
    let text = if name.is_empty() { tx!("hook.radio.now_playing", track = track) } else { tx!("hook.radio.now_playing_at", track = track, station = name) };
    card["title"] = json!(if title.is_empty() { track.clone() } else { title.to_string() });
    let mut desc = Vec::new();
    if !artist.is_empty() {
        desc.push(artist.to_string());
    }
    let album = s(song, "album");
    if !album.is_empty() {
        desc.push(album.to_string());
    }
    if !desc.is_empty() {
        card["description"] = json!(desc.join(" · "));
    }
    if art.starts_with("https://") {
        card["thumbnail"] = json!(art);
    }
    if player.starts_with("http") {
        card["url"] = json!(player);
    }
    card["author"] = json!({"name": tx!("hook.radio.now_playing_label")});
    post(text, card)
}

fn post(text: String, card: Value) -> Hook {
    let embeds = embeds::sanitize(&json!([card])).unwrap_or_default();
    let card_only = !embeds.is_empty();
    Hook::Post { text, embeds, card_only }
}

/// A Slack attachment as an embed-shaped object (checked afterwards).
fn slack_attachment(a: &Value) -> Value {
    let mut e = json!({});
    for (from, to) in [("title", "title"), ("title_link", "url"), ("image_url", "image"), ("thumb_url", "thumbnail"), ("footer", "footer")] {
        if let Some(x) = a.get(from).and_then(Value::as_str) {
            e[to] = json!(if to == "title" || to == "footer" { slack_links(x) } else { x.to_string() });
        }
    }
    let body = [a.get("pretext"), a.get("text")].into_iter().flatten().filter_map(Value::as_str).map(slack_links).collect::<Vec<_>>().join("\n");
    if !body.is_empty() {
        e["description"] = json!(body);
    }
    if let Some(c) = a.get("color").and_then(Value::as_str) {
        let c = match c {
            "good" => "#2EB67D",
            "warning" => "#ECB22E",
            "danger" => "#E01E5A",
            other => other,
        };
        if embeds::color(Some(&json!(c))).is_ok() {
            e["color"] = json!(c);
        }
    }
    if let Some(n) = a.get("author_name").and_then(Value::as_str) {
        e["author"] = json!({"name": n, "url": a.get("author_link"), "icon": a.get("author_icon")});
    }
    if let Some(Value::Array(f)) = a.get("fields") {
        e["fields"] = Value::Array(f.iter().map(|x| json!({"name": x["title"].as_str().unwrap_or(""), "value": slack_links(x["value"].as_str().unwrap_or("")), "inline": x["short"].as_bool().unwrap_or(false)})).collect());
    }
    if let Some(t) = a.get("ts").and_then(|t| t.as_f64().or_else(|| t.as_str().and_then(|s| s.parse().ok()))) {
        e["ts"] = json!((t * 1000.0) as i64);
    }
    e
}

/// Slack's `<https://x|label>` and `<https://x>` links as markdown.
fn slack_links(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after.find('>') {
            Some(j) if after[..j].starts_with("http") => {
                let inner = &after[..j];
                match inner.split_once('|') {
                    Some((u, l)) => out.push_str(&format!("[{l}]({u})")),
                    None => out.push_str(inner),
                }
                rest = &after[j + 1..];
            }
            _ => {
                out.push('<');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::PipeTr;

    fn azura(sh: i64, artist: &str, title: &str, text: &str) -> Vec<u8> {
        json!({"np": {"App\\Entity\\Api\\NowPlaying\\NowPlaying": {
            "station": {"name": "Frigbo", "public_player_url": "https://station.frigbo.com/public/frigbo"},
            "listeners": {"total": 3, "current": 3},
            "live": {"is_live": false, "streamer_name": ""},
            "now_playing": {"sh_id": sh, "song": {"text": text, "artist": artist, "title": title, "album": "Zombieland OST", "art": "https://station.frigbo.com/api/station/frigbo/art/x.jpg"}},
            "is_online": true
        }}})
        .to_string()
        .into_bytes()
    }

    #[test]
    fn azuracast_now_playing_once_per_song() {
        let Hook::Post { text, embeds, .. } = parse(900, &azura(1, "Doves", "Kingdom Of Rust", "Doves - Kingdom Of Rust")).unwrap() else { panic!() };
        assert_eq!(text.pipe_tr(), "🎵 Şimdi çalıyor: Doves – Kingdom Of Rust · Frigbo");
        assert_eq!(embeds[0]["title"], "Kingdom Of Rust");
        assert_eq!(embeds[0]["description"], "Doves · Zombieland OST");
        assert_eq!(embeds[0]["footer"]["text"].as_str().unwrap().pipe_tr(), "Frigbo · 3 dinleyici");
        assert!(embeds[0]["thumbnail"].as_str().unwrap().starts_with("https://station.frigbo.com/"));
        assert_eq!(parse(900, &azura(1, "Doves", "Kingdom Of Rust", "")).unwrap(), Hook::Skip("same song"));
        // Untagged files: the "text" field.
        let Hook::Post { text, .. } = parse(900, &azura(2, "", "", " - ghoultown under the phantom moon")).unwrap() else { panic!() };
        assert_eq!(text.pipe_tr(), "🎵 Şimdi çalıyor: ghoultown under the phantom moon · Frigbo");
    }

    #[test]
    fn discord_and_slack_and_plain() {
        assert_eq!(parse(1, br#"{"text":"Merhaba"}"#).unwrap(), Hook::Post { text: "Merhaba".into(), embeds: vec![], card_only: false });
        let Hook::Post { text, embeds, .. } = parse(1, br#"{"embeds":[{"title":"Derleme tamam","color":3066993}]}"#).unwrap() else { panic!() };
        assert_eq!((text.as_str(), embeds[0]["color"].as_str()), ("Derleme tamam", Some("#2ECC71")));
        let Hook::Post { text, embeds, .. } = parse(1, br#"{"text":"Bak: <https://magnup.com|site>","attachments":[{"title":"Uyar\u0131","color":"danger","fields":[{"title":"Sunucu","value":"chat","short":true}]}]}"#).unwrap() else { panic!() };
        assert_eq!(text, "Bak: [site](https://magnup.com)");
        assert_eq!(embeds[0]["color"], "#E01E5A");
        assert_eq!(embeds[0]["fields"][0]["inline"], true);
        let Hook::Post { text, .. } = parse(1, br#"{"blocks":[{"type":"section","text":{"type":"mrkdwn","text":"Bir"}},{"type":"divider"}]}"#).unwrap() else { panic!() };
        assert_eq!(text, "Bir");
        let e = parse(1, br#"{"foo":1}"#).unwrap_err();
        assert!(e.contains("AzuraCast") && e.contains("Discord"), "{e}");
    }
}
