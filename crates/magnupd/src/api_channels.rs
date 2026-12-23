//! Public channels in everyone's list and hiding a channel (4.2, karar 0061 §C,
//! docs/OZELLIKLER-4-2.md). A child module of `api`.
//!
//! Every channel that is not private is joined automatically by every person who can see
//! it: when it is created (people online at once, the others when they next log in) and
//! when someone logs in (channels made or opened up while they were away). Someone who
//! leaves a public channel, or is kicked from it, is remembered (`channel_optout`) and is
//! not put back until they join it again themselves. A member may instead hide a channel
//! (`channel.hide`): they stay in it, the apps keep it out of the list.

use super::*;

/// May `user` be put into the public channel `ch` without asking?
fn eligible(c: &Connection, ch: &db::ChannelRow, user: &db::UserRow, out: &std::collections::HashSet<i64>) -> Result<bool, ApiError> {
    if ch.private || user.kind != "user" || !user.verified || out.contains(&ch.id) {
        return Ok(false);
    }
    if db::membership(c, ch.id, user.id)?.is_some() || db::is_banned(c, ch.id, user.id)? {
        return Ok(false);
    }
    Ok(perms::channel(c, ch, user.id)? & perms::VIEW != 0)
}

/// At login, before `ready` is built: joins `user` to the public channels they can see and
/// are not in. Those channels start read (an upgraded server must not light up years of
/// history), and the members online are told. Returns how many channels were joined.
pub(crate) fn catch_up(app: &App, user: i64) -> Result<usize, ApiError> {
    let joined: Vec<String> = {
        let c = app.db.lock().unwrap();
        let Some(u) = db::user_by_id(&c, user)? else { return Ok(0) };
        if u.kind != "user" {
            return Ok(0);
        }
        let out = db::opted_out(&c, user)?;
        let now = now_ms();
        let mut joined = Vec::new();
        for ch in db::channels_not_joined(&c, user)? {
            if !eligible(&c, &ch, &u, &out)? {
                continue;
            }
            db::add_member(&c, ch.id, user, "member", now)?;
            if let Some(last) = db::last_message_id(&c, Conv::Channel(ch.id))? {
                db::set_read(&c, user, Conv::Channel(ch.id), last)?;
            }
            joined.push(ch.name);
        }
        joined
    };
    for name in &joined {
        notify_member_joined(app, name, user);
    }
    Ok(joined.len())
}

/// A new public channel: everyone online who can see it is in it at once (they get
/// `channel.joined`); the others join when they next log in ([`catch_up`]).
pub(crate) fn on_created(app: &App, c: &Connection, ch: &db::ChannelRow, creator: i64) -> Result<(), ApiError> {
    if ch.private {
        return Ok(());
    }
    for u in app.hub.online_users() {
        if u == creator {
            continue;
        }
        let Some(row) = db::user_by_id(c, u)? else { continue };
        if eligible(c, ch, &row, &Default::default())? {
            roles::join_and_tell(app, c, ch, u)?;
        }
    }
    Ok(())
}

/// Puts an online person into a public channel they can now see, unless they left it.
pub(crate) fn join_online(app: &App, c: &Connection, ch: &db::ChannelRow, user: i64) -> Result<(), ApiError> {
    let Some(row) = db::user_by_id(c, user)? else { return Ok(()) };
    if eligible(c, ch, &row, &db::opted_out(c, user)?)? {
        roles::join_and_tell(app, c, ch, user)?;
    }
    Ok(())
}

/// After `channel.part` or a kick: a public channel is not joined again automatically.
pub(crate) fn left(c: &Connection, ch: &db::ChannelRow, user: i64) -> Result<(), ApiError> {
    if !ch.private {
        db::set_optout(c, ch.id, user, true)?;
    }
    Ok(())
}

/// `channel.hide {name, hidden}`: keep (or bring back) a channel out of one's own list.
/// All of the user's connections get `channel.hidden {name, hidden}`.
pub(super) fn hide(app: &App, conn: &Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    let hidden = p.get("hidden").and_then(Value::as_bool).ok_or_else(|| bad(tx!("error.field_required", key = "hidden")))?;
    let c = app.db.lock().unwrap();
    let ch = channel_arg(&c, p)?;
    if !db::set_member_hidden(&c, ch.id, me.id, hidden)? {
        return Err(ApiError::new(code::NOT_MEMBER, tx!("error.not_in_channel", channel = ch.name)));
    }
    drop(c);
    let out = json!({"name": ch.name, "hidden": hidden});
    app.hub.send_user(me.id, &event("channel.hidden", out.clone()), None);
    Ok(out)
}

/// Counts for the connection log (`ready.stats`): accounts, people online, the channels
/// this person can see (the public ones and the private ones they are in) and the public
/// ones. Cheap: no permission is worked out per channel.
pub(crate) fn stats(app: &App, c: &Connection, private_joined: usize) -> Result<Value, ApiError> {
    let users: i64 = c.prepare_cached("SELECT COUNT(*) FROM users WHERE kind = 'user' AND verified = 1")?.query_row([], |r| r.get(0))?;
    let (_, public) = db::channel_counts(c)?;
    Ok(json!({
        "users": users,
        "online": app.hub.online_users().len(),
        "channels": public + private_joined as i64,
        "public_channels": public,
    }))
}
