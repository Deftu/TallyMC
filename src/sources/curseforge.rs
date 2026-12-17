use anyhow::{Context, Result, bail};
use chrono::{DateTime, Utc};
use reqwest::Client;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use sqlx::PgPool;
use tracing::warn;

use super::number;
use crate::{
    config::Config,
    store::{self, MetricRow, ProjectInfo, ReleaseInfo},
};

const API: &str = "https://api.curseforge.com";
const PLATFORM: &str = "curseforge";
const MINECRAFT: i64 = 432;
/// File tags that name a mod loader rather than a game version or environment.
const LOADERS: &str =
    "fabric,forge,neoforge,quilt,liteloader,rift,cauldron,babric,ornithe,legacy fabric";

#[derive(Deserialize)]
struct Envelope<T> {
    data: T,
    pagination: Option<Pagination>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pagination {
    result_count: i64,
    total_count: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Mod {
    id: i64,
    name: String,
    slug: String,
    #[serde(default)]
    links: Links,
    logo: Option<Logo>,
    #[serde(default)]
    download_count: f64,
    #[serde(default)]
    authors: Vec<Author>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Links {
    website_url: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Logo {
    thumbnail_url: Option<String>,
}

#[derive(Deserialize)]
struct Author {
    id: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct File {
    id: i64,
    display_name: String,
    file_name: String,
    file_date: DateTime<Utc>,
    #[serde(default)]
    download_count: f64,
    #[serde(default)]
    game_versions: Vec<String>,
}

struct Api<'a> {
    http: &'a Client,
    key: &'a str,
}

impl Api<'_> {
    async fn send<T: DeserializeOwned>(
        &self,
        req: reqwest::RequestBuilder,
        what: &str,
    ) -> Result<T> {
        let res =
            req.header("x-api-key", self.key).header("Accept", "application/json").send().await?;
        let status = res.status();
        if !status.is_success() {
            bail!("{what} returned {status}: {}", res.text().await.unwrap_or_default());
        }
        res.json().await.with_context(|| format!("reading {what}"))
    }

    /// Reads every page of a list endpoint. `url` must already have a query string.
    async fn all<T: DeserializeOwned>(&self, url: &str, what: &str) -> Result<Vec<T>> {
        let mut out = Vec::new();
        loop {
            let page_url = format!("{url}&pageSize=50&index={}", out.len());
            let page: Envelope<Vec<T>> = self.send(self.http.get(page_url), what).await?;
            let count = page.data.len();
            out.extend(page.data);
            let total = page.pagination.map_or(0, |p| p.total_count.max(p.result_count)) as usize;
            // CurseForge refuses an index past 10,000.
            if count == 0 || out.len() >= total || out.len() >= 9950 {
                return Ok(out);
            }
        }
    }
}

pub async fn collect_points(
    pool: &PgPool,
    http: &Client,
    config: &Config,
    cookie: &str,
) -> Result<()> {
    let res = http
        .get("https://authors.curseforge.com/_api/reward-store/user-points")
        .header("Cookie", cookie_header(cookie))
        .send()
        .await?;
    let status = res.status();
    if !status.is_success() {
        bail!(
            "the points request returned {status}. The cookie has probably expired. Copy a fresh one from authors.curseforge.com"
        );
    }
    let body: Value = res.json().await.context("reading the points response")?;
    let Some(points) = number(&body["userPoints"]) else {
        bail!("the points response had no userPoints field: {body}");
    };
    let usd = points * config.curseforge.point_value_usd;
    store::insert_balance(pool, PLATFORM, Utc::now(), usd, None, Some(points)).await
}

pub async fn collect_projects(
    pool: &PgPool,
    http: &Client,
    config: &Config,
    key: &str,
) -> Result<()> {
    let api = Api { http, key };
    let cf = &config.curseforge;
    let mut mod_ids = cf.project_ids.clone();

    if let Some(author) = cf.author_id {
        let url = format!("{API}/v1/mods/search?gameId={MINECRAFT}&authorId={author}");
        let found: Vec<Mod> = api.all(&url, "the CurseForge project search").await?;
        // Only keep results the author is actually credited on, in case the filter is ignored.
        mod_ids.extend(
            found.iter().filter(|m| m.authors.iter().any(|a| a.id == author)).map(|m| m.id),
        );
    }

    mod_ids.sort_unstable();
    mod_ids.dedup();
    if mod_ids.is_empty() {
        return Ok(());
    }

    let mods: Envelope<Vec<Mod>> = api
        .send(
            http.post(format!("{API}/v1/mods")).json(&json!({ "modIds": mod_ids })),
            "the CurseForge project lookup",
        )
        .await?;

    let now = Utc::now();
    let today = now.date_naive();
    let mut rows = Vec::new();

    for m in mods.data {
        let url =
            m.links.website_url.clone().unwrap_or_else(|| {
                format!("https://www.curseforge.com/minecraft/mc-mods/{}", m.slug)
            });
        let project_id = store::upsert_project(
            pool,
            &ProjectInfo {
                platform: PLATFORM,
                external_id: &m.id.to_string(),
                slug: &m.slug,
                name: &m.name,
                icon_url: m.logo.as_ref().and_then(|l| l.thumbnail_url.as_deref()),
                url: &url,
                group_key: &config.group_for(&m.slug),
            },
        )
        .await?;

        let total = m.download_count as i64;
        let previous = store::record_counter(pool, project_id, "downloads", now, total).await?;
        if let Some(previous) = previous.filter(|p| total > *p) {
            rows.push(MetricRow::new(
                today,
                project_id,
                "downloads",
                "",
                "",
                (total - previous) as f64,
            ));
        }

        // No file can have gained downloads if the project total hasn't, and big projects have
        // thousands of files, so the file list is only read when something changed.
        if previous == Some(total) {
            continue;
        }
        if let Err(e) = collect_files(pool, &api, m.id, project_id, today, &mut rows).await {
            warn!("couldn't read the files of {}: {e:#}", m.name);
        }
    }

    store::add_metrics(pool, &rows).await
}

/// CurseForge only exposes running totals, so the growth of each file since the last run is split
/// evenly over the game versions and loaders that file lists.
async fn collect_files(
    pool: &PgPool,
    api: &Api<'_>,
    mod_id: i64,
    project_id: i64,
    today: chrono::NaiveDate,
    rows: &mut Vec<MetricRow>,
) -> Result<()> {
    let url = format!("{API}/v1/mods/{mod_id}/files?");
    for f in api.all::<File>(&url, "the CurseForge file list").await? {
        let (loaders, game_versions): (Vec<String>, Vec<String>) = f
            .game_versions
            .into_iter()
            .filter(|v| is_loader(v) || is_game_version(v))
            .partition(|v| is_loader(v));
        let release = ReleaseInfo {
            external_id: f.id.to_string(),
            version_number: f.file_name,
            name: f.display_name,
            published_at: f.file_date,
            game_versions,
            loaders: loaders.iter().map(|l| l.to_lowercase()).collect(),
            downloads: f.download_count as i64,
        };

        let Some(previous) = store::upsert_release(pool, project_id, &release).await? else {
            continue;
        };
        let delta = (release.downloads - previous) as f64;
        if delta <= 0.0 {
            continue;
        }
        for (dimension, values) in
            [("game_version", &release.game_versions), ("loader", &release.loaders)]
        {
            for (value, amount) in split_evenly(values, delta) {
                rows.push(MetricRow::new(today, project_id, "downloads", dimension, value, amount));
            }
        }
    }
    Ok(())
}

fn split_evenly(values: &[String], amount: f64) -> Vec<(&str, f64)> {
    if values.is_empty() {
        return vec![("unknown", amount)];
    }
    values.iter().map(|v| (v.as_str(), amount / values.len() as f64)).collect()
}

/// CURSEFORGE_COOKIE can be a whole Cookie header copied from the browser, such as
/// `SiteUserToken=…`, or a bare value of the older `cf_auth` cookie.
fn cookie_header(cookie: &str) -> String {
    let named = cookie.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty()
            && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    });
    if named { cookie.to_owned() } else { format!("cf_auth={cookie}") }
}

fn is_loader(v: &str) -> bool {
    LOADERS.split(',').any(|l| l.eq_ignore_ascii_case(v))
}

/// Release and snapshot-free versions like 1.21.1 or 26.1.
fn is_game_version(v: &str) -> bool {
    let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let mut parts = v.split('.');
    matches!((parts.next(), parts.next()), (Some(a), Some(b)) if number(a) && number(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_file_tags() {
        assert!(is_game_version("1.21.1"));
        assert!(is_game_version("26.1"));
        assert!(!is_game_version("Java 21"));
        assert!(!is_game_version("1.21-Snapshot"));
        assert!(is_loader("NeoForge"));
        assert!(!is_loader("Client"));
    }

    #[test]
    fn accepts_whole_cookie_headers() {
        assert_eq!(cookie_header("abc.def"), "cf_auth=abc.def");
        assert_eq!(cookie_header("s%3Aabc.def.ghi"), "cf_auth=s%3Aabc.def.ghi");
        assert_eq!(cookie_header("session=s%3Aabc; theme=dark"), "session=s%3Aabc; theme=dark");
    }

    #[test]
    fn splits_growth_over_tags() {
        let tags = ["1.20.1".to_owned(), "1.21.1".to_owned()];
        assert_eq!(split_evenly(&tags, 10.0), vec![("1.20.1", 5.0), ("1.21.1", 5.0)]);
        assert_eq!(split_evenly(&[], 4.0), vec![("unknown", 4.0)]);
    }
}
