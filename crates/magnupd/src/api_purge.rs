//! Toplu mesaj silme (karar 0050 §L): `channel.purge` and `channel.purge.preview`.
//!
//! Modes: `all` (the whole channel), `last` (the last `count` messages or the last `hours`),
//! `user` (one person's messages, in this channel or in every channel the caller may purge),
//! `range` (between `from` and `to`, ms). Pinned messages stay unless `include_pinned`.
//! Messages are deleted for good with their files, search entries and reactions
//! (`privacy::purge_rows`), **200 at a time with the database lock released in between**, on a
//! blocking thread: a channel with a million messages never stalls the server.
//!
//! Who: the new `purge` permission (perms::PURGE) in that channel; administrators have it.
//! Afterwards `channel.purged` goes to everyone who can read the channel, the audit log gets
//! `channel.purge`, and (server setting `privacy.purge_notice`, on by default) a short system
//! line says who deleted how many messages.

use super::*;
use std::collections::HashSet;
use std::sync::Mutex;

const BATCH: usize = 200;

/// Channels being purged right now: one purge per channel at a time.
static RUNNING: Mutex<Option<HashSet<i64>>> = Mutex::new(None);

/// The channels of one running purge, in [`RUNNING`] while this lives.
struct Running(Vec<i64>);

impl Running {
    /// None when one of the channels is being purged already.
    fn take(ids: Vec<i64>) -> Option<Running> {
        let mut g = RUNNING.lock().unwrap();
        let set = g.get_or_insert_with(HashSet::new);
        if ids.iter().any(|id| set.contains(id)) {
            return None;
        }
        set.extend(ids.iter().copied());
        Some(Running(ids))
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let mut g = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(set) = g.as_mut() {
            for id in &self.0 {
                set.remove(id);
            }
        }
    }
}

#[derive(Clone)]
struct Spec {
    mode: String,
    count: Option<i64>,
    hours: Option<i64>,
    user: Option<(i64, String)>,
    all_channels: bool,
    from: Option<i64>,
    to: Option<i64>,
    include_pinned: bool,
    /// Authors whose messages this caller may not delete: the owner and anyone with a role
    /// as high as the caller's, unless the caller is an administrator (karar 0050 §L).
    protected: Vec<i64>,
}

impl Spec {
    /// The WHERE clause for one channel (`?1` = channel id), with the bound values.
    fn filter(&self, c: &Connection, ch: i64, now: i64) -> Result<(String, Vec<i64>), ApiError> {
        let mut sql = String::from("channel_id = ?1");
        let mut args = vec![ch];
        if !self.include_pinned {
            sql.push_str(" AND pinned_at IS NULL");
        }
        if !self.protected.is_empty() {
            // Integers from the database, never text from the request.
            let list: Vec<String> = self.protected.iter().map(i64::to_string).collect();
            sql.push_str(&format!(" AND from_id NOT IN ({})", list.join(",")));
        }
        match self.mode.as_str() {
            "all" => {}
            "last" => {
                if let Some(n) = self.count {
                    // The id of the n-th newest message this caller may delete: everything
                    // from there on (`sql` holds the channel, pinned and rank conditions).
                    let cut: Option<i64> = c
                        .query_row(
                            &format!("SELECT id FROM messages WHERE {sql} ORDER BY id DESC LIMIT 1 OFFSET ?2"),
                            rusqlite::params![ch, n - 1],
                            |r| r.get(0),
                        )
                        .optional()?;
                    // Fewer than n messages: all of them (id >= 0).
                    let cut = cut.unwrap_or_default();
                    sql.push_str(" AND id >= ?2");
                    args.push(cut);
                } else {
                    let hours = self.hours.unwrap_or(1);
                    sql.push_str(" AND ts >= ?2");
                    args.push(now - hours * 3_600_000);
                }
            }
            "user" => {
                sql.push_str(" AND from_id = ?2");
                args.push(self.user.as_ref().map(|u| u.0).unwrap_or(-1));
            }
            "range" => {
                sql.push_str(" AND ts >= ?2 AND ts < ?3");
                args.push(self.from.unwrap_or(0));
                args.push(self.to.unwrap_or(now));
            }
            _ => return Err(bad(tx!("purge.err.mode"))),
        }
        Ok((sql, args))
    }

    fn count(&self, c: &Connection, ch: i64, now: i64) -> Result<i64, ApiError> {
        let (w, args) = self.filter(c, ch, now)?;
        Ok(c.query_row(&format!("SELECT COUNT(*) FROM messages WHERE {w}"), rusqlite::params_from_iter(args.iter()), |r| r.get(0))?)
    }

    fn describe(&self) -> Value {
        json!({
            "mode": self.mode, "count": self.count, "hours": self.hours,
            "user": self.user.as_ref().map(|u| u.1.clone()), "all_channels": self.all_channels,
            "from": self.from, "to": self.to, "include_pinned": self.include_pinned,
        })
    }
}

