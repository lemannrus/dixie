//! Voice control of Steam: launch installed games, search the store, open a
//! store page.
//!
//! Installed games come from the local `appmanifest_<id>.acf` files. Launching
//! and opening pages go through `steam://` URLs handed to the running Steam
//! client. Store search uses the public (undocumented, keyless)
//! `store.steampowered.com/api/storesearch` endpoint.

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::sync::OnceLock;
use std::time::Duration;

pub const LAUNCH_TOOL: &str = "launch_game";
pub const SEARCH_TOOL: &str = "search_steam_store";
pub const STORE_PAGE_TOOL: &str = "open_store_page";
pub const STORE_SEARCH_PAGE_TOOL: &str = "open_store_search";
pub const SIMILAR_TOOL: &str = "open_similar_games";

const STORE_FRONT: &str = "https://store.steampowered.com/";
const STORE_SEARCH: &str = "https://store.steampowered.com/api/storesearch/";
/// Store search page (what the user sees), filters as query params.
const STORE_SEARCH_PAGE: &str = "https://store.steampowered.com/search/";
/// All user tags with ids (`[{"tagid":1721,"name":"Psychological Horror"}, ...]`).
const TAGS_URL: &str = "https://store.steampowered.com/tagdata/populartags/english";
/// Steam Deck review per app: `resolved_category` 3 verified, 2 playable, 1 unsupported.
const DECK_REPORT: &str = "https://store.steampowered.com/saleaction/ajaxgetdeckappcompatibilityreport";
/// `deck_compatibility` value of the store search filter "Verified".
const DECK_VERIFIED: u8 = 3;
const MAX_TAGS: usize = 5;
/// Store country override (ISO 3166 alpha-2, e.g. "UA"); sets currency and
/// availability. Without it, the country Steam itself detects is used.
const COUNTRY_ENV: &str = "DIXIE_STEAM_COUNTRY";
const FALLBACK_COUNTRY: &str = "US";
const HTTP_TIMEOUT: Duration = Duration::from_secs(6);
const MAX_STORE_RESULTS: usize = 5;
/// Cap on the installed-games list sent back when a name is not found.
const MAX_LISTED: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    pub appid: u32,
    pub name: String,
}

pub fn is_tool(name: &str) -> bool {
    matches!(name, LAUNCH_TOOL | SEARCH_TOOL | STORE_PAGE_TOOL | STORE_SEARCH_PAGE_TOOL | SIMILAR_TOOL)
}

pub fn declarations() -> Vec<Value> {
    vec![
        json!({
            "name": LAUNCH_TOOL,
            "description": "Запускает установленную игру из Steam. Вызывай, когда пользователь просит запустить, \
открыть или включить игру. В name передавай официальное название игры латиницей, как в Steam \
(«хейдс» → «Hades», «дум этернал» → «DOOM Eternal»). Если игра не найдена, в ответе придёт список \
установленных игр: выбери подходящую и вызови снова с её appid, а если её там нет, предложи поискать в магазине.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "name": { "type": "STRING", "description": "Название игры, как в Steam." },
                    "appid": { "type": "INTEGER", "description": "Steam appid, если он уже известен." }
                }
            }
        }),
        json!({
            "name": SEARCH_TOOL,
            "description": "Ищет игры в магазине Steam по названию: appid, цена, скидка, установлена ли, \
статус на Steam Deck (steam_deck: verified / playable / unsupported / unknown). Вызывай, когда пользователь \
спрашивает про игру в магазине, её цену, работает ли она на Deck, или когда запуск не нашёл игру. \
Когда советуешь игры, проверь их здесь и называй только найденные. Названия ищи латиницей, как в Steam.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "query": { "type": "STRING", "description": "Название игры для поиска." }
                },
                "required": ["query"]
            }
        }),
        json!({
            "name": STORE_PAGE_TOOL,
            "description": "Открывает страницу игры в магазине Steam на экране. Вызывай только после того, \
как пользователь согласился или сам попросил открыть страницу. Покупку не совершает.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "appid": { "type": "INTEGER", "description": "Steam appid из результатов поиска." }
                },
                "required": ["appid"]
            }
        }),
        json!({
            "name": STORE_SEARCH_PAGE_TOOL,
            "description": "Открывает на экране поиск магазина Steam по тегам и/или словам, с фильтром Steam Deck. \
Вызывай, когда пользователь просит найти или показать игры по жанру, настроению или «похожие на» какую-то игру: \
подбери 2–4 тега Steam, которые лучше всего описывают такие игры. Если пользователь упомянул Steam Deck \
(«для стимдека», «чтобы шло на деке»), ставь deck_verified = true. Если какие-то теги не найдутся, \
в ответе придут похожие настоящие теги.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "tags": {
                        "type": "ARRAY",
                        "items": { "type": "STRING" },
                        "description": "Английские названия тегов Steam: «Psychological Horror», «Survival Horror», \
«Atmospheric», «Roguelike», «Metroidvania», «Story Rich» и т. п."
                    },
                    "term": { "type": "STRING", "description": "Слова для поиска по названию, обычно не нужны." },
                    "deck_verified": { "type": "BOOLEAN", "description": "Только игры со статусом Steam Deck Verified." }
                }
            }
        }),
        json!({
            "name": SIMILAR_TOOL,
            "description": "Открывает на экране страницу Steam «Похожие на» для игры: рекомендации самого Steam. \
Вызывай, когда пользователь просит игры, похожие на конкретную игру, и не говорит про Steam Deck \
(для Deck используй open_store_search с тегами и deck_verified). appid возьми из search_steam_store.",
            "parameters": {
                "type": "OBJECT",
                "properties": {
                    "appid": { "type": "INTEGER", "description": "Steam appid игры-образца." }
                },
                "required": ["appid"]
            }
        }),
    ]
}

