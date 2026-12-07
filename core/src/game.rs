//! Which game is running (Steam on Linux) and how much Dixie may spoil.
//!
//! Steam starts every game under `reaper SteamLaunch AppId=<id> -- ...`, so the
//! app id is in that process's command line; the title is in the local
//! `steamapps/appmanifest_<id>.acf` (no network needed).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::sync::watch;

const POLL: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Game {
    pub appid: u32,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spoilers {
    /// Nudge first; full solutions only when asked again.
    Hints,
    /// Straight answers and routes.
    Direct,
}

impl Spoilers {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hints => "hints",
            Self::Direct => "direct",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "hints" => Some(Self::Hints),
            "direct" => Some(Self::Direct),
            _ => None,
        }
    }
}

/// Text appended to the system prompt for the current game and spoiler level.
pub fn context_prompt(game: Option<&Game>, spoilers: Spoilers) -> String {
    let mut s = String::new();
    if let Some(g) = game {
        s.push_str(&format!(
            "\n\nThe user is now playing \"{}\" (Steam appid {}). Assume questions are about this game \
             unless they say otherwise. Use this title when searching for walkthroughs and guides.",
            g.name, g.appid
        ));
    }
    s.push_str(match spoilers {
        Spoilers::Hints => {
            "\n\nSpoilers: hints only. Don't reveal the plot, twists, puzzle solutions or \
             where secrets are on your own. Give a nudge first. The full solution only \
             if the user asks for it directly."
        }
        Spoilers::Direct => {
            "\n\nSpoilers: direct answers are fine. Give the exact solution or route right away. Still don't \
             retell plot twists they haven't reached unless asked."
        }
    });
    s
}

/// Poll for the running Steam game; publishes changes to the returned receiver.
pub fn spawn_watcher() -> watch::Receiver<Option<Game>> {
    if !Path::new("/proc").is_dir() {
        return watch::channel(None).1; // not Linux: no detection
    }
    let mut names: HashMap<u32, Option<String>> = HashMap::new();
    let mut detect = move || {
        running_appid().and_then(|appid| {
            let name = names.entry(appid).or_insert_with(|| lookup_name(appid)).clone()?;
            Some(Game { appid, name })
        })
    };
    // First scan before returning, so the first session's prompt already has the game.
    let first = detect();
    if let Some(g) = &first {
        tracing::info!("game: {} ({})", g.name, g.appid);
    }
    let (tx, rx) = watch::channel(first);
    let _ = std::thread::Builder::new().name("game-watch".into()).spawn(move || {
        loop {
            std::thread::sleep(POLL);
            let game = detect();
            if *tx.borrow() != game {
                match &game {
                    Some(g) => tracing::info!("game: {} ({})", g.name, g.appid),
                    None => tracing::info!("game: none"),
                }
                if tx.send(game).is_err() {
                    return;
                }
            }
        }
    });
    rx
}

/// App id of the newest `reaper SteamLaunch AppId=N` process.
fn running_appid() -> Option<u32> {
    let mut best: Option<(u32, u32)> = None; // (pid, appid)
    for entry in std::fs::read_dir("/proc").ok()?.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else { continue };
        let Ok(cmdline) = std::fs::read(entry.path().join("cmdline")) else { continue };
        if let Some(appid) = appid_from_cmdline(&cmdline) {
            if best.is_none_or(|(p, _)| pid > p) {
                best = Some((pid, appid));
            }
        }
    }
    best.map(|(_, appid)| appid)
}

fn appid_from_cmdline(cmdline: &[u8]) -> Option<u32> {
    let mut args = cmdline.split(|&b| b == 0);
    args.by_ref().find(|a| *a == b"SteamLaunch")?;
    let arg = std::str::from_utf8(args.next()?).ok()?;
    arg.strip_prefix("AppId=")?.parse().ok().filter(|&id| id != 0)
}

fn steam_roots() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else { return Vec::new() };
    [".local/share/Steam", ".steam/steam"].iter().map(|p| home.join(p)).filter(|p| p.is_dir()).collect()
}

/// Steam library folders (internal storage, SD card), without duplicates
/// (`~/.steam/steam` is usually a symlink to `~/.local/share/Steam`).
pub(crate) fn libraries() -> Vec<PathBuf> {
    let mut libraries: Vec<PathBuf> = Vec::new();
    for root in steam_roots() {
        libraries.push(root.clone());
        if let Ok(vdf) = std::fs::read_to_string(root.join("steamapps/libraryfolders.vdf")) {
            libraries.extend(vdf_values(&vdf, "path").map(PathBuf::from));
        }
    }
    let mut seen = std::collections::HashSet::new();
    libraries.retain(|p| seen.insert(std::fs::canonicalize(p).unwrap_or_else(|_| p.clone())));
    libraries
}

/// Title from the app manifest in any Steam library.
fn lookup_name(appid: u32) -> Option<String> {
    libraries().iter().find_map(|lib| {
        let acf = std::fs::read_to_string(lib.join(format!("steamapps/appmanifest_{appid}.acf"))).ok()?;
        let name = vdf_values(&acf, "name").next().map(str::to_owned);
        name
    })
}

/// Values of `"key"  "value"` lines in a text VDF file.
pub(crate) fn vdf_values<'a>(vdf: &'a str, key: &'a str) -> impl Iterator<Item = &'a str> + 'a {
    vdf.lines().filter_map(move |line| {
        let mut parts = line.trim().split('"').filter(|p| !p.trim().is_empty());
        (parts.next()? == key).then(|| parts.next())?
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appid_from_reaper_cmdline() {
        let c = b"/home/deck/.local/share/Steam/steamrt64/reaper\0SteamLaunch\0AppId=282140\0--\0/x/entry-point\0";
        assert_eq!(appid_from_cmdline(c), Some(282140));
        assert_eq!(appid_from_cmdline(b"bash\0-c\0echo SteamLaunch AppId=1\0"), None);
        assert_eq!(appid_from_cmdline(b"reaper\0SteamLaunch\0AppId=0\0"), None);
    }

    #[test]
    fn reads_vdf_values() {
        let acf = "\"AppState\"\n{\n\t\"appid\"\t\t\"282140\"\n\t\"name\"\t\t\"SOMA\"\n}\n";
        assert_eq!(vdf_values(acf, "name").collect::<Vec<_>>(), ["SOMA"]);
        let lib = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"/home/deck/.local/share/Steam\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"/run/media/mmcblk0p1\"\n\t}\n}";
        assert_eq!(vdf_values(lib, "path").collect::<Vec<_>>(), ["/home/deck/.local/share/Steam", "/run/media/mmcblk0p1"]);
    }

    #[test]
    fn prompt_mentions_game_and_spoilers() {
        let g = Game { appid: 282140, name: "SOMA".into() };
        let p = context_prompt(Some(&g), Spoilers::Hints);
        assert!(p.contains("\"SOMA\"") && p.contains("hints only"));
        let p = context_prompt(None, Spoilers::Direct);
        assert!(!p.contains("playing") && p.contains("direct answers"));
    }
}
