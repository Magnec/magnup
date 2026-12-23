//! Yönetim → Oyunlar (karar 0044): settings, live tables, quiz questions, statistics and
//! external games, for the owner and admins. One endpoint, `POST /api/admin/games`
//! with `{m, p}`, like the panel's RPC.

use axum::extract::State;
use axum::http::HeaderMap;
use axum::Json;
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

use super::*;
use crate::games::{self, Seat, Status};

#[derive(Deserialize)]
pub struct GamesReq {
    m: String,
    #[serde(default)]
    p: Value,
}

fn live_tables(app: &App) -> Value {
    let now = crate::util::now_ms();
    let tables = app.games.map.lock().unwrap();
    let mut v: Vec<Value> = tables
        .values()
        .filter(|t| t.status != Status::Done)
        .map(|t| {
            let mut s = t.summary();
            s["created"] = json!(t.created);
            s["started"] = json!(if t.status == Status::Playing { Some(t.started) } else { None });
            s["idle"] = json!(now - t.last);
            s["moves"] = json!(t.frames.len().saturating_sub(1));
            s["watchers"] = json!(t.spectators.len());
            s["chat"] = json!(t.chat.iter().rev().take(20).rev().collect::<Vec<_>>());
            s["voice"] = json!(app.voice.participants_json(&t.voice_room()).as_array().map(|a| a.len()).unwrap_or(0));
            s
        })
        .collect();
    v.sort_by_key(|t| std::cmp::Reverse(t["id"].as_i64()));
    json!(v)
}