/// Run a Steam tool (blocking: file system, network, process spawn).
/// Always returns a JSON object for the tool response.
pub fn call(name: &str, args: &Value) -> Value {
    let result = match name {
        LAUNCH_TOOL => launch(args),
        SEARCH_TOOL => search(args),
        STORE_PAGE_TOOL => store_page(args),
        STORE_SEARCH_PAGE_TOOL => store_search_page(args),
        SIMILAR_TOOL => similar_page(args),
        _ => Err(anyhow::anyhow!("unknown tool {name}")),
    };
    result.unwrap_or_else(|e| {
        tracing::warn!("{name}: {e:#}");
        json!({ "error": format!("{e:#}") })
    })
}

fn arg_appid(args: &Value) -> Option<u32> {
    let v = args.get("appid")?;
    v.as_u64().or_else(|| v.as_f64().map(|f| f as u64)).and_then(|n| u32::try_from(n).ok()).filter(|&n| n != 0)
}

fn arg_str<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
}

fn launch(args: &Value) -> Result<Value> {
    let installed = installed_games();
    let app = if let Some(appid) = arg_appid(args) {
        match installed.iter().find(|g| g.appid == appid) {
            Some(g) => g.clone(),
            None => return Ok(json!({ "result": "not_installed", "appid": appid })),
        }
    } else {
        let Some(query) = arg_str(args, "name") else { bail!("нужно name или appid") };
        match find(&installed, query) {
            Match::One(g) => g.clone(),
            Match::Many(gs) => {
                return Ok(json!({
                    "result": "ambiguous",
                    "note": "Подходит несколько игр. Уточни у пользователя, какую запустить.",
                    "candidates": gs.iter().map(|g| app_json(g)).collect::<Vec<_>>(),
                }))
            }
            Match::None => {
                let names: Vec<Value> = installed.iter().take(MAX_LISTED).map(app_json).collect();
                return Ok(json!({
                    "result": "not_installed",
                    "query": query,
                    "note": "Среди установленных не нашлось. Если одна из этих игр подходит, вызови launch_game с её appid. \
Иначе предложи поискать в магазине.",
                    "installed": names,
                }));
            }
        }
    };
    open_steam_url(&format!("steam://rungameid/{}", app.appid))?;
    tracing::info!("launching {} ({})", app.name, app.appid);
    Ok(json!({ "result": "launched", "name": app.name, "appid": app.appid }))
}

