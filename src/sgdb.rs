//! SteamGridDB v2 API client (blocking; call from worker threads).
use crate::model::ArtKind;
use anyhow::{anyhow, bail, Context, Result};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use std::time::Duration;

const BASE: &str = "https://www.steamgriddb.com/api/v2";
/// Safety cap on paginated asset listings (SGDB pages are 50 items).
const MAX_PAGES: u32 = 6;

#[derive(Clone, Debug)]
pub struct GameHit { pub id: u64, pub name: String, pub year: Option<i32>, pub verified: bool }

#[derive(Clone, Debug)]
pub struct Asset {
    pub id: u64,
    pub url: String,
    pub thumb: String,
    pub style: String,
    pub width: u32,
    pub height: u32,
    pub mime: String,
    pub score: i64,
    pub author: String,
    pub animated: bool,
}

#[derive(Clone, Debug)]
pub struct Query<'a> { pub styles: &'a [String], pub animated: bool, pub nsfw: bool, pub humor: bool }

#[derive(Clone)]
pub struct Client {
    key: String,
    http: reqwest::blocking::Client,
}

// ---- wire types (everything not guaranteed is Option) ----

#[derive(Deserialize)]
struct Envelope<T> {
    success: bool,
    data: Option<T>,
    #[serde(default)]
    errors: Option<Vec<serde_json::Value>>,
    #[serde(default)]
    limit: Option<u32>,
}

#[derive(Deserialize)]
struct RawGame {
    id: u64,
    name: String,
    #[serde(default)]
    release_date: Option<i64>,
    #[serde(default)]
    verified: Option<bool>,
}

#[derive(Deserialize)]
struct RawAuthor {
    #[serde(default)]
    name: Option<String>,
}

#[derive(Deserialize)]
struct RawAsset {
    id: u64,
    #[serde(default)]
    score: Option<i64>,
    #[serde(default)]
    style: Option<String>,
    #[serde(default)]
    width: Option<u32>,
    #[serde(default)]
    height: Option<u32>,
    #[serde(default)]
    mime: Option<String>,
    url: String,
    #[serde(default)]
    thumb: Option<String>,
    #[serde(default)]
    author: Option<RawAuthor>,
}

impl From<RawGame> for GameHit {
    fn from(g: RawGame) -> Self {
        GameHit {
            id: g.id,
            name: g.name,
            year: g.release_date.and_then(year_from_unix),
            verified: g.verified.unwrap_or(false),
        }
    }
}

impl From<RawAsset> for Asset {
    fn from(a: RawAsset) -> Self {
        let mime = a.mime.unwrap_or_default();
        let thumb = a.thumb.unwrap_or_else(|| a.url.clone());
        let animated = looks_animated(&mime, &a.url, &thumb);
        Asset {
            id: a.id,
            url: a.url,
            thumb,
            style: a.style.unwrap_or_default(),
            width: a.width.unwrap_or(0),
            height: a.height.unwrap_or(0),
            mime,
            score: a.score.unwrap_or(0),
            author: a.author.and_then(|a| a.name).unwrap_or_default(),
            animated,
        }
    }
}

/// SGDB serves animated assets as image/webp or image/png (APNG) with a `.webm`
/// video thumbnail; static assets get an image thumbnail. Gifs are always animated.
fn looks_animated(mime: &str, url: &str, thumb: &str) -> bool {
    let t = thumb.to_ascii_lowercase();
    mime == "image/gif" || url.to_ascii_lowercase().ends_with(".gif") || t.ends_with(".webm") || t.ends_with(".mp4")
}

/// Civil year of a unix timestamp (UTC).
fn year_from_unix(secs: i64) -> Option<i32> {
    if secs <= 0 {
        return None;
    }
    // days since 1970-01-01 -> civil date (Howard Hinnant's algorithm)
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    i32::try_from(y).ok()
}

fn kind_path(kind: ArtKind) -> &'static str {
    match kind {
        ArtKind::Grid | ArtKind::WideGrid => "grids",
        ArtKind::Hero => "heroes",
        ArtKind::Logo => "logos",
        ArtKind::Icon => "icons",
    }
}

