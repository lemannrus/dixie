//! Local HTTP server: serves the avatar UI and a WebSocket for events/commands.

use crate::config::TalkMode;
use crate::game::{Game, Spoilers};
use crate::protocol::{AvatarState, UiCommand, UiEvent};
use anyhow::{Context, Result};
use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        State,
    },
    http::{header::ORIGIN, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use futures_util::{SinkExt, StreamExt};
use std::{net::SocketAddr, path::PathBuf};
use tokio::sync::{broadcast, mpsc, watch};
use tower_http::services::{ServeDir, ServeFile};

#[derive(Clone)]
pub struct Hub {
    pub events: broadcast::Sender<UiEvent>,
    pub state: watch::Receiver<AvatarState>,
    pub commands: mpsc::Sender<UiCommand>,
    pub mode: watch::Receiver<TalkMode>,
    pub game: watch::Receiver<Option<Game>>,
    pub spoilers: watch::Receiver<Spoilers>,
    pub language: watch::Receiver<crate::language::Language>,
    /// Hint (`…abcd`) of the Gemini key in use, None = no key.
    pub key: watch::Receiver<Option<String>>,
    pub voice: watch::Receiver<Option<String>>,
    pub model: String,
    /// Browser origins allowed to open /ws (see `origin_allowed`).
    pub allowed_origins: std::sync::Arc<Vec<String>>,
}

/// The Decky plugin runs inside Steam's UI, served from this origin.
const STEAM_UI_ORIGIN: &str = "https://steamloopback.host";
/// `npm run dev` in ui/ (Vite proxies /ws and keeps the page's Origin).
const VITE_DEV_PORT: u16 = 5173;

/// Origins that may talk to the core: Steam's UI (Decky plugin), the core's own
/// page, the Vite dev server, plus `extra` (DIXIE_ALLOWED_ORIGINS).
pub fn allowed_origins(addr: SocketAddr, extra: &[String]) -> Vec<String> {
    let mut v = vec![STEAM_UI_ORIGIN.to_owned()];
    for port in [addr.port(), VITE_DEV_PORT] {
        v.push(format!("http://127.0.0.1:{port}"));
        v.push(format!("http://localhost:{port}"));
    }
    if !addr.ip().is_loopback() && !addr.ip().is_unspecified() {
        v.push(format!("http://{addr}"));
    }
    v.extend(extra.iter().map(|o| o.trim_end_matches('/').to_owned()));
    v
}

/// Browsers always send Origin on a WebSocket handshake, and any web page could
/// otherwise reach ws://127.0.0.1:7777 and read screenshots/transcripts or swap
/// the key. No Origin = not a browser (a local tool), which could reach the
/// machine anyway.
fn origin_allowed(headers: &HeaderMap, allowed: &[String]) -> Result<(), String> {
    let Some(origin) = headers.get(ORIGIN) else { return Ok(()) };
    let origin = origin.to_str().unwrap_or("<non-ascii>");
    if allowed.iter().any(|a| a.eq_ignore_ascii_case(origin)) {
        Ok(())
    } else {
        Err(origin.to_owned())
    }
}

pub async fn serve(addr: SocketAddr, ui_dir: PathBuf, hub: Hub) -> Result<()> {
    if !ui_dir.join("index.html").exists() {
        tracing::warn!(
            "UI not found at {} — run `npm run build` in ui/ (or use `npm run dev`)",
            ui_dir.display()
        );
    }
    let index = ServeFile::new(ui_dir.join("index.html"));
    let app = Router::new()
        .route("/ws", get(ws_handler))
        .fallback_service(ServeDir::new(&ui_dir).not_found_service(index))
        .with_state(hub);

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .with_context(|| format!("cannot bind {addr}"))?;
    tracing::info!("UI: http://{addr}");
    axum::serve(listener, app).await.context("UI server crashed")
}

async fn ws_handler(ws: WebSocketUpgrade, headers: HeaderMap, State(hub): State<Hub>) -> Response {
    if let Err(origin) = origin_allowed(&headers, &hub.allowed_origins) {
        tracing::warn!("rejected WebSocket from origin {origin} (add it to DIXIE_ALLOWED_ORIGINS if it's yours)");
        return (StatusCode::FORBIDDEN, "origin not allowed").into_response();
    }
    ws.on_upgrade(move |socket| client(socket, hub)).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_origin(o: &str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert(ORIGIN, o.parse().unwrap());
        h
    }

    #[test]
    fn origin_policy() {
        let allowed = allowed_origins("127.0.0.1:7777".parse().unwrap(), &["https://my.ui/".into()]);
        assert!(origin_allowed(&HeaderMap::new(), &allowed).is_ok());
        for ok in ["https://steamloopback.host", "http://127.0.0.1:7777", "http://localhost:7777", "http://localhost:5173", "https://my.ui"] {
            assert!(origin_allowed(&with_origin(ok), &allowed).is_ok(), "{ok}");
        }
        for bad in ["https://evil.example", "http://127.0.0.1:8080", "null", "https://steamloopback.host.evil.example"] {
            assert_eq!(origin_allowed(&with_origin(bad), &allowed), Err(bad.to_owned()), "{bad}");
        }
    }
}

async fn send_event(tx: &mut futures_util::stream::SplitSink<WebSocket, Message>, ev: &UiEvent) -> bool {
    let json = serde_json::to_string(ev).expect("UiEvent serializes");
    tx.send(Message::Text(json.into())).await.is_ok()
}

async fn client(socket: WebSocket, hub: Hub) {
    let (mut tx, mut rx) = socket.split();
    let mut events = hub.events.subscribe();

    let hello = UiEvent::Hello {
        mode: hub.mode.borrow().as_str().into(),
        model: hub.model.clone(),
        game: hub.game.borrow().as_ref().map(|g| g.name.clone()),
        spoilers: hub.spoilers.borrow().as_str().into(),
        language: hub.language.borrow().as_str().into(),
        voice: hub.voice.borrow().clone(),
    };
    let current = *hub.state.borrow();
    let hint = hub.key.borrow().clone();
    let key = UiEvent::ApiKey { set: hint.is_some(), hint, error: None };
    if !send_event(&mut tx, &hello).await
        || !send_event(&mut tx, &UiEvent::State { state: current }).await
        || !send_event(&mut tx, &key).await
    {
        return;
    }

    let forward = tokio::spawn(async move {
        loop {
            match events.recv().await {
                Ok(ev) => {
                    if !send_event(&mut tx, &ev).await {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    });

    while let Some(Ok(msg)) = rx.next().await {
        match msg {
            Message::Text(text) => match serde_json::from_str::<UiCommand>(text.as_str()) {
                Ok(cmd) => {
                    if hub.commands.send(cmd).await.is_err() {
                        break;
                    }
                }
                // Don't echo a malformed set_api_key (with the key in it) into the log.
                Err(e) if text.contains("api_key") => tracing::warn!("bad UI command: {e}"),
                Err(e) => tracing::warn!("bad UI command {text}: {e}"),
            },
            Message::Close(_) => break,
            _ => {}
        }
    }
    forward.abort();
}
