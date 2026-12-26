//! Business hours, the out-of-hours reply and SLA deadlines of the support centre (5.0 K5a,
//! karar 0062, docs/OMNICHANNEL.md §8.3, §8.5).
//!
//! A workspace's `settings` may hold:
//! * `timezone`: an IANA name (Europe/Istanbul); hours and holidays are in it (DST included).
//! * `hours`: `{days: {mon: [["09:00", "18:00"], …], …}, holidays: ["2026-12-31"],
//!   auto_reply: "…"}`. No `hours`: always open.
//! * `sla`: `{enabled, business_hours, default: {first, next, resolve}, urgent: {…},
//!   high: {…}}` in minutes.
//!
//! Deadlines are kept on the conversation (`sla_*_due`) so lists stay cheap; [`tick`] marks
//! the missed ones (`sla_breached`: 1 first response, 2 next response, 4 resolution) and tells
//! the workspace.

use crate::util::now_ms;
use crate::App;
use crate::db::CachedQuery;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::Timestamp;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::HashSet;

pub const DAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
pub const MAX_MINUTES: i64 = 525_600;
/// The out-of-hours reply goes at most once in this long per conversation.
pub const AUTO_REPLY_GAP_MS: i64 = 12 * 3600 * 1000;

pub struct Hours {
    tz: TimeZone,
    /// Minutes from midnight, per weekday from Monday.
    days: [Vec<(i32, i32)>; 7],
    holidays: HashSet<Date>,
}

fn hm(s: &str) -> Option<i32> {
    let (h, m) = s.split_once(':')?;
    let (h, m): (i32, i32) = (h.parse().ok()?, m.parse().ok()?);
    ((0..=24).contains(&h) && (0..60).contains(&m) && h * 60 + m <= 1440 && h.to_string().len() <= 2 && m < 60 && s.len() == 5).then_some(h * 60 + m)
}

pub fn tz_ok(name: &str) -> bool {
    !name.is_empty() && name.len() <= 64 && TimeZone::get(name).is_ok()
}

/// Checks `settings.hours` (as given by an admin) and returns it cleaned.
pub fn clean_hours(v: &Value) -> Result<Value, &'static str> {
    let o = v.as_object().ok_or("hours")?;
    if o.keys().any(|k| !matches!(k.as_str(), "days" | "holidays" | "auto_reply")) {
        return Err("hours");
    }
    let mut days = serde_json::Map::new();
    if let Some(d) = o.get("days") {
        let d = d.as_object().ok_or("hours.days")?;
        for (k, list) in d {
            if !DAYS.contains(&k.as_str()) {
                return Err("hours.days");
            }
            let list = list.as_array().filter(|l| l.len() <= 4).ok_or("hours.days")?;
            let mut out = Vec::new();
            for r in list {
                let pair = r.as_array().filter(|p| p.len() == 2).ok_or("hours.days")?;
                let (a, b) = (pair[0].as_str().and_then(hm).ok_or("hours.days")?, pair[1].as_str().and_then(hm).ok_or("hours.days")?);
                if a >= b {
                    return Err("hours.days");
                }
                out.push(json!([pair[0], pair[1]]));
            }
            days.insert(k.clone(), Value::Array(out));
        }
    }
    let mut holidays = Vec::new();
    if let Some(h) = o.get("holidays") {
        for d in h.as_array().filter(|l| l.len() <= 100).ok_or("hours.holidays")? {
            let s = d.as_str().ok_or("hours.holidays")?;
            s.parse::<Date>().map_err(|_| "hours.holidays")?;
            holidays.push(json!(s));
        }
    }
    let auto: String = o.get("auto_reply").and_then(Value::as_str).unwrap_or("").trim().chars().take(1000).collect();
    if auto.chars().any(|c| c.is_control() && c != '\n') {
        return Err("hours.auto_reply");
    }
    Ok(json!({"days": days, "holidays": holidays, "auto_reply": auto}))
}

