//! A small load benchmark for the server's hot paths (docs/PERFORMANS.md).
//!
//! Builds a large database (default: 200 000 messages, 2 000 people, 200 channels, 500
//! private conversations) in a temporary folder and times history, search, the channel
//! list, joining a big channel (the member list), sending into a 2 000-member channel,
//! typing, the inbox lists, the `ready` payload (also with all 2 000 people online) and the
//! minute job's retention pass. While the retention pass runs, another thread keeps taking
//! the database lock and records the longest wait: that is how long a request could have
//! stalled.
//!
//! ```text
//! cargo run --release -p magnupd --example perf            # full size
//! cargo run --release -p magnupd --example perf -- 20000   # fewer messages
//! ```

use magnupd::{db, App, Config};
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const USERS: i64 = 2_000;
const CHANNELS: i64 = 200;
const DMS: i64 = 500;
const DAY: i64 = 86_400_000;

struct Lcg(u64);
impl Lcg {
    fn next(&mut self, n: i64) -> i64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) % n as u64) as i64
    }
}

const WORDS: &[&str] = &["merhaba", "oyun", "akşam", "okey", "tavla", "maç", "bugün", "yarın", "kahve", "çay", "müzik", "film", "kitap", "selam", "nasılsın"];

fn seed(app: &App, messages: i64) {
    let c = app.db.lock().unwrap();
    let now = magnupd::util::now_ms();
    let mut r = Lcg(42);
    c.execute_batch("BEGIN").unwrap();
    for u in 0..USERS {
        let id = db::insert_user(&c, &format!("kisi{u}"), &format!("kisi{u}@ornek.com"), "x", if u == 0 { "owner" } else { "member" }, None, now).unwrap();
        db::set_verified(&c, id).unwrap();
    }
    let first_user: i64 = c.query_row("SELECT MIN(id) FROM users", [], |r| r.get(0)).unwrap();
    let mut chans = Vec::new();
    for k in 0..CHANNELS {
        let name = if k == 0 { "#genel".to_string() } else { format!("#kanal{k}") };
        let id = match db::channel_by_name(&c, &name).unwrap() {
            Some(ch) => ch.id,
            None => db::insert_channel(&c, &name, "text", now).unwrap(),
        };
        chans.push(id);
        if k == 0 {
            for u in 0..USERS {
                db::add_member(&c, id, first_user + u, "member", now).unwrap();
            }
        } else {
            db::add_member(&c, id, first_user, "member", now).unwrap();
            for _ in 0..50 {
                db::add_member(&c, id, first_user + r.next(USERS), "member", now).unwrap();
            }
        }
        // Half of the channels keep messages for 30 days.
        if k % 2 == 1 {
            c.execute("INSERT INTO channel_privacy (channel_id, retention_days) VALUES (?1, 30)", [id]).unwrap();
        }
    }
    let mut dms = Vec::new();
    for d in 0..DMS {
        let a = first_user + (d % USERS);
        let b = first_user + ((d * 7 + 1) % USERS);
        if a != b {
            if let Some(id) = db::dm_id(&c, a.min(b), a.max(b), true).unwrap() {
                dms.push(id);
            }
        }
    }
    let start = now - 400 * DAY;
    let step = (400 * DAY) / messages.max(1);
    let mut roots: Vec<(i64, i64)> = Vec::new();
    for i in 0..messages {
        let ts = start + i * step;
        let text: Vec<&str> = (0..6).map(|_| WORDS[r.next(WORDS.len() as i64) as usize]).collect();
        let text = text.join(" ");
        let from = first_user + r.next(USERS);
        let (ch, dm) = if i % 10 == 0 {
            (None, Some(dms[r.next(dms.len() as i64) as usize]))
        } else if i % 3 == 0 {
            (Some(chans[0]), None)
        } else {
            (Some(chans[r.next(CHANNELS) as usize]), None)
        };
        let thread = if ch.is_some() && i % 50 == 25 { roots.iter().rev().find(|x| Some(x.1) == ch).map(|x| x.0) } else { None };
        c.execute(
            "INSERT INTO messages (channel_id, dm_id, from_id, text, ts, thread) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![ch, dm, from, text, ts, thread],
        )
        .unwrap();
        let id = c.last_insert_rowid();
        c.execute("INSERT INTO msg_fts (rowid, body) VALUES (?1, ?2)", rusqlite::params![id, db::search_norm(&text)]).unwrap();
        if let (Some(chid), None) = (ch, thread) {
            if i % 50 == 0 {
                roots.push((id, chid));
                if roots.len() > 400 {
                    roots.remove(0);
                }
            }
        }
        if i % 10 == 1 {
            c.execute("INSERT OR IGNORE INTO reactions (message_id, user_id, emoji, ts) VALUES (?1, ?2, '👍', ?3)", rusqlite::params![id, from, ts]).unwrap();
        }
        if i % 5000 == 7 {
            c.execute("UPDATE messages SET pinned_by = ?2, pinned_at = ?3 WHERE id = ?1", rusqlite::params![id, from, ts]).unwrap();
        }
    }
    c.execute_batch("COMMIT").unwrap();
    c.execute_batch("ANALYZE").unwrap();
}

