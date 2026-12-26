//! Reports of the support centre (5.0 K5d, karar 0062, docs/OMNICHANNEL.md §8.9, PROTOCOL §41
//! **Reports**). A child module of `api::support`.
//!
//! Computed when asked, from indexed ranges (no nightly table to drift out of date): a range
//! is at most 366 days, and a 10 000-conversation month answers in milliseconds (see the
//! `big_workspace_speed` test). Durations are milliseconds; days and hours are the
//! workspace's time zone.
//!
//! Admins only. The CSV holds no contact details (names, e-mails, phones): it is about the
//! team's work, and a file travels further than the app. Cells that a spreadsheet would run
//! as a formula are defused.

use super::*;
use jiff::tz::TimeZone;
use jiff::Timestamp;
use std::collections::{BTreeMap, HashMap};

pub const MAX_RANGE_MS: i64 = 366 * 86_400_000;
pub const MAX_CSV_ROWS: usize = 50_000;

struct Filter {
    ws: i64,
    from: i64,
    to: i64,
    inbox: Option<i64>,
    team: Option<i64>,
    agent: Option<i64>,
    tz: TimeZone,
}

fn filter(c: &Connection, ws: i64, p: &Value) -> Result<Filter, ApiError> {
    let from = p.get("from").and_then(Value::as_i64).ok_or_else(|| bad(tx!("error.field_required", key = "from")))?;
    let to = p.get("to").and_then(Value::as_i64).ok_or_else(|| bad(tx!("error.field_required", key = "to")))?;
    if from < 0 || to <= from || to - from > MAX_RANGE_MS {
        return Err(bad(tx!("error.support_bad_range", days = 366)));
    }
    let opt = |k: &str| -> Result<Option<i64>, ApiError> {
        match p.get(k) {
            None | Some(Value::Null) => Ok(None),
            Some(v) => v.as_i64().map(Some).ok_or_else(|| bad(tx!("error.support_bad_field", key = k))),
        }
    };
    let inbox = opt("inbox")?;
    if let Some(i) = inbox {
        inbox_check(c, ws, i)?;
    }
    let team = opt("team")?;
    if let Some(t) = team {
        team_check(c, ws, t)?;
    }
    let agent = match p.get("agent") {
        None | Some(Value::Null) => None,
        Some(Value::String(n)) => {
            let u = person(c, n)?;
            role_of(c, ws, u.id)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.support_not_member", user = n)))?;
            Some(u.id)
        }
        _ => return Err(bad(tx!("error.support_bad_field", key = "agent"))),
    };
    let settings: String = c.query_row_cached("SELECT settings FROM sp_workspaces WHERE id = ?1", [ws], |r| r.get(0))?;
    let settings: Value = serde_json::from_str(&settings).unwrap_or_default();
    let tz = settings["timezone"].as_str().and_then(|n| TimeZone::get(n).ok()).unwrap_or(TimeZone::UTC);
    Ok(Filter { ws, from, to, inbox, team, agent, tz })
}

/// The filter's conditions on a conversation table aliased `v` (?4 inbox, ?5 team, ?6 agent).
const CONV_FILTER: &str = "(?4 IS NULL OR v.inbox_id = ?4) AND (?5 IS NULL OR v.team_id = ?5) AND (?6 IS NULL OR v.assignee_id = ?6)";

/// A survey for the report: inbox, team, assignee then, rating.
type SurveyRow = (i64, Option<i64>, Option<i64>, Option<i64>);

struct Conv {
    id: i64,
    created: i64,
    inbox: i64,
    team: Option<i64>,
    assignee: Option<i64>,
    status: String,
    priority: String,
    first_reply: Option<i64>,
    resolved: Option<i64>,
    tracked: i64,
    breached: i64,
}

