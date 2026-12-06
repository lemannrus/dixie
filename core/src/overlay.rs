//! In-game overlay (Steam Deck Gaming Mode): Dixie's portrait in a screen corner
//! while she is listening / thinking / speaking.
//!
//! Same mechanism as MangoHud's mangoapp: a transparent 32-bit X11 window on
//! gamescope's Xwayland (:0) flagged GAMESCOPE_EXTERNAL_OVERLAY, which gamescope
//! composites above the game without giving it focus. The portrait layers
//! (ui/public/avatar) are composited here in software: a few small layers at
//! 30 fps, only while visible.

use crate::protocol::{AvatarState, UiEvent};
use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, watch};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{self, ConnectionExt as _};
use x11rb::wrapper::ConnectionExt as _;

const FPS: u64 = 30;
/// Stay on screen this long after Dixie goes idle.
const LINGER: Duration = Duration::from_secs(4);
const FADE: f32 = 0.2; // seconds
const MARGIN: i16 = 16;
/// Layer pixel size and the cybernetic eye centre in layer pixels (see ui/src/avatar.ts).
const SRC: f32 = 640.0;
const EYE: (f32, f32) = (404.0, 212.0);
/// Strongest blend of the wide-open mouth.
const MAX_OPEN: f32 = 0.35;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Corner {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "top-left" => Some(Self::TopLeft),
            "top-right" => Some(Self::TopRight),
            "bottom-left" => Some(Self::BottomLeft),
            "bottom-right" => Some(Self::BottomRight),
            _ => None,
        }
    }
    fn from_u8(v: u8) -> Self {
        [Self::TopLeft, Self::TopRight, Self::BottomLeft, Self::BottomRight][(v & 3) as usize]
    }
}

/// Runtime settings and live input shared with the render thread.
#[derive(Clone)]
pub struct Control(Arc<Shared>);

struct Shared {
    enabled: AtomicBool,
    corner: AtomicU8,
    state: AtomicU8,
    level: AtomicU32,
}

const STATES: [AvatarState; 7] = [
    AvatarState::Connecting,
    AvatarState::Idle,
    AvatarState::Listening,
    AvatarState::Thinking,
    AvatarState::Looking,
    AvatarState::Speaking,
    AvatarState::Error,
];

impl Control {
    pub fn new(enabled: bool, corner: Corner) -> Self {
        Self(Arc::new(Shared {
            enabled: AtomicBool::new(enabled),
            corner: AtomicU8::new(corner as u8),
            state: AtomicU8::new(0),
            level: AtomicU32::new(0),
        }))
    }
    pub fn set(&self, enabled: bool, corner: Corner) {
        self.0.enabled.store(enabled, Relaxed);
        self.0.corner.store(corner as u8, Relaxed);
    }
    fn state(&self) -> AvatarState {
        STATES[self.0.state.load(Relaxed) as usize % STATES.len()]
    }
    fn set_state(&self, s: AvatarState) {
        let i = STATES.iter().position(|&x| x == s).unwrap_or(0);
        self.0.state.store(i as u8, Relaxed);
    }
    fn level(&self) -> f32 {
        f32::from_bits(self.0.level.load(Relaxed))
    }
}