fn search(args: &Value) -> Result<Value> {
    let Some(query) = arg_str(args, "query") else { bail!("пустой query") };
    let body = ureq::get(STORE_SEARCH)
        .timeout(HTTP_TIMEOUT)
        .query("term", query)
        .query("cc", &country())
        .call()
        .context("магазин Steam не ответил")?
        .into_string()
        .context("не удалось прочитать ответ магазина")?;
    let installed = installed_games();
    let mut items = parse_store_search(&body, query, &installed)?;
    if items.is_empty() {
        return Ok(json!({ "result": "nothing_found", "query": query }));
    }
    // One request per game: run them side by side.
    std::thread::scope(|scope| {
        let handles: Vec<_> = items
            .iter()
            .map(|it| {
                let appid = it["appid"].as_u64().and_then(|n| u32::try_from(n).ok());
                scope.spawn(move || appid.and_then(deck_status))
            })
            .collect();
        for (it, h) in items.iter_mut().zip(handles) {
            it["steam_deck"] = h.join().ok().flatten().unwrap_or("unknown").into();
        }
    });
    Ok(json!({ "result": "ok", "items": items }))
}

/// Steam Deck review of an app; None if the store didn't answer.
fn deck_status(appid: u32) -> Option<&'static str> {
    let body = ureq::get(DECK_REPORT)
        .timeout(HTTP_TIMEOUT)
        .query("nAppID", &appid.to_string())
        .call()
        .ok()?
        .into_string()
        .ok()?;
    parse_deck_report(&body)
}

fn parse_deck_report(body: &str) -> Option<&'static str> {
    let v: Value = serde_json::from_str(body).ok()?;
    Some(match v.pointer("/results/resolved_category")?.as_u64()? {
        3 => "verified",
        2 => "playable",
        1 => "unsupported",
        _ => "unknown",
    })
}

fn store_search_page(args: &Value) -> Result<Value> {
    let wanted: Vec<String> = args
        .get("tags")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
        .collect();
    let term = arg_str(args, "term");
    let deck = args.get("deck_verified").and_then(Value::as_bool).unwrap_or(false);
    let matched = if wanted.is_empty() { TagMatch::default() } else { match_tags(&store_tags()?, &wanted) };
    if matched.found.is_empty() && term.is_none() {
        return Ok(json!({
            "result": "no_known_tags",
            "unknown": matched.unknown,
            "note": "Таких тегов в Steam нет. Выбери из suggestions и вызови снова.",
            "suggestions": matched.suggestions,
        }));
    }
    let ids: Vec<u32> = matched.found.iter().map(|(id, _)| *id).collect();
    open_steam_url(&format!("steam://openurl/{}", search_page_url(&ids, term, deck)))?;
    let mut out = json!({
        "result": "opened",
        "tags": matched.found.iter().map(|(_, n)| n.as_str()).collect::<Vec<_>>(),
        "deck_verified": deck,
    });
    if !matched.unknown.is_empty() {
        out["unknown_tags"] = json!(matched.unknown);
        out["suggestions"] = json!(matched.suggestions);
    }
    Ok(out)
}

fn similar_page(args: &Value) -> Result<Value> {
    let Some(appid) = arg_appid(args) else { bail!("нужен appid") };
    open_steam_url(&format!("steam://openurl/https://store.steampowered.com/recommended/morelikethis/{appid}/"))?;
    Ok(json!({ "result": "opened", "appid": appid }))
}

fn search_page_url(tag_ids: &[u32], term: Option<&str>, deck: bool) -> String {
    let mut params: Vec<String> = Vec::new();
    if !tag_ids.is_empty() {
        let ids: Vec<String> = tag_ids.iter().map(u32::to_string).collect();
        params.push(format!("tags={}", ids.join(",")));
    }
    if let Some(t) = term {
        params.push(format!("term={}", url_encode(t)));
    }
    if deck {
        params.push(format!("deck_compatibility={DECK_VERIFIED}"));
    }
    format!("{STORE_SEARCH_PAGE}?{}", params.join("&"))
}