fn conversations(c: &Connection, f: &Filter) -> Result<Vec<Conv>, ApiError> {
    let cols = "v.id, v.created, v.inbox_id, v.team_id, v.assignee_id, v.status, v.priority, v.first_reply_at, v.resolved_at, v.sla_tracked, v.sla_breached";
    let sql = format!(
        "SELECT {cols} FROM sp_conversations v WHERE v.workspace_id = ?1 AND v.created >= ?2 AND v.created < ?3 AND {CONV_FILTER}
         UNION
         SELECT {cols} FROM sp_conversations v WHERE v.workspace_id = ?1 AND v.resolved_at >= ?2 AND v.resolved_at < ?3 AND {CONV_FILTER}"
    );
    let rows = c
        .prepare_cached(&sql)?
        .query_map(params![f.ws, f.from, f.to, f.inbox, f.team, f.agent], |r| {
            Ok(Conv {
                id: r.get(0)?,
                created: r.get(1)?,
                inbox: r.get(2)?,
                team: r.get(3)?,
                assignee: r.get(4)?,
                status: r.get(5)?,
                priority: r.get(6)?,
                first_reply: r.get(7)?,
                resolved: r.get(8)?,
                tracked: r.get(9)?,
                breached: r.get(10)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

/// `{count, median, avg}` of durations (ms); nulls when empty.
fn stats(mut d: Vec<i64>) -> Value {
    if d.is_empty() {
        return json!({"count": 0, "median": null, "avg": null});
    }
    d.sort_unstable();
    let n = d.len();
    let median = if n % 2 == 1 { d[n / 2] } else { (d[n / 2 - 1] + d[n / 2]) / 2 };
    let avg = d.iter().map(|x| *x as i128).sum::<i128>() / n as i128;
    json!({"count": n, "median": median, "avg": avg as i64})
}

#[derive(Default)]
struct Group {
    created: i64,
    resolved: i64,
    first: Vec<i64>,
    resolution: Vec<i64>,
    csat: Vec<i64>,
}

impl Group {
    fn json(self) -> Value {
        let csat_n = self.csat.len();
        let csat_avg = if csat_n == 0 { Value::Null } else { json!((self.csat.iter().sum::<i64>() as f64 / csat_n as f64 * 100.0).round() / 100.0) };
        json!({
            "conversations": self.created, "resolved": self.resolved,
            "first_reply": stats(self.first), "resolution": stats(self.resolution),
            "csat": {"answered": csat_n, "avg": csat_avg},
        })
    }
}

fn in_range(t: Option<i64>, f: &Filter) -> bool {
    t.is_some_and(|t| t >= f.from && t < f.to)
}

fn day_of(ms: i64, tz: &TimeZone) -> String {
    Timestamp::from_millisecond(ms).map(|t| t.to_zoned(tz.clone()).date().to_string()).unwrap_or_default()
}

/// `support.report {ws, from, to, inbox?, team?, agent?}` (admins).
pub(super) fn report(app: &App, me: &AuthUser, p: &Value) -> R {
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    let f = filter(&c, ws.id, p)?;
    let convs = conversations(&c, &f)?;

    let mut total = Group::default();
    let mut agents: HashMap<Option<i64>, Group> = HashMap::new();
    let mut teams: HashMap<Option<i64>, Group> = HashMap::new();
    let mut inboxes: HashMap<i64, Group> = HashMap::new();
    let mut daily: BTreeMap<String, (i64, i64)> = BTreeMap::new();
    let (mut first_tracked, mut first_met, mut res_tracked, mut res_met) = (0i64, 0i64, 0i64, 0i64);
    let mut created_ids = Vec::new();
    for v in &convs {
        let created_in = in_range(Some(v.created), &f);
        let resolved_in = in_range(v.resolved, &f);
        let each = |g: &mut Group| {
            if created_in {
                g.created += 1;
                if let Some(fr) = v.first_reply {
                    g.first.push((fr - v.created).max(0));
                }
            }
            if resolved_in {
                g.resolved += 1;
                if let Some(r) = v.resolved {
                    g.resolution.push((r - v.created).max(0));
                }
            }
        };
        each(&mut total);
        each(agents.entry(v.assignee).or_default());
        each(teams.entry(v.team).or_default());
        each(inboxes.entry(v.inbox).or_default());
        if created_in {
            created_ids.push(v.id);
            daily.entry(day_of(v.created, &f.tz)).or_default().0 += 1;
            // Decided ones only: missed, or met (answered / resolved in time). Still running: neither.
            if v.tracked & 1 != 0 {
                if v.breached & 1 != 0 {
                    first_tracked += 1;
                } else if v.first_reply.is_some() {
                    first_tracked += 1;
                    first_met += 1;
                }
            }
            if v.tracked & 4 != 0 {
                if v.breached & 4 != 0 {
                    res_tracked += 1;
                } else if v.status == "resolved" {
                    res_tracked += 1;
                    res_met += 1;
                }
            }
        }
        if resolved_in {
            daily.entry(day_of(v.resolved.unwrap_or(0), &f.tz)).or_default().1 += 1;
        }
    }

    // Surveys sent in the range, credited to whoever held the conversation then.
    let mut sent = 0i64;
    let csat_rows: Vec<SurveyRow> = c
        .prepare_cached(
            "SELECT s.inbox_id, s.team_id, s.assignee_id, s.rating FROM sp_csat s
             WHERE s.workspace_id = ?1 AND s.created >= ?2 AND s.created < ?3
               AND (?4 IS NULL OR s.inbox_id = ?4) AND (?5 IS NULL OR s.team_id = ?5) AND (?6 IS NULL OR s.assignee_id = ?6)",
        )?
        .query_map(params![f.ws, f.from, f.to, f.inbox, f.team, f.agent], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut dist = [0i64; 5];
    for (inbox, team, assignee, rating) in csat_rows {
        sent += 1;
        if let Some(r) = rating {
            dist[(r.clamp(1, 5) - 1) as usize] += 1;
            total.csat.push(r);
            agents.entry(assignee).or_default().csat.push(r);
            teams.entry(team).or_default().csat.push(r);
            inboxes.entry(inbox).or_default().csat.push(r);
        }
    }

    // When customers write: weekday (Monday first) × hour.
    let mut heat = [[0i64; 24]; 7];
    let mut st = c.prepare_cached(&format!(
        "SELECT m.created FROM sp_messages m JOIN sp_conversations v ON v.id = m.conversation_id
         WHERE m.workspace_id = ?1 AND m.kind = 'in' AND m.created >= ?2 AND m.created < ?3 AND {CONV_FILTER}"
    ))?;
    let mut rows = st.query(params![f.ws, f.from, f.to, f.inbox, f.team, f.agent])?;
    while let Some(r) = rows.next()? {
        if let Ok(t) = Timestamp::from_millisecond(r.get(0)?) {
            let z = t.to_zoned(f.tz.clone());
            heat[z.weekday().to_monday_zero_offset() as usize][z.hour() as usize] += 1;
        }
    }

    // Labels of the conversations started in the range.
    let mut labels: HashMap<String, i64> = HashMap::new();
    {
        let mut st = c.prepare_cached("SELECT label FROM sp_conv_labels WHERE conversation_id = ?1")?;
        for id in &created_ids {
            for l in st.query_map([id], |r| r.get::<_, String>(0))? {
                *labels.entry(l?).or_default() += 1;
            }
        }
    }
    let mut labels: Vec<(String, i64)> = labels.into_iter().collect();
    labels.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    labels.truncate(30);

    let open_now: i64 = c.query_row_cached(
        &format!("SELECT COUNT(*) FROM sp_conversations v WHERE v.workspace_id = ?1 AND v.status <> 'resolved' AND ?2 = ?2 AND ?3 = ?3 AND {CONV_FILTER}"),
        params![f.ws, f.from, f.to, f.inbox, f.team, f.agent],
        |r| r.get(0),
    )?;

    // Conversations started in the range that the bot answered, and those it alone answered.
    let (bot, alone): (i64, i64) = c.query_row_cached(
        &format!(
            "SELECT COUNT(*), COALESCE(SUM(v.bot = 'on'), 0) FROM sp_conversations v
             WHERE v.workspace_id = ?1 AND v.created >= ?2 AND v.created < ?3 AND v.bot IS NOT NULL AND {CONV_FILTER}
               AND EXISTS (SELECT 1 FROM sp_messages m WHERE m.conversation_id = v.id AND m.bot = 1)"
        ),
        params![f.ws, f.from, f.to, f.inbox, f.team, f.agent],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;

    // Every day of the range, empty ones too (at most 367).
    let mut days = Vec::new();
    if let (Ok(a), Ok(b)) = (Timestamp::from_millisecond(f.from), Timestamp::from_millisecond(f.to - 1)) {
        let (mut d, end) = (a.to_zoned(f.tz.clone()).date(), b.to_zoned(f.tz.clone()).date());
        while d <= end && days.len() < 400 {
            let k = d.to_string();
            let (cr, rs) = daily.get(&k).copied().unwrap_or((0, 0));
            days.push(json!({"day": k, "created": cr, "resolved": rs}));
            match d.tomorrow() {
                Ok(n) => d = n,
                Err(_) => break,
            }
        }
    }

    let csat_n = total.csat.len() as i64;
    let summary = json!({
        "open_now": open_now,
        "bot": {"answered": bot, "alone": alone},
        "sla": {"first": {"tracked": first_tracked, "met": first_met}, "resolve": {"tracked": res_tracked, "met": res_met}},
        "csat_sent": sent,
        "csat_distribution": dist,
        "csat_satisfied": dist[3] + dist[4],
        "csat_response_rate": if sent == 0 { Value::Null } else { json!((csat_n as f64 / sent as f64 * 1000.0).round() / 1000.0) },
    });
    let mut summary = summary;
    if let (Value::Object(s), Value::Object(t)) = (&mut summary, total.json()) {
        s.extend(t);
    }
    let agents: Vec<Value> = {
        let mut v: Vec<(Option<i64>, Group)> = agents.into_iter().collect();
        v.sort_by_key(|(_, g)| -(g.created + g.resolved));
        v.into_iter()
            .map(|(u, g)| {
                let mut j = g.json();
                j["user"] = username(&c, u).unwrap_or(Value::Null);
                j
            })
            .collect()
    };
    let team_names: HashMap<i64, String> = c.prepare_cached("SELECT id, name FROM sp_teams WHERE workspace_id = ?1")?.query_map([f.ws], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    let teams: Vec<Value> = {
        let mut v: Vec<(Option<i64>, Group)> = teams.into_iter().collect();
        v.sort_by_key(|(_, g)| -(g.created + g.resolved));
        v.into_iter()
            .map(|(t, g)| {
                let mut j = g.json();
                j["team"] = json!(t);
                j["name"] = json!(t.and_then(|t| team_names.get(&t).cloned()));
                j
            })
            .collect()
    };
    let inbox_names: HashMap<i64, (String, String)> =
        c.prepare_cached("SELECT id, name, kind FROM sp_inboxes WHERE workspace_id = ?1")?.query_map([f.ws], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?.collect::<rusqlite::Result<_>>()?;
    let inboxes: Vec<Value> = {
        let mut v: Vec<(i64, Group)> = inboxes.into_iter().collect();
        v.sort_by_key(|(_, g)| -(g.created + g.resolved));
        v.into_iter()
            .map(|(i, g)| {
                let mut j = g.json();
                let (name, kind) = inbox_names.get(&i).cloned().unwrap_or_default();
                j["inbox"] = json!(i);
                j["name"] = json!(name);
                j["kind"] = json!(kind);
                j
            })
            .collect()
    };
    Ok(json!({
        "range": {"from": f.from, "to": f.to, "timezone": f.tz.iana_name().unwrap_or("UTC")},
        "summary": summary,
        "daily": days,
        "heatmap": heat,
        "agents": agents,
        "teams": teams,
        "inboxes": inboxes,
        "labels": labels.into_iter().map(|(l, n)| json!({"label": l, "conversations": n})).collect::<Vec<_>>(),
    }))
}

/// A CSV cell: quoted, and never something a spreadsheet would run (`=`, `+`, `-`, `@`…).
fn cell(s: &str) -> String {
    let s = if s.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{s}") } else { s.to_string() };
    format!("\"{}\"", s.replace('"', "\"\""))
}

fn minutes(d: Option<i64>) -> String {
    d.map(|d| format!("{:.1}", d.max(0) as f64 / 60_000.0)).unwrap_or_default()
}

fn iso(ms: Option<i64>, tz: &TimeZone) -> String {
    ms.and_then(|ms| Timestamp::from_millisecond(ms).ok()).map(|t| t.to_zoned(tz.clone()).strftime("%Y-%m-%d %H:%M").to_string()).unwrap_or_default()
}

/// `support.report.export {ws, from, to, inbox?, team?, agent?}` → `{csv, rows, truncated}`:
/// the conversations started in the range, one per line (admins).
pub(super) fn export(app: &App, me: &AuthUser, p: &Value) -> R {
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    let f = filter(&c, ws.id, p)?;
    let mut convs: Vec<Conv> = conversations(&c, &f)?.into_iter().filter(|v| in_range(Some(v.created), &f)).collect();
    convs.sort_by_key(|v| v.created);
    let truncated = convs.len() > MAX_CSV_ROWS;
    convs.truncate(MAX_CSV_ROWS);
    let inbox_names: HashMap<i64, (String, String)> =
        c.prepare_cached("SELECT id, name, kind FROM sp_inboxes WHERE workspace_id = ?1")?.query_map([f.ws], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?.collect::<rusqlite::Result<_>>()?;
    let team_names: HashMap<i64, String> = c.prepare_cached("SELECT id, name FROM sp_teams WHERE workspace_id = ?1")?.query_map([f.ws], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    let mut users: HashMap<i64, String> = HashMap::new();
    let mut out = String::from(
        "conversation,created,resolved,inbox,channel,team,assignee,status,priority,first_reply_minutes,resolution_minutes,first_reply_sla,resolution_sla,csat,labels\r\n",
    );
    let mut lst = c.prepare_cached("SELECT label FROM sp_conv_labels WHERE conversation_id = ?1 ORDER BY label")?;
    let mut rating = c.prepare_cached("SELECT rating FROM sp_csat WHERE conversation_id = ?1")?;
    for v in &convs {
        let (iname, kind) = inbox_names.get(&v.inbox).cloned().unwrap_or_default();
        let assignee = match v.assignee {
            Some(u) => match users.get(&u) {
                Some(n) => n.clone(),
                None => {
                    let n = username(&c, Some(u))?.as_str().unwrap_or("").to_string();
                    users.insert(u, n.clone());
                    n
                }
            },
            None => String::new(),
        };
        let sla = |bit: i64| if v.tracked & bit == 0 { "" } else if v.breached & bit != 0 { "missed" } else { "met" };
        let labels: Vec<String> = lst.query_map([v.id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        let csat: Option<i64> = rating.query_row([v.id], |r| r.get(0)).optional()?.flatten();
        let fields = [
            v.id.to_string(),
            iso(Some(v.created), &f.tz),
            iso(v.resolved, &f.tz),
            iname,
            kind,
            v.team.and_then(|t| team_names.get(&t).cloned()).unwrap_or_default(),
            assignee,
            v.status.clone(),
            v.priority.clone(),
            minutes(v.first_reply.map(|t| t - v.created)),
            minutes(v.resolved.map(|t| t - v.created)),
            sla(1).into(),
            sla(4).into(),
            csat.map(|r| r.to_string()).unwrap_or_default(),
            labels.join(" "),
        ];
        out.push_str(&fields.iter().map(|x| cell(x)).collect::<Vec<_>>().join(","));
        out.push_str("\r\n");
    }
    Ok(json!({"csv": out, "rows": convs.len(), "truncated": truncated}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_and_cells() {
        assert_eq!(stats(vec![]), json!({"count": 0, "median": null, "avg": null}));
        assert_eq!(stats(vec![5, 1, 3]), json!({"count": 3, "median": 3, "avg": 3}));
        assert_eq!(stats(vec![4, 1, 3, 2]), json!({"count": 4, "median": 2, "avg": 2}));
        assert_eq!(cell("=HYPERLINK(\"x\")"), "\"'=HYPERLINK(\"\"x\"\")\"");
        assert_eq!(cell("-1+1"), "\"'-1+1\"");
        assert_eq!(cell("@SUM(A1)"), "\"'@SUM(A1)\"");
        assert_eq!(cell("İade"), "\"İade\"");
        assert_eq!(minutes(Some(90_000)), "1.5");
        assert_eq!(day_of(0, &TimeZone::get("Europe/Istanbul").unwrap()), "1970-01-01");
    }
}
