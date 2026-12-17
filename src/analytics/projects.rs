use std::collections::{BTreeMap, HashMap};

use anyhow::Result;
use chrono::{DateTime, Days, NaiveDate, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgPool};

use super::{Window, day_list, group_names, metric_by_day, sum};

#[derive(Serialize, Default)]
pub struct PlatformLink {
    pub platform: String,
    pub url: String,
    /// All-time downloads on this platform.
    pub downloads: i64,
}

/// One project, merged across platforms when the slugs match.
#[derive(Serialize, Default)]
pub struct ProjectRow {
    pub key: String,
    pub name: String,
    pub icon_url: Option<String>,
    pub platforms: Vec<PlatformLink>,
    pub downloads: f64,
    pub downloads_previous: f64,
    pub views: f64,
    pub revenue: f64,
    pub modrinth_downloads: f64,
    pub total_downloads: i64,
    pub followers: i64,
    pub trend: Vec<f64>,
    pub latest_version: Option<String>,
    pub last_release: Option<DateTime<Utc>>,
}

#[derive(FromRow)]
struct ProjectRecord {
    id: i64,
    group_key: String,
    platform: String,
    name: String,
    icon_url: Option<String>,
    url: String,
}

pub async fn projects(pool: &PgPool, w: &Window) -> Result<Vec<ProjectRow>> {
    let (start, end) = w.bounds();
    let (pstart, _) = w.previous();
    let days = day_list(start, end);

    // Modrinth first, so its name and icon win when a project is on both platforms.
    let records: Vec<ProjectRecord> = sqlx::query_as(
        "SELECT id, group_key, platform, name, icon_url, url FROM project
         ORDER BY (platform = 'modrinth') DESC, first_seen",
    )
    .fetch_all(pool)
    .await?;
    let metrics: Vec<(i64, String, NaiveDate, f64)> = sqlx::query_as(
        "SELECT project_id, metric, day, value FROM daily_metric
         WHERE dimension = '' AND day BETWEEN $1 AND $2",
    )
    .bind(pstart)
    .bind(end)
    .fetch_all(pool)
    .await?;
    let counters: Vec<(i64, String, i64)> = sqlx::query_as(
        "SELECT DISTINCT ON (project_id, counter) project_id, counter, value FROM counter_snapshot
         ORDER BY project_id, counter, taken_at DESC",
    )
    .fetch_all(pool)
    .await?;
    // Modrinth version numbers are proper versions; CurseForge only has file names.
    let releases: Vec<(String, String, DateTime<Utc>)> = sqlx::query_as(
        "SELECT DISTINCT ON (p.group_key) p.group_key, r.version_number,
                MAX(r.published_at) OVER (PARTITION BY p.group_key)
         FROM release r JOIN project p ON p.id = r.project_id
         ORDER BY p.group_key, (p.platform = 'modrinth') DESC, r.published_at DESC, r.version_number DESC",
    )
    .fetch_all(pool)
    .await?;

    let mut rows: BTreeMap<String, ProjectRow> = BTreeMap::new();
    // Database ID to group key and index in that group's platform list.
    let mut owner: HashMap<i64, (String, usize)> = HashMap::new();
    for r in records {
        let row = rows.entry(r.group_key.clone()).or_insert_with(|| ProjectRow {
            key: r.group_key.clone(),
            name: r.name,
            trend: vec![0.0; days.len()],
            ..Default::default()
        });
        row.icon_url = row.icon_url.take().or(r.icon_url);
        owner.insert(r.id, (r.group_key, row.platforms.len()));
        row.platforms.push(PlatformLink { platform: r.platform, url: r.url, downloads: 0 });
    }

    for (project_id, metric, day, value) in metrics {
        let Some((key, index)) = owner.get(&project_id) else { continue };
        let row = rows.get_mut(key).unwrap();
        match (metric.as_str(), day >= start) {
            ("downloads", true) => {
                row.downloads += value;
                if row.platforms[*index].platform == "modrinth" {
                    row.modrinth_downloads += value;
                }
                row.trend[(day - start).num_days() as usize] += value;
            }
            ("downloads", false) => row.downloads_previous += value,
            ("views", true) => row.views += value,
            ("revenue", true) => row.revenue += value,
            _ => {}
        }
    }

    for (project_id, counter, value) in counters {
        let Some((key, index)) = owner.get(&project_id) else { continue };
        let row = rows.get_mut(key).unwrap();
        match counter.as_str() {
            "downloads" => {
                row.total_downloads += value;
                row.platforms[*index].downloads += value;
            }
            "followers" => row.followers += value,
            _ => {}
        }
    }

    for (key, version, at) in releases {
        if let Some(row) = rows.get_mut(&key) {
            row.latest_version = Some(version);
            row.last_release = Some(at);
        }
    }

    let mut out: Vec<_> =
        rows.into_values().filter(|r| w.group().is_none_or(|g| g == r.key)).collect();
    out.sort_by(|a, b| b.downloads.total_cmp(&a.downloads));
    Ok(out)
}

