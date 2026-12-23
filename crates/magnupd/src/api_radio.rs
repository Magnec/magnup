//! Radyo (karar 0043): live streams the server's managers add; everyone listens in the
//! app. "Now playing" is fetched here (browsers may not read another site's API) and kept
//! 15 seconds.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::*;
use crate::settings::Station;

const MAX_STATIONS: usize = 20;

static NOW: Mutex<Option<HashMap<String, (Instant, Value)>>> = Mutex::new(None);

/// Puts a "now playing" answer in the cache (tests of bots that read `radio.now`).
pub(crate) fn seed_now(id: &str, v: Value) {
    NOW.lock().unwrap().get_or_insert_with(HashMap::new).insert(id.to_string(), (Instant::now(), v));
}

pub(crate) fn stations_json(app: &App) -> Value {
    json!(app.settings().radio.iter().map(|s| json!({"id": s.id, "name": s.name, "url": s.url})).collect::<Vec<_>>())
}

/// AzuraCast streams look like https://host/listen/<station>/<file>; their "now playing"
/// is https://host/api/nowplaying/<station>.
fn guess_info(url: &str) -> Option<String> {
    let (base, rest) = url.split_once("/listen/")?;
    let short = rest.split('/').next()?;
    (!short.is_empty()).then(|| format!("{base}/api/nowplaying/{short}"))
}

pub(super) async fn handle(app: &App, conn: &Conn, m: &str, p: &Value) -> R {
    let me = conn.me()?.clone();
    match m {
        "radio.list" => Ok(json!({ "stations": stations_json(app) })),
        "radio.set" => {
            {
                let c = app.db.lock().unwrap();
                if perms::base(&c, me.id)? & perms::MANAGE_SERVER == 0 {
                    return Err(ApiError::new(code::FORBIDDEN, tx!("radio.err.managers")));
                }
            }
            let list = p.get("stations").and_then(Value::as_array).ok_or_else(|| bad(tx!("radio.err.stations_required")))?;
            if list.len() > MAX_STATIONS {
                return Err(bad(tx!("radio.err.max")));
            }
            let mut out = Vec::new();
            for (n, st) in list.iter().enumerate() {
                let name = st.get("name").and_then(Value::as_str).unwrap_or("").trim().to_string();
                let url = st.get("url").and_then(Value::as_str).unwrap_or("").trim().to_string();
                let info = st.get("info").and_then(Value::as_str).unwrap_or("").trim().to_string();
                if name.is_empty() || name.chars().count() > 60 {
                    return Err(bad(tx!("radio.err.name")));
                }
                if !(url.starts_with("https://") || url.starts_with("http://")) || url.len() > 500 {
                    return Err(bad(tx!("radio.err.stream", url = url)));
                }
                if !info.is_empty() && !push::endpoint_ok(&info, false) {
                    return Err(bad(tx!("radio.err.info", info = info)));
                }
                let id = st.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(|| format!("s{}{}", now_ms() % 1_000_000, n));
                out.push(Station { id, name, url, info });
            }
            let mut stt = app.settings();
            stt.radio = out;
            app.save_settings(stt).map_err(|e| ApiError::new(code::INTERNAL, e.to_string()))?;
            {
                let c = app.db.lock().unwrap();
                crate::audit::log(&c, me.id, "radio.set", None, json!({"stations": list.len()}))?;
            }
            let frame = event("radio.changed", json!({ "stations": stations_json(app) }));
            app.hub.send_all(&frame);
            Ok(json!({ "stations": stations_json(app) }))
        }
        // {id} → {title, artist, art, listeners} (all may be missing)
        "radio.now" => {
            let id = s(p, "id")?.to_string();
            let Some(st) = app.settings().radio.into_iter().find(|x| x.id == id) else {
                return Err(ApiError::new(code::NOT_FOUND, tx!("radio.err.no_station")));
            };
            if let Some((t, v)) = NOW.lock().unwrap().get_or_insert_with(HashMap::new).get(&id) {
                if t.elapsed() < Duration::from_secs(15) {
                    return Ok(v.clone());
                }
            }
            let info = if st.info.is_empty() { guess_info(&st.url) } else { Some(st.info.clone()) };
            let mut out = json!({});
            if let Some(info) = info.filter(|u| push::endpoint_ok(u, false)) {
                // The name is checked where it leads (not only its text), and the request goes
                // to the addresses that were checked; at most 256 KiB is read.
                let client = if app.cfg.bots.allow_private_hosts {
                    reqwest::Client::builder().timeout(Duration::from_secs(5)).redirect(reqwest::redirect::Policy::none()).build().map_err(|e| e.to_string())
                } else {
                    crate::api::store::public_client(&info, Duration::from_secs(5)).await
                };
                if let Ok(client) = client {
                    if let Ok(r) = client.get(&info).send().await {
                        if let Some(j) = small_json(r).await {
                            // AzuraCast: {now_playing: {song: {title, artist, art}}, listeners: {current}}
                            let j = if j.is_array() { j[0].clone() } else { j };
                            let song = &j["now_playing"]["song"];
                            out = json!({
                                "title": song["title"].as_str(),
                                "artist": song["artist"].as_str(),
                                "art": song["art"].as_str(),
                                "listeners": j["listeners"]["current"].as_i64(),
                            });
                            crate::i18n::sanitize_value(&mut out);
                        }
                    }
                }
            }
            NOW.lock().unwrap().get_or_insert_with(HashMap::new).insert(id, (Instant::now(), out.clone()));
            Ok(out)
        }
        _ => Err(ApiError::new(code::BAD_REQUEST, tx!("error.unknown_method", method = m))),
    }
}

async fn small_json(mut r: reqwest::Response) -> Option<Value> {
    let mut body = Vec::new();
    while let Some(chunk) = r.chunk().await.ok()? {
        body.extend_from_slice(&chunk);
        if body.len() > 256 * 1024 {
            return None;
        }
    }
    serde_json::from_slice(&body).ok()
}

#[cfg(test)]
mod tests {
    #[test]
    fn azuracast_now_playing_is_guessed() {
        assert_eq!(super::guess_info("https://station.frigbo.com/listen/frigbo/radio.mp3").as_deref(), Some("https://station.frigbo.com/api/nowplaying/frigbo"));
        assert_eq!(super::guess_info("https://example.com/stream.mp3"), None);
    }
}
