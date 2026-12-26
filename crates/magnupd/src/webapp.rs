//! The web app at `/` and cross-origin access for web apps elsewhere (karar 0039).

use crate::App;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{header, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use std::path::PathBuf;
use std::sync::Arc;

/// Where the Flutter web build is, if installed.
pub fn web_dir(app: &App) -> Option<PathBuf> {
    let configured = app.cfg.web_dir.trim();
    let dir = if configured.is_empty() { PathBuf::from("/usr/share/magnupd/web") } else { PathBuf::from(configured) };
    dir.join("index.html").is_file().then_some(dir)
}

/// Is a browser page at `origin` allowed to use this server?
pub fn origin_allowed(app: &App, origin: &str, host: Option<&str>) -> bool {
    let o = origin.trim_end_matches('/');
    // Same address as the server (the web app it serves itself).
    if let Some(h) = host {
        if o == format!("https://{h}") || o == format!("http://{h}") {
            return true;
        }
    }
    if o == app.public_url().trim_end_matches('/') {
        return true;
    }
    app.settings().web_origins.iter().any(|x| x.trim_end_matches('/') == o)
}

/// CORS for `/api/*` and `/media/*`, and the origin check for `/ws`.
pub async fn cors(State(app): State<Arc<App>>, req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    let origin = req.headers().get(header::ORIGIN).and_then(|v| v.to_str().ok()).map(str::to_string);
    let host = req.headers().get(header::HOST).and_then(|v| v.to_str().ok()).map(str::to_string);
    let Some(origin) = origin else { return next.run(req).await };
    let allowed = origin_allowed(&app, &origin, host.as_deref());
    if path == "/ws" {
        if !allowed {
            return (StatusCode::FORBIDDEN, crate::i18n::t(crate::i18n::lang_of_headers(req.headers()), "webapp.wrong_origin", None)).into_response();
        }
        return next.run(req).await;
    }
    let cross = path.starts_with("/api/info") || path.starts_with("/api/upload") || path.starts_with("/api/avatar") || path.starts_with("/api/support/files/") || path.starts_with("/media/");
    if !cross || !allowed {
        return next.run(req).await;
    }
    let preflight = req.method() == Method::OPTIONS;
    let mut resp = if preflight { StatusCode::NO_CONTENT.into_response() } else { next.run(req).await };
    let h = resp.headers_mut();
    if let Ok(v) = HeaderValue::from_str(&origin) {
        h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, v);
    }
    h.insert(header::VARY, HeaderValue::from_static("Origin"));
    h.insert(header::ACCESS_CONTROL_ALLOW_HEADERS, HeaderValue::from_static("authorization, content-type, x-filename"));
    h.insert(header::ACCESS_CONTROL_ALLOW_METHODS, HeaderValue::from_static("GET, POST, OPTIONS"));
    h.insert(header::ACCESS_CONTROL_MAX_AGE, HeaderValue::from_static("600"));
    resp
}

/// Headers on every answer: no content sniffing, and pages (the web app, the panel, the
/// setup screen) may not be shown inside another site's frame, where a hidden overlay could
/// trick an admin into clicking (karar 0052 §C).
pub async fn security_headers(mut resp: Response) -> Response {
    let h = resp.headers_mut();
    h.entry(header::X_CONTENT_TYPE_OPTIONS).or_insert(HeaderValue::from_static("nosniff"));
    let html = h.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|t| t.starts_with("text/html"));
    if html {
        h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
        h.entry(header::CONTENT_SECURITY_POLICY).or_insert(HeaderValue::from_static("frame-ancestors 'none'"));
        h.entry(header::REFERRER_POLICY).or_insert(HeaderValue::from_static("strict-origin-when-cross-origin"));
    }
    resp
}

