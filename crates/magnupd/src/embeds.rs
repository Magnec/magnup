//! Rich messages (karar 0047): `extra.embeds`, the cards that bots and webhooks can attach
//! to a message. This module checks and normalises them (Discord-like limits); the
//! formats a webhook understands (Magnup, Discord, Slack, AzuraCast) are turned into the
//! same shape in [`crate::hooks`].

use serde_json::{json, Map, Value};

pub const MAX_EMBEDS: usize = 10;
pub const MAX_TITLE: usize = 256;
pub const MAX_DESCRIPTION: usize = 4096;
pub const MAX_FIELDS: usize = 25;
pub const MAX_FIELD_NAME: usize = 256;
pub const MAX_FIELD_VALUE: usize = 1024;
pub const MAX_FOOTER: usize = 2048;
pub const MAX_AUTHOR: usize = 256;
/// All the text of all the cards of one message together.
pub const MAX_TOTAL: usize = 6000;

fn chars(s: &str) -> usize {
    s.chars().count()
}

fn text(v: Option<&Value>, max: usize, what: &str, total: &mut usize) -> Result<Option<String>, String> {
    let Some(v) = v else { return Ok(None) };
    if v.is_null() {
        return Ok(None);
    }
    let s = v.as_str().ok_or_else(|| format!("{what} must be text"))?.trim();
    if s.is_empty() {
        return Ok(None);
    }
    let n = chars(s);
    if n > max {
        return Err(format!("{what} is too long ({n} characters, at most {max})"));
    }
    *total += n;
    Ok(Some(s.to_string()))
}

/// An https address (images, links); `http` is accepted for links only.
fn url(v: Option<&Value>, what: &str, images: bool) -> Result<Option<String>, String> {
    let Some(v) = v else { return Ok(None) };
    if v.is_null() {
        return Ok(None);
    }
    let s = v.as_str().ok_or_else(|| format!("{what} must be an address"))?.trim();
    if s.is_empty() {
        return Ok(None);
    }
    let ok = s.len() <= 2048 && (s.starts_with("https://") || (!images && s.starts_with("http://"))) && !s.contains(char::is_whitespace);
    if !ok {
        return Err(format!("{what} must be an {} address", if images { "https" } else { "http(s)" }));
    }
    Ok(Some(s.to_string()))
}

/// `#RRGGBB` (upper case); Discord's integer colours are accepted too.
pub fn color(v: Option<&Value>) -> Result<Option<String>, String> {
    match v {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => {
            let n = n.as_u64().filter(|n| *n <= 0xFF_FFFF).ok_or("color must be 0…16777215 or #RRGGBB")?;
            Ok(Some(format!("#{n:06X}")))
        }
        Some(Value::String(s)) => {
            let s = s.trim();
            if s.is_empty() {
                return Ok(None);
            }
            let h = s.strip_prefix('#').unwrap_or(s);
            if h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit()) {
                Ok(Some(format!("#{}", h.to_ascii_uppercase())))
            } else {
                Err("color must be #RRGGBB".into())
            }
        }
        _ => Err("color must be #RRGGBB".into()),
    }
}

/// An image given either as an address or as Discord's `{"url": …}`.
fn image(v: Option<&Value>, what: &str) -> Result<Option<String>, String> {
    match v {
        Some(Value::Object(o)) => url(o.get("url"), what, true),
        other => url(other, what, true),
    }
}

