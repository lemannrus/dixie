//! Enter the Gemini key from a phone: the panel shows a QR code with a one-time
//! link, the phone opens a small form served on the LAN, the key comes back here.
//!
//! The LAN listener exists only while pairing is active (10 min, or until a key
//! is accepted). The link carries a 128-bit random token; anything else is 404.
//! Plain HTTP: the key crosses the local Wi-Fi unencrypted, like any LAN setup page.

use crate::protocol::UiEvent;
use anyhow::{Context, Result};
use axum::{
    extract::{Path, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Form, Router,
};
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{broadcast, mpsc, oneshot};

const LIFETIME: Duration = Duration::from_secs(10 * 60);
/// Checking a key opens a Gemini session (up to ~15 s).
const REPLY_TIMEOUT: Duration = Duration::from_secs(30);

/// A key typed on the phone, on its way to the session. Reply: hint or error text.
pub struct KeyRequest {
    pub key: String,
    pub reply: oneshot::Sender<std::result::Result<String, String>>,
}

#[derive(Clone)]
pub struct Pairing {
    port: u16,
    keys: mpsc::Sender<KeyRequest>,
    events: broadcast::Sender<UiEvent>,
    active: Arc<Mutex<Option<Active>>>,
}

struct Active {
    token: String,
    server: tokio::task::JoinHandle<()>,
}

#[derive(Clone)]
struct PageState {
    token: String,
    keys: mpsc::Sender<KeyRequest>,
    pairing: Pairing,
}

impl Pairing {
    pub fn new(port: u16, keys: mpsc::Sender<KeyRequest>, events: broadcast::Sender<UiEvent>) -> Self {
        Self { port, keys, events, active: Arc::new(Mutex::new(None)) }
    }

    /// Starts (or restarts with a fresh token) and announces the link to UIs.
    pub async fn start(&self) {
        match self.try_start().await {
            Ok(url) => {
                let qr = qr_svg(&url);
                tracing::info!("pairing open on port {} for {} min", self.port, LIFETIME.as_secs() / 60);
                self.emit(UiEvent::Pairing { url: Some(url), qr_svg: qr, error: None });
            }
            Err(e) => {
                tracing::warn!("pairing: {e:#}");
                self.emit(UiEvent::Pairing { url: None, qr_svg: None, error: Some(format!("{e:#}")) });
            }
        }
    }

    pub fn stop(&self) {
        if self.take_active().is_some() {
            tracing::info!("pairing closed");
            self.emit(UiEvent::Pairing { url: None, qr_svg: None, error: None });
        }
    }

    async fn try_start(&self) -> Result<String> {
        self.take_active();
        let ip = lan_ip().context("Deck не в сети: подключись к Wi-Fi")?;
        let token = random_token().context("нет источника случайных чисел")?;
        let listener = tokio::net::TcpListener::bind(SocketAddr::new(IpAddr::from([0, 0, 0, 0]), self.port))
            .await
            .with_context(|| format!("порт {} занят (DIXIE_PAIR_PORT)", self.port))?;

        let state = PageState { token: token.clone(), keys: self.keys.clone(), pairing: self.clone() };
        let app = Router::new().route("/pair/{token}", get(page).post(submit)).with_state(state);
        let server = tokio::spawn(async move {
            if let Err(e) = axum::serve(listener, app).await {
                tracing::warn!("pairing server: {e}");
            }
        });
        *self.active.lock().unwrap() = Some(Active { token: token.clone(), server });

        let me = self.clone();
        let expiring = token.clone();
        tokio::spawn(async move {
            tokio::time::sleep(LIFETIME).await;
            if me.is_current(&expiring) {
                me.stop();
            }
        });
        Ok(format!("http://{ip}:{}/pair/{token}", self.port))
    }

    fn take_active(&self) -> Option<Active> {
        let old = self.active.lock().unwrap().take();
        if let Some(a) = &old {
            a.server.abort();
        }
        old
    }

    fn is_current(&self, token: &str) -> bool {
        self.active.lock().unwrap().as_ref().is_some_and(|a| a.token == token)
    }

    fn emit(&self, ev: UiEvent) {
        let _ = self.events.send(ev);
    }
}

#[derive(serde::Deserialize)]
struct KeyForm {
    key: String,
}

async fn page(State(st): State<PageState>, Path(token): Path<String>) -> Response {
    if !valid(&st, &token) {
        return StatusCode::NOT_FOUND.into_response();
    }
    html(StatusCode::OK, &form_page(None))
}

async fn submit(State(st): State<PageState>, Path(token): Path<String>, Form(form): Form<KeyForm>) -> Response {
    if !valid(&st, &token) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let (reply, answer) = oneshot::channel();
    if st.keys.send(KeyRequest { key: form.key, reply }).await.is_err() {
        return html(StatusCode::SERVICE_UNAVAILABLE, &form_page(Some("Дикси сейчас недоступна, попробуй ещё раз")));
    }
    match tokio::time::timeout(REPLY_TIMEOUT, answer).await {
        Ok(Ok(Ok(hint))) => {
            // Single use: the link dies once a key is in. Respond first, then close.
            let pairing = st.pairing.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(300)).await;
                pairing.stop();
            });
            html(StatusCode::OK, &done_page(&hint))
        }
        Ok(Ok(Err(why))) => html(StatusCode::OK, &form_page(Some(&why))),
        _ => html(StatusCode::GATEWAY_TIMEOUT, &form_page(Some("Google долго не отвечает, попробуй ещё раз"))),
    }
}