fn externals(c: &rusqlite::Connection) -> rusqlite::Result<Value> {
    let mut st = c.prepare(
        "SELECT e.key, e.name, e.min, e.max, e.ui, e.about, e.created, e.approved, u.username FROM game_external e JOIN users u ON u.id = e.bot_id ORDER BY e.approved, e.created DESC",
    )?;
    let v: Vec<Value> = st
        .query_map([], |r| {
            Ok(json!({"key": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)?, "min": r.get::<_, i64>(2)?, "max": r.get::<_, i64>(3)?,
                      "ui": r.get::<_, String>(4)?, "about": r.get::<_, String>(5)?, "created": r.get::<_, i64>(6)?, "approved": r.get::<_, i64>(7)? == 1,
                      "bot": r.get::<_, String>(8)?}))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(json!(v))
}

/// Games played per day (last `days` days) and kind, totals per kind, most active people.
fn stats(c: &rusqlite::Connection, days: i64) -> rusqlite::Result<Value> {
    let since = crate::util::now_ms() - days * 86_400_000;
    let daily: Vec<Value> = c
        .prepare("SELECT ts / 86400000 AS d, kind, COUNT(*) FROM game_results WHERE ts >= ?1 GROUP BY d, kind ORDER BY d")?
        .query_map([since], |r| Ok(json!({"day": r.get::<_, i64>(0)? * 86_400_000, "kind": r.get::<_, String>(1)?, "games": r.get::<_, i64>(2)?})))?
        .collect::<rusqlite::Result<_>>()?;
    let kinds: Vec<Value> = c
        .prepare(
            "SELECT r.kind, COUNT(DISTINCT r.id), COUNT(DISTINCT p.user_id), AVG(r.ts - r.started) FROM game_results r LEFT JOIN game_players p ON p.result_id = r.id
             WHERE r.ts >= ?1 GROUP BY r.kind ORDER BY COUNT(DISTINCT r.id) DESC",
        )?
        .query_map([since], |r| {
            Ok(json!({"kind": r.get::<_, String>(0)?, "games": r.get::<_, i64>(1)?, "players": r.get::<_, i64>(2)?, "avg_ms": r.get::<_, Option<f64>>(3)?.map(|x| x as i64)}))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let people: Vec<Value> = c
        .prepare(
            "SELECT u.username, COUNT(*), SUM(p.won) FROM game_players p JOIN game_results r ON r.id = p.result_id JOIN users u ON u.id = p.user_id
             WHERE r.ts >= ?1 GROUP BY p.user_id ORDER BY COUNT(*) DESC LIMIT 10",
        )?
        .query_map([since], |r| Ok(json!({"user": r.get::<_, String>(0)?, "games": r.get::<_, i64>(1)?, "won": r.get::<_, i64>(2)?})))?
        .collect::<rusqlite::Result<_>>()?;
    let total: i64 = c.query_row("SELECT COUNT(*) FROM game_results", [], |r| r.get(0))?;
    Ok(json!({"days": days, "daily": daily, "kinds": kinds, "people": people, "total": total}))
}

fn question_json(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    let answers: String = r.get(3)?;
    Ok(json!({"id": r.get::<_, i64>(0)?, "category": r.get::<_, String>(1)?, "question": r.get::<_, String>(2)?,
              "answers": serde_json::from_str::<Value>(&answers).unwrap_or(json!([])), "correct": r.get::<_, i64>(4)?, "active": r.get::<_, i64>(5)? == 1}))
}

/// Checks a question from the panel: category, text, four answers, the right one.
fn question_fields(p: &Value) -> Result<(String, String, Vec<String>, i64, bool), String> {
    let category = p["category"].as_str().unwrap_or("").trim().to_string();
    let question = p["question"].as_str().unwrap_or("").trim().to_string();
    let answers: Vec<String> = p["answers"].as_array().map(|a| a.iter().filter_map(Value::as_str).map(|s| s.trim().to_string()).collect()).unwrap_or_default();
    let correct = p["correct"].as_i64().unwrap_or(-1);
    if category.is_empty() || category.chars().count() > 40 {
        return Err(tx!("admin.quiz.err.category"));
    }
    if question.is_empty() || question.chars().count() > 300 {
        return Err(tx!("admin.quiz.err.question"));
    }
    if answers.len() != 4 || answers.iter().any(|a| a.is_empty() || a.chars().count() > 120) {
        return Err(tx!("admin.quiz.err.choices"));
    }
    if !(0..4).contains(&correct) {
        return Err(tx!("admin.quiz.err.answer"));
    }
    Ok((category, question, answers, correct, p["active"].as_bool().unwrap_or(true)))
}

/// One CSV line → fields (quotes with "" inside).
fn csv_fields(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' | ';' if !quoted => out.push(std::mem::take(&mut cur)),
            _ => cur.push(ch),
        }
    }
    out.push(cur);
    out
}

fn csv_cell(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

pub async fn admin_games(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<GamesReq>) -> Res {
    let me = admin_user(&app, &headers)?;
    let p = &req.p;
    let audit = |action: &str, target: Option<&str>, data: Value| {
        let _ = crate::audit::log(&app.db.lock().unwrap(), me.id, action, target, data);
    };
    match req.m.as_str() {
        "overview" => {
            let c = app.db.lock().unwrap();
            let kinds: Vec<Value> = games::KINDS.iter().map(|k| json!({"key": k.key, "name": k.name(), "min": k.min, "max": k.max, "bots": k.bots, "about": k.about()})).collect();
            let questions: i64 = c.query_row("SELECT COUNT(*) FROM quiz_questions", [], |r| r.get(0)).map_err(internal)?;
            Ok(Json(json!({
                "settings": app.settings().games.with_defaults(),
                "kinds": kinds,
                "clocks": crate::settings::CHESS_CLOCKS.iter().map(|c| c.0).chain(["none"]).collect::<Vec<_>>(),
                "move_times": [0, 15, 20, 30, 45, 60, 90, 120],
                "external": externals(&c).map_err(internal)?,
                "stats": stats(&c, 30).map_err(internal)?,
                "questions": questions,
                "tables": live_tables(&app),
            })))
        }
        "settings.save" => {
            let mut gs: crate::settings::GameSettings = serde_json::from_value(p["settings"].clone()).map_err(|e| bad(tx!("admin.err.settings_read", e = e.to_string())))?;
            gs.max_tables = gs.max_tables.clamp(1, 50);
            gs.max_timeouts = gs.max_timeouts.clamp(1, 10);
            if !matches!(gs.external.as_str(), "approve" | "open" | "off") {
                return Err(bad(tx!("admin.err.external_policy")));
            }
            if gs.chess_clock != "none" && !crate::settings::CHESS_CLOCKS.iter().any(|c| c.0 == gs.chess_clock) {
                return Err(bad(tx!("admin.err.chess_clock")));
            }
            if gs.dama_clock != "none" && !crate::settings::CHESS_CLOCKS.iter().any(|c| c.0 == gs.dama_clock) {
                return Err(bad(tx!("admin.err.dama_clock")));
            }
            gs.move_time.retain(|k, v| ["tavla", "okey", "okey101", "xox", "rps", "dice", "pisti", "batak", "king"].contains(&k.as_str()) && *v <= 600);
            gs.cards = gs.cards.checked();
            let mut st = app.settings();
            st.games = gs.clone();
            app.save_settings(st).map_err(internal)?;
            audit("games.settings", None, json!({}));
            Ok(Json(json!({ "settings": gs })))
        }
        "tables" => Ok(Json(json!({ "tables": live_tables(&app) }))),
        "table.close" | "table.kick" => {
            let id = p["id"].as_i64().ok_or_else(|| bad(tx!("admin.err.id_required")))?;
            let now = crate::util::now_ms();
            let target = {
                let mut tables = app.games.map.lock().unwrap();
                let t = tables.get_mut(&id).ok_or_else(|| fail(axum::http::StatusCode::NOT_FOUND, tx!("admin.err.table_gone")))?;
                if req.m == "table.close" {
                    t.status = Status::Done;
                    t.outcome = Some(games::Outcome { winners: vec![], draw: false, scores: vec![], reason: tx!("game.reason.closed_by_admin") });
                    t.last = now;
                    None
                } else {
                    let who = p["user"].as_str().unwrap_or("").to_lowercase();
                    let uid = t.seats.iter().find(|s| s.name().is_some_and(|n| n.to_lowercase() == who)).and_then(Seat::user).ok_or_else(|| bad(tx!("game.err.no_such_player")))?;
                    t.resign(uid, now).map_err(|e| bad(&e))?;
                    if let (Some(seat), Status::Waiting) = (t.seat_of(uid), t.status) {
                        t.seats[seat] = Seat::Empty;
                    }
                    Some(uid)
                }
            };
            if let Some(uid) = target {
                app.hub.send_user(uid, &crate::hub::event("game.kicked", json!({"id": id, "by": me.username})), None);
            }
            crate::api::games_api::refresh_table(&app, id);
            audit(if req.m == "table.close" { "game.close" } else { "game.kick" }, Some(&id.to_string()), json!({"user": p["user"]}));
            Ok(Json(json!({ "tables": live_tables(&app) })))
        }
        "quiz.list" => {
            let c = app.db.lock().unwrap();
            let q: Vec<Value> = c
                .prepare("SELECT id, category, question, answers, correct, active FROM quiz_questions ORDER BY category, id")
                .map_err(internal)?
                .query_map([], question_json)
                .map_err(internal)?
                .collect::<rusqlite::Result<_>>()
                .map_err(internal)?;
            Ok(Json(json!({ "questions": q })))
        }
        "quiz.add" | "quiz.update" => {
            let (category, question, answers, correct, active) = question_fields(p).map_err(bad)?;
            let c = app.db.lock().unwrap();
            let id = if req.m == "quiz.add" {
                c.execute(
                    "INSERT INTO quiz_questions (category, question, answers, correct, active, created) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![category, question, json!(answers).to_string(), correct, active as i64, crate::util::now_ms()],
                )
                .map_err(internal)?;
                c.last_insert_rowid()
            } else {
                let id = p["id"].as_i64().ok_or_else(|| bad(tx!("admin.err.id_required")))?;
                let n = c
                    .execute(
                        "UPDATE quiz_questions SET category = ?2, question = ?3, answers = ?4, correct = ?5, active = ?6 WHERE id = ?1",
                        params![id, category, question, json!(answers).to_string(), correct, active as i64],
                    )
                    .map_err(internal)?;
                if n == 0 {
                    return Err(bad(tx!("admin.quiz.err.not_found")));
                }
                id
            };
            let q = c
                .query_row("SELECT id, category, question, answers, correct, active FROM quiz_questions WHERE id = ?1", [id], question_json)
                .map_err(internal)?;
            Ok(Json(json!({ "question": q })))
        }
        "quiz.delete" => {
            let ids: Vec<i64> = p["ids"].as_array().map(|a| a.iter().filter_map(Value::as_i64).collect()).unwrap_or_else(|| p["id"].as_i64().into_iter().collect());
            let c = app.db.lock().unwrap();
            for id in &ids {
                c.execute("DELETE FROM quiz_questions WHERE id = ?1", [id]).map_err(internal)?;
            }
            Ok(Json(json!({ "deleted": ids.len() })))
        }
        "quiz.import" => {
            // CSV: kategori, soru, şık A, şık B, şık C, şık D, doğru (A–D ya da 1–4).
            let text = p["csv"].as_str().unwrap_or("");
            let replace = p["replace"].as_bool().unwrap_or(false);
            let mut rows = Vec::new();
            let mut errors = Vec::new();
            for (n, line) in text.lines().enumerate() {
                if line.trim().is_empty() {
                    continue;
                }
                let f = csv_fields(line);
                if n == 0 && f.first().is_some_and(|x| x.trim().to_lowercase().starts_with("kategori")) {
                    continue;
                }
                let correct = f.get(6).map(|x| x.trim().to_uppercase()).and_then(|x| match x.as_str() {
                    "A" | "1" => Some(0),
                    "B" | "2" => Some(1),
                    "C" | "3" => Some(2),
                    "D" | "4" => Some(3),
                    _ => None,
                });
                let q = json!({"category": f.first(), "question": f.get(1), "answers": f.get(2..6), "correct": correct});
                match question_fields(&q) {
                    Ok(x) => rows.push(x),
                    Err(e) => errors.push(tx!("admin.quiz.err.line", line = n + 1, e = e.to_string())),
                }
            }
            if !errors.is_empty() {
                return Ok(Json(json!({ "added": 0, "errors": errors.into_iter().take(20).collect::<Vec<_>>() })));
            }
            let mut c = app.db.lock().unwrap();
            let tx = c.transaction().map_err(internal)?;
            if replace {
                tx.execute("DELETE FROM quiz_questions", []).map_err(internal)?;
            }
            let now = crate::util::now_ms();
            for (category, question, answers, correct, _) in &rows {
                tx.execute(
                    "INSERT INTO quiz_questions (category, question, answers, correct, created) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![category, question, json!(answers).to_string(), correct, now],
                )
                .map_err(internal)?;
            }
            tx.commit().map_err(internal)?;
            drop(c);
            audit("games.quiz_import", None, json!({"added": rows.len(), "replace": replace}));
            Ok(Json(json!({ "added": rows.len(), "errors": [] })))
        }
        "quiz.export" => {
            let c = app.db.lock().unwrap();
            let mut out = String::from("kategori,soru,A,B,C,D,dogru\n");
            let mut st = c.prepare("SELECT category, question, answers, correct FROM quiz_questions ORDER BY category, id").map_err(internal)?;
            let rows = st
                .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, i64>(3)?)))
                .map_err(internal)?;
            for row in rows {
                let (cat, q, a, d) = row.map_err(internal)?;
                let a: Vec<String> = serde_json::from_str(&a).unwrap_or_default();
                let mut cells = vec![csv_cell(&cat), csv_cell(&q)];
                cells.extend(a.iter().map(|x| csv_cell(x)));
                cells.push(["A", "B", "C", "D"].get(d as usize).unwrap_or(&"A").to_string());
                out.push_str(&cells.join(","));
                out.push('\n');
            }
            Ok(Json(json!({ "csv": out })))
        }
        "stats" => {
            let days = p["days"].as_i64().unwrap_or(30).clamp(1, 365);
            let c = app.db.lock().unwrap();
            Ok(Json(stats(&c, days).map_err(internal)?))
        }
        "leaderboard" => {
            let kind = p["kind"].as_str();
            let c = app.db.lock().unwrap();
            let top: Vec<Value> = c
                .prepare("SELECT u.username, s.kind, s.played, s.won, s.rating FROM game_stats s JOIN users u ON u.id = s.user_id WHERE (?1 IS NULL OR s.kind = ?1) AND s.played > 0 ORDER BY s.rating DESC LIMIT 50")
                .map_err(internal)?
                .query_map(params![kind], |r| {
                    let rating: i64 = r.get(4)?;
                    Ok(json!({"user": r.get::<_, String>(0)?, "kind": r.get::<_, String>(1)?, "played": r.get::<_, i64>(2)?, "won": r.get::<_, i64>(3)?, "rating": rating, "rank": crate::api::games_api::rank(rating)}))
                })
                .map_err(internal)?
                .collect::<rusqlite::Result<_>>()
                .map_err(internal)?;
            Ok(Json(json!({ "top": top })))
        }
        "reset" => {
            // Scores and ratings back to the start (one game or all); results stay.
            let kind = p["kind"].as_str().map(str::to_string);
            let c = app.db.lock().unwrap();
            let n = c
                .execute(
                    "UPDATE game_stats SET played = 0, won = 0, drawn = 0, points = 0, rating = 1200, best = 1200, streak = 0, rated = 0 WHERE (?1 IS NULL OR kind = ?1)",
                    params![kind],
                )
                .map_err(internal)?;
            drop(c);
            audit("games.reset", kind.as_deref(), json!({"rows": n}));
            Ok(Json(json!({ "reset": n })))
        }
        "external.approve" | "external.remove" => {
            let key = p["key"].as_str().ok_or_else(|| bad(tx!("admin.err.key_required")))?.to_string();
            let c = app.db.lock().unwrap();
            let exists: Option<String> = c.query_row("SELECT key FROM game_external WHERE key = ?1", [&key], |r| r.get(0)).optional().map_err(internal)?;
            exists.ok_or_else(|| bad(tx!("admin.err.no_external_game")))?;
            if req.m == "external.approve" {
                let on = p["approved"].as_bool().unwrap_or(true);
                c.execute("UPDATE game_external SET approved = ?2 WHERE key = ?1", params![key, on as i64]).map_err(internal)?;
            } else {
                c.execute("DELETE FROM game_external WHERE key = ?1", [&key]).map_err(internal)?;
            }
            let list = externals(&c).map_err(internal)?;
            drop(c);
            audit(&format!("games.{}", req.m), Some(&key), json!({}));
            Ok(Json(json!({ "external": list })))
        }
        "tourney.list" => {
            let c = app.db.lock().unwrap();
            let list = crate::api::tourney_api::list(&app, &c, true).map_err(|e| bad(&e.msg))?;
            let kinds: Vec<Value> = crate::api::tourney_api::kinds().iter().map(|k| json!({"key": k.key, "name": k.name(), "group": crate::api::tourney_api::group(k.key)})).collect();
            let roles: Vec<Value> = crate::perms::roles(&c)
                .map_err(internal)?
                .into_iter()
                .filter(|r| r.id != crate::perms::EVERYONE && r.builtin.as_deref() != Some("admin") && r.perms & crate::perms::ADMIN == 0)
                .map(|r| json!({"id": r.id, "name": r.name, "color": r.color}))
                .collect();
            let channels: Vec<String> = db::all_channels(&c).map_err(internal)?.into_iter().filter(|(ch, _)| ch.kind != "voice" && ch.kind != "stage" && ch.kind != "ptt").map(|(ch, _)| ch.name).collect();
            Ok(Json(json!({ "tournaments": list, "kinds": kinds, "roles": roles, "channels": channels, "clocks": crate::settings::CHESS_CLOCKS.iter().map(|c| c.0).collect::<Vec<_>>(), "move_times": [15, 20, 30, 45, 60, 90, 120] })))
        }
        "tourney.get" => {
            let id = p["id"].as_i64().ok_or_else(|| bad(tx!("admin.err.id_required")))?;
            let r = crate::api::tourney_api::get(&app, me.id, id).map_err(|e| bad(&e.msg))?;
            Ok(Json(r))
        }
        "tourney.create" => Ok(Json(crate::api::tourney_api::create(&app, me.id, p).map_err(|e| bad(&e.msg))?)),
        "tourney.cancel" => {
            let id = p["id"].as_i64().ok_or_else(|| bad(tx!("admin.err.id_required")))?;
            Ok(Json(crate::api::tourney_api::cancel(&app, me.id, id).map_err(|e| bad(&e.msg))?))
        }
        "tourney.start" => {
            let id = p["id"].as_i64().ok_or_else(|| bad(tx!("admin.err.id_required")))?;
            Ok(Json(crate::api::tourney_api::start_now(&app, me.id, id).map_err(|e| bad(&e.msg))?))
        }
        "tourney.result" => {
            let id = p["match"].as_i64().ok_or_else(|| bad(tx!("admin.err.match_required")))?;
            // A table of four: each person's place (karar 0050 §B).
            if let Some(pl) = p["places"].as_array() {
                let places: Vec<u32> = pl.iter().map(|x| x.as_u64().unwrap_or(0) as u32).collect();
                return Ok(Json(crate::api::tourney_api::set_places(&app, me.id, id, &places).map_err(|e| bad(&e.msg))?));
            }
            let result = p["result"].as_str().unwrap_or("");
            Ok(Json(crate::api::tourney_api::set_result(&app, me.id, id, result).map_err(|e| bad(&e.msg))?))
        }
        _ => Err(bad(tx!("admin.err.unknown_action"))),
    }
}