/// Start the overlay (Linux only). Follows avatar state and voice loudness;
/// waits for gamescope if it isn't running (Desktop Mode) and retries.
pub fn spawn(
    control: Control,
    assets: PathBuf,
    size: u32,
    mut state: watch::Receiver<AvatarState>,
    mut events: broadcast::Receiver<UiEvent>,
) {
    if !cfg!(target_os = "linux") {
        return;
    }
    let feed = control.clone();
    tokio::spawn(async move {
        loop {
            tokio::select! {
                r = state.changed() => {
                    if r.is_err() { return; }
                    feed.set_state(*state.borrow_and_update());
                }
                ev = events.recv() => match ev {
                    Ok(UiEvent::Level { value }) => feed.0.level.store(value.to_bits(), Relaxed),
                    Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => return,
                },
            }
        }
    });
    let _ = std::thread::Builder::new().name("overlay".into()).spawn(move || {
        let layers = match Layers::load(&assets, size as usize) {
            Ok(l) => l,
            Err(e) => {
                tracing::warn!("overlay disabled: {e:#}");
                return;
            }
        };
        let display = std::env::var("DIXIE_OVERLAY_DISPLAY").unwrap_or_else(|_| ":0".into());
        let mut announced = false;
        loop {
            match run(&display, &control, &layers) {
                Ok(()) => {}
                Err(e) if !announced => {
                    tracing::info!("overlay: {e:#}");
                    announced = true;
                }
                Err(e) => tracing::warn!("overlay: {e:#}"),
            }
            std::thread::sleep(Duration::from_secs(10));
        }
    });
}

/// One X connection lifetime; returns when the X server goes away.
fn run(dpy: &str, control: &Control, layers: &Layers) -> Result<()> {
    let (conn, screen_num) = x11rb::connect(Some(dpy)).context("connect to X")?;
    let screen = conn.setup().roots[screen_num].clone();
    let atom = |name: &str, only_if_exists: bool| -> Result<u32> {
        Ok(conn.intern_atom(only_if_exists, name.as_bytes())?.reply()?.atom)
    };
    // Only under gamescope: on a desktop X server this would be a plain window.
    let focused = atom("GAMESCOPE_FOCUSED_APP", true)?;
    if focused == 0
        || conn.get_property(false, screen.root, focused, xproto::AtomEnum::ANY, 0, 1)?.reply()?.value.is_empty()
    {
        bail!("{dpy} is not gamescope");
    }
    let visual = screen
        .allowed_depths
        .iter()
        .filter(|d| d.depth == 32)
        .flat_map(|d| d.visuals.iter())
        .find(|v| v.class == xproto::VisualClass::TRUE_COLOR)
        .context("no 32-bit visual")?
        .visual_id;

    let cmap = conn.generate_id()?;
    conn.create_colormap(xproto::ColormapAlloc::NONE, cmap, screen.root, visual)?;
    let win = conn.generate_id()?;
    let (sw, sh) = (screen.width_in_pixels, screen.height_in_pixels);
    conn.create_window(
        32,
        win,
        screen.root,
        0,
        0,
        sw,
        sh,
        0,
        xproto::WindowClass::INPUT_OUTPUT,
        visual,
        &xproto::CreateWindowAux::new().background_pixel(0).border_pixel(0).colormap(cmap),
    )?;
    let overlay = atom("GAMESCOPE_EXTERNAL_OVERLAY", false)?;
    let no_focus = atom("GAMESCOPE_NO_FOCUS", false)?;
    conn.change_property32(xproto::PropMode::REPLACE, win, overlay, xproto::AtomEnum::CARDINAL, &[1])?;
    conn.change_property32(xproto::PropMode::REPLACE, win, no_focus, xproto::AtomEnum::CARDINAL, &[1])?;
    conn.change_property8(
        xproto::PropMode::REPLACE,
        win,
        xproto::AtomEnum::WM_NAME,
        xproto::AtomEnum::STRING,
        b"dixie overlay",
    )?;
    let gc = conn.generate_id()?;
    conn.create_gc(gc, win, &xproto::CreateGCAux::new())?;
    conn.flush()?;
    tracing::info!("overlay ready on {dpy} ({sw}x{sh})");

    let s = layers.size;
    let mut r = Renderer::new(s);
    let mut mapped = false;
    let mut fade = 0.0f32;
    let mut last_active = Instant::now() - LINGER;
    let mut last_corner = None;
    let mut buf = vec![0u8; s * s * 4];
    let frame = Duration::from_millis(1000 / FPS);
    let start = Instant::now();
    loop {
        let tick = Instant::now();
        let state = control.state();
        if matches!(
            state,
            AvatarState::Listening | AvatarState::Thinking | AvatarState::Looking | AvatarState::Speaking
        ) {
            last_active = tick;
        }
        let want = control.0.enabled.load(Relaxed) && last_active.elapsed() < LINGER;
        let step = 1.0 / (FADE * FPS as f32);
        fade = (fade + if want { step } else { -step }).clamp(0.0, 1.0);

        if fade == 0.0 {
            if mapped {
                tracing::debug!("overlay: hide");
                // gamescope keeps compositing the last committed buffer of an
                // external overlay after unmap, so the faint last fade frame stayed
                // on screen. Commit a fully transparent frame first, then unmap.
                buf.fill(0);
                if let Some(c) = last_corner {
                    let (x, y) = position(c, sw, sh, s as u16);
                    conn.put_image(xproto::ImageFormat::Z_PIXMAP, win, gc, s as u16, s as u16, x, y, 0, 32, &buf)?;
                }
                conn.clear_area(false, win, 0, 0, 0, 0)?;
                conn.get_input_focus()?.reply()?; // round trip: X has processed the clear
                std::thread::sleep(Duration::from_millis(100)); // let gamescope pick it up
                conn.unmap_window(win)?;
                conn.flush()?;
                mapped = false;
            }
            // Cheap idle poll; also notices a dead X server.
            conn.get_input_focus()?.reply()?;
            std::thread::sleep(Duration::from_millis(100));
            continue;
        }
        let first = !mapped;
        if !mapped {
            tracing::debug!("overlay: show ({state:?})");
            conn.map_window(win)?;
            mapped = true;
            last_corner = None;
        }
        let corner = Corner::from_u8(control.0.corner.load(Relaxed));
        if last_corner != Some(corner) {
            conn.clear_area(false, win, 0, 0, 0, 0)?;
            last_corner = Some(corner);
        }
        let (x, y) = position(corner, sw, sh, s as u16);

        r.draw(layers, state, control.level(), start.elapsed().as_secs_f32(), fade, &mut buf);
        let put = conn.put_image(xproto::ImageFormat::Z_PIXMAP, win, gc, s as u16, s as u16, x, y, 0, 32, &buf)?;
        if first {
            // Surface X errors (they are otherwise asynchronous and silent).
            put.check().context("put_image")?;
        }
        conn.flush()?;
        if let Some(rest) = frame.checked_sub(tick.elapsed()) {
            std::thread::sleep(rest);
        }
    }
}