fn valid(st: &PageState, token: &str) -> bool {
    // Constant-time compare: the token is the only lock on this page.
    let (a, b) = (st.token.as_bytes(), token.as_bytes());
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0 && st.pairing.is_current(token)
}

fn html(status: StatusCode, body: &str) -> Response {
    (
        status,
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
            (header::REFERRER_POLICY, "no-referrer"),
            (header::X_FRAME_OPTIONS, "DENY"),
        ],
        body.to_owned(),
    )
        .into_response()
}

const STYLE: &str = "body{font-family:system-ui,sans-serif;background:#12141c;color:#e8e8f0;margin:0;padding:24px;\
line-height:1.45}main{max-width:440px;margin:0 auto}h1{font-size:22px;color:#ffb347}a{color:#7cc4ff}\
ol{padding-left:20px}input{width:100%;box-sizing:border-box;font-size:16px;padding:12px;border-radius:10px;\
border:1px solid #444;background:#1d2030;color:#fff}button{margin-top:12px;width:100%;font-size:17px;padding:12px;\
border:0;border-radius:10px;background:#b07cff;color:#fff}.err{color:#ff8b97}.ok{font-size:18px;color:#7dffb0}";

fn shell(body: &str) -> String {
    format!(
        "<!doctype html><html lang=\"ru\"><head><meta charset=\"utf-8\">\
<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
<meta name=\"referrer\" content=\"no-referrer\"><title>Дикси: ключ Gemini</title>\
<style>{STYLE}</style></head><body><main>{body}</main></body></html>"
    )
}

fn form_page(error: Option<&str>) -> String {
    let error = error.map(|e| format!("<p class=\"err\">⚠ {}</p>", escape(e))).unwrap_or_default();
    shell(&format!(
        "<h1>Ключ Gemini для Дикси</h1>\
<ol><li>Открой <a href=\"https://aistudio.google.com/apikey\" target=\"_blank\" rel=\"noreferrer\">aistudio.google.com/apikey</a> \
и войди в Google-аккаунт</li><li>Нажми «Create API key» и скопируй ключ</li><li>Вставь его сюда</li></ol>\
{error}<form method=\"post\"><input name=\"key\" type=\"password\" autocomplete=\"off\" autocapitalize=\"off\" \
spellcheck=\"false\" placeholder=\"AIza… или AQ.…\" required autofocus>\
<button type=\"submit\">Отправить на Deck</button></form>\
<p style=\"opacity:.6;font-size:13px\">Ключ уйдёт только на твой Deck по домашней сети. Ссылка одноразовая.</p>"
    ))
}

fn done_page(hint: &str) -> String {
    shell(&format!(
        "<h1>Готово</h1><p class=\"ok\">✓ Ключ {} принят.</p><p>Можно закрыть страницу и вернуться к Deck.</p>",
        escape(hint)
    ))
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn qr_svg(url: &str) -> Option<String> {
    let code = qrcode::QrCode::new(url.as_bytes()).ok()?;
    Some(
        code.render::<qrcode::render::svg::Color>()
            .min_dimensions(200, 200)
            .quiet_zone(true)
            .build(),
    )
}

/// Address other devices on the LAN reach us at. Connecting a UDP socket sends
/// nothing; it only makes the OS pick the outgoing interface.
fn lan_ip() -> Option<IpAddr> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    let ip = sock.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
}

fn random_token() -> Result<String> {
    use std::io::Read;
    let mut bytes = [0u8; 16];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_is_random_hex() {
        let a = random_token().unwrap();
        assert_eq!(a.len(), 32);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, random_token().unwrap());
    }

    #[test]
    fn pages_escape_untrusted_text() {
        assert!(form_page(Some("<script>")).contains("&lt;script&gt;"));
        assert!(done_page("…<b>").contains("…&lt;b&gt;"));
    }

    #[test]
    fn qr_renders_svg() {
        assert!(qr_svg("http://192.168.1.2:7778/pair/abc").unwrap().contains("<svg"));
    }
}