/// Who is above `me`: the owner and people whose highest role is at least as high as mine.
/// Administrators and the owner may delete anyone's messages.
fn protected_for(c: &Connection, me: i64) -> Result<Vec<i64>, ApiError> {
    if perms::is_owner(c, me)? || perms::base(c, me)? & perms::ADMIN != 0 {
        return Ok(vec![]);
    }
    let mine = perms::rank(c, me)?;
    let mut out: Vec<i64> = c.prepare("SELECT id FROM users WHERE role = 'owner'")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let above: Vec<i64> = c
        .prepare("SELECT u.user_id FROM user_roles u JOIN roles r ON r.id = u.role_id GROUP BY u.user_id HAVING MAX(r.position) >= ?1")?
        .query_map([mine], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    out.extend(above.into_iter().filter(|id| *id != me));
    out.sort_unstable();
    out.dedup();
    Ok(out)
}

fn parse(c: &Connection, p: &Value) -> Result<Spec, ApiError> {
    let mode = s(p, "mode")?.to_string();
    let n = |k: &str| p.get(k).and_then(Value::as_i64);
    let mut spec = Spec {
        mode: mode.clone(),
        count: None,
        hours: None,
        user: None,
        all_channels: p.get("all_channels").and_then(Value::as_bool).unwrap_or(false),
        from: None,
        to: None,
        include_pinned: p.get("include_pinned").and_then(Value::as_bool).unwrap_or(false),
        protected: vec![],
    };
    match mode.as_str() {
        "all" => {}
        "last" => match (n("count"), n("hours")) {
            (Some(k), None) if (1..=1_000_000).contains(&k) => spec.count = Some(k),
            (None, Some(h)) if (1..=24 * 3650).contains(&h) => spec.hours = Some(h),
            _ => return Err(bad(tx!("purge.err.last"))),
        },
        "user" => {
            let name = s(p, "user")?;
            let u = db::user_by_name(c, name)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_user_named", user = name)))?;
            spec.user = Some((u.id, u.username));
        }
        "range" => {
            let (Some(from), Some(to)) = (n("from"), n("to")) else { return Err(bad(tx!("purge.err.range"))) };
            if from >= to {
                return Err(bad(tx!("purge.err.range_order")));
            }
            spec.from = Some(from);
            spec.to = Some(to);
        }
        _ => return Err(bad(tx!("purge.err.mode"))),
    }
    if spec.all_channels && mode != "user" {
        return Err(bad(tx!("purge.err.all_channels")));
    }
    Ok(spec)
}

/// The channels this request covers and that the caller may purge.
fn channels(c: &Connection, me: &AuthUser, p: &Value, spec: &Spec) -> Result<Vec<db::ChannelRow>, ApiError> {
    let ch = channel_arg(c, p)?;
    let may = |row: &db::ChannelRow| -> Result<bool, ApiError> {
        if perms::channel(c, row, me.id)? & perms::PURGE == 0 {
            return Ok(false);
        }
        // Someone ranked above you keeps their messages (as with single deletes).
        if let Some((uid, _)) = &spec.user {
            if *uid != me.id && !outranks(c, row.id, me.id, *uid)? {
                return Ok(false);
            }
        }
        Ok(true)
    };
    if !may(&ch)? {
        return Err(ApiError::new(code::FORBIDDEN, tx!("purge.err.cannot")));
    }
    if !spec.all_channels {
        return Ok(vec![ch]);
    }
    let mut out = vec![];
    for (row, _) in db::all_channels(c)? {
        if may(&row)? {
            out.push(row);
        }
    }
    Ok(out)
}

/// `channel.purge.preview {name, mode, …}` → {count, channels: [{name, count}]}.
pub(super) fn preview(app: &App, conn: &Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    let (spec, chans) = {
        let c = app.db.lock().unwrap();
        let mut spec = parse(&c, p)?;
        spec.protected = protected_for(&c, me.id)?;
        let chans = channels(&c, &me, p, &spec)?;
        (spec, chans)
    };
    let now = now_ms();
    let mut total = 0;
    let mut list = vec![];
    // One short lock per channel: counting every channel of a big server at once would hold
    // the database too long (docs/PERFORMANS.md).
    for ch in chans {
        let n = {
            let c = app.db.lock().unwrap();
            spec.count(&c, ch.id, now)?
        };
        total += n;
        if n > 0 {
            list.push(json!({"name": ch.name, "count": n}));
        }
    }
    Ok(json!({"count": total, "channels": list}))
}

/// `channel.purge {name, mode, …, confirm?}` → {deleted, files, channels}.
/// Mode `all` asks for `confirm` = the channel's name.
pub(super) async fn purge(app: &Arc<App>, conn: &Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    let now = now_ms();
    let (spec, chans) = {
        let c = app.db.lock().unwrap();
        let mut spec = parse(&c, p)?;
        spec.protected = protected_for(&c, me.id)?;
        let chans = channels(&c, &me, p, &spec)?;
        if spec.mode == "all" && chans.first().is_some_and(|ch| !os(p, "confirm").is_some_and(|x| x.eq_ignore_ascii_case(&ch.name))) {
            return Err(bad(tx!("purge.err.confirm")));
        }
        (spec, chans)
    };
    // One purge per channel at a time. The guard lets go when dropped: also on an error,
    // a panic, or a request future that is dropped mid-way.
    let ids: Vec<i64> = chans.iter().map(|c| c.id).collect();
    let guard = Running::take(ids).ok_or_else(|| ApiError::new(code::RATE_LIMITED, tx!("purge.err.running")))?;
    let app2 = app.clone();
    let spec2 = spec.clone();
    let chans2 = chans.clone();
    let result = tokio::task::spawn_blocking(move || run(&app2, &spec2, &chans2, now)).await;
    drop(guard);
    // A failure half-way still reports and logs what was already deleted.
    let (done, failed) = result.map_err(|e| ApiError::new(code::INTERNAL, e.to_string()))?;
    let (mut deleted, mut files) = (0usize, 0usize);
    let mut per = vec![];
    for (ch, n, f) in &done {
        deleted += n;
        files += f;
        if *n > 0 {
            per.push((ch.clone(), *n));
        }
    }
    // Tell readers, log, and leave a line if the server wants one.
    let notice = app.settings().privacy.purge_notice;
    {
        let c = app.db.lock().unwrap();
        for (ch, n) in &per {
            let what = spec.describe();
            broadcast_conv(app, &c, Conv::Channel(ch.id), None, |t| {
                event("channel.purged", json!({"target": t, "count": n, "by": me.username, "filter": what}))
            })?;
            crate::audit::log(&c, me.id, "channel.purge", Some(&ch.name), json!({"count": n, "filter": spec.describe()}))?;
        }
    }
    if notice {
        for (ch, n) in &per {
            let whose = spec.user.as_ref().map_or("", |(_, name)| name.as_str());
            let text = tx!("system.purged", user = me.username, whose = if whose.is_empty() { "none" } else { whose }, count = *n);
            let extra = json!({"system": {"kind": "purge", "count": n, "by": me.username}});
            let _ = post_system_channel(app, ch.id, &text, Some(&extra));
        }
    }
    if let Some(e) = failed {
        tracing::warn!("toplu silme yarıda kaldı ({deleted} mesaj silindi): {}", e.msg);
        return Err(e);
    }
    Ok(json!({
        "deleted": deleted, "files": files,
        "channels": per.iter().map(|(ch, n)| json!({"name": ch.name, "count": n})).collect::<Vec<_>>(),
    }))
}

/// The deleting itself: small batches, the lock released between them.
type Done = Vec<(db::ChannelRow, usize, usize)>;

fn run(app: &App, spec: &Spec, chans: &[db::ChannelRow], now: i64) -> (Done, Option<ApiError>) {
    let mut out = vec![];
    for ch in chans {
        let mut n = 0usize;
        let mut f = 0usize;
        let r = run_channel(app, spec, ch, now, &mut n, &mut f);
        out.push((ch.clone(), n, f));
        if let Err(e) = r {
            return (out, Some(e));
        }
    }
    (out, None)
}

fn run_channel(app: &App, spec: &Spec, ch: &db::ChannelRow, now: i64, n: &mut usize, f: &mut usize) -> Result<(), ApiError> {
    {
        // The filter is fixed at the start (the cut for "last N" must not move as we delete).
        // So is its end: messages written while the purge runs stay (docs/TOPLU-SILME.md).
        let (w, args, newest) = {
            let c = app.db.lock().unwrap();
            let (w, args) = spec.filter(&c, ch.id, now)?;
            let newest: i64 = c.query_row("SELECT COALESCE(MAX(id), 0) FROM messages", [], |r| r.get(0))?;
            (w, args, newest)
        };
        // A cursor on the id: rows the filter keeps (another person's, pinned ones) are
        // walked past once, not again in every batch.
        let q = format!("SELECT id FROM messages WHERE {w} AND id > ?{} AND id <= ?{} ORDER BY id LIMIT {BATCH}", args.len() + 1, args.len() + 2);
        let mut after = i64::MIN;
        loop {
            let (count, paths) = {
                let c = app.db.lock().unwrap();
                let mut bound = args.clone();
                bound.push(after);
                bound.push(newest);
                let ids: Vec<i64> = c.prepare_cached(&q)?.query_map(rusqlite::params_from_iter(bound.iter()), |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
                let Some(&last) = ids.last() else { break };
                after = last;
                (ids.len(), privacy::purge_rows(&c, &ids)?)
            };
            // Files go after the lock is released (docs/PERFORMANS.md).
            privacy::remove_files(app, &paths);
            *n += count;
            *f += paths.len();
            // Let requests waiting for the database go first: a short sleep, since std's
            // mutex lets the releasing thread take it straight back after a mere yield
            // (docs/PERFORMANS.md).
            std::thread::sleep(std::time::Duration::from_millis(3));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn numbers() {
    }
}