/// Checks `settings.sla`.
pub fn clean_sla(v: &Value) -> Result<Value, &'static str> {
    let o = v.as_object().ok_or("sla")?;
    if o.keys().any(|k| !matches!(k.as_str(), "enabled" | "business_hours" | "default" | "urgent" | "high")) {
        return Err("sla");
    }
    let mut out = json!({
        "enabled": o.get("enabled").and_then(Value::as_bool).unwrap_or(false),
        "business_hours": o.get("business_hours").and_then(Value::as_bool).unwrap_or(false),
    });
    for k in ["default", "urgent", "high"] {
        let Some(p) = o.get(k) else { continue };
        let p = p.as_object().ok_or("sla")?;
        let mut q = serde_json::Map::new();
        for t in ["first", "next", "resolve"] {
            if let Some(n) = p.get(t) {
                let n = n.as_i64().filter(|n| (1..=MAX_MINUTES).contains(n)).ok_or("sla")?;
                q.insert(t.into(), json!(n));
            }
        }
        if p.keys().any(|t| !matches!(t.as_str(), "first" | "next" | "resolve")) {
            return Err("sla");
        }
        out[k] = Value::Object(q);
    }
    Ok(out)
}

impl Hours {
    /// The workspace's hours, or None when it has none (always open).
    pub fn of(settings: &Value) -> Option<Hours> {
        let h = settings.get("hours")?;
        let tz = settings.get("timezone").and_then(Value::as_str).and_then(|n| TimeZone::get(n).ok()).unwrap_or(TimeZone::UTC);
        let mut days: [Vec<(i32, i32)>; 7] = Default::default();
        let mut any = false;
        for (i, d) in DAYS.iter().enumerate() {
            for r in h["days"][*d].as_array().into_iter().flatten() {
                if let (Some(a), Some(b)) = (r[0].as_str().and_then(hm), r[1].as_str().and_then(hm)) {
                    days[i].push((a, b));
                    any = true;
                }
            }
            days[i].sort_unstable();
        }
        if !any {
            return None;
        }
        let holidays = h["holidays"].as_array().into_iter().flatten().filter_map(|d| d.as_str()?.parse().ok()).collect();
        Some(Hours { tz, days, holidays })
    }

    /// The open intervals of one day, as instants (ms).
    fn intervals(&self, day: Date) -> Vec<(i64, i64)> {
        if self.holidays.contains(&day) {
            return vec![];
        }
        let wd = day.weekday().to_monday_zero_offset() as usize;
        self.days[wd]
            .iter()
            .filter_map(|(a, b)| {
                let at = |m: i32| -> Option<i64> {
                    let t = if m >= 1440 { day.tomorrow().ok()?.at(0, 0, 0, 0) } else { day.at((m / 60) as i8, (m % 60) as i8, 0, 0) };
                    Some(t.to_zoned(self.tz.clone()).ok()?.timestamp().as_millisecond())
                };
                Some((at(*a)?, at(*b)?))
            })
            .collect()
    }

    fn date_of(&self, ms: i64) -> Option<Date> {
        Some(Timestamp::from_millisecond(ms).ok()?.to_zoned(self.tz.clone()).date())
    }

    pub fn open_at(&self, ms: i64) -> bool {
        let Some(d) = self.date_of(ms) else { return true };
        self.intervals(d).iter().any(|(a, b)| (*a..*b).contains(&ms))
    }

    /// `start` plus `minutes` of open time (a year ahead at most; with no open time in it, plain minutes).
    pub fn add(&self, start: i64, minutes: i64) -> i64 {
        let mut left = minutes * 60_000;
        let Some(mut day) = self.date_of(start) else { return start + left };
        for _ in 0..370 {
            for (a, b) in self.intervals(day) {
                let from = a.max(start);
                if from >= b {
                    continue;
                }
                if from + left <= b {
                    return from + left;
                }
                left -= b - from;
            }
            match day.tomorrow() {
                Ok(d) => day = d,
                Err(_) => break,
            }
        }
        start + minutes * 60_000
    }
}