fn one(e: &Value, total: &mut usize) -> Result<Option<Value>, String> {
    let o = e.as_object().ok_or("each embed must be an object")?;
    let mut out = Map::new();
    let mut put = |k: &str, v: Option<Value>| {
        if let Some(v) = v {
            out.insert(k.into(), v);
        }
    };
    put("title", text(o.get("title"), MAX_TITLE, "embed title", total)?.map(Value::from));
    put("url", url(o.get("url"), "embed url", false)?.map(Value::from));
    put("description", text(o.get("description"), MAX_DESCRIPTION, "embed description", total)?.map(Value::from));
    put("color", color(o.get("color"))?.map(Value::from));
    if let Some(a) = o.get("author").filter(|a| !a.is_null()) {
        let a = a.as_object().ok_or("embed author must be an object")?;
        if let Some(name) = text(a.get("name"), MAX_AUTHOR, "embed author name", total)? {
            let mut m = json!({ "name": name });
            if let Some(u) = url(a.get("url"), "embed author url", false)? {
                m["url"] = u.into();
            }
            if let Some(i) = url(a.get("icon").or(a.get("icon_url")), "embed author icon", true)? {
                m["icon"] = i.into();
            }
            put("author", Some(m));
        }
    }
    if let Some(f) = o.get("fields").filter(|f| !f.is_null()) {
        let f = f.as_array().ok_or("embed fields must be a list")?;
        if f.len() > MAX_FIELDS {
            return Err(format!("an embed has at most {MAX_FIELDS} fields"));
        }
        let mut list = Vec::new();
        for x in f {
            let name = text(x.get("name"), MAX_FIELD_NAME, "field name", total)?;
            let value = text(x.get("value"), MAX_FIELD_VALUE, "field value", total)?;
            if name.is_none() && value.is_none() {
                continue;
            }
            list.push(json!({
                "name": name.unwrap_or_default(),
                "value": value.unwrap_or_default(),
                "inline": x.get("inline").and_then(Value::as_bool).unwrap_or(false),
            }));
        }
        if !list.is_empty() {
            put("fields", Some(Value::Array(list)));
        }
    }
    put("image", image(o.get("image"), "embed image")?.map(Value::from));
    put("thumbnail", image(o.get("thumbnail"), "embed thumbnail")?.map(Value::from));
    if let Some(f) = o.get("footer").filter(|f| !f.is_null()) {
        let (t, icon) = match f {
            Value::String(_) => (text(Some(f), MAX_FOOTER, "embed footer", total)?, None),
            Value::Object(m) => (text(m.get("text"), MAX_FOOTER, "embed footer", total)?, url(m.get("icon").or(m.get("icon_url")), "embed footer icon", true)?),
            _ => return Err("embed footer must be text or an object".into()),
        };
        if let Some(t) = t {
            let mut m = json!({ "text": t });
            if let Some(i) = icon {
                m["icon"] = i.into();
            }
            put("footer", Some(m));
        }
    }
    match o.get("ts").or(o.get("timestamp")) {
        Some(Value::Number(n)) => put("ts", n.as_i64().map(Value::from)),
        Some(Value::String(s)) => put("ts", parse_iso_ms(s).map(Value::from)),
        _ => {}
    }
    // An embed with nothing to show is dropped.
    let shows = ["title", "description", "fields", "image", "thumbnail", "author", "footer"].iter().any(|k| out.contains_key(*k));
    Ok(shows.then_some(Value::Object(out)))
}

/// Checks and normalises a list of embeds. Errors are English, for developers.
pub fn sanitize(v: &Value) -> Result<Vec<Value>, String> {
    if v.is_null() {
        return Ok(Vec::new());
    }
    let list = v.as_array().ok_or("embeds must be a list")?;
    if list.len() > MAX_EMBEDS {
        return Err(format!("at most {MAX_EMBEDS} embeds per message"));
    }
    let mut total = 0;
    let mut out = Vec::new();
    for e in list {
        if let Some(e) = one(e, &mut total)? {
            out.push(e);
        }
    }
    if total > MAX_TOTAL {
        return Err(format!("the embeds of one message hold at most {MAX_TOTAL} characters ({total} given)"));
    }
    Ok(out)
}