fn position(corner: Corner, sw: u16, sh: u16, s: u16) -> (i16, i16) {
    let right = sw as i16 - s as i16 - MARGIN;
    let bottom = sh as i16 - s as i16 - MARGIN;
    match corner {
        Corner::TopLeft => (MARGIN, MARGIN),
        Corner::TopRight => (right, MARGIN),
        Corner::BottomLeft => (MARGIN, bottom),
        Corner::BottomRight => (right, bottom),
    }
}

/// Premultiplied RGBA, 0..1.
type Px = [f32; 4];

struct Layers {
    size: usize,
    base: Vec<Px>,
    mouth_half: Vec<Px>,
    mouth_open: Vec<Px>,
    eyes_closed: Vec<Px>,
    glow: Vec<Px>,
    /// Rounded-corner coverage times vignette darkening, per pixel.
    mask: Vec<f32>,
    vignette: Vec<f32>,
    /// Border ring coverage.
    ring: Vec<f32>,
}

impl Layers {
    fn load(dir: &Path, size: usize) -> Result<Self> {
        let load = |name: &str| -> Result<Vec<Px>> {
            let path = dir.join(format!("{name}.webp"));
            let img = image::open(&path).with_context(|| format!("load {}", path.display()))?.to_rgba8();
            let img = image::imageops::resize(&img, size as u32, size as u32, image::imageops::FilterType::Lanczos3);
            Ok(img
                .pixels()
                .map(|p| {
                    let a = p[3] as f32 / 255.0;
                    [p[0] as f32 / 255.0 * a, p[1] as f32 / 255.0 * a, p[2] as f32 / 255.0 * a, a]
                })
                .collect())
        };
        let (mut mask, mut vignette, mut ring) = (vec![0.0; size * size], vec![0.0; size * size], vec![0.0; size * size]);
        let n = size as f32;
        let radius = n * 0.08;
        for y in 0..size {
            for x in 0..size {
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                // Signed distance to a rounded square (negative inside).
                let qx = (fx - n / 2.0).abs() - (n / 2.0 - radius);
                let qy = (fy - n / 2.0).abs() - (n / 2.0 - radius);
                let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - radius;
                let i = y * size + x;
                mask[i] = (0.5 - outside).clamp(0.0, 1.0);
                ring[i] = (1.0 - (outside + 1.5).abs() / 1.5).clamp(0.0, 1.0);
                let d = ((fx - n / 2.0).powi(2) + (fy - n / 2.0).powi(2)).sqrt() / (n / 2.0);
                vignette[i] = 1.0 - ((d - 0.6) / 0.55).clamp(0.0, 1.0) * 0.8;
            }
        }
        Ok(Self {
            size,
            base: load("base")?,
            mouth_half: load("mouth-half")?,
            mouth_open: load("mouth-open")?,
            eyes_closed: load("eyes-closed")?,
            glow: load("glow")?,
            mask,
            vignette,
            ring,
        })
    }
}

