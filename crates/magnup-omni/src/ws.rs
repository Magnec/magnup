//! A WebSocket to a network's own server (Slack, Discord), over rustls.

use crate::email::{resolve, tls_config, Io};
use std::time::Duration;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::WebSocketStream;

pub use tokio_tungstenite::tungstenite::Message;

pub type Ws = WebSocketStream<Box<dyn Io>>;

/// Connects to `wss://…` (or `ws://…` with `insecure`, for tests). Errors never repeat the
/// address: Slack's holds a ticket.
pub async fn connect(url: &str, insecure: bool) -> Result<Ws, String> {
    let u = url::Url::parse(url).map_err(|_| "WebSocket: bad address".to_string())?;
    let tls = match u.scheme() {
        "wss" => true,
        "ws" if insecure => false,
        _ => return Err("WebSocket: bad address".into()),
    };
    let host = u.host_str().ok_or("WebSocket: bad address")?.to_string();
    let port = u.port_or_known_default().unwrap_or(443);
    let go = async {
        let addr = resolve(&host, port, insecure).await?;
        let tcp = TcpStream::connect(addr).await.map_err(|e| format!("{host}: {e}"))?;
        let _ = tcp.set_nodelay(true);
        let io: Box<dyn Io> = if tls {
            let name = rustls::pki_types::ServerName::try_from(host.clone()).map_err(|_| "WebSocket: bad host name".to_string())?;
            Box::new(tokio_rustls::TlsConnector::from(tls_config()).connect(name, tcp).await.map_err(|e| format!("{host} TLS: {e}"))?)
        } else {
            Box::new(tcp)
        };
        // A large Discord server comes in one message.
        let cfg = WebSocketConfig::default().max_message_size(Some(64 << 20)).max_frame_size(Some(64 << 20));
        let (ws, _) = tokio_tungstenite::client_async_with_config(url, io, Some(cfg)).await.map_err(|e| format!("{host}: {}", brief(&e.to_string())))?;
        Ok(ws)
    };
    tokio::time::timeout(Duration::from_secs(30), go).await.map_err(|_| format!("{host}: timed out"))?
}

fn brief(s: &str) -> String {
    s.chars().take(200).collect()
}