fn kind_params(kind: ArtKind, q: &Query) -> Vec<(&'static str, String)> {
    let mut p: Vec<(&'static str, String)> = Vec::new();
    if !q.styles.is_empty() {
        p.push(("styles", q.styles.join(",")));
    }
    p.push(("types", if q.animated { "static,animated" } else { "static" }.into()));
    p.push(("nsfw", if q.nsfw { "any" } else { "false" }.into()));
    p.push(("humor", if q.humor { "any" } else { "false" }.into()));
    let mimes = match kind {
        ArtKind::Grid | ArtKind::WideGrid | ArtKind::Hero => "image/png,image/jpeg,image/webp",
        ArtKind::Logo => "image/png,image/webp",
        ArtKind::Icon => "image/png,image/vnd.microsoft.icon",
    };
    p.push(("mimes", mimes.into()));
    match kind {
        ArtKind::Grid => p.push(("dimensions", "600x900,342x482,660x930".into())),
        ArtKind::WideGrid => p.push(("dimensions", "920x430,460x215".into())),
        _ => {}
    }
    p
}

fn format_errors(errors: &Option<Vec<serde_json::Value>>) -> String {
    match errors {
        Some(e) if !e.is_empty() => e
            .iter()
            .map(|v| v.as_str().map(str::to_owned).unwrap_or_else(|| v.to_string()))
            .collect::<Vec<_>>()
            .join("; "),
        _ => "unknown error".into(),
    }
}

impl Client {
    pub fn new(api_key: &str) -> Self {
        let http = reqwest::blocking::Client::builder()
            .user_agent("frostshelf/0.1")
            .timeout(Duration::from_secs(20))
            .build()
            .expect("failed to build HTTP client");
        Client { key: api_key.trim().to_owned(), http }
    }

    /// GET an API path and unwrap the {"success","data"} envelope.
    fn get<T: DeserializeOwned>(&self, path: &str, params: &[(&str, String)]) -> Result<(T, Option<u32>)> {
        if self.key.is_empty() {
            bail!("no SteamGridDB API key set");
        }
        let url = format!("{BASE}{path}");
        let resp = self
            .http
            .get(&url)
            .bearer_auth(&self.key)
            .query(params)
            .send()
            .with_context(|| format!("SteamGridDB request failed: {path}"))?;
        let status = resp.status();
        if status == reqwest::StatusCode::UNAUTHORIZED {
            bail!("invalid SteamGridDB API key (HTTP 401)");
        }
        let body = resp.text().context("reading SteamGridDB response")?;
        let env: Envelope<T> = match serde_json::from_str(&body) {
            Ok(e) => e,
            Err(e) => {
                if !status.is_success() {
                    bail!("SteamGridDB HTTP {status} for {path}");
                }
                return Err(anyhow!(e).context(format!("unexpected SteamGridDB response for {path}")));
            }
        };
        if !env.success || !status.is_success() {
            bail!("SteamGridDB error (HTTP {status}): {}", format_errors(&env.errors));
        }
        let data = env.data.ok_or_else(|| anyhow!("SteamGridDB response for {path} had no data"))?;
        Ok((data, env.limit))
    }

    pub fn search(&self, term: &str) -> Result<Vec<GameHit>> {
        let term = term.trim();
        if term.is_empty() {
            return Ok(vec![]);
        }
        let path = format!("/search/autocomplete/{}", urlencoding::encode(term));
        let (games, _) = self.get::<Vec<RawGame>>(&path, &[])?;
        Ok(games.into_iter().map(GameHit::from).collect())
    }

    /// Look up a single game by SteamGridDB id.
    #[allow(dead_code)] // kept for "match by Steam appid"
    pub fn game_by_id(&self, id: u64) -> Result<GameHit> {
        let (g, _) = self.get::<RawGame>(&format!("/games/id/{id}"), &[])?;
        Ok(g.into())
    }

    /// Look up the SteamGridDB game for a real Steam appid.
    #[allow(dead_code)] // kept for "match by Steam appid"
    pub fn game_by_steam_appid(&self, steam_appid: u32) -> Result<GameHit> {
        let (g, _) = self.get::<RawGame>(&format!("/games/steam/{steam_appid}"), &[])?;
        Ok(g.into())
    }

    fn list_assets(&self, base_path: String, kind: ArtKind, q: &Query) -> Result<Vec<Asset>> {
        let params = kind_params(kind, q);
        let mut out: Vec<Asset> = Vec::new();
        for page in 0..MAX_PAGES {
            let mut p = params.clone();
            p.push(("page", page.to_string()));
            let (raw, limit) = self.get::<Vec<RawAsset>>(&base_path, &p)?;
            let n = raw.len();
            out.extend(raw.into_iter().map(Asset::from));
            // No/zero limit reported means unpaginated; a short page is the last one.
            match limit {
                Some(l) if l > 0 && n as u32 >= l => continue,
                _ => break,
            }
        }
        // Static-only query: drop anything that still looks animated.
        if !q.animated {
            out.retain(|a| !a.animated);
        }
        out.sort_by(|a, b| b.score.cmp(&a.score));
        Ok(out)
    }

    /// Lists assets of `kind` for a SteamGridDB game id (Grid=600x900, WideGrid=920x430/460x215).
    pub fn assets(&self, game_id: u64, kind: ArtKind, q: &Query) -> Result<Vec<Asset>> {
        self.list_assets(format!("/{}/game/{game_id}", kind_path(kind)), kind, q)
    }

    /// Lists assets using a real Steam appid (/{kind}/steam/{id}) — useful for matching.
    #[allow(dead_code)] // kept for "match by Steam appid"
    pub fn assets_by_steam_appid(&self, steam_appid: u32, kind: ArtKind, q: &Query) -> Result<Vec<Asset>> {
        self.list_assets(format!("/{}/steam/{steam_appid}", kind_path(kind)), kind, q)
    }

    /// Download raw bytes (CDN URLs need no auth).
    pub fn download(&self, url: &str) -> Result<Vec<u8>> {
        let resp = self.http.get(url).send().with_context(|| format!("download failed: {url}"))?;
        let status = resp.status();
        if !status.is_success() {
            bail!("download failed: HTTP {status} for {url}");
        }
        Ok(resp.bytes().context("reading download body")?.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn year_conversion() {
        assert_eq!(year_from_unix(1487959200), Some(2017));
        assert_eq!(year_from_unix(1756944000), Some(2025));
        assert_eq!(year_from_unix(0), None);
        assert_eq!(year_from_unix(946_684_800), Some(2000)); // 2000-01-01
        assert_eq!(year_from_unix(946_684_799), Some(1999));
    }

    #[test]
    fn animated_detection() {
        assert!(looks_animated("image/webp", "https://x/a.webp", "https://x/thumb/a.webm"));
        assert!(looks_animated("image/png", "https://x/a.png", "https://x/thumb/a.webm"));
        assert!(!looks_animated("image/webp", "https://x/a.webp", "https://x/thumb/a.png"));
        assert!(looks_animated("image/gif", "https://x/a.gif", "https://x/a.gif"));
    }

    fn read_key() -> Option<String> {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("sgdb_key.txt");
        let k = std::fs::read_to_string(p).ok()?;
        let k = k.trim().to_owned();
        (!k.is_empty()).then_some(k)
    }

    #[test]
    fn bad_key_is_401() {
        if read_key().is_none() {
            eprintln!("sgdb_key.txt missing; skipping network test");
            return;
        }
        let c = Client::new("not-a-real-key");
        let err = c.search("Hollow Knight").unwrap_err().to_string();
        assert!(err.contains("invalid SteamGridDB API key"), "{err}");
    }

    #[test]
    fn live_hollow_knight() {
        let Some(key) = read_key() else {
            eprintln!("sgdb_key.txt missing; skipping live SteamGridDB test");
            return;
        };
        let c = Client::new(&key);
        let hits = c.search("Hollow Knight").expect("search");
        assert!(!hits.is_empty());
        let hk = &hits[0];
        println!("first hit: {} {} {:?} verified={}", hk.id, hk.name, hk.year, hk.verified);

        let byid = c.game_by_id(hk.id).expect("game_by_id");
        assert_eq!(byid.id, hk.id);

        let styles = vec!["alternate".to_string()];
        let q = Query { styles: &styles, animated: false, nsfw: false, humor: true };
        let grids = c.assets(hk.id, ArtKind::Grid, &q).expect("grids");
        assert!(!grids.is_empty());
        assert!(grids.iter().all(|a| a.style == "alternate"));
        assert!(grids.windows(2).all(|w| w[0].score >= w[1].score));
        println!("grids(alternate, static): {}", grids.len());

        let qa = Query { styles: &[], animated: true, nsfw: false, humor: true };
        let anim = c.assets(hk.id, ArtKind::Grid, &qa).expect("grids animated");
        let n_anim = anim.iter().filter(|a| a.animated).count();
        let mut mimes: Vec<&str> = anim.iter().filter(|a| a.animated).map(|a| a.mime.as_str()).collect();
        mimes.sort();
        mimes.dedup();
        println!("grids(any style, static+animated): {} ({} animated, mimes {:?})", anim.len(), n_anim, mimes);

        let wide = c.assets(hk.id, ArtKind::WideGrid, &qa).expect("wide");
        println!("wide grids: {}", wide.len());
        let q_any = Query { styles: &[], animated: false, nsfw: false, humor: true };
        for kind in [ArtKind::Hero, ArtKind::Logo, ArtKind::Icon] {
            let a = c.assets(hk.id, kind, &q_any).expect("assets");
            println!("{kind:?}: {} (first author {:?})", a.len(), a.first().map(|x| &x.author));
        }

        let by_steam = c.assets_by_steam_appid(367520, ArtKind::Hero, &q_any).expect("steam appid");
        println!("heroes via steam appid 367520: {}", by_steam.len());

        let bytes = c.download(&grids[0].thumb).expect("download");
        assert!(!bytes.is_empty());
    }
}