/// Query plans of the main queries (docs/PERFORMANS.md: no full scans on hot paths).
fn plans(app: &App) {
    let c = app.db.lock().unwrap();
    let q = [
        ("history", "SELECT m.id FROM messages m INDEXED BY messages_channel JOIN users u ON u.id = m.from_id WHERE m.channel_id = 1 AND m.thread IS NULL AND m.id < 9e18 ORDER BY m.id DESC LIMIT 50"),
        ("thread stats", "SELECT COUNT(*), MAX(ts) FROM messages INDEXED BY messages_thread WHERE thread = 5 AND deleted = 0"),
        ("unread", "SELECT COUNT(*) FROM (SELECT text FROM messages INDEXED BY messages_channel WHERE channel_id = 1 AND id > 5 AND from_id != 3 AND deleted = 0 AND thread IS NULL ORDER BY id DESC LIMIT 1000)"),
        ("search", "SELECT m.id FROM msg_fts f JOIN messages m ON m.id = f.rowid WHERE msg_fts MATCH 'kahve' AND m.deleted = 0 AND f.rowid < 9e18 AND (m.channel_id IN (SELECT channel_id FROM members WHERE user_id = 1) OR m.dm_id IN (SELECT id FROM dms WHERE a = 1 OR b = 1)) ORDER BY f.rowid DESC LIMIT 25"),
        ("retention, channel", "SELECT m.id, m.ts, (m.pinned_at IS NOT NULL OR EXISTS (SELECT 1 FROM messages r INDEXED BY messages_thread WHERE r.thread = m.id AND r.ts >= 100)) FROM messages m WHERE m.channel_id = 2 AND m.ts < 100 AND m.ts >= 0 AND (m.ts > 0 OR m.id > 0) ORDER BY m.ts, m.id LIMIT 500"),
        ("retention, private", "SELECT m.id, m.ts FROM messages m WHERE m.dm_id IS NOT NULL AND m.ts < 100 AND m.ts >= 0 AND (m.ts > 0 OR m.id > 0) ORDER BY m.ts, m.id LIMIT 500"),
        ("expiry", "SELECT id FROM messages WHERE expires IS NOT NULL AND expires <= 5 ORDER BY expires LIMIT 500"),
        ("my channels", "SELECT channel_id FROM members WHERE user_id = 5"),
        ("my private chats", "SELECT id FROM dms WHERE a = 5 OR b = 5"),
        ("messages by author", "SELECT from_id, COUNT(*) FROM messages WHERE deleted = 0 GROUP BY from_id"),
        ("inbox groups", "SELECT grp, kind, channel_id, ref, last_id FROM inbox_groups INDEXED BY inbox_groups_list WHERE user_id = 1 AND hidden = 0 AND last_id < 9e18 ORDER BY last_id DESC LIMIT 31"),
        ("inbox group items", "SELECT i.message_id, i.read, m.from_id, u.username FROM inbox_items i INDEXED BY inbox_items_grp JOIN messages m ON m.id = i.message_id JOIN users u ON u.id = m.from_id WHERE i.user_id = 1 AND i.grp = 5 AND m.deleted = 0 ORDER BY i.message_id DESC LIMIT 50"),
        ("inbox open group", "SELECT g.grp, m.ts FROM inbox_groups g JOIN messages m ON m.id = g.last_id WHERE g.user_id = 1 AND g.channel_id = 1 AND g.kind = 'mention' AND g.ref = 0 AND g.hidden = 0 ORDER BY g.last_id DESC LIMIT 1"),
        ("inbox unread", "SELECT COUNT(*) FROM (SELECT 1 FROM inbox_items i INDEXED BY inbox_items_unread JOIN inbox_groups g ON g.user_id = i.user_id AND g.grp = i.grp JOIN messages m ON m.id = i.message_id WHERE i.user_id = 1 AND i.read = 0 AND g.hidden = 0 AND NOT EXISTS (SELECT 1 FROM blocks WHERE user_id = 1 AND blocked_id = m.from_id) AND EXISTS (SELECT 1 FROM members WHERE channel_id = g.channel_id AND user_id = 1) LIMIT 99)"),
        ("inbox muted in", "SELECT user_id FROM inbox_prefs WHERE conv = 'c:1' AND muted = 1"),
        ("inbox item gone", "DELETE FROM inbox_items WHERE message_id = 5"),
    ];
    for (name, sql) in q {
        let mut st = c.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
        let rows: Vec<String> = st.query_map([], |r| r.get::<_, String>(3)).unwrap().flatten().collect();
        println!("plan {name:<20} {}", rows.join(" | "));
    }
}

