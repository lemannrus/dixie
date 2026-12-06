//! Screen capture via external commands, then downscale + JPEG encode.

use crate::config::Config;
use anyhow::{bail, Context, Result};
use image::imageops::FilterType;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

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
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let path = std::env::temp_dir().join(format!(
        "dixie-shot-{}-{}.png",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let quoted = shell_quote(&path.to_string_lossy());

    let commands: Vec<String> = match &cfg.screenshot_cmd {
        Some(c) => vec![c.clone()],
        None => default_commands().into_iter().map(String::from).collect(),
    };

    let mut errors = Vec::new();
    for template in commands {
        let cmd = template.replace("{out}", &quoted);
        let _ = std::fs::remove_file(&path);
        match Command::new("sh").arg("-c").arg(&cmd).output() {
            Ok(o) if o.status.success() && path.exists() => {
                let result = encode_jpeg(&path, cfg.screenshot_max_width);
                let _ = std::fs::remove_file(&path);
                return result;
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
    fn custom_command_used() {
        let mut cfg = crate::config::test_config();
        cfg.screenshot_cmd = Some("false".into());
        let err = capture(&cfg).unwrap_err().to_string();
        assert!(err.contains("`false`"), "{err}");
    }
}
