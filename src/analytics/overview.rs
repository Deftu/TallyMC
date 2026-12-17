use anyhow::Result;
use chrono::{DateTime, Datelike, Months, NaiveDate, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgPool};

use super::{
    Daily, Stat, Window, add_into, curseforge_earned_by_day, day_list, income_by_day,
    metric_by_day, sum,
};

#[derive(Serialize, FromRow)]
pub struct Balance {
    pub platform: String,
    pub balance_usd: f64,
    pub taken_at: DateTime<Utc>,
}

#[derive(Serialize, FromRow)]
pub struct SourceStatus {
    pub source: String,
    pub ok: bool,
    pub finished_at: DateTime<Utc>,
    pub message: Option<String>,
}

#[derive(Serialize)]
pub struct Overview {
    pub start: NaiveDate,
    pub end: NaiveDate,
    pub downloads: Stat,
    pub views: Stat,
    /// Platform earnings only, so earnings per download stay meaningful.
    pub revenue: Stat,
    /// True when the revenue figures leave out CurseForge, which only reports account-wide points.
    pub revenue_partial: bool,
    /// Ko-fi and GitHub Sponsors. Missing when looking at one project, or when nothing came in yet.
    pub support: Option<Stat>,
    pub followers_gained: f64,
    pub month_to_date: f64,
    pub month_projection: f64,
    pub lifetime: f64,
    pub balances: Vec<Balance>,
    pub sources: Vec<SourceStatus>,
    pub has_data: bool,
}

/// Platform earnings per day. CurseForge points only exist account-wide, so a single project
/// leaves them out.
async fn earnings(
    pool: &PgPool,
    rate: f64,
    group: Option<&str>,
    start: NaiveDate,
    end: NaiveDate,
) -> Result<Daily> {
    let mut days = metric_by_day(pool, "revenue", None, group, start, end).await?;
    if group.is_none() {
        add_into(&mut days, curseforge_earned_by_day(pool, rate, start, end).await?);
    }
    Ok(days)
}

async fn metric_stat(pool: &PgPool, metric: &str, days: &[NaiveDate], w: &Window) -> Result<Stat> {
    let ((start, end), (pstart, pend)) = (w.bounds(), w.previous());
    Ok(Stat::new(
        days,
        &metric_by_day(pool, metric, None, w.group(), start, end).await?,
        &metric_by_day(pool, metric, None, w.group(), pstart, pend).await?,
    ))
}

pub async fn overview(pool: &PgPool, rate: f64, w: &Window) -> Result<Overview> {
    let (start, end) = w.bounds();
    let (pstart, pend) = w.previous();
    let days = day_list(start, end);
    let group = w.group();

    let downloads = metric_stat(pool, "downloads", &days, w).await?;
    let views = metric_stat(pool, "views", &days, w).await?;
    let revenue = Stat::new(
        &days,
        &earnings(pool, rate, group, start, end).await?,
        &earnings(pool, rate, group, pstart, pend).await?,
    );

    let (has_income, has_data): (bool, bool) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM income),
                EXISTS (SELECT 1 FROM income) OR EXISTS (SELECT 1 FROM project)
                    OR EXISTS (SELECT 1 FROM balance_snapshot)",
    )
    .fetch_one(pool)
    .await?;
    let support = if group.is_none() && has_income {
        Some(Stat::new(
            &days,
            &income_by_day(pool, None, start, end).await?,
            &income_by_day(pool, None, pstart, pend).await?,
        ))
    } else {
        None
    };

    let followers_gained: Option<f64> = sqlx::query_scalar(
        "SELECT SUM(l.value - f.value)::float8
         FROM project p
         JOIN LATERAL (SELECT value FROM counter_snapshot WHERE project_id = p.id AND counter = 'followers'
                       ORDER BY taken_at DESC LIMIT 1) l ON true
         JOIN LATERAL (
             SELECT COALESCE(
                 (SELECT value FROM counter_snapshot WHERE project_id = p.id AND counter = 'followers'
                  AND taken_at <= $1 ORDER BY taken_at DESC LIMIT 1),
                 (SELECT value FROM counter_snapshot WHERE project_id = p.id AND counter = 'followers'
                  AND taken_at > $1 ORDER BY taken_at LIMIT 1)) AS value
         ) f ON true
         WHERE ($2::text IS NULL OR p.group_key = $2)",
    )
    .bind(start.and_hms_opt(0, 0, 0).unwrap().and_utc())
    .bind(group)
    .fetch_one(pool)
    .await?;

    let today = Utc::now().date_naive();
    let month_start = today.with_day(1).unwrap();
    let mut month = earnings(pool, rate, group, month_start, today).await?;
    if group.is_none() {
        add_into(&mut month, income_by_day(pool, None, month_start, today).await?);
    }
    let month_to_date = sum(&month);
    // Today is still in progress, so project from the days that are complete.
    let complete_days = (today - month_start).num_days() as f64;
    let days_in_month = (month_start + Months::new(1) - month_start).num_days() as f64;
    let month_projection = if complete_days >= 1.0 {
        let complete: f64 = month.iter().filter(|(d, _)| **d < today).map(|(_, v)| v).sum();
        complete / complete_days * days_in_month
    } else {
        month_to_date
    };

    // GitHub reports its exact lifetime total. The charges rebuilt from its activity log are close
    // but not exact, so they're only the fallback.
    let lifetime: f64 = sqlx::query_scalar(
        "SELECT (
            COALESCE((SELECT lifetime_usd FROM balance_snapshot
                      WHERE platform = 'modrinth' AND lifetime_usd IS NOT NULL
                      ORDER BY taken_at DESC LIMIT 1), 0)
          + COALESCE((SELECT (SUM(GREATEST(COALESCE(d, 0), 0)) + MAX(raw_value) FILTER (WHERE n = 1)) * $1
                      FROM (SELECT raw_value, raw_value - LAG(raw_value) OVER (ORDER BY taken_at) AS d,
                                   ROW_NUMBER() OVER (ORDER BY taken_at) AS n
                            FROM balance_snapshot
                            WHERE platform = 'curseforge' AND raw_value IS NOT NULL) s), 0)
          + COALESCE((SELECT SUM(amount) FROM income WHERE source = 'kofi' AND currency = 'USD'), 0)
          + COALESCE((SELECT lifetime_usd FROM balance_snapshot
                      WHERE platform = 'github' AND lifetime_usd IS NOT NULL
                      ORDER BY taken_at DESC LIMIT 1),
                     (SELECT SUM(amount) FROM income WHERE source = 'github' AND currency = 'USD'), 0)
         )::float8",
    )
    .bind(rate)
    .fetch_one(pool)
    .await?;

    let balances = sqlx::query_as(
        "SELECT DISTINCT ON (platform) platform, balance_usd, taken_at FROM balance_snapshot
         ORDER BY platform, taken_at DESC",
    )
    .fetch_all(pool)
    .await?;
    let sources = sqlx::query_as(
        "SELECT DISTINCT ON (source) source, ok, finished_at, message FROM collector_run
         ORDER BY source, finished_at DESC",
    )
    .fetch_all(pool)
    .await?;

    Ok(Overview {
        start,
        end,
        downloads,
        views,
        revenue,
        revenue_partial: group.is_some(),
        support,
        followers_gained: followers_gained.unwrap_or(0.0),
        month_to_date,
        month_projection,
        lifetime,
        balances,
        sources,
        has_data,
    })
}