fn url_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            b' ' => "+".into(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Steam's tag list, fetched once per run.
fn store_tags() -> Result<Vec<(u32, String)>> {
    static TAGS: OnceLock<Vec<(u32, String)>> = OnceLock::new();
    if let Some(t) = TAGS.get() {
        return Ok(t.clone());
    }
    let body = ureq::get(TAGS_URL)
        .timeout(HTTP_TIMEOUT)
        .call()
        .context("не удалось загрузить теги Steam")?
        .into_string()?;
    let tags = parse_tags(&body)?;
    Ok(TAGS.get_or_init(|| tags).clone())
}

fn parse_tags(body: &str) -> Result<Vec<(u32, String)>> {
    let v: Value = serde_json::from_str(body).context("теги Steam: не JSON")?;
    let tags: Vec<(u32, String)> = v
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| {
            let id = u32::try_from(t.get("tagid")?.as_u64()?).ok()?;
            Some((id, t.get("name")?.as_str()?.to_owned()))
        })
        .collect();
    if tags.is_empty() {
        bail!("теги Steam: пустой список");
    }
    Ok(tags)
}

#[derive(Debug, Default, PartialEq)]
struct TagMatch {
    found: Vec<(u32, String)>,
    unknown: Vec<String>,
    /// Real tags sharing a word with an unknown one.
    suggestions: Vec<String>,
}

/// Map tag names to Steam tag ids, ignoring case, spaces and dashes
/// ("rogue-like" = "Roguelike").
fn match_tags(all: &[(u32, String)], wanted: &[String]) -> TagMatch {
    let mut m = TagMatch::default();
    for w in wanted {
        let key = tokens(w).concat();
        match all.iter().find(|(_, n)| tokens(n).concat() == key) {
            Some((id, name)) if !m.found.iter().any(|(f, _)| f == id) => {
                if m.found.len() < MAX_TAGS {
                    m.found.push((*id, name.clone()));
                }
            }
            Some(_) => {}
            None => {
                m.unknown.push(w.clone());
                for word in tokens(w).into_iter().filter(|t| t.chars().count() >= 4) {
                    for (_, name) in all.iter().filter(|(_, n)| tokens(n).concat().contains(&word)) {
                        if !m.suggestions.contains(name) && m.suggestions.len() < 10 {
                            m.suggestions.push(name.clone());
                        }
                    }
                }
            }
        }
    }
    m
}

/// Store country: `DIXIE_STEAM_COUNTRY`, else the `steamCountry` cookie Steam
/// sets from the client IP (detected once), else US. The search endpoint
/// returns nothing without `cc`.
fn country() -> String {
    static DETECTED: OnceLock<String> = OnceLock::new();
    if let Some(cc) = std::env::var(COUNTRY_ENV).ok().and_then(|v| normalize_country(&v)) {
        return cc;
    }
    if let Some(cc) = DETECTED.get() {
        return cc.clone();
    }
    match detect_country() {
        Some(cc) => {
            tracing::info!("steam store country: {cc}");
            DETECTED.get_or_init(|| cc).clone()
        }
        None => FALLBACK_COUNTRY.to_owned(), // retry next time
    }
}

fn detect_country() -> Option<String> {
    let resp = ureq::head(STORE_FRONT).timeout(HTTP_TIMEOUT).call().ok()?;
    resp.all("set-cookie").into_iter().find_map(|c| normalize_country(c.strip_prefix("steamCountry=")?.get(..2)?))
}

fn normalize_country(s: &str) -> Option<String> {
    let s = s.trim();
    (s.len() == 2 && s.chars().all(|c| c.is_ascii_alphabetic())).then(|| s.to_ascii_uppercase())
}

fn store_page(args: &Value) -> Result<Value> {
    let Some(appid) = arg_appid(args) else { bail!("нужен appid") };
    open_steam_url(&store_page_url(appid))?;
    Ok(json!({ "result": "opened", "appid": appid }))
}

/// `steam://store/<id>` opens a blank `data:` page in Game Mode; `openurl`
/// loads the store page in Steam's own (signed-in) browser.
fn store_page_url(appid: u32) -> String {
    format!("steam://openurl/https://store.steampowered.com/app/{appid}/")
}

fn app_json(g: &App) -> Value {
    json!({ "name": g.name, "appid": g.appid })
}

