//! What Dixie knows about the running game beyond its name:
//! - from the Decky plugin (the Steam client): playtime, achievements;
//! - from the public Steam store API: genres, developer, release date, short description.
//!
//! Store data is cached on disk for a week, so a game that was looked up once
//! costs no request at session start.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const APPDETAILS: &str = "https://store.steampowered.com/api/appdetails";
const HTTP_TIMEOUT: Duration = Duration::from_secs(4);
const CACHE_TTL: Duration = Duration::from_secs(7 * 24 * 3600);
const MAX_DESCRIPTION: usize = 400;

pub const ACHIEVEMENTS_TOOL: &str = "get_achievements";

/// Sent by the plugin when the running game changes and when achievements change
/// (UiCommand::GameInfo).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ClientInfo {
    pub appid: u32,
    #[serde(default)]
    pub playtime_min: Option<u32>,
    #[serde(default)]
    pub achievements: Option<Achievements>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Achievements {
    pub unlocked: u32,
    pub total: u32,
    /// Names of the most recently unlocked ones, newest first.
    #[serde(default)]
    pub recent: Vec<String>,
    /// Unlocked ones plus locked ones that aren't hidden (hidden locked = spoilers,
    /// the plugin never sends them).
    #[serde(default)]
    pub list: Vec<Achievement>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Achievement {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub unlocked: bool,
    /// Unix seconds of unlocking.
    #[serde(default)]
    pub when: Option<u64>,
    /// Share of all players who have it, percent.
    #[serde(default)]
    pub rarity: Option<f32>,
}

impl std::fmt::Display for Achievements {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{} ({} listed)", self.unlocked, self.total, self.list.len())
    }
}

pub fn declaration() -> Value {
    json!({
        "name": ACHIEVEMENTS_TOOL,
        "description": "Достижения Steam пользователя в текущей игре: какие открыты (с датой) и какие ещё нет (с описанием и долей игроков, у кого оно есть). Вызывай, когда спрашивают про достижения, ачивки, трофеи, прогресс, что осталось открыть или что можно получить дальше. Скрытые неоткрытые достижения не передаются. Данные свежие: обновляются раз в минуту.",
        "parameters": {
            "type": "OBJECT",
            "properties": {
                "which": {
                    "type": "STRING",
                    "enum": ["unlocked", "locked", "all"],
                    "description": "unlocked — открытые, locked — ещё не открытые, all — все (по умолчанию)."
                }
            }
        }
    })
}