fn tint(state: AvatarState) -> [f32; 3] {
    let hex: u32 = match state {
        AvatarState::Connecting => 0x8a8f98,
        AvatarState::Idle => 0xffb347,
        AvatarState::Listening => 0x3ff0ff,
        AvatarState::Thinking => 0xc77dff,
        AvatarState::Looking => 0xfff27a,
        AvatarState::Speaking => 0xff9a3c,
        AvatarState::Error => 0xff3355,
    };
    [((hex >> 16) & 255) as f32 / 255.0, ((hex >> 8) & 255) as f32 / 255.0, (hex & 255) as f32 / 255.0]
}

/// Animation state between frames (mirrors ui/src/avatar.ts, minus glitch/scanner).
struct Renderer {
    px: Vec<Px>,
    mouth: f32,
    glow: f32,
    next_blink: f32,
    blink_start: Option<f32>,
    rng: u32,
}

impl Renderer {
    fn new(size: usize) -> Self {
        Self { px: vec![[0.0; 4]; size * size], mouth: 0.0, glow: 0.3, next_blink: 2.5, blink_start: None, rng: 0x9e37_79b9 }
    }

    fn rand(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng % 10_000) as f32 / 10_000.0
    }

    fn draw(&mut self, l: &Layers, state: AvatarState, level: f32, t: f32, fade: f32, out: &mut [u8]) {
        let speaking = state == AvatarState::Speaking;
        let target = if speaking { level.clamp(0.0, 1.0) } else { 0.0 };
        self.mouth += (target - self.mouth) * if target > self.mouth { 0.5 } else { 0.3 };
        let half = (self.mouth * 2.0).clamp(0.0, 1.0);
        let open = ((self.mouth - 0.7) * 1.6).clamp(0.0, 1.0) * MAX_OPEN;

        if self.blink_start.is_none() && t > self.next_blink {
            self.blink_start = Some(t);
        }
        let mut blink = 0.0;
        if let Some(b) = self.blink_start {
            let p = (t - b) / 0.15;
            if p >= 1.0 {
                self.blink_start = None;
                self.next_blink = t + 2.5 + self.rand() * 3.5;
            } else {
                blink = 1.0 - (p * 2.0 - 1.0).abs();
            }
        }

        let glow_target = match state {
            AvatarState::Speaking => 0.35 + self.mouth * 1.1,
            AvatarState::Listening => 0.55 + (t * 5.0).sin() * 0.25,
            AvatarState::Thinking => 0.3 + if self.rand() < 0.15 { 0.5 } else { 0.0 },
            AvatarState::Looking => 0.7,
            AvatarState::Error | AvatarState::Connecting => 0.05,
            AvatarState::Idle => 0.3 + (t * 1.4).sin() * 0.08,
        };
        self.glow += (glow_target - self.glow) * 0.35;
        let tint = tint(state);
        let ring_alpha = if state == AvatarState::Listening { 0.6 + (t * 5.0).sin() * 0.3 } else { 0.45 };
        let thinking_dim = if state == AvatarState::Thinking { 0.9 + (t * 6.0).sin() * 0.06 } else { 1.0 };

        let s = l.size;
        let (ex, ey) = (EYE.0 / SRC * s as f32, EYE.1 / SRC * s as f32);
        let er = 26.0 / SRC * s as f32;
        let eye_alpha = (0.25 + self.glow * 0.5).clamp(0.0, 1.0);

        for i in 0..s * s {
            let mut p = l.base[i];
            over(&mut p, l.mouth_half[i], half);
            over(&mut p, l.mouth_open[i], open);
            over(&mut p, l.eyes_closed[i], blink);
            add(&mut p, l.glow[i], self.glow.min(2.0));
            let (x, y) = ((i % s) as f32, (i / s) as f32);
            let d = ((x - ex).powi(2) + (y - ey).powi(2)).sqrt() / er;
            if d < 1.0 {
                let k = (1.0 - d) * eye_alpha;
                for c in 0..3 {
                    p[c] += tint[c] * k;
                }
            }
            let v = l.vignette[i] * thinking_dim;
            for c in p.iter_mut().take(3) {
                *c *= v;
            }
            let rk = l.ring[i] * ring_alpha;
            for c in 0..3 {
                p[c] = p[c] * (1.0 - rk) + tint[c] * rk;
            }
            let a = l.mask[i] * fade;
            self.px[i] = [p[0] * a, p[1] * a, p[2] * a, p[3].max(rk) * a];
        }
        // X ZPixmap depth 32: little-endian 0xAARRGGBB -> bytes B, G, R, A (premultiplied).
        for (o, p) in out.chunks_exact_mut(4).zip(&self.px) {
            let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            o[0] = q(p[2]);
            o[1] = q(p[1]);
            o[2] = q(p[0]);
            o[3] = q(p[3]);
        }
    }
}