#[derive(Serialize)]
pub struct ReleaseImpact {
    pub key: String,
    pub project: String,
    pub day: NaiveDate,
    pub versions: Vec<String>,
    pub platforms: Vec<String>,
    pub game_versions: Vec<String>,
    /// Average downloads per day in the week before and the week after the release day.
    pub before: f64,
    pub after: Option<f64>,
}

#[derive(FromRow)]
struct ReleaseDay {
    key: String,
    day: NaiveDate,
    versions: Vec<String>,
    platforms: Vec<String>,
    game_versions: Vec<String>,
}

/// Files uploaded on the same day count as one release.
pub async fn releases(pool: &PgPool, w: &Window) -> Result<Vec<ReleaseImpact>> {
    let (start, end) = w.bounds();
    let rows: Vec<ReleaseDay> = sqlx::query_as(
        "SELECT p.group_key AS key, (r.published_at AT TIME ZONE 'UTC')::date AS day,
                array_agg(DISTINCT r.version_number) AS versions,
                array_agg(DISTINCT p.platform) AS platforms,
                COALESCE(array_agg(DISTINCT gv) FILTER (WHERE gv IS NOT NULL), '{}') AS game_versions
         FROM release r
         JOIN project p ON p.id = r.project_id
         LEFT JOIN LATERAL unnest(r.game_versions) gv ON true
         WHERE (r.published_at AT TIME ZONE 'UTC')::date BETWEEN $1 AND $2
           AND ($3::text IS NULL OR p.group_key = $3)
         GROUP BY 1, 2
         ORDER BY 2 DESC
         LIMIT 200",
    )
    .bind(start)
    .bind(end)
    .bind(w.group())
    .fetch_all(pool)
    .await?;

    let names = group_names(pool).await?;
    let today = Utc::now().date_naive();
    let mut out = Vec::new();
    for r in rows {
        let week = |from: NaiveDate, to: NaiveDate| {
            metric_by_day(pool, "downloads", None, Some(&r.key), from, to)
        };
        let before = sum(&week(r.day - Days::new(7), r.day - Days::new(1)).await?) / 7.0;
        let after_end = r.day + Days::new(7);
        let after = if after_end < today {
            Some(sum(&week(r.day + Days::new(1), after_end).await?) / 7.0)
        } else {
            None
        };
        out.push(ReleaseImpact {
            project: names.get(&r.key).cloned().unwrap_or_else(|| r.key.clone()),
            key: r.key,
            day: r.day,
            versions: r.versions,
            platforms: r.platforms,
            game_versions: r.game_versions,
            before,
            after,
        });
    }
    Ok(out)
}

#[derive(Serialize)]
pub struct PublicProject {
    pub key: String,
    pub name: String,
    pub icon_url: Option<String>,
    pub downloads: i64,
    pub downloads_last_30_days: i64,
    pub followers: i64,
    pub platforms: Vec<PlatformLink>,
    pub latest_version: Option<String>,
    pub latest_release: Option<DateTime<Utc>>,
}

#[derive(Serialize)]
pub struct PublicStats {
    pub updated_at: Option<DateTime<Utc>>,
    pub downloads: i64,
    pub projects: Vec<PublicProject>,
}

/// Figures anyone could already read off Modrinth and CurseForge. Earnings, audience breakdowns and
/// supporters stay out.
pub async fn public_stats(pool: &PgPool) -> Result<PublicStats> {
    let mut projects: Vec<PublicProject> = projects(pool, &Window { days: 30, group: None })
        .await?
        .into_iter()
        .map(|p| PublicProject {
            key: p.key,
            name: p.name,
            icon_url: p.icon_url,
            downloads: p.total_downloads,
            downloads_last_30_days: p.downloads.round() as i64,
            followers: p.followers,
            platforms: p.platforms,
            latest_version: p.latest_version,
            latest_release: p.last_release,
        })
        .collect();
    projects.sort_by_key(|p| std::cmp::Reverse(p.downloads));
    let updated_at = sqlx::query_scalar("SELECT MAX(finished_at) FROM collector_run WHERE ok")
        .fetch_one(pool)
        .await?;
    Ok(PublicStats { updated_at, downloads: projects.iter().map(|p| p.downloads).sum(), projects })
}
