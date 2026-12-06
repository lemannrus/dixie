//! Screen capture via external commands, then downscale + JPEG encode.

use crate::config::Config;
use anyhow::{bail, Context, Result};
use image::imageops::FilterType;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

fn default_commands() -> Vec<&'static str> {
    if cfg!(target_os = "macos") {
        vec!["screencapture -x -t png {out}"]
    } else {
        // Steam Deck Gaming Mode: ask the gamescope compositor directly (fails fast
        // in Desktop Mode, where no gamescope socket exists). Desktop Mode is KDE.
        vec![
            "GAMESCOPE_WAYLAND_DISPLAY=${GAMESCOPE_WAYLAND_DISPLAY:-gamescope-0} timeout 8 gamescopectl screenshot {out}",
            "spectacle -b -n -f -o {out}",
            "grim {out}",
            "gnome-screenshot -f {out}",
            "import -window root {out}",
        ]
    }
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// Capture the screen and return JPEG bytes. Blocking — call via spawn_blocking.
pub fn capture(cfg: &Config) -> Result<Vec<u8>> {
    let commands: Vec<String> = match &cfg.screenshot_cmd {
        Some(c) => vec![c.clone()],
        None => default_commands().into_iter().map(String::from).collect(),
    };

    let mut errors = Vec::new();
    for template in commands {
        // Fresh path per attempt: a late write from a previous tool must not be
        // mistaken for this one's output (or deleted from under it).
        let path = temp_path();
        let cmd = template.replace("{out}", &shell_quote(&path.to_string_lossy()));
        match Command::new("sh").arg("-c").arg(&cmd).output() {
            Ok(o) if o.status.success() => {
                // gamescopectl returns before gamescope has written the file.
                if wait_for_file(&path, Duration::from_secs(5)) {
                    let result = encode_jpeg(&path, cfg.screenshot_max_width);
                    let _ = std::fs::remove_file(&path);
                    return result;
                }
                errors.push(format!("`{cmd}` -> exited 0 but wrote no file"));
            }
            Ok(o) => errors.push(format!(
                "`{cmd}` -> {} {}",
                o.status,
                String::from_utf8_lossy(&o.stderr).trim()
            )),
            Err(e) => errors.push(format!("`{cmd}` -> {e}")),
        }
    }
    bail!("screenshot failed: {}", errors.join("; "))
}

fn temp_path() -> PathBuf {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    std::env::temp_dir().join(format!(
        "dixie-shot-{}-{}.png",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ))
}

/// Wait until `path` exists and its size has stopped changing.
fn wait_for_file(path: &Path, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    let mut last_len = None;
    while Instant::now() < deadline {
        let len = std::fs::metadata(path).map(|m| m.len()).ok().filter(|&l| l > 0);
        if len.is_some() && len == last_len {
            return true;
        }
        last_len = len;
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

pub fn encode_jpeg(path: &Path, max_width: u32) -> Result<Vec<u8>> {
    let img = image::open(path).with_context(|| format!("cannot read {}", path.display()))?;
    let img = if img.width() > max_width {
        img.resize(max_width, u32::MAX, FilterType::Triangle)
    } else {
        img
    };
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 80)
        .encode_image(&img.to_rgb8())
        .context("JPEG encode failed")?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote() {
        assert_eq!(shell_quote("/tmp/a b"), "'/tmp/a b'");
        assert_eq!(shell_quote("it's"), r"'it'\''s'");
    }

    #[test]
    fn encode_downscales() {
        let path = std::env::temp_dir().join("dixie-test-encode.png");
        image::RgbImage::from_pixel(2560, 1600, image::Rgb([10, 200, 30]))
            .save(&path)
            .unwrap();
        let jpeg = encode_jpeg(&path, 1280).unwrap();
        let _ = std::fs::remove_file(&path);
        let decoded = image::load_from_memory(&jpeg).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (1280, 800));
    }

    #[test]
    fn waits_for_delayed_write() {
        let mut cfg = crate::config::test_config();
        // Mimics gamescopectl: exits at once, the file appears ~0.5 s later.
        cfg.screenshot_cmd = Some(format!(
            "(sleep 0.5; cp {} {{out}}) >/dev/null 2>&1 &",
            shell_quote(&fixture_png().to_string_lossy())
        ));
        let jpeg = capture(&cfg).unwrap();
        assert!(image::load_from_memory(&jpeg).is_ok());
    }

    fn fixture_png() -> PathBuf {
        let path = std::env::temp_dir().join("dixie-test-fixture.png");
        image::RgbImage::from_pixel(64, 40, image::Rgb([1, 2, 3])).save(&path).unwrap();
        path
    }

    #[test]
    fn custom_command_used() {
        let mut cfg = crate::config::test_config();
        cfg.screenshot_cmd = Some("false".into());
        let err = capture(&cfg).unwrap_err().to_string();
        assert!(err.contains("`false`"), "{err}");
    }
}