/// `/` and the app's files; anything unknown falls back to the app (it reads the path,
/// e.g. `/invite/CODE`). Without the web app, the panel's page as before.
pub async fn serve(State(app): State<Arc<App>>, req: Request<Body>) -> Response {
    let Some(dir) = web_dir(&app) else {
        return crate::admin::index(State(app), req.headers().clone()).await;
    };
    if !app.setup_done() {
        return axum::response::Redirect::temporary("/setup").into_response();
    }
    let path = req.uri().path();
    let rel = path.trim_start_matches('/');
    let safe = !rel.split('/').any(|seg| seg == ".." || seg.starts_with('.'));
    let file = if rel.is_empty() || !safe { dir.join("index.html") } else { dir.join(rel) };
    let file = if file.is_file() { file } else { dir.join("index.html") };
    // A validator from size and modification time: unchanged files answer 304, so
    // checking freshness on every load costs almost nothing.
    // The page itself carries the server's name and logo (karar 0046), so its validator
    // changes with them.
    let is_index = file.file_name().is_some_and(|n| n == "index.html");
    let brand = is_index.then(|| {
        let info = app.info();
        (info.name, info.icon)
    });
    let etag = std::fs::metadata(&file).ok().map(|m| {
        let t = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
        let b = brand.as_ref().map(|(n, i)| crate::util::sha256_hex_bytes(format!("{n}\n{}", i.as_deref().unwrap_or("")).as_bytes())[..8].to_string()).unwrap_or_default();
        format!("\"{:x}-{:x}{b}\"", m.len(), t)
    });
    if let (Some(tag), Some(inm)) = (&etag, req.headers().get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok())) {
        if inm.split(',').any(|t| t.trim() == tag) {
            let mut r = StatusCode::NOT_MODIFIED.into_response();
            if let Ok(v) = HeaderValue::from_str(tag) {
                r.headers_mut().insert(header::ETAG, v);
            }
            return r;
        }
    }
    let Ok(mut bytes) = tokio::fs::read(&file).await else { return StatusCode::NOT_FOUND.into_response() };
    if let Some((name, icon)) = &brand {
        bytes = brand_page(&String::from_utf8_lossy(&bytes), name, icon.as_deref()).into_bytes();
    }
    let mime = match file.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript",
        "json" => "application/json",
        "wasm" => "application/wasm",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "otf" => "font/otf",
        "ttf" => "font/ttf",
        "woff2" => "font/woff2",
        "wav" => "audio/wav",
        "frag" | "txt" => "text/plain",
        _ => "application/octet-stream",
    };
    // Flutter keeps the same file names from release to release (main.dart.js…), so the
    // app's files are checked on every load; only the home-screen pictures are kept a day.
    // Not the fonts: Flutter rebuilds MaterialIcons with just the icons in use under the
    // same name, so an old cached copy shows new icons as blanks.
    let lasting = rel.starts_with("icons/");
    let mut resp = bytes.into_response();
    let h = resp.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static(if lasting { "public, max-age=86400" } else { "no-cache" }));
    if let Some(v) = etag.and_then(|t| HeaderValue::from_str(&t).ok()) {
        h.insert(header::ETAG, v);
    }
    resp
}

/// The web app's page with the server's name in the tab title and its logo as the tab
/// icon (karar 0046).
fn brand_page(html: &str, name: &str, icon: Option<&str>) -> String {
    let esc = |v: &str| v.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let mut out = html.to_string();
    if !name.trim().is_empty() && name != "Magnup" {
        out = out.replacen("<title>Magnup</title>", &format!("<title>{} · Magnup</title>", esc(name.trim())), 1);
    }
    if let Some(icon) = icon {
        out = out.replacen(r#"<link rel="icon" type="image/png" href="favicon.png"/>"#, &format!(r#"<link rel="icon" type="image/png" href="{}"/>"#, esc(icon)), 1);
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn page_carries_name_and_logo() {
        let html = r#"<link rel="icon" type="image/png" href="favicon.png"/><title>Magnup</title>"#;
        let out = super::brand_page(html, "Kahve <Evi>", Some("https://x/media/b/a.png"));
        assert!(out.contains("<title>Kahve &lt;Evi&gt; · Magnup</title>"));
        assert!(out.contains(r#"href="https://x/media/b/a.png""#));
        assert_eq!(super::brand_page(html, "Magnup", None), html);
    }
}
