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
    axum::Router::new().route("/api/admin/support", get(list)).route("/api/admin/support/{id}", post(change))
}

async fn list(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    admin_user(&app, &headers)?;
    let s = &app.cfg.support;
    let work = if s.enabled { crate::api::support::more::overview(&app).map_err(api_err)? } else { json!([]) };
    let seen = crate::omni::LAST_SEEN.load(std::sync::atomic::Ordering::Relaxed);
    Ok(Json(json!({
        "enabled": s.enabled, "create": s.create, "ai": s.ai, "bridges": app.cfg.bridges.networks,
        "omni": {"set": !s.omni_listen.is_empty(), "seen": seen, "here": seen > 0 && now_ms() - seen < 120_000},
        "workspaces": work,
    })))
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
