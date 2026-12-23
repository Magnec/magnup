//! Yönetim → Marka (karar 0046): the server's logo, banner, colour and texts.
//!
//! * `GET  /api/admin/brand` — current values (with public addresses)
//! * `POST /api/admin/brand` — `{color, description, welcome}`
//! * `POST /api/admin/brand/icon` and `/api/admin/brand/banner` — the image as the body;
//!   an empty body removes it
//!
//! Every change goes to everyone connected as `server.updated {server}`.

use super::*;
use axum::body::Bytes;

fn brand_json(app: &App) -> Value {
    let st = app.settings();
    let info = app.info();
    json!({
        "color": st.brand.color,
        "description": st.brand.description,
        "welcome": st.brand.welcome,
        "icon": info.icon,
        "banner": info.banner,
        "name": st.name,
    })
}

fn announce(app: &App) {
    app.hub.send_all(&crate::hub::event("server.updated", json!({ "server": app.info() })));
}

pub async fn get_brand(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    admin_user(&app, &headers)?;
    Ok(Json(brand_json(&app)))
}

#[derive(Deserialize)]
pub struct BrandReq {
    #[serde(default)]
    color: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    welcome: String,
}

pub async fn save_brand(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<BrandReq>) -> Res {
    let me = admin_user(&app, &headers)?;
    let color = req.color.trim().to_ascii_uppercase();
    if !crate::settings::Brand::color_ok(&color) {
        return Err(bad(tx!("admin.brand.err.color")));
    }
    let description = req.description.trim().to_string();
    if description.chars().count() > 160 {
        return Err(bad(tx!("admin.brand.err.description")));
    }
    let welcome = req.welcome.trim().to_string();
    if welcome.chars().count() > 600 {
        return Err(bad(tx!("admin.brand.err.welcome")));
    }
    let mut st = app.settings();
    st.brand.color = color;
    st.brand.description = description;
    st.brand.welcome = welcome;
    app.save_settings(st).map_err(internal)?;
    let _ = crate::audit::log(&app.db.lock().unwrap(), me.id, "brand.update", None, json!({}));
    announce(&app);
    Ok(Json(brand_json(&app)))
}

pub async fn upload_brand(State(app): State<Arc<App>>, headers: HeaderMap, Path(kind): Path<String>, body: Bytes) -> Res {
    let me = admin_user(&app, &headers)?;
    if kind != "icon" && kind != "banner" {
        return Err(fail(StatusCode::NOT_FOUND, tx!("admin.brand.err.kind")));
    }
    let file = if body.is_empty() {
        None
    } else {
        if body.len() > 10 * 1024 * 1024 {
            return Err(fail(StatusCode::PAYLOAD_TOO_LARGE, tx!("admin.brand.err.size")));
        }
        let icon = kind == "icon";
        let made = tokio::task::spawn_blocking(move || if icon { crate::http::make_brand_icon(&body) } else { crate::http::make_brand_banner(&body) })
            .await
            .map_err(internal)?;
        let bytes = match made {
            Ok(b) => b,
            Err(e) if e == "small" => return Err(bad(tx!("admin.brand.err.banner_small"))),
            Err(_) => return Err(bad(tx!("admin.brand.err.image"))),
        };
        let name = format!("{}.{}", util::sha256_hex_bytes(&bytes), if icon { "png" } else { "jpg" });
        let dir = app.brand_dir();
        tokio::fs::create_dir_all(&dir).await.map_err(internal)?;
        tokio::fs::write(dir.join(&name), &bytes).await.map_err(internal)?;
        Some(name)
    };
    let mut st = app.settings();
    let old = if kind == "icon" { std::mem::replace(&mut st.brand.icon, file) } else { std::mem::replace(&mut st.brand.banner, file) };
    app.save_settings(st).map_err(internal)?;
    // The old file is no longer referenced (names are content hashes, so a re-upload of the
    // same picture keeps its file).
    if let Some(old) = old {
        let cur = app.settings();
        if cur.brand.icon.as_deref() != Some(&old) && cur.brand.banner.as_deref() != Some(&old) {
            let _ = tokio::fs::remove_file(app.brand_dir().join(old)).await;
        }
    }
    let _ = crate::audit::log(&app.db.lock().unwrap(), me.id, "brand.update", Some(&kind), json!({}));
    announce(&app);
    Ok(Json(brand_json(&app)))
}
