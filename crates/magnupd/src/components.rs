//! Message components (karar 0047 §2): `extra.components`, the buttons and select menus
//! bots put under their messages. This module checks and normalises them (Discord-like
//! limits). Discord's numeric shapes (`type: 1/2/3`, `style: 1…5`, `custom_id`) are
//! accepted too, so code written for Discord needs few changes.

use serde_json::{json, Map, Value};

pub const MAX_ROWS: usize = 5;
pub const MAX_BUTTONS: usize = 5;
pub const MAX_OPTIONS: usize = 25;
pub const MAX_ID: usize = 100;
pub const MAX_LABEL: usize = 80;
pub const MAX_PLACEHOLDER: usize = 150;
pub const MAX_OPTION_TEXT: usize = 100;

fn chars(s: &str) -> usize {
    s.chars().count()
}

fn text(v: Option<&Value>, max: usize, what: &str) -> Result<Option<String>, String> {
    let Some(v) = v.filter(|v| !v.is_null()) else { return Ok(None) };
    let s = v.as_str().ok_or_else(|| format!("{what} must be text"))?.trim();
    if s.is_empty() {
        return Ok(None);
    }
    if chars(s) > max {
        return Err(format!("{what} is too long (at most {max} characters)"));
    }
    Ok(Some(s.to_string()))
}

/// An emoji: a short text (`"👍"`, `":tada:"`) or Discord's `{"name": "👍"}`.
fn emoji(v: Option<&Value>) -> Result<Option<String>, String> {
    let v = match v {
        Some(Value::Object(o)) => o.get("name"),
        other => other,
    };
    text(v, 40, "emoji")
}

fn kind(v: &Map<String, Value>) -> String {
    match v.get("type") {
        Some(Value::Number(n)) => match n.as_u64() {
            Some(1) => "row".into(),
            Some(2) => "button".into(),
            Some(3) => "select".into(),
            _ => "?".into(),
        },
        Some(Value::String(s)) => s.to_ascii_lowercase(),
        _ => "?".into(),
    }
}

fn style(v: Option<&Value>) -> Result<&'static str, String> {
    Ok(match v {
        None | Some(Value::Null) => "secondary",
        Some(Value::Number(n)) => match n.as_u64() {
            Some(1) => "primary",
            Some(2) => "secondary",
            Some(3) => "success",
            Some(4) => "danger",
            Some(5) => "link",
            _ => return Err("button style must be primary, secondary, success, danger or link".into()),
        },
        Some(Value::String(s)) => match s.as_str() {
            "primary" => "primary",
            "secondary" => "secondary",
            "success" => "success",
            "danger" => "danger",
            "link" => "link",
            _ => return Err("button style must be primary, secondary, success, danger or link".into()),
        },
        _ => return Err("button style must be text".into()),
    })
}

fn custom_id(o: &Map<String, Value>, what: &str, ids: &mut Vec<String>) -> Result<String, String> {
    let id = text(o.get("id").or(o.get("custom_id")), MAX_ID, &format!("{what} id"))?.ok_or_else(|| format!("{what} needs an `id` (1–{MAX_ID} characters)"))?;
    if ids.contains(&id) {
        return Err(format!("component id `{id}` is used twice in one message"));
    }
    ids.push(id.clone());
    Ok(id)
}

fn button(o: &Map<String, Value>, ids: &mut Vec<String>, links_only: bool) -> Result<Value, String> {
    let style = style(o.get("style"))?;
    let label = text(o.get("label"), MAX_LABEL, "button label")?;
    let emoji = emoji(o.get("emoji"))?;
    if label.is_none() && emoji.is_none() {
        return Err("a button needs a `label` or an `emoji`".into());
    }
    let mut out = json!({"type": "button", "style": style});
    if let Some(l) = label {
        out["label"] = l.into();
    }
    if let Some(e) = emoji {
        out["emoji"] = e.into();
    }
    if o.get("disabled").and_then(Value::as_bool) == Some(true) {
        out["disabled"] = true.into();
    }
    if style == "link" {
        let url = o.get("url").and_then(Value::as_str).map(str::trim).unwrap_or("");
        if !(url.starts_with("https://") || url.starts_with("http://")) || url.len() > 2048 || url.contains(char::is_whitespace) {
            return Err("a link button needs an http(s) `url`".into());
        }
        out["url"] = url.into();
    } else {
        if links_only {
            return Err("webhooks can only send link buttons (no bot is there to answer a click)".into());
        }
        out["id"] = custom_id(o, "button", ids)?.into();
    }
    Ok(out)
}

