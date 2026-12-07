//! Avatar packs: a portrait made of a few square layers plus `avatar.json`.
//!
//! Built-in packs ship in `ui/public/avatars/<id>/` (community packs arrive as
//! pull requests there); local ones can be dropped into
//! `~/.config/dixie/avatars/<id>/`. Both the page/panel canvas (ui/src/avatar.ts)
//! and the in-game overlay (overlay.rs) draw the selected pack.
//! Format: docs/avatars.md.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const MANIFEST: &str = "avatar.json";
pub const FORMAT: u32 = 1;
/// Layer size in pixels (square); eye coordinates are in this space.
pub const LAYER_PX: u32 = 640;
pub const DEFAULT_ID: &str = "dixie";
/// Default strongest blend of the wide-open mouth layer.
const DEFAULT_MAX_OPEN: f32 = 0.35;
const STATES: [&str; 7] = ["connecting", "idle", "listening", "thinking", "looking", "speaking", "error"];

/// Layer file names inside the pack folder. Only `base` is required.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayerFiles {
    /// Idle frame: eyes open, mouth closed. Opaque.
    pub base: String,
    /// Patch with a slightly open mouth (transparent elsewhere).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mouth_half: Option<String>,
    /// Patch with a wide-open mouth, shown faintly on loud peaks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mouth_open: Option<String>,
    /// Patch with closed eyelids (blinking).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eyes_closed: Option<String>,
    /// Only the light sources (neon, glowing eyes), added on top as light.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glow: Option<String>,
}

impl LayerFiles {
    pub fn all(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.base.as_str()).chain(
            [&self.mouth_half, &self.mouth_open, &self.eyes_closed, &self.glow]
                .into_iter()
                .filter_map(|f| f.as_deref()),
        )
    }
}

/// `avatar.json`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub format: u32,
    pub name: String,
    pub author: String,
    /// SPDX id of the artwork's license (e.g. CC-BY-4.0).
    pub license: String,
    #[serde(default)]
    pub url: Option<String>,
    pub layers: LayerFiles,
    /// Centres of glowing eyes, in layer pixels; each gets a soft glow in the state colour.
    #[serde(default)]
    pub eyes: Vec<[f32; 2]>,
    #[serde(default)]
    pub max_open: Option<f32>,
    /// Per-state colour overrides ("#rrggbb"), e.g. {"idle": "#7ad7ff"}.
    #[serde(default)]
    pub tint: BTreeMap<String, String>,
    /// Optional default personality prompt used when the panel's Personality is "Match avatar".
    #[serde(default)]
    pub personality: Option<String>,
}

/// One valid pack found on disk.
#[derive(Debug, Clone)]
pub struct Pack {
    pub id: String,
    pub dir: PathBuf,
    pub manifest: Manifest,
}

/// What the UIs need to draw a pack (sent in the `avatar` event).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Spec {
    pub id: String,
    pub name: String,
    pub author: String,
    /// URL prefix of the layer files on the core's HTTP server, ends with '/'.
    pub base_url: String,
    pub layers: LayerFiles,
    pub eyes: Vec<[f32; 2]>,
    pub max_open: f32,
    pub tint: BTreeMap<String, String>,
}

/// Entry of the avatar picker.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub author: String,
    /// Author's page, if given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

impl Pack {
    pub fn spec(&self) -> Spec {
        let m = &self.manifest;
        Spec {
            id: self.id.clone(),
            name: m.name.clone(),
            author: m.author.clone(),
            base_url: format!("/avatars/{}/", self.id),
            layers: m.layers.clone(),
            eyes: m.eyes.clone(),
            max_open: m.max_open.unwrap_or(DEFAULT_MAX_OPEN),
            tint: m.tint.clone(),
        }
    }

    pub fn entry(&self) -> Entry {
        let m = &self.manifest;
        Entry { id: self.id.clone(), name: m.name.clone(), author: m.author.clone(), url: m.url.clone() }
    }