/// Store search results, re-ranked so the closest name comes first
/// (the store puts "Hades II" above "Hades" for "hades").
fn parse_store_search(body: &str, query: &str, installed: &[App]) -> Result<Vec<Value>> {
    let v: Value = serde_json::from_str(body).context("магазин вернул не JSON")?;
    let mut items: Vec<(u32, usize, Value)> = v
        .get("items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(rank, it)| {
            let appid = it.get("id")?.as_u64().and_then(|n| u32::try_from(n).ok())?;
            let name = it.get("name")?.as_str()?.to_owned();
            let mut out = json!({
                "name": name,
                "appid": appid,
                "installed": installed.iter().any(|g| g.appid == appid),
            });
            out["price"] = match it.get("price") {
                Some(p) => price_text(p).map(Value::from).unwrap_or(Value::Null),
                None => Value::from("бесплатно или цена не указана"),
            };
            if let Some(d) = discount(it.get("price")) {
                out["discount_percent"] = d.into();
            }
            if let Some(m) = it.get("metascore").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                out["metascore"] = m.into();
            }
            Some((score(query, &name), rank, out))
        })
        .collect();
    items.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    Ok(items.into_iter().take(MAX_STORE_RESULTS).map(|(_, _, v)| v).collect())
}

/// "515 UAH", "19.99 USD" (prices come in minor units).
fn price_text(p: &Value) -> Option<String> {
    let cents = p.get("final")?.as_u64()?;
    let currency = p.get("currency").and_then(Value::as_str).unwrap_or("");
    let amount = if cents % 100 == 0 { format!("{}", cents / 100) } else { format!("{}.{:02}", cents / 100, cents % 100) };
    Some(format!("{amount} {currency}").trim_end().to_owned())
}

fn discount(p: Option<&Value>) -> Option<u64> {
    let p = p?;
    let initial = p.get("initial")?.as_u64()?;
    let fin = p.get("final")?.as_u64()?;
    (initial > fin && initial > 0).then(|| ((initial - fin) * 100 + initial / 2) / initial)
}

/// Installed games from every library, sorted by name. Skips Proton,
/// runtimes and redistributables.
pub fn installed_games() -> Vec<App> {
    let mut apps: Vec<App> = Vec::new();
    for lib in crate::game::libraries() {
        let Ok(dir) = std::fs::read_dir(lib.join("steamapps")) else { continue };
        for entry in dir.flatten() {
            let file = entry.file_name();
            let Some(file) = file.to_str() else { continue };
            if !(file.starts_with("appmanifest_") && file.ends_with(".acf")) {
                continue;
            }
            let Ok(acf) = std::fs::read_to_string(entry.path()) else { continue };
            if let Some(app) = parse_manifest(&acf) {
                if !apps.iter().any(|a| a.appid == app.appid) {
                    apps.push(app);
                }
            }
        }
    }
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
}

fn parse_manifest(acf: &str) -> Option<App> {
    let appid = crate::game::vdf_values(acf, "appid").next()?.parse().ok()?;
    let name = crate::game::vdf_values(acf, "name").next()?.to_owned();
    (!is_tooling(&name)).then_some(App { appid, name })
}

fn is_tooling(name: &str) -> bool {
    name.starts_with("Proton")
        || name.starts_with("Steam Linux Runtime")
        || name.starts_with("Steamworks Common")
        || name == "SteamVR"
}

#[derive(Debug, PartialEq)]
enum Match<'a> {
    One(&'a App),
    Many(Vec<&'a App>),
    None,
}

/// Best installed match for a spoken/typed name.
fn find<'a>(apps: &'a [App], query: &str) -> Match<'a> {
    let mut scored: Vec<(u32, &App)> = apps.iter().map(|a| (score(query, &a.name), a)).filter(|(s, _)| *s > 0).collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    let Some(&(best, top)) = scored.first() else { return Match::None };
    let tied: Vec<&App> = scored.iter().take_while(|(s, _)| *s == best).map(|(_, a)| *a).collect();
    if best == EXACT || tied.len() == 1 {
        Match::One(top)
    } else {
        Match::Many(tied.into_iter().take(5).collect())
    }
}

const EXACT: u32 = 100;

