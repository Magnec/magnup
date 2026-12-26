//! The support centre in the owner's panel (`/dashboard` → Destek): what is on, whether
//! magnup-omni is here, every workspace with what it uses, and its limits. Never customers'
//! data: a server's owner has no business in a business's conversations.

use super::*;

fn api_err(e: crate::api::ApiError) -> Response {
    let status = match e.code {
        c if c == magnup_proto::code::NOT_FOUND => StatusCode::NOT_FOUND,
        c if c == magnup_proto::code::INTERNAL => StatusCode::INTERNAL_SERVER_ERROR,
        _ => StatusCode::BAD_REQUEST,
    };
    fail(status, &e.msg)
}

pub fn routes() -> axum::Router<Arc<App>> {
    use axum::routing::{get, post};
    axum::Router::new().route("/api/admin/support", get(list).post(switch)).route("/api/admin/support/{id}", post(change))
}

async fn list(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    admin_user(&app, &headers)?;
    let s = &app.cfg.support;
    let work = if s.enabled { crate::api::support::more::overview(&app).map_err(api_err)? } else { json!([]) };
    let seen = crate::omni::LAST_SEEN.load(std::sync::atomic::Ordering::Relaxed);
    Ok(Json(json!({
        "enabled": s.enabled, "create": s.create, "ai": s.ai, "bridges": app.cfg.bridges.networks, "telegram": app.cfg.bridges.telegram_api_id > 0 && !app.cfg.bridges.telegram_api_hash.is_empty(),
        "networks": crate::support_switch::NETWORKS,
        "omni": {"set": !s.omni_listen.is_empty(), "seen": seen, "here": seen > 0 && now_ms() - seen < 120_000},
        "workspaces": work,
    })))
}

/// `{enabled?, create?, networks?, telegram_api_id?, telegram_api_hash?}` (the server's owner
/// only) → `{restart}`: kept, and the server starts again when anything is different. The
/// Telegram key is written, never read back.
async fn switch(State(app): State<Arc<App>>, headers: HeaderMap, Json(p): Json<Value>) -> Res {
    let me = admin_user(&app, &headers)?;
    if me.role != "owner" {
        return Err(fail(StatusCode::FORBIDDEN, tx!("admin.err.owner_only")));
    }
    let restart = {
        let c = app.db.lock().unwrap();
        let changed = crate::support_switch::save(&c, &app.cfg, &p).map_err(|k| bad(tx!("error.support_bad_field", key = k)))?.map_err(internal)?;
        let mut said = p.clone();
        if said.get("telegram_api_hash").is_some() {
            said["telegram_api_hash"] = json!("•••");
        }
        crate::audit::log(&c, me.id, "support.switch", None, said).map_err(internal)?;
        changed
    };
    if restart {
        app.restart_soon();
    }
    Ok(Json(json!({"restart": restart})))
}

/// `{quota?: {key: number | null}, suspended?: bool}`: the server's owner only.
async fn change(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(p): Json<Value>) -> Res {
    let me = admin_user(&app, &headers)?;
    if me.role != "owner" {
        return Err(fail(StatusCode::FORBIDDEN, tx!("admin.backup.err.owner")));
    }
    if !crate::api::support::more::set_limits(&app, id, &p).map_err(api_err)? {
        return Err(fail(StatusCode::NOT_FOUND, tx!("error.support_not_found")));
    }
    crate::audit::log(&app.db.lock().unwrap(), me.id, "support.limits", Some(&id.to_string()), p).map_err(internal)?;
    list(State(app), headers).await
}