    /// Path of a file the HTTP server may hand out: the manifest or a declared layer.
    pub fn file(&self, name: &str) -> Option<PathBuf> {
        (name == MANIFEST || self.manifest.layers.all().any(|f| f == name)).then(|| self.dir.join(name))
    }
}

/// Folder name = pack id: lowercase letters, digits, dashes.
pub fn valid_id(id: &str) -> bool {
    (1..=32).contains(&id.len())
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !id.starts_with('-')
}

/// A plain file name in the pack folder (no paths), WebP or PNG.
fn valid_layer_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    !name.is_empty()
        && name.len() <= 64
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        && !name.starts_with('.')
        && (lower.ends_with(".webp") || lower.ends_with(".png"))
}

fn valid_color(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// Parses `dir/avatar.json` and checks it against the files present.
pub fn load(dir: &Path) -> Result<Pack> {
    let id = dir.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_owned();
    if !valid_id(&id) {
        bail!("folder name `{id}` is not a valid id (a-z, 0-9, '-', up to 32 chars)");
    }
    let path = dir.join(MANIFEST);
    let text = std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    let manifest: Manifest = serde_json::from_str(&text).with_context(|| format!("parse {}", path.display()))?;
    check(&manifest)?;
    for f in manifest.layers.all() {
        if !dir.join(f).is_file() {
            bail!("layer file `{f}` is missing");
        }
    }
    Ok(Pack { id, dir: dir.to_owned(), manifest })
}

fn check(m: &Manifest) -> Result<()> {
    if m.format != FORMAT {
        bail!("format {} is not supported (expected {FORMAT})", m.format);
    }
    for (field, v) in [("name", &m.name), ("author", &m.author), ("license", &m.license)] {
        if v.trim().is_empty() || v.chars().count() > 64 {
            bail!("`{field}` must be 1-64 characters");
        }
    }
    for f in m.layers.all() {
        if !valid_layer_file(f) {
            bail!("layer `{f}`: expected a plain .webp or .png file name");
        }
    }
    if m.eyes.len() > 4 {
        bail!("at most 4 `eyes`");
    }
    let max = LAYER_PX as f32;
    if m.eyes.iter().flatten().any(|v| !(0.0..=max).contains(v)) {
        bail!("`eyes` coordinates must be within 0..{LAYER_PX}");
    }
    if let Some(v) = m.max_open {
        if !(0.0..=1.0).contains(&v) {
            bail!("`max_open` must be within 0..1");
        }
    }
    for (state, color) in &m.tint {
        if !STATES.contains(&state.as_str()) {
            bail!("`tint`: unknown state `{state}` (expected one of {})", STATES.join(", "));
        }
        if !valid_color(color) {
            bail!("`tint.{state}`: expected #rrggbb, got `{color}`");
        }
    }
    if let Some(p) = &m.personality {
        if p.trim().is_empty() || p.len() > 240 {
            bail!("`personality` must be 1-240 characters");
        }
    }
    Ok(())
}

/// Where packs are looked up: built-in first, then the user's folder.
#[derive(Debug, Clone)]
pub struct Library {
    dirs: Vec<PathBuf>,
}

impl Library {
    pub fn new(dirs: Vec<PathBuf>) -> Self {
        Self { dirs }
    }

    /// All valid packs, sorted by name. Rescanned on every call (a handful of
    /// small JSON files), so packs dropped in later show up without a restart.
    pub fn scan(&self) -> Vec<Pack> {
        let mut packs: Vec<Pack> = Vec::new();
        for root in &self.dirs {
            let Ok(entries) = std::fs::read_dir(root) else { continue };
            let mut dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
            dirs.sort();
            for dir in dirs {
                match load(&dir) {
                    Ok(p) if packs.iter().any(|q| q.id == p.id) => {
                        tracing::warn!("avatar `{}` in {} skipped: id already taken", p.id, root.display());
                    }
                    Ok(p) => packs.push(p),
                    Err(e) => tracing::warn!("avatar {} skipped: {e:#}", dir.display()),
                }
            }
        }
        packs.sort_by(|a, b| (a.id != DEFAULT_ID, a.manifest.name.to_lowercase()).cmp(&(b.id != DEFAULT_ID, b.manifest.name.to_lowercase())));
        packs
    }

    pub fn find(&self, id: &str) -> Option<Pack> {
        if !valid_id(id) {
            return None;
        }
        self.dirs.iter().map(|d| d.join(id)).filter(|d| d.is_dir()).find_map(|d| load(&d).ok())
    }

    /// The `avatar` event: `current` (if it still loads) and the picker list.
    pub fn event(&self, current: Option<&str>) -> crate::protocol::UiEvent {
        let list = self.scan();
        let current = current.and_then(|id| list.iter().find(|p| p.id == id)).map(Pack::spec);
        crate::protocol::UiEvent::Avatar { current, list: list.iter().map(Pack::entry).collect() }
    }

    /// `wanted`, else the default pack, else any pack.
    pub fn pick(&self, wanted: &str) -> Option<Pack> {
        self.find(wanted).or_else(|| self.find(DEFAULT_ID)).or_else(|| self.scan().into_iter().next())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn builtin() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/public/avatars")
    }

    /// Every pack in the repo loads, and its layers are square LAYER_PX images.
    #[test]
    fn bundled_packs_are_valid() {
        let lib = Library::new(vec![builtin()]);
        let packs = lib.scan();
        assert!(packs.iter().any(|p| p.id == DEFAULT_ID), "default pack missing");
        let dirs = std::fs::read_dir(builtin()).unwrap().flatten().filter(|e| e.path().is_dir()).count();
        assert_eq!(packs.len(), dirs, "some pack in ui/public/avatars failed to load (see warnings)");
        for p in &packs {
            for f in p.manifest.layers.all() {
                let (w, h) = image::image_dimensions(p.dir.join(f)).unwrap();
                assert_eq!((w, h), (LAYER_PX, LAYER_PX), "{}/{f}", p.id);
            }
        }
    }

    #[test]
    fn ids_and_files() {
        assert!(valid_id("dixie") && valid_id("neon-cat-2"));
        for bad in ["", "Dixie", "../x", "a/b", "-x", "a b", &"x".repeat(33)] {
            assert!(!valid_id(bad), "{bad}");
        }
        assert!(valid_layer_file("base.webp") && valid_layer_file("Mouth_Open.PNG"));
        for bad in ["../base.webp", "a/b.webp", ".hidden.webp", "base.gif", "base", ""] {
            assert!(!valid_layer_file(bad), "{bad}");
        }
    }

    #[test]
    fn manifest_rules() {
        let parse = |s: &str| serde_json::from_str::<Manifest>(s).map_err(anyhow::Error::from).and_then(|m| check(&m));
        let ok = r##"{"format":1,"name":"N","author":"A","license":"CC0-1.0","layers":{"base":"b.png"}}"##;
        assert!(parse(ok).is_ok());
        assert!(parse(&ok.replace("\"format\":1", "\"format\":2")).is_err());
        assert!(parse(&ok.replace("b.png", "../b.png")).is_err());
        assert!(parse(&ok.replace("\"name\":\"N\"", "\"name\":\" \"")).is_err());
        assert!(parse(&ok.replace("}}", "},\"eyes\":[[700,10]]}")).is_err());
        assert!(parse(&ok.replace("}}", "},\"tint\":{\"idle\":\"#12345g\"}}")).is_err());
        assert!(parse(&ok.replace("}}", "},\"tint\":{\"angry\":\"#123456\"}}")).is_err());
        assert!(parse(&ok.replace("}}", "},\"tint\":{\"idle\":\"#7ad7ff\"},\"max_open\":0.5}")).is_ok());
        assert!(parse(&ok.replace("}}", "},\"script\":\"x\"}")).is_err(), "unknown fields rejected");
    }

    #[test]
    fn serves_only_declared_files() {
        let p = Library::new(vec![builtin()]).find(DEFAULT_ID).unwrap();
        assert!(p.file("avatar.json").is_some() && p.file("base.webp").is_some());
        assert!(p.file("../../../etc/passwd").is_none() && p.file("other.webp").is_none());
    }
}
