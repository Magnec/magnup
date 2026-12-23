//! The `/ws` endpoint: one task per connection.

use crate::api::{self, Conn};
use crate::hub::Outgoing;
use crate::App;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::response::Response;
use futures_util::{SinkExt, StreamExt};
use std::sync::Arc;
use std::time::Duration;

/// Connections that do not log in within this time are closed (signing up includes reading
/// an e-mail code, so it is generous)...
const LOGIN_TIMEOUT: Duration = Duration::from_secs(300);
/// ...but the protocol greeting (`hello`) must come at once.
const HELLO_TIMEOUT: Duration = Duration::from_secs(30);
/// Connections not logged in yet, per client address (IPv6: per /64).
const PRE_LOGIN_PER_ADDRESS: usize = 32;

type Counts = std::collections::HashMap<String, usize>;
static PRE_LOGIN: std::sync::Mutex<Option<Counts>> = std::sync::Mutex::new(None);

/// One connection that has not logged in yet, counted against its address until it logs
/// in or closes. Connections from this machine (no proxy address) are not counted.
struct PreLogin(Option<String>);

impl PreLogin {
    fn take(ip: Option<&str>) -> Option<PreLogin> {
        let Some(ip) = ip.filter(|ip| ip.parse::<std::net::IpAddr>().is_ok_and(|a| !a.is_loopback())) else { return Some(PreLogin(None)) };
        let key = crate::util::addr_key(ip);
        let mut g = PRE_LOGIN.lock().unwrap();
        let n = g.get_or_insert_with(Counts::new).entry(key.clone()).or_insert(0);
        if *n >= PRE_LOGIN_PER_ADDRESS {
            return None;
        }
        *n += 1;
        Some(PreLogin(Some(key)))
    }
}

impl Drop for PreLogin {
    fn drop(&mut self) {
        let Some(key) = self.0.take() else { return };
        let mut g = PRE_LOGIN.lock().unwrap();
        if let Some(m) = g.as_mut() {
            if let Some(n) = m.get_mut(&key) {
                *n -= 1;
                if *n == 0 {
                    m.remove(&key);
                }
            }
        }
    }
}

fn too_many() -> Response {
    use axum::response::IntoResponse;
    axum::http::StatusCode::TOO_MANY_REQUESTS.into_response()
}
const PING_EVERY: Duration = Duration::from_secs(30);

pub async fn handler(ws: WebSocketUpgrade, State(app): State<Arc<App>>, headers: axum::http::HeaderMap, ext: axum::http::Extensions) -> Response {
    let ip = crate::util::client_ip(&headers, &ext);
    let Some(guard) = PreLogin::take(ip.as_deref()) else { return too_many() };
    ws.max_message_size(64 * 1024).max_frame_size(64 * 1024).on_upgrade(move |socket| run(app, socket, false, ip, guard))
}

/// `/ws/game`: for the web pages of external games, from any address. Such a connection
/// can only log in with a game ticket (karar 0043).
pub async fn game_handler(ws: WebSocketUpgrade, State(app): State<Arc<App>>, headers: axum::http::HeaderMap, ext: axum::http::Extensions) -> Response {
    let ip = crate::util::client_ip(&headers, &ext);
    let Some(guard) = PreLogin::take(ip.as_deref()) else { return too_many() };
    ws.max_message_size(16 * 1024).max_frame_size(16 * 1024).on_upgrade(move |socket| run(app, socket, true, None, guard))
}

async fn run(app: Arc<App>, socket: WebSocket, game_page: bool, ip: Option<String>, guard: PreLogin) {
    let mut guard = Some(guard);
    let (mut sink, mut stream) = socket.split();
    let (tx, mut rx) = crate::hub::channel();
    let choked = rx.choked.clone();
    let id = app.hub.register(tx);
    let mut writer = tokio::spawn(async move {
        let mut ping = tokio::time::interval(PING_EVERY);
        ping.tick().await;
        loop {
            tokio::select! {
                out = rx.recv() => match out {
                    Some(Outgoing::Text(t)) => {
                        if sink.send(Message::Text(t)).await.is_err() {
                            break;
                        }
                    }
                    Some(Outgoing::Close) | None => {
                        let _ = sink.send(Message::Close(None)).await;
                        break;
                    }
                },
                _ = ping.tick() => {
                    if sink.send(Message::Ping(Vec::new().into())).await.is_err() {
                        break;
                    }
                }
            }
        }
    });
    let mut conn = Conn::new(id, &app.cfg.limits);
    conn.game_page = game_page;
    conn.ip = ip;
    let started = tokio::time::Instant::now();
    loop {
        let deadline = match (&conn.user, conn.hello) {
            (Some(_), _) => started + Duration::from_secs(u32::MAX as u64),
            (None, false) => started + HELLO_TIMEOUT,
            (None, true) => started + LOGIN_TIMEOUT,
        };
        if conn.user.is_some() {
            drop(guard.take());
        }
        tokio::select! {
            msg = stream.next() => match msg {
                Some(Ok(Message::Text(t))) => api::handle_frame(&app, &mut conn, t.as_str()).await,
                Some(Ok(Message::Binary(_))) => {}
                Some(Ok(Message::Ping(_))) | Some(Ok(Message::Pong(_))) => {}
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
            },
            _ = &mut writer => break,
            // The client stopped reading and its queue is full.
            _ = choked.notified() => break,
            _ = tokio::time::sleep_until(deadline) => break,
        }
    }
    api::disconnect(&app, &mut conn);
    writer.abort();
}
