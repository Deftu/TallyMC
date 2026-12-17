mod overview;
mod projects;
mod series;
mod support;

use std::collections::HashMap;

use anyhow::Result;
use chrono::{Days, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;

pub use overview::{Overview, overview};
pub use projects::{ProjectRow, PublicStats, ReleaseImpact, projects, public_stats, releases};
pub use series::{
    Breakdown, BreakdownParams, SeriesParams, Timeseries, Weekday, breakdown, timeseries, weekdays,
};
pub use support::{Support, support};

type Daily = HashMap<NaiveDate, f64>;

#[derive(Deserialize, Clone)]
pub struct Window {
    #[serde(default = "default_days")]
    pub days: i64,
    pub group: Option<String>,
}

fn default_days() -> i64 {
    30
}

impl Window {
    pub fn bounds(&self) -> (NaiveDate, NaiveDate) {
        let end = Utc::now().date_naive();
        (end - Days::new(self.days.clamp(1, 1000) as u64 - 1), end)
    }

    pub fn previous(&self) -> (NaiveDate, NaiveDate) {
        let (start, end) = self.bounds();
        let len = (end - start).num_days() as u64 + 1;
        (start - Days::new(len), start - Days::new(1))
    }

    fn group(&self) -> Option<&str> {
        self.group.as_deref().filter(|g| !g.is_empty())
    }
}

#[derive(Serialize)]
pub struct Stat {
    pub value: f64,
    pub previous: f64,
    pub trend: Vec<f64>,
}

impl Stat {
    fn new(days: &[NaiveDate], current: &Daily, previous: &Daily) -> Self {
        Self { value: sum(current), previous: sum(previous), trend: fill(days, current) }
    }
}

fn day_list(start: NaiveDate, end: NaiveDate) -> Vec<NaiveDate> {
    start.iter_days().take_while(|d| *d <= end).collect()
}

fn fill(days: &[NaiveDate], values: &Daily) -> Vec<f64> {
    days.iter().map(|d| values.get(d).copied().unwrap_or(0.0)).collect()
}

fn sum(map: &Daily) -> f64 {
    map.values().sum()
}

fn add_into(target: &mut Daily, more: Daily) {
    for (d, v) in more {
        *target.entry(d).or_default() += v;
    }
}

/// Project totals of one metric per day, optionally for one platform or project group.
async fn metric_by_day(
    pool: &PgPool,
    metric: &str,
    platform: Option<&str>,
    group: Option<&str>,
    start: NaiveDate,
    end: NaiveDate,
) -> Result<Daily> {
    let rows: Vec<(NaiveDate, f64)> = sqlx::query_as(
        "SELECT m.day, SUM(m.value)::float8
         FROM daily_metric m JOIN project p ON p.id = m.project_id
         WHERE m.metric = $1 AND m.dimension = '' AND m.day BETWEEN $2 AND $3
           AND ($4::text IS NULL OR p.platform = $4) AND ($5::text IS NULL OR p.group_key = $5)
         GROUP BY m.day",
    )
    .bind(metric)
    .bind(start)
    .bind(end)
    .bind(platform)
    .bind(group)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().collect())
}

/// CurseForge earnings per day: the growth in points between readings. Drops are redemptions, not
/// negative earnings, so they're ignored.
async fn curseforge_earned_by_day(
    pool: &PgPool,
    rate: f64,
    start: NaiveDate,
    end: NaiveDate,
) -> Result<Daily> {
    let rows: Vec<(NaiveDate, f64)> = sqlx::query_as(
        "WITH s AS (
            SELECT taken_at, raw_value - LAG(raw_value) OVER (ORDER BY taken_at) AS d
            FROM balance_snapshot WHERE platform = 'curseforge' AND raw_value IS NOT NULL
         )
         SELECT (taken_at AT TIME ZONE 'UTC')::date AS day, SUM(GREATEST(d, 0))::float8 * $1
         FROM s WHERE d IS NOT NULL AND (taken_at AT TIME ZONE 'UTC')::date BETWEEN $2 AND $3
         GROUP BY 1",
    )
    .bind(rate)
    .bind(start)
    .bind(end)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().collect())
}

/// Supporter payments per day. Only US dollars are counted; GitHub always pays in them, and Ko-fi
/// pays in whatever currency the creator picked.
async fn income_by_day(
    pool: &PgPool,
    source: Option<&str>,
    start: NaiveDate,
    end: NaiveDate,
) -> Result<Daily> {
    let rows: Vec<(NaiveDate, f64)> = sqlx::query_as(
        "SELECT (received_at AT TIME ZONE 'UTC')::date, SUM(amount)::float8 FROM income
         WHERE currency = 'USD' AND ($1::text IS NULL OR source = $1)
           AND (received_at AT TIME ZONE 'UTC')::date BETWEEN $2 AND $3
         GROUP BY 1",
    )
    .bind(source)
    .bind(start)
    .bind(end)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().collect())
}

/// Display name for each group: the Modrinth name when there is one, since it's usually the cleaner title.
async fn group_names(pool: &PgPool) -> Result<HashMap<String, String>> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT DISTINCT ON (group_key) group_key, name FROM project
         ORDER BY group_key, (platform = 'modrinth') DESC, first_seen",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().collect())
}
