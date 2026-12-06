mod audio;
mod config;
mod game;
mod gemini;
mod protocol;
mod ptt_hid;
mod resample;
mod screenshot;
mod server;
mod session;

use anyhow::Result;
use std::sync::Arc;
use tokio::sync::{broadcast, mpsc, watch};

#[tokio::main]
async fn main() -> Result<()> {
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,dixie=debug".into()),
        )
        .init();
    // ring keeps cross-compiling for the Steam Deck simple (no cmake/aws-lc).
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();

    let cfg = Arc::new(config::Config::from_env()?);
    tracing::info!(
        "Dixie starting: model={}, mode={}, half_duplex={}",
        cfg.model,
        cfg.mode.as_str(),
        cfg.half_duplex
    );

    let (mic_tx, mic_rx) = mpsc::channel(64);
    let audio = audio::AudioHandle::start(mic_tx)?;

    let (events, _) = broadcast::channel(512);
    let (state_tx, state_rx) = watch::channel(protocol::AvatarState::Connecting);
    let (cmd_tx, cmd_rx) = mpsc::channel(32);
    let (mode_tx, mode_rx) = watch::channel(cfg.mode);
    let (spoilers_tx, spoilers_rx) = watch::channel(cfg.spoilers);
    let game_rx = game::spawn_watcher();
    let ptt_selection = ptt_hid::PttSelection::new(cfg.ptt_button);
    ptt_hid::spawn(ptt_selection.clone(), cmd_tx.clone());

    let hub = server::Hub {
        events: events.clone(),
        state: state_rx,
        commands: cmd_tx,
        mode: mode_rx,
        game: game_rx.clone(),
        spoilers: spoilers_rx,
        model: cfg.model.clone(),
    };
    let server = tokio::spawn(server::serve(cfg.listen_addr, cfg.ui_dir.clone(), hub));
    let session = session::Session::new(
        cfg,
        audio,
        events,
        state_tx,
        session::Controls { mode_tx, spoilers_tx, game_rx, ptt_selection },
        cmd_rx,
        mic_rx,
    );

    tokio::select! {
        res = server => res??,
        _ = session.run() => {}
        _ = tokio::signal::ctrl_c() => tracing::info!("bye"),
    }
    Ok(())
}