/// A one-line plain text for a message that has only cards (notifications, IRC bridges,
/// old apps).
pub fn summary(embeds: &[Value]) -> String {
    let e = embeds.first();
    let pick = |k: &str| e.and_then(|e| e.get(k)).and_then(Value::as_str).map(str::to_string);
    let s = pick("title").or_else(|| pick("description")).or_else(|| e.and_then(|e| e["author"]["name"].as_str()).map(str::to_string)).unwrap_or_else(|| "📎".into());
    let s = s.lines().next().unwrap_or("").trim().to_string();
    if chars(&s) > 200 {
        s.chars().take(199).collect::<String>() + "…"
    } else {
        s
    }
}

/// `2026-12-20T18:30:43.661186+00:00` / `…Z` → ms since 1970 (UTC offsets honoured).
pub fn parse_iso_ms(s: &str) -> Option<i64> {
    let s = s.trim();
    let (date, rest) = s.split_once('T')?;
    let mut d = date.split('-');
    let (y, m, day): (i64, i64, i64) = (d.next()?.parse().ok()?, d.next()?.parse().ok()?, d.next()?.parse().ok()?);
    let (time, off) = if let Some(t) = rest.strip_suffix('Z') {
        (t, 0)
    } else if let Some(i) = rest.rfind(['+', '-']).filter(|i| *i >= 8) {
        let (t, o) = rest.split_at(i);
        let sign = if o.starts_with('-') { -1 } else { 1 };
        let o = &o[1..];
        let (oh, om) = o.split_once(':').unwrap_or((&o[..2.min(o.len())], o.get(2..).unwrap_or("0")));
        (t, sign * (oh.parse::<i64>().ok()? * 60 + om.parse::<i64>().unwrap_or(0)))
    } else {
        (rest, 0)
    };
    let mut t = time.split(':');
    let (hh, mm): (i64, i64) = (t.next()?.parse().ok()?, t.next()?.parse().ok()?);
    let sec: f64 = t.next().unwrap_or("0").parse().ok()?;
    // Days from civil (Howard Hinnant).
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(((days * 86_400 + hh * 3600 + mm * 60 - off * 60) as f64 * 1000.0 + sec * 1000.0) as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalises_discord_shapes() {
        let v = json!([{
            "title": "Yeni sürüm", "color": 16737341, "url": "https://magnup.com",
            "author": {"name": "Magnup", "icon_url": "https://x/a.png"},
            "fields": [{"name": "Sürüm", "value": "1.6.0", "inline": true}, {"name": "", "value": ""}],
            "image": {"url": "https://x/i.png"}, "footer": {"text": "alt"}, "timestamp": "2026-12-20T18:30:43.500+03:00"
        }, {"color": "#00ff00"}]);
        let out = sanitize(&v).unwrap();
        assert_eq!(out.len(), 1, "the colour-only card is dropped");
        let e = &out[0];
        assert_eq!(e["color"], "#FF643D");
        assert_eq!(e["author"]["icon"], "https://x/a.png");
        assert_eq!(e["fields"].as_array().unwrap().len(), 1);
        assert_eq!(e["image"], "https://x/i.png");
        assert_eq!(e["ts"], 1797791443500i64 - 3 * 3_600_000);
    }

    #[test]
    fn limits_and_addresses() {
        assert!(sanitize(&json!([{"title": "x".repeat(257)}])).is_err());
        assert!(sanitize(&json!([{"title": "a", "image": "http://insecure/x.png"}])).is_err());
        assert!(sanitize(&json!([{"title": "a", "url": "javascript:alert(1)"}])).is_err());
        assert!(sanitize(&json!((0..11).map(|_| json!({"title": "a"})).collect::<Vec<_>>())).is_err());
        assert!(sanitize(&json!([{"description": "x".repeat(4000)}, {"description": "x".repeat(2100)}])).is_err());
        assert_eq!(summary(&sanitize(&json!([{"description": "satır bir\nsatır iki"}])).unwrap()), "satır bir");
    }

    #[test]
    fn iso_times() {
        assert_eq!(parse_iso_ms("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_iso_ms("2026-12-20T18:30:43+00:00"), Some(1797791443000));
        assert_eq!(parse_iso_ms("2026-12-20T21:30:43+03:00"), Some(1797791443000));
    }
}