/// Source-over with extra opacity (premultiplied).
fn over(dst: &mut Px, src: Px, opacity: f32) {
    if opacity <= 0.0 || src[3] <= 0.0 {
        return;
    }
    let k = 1.0 - src[3] * opacity;
    for c in 0..4 {
        dst[c] = src[c] * opacity + dst[c] * k;
    }
}

/// Additive light (premultiplied colour scaled by intensity).
fn add(dst: &mut Px, src: Px, intensity: f32) {
    if src[3] <= 0.0 {
        return;
    }
    for c in 0..3 {
        dst[c] += src[c] * intensity;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_stay_on_screen() {
        assert_eq!(position(Corner::TopRight, 1280, 800, 180), (1280 - 180 - 16, 16));
        assert_eq!(position(Corner::BottomLeft, 1280, 800, 180), (16, 800 - 180 - 16));
        assert_eq!(Corner::parse("bottom-right"), Some(Corner::BottomRight));
        assert_eq!(Corner::from_u8(Corner::TopLeft as u8), Corner::TopLeft);
    }

    #[test]
    fn over_and_add_blend() {
        let mut p = [0.0, 0.0, 1.0, 1.0];
        over(&mut p, [1.0, 0.0, 0.0, 1.0], 0.5);
        assert!((p[0] - 0.5).abs() < 1e-6 && (p[2] - 0.5).abs() < 1e-6 && (p[3] - 1.0).abs() < 1e-6);
        add(&mut p, [0.2, 0.2, 0.2, 1.0], 1.0);
        assert!((p[1] - 0.2).abs() < 1e-6);
    }
}
