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
    response::IntoResponse,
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

async fn ws_handler(ws: WebSocketUpgrade, State(hub): State<Hub>) -> impl IntoResponse {
    ws.on_upgrade(move |socket| client(socket, hub))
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