/// How well `name` matches `query`: 100 exact, 50..90 all words present,
/// 40 substring, 0 no match.
fn score(query: &str, name: &str) -> u32 {
    let q = tokens(query);
    let n = tokens(name);
    if q.is_empty() || n.is_empty() {
        return 0;
    }
    if q == n {
        return EXACT;
    }
    if q.iter().all(|t| n.contains(t)) {
        let extra = (n.len() - q.len().min(n.len())) as u32;
        return 90u32.saturating_sub(10 * extra).max(50);
    }
    let (qc, nc) = (q.concat(), n.concat());
    if qc.chars().count() >= 3 && nc.contains(&qc) {
        return 40;
    }
    0
}

/// Lowercase words without punctuation/™®; roman numerals II..X become digits.
fn tokens(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| {
            let digit = match t {
                "ii" => "2",
                "iii" => "3",
                "iv" => "4",
                "v" => "5",
                "vi" => "6",
                "vii" => "7",
                "viii" => "8",
                "ix" => "9",
                "x" => "10",
                _ => t,
            };
            digit.to_owned()
        })
        .collect()
}

/// Hand a `steam://` URL to the running Steam client.
fn open_steam_url(url: &str) -> Result<()> {
    let program = if cfg!(target_os = "macos") { "open" } else { "steam" };
    let mut child = std::process::Command::new(program)
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .with_context(|| format!("не удалось запустить `{program} {url}`"))?;
    // The bootstrapper forwards the URL to the running client and exits; reap it
    // in the background so it doesn't linger as a zombie.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apps(names: &[(u32, &str)]) -> Vec<App> {
        names.iter().map(|&(appid, name)| App { appid, name: name.into() }).collect()
    }

    #[test]
    fn exact_beats_sequel() {
        let a = apps(&[(1145350, "Hades II"), (1145360, "Hades")]);
        assert_eq!(find(&a, "hades"), Match::One(&a[1]));
        assert_eq!(find(&a, "Hades 2"), Match::One(&a[0]));
    }

    #[test]
    fn partial_and_punctuation() {
        let a = apps(&[(782330, "DOOM Eternal"), (1091500, "Cyberpunk 2077"), (282140, "SOMA")]);
        assert_eq!(find(&a, "doom"), Match::One(&a[0]));
        assert_eq!(find(&a, "cyberpunk"), Match::One(&a[1]));
        assert_eq!(find(&a, "Celeste"), Match::None);
        let b = apps(&[(1, "The Witcher® 3: Wild Hunt")]);
        assert_eq!(find(&b, "witcher 3"), Match::One(&b[0]));
    }

    #[test]
    fn ambiguous_when_tied() {
        let a = apps(&[(1, "Dark Souls III"), (2, "Dark Souls II"), (3, "Celeste")]);
        assert!(matches!(find(&a, "dark souls"), Match::Many(v) if v.len() == 2));
    }

    #[test]
    fn manifest_skips_tooling() {
        let acf = "\"AppState\"\n{\n\t\"appid\"\t\t\"1145360\"\n\t\"name\"\t\t\"Hades\"\n}\n";
        assert_eq!(parse_manifest(acf), Some(App { appid: 1145360, name: "Hades".into() }));
        let proton = "\"AppState\"\n{\n\t\"appid\"\t\t\"1493710\"\n\t\"name\"\t\t\"Proton Experimental\"\n}\n";
        assert_eq!(parse_manifest(proton), None);
    }

    #[test]
    fn store_results_reranked() {
        let body = json!({ "total": 3, "items": [
            { "type": "app", "name": "Hades II", "id": 1145350,
              "price": { "currency": "UAH", "initial": 46000, "final": 46000 }, "metascore": "94" },
            { "type": "app", "name": "Hades", "id": 1145360,
              "price": { "currency": "UAH", "initial": 51500, "final": 25750 }, "metascore": "93" },
            { "type": "app", "name": "Hades' Star", "id": 755800 }
        ]})
        .to_string();
        let installed = apps(&[(1145350, "Hades II")]);
        let items = parse_store_search(&body, "hades", &installed).unwrap();
        assert_eq!(items[0]["appid"], 1145360);
        assert_eq!(items[0]["price"], "257.50 UAH");
        assert_eq!(items[0]["discount_percent"], 50);
        assert_eq!(items[0]["installed"], false);
        assert_eq!(items[1]["appid"], 1145350);
        assert_eq!(items[1]["price"], "460 UAH");
        assert_eq!(items[1]["installed"], true);
        assert!(items[1].get("discount_percent").is_none());
        assert_eq!(items.len(), 3);
    }

    /// Hits the real store: `cargo test live_store_search -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_store_search() {
        let v = call(SEARCH_TOOL, &json!({ "query": "hades" }));
        println!("{v:#}");
        assert_eq!(v["result"], "ok");
        assert_eq!(v["items"][0]["name"], "Hades");
    }

    fn tag_list() -> Vec<(u32, String)> {
        [(1667, "Horror"), (1721, "Psychological Horror"), (3978, "Survival Horror"), (1716, "Roguelike"), (4166, "Atmospheric")]
            .iter()
            .map(|&(id, n)| (id, n.to_owned()))
            .collect()
    }

    #[test]
    fn tags_match_loosely() {
        let m = match_tags(&tag_list(), &["psychological horror".into(), "Rogue-like".into(), "Survival Horror".into()]);
        assert_eq!(m.found.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [1721, 1716, 3978]);
        assert!(m.unknown.is_empty());
    }

    #[test]
    fn unknown_tag_gets_suggestions() {
        let m = match_tags(&tag_list(), &["Cosmic Horror".into(), "Atmospheric".into()]);
        assert_eq!(m.found, [(4166, "Atmospheric".to_owned())]);
        assert_eq!(m.unknown, ["Cosmic Horror"]);
        assert_eq!(m.suggestions, ["Horror", "Psychological Horror", "Survival Horror"]);
    }

    #[test]
    fn search_page_urls() {
        assert_eq!(
            search_page_url(&[1721, 3978], None, true),
            "https://store.steampowered.com/search/?tags=1721,3978&deck_compatibility=3"
        );
        assert_eq!(
            search_page_url(&[], Some("silent hill & co"), false),
            "https://store.steampowered.com/search/?term=silent+hill+%26+co"
        );
    }

    #[test]
    fn deck_report_categories() {
        let r = |c: u64| parse_deck_report(&json!({ "success": 1, "results": { "appid": 1, "resolved_category": c } }).to_string());
        assert_eq!(r(3), Some("verified"));
        assert_eq!(r(2), Some("playable"));
        assert_eq!(r(1), Some("unsupported"));
        assert_eq!(r(0), Some("unknown"));
        assert_eq!(parse_deck_report("{}"), None);
    }

    #[test]
    fn parses_tag_list() {
        let t = parse_tags(r#"[{"tagid":1721,"name":"Psychological Horror"},{"bad":1}]"#).unwrap();
        assert_eq!(t, [(1721, "Psychological Horror".to_owned())]);
        assert!(parse_tags("[]").is_err());
    }

    /// Real store: `cargo test live_tags_and_deck -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_tags_and_deck() {
        let m = match_tags(&store_tags().unwrap(), &["Psychological Horror".into(), "Survival Horror".into()]);
        assert_eq!(m.found.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [1721, 3978]);
        assert_eq!(deck_status(1145360), Some("verified"));
        let v = call(SEARCH_TOOL, &json!({ "query": "silent hill 2" }));
        println!("{v:#}");
    }

    #[test]
    fn store_page_uses_openurl() {
        assert_eq!(store_page_url(1145360), "steam://openurl/https://store.steampowered.com/app/1145360/");
    }

    #[test]
    fn country_codes() {
        assert_eq!(normalize_country(" ua "), Some("UA".into()));
        assert_eq!(normalize_country("UKR"), None);
        assert_eq!(normalize_country("U1"), None);
    }

    #[test]
    fn appid_arg_forms() {
        assert_eq!(arg_appid(&json!({ "appid": 570 })), Some(570));
        assert_eq!(arg_appid(&json!({ "appid": 570.0 })), Some(570));
        assert_eq!(arg_appid(&json!({ "appid": 0 })), None);
        assert_eq!(arg_appid(&json!({})), None);
    }
}