/// Tool answer from what the plugin reported for the running game.
pub fn achievements_response(game: Option<&str>, info: Option<&ClientInfo>, args: &Value) -> Value {
    let Some(game) = game else {
        return json!({ "error": "Сейчас не запущена игра из Steam." });
    };
    let Some(a) = info.and_then(|i| i.achievements.as_ref()) else {
        return json!({ "game": game, "error": "Steam не отдал достижения: у игры их нет или данные ещё не пришли." });
    };
    let which = args["which"].as_str().unwrap_or("all");
    let mut unlocked: Vec<&Achievement> = a.list.iter().filter(|x| x.unlocked).collect();
    unlocked.sort_by_key(|x| std::cmp::Reverse(x.when.unwrap_or(0)));
    let mut locked: Vec<&Achievement> = a.list.iter().filter(|x| !x.unlocked).collect();
    // Most common first: those are the easiest to get next.
    locked.sort_by(|x, y| y.rarity.unwrap_or(0.0).total_cmp(&x.rarity.unwrap_or(0.0)));
    let item = |x: &&Achievement| {
        let mut v = json!({ "name": x.name });
        if !x.description.is_empty() {
            v["description"] = x.description.clone().into();
        }
        if let Some(r) = x.rarity {
            v["players_percent"] = json!((r * 10.0).round() / 10.0);
        }
        if let Some(t) = x.when.filter(|&t| t > 0) {
            v["unlocked_days_ago"] = json!(now().saturating_sub(t) / 86_400);
        }
        v
    };
    let hidden_locked = a.total.saturating_sub(a.list.len() as u32);
    let mut out = json!({ "game": game, "unlocked": a.unlocked, "total": a.total });
    if which != "locked" {
        out["unlocked_list"] = unlocked.iter().map(item).collect::<Vec<_>>().into();
    }
    if which != "unlocked" {
        out["locked_list"] = locked.iter().map(item).collect::<Vec<_>>().into();
        if hidden_locked > 0 {
            out["hidden_locked"] = hidden_locked.into();
        }
    }
    out
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct StoreInfo {
    pub genres: Vec<String>,
    pub developers: Vec<String>,
    pub release_date: Option<String>,
    pub description: Option<String>,
    /// Unix seconds when fetched (cache age).
    pub fetched: u64,
}

/// Prompt text with everything known about the game. Empty when there's nothing to add.
pub fn prompt(client: Option<&ClientInfo>, store: Option<&StoreInfo>) -> String {
    let mut facts = Vec::new();
    if let Some(s) = store {
        if !s.genres.is_empty() {
            facts.push(format!("жанр: {}", s.genres.join(", ")));
        }
        if !s.developers.is_empty() {
            facts.push(format!("разработчик: {}", s.developers.join(", ")));
        }
        if let Some(d) = &s.release_date {
            facts.push(format!("вышла: {d}"));
        }
    }
    if let Some(c) = client {
        if let Some(min) = c.playtime_min.filter(|&m| m > 0) {
            facts.push(format!("наиграно: {}", hours(min)));
        }
        if let Some(a) = c.achievements.as_ref().filter(|a| a.total > 0) {
            let mut s = format!("достижения: {} из {}", a.unlocked, a.total);
            if !a.recent.is_empty() {
                s.push_str(&format!(" (последние: {})", a.recent.join("; ")));
            }
            facts.push(s);
        }
    }
    let description = store.and_then(|s| s.description.as_deref());
    if facts.is_empty() && description.is_none() {
        return String::new();
    }
    let mut out = String::from(
        "\n\nДанные об игре и прогрессе пользователя из его Steam (настоящие, у тебя есть к ним доступ). \
         По ним понимай, где он примерно находится и насколько опытен. Когда спрашивают про прогресс, \
         время в игре или достижения, отвечай по этим данным; полный список достижений получай \
         инструментом get_achievements. Сам без повода не зачитывай:",
    );
    for f in facts {
        out.push_str("\n- ");
        out.push_str(&f);
    }
    if let Some(d) = description {
        out.push_str("\n- описание: ");
        out.push_str(d);
    }
    out
}

fn hours(min: u32) -> String {
    match min {
        0..=59 => format!("{min} мин"),
        _ => format!("{:.0} ч", f64::from(min) / 60.0),
    }
}

/// Store details: disk cache if fresh, else the store API (blocking; call off the runtime).
pub fn store_info(cache_dir: &Path, appid: u32) -> Option<StoreInfo> {
    let path = cache_path(cache_dir, appid);
    let cached: Option<StoreInfo> = std::fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str(&s).ok());
    if let Some(c) = &cached {
        if now().saturating_sub(c.fetched) < CACHE_TTL.as_secs() {
            return cached;
        }
    }
    match fetch(appid) {
        Some(info) => {
            let _ = std::fs::create_dir_all(cache_dir);
            if let Ok(json) = serde_json::to_string(&info) {
                let _ = std::fs::write(&path, json);
            }
            Some(info)
        }
        None => cached, // stale beats nothing when offline
    }
}

fn cache_path(dir: &Path, appid: u32) -> PathBuf {
    dir.join(format!("store_{appid}.json"))
}

fn fetch(appid: u32) -> Option<StoreInfo> {
    let body = ureq::get(APPDETAILS)
        .timeout(HTTP_TIMEOUT)
        .query("appids", &appid.to_string())
        .query("l", "russian")
        .call()
        .map_err(|e| tracing::debug!("store appdetails {appid}: {e}"))
        .ok()?
        .into_string()
        .ok()?;
    parse_appdetails(&body, appid)
}

