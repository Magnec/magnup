//! Yönetim → Saklama and passkeys in the panel (karar 0048 §G). A child module of `admin`.
//!
//! * `GET/POST /api/admin/retention` — message retention (owner only to change)
//! * `POST /api/admin/passkey/begin` — `{login}` → a passkey login for the panel; `{}` →
//!   a nameless one (karar 0050 §F)
//! * `GET/POST /api/admin/passkeys`, `POST …/finish`, `DELETE …/{id}` — your own passkeys
//! * `POST /api/admin/passkeys/android` — extra Android signing certificates (owner)

use super::*;

fn api_err(e: crate::api::ApiError) -> Response {
    let status = match e.code {
        "forbidden" => StatusCode::FORBIDDEN,
        "unauthorized" => StatusCode::UNAUTHORIZED,
        "not_found" => StatusCode::NOT_FOUND,
        "internal" => StatusCode::INTERNAL_SERVER_ERROR,
        _ => StatusCode::BAD_REQUEST,
    };
    // Already a deferred text: rendered in the panel's language.
    fail(status, &e.msg)
}

fn owner_only(me: &db::UserRow) -> Result<(), Response> {
    if me.role != "owner" {
        return Err(fail(StatusCode::FORBIDDEN, tx!("admin.err.owner_change")));
    }
    Ok(())
}

pub async fn retention(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    admin_user(&app, &headers)?;
    let mut v = crate::api::privacy::retention_view(&app).map_err(api_err)?;
    v["can_edit"] = json!(admin_user(&app, &headers)?.role == "owner");
    Ok(Json(v))
}

pub async fn retention_save(State(app): State<Arc<App>>, headers: HeaderMap, Json(body): Json<Value>) -> Res {
    let me = admin_user(&app, &headers)?;
    owner_only(&me)?;
    let mut v = crate::api::privacy::retention_save(&app, me.id, &body).map_err(api_err)?;
    v["can_edit"] = json!(true);
    Ok(Json(v))
}

#[derive(Deserialize)]
pub struct BeginReq {
    /// Empty or left out: a nameless login (karar 0050 §F).
    #[serde(default)]
    login: String,
}

/// Before logging in: a passkey request for the account (`{challenge, options}`).
pub async fn login_begin(State(app): State<Arc<App>>, headers: HeaderMap, ext: axum::http::Extensions, Json(req): Json<BeginReq>) -> Res {
    let ip = crate::util::client_ip(&headers, &ext).unwrap_or_default();
    if !crate::util::ip_allow("panel-passkey", &ip, 20, 600_000) {
        return Err(fail(StatusCode::TOO_MANY_REQUESTS, tx!("admin.err.too_many_tries")));
    }
    if req.login.trim().is_empty() {
        return crate::passkeys::login_begin_discoverable(&app, &ip).map(Json).map_err(api_err);
    }
    let user = {
        let c = app.db.lock().unwrap();
        let l = req.login.trim();
        if l.contains('@') { db::user_by_email(&c, l) } else { db::user_by_name(&c, l) }.map_err(internal)?
    };
    let Some(user) = user.filter(|u| u.verified) else {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        return Err(fail(StatusCode::NOT_FOUND, tx!("admin.err.no_passkey")));
    };
    crate::passkeys::login_begin(&app, user.id, &ip).map(Json).map_err(api_err)
}

pub async fn passkeys(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    let me = admin_user(&app, &headers)?;
    let (list, two_factor) = {
        let c = app.db.lock().unwrap();
        (crate::passkeys::list(&c, me.id).map_err(internal)?, crate::api::account::two_factor_on(&c, me.id).unwrap_or(false))
    };
    let rp = crate::passkeys::relying_party(&app).map(|(id, _)| id);
    Ok(Json(json!({
        "passkeys": list, "available": rp.is_some(), "rp_id": rp, "two_factor": two_factor,
        "android_certs": app.settings().privacy.android_certs, "official_certs": crate::passkeys::MAGNUP_ANDROID_CERTS,
        "package": crate::passkeys::ANDROID_PACKAGE, "can_edit": me.role == "owner",
    })))
}

#[derive(Deserialize)]
pub struct AddReq {
    password: String,
    /// The two-step code, when that is on.
    #[serde(default)]
    code: Option<String>,
}

pub async fn passkey_add(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<AddReq>) -> Res {
    let me = admin_user(&app, &headers)?;
    // As in the apps: the password, limited per account, and the two-step code when on.
    if let Err(e) = crate::api::account::reauth_full(&app, me.id, &req.password, req.code.as_deref()).await {
        let status = match e.code {
            magnup_proto::code::RATE_LIMITED => StatusCode::TOO_MANY_REQUESTS,
            magnup_proto::code::UNAUTHORIZED | magnup_proto::code::INVALID_CODE | magnup_proto::code::TOTP_REQUIRED => StatusCode::UNAUTHORIZED,
            _ => StatusCode::BAD_REQUEST,
        };
        return Err(fail(status, &e.msg));
    }
    crate::passkeys::register_begin(&app, me.id).map(Json).map_err(api_err)
}

#[derive(Deserialize)]
pub struct FinishReq {
    challenge: String,
    credential: Value,
    #[serde(default)]
    name: String,
}

pub async fn passkey_finish(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<FinishReq>) -> Res {
    let me = admin_user(&app, &headers)?;
    crate::passkeys::register_finish(&app, me.id, &req.challenge, &req.credential, &req.name).map(Json).map_err(api_err)
}

pub async fn passkey_delete(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<String>) -> Res {
    let me = admin_user(&app, &headers)?;
    if !crate::passkeys::delete(&app.db.lock().unwrap(), me.id, &id).map_err(internal)? {
        return Err(fail(StatusCode::NOT_FOUND, tx!("admin.err.passkey_not_found")));
    }
    passkeys(State(app), headers).await
}

#[derive(Deserialize)]
pub struct AndroidReq {
    certs: Vec<String>,
}

/// The owner's own Android builds (another signing key) may use passkeys too.
pub async fn android_certs(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<AndroidReq>) -> Res {
    let me = admin_user(&app, &headers)?;
    owner_only(&me)?;
    let mut certs = Vec::new();
    for c in req.certs.iter().map(|c| c.trim()).filter(|c| !c.is_empty()) {
        if crate::passkeys::android_origin(c).is_none() {
            return Err(bad(tx!("admin.err.fingerprint")));
        }
        let hex: String = c.chars().filter(|x| x.is_ascii_hexdigit()).collect::<String>().to_uppercase();
        let pretty = hex.as_bytes().chunks(2).map(|p| std::str::from_utf8(p).unwrap_or("")).collect::<Vec<_>>().join(":");
        if !certs.contains(&pretty) {
            certs.push(pretty);
        }
    }
    if certs.len() > 5 {
        return Err(bad(tx!("admin.err.fingerprints_max")));
    }
    let mut st = app.settings();
    st.privacy.android_certs = certs.clone();
    app.save_settings(st).map_err(internal)?;
    let _ = crate::audit::log(&app.db.lock().unwrap(), me.id, "passkeys.android", None, json!({"certs": certs}));
    passkeys(State(app), headers).await
}