fn stats(name: &str, mut v: Vec<Duration>) {
    v.sort();
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let avg = v.iter().map(|d| ms(*d)).sum::<f64>() / v.len() as f64;
    println!("{name:<38} median {:>8.2} ms   avg {:>8.2} ms   max {:>8.2} ms   (n={})", ms(v[v.len() / 2]), avg, ms(*v.last().unwrap()), v.len());
}

/// Times `f` while another thread probes the database lock every millisecond; returns
/// (time taken, longest wait for the lock).
fn with_probe(app: &Arc<App>, f: impl FnOnce()) -> (Duration, Duration) {
    let stop = Arc::new(AtomicBool::new(false));
    let (a, s) = (app.clone(), stop.clone());
    let probe = std::thread::spawn(move || {
        let mut worst = Duration::ZERO;
        while !s.load(Ordering::Relaxed) {
            let t = Instant::now();
            drop(a.db.lock().unwrap());
            worst = worst.max(t.elapsed());
            std::thread::sleep(Duration::from_millis(1));
        }
        worst
    });
    let t = Instant::now();
    f();
    let took = t.elapsed();
    stop.store(true, Ordering::Relaxed);
    (took, probe.join().unwrap())
}

#[tokio::main(flavor = "multi_thread", worker_threads = 2)]
async fn main() {
    let messages: i64 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(200_000);
    let dir = tempfile_dir();
    let cfg = Config { name: "Perf".into(), public_url: "http://127.0.0.1:1".into(), data_dir: dir.clone(), registration: "open".into(), skip_setup: true, ..Config::default() };
    let app = App::open(cfg).unwrap();
    let t = Instant::now();
    seed(&app, messages);
    println!("seed: {messages} messages, {USERS} users, {CHANNELS} channels in {:.1} s", t.elapsed().as_secs_f64());
    plans(&app);
    let me = db::user_by_name(&app.db.lock().unwrap(), "kisi0").unwrap().unwrap();
    let call = |m: &'static str, p: serde_json::Value| {
        let app = app.clone();
        let me = me.clone();
        async move {
            let t = Instant::now();
            let r = magnupd::api::call_as(&app, &me, m, &p).await;
            if let Err(e) = &r {
                panic!("{m}: {e:?}");
            }
            t.elapsed()
        }
    };
    let mut v = Vec::new();
    for _ in 0..30 {
        v.push(call("msg.history", json!({"target": "#genel", "limit": 50})).await);
    }
    stats("msg.history #genel (50)", v);
    let mut v = Vec::new();
    for _ in 0..30 {
        v.push(call("msg.history", json!({"target": "#genel", "limit": 50, "before": 1000})).await);
    }
    stats("msg.history #genel, old page", v);
    let mut v = Vec::new();
    for _ in 0..30 {
        v.push(call("msg.history", json!({"target": "#kanal2", "limit": 50})).await);
    }
    stats("msg.history quiet channel (50)", v);
    let mut v = Vec::new();
    for w in ["merhaba", "okey tavla", "kahve", "nasılsın selam", "film"].iter().cycle().take(20) {
        v.push(call("msg.search", json!({"query": w})).await);
    }
    stats("msg.search (all channels)", v);
    let mut v = Vec::new();
    for _ in 0..20 {
        v.push(call("channel.list", json!({})).await);
    }
    stats("channel.list", v);
    let mut v = Vec::new();
    for _ in 0..20 {
        v.push(call("channel.join", json!({"name": "#genel"})).await);
    }
    stats("channel.join #genel (2000 members)", v);
    let mut v = Vec::new();
    for i in 0..30 {
        let t = Instant::now();
        let r = magnupd::api::call_as(&app, &me, "msg.send", &json!({"target": "#genel", "text": format!("deneme {i}")})).await;
        r.unwrap();
        v.push(t.elapsed());
    }
    stats("msg.send #genel (2000 members)", v);
    let mut v = Vec::new();
    for _ in 0..30 {
        v.push(call("typing", json!({"target": "#genel"})).await);
    }
    stats("typing #genel (2000 members)", v);
    // Mesaj kutusu (karar 0052 §A): 300 mentions and replies for kisi0, then the lists.
    let others: Vec<_> = (1..=30).map(|k| db::user_by_name(&app.db.lock().unwrap(), &format!("kisi{k}")).unwrap().unwrap()).collect();
    let mut root = 0;
    for i in 0..300 {
        let who = &others[i % others.len()];
        let p = if i % 3 == 0 && root > 0 { json!({"target": "#genel", "text": "katılıyorum", "reply_to": root}) } else { json!({"target": "#genel", "text": format!("@kisi0 bakar mısın {i}")}) };
        let r = magnupd::api::call_as(&app, who, "msg.send", &p).await.unwrap();
        if i % 30 == 0 {
            root = magnupd::api::call_as(&app, &me, "msg.send", &json!({"target": "#genel", "text": "soru"})).await.unwrap()["message"]["id"].as_i64().unwrap();
        }
        let _ = r;
    }
    for (m, p) in [
        ("inbox.activity", json!({})),
        ("inbox.chats", json!({})),
        ("inbox.unread", json!({})),
        ("inbox.list", json!({})),
        ("inbox.search", json!({"query": "kisi12"})),
    ] {
        let mut v = Vec::new();
        for _ in 0..20 {
            v.push(call(m, p.clone()).await);
        }
        stats(m, v);
    }
    let mut v = Vec::new();
    for i in 0..10 {
        let t = Instant::now();
        magnupd::api::call_as(&app, &me, "msg.send", &json!({"target": "#genel", "text": format!("@everyone duyuru {i}")})).await.unwrap();
        v.push(t.elapsed());
    }
    stats("msg.send @everyone #genel (2000 inbox)", v);

    let mut v = Vec::new();
    let mut wait = Duration::ZERO;
    for _ in 0..5 {
        let (a, id) = (app.clone(), me.id);
        let (took, w) = tokio::task::spawn_blocking(move || with_probe(&a, || {
            magnupd::api::ready_for_bench(&a, id);
        }))
        .await
        .unwrap();
        v.push(took);
        wait = wait.max(w);
    }
    stats("ready payload", v);
    println!("  longest lock wait while building ready: {:.1} ms", wait.as_secs_f64() * 1000.0);

    // Everyone online: each member of #genel has a live connection, so every event is
    // queued 2 000 times and `ready` carries 2 000 presences. The queues are not read
    // (30 frames each at most) and are dropped afterwards.
    let mut online = Vec::new();
    for u in 0..USERS {
        let (tx, rx) = magnupd::hub::channel();
        let conn = app.hub.register(tx);
        app.hub.authenticate(conn, me.id + u, 0, false);
        online.push((conn, rx));
    }
    let mut v = Vec::new();
    for i in 0..30 {
        let t = Instant::now();
        magnupd::api::call_as(&app, &me, "msg.send", &json!({"target": "#genel", "text": format!("herkes burada {i}")})).await.unwrap();
        v.push(t.elapsed());
    }
    stats("msg.send #genel, 2000 online", v);
    let mut v = Vec::new();
    for _ in 0..30 {
        v.push(call("typing", json!({"target": "#genel"})).await);
    }
    stats("typing #genel, 2000 online", v);
    let mut v = Vec::new();
    for _ in 0..5 {
        let (a, id) = (app.clone(), me.id);
        v.push(tokio::task::spawn_blocking(move || {
            let t = Instant::now();
            magnupd::api::ready_for_bench(&a, id);
            t.elapsed()
        })
        .await
        .unwrap());
    }
    stats("ready payload, 2000 online", v);
    for (conn, _) in &online {
        app.hub.unbind(*conn, true);
    }
    drop(online);

    // Retention: the first pass after turning it on (a big cleanup), then steady state.
    let before: i64 = app.db.lock().unwrap().query_row("SELECT COUNT(*) FROM messages", [], |r| r.get(0)).unwrap();
    let a = app.clone();
    let mut passes = 0;
    let mut total = Duration::ZERO;
    let mut worst_wait = Duration::ZERO;
    let mut worst_pass = Duration::ZERO;
    loop {
        let left: i64 = a.db.lock().unwrap().query_row("SELECT COUNT(*) FROM messages", [], |r| r.get(0)).unwrap();
        let a2 = a.clone();
        let (took, wait) = tokio::task::spawn_blocking(move || with_probe(&a2, || magnupd::api::run_due(&a2))).await.unwrap();
        passes += 1;
        total += took;
        worst_wait = worst_wait.max(wait);
        worst_pass = worst_pass.max(took);
        let now_left: i64 = a.db.lock().unwrap().query_row("SELECT COUNT(*) FROM messages", [], |r| r.get(0)).unwrap();
        if now_left == left || passes >= 200 {
            break;
        }
    }
    let after: i64 = app.db.lock().unwrap().query_row("SELECT COUNT(*) FROM messages", [], |r| r.get(0)).unwrap();
    println!(
        "retention cleanup: {} messages deleted in {passes} minute-job passes, {:.0} ms in all, longest pass {:.0} ms, longest lock wait {:.1} ms",
        before - after,
        total.as_secs_f64() * 1000.0,
        worst_pass.as_secs_f64() * 1000.0,
        worst_wait.as_secs_f64() * 1000.0
    );
    let mut v = Vec::new();
    let mut waits = Duration::ZERO;
    for _ in 0..10 {
        let a2 = app.clone();
        let (took, wait) = tokio::task::spawn_blocking(move || with_probe(&a2, || magnupd::api::run_due(&a2))).await.unwrap();
        v.push(took);
        waits = waits.max(wait);
    }
    stats("minute job, steady state (nothing due)", v);
    println!("  longest lock wait during steady-state passes: {:.2} ms", waits.as_secs_f64() * 1000.0);
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

fn tempfile_dir() -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("magnup-perf-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}
