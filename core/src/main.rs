mod aec;
mod brave;
mod deck;
mod avatars;
mod apikey;
mod audio;
mod config;
mod game;
mod gameinfo;
mod language;
mod memory;
mod overlay;
mod i18n;
mod pairing;
mod personality;
mod gemini;
mod protocol;
mod ptt_hid;
mod resample;
mod screenshot;
mod server;
mod session;
mod voice;
mod steam;
mod wake;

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

    if std::env::args().any(|a| a == "--wake-test") {
        return wake_test().await;
    }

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
    let (language_tx, language_rx) = watch::channel(cfg.language);
    let (voice_tx, voice_rx) = watch::channel(cfg.voice.clone());
    let (personality_tx, personality_rx) = watch::channel(cfg.personality);
    let (key_tx, key_rx) = watch::channel(cfg.api_key.as_deref().map(apikey::hint));
    if cfg.api_key.is_none() {
        tracing::warn!("no Gemini API key yet: enter it in the Decky panel or set GEMINI_API_KEY in .env");
    }
    let (key_req_tx, key_req_rx) = mpsc::channel(4);
    let pairing = pairing::Pairing::new(cfg.pair_port, key_req_tx, events.clone());
    let game_rx = game::spawn_watcher();
    let avatars = cfg.avatar_library();
    let avatar = avatars.pick(&cfg.avatar);
    match &avatar {
        Some(p) if p.id != cfg.avatar => tracing::warn!("avatar `{}` not found, using `{}`", cfg.avatar, p.id),
        Some(p) => tracing::info!("avatar: {}", p.id),
        None => tracing::warn!("no avatar packs in {}/avatars: the overlay stays off", cfg.ui_dir.display()),
    }
    let (avatar_tx, avatar_rx) = watch::channel(avatar.as_ref().map(|p| p.id.clone()));
    let overlay = overlay::Control::new(cfg.overlay, cfg.overlay_corner);
    overlay.set_avatar(avatar);
    overlay::spawn(overlay.clone(), cfg.overlay_size, state_rx.clone(), events.subscribe());
    let ptt_selection = ptt_hid::PttSelection::new(cfg.ptt_button);
    ptt_hid::spawn(ptt_selection.clone(), cmd_tx.clone());

    let hub = server::Hub {
        events: events.clone(),
        state: state_rx,
        commands: cmd_tx,
        mode: mode_rx,
        game: game_rx.clone(),
        spoilers: spoilers_rx,
        language: language_rx,
        key: key_rx,
        voice: voice_rx,
        personality: personality_rx,
        avatar: avatar_rx,
        avatars: avatars.clone(),
        allowed_origins: Arc::new(server::allowed_origins(cfg.listen_addr, &cfg.allowed_origins)),
        model: cfg.model.clone(),
    };
    let server = tokio::spawn(server::serve(cfg.listen_addr, cfg.ui_dir.clone(), hub));
    let session = session::Session::new(
        cfg,
        audio,
        events,
        state_tx,
        session::Controls {
            mode_tx,
            spoilers_tx,
            language_tx,
            voice_tx,
            personality_tx,
            key_tx,
            game_rx,
            ptt_selection,
            overlay,
            avatar_tx,
            avatars,
        },
        cmd_rx,
        mic_rx,
        session::KeySources { pairing, requests: key_req_rx },
    );

    tokio::select! {
        res = server => res??,
        _ = session.run() => {}
        _ = tokio::signal::ctrl_c() => tracing::info!("bye"),
    }
    Ok(())
}

/// `pw-record --rate 16000 --channels 1 --format s16 - | dixie --wake-test`:
/// print every wake word detection (tuning / CPU measurement).
async fn wake_test() -> Result<()> {
    use std::io::Read;
    let dir = std::env::var("DIXIE_WAKE_MODEL").unwrap_or_else(|_| "models/kws-ru".into());
    let threshold = std::env::var("DIXIE_WAKE_THRESHOLD").ok().and_then(|s| s.parse().ok()).unwrap_or(0.25);
    let (hits_tx, mut hits) = mpsc::channel(8);
    let wake = wake::Wake::spawn(std::path::Path::new(&dir), threshold, hits_tx)?;
    let start = std::time::Instant::now();
    tokio::spawn(async move {
        while hits.recv().await.is_some() {
            println!("{:7.2}s  ДИКСИ", start.elapsed().as_secs_f32());
        }
    });
    tokio::task::spawn_blocking(move || {
        let mut stdin = std::io::stdin().lock();
        let mut head = [0u8; 24];
        if stdin.read_exact(&mut head).is_err() {
            return;
        }
        let mut buf = [0u8; 1600];
        // Not an AU header: those 24 bytes were audio already.
        if &head[..4] != b".snd" {
            wake.feed(&head.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect::<Vec<_>>());
        }
        while stdin.read_exact(&mut buf).is_ok() {
            // Files arrive faster than real time; feed() drops audio when the detector lags.
            std::thread::sleep(std::time::Duration::from_millis(5));
            wake.feed(&buf.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect::<Vec<_>>());
        }
    })
    .await?;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    Ok(())
}