fn select(o: &Map<String, Value>, ids: &mut Vec<String>, links_only: bool) -> Result<Value, String> {
    if links_only {
        return Err("webhooks can only send link buttons (no bot is there to answer a select menu)".into());
    }
    let id = custom_id(o, "select menu", ids)?;
    let list = o.get("options").and_then(Value::as_array).ok_or("a select menu needs `options`")?;
    if list.is_empty() || list.len() > MAX_OPTIONS {
        return Err(format!("a select menu has 1–{MAX_OPTIONS} options"));
    }
    let mut values = Vec::new();
    let mut opts = Vec::new();
    for x in list {
        let x = x.as_object().ok_or("each select option must be an object")?;
        let label = text(x.get("label"), MAX_OPTION_TEXT, "option label")?.ok_or("each select option needs a `label`")?;
        let value = text(x.get("value"), MAX_OPTION_TEXT, "option value")?.ok_or("each select option needs a `value`")?;
        if values.contains(&value) {
            return Err(format!("option value `{value}` is used twice"));
        }
        values.push(value.clone());
        let mut opt = json!({"label": label, "value": value});
        if let Some(d) = text(x.get("description"), MAX_OPTION_TEXT, "option description")? {
            opt["description"] = d.into();
        }
        if let Some(e) = emoji(x.get("emoji"))? {
            opt["emoji"] = e.into();
        }
        if x.get("default").and_then(Value::as_bool) == Some(true) {
            opt["default"] = true.into();
        }
        opts.push(opt);
    }
    let n = opts.len() as u64;
    let min = o.get("min").or(o.get("min_values")).and_then(Value::as_u64).unwrap_or(1);
    let max = o.get("max").or(o.get("max_values")).and_then(Value::as_u64).unwrap_or(1);
    if min > n || max == 0 || max > n || min > max {
        return Err(format!("select menu: 0 ≤ min ≤ max ≤ {n} (the number of options), max ≥ 1"));
    }
    let mut out = json!({"type": "select", "id": id, "min": min, "max": max, "options": opts});
    if let Some(p) = text(o.get("placeholder"), MAX_PLACEHOLDER, "placeholder")? {
        out["placeholder"] = p.into();
    }
    if o.get("disabled").and_then(Value::as_bool) == Some(true) {
        out["disabled"] = true.into();
    }
    Ok(out)
}

/// Checks and normalises `components`. Errors are English, for developers.
/// `links_only`: webhooks may only send link buttons.
pub fn sanitize(v: &Value, links_only: bool) -> Result<Vec<Value>, String> {
    if v.is_null() {
        return Ok(Vec::new());
    }
    let rows = v.as_array().ok_or("components must be a list of rows")?;
    if rows.len() > MAX_ROWS {
        return Err(format!("at most {MAX_ROWS} component rows per message"));
    }
    let mut ids = Vec::new();
    let mut out = Vec::new();
    for r in rows {
        let r = r.as_object().ok_or("each component row must be an object")?;
        if kind(r) != "row" {
            return Err("the top level of components holds rows: {\"type\": \"row\", \"items\": […]}".into());
        }
        let items = r.get("items").or(r.get("components")).and_then(Value::as_array).ok_or("a row needs `items`")?;
        if items.is_empty() {
            continue;
        }
        let mut list = Vec::new();
        let mut selects = 0;
        for it in items {
            let it = it.as_object().ok_or("each row item must be an object")?;
            match kind(it).as_str() {
                "button" => list.push(button(it, &mut ids, links_only)?),
                "select" => {
                    selects += 1;
                    list.push(select(it, &mut ids, links_only)?)
                }
                other => return Err(format!("unknown component type `{other}` (button or select)")),
            }
        }
        if selects > 0 && list.len() > 1 {
            return Err("a row holds either up to 5 buttons or one select menu".into());
        }
        if list.len() > MAX_BUTTONS {
            return Err(format!("a row holds at most {MAX_BUTTONS} buttons"));
        }
        out.push(json!({"type": "row", "items": list}));
    }
    Ok(out)
}

/// The component with this id in a message's (normalised) components.
pub fn find<'a>(components: &'a Value, id: &str) -> Option<&'a Value> {
    components.as_array()?.iter().filter_map(|r| r["items"].as_array()).flatten().find(|c| c["id"].as_str() == Some(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_buttons_selects() {
        let v = json!([
            {"type": "row", "items": [
                {"type": "button", "id": "evet", "label": "Evet", "style": "primary", "emoji": "👍"},
                {"type": "button", "label": "Belge", "style": "link", "url": "https://magnup.com"}
            ]},
            {"type": 1, "components": [{"type": 3, "custom_id": "renk", "placeholder": "Seç…",
                "options": [{"label": "Kırmızı", "value": "r", "emoji": {"name": "🔴"}}, {"label": "Mavi", "value": "b"}]}]}
        ]);
        let out = sanitize(&v, false).unwrap();
        assert_eq!(out[0]["items"][0]["style"], "primary");
        assert_eq!(out[1]["items"][0]["type"], "select");
        assert_eq!(out[1]["items"][0]["options"][0]["emoji"], "🔴");
        assert_eq!(find(&Value::Array(out.clone()), "renk").unwrap()["max"], 1);
        assert!(sanitize(&v, true).is_err(), "webhooks: links only");
    }

    #[test]
    fn limits() {
        let b = |id: &str| json!({"type": "button", "id": id, "label": "x"});
        assert!(sanitize(&json!([{"type": "row", "items": (0..6).map(|i| b(&i.to_string())).collect::<Vec<_>>()}]), false).is_err());
        assert!(sanitize(&json!([{"type": "row", "items": [b("a"), b("a")]}]), false).is_err());
        assert!(sanitize(&json!((0..6).map(|i| json!({"type": "row", "items": [b(&i.to_string())]})).collect::<Vec<_>>()), false).is_err());
        assert!(sanitize(&json!([{"type": "row", "items": [{"type": "button", "label": "x"}]}]), false).is_err(), "id needed");
        assert!(sanitize(&json!([{"type": "row", "items": [{"type": "button", "label": "x", "style": "link", "url": "javascript:x"}]}]), false).is_err());
        let sel = json!({"type": "select", "id": "s", "options": [{"label": "a", "value": "a"}]});
        assert!(sanitize(&json!([{"type": "row", "items": [sel.clone(), b("q")]}]), false).is_err());
        let mut many = sel.clone();
        many["options"] = json!((0..26).map(|i| json!({"label": "a", "value": i.to_string()})).collect::<Vec<_>>());
        assert!(sanitize(&json!([{"type": "row", "items": [many]}]), false).is_err());
    }
}