/// Deadlines for a conversation's state.
pub fn deadlines(settings: &Value, priority: &str, status: &str, created: i64, first_reply: Option<i64>, waiting_since: Option<i64>) -> (Option<i64>, Option<i64>, Option<i64>) {
    let sla = &settings["sla"];
    if sla["enabled"] != true || status == "resolved" {
        return (None, None, None);
    }
    let minutes = |t: &str| sla[priority][t].as_i64().or_else(|| sla["default"][t].as_i64());
    let hours = if sla["business_hours"] == true { Hours::of(settings) } else { None };
    let add = |from: i64, m: i64| hours.as_ref().map(|h| h.add(from, m)).unwrap_or(from + m * 60_000);
    // Waiting on the customer (pending) or put aside (snoozed): no reply is owed.
    let owes = status == "open";
    let first = if first_reply.is_none() && owes { minutes("first").map(|m| add(created, m)) } else { None };
    let next = match (first_reply, waiting_since) {
        (Some(_), Some(w)) if owes => minutes("next").map(|m| add(w, m)),
        _ => None,
    };
    let resolve = minutes("resolve").map(|m| add(created, m));
    (first, next, resolve)
}

fn settings_of(c: &Connection, ws: i64) -> Value {
    c.query_row_cached("SELECT settings FROM sp_workspaces WHERE id = ?1", [ws], |r| r.get::<_, String>(0)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// Recomputes a conversation's deadlines (after a message, a reply, a status or priority
/// change). A missed first response or resolution stays on record (reports count it); a
/// missed next response is per round, so a new round clears it.
pub fn recompute(c: &Connection, ws: i64, conv: i64) -> rusqlite::Result<()> {
    let settings = settings_of(c, ws);
    recompute_with(c, &settings, conv)
}

fn recompute_with(c: &Connection, settings: &Value, conv: i64) -> rusqlite::Result<()> {
    let row: Option<(String, String, i64, Option<i64>)> = c
        .query_row_cached("SELECT priority, status, created, first_reply_at FROM sp_conversations WHERE id = ?1", [conv], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .optional()?;
    let Some((priority, status, created, first_reply)) = row else { return Ok(()) };
    // Owed a reply since the customer's first message after the last agent reply (auto
    // replies and notes do not count; the bot's answers do).
    let waiting: Option<i64> = c.query_row_cached(
        "SELECT MIN(created) FROM sp_messages WHERE conversation_id = ?1 AND kind = 'in'
         AND id > COALESCE((SELECT MAX(id) FROM sp_messages WHERE conversation_id = ?1 AND kind = 'out' AND (auto = 0 OR bot = 1)), 0)",
        [conv],
        |r| r.get(0),
    )?;
    let (f, n, r) = deadlines(settings, &priority, &status, created, first_reply, waiting);
    // The bot answered everything so far: nobody owes a first reply either.
    let f = f.filter(|_| waiting.is_some());
    c.prepare_cached(
        "UPDATE sp_conversations SET
             sla_breached = (sla_breached & 5) | (CASE WHEN sla_next_due IS ?2 THEN sla_breached & 2 ELSE 0 END),
             sla_first_due = ?1, sla_next_due = ?2, sla_resolve_due = ?3,
             sla_tracked = sla_tracked | (CASE WHEN ?1 IS NULL THEN 0 ELSE 1 END) | (CASE WHEN ?2 IS NULL THEN 0 ELSE 2 END) | (CASE WHEN ?3 IS NULL THEN 0 ELSE 4 END)
         WHERE id = ?4",
    )?
    .execute(params![f, n, r, conv])?;
    Ok(())
}

/// All open conversations of a workspace again (its hours or SLA changed). At most 20 000.
pub fn recompute_workspace(c: &Connection, ws: i64) -> rusqlite::Result<()> {
    let settings = settings_of(c, ws);
    let ids: Vec<i64> = c.prepare("SELECT id FROM sp_conversations WHERE workspace_id = ?1 AND status <> 'resolved' ORDER BY id DESC LIMIT 20000")?.query_map([ws], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    for id in ids {
        recompute_with(c, &settings, id)?;
    }
    Ok(())
}

/// In the workspace's opening hours now (always, where it has none).
pub fn open_now(c: &Connection, ws: i64) -> bool {
    Hours::of(&settings_of(c, ws)).is_none_or(|h| h.open_at(now_ms()))
}

/// The out-of-hours reply to send now for this workspace, if any.
pub fn auto_reply_now(c: &Connection, ws: i64, conv: i64, now: i64) -> Option<String> {
    let settings = settings_of(c, ws);
    let text = settings["hours"]["auto_reply"].as_str().unwrap_or("").trim().to_string();
    if text.is_empty() {
        return None;
    }
    let hours = Hours::of(&settings)?;
    if hours.open_at(now) {
        return None;
    }
    let recent: Option<i64> = c
        .query_row_cached("SELECT MAX(created) FROM sp_messages WHERE conversation_id = ?1 AND auto = 1 AND bot = 0", [conv], |r| r.get(0))
        .ok()
        .flatten();
    if recent.is_some_and(|t| now - t < AUTO_REPLY_GAP_MS) {
        return None;
    }
    Some(text)
}

/// Marks missed deadlines and tells the workspaces (run every 30 s).
pub fn tick(app: &App) {
    let now = now_ms();
    let found: Vec<(i64, i64, i64)> = {
        let c = app.db.lock().unwrap();
        let Ok(mut st) = c.prepare_cached(
            "SELECT id, workspace_id,
                    (CASE WHEN sla_first_due < ?1 AND sla_breached & 1 = 0 THEN 1 ELSE 0 END)
                  | (CASE WHEN sla_next_due < ?1 AND sla_breached & 2 = 0 THEN 2 ELSE 0 END)
                  | (CASE WHEN sla_resolve_due < ?1 AND sla_breached & 4 = 0 THEN 4 ELSE 0 END)
             FROM sp_conversations WHERE status <> 'resolved'
               AND ((sla_first_due < ?1 AND sla_breached & 1 = 0) OR (sla_next_due < ?1 AND sla_breached & 2 = 0) OR (sla_resolve_due < ?1 AND sla_breached & 4 = 0))
             LIMIT 500",
        ) else {
            return;
        };
        let rows: Vec<(i64, i64, i64)> = st.query_map([now], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map(|it| it.filter_map(Result::ok).collect()).unwrap_or_default();
        drop(st);
        for (id, _, bits) in &rows {
            let _ = c.execute("UPDATE sp_conversations SET sla_breached = sla_breached | ?1 WHERE id = ?2", params![bits, id]);
        }
        rows
    };
    for (id, ws, bits) in found {
        crate::api::support::sla_missed(app, ws, id, bits);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(s: &str) -> i64 {
        s.parse::<Timestamp>().unwrap().as_millisecond()
    }

    fn istanbul() -> Value {
        json!({"timezone": "Europe/Istanbul", "hours": {"days": {
            "mon": [["09:00", "18:00"]], "tue": [["09:00", "18:00"]], "wed": [["09:00", "12:00"], ["13:00", "18:00"]],
            "thu": [["09:00", "18:00"]], "fri": [["09:00", "18:00"]]}, "holidays": ["2026-12-31"], "auto_reply": "Mesai dışındayız."}})
    }

    #[test]
    fn open_hours_in_the_time_zone() {
        let h = Hours::of(&istanbul()).unwrap();
        // Istanbul is UTC+3: 06:00 UTC is 09:00 there.
        assert!(h.open_at(ms("2026-12-28T06:30:00Z")), "Monday 09:30");
        assert!(!h.open_at(ms("2026-12-28T05:30:00Z")), "Monday 08:30");
        assert!(!h.open_at(ms("2026-12-30T09:30:00Z")), "Wednesday's lunch 12:30");
        assert!(!h.open_at(ms("2026-12-31T08:00:00Z")), "a holiday");
        assert!(!h.open_at(ms("2026-12-26T08:00:00Z")), "Saturday");
    }

    #[test]
    fn business_minutes_skip_closed_time() {
        let h = Hours::of(&istanbul()).unwrap();
        // Friday 17:30 + 60 open minutes = Monday 09:30 (Istanbul).
        assert_eq!(h.add(ms("2027-01-01T14:30:00Z"), 60), ms("2027-01-04T06:30:00Z"));
        // Wednesday 11:30 + 60 = 13:30 (lunch skipped).
        assert_eq!(h.add(ms("2026-12-30T08:30:00Z"), 60), ms("2026-12-30T10:30:00Z"));
        // Saturday night + 30 = Monday 09:30 (nothing open before).
        assert_eq!(h.add(ms("2026-12-26T20:00:00Z"), 30), ms("2026-12-28T06:30:00Z"));
    }

    #[test]
    fn daylight_saving_is_followed() {
        let s = json!({"timezone": "Europe/Berlin", "hours": {"days": {"mon": [["09:00", "17:00"]], "tue": [["09:00", "17:00"]]}}});
        let h = Hours::of(&s).unwrap();
        // 09:00 in Berlin: 08:00 UTC in winter, 07:00 UTC in summer.
        assert!(h.open_at(ms("2027-01-04T08:00:00Z")) && !h.open_at(ms("2027-01-04T07:59:00Z")));
        assert!(h.open_at(ms("2027-07-05T07:00:00Z")) && !h.open_at(ms("2027-07-05T06:59:00Z")));
    }

    #[test]
    fn deadlines_by_state() {
        let mut s = istanbul();
        s["sla"] = json!({"enabled": true, "business_hours": false, "default": {"first": 60, "next": 30, "resolve": 1440}, "urgent": {"first": 10}});
        let t = 1_000_000;
        assert_eq!(deadlines(&s, "none", "open", t, None, Some(t)), (Some(t + 3_600_000), None, Some(t + 86_400_000)));
        assert_eq!(deadlines(&s, "urgent", "open", t, None, Some(t)).0, Some(t + 600_000), "urgent overrides");
        assert_eq!(deadlines(&s, "urgent", "open", t, Some(t + 5), Some(t + 100)).1, Some(t + 100 + 1_800_000), "next falls back to default");
        assert_eq!(deadlines(&s, "none", "pending", t, None, Some(t)).0, None, "nothing owed while pending");
        assert_eq!(deadlines(&s, "none", "resolved", t, None, Some(t)), (None, None, None));
        s["sla"]["enabled"] = json!(false);
        assert_eq!(deadlines(&s, "none", "open", t, None, Some(t)), (None, None, None));
    }

    #[test]
    fn settings_are_checked() {
        assert!(clean_hours(&json!({"days": {"mon": [["09:00", "18:00"]]}})).is_ok());
        for bad in [json!({"days": {"pzt": []}}), json!({"days": {"mon": [["18:00", "09:00"]]}}), json!({"days": {"mon": [["9:00", "18:00"]]}}),
                    json!({"days": {"mon": [["09:00", "25:00"]]}}), json!({"holidays": ["31.12.2026"]}), json!({"x": 1})] {
            assert!(clean_hours(&bad).is_err(), "{bad}");
        }
        assert!(clean_sla(&json!({"enabled": true, "default": {"first": 60}})).is_ok());
        assert!(clean_sla(&json!({"default": {"first": 0}})).is_err());
        assert!(clean_sla(&json!({"default": {"first": 60, "x": 1}})).is_err());
        assert!(tz_ok("Europe/Istanbul") && !tz_ok("Mars/Olympus") && !tz_ok(""));
    }
}