fn parse_appdetails(body: &str, appid: u32) -> Option<StoreInfo> {
    let v: Value = serde_json::from_str(body).ok()?;
    let entry = &v[appid.to_string()];
    if entry["success"] != true {
        return None;
    }
    let d = &entry["data"];
    let strings = |arr: &Value, key: &str| -> Vec<String> {
        arr.as_array()
            .map(|a| a.iter().filter_map(|x| x[key].as_str().or(x.as_str())).map(str::to_owned).collect())
            .unwrap_or_default()
    };
    Some(StoreInfo {
        genres: strings(&d["genres"], "description"),
        developers: strings(&d["developers"], ""),
        release_date: d["release_date"]["date"].as_str().filter(|s| !s.is_empty()).map(str::to_owned),
        description: d["short_description"].as_str().map(clean).filter(|s| !s.is_empty()),
        fetched: now(),
    })
}

/// Store text can carry HTML entities and tags; keep it short for the prompt.
fn clean(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    let out = out.replace("&quot;", "\"").replace("&amp;", "&").replace("&#39;", "'");
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if out.chars().count() > MAX_DESCRIPTION {
        out.chars().take(MAX_DESCRIPTION).collect::<String>() + "…"
    } else {
        out
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_store_appdetails() {
        let body = r#"{"282140":{"success":true,"data":{"short_description":"SOMA &quot;sci-fi&quot; <b>horror</b>",
            "developers":["Frictional Games"],"genres":[{"id":"25","description":"Приключенческие игры"}],
            "release_date":{"coming_soon":false,"date":"22 сен. 2015 г."}}}}"#;
        let s = parse_appdetails(body, 282140).unwrap();
        assert_eq!(s.genres, ["Приключенческие игры"]);
        assert_eq!(s.developers, ["Frictional Games"]);
        assert_eq!(s.release_date.as_deref(), Some("22 сен. 2015 г."));
        assert_eq!(s.description.as_deref(), Some("SOMA \"sci-fi\" horror"));
        assert!(parse_appdetails(r#"{"1":{"success":false}}"#, 1).is_none());
    }

    #[test]
    fn prompt_lists_progress() {
        let c = ClientInfo {
            appid: 1,
            playtime_min: Some(750),
            achievements: Some(Achievements { unlocked: 14, total: 40, recent: vec!["Падение".into()], list: vec![] }),
        };
        let p = prompt(Some(&c), None);
        assert!(p.contains("наиграно: 12 ч") || p.contains("наиграно: 13 ч"), "{p}");
        assert!(p.contains("14 из 40 (последние: Падение)"));
        assert_eq!(prompt(None, None), "");
    }

    #[test]
    fn achievements_tool_sorts_and_counts_hidden() {
        let ach = |name: &str, unlocked, when, rarity| Achievement {
            name: name.into(), description: format!("{name} desc"), unlocked, when, rarity: Some(rarity),
        };
        let info = ClientInfo {
            appid: 1,
            playtime_min: None,
            achievements: Some(Achievements {
                unlocked: 2,
                total: 5,
                recent: vec![],
                list: vec![
                    ach("old", true, Some(1), 50.0),
                    ach("new", true, Some(now()), 10.0),
                    ach("rare", false, None, 1.5),
                    ach("common", false, None, 40.0),
                ],
            }),
        };
        let r = achievements_response(Some("ETS2"), Some(&info), &json!({}));
        assert_eq!(r["unlocked_list"][0]["name"], "new");
        assert_eq!(r["unlocked_list"][0]["unlocked_days_ago"], 0);
        assert_eq!(r["locked_list"][0]["name"], "common");
        assert_eq!(r["hidden_locked"], 1);
        let r = achievements_response(Some("ETS2"), Some(&info), &json!({ "which": "unlocked" }));
        assert!(r.get("locked_list").is_none());
        assert!(achievements_response(None, None, &json!({}))["error"].is_string());
    }
}
