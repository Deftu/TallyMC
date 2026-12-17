use anyhow::Result;
use chrono::{DateTime, NaiveDate, Utc};
use sqlx::{PgPool, Postgres, Transaction};

pub struct ProjectInfo<'a> {
    pub platform: &'a str,
    pub external_id: &'a str,
    pub slug: &'a str,
    pub name: &'a str,
    pub icon_url: Option<&'a str>,
    pub url: &'a str,
    pub group_key: &'a str,
}

pub async fn upsert_project(pool: &PgPool, p: &ProjectInfo<'_>) -> Result<i64> {
    let id = sqlx::query_scalar(
        "INSERT INTO project (platform, external_id, slug, name, icon_url, url, group_key)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         ON CONFLICT (platform, external_id) DO UPDATE
         SET slug = EXCLUDED.slug, name = EXCLUDED.name, icon_url = EXCLUDED.icon_url,
             url = EXCLUDED.url, group_key = EXCLUDED.group_key
         RETURNING id",
    )
    .bind(p.platform)
    .bind(p.external_id)
    .bind(p.slug)
    .bind(p.name)
    .bind(p.icon_url)
    .bind(p.url)
    .bind(p.group_key)
    .fetch_one(pool)
    .await?;
    Ok(id)
}

pub async fn insert_balance(
    pool: &PgPool,
    platform: &str,
    at: DateTime<Utc>,
    balance_usd: f64,
    lifetime_usd: Option<f64>,
    raw_value: Option<f64>,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO balance_snapshot (platform, taken_at, balance_usd, lifetime_usd, raw_value)
         VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING",
    )
    .bind(platform)
    .bind(at)
    .bind(balance_usd)
    .bind(lifetime_usd)
    .bind(raw_value)
    .execute(pool)
    .await?;
    Ok(())
}

/// Stores a counter reading and returns the previous one, if any.
pub async fn record_counter(
    pool: &PgPool,
    project_id: i64,
    counter: &str,
    at: DateTime<Utc>,
    value: i64,
) -> Result<Option<i64>> {
    // Every part of the statement sees the table as it was before the insert.
    let previous = sqlx::query_scalar(
        "WITH previous AS (
            SELECT value FROM counter_snapshot WHERE project_id = $1 AND counter = $2
            ORDER BY taken_at DESC LIMIT 1
         ), stored AS (
            INSERT INTO counter_snapshot (project_id, counter, taken_at, value)
            VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING
         )
         SELECT value FROM previous",
    )
    .bind(project_id)
    .bind(counter)
    .bind(at)
    .bind(value)
    .fetch_optional(pool)
    .await?;
    Ok(previous)
}

pub struct MetricRow {
    pub day: NaiveDate,
    pub project_id: i64,
    pub metric: &'static str,
    pub dimension: &'static str,
    pub dim_value: String,
    pub value: f64,
}

impl MetricRow {
    pub fn new(
        day: NaiveDate,
        project_id: i64,
        metric: &'static str,
        dimension: &'static str,
        dim_value: impl Into<String>,
        value: f64,
    ) -> Self {
        Self { day, project_id, metric, dimension, dim_value: dim_value.into(), value }
    }
}

/// Replaces every value of one metric and dimension for the given projects in [from, to]. Used for
/// sources that report finished daily numbers, so a refetch corrects late data instead of adding to it.
pub async fn replace_metrics(
    pool: &PgPool,
    project_ids: &[i64],
    metric: &str,
    dimension: &str,
    from: NaiveDate,
    to: NaiveDate,
    rows: &[MetricRow],
) -> Result<()> {
    let mut tx = pool.begin().await?;
    sqlx::query(
        "DELETE FROM daily_metric
         WHERE project_id = ANY($1) AND metric = $2 AND dimension = $3 AND day BETWEEN $4 AND $5",
    )
    .bind(project_ids)
    .bind(metric)
    .bind(dimension)
    .bind(from)
    .bind(to)
    .execute(&mut *tx)
    .await?;

    insert_metrics(&mut tx, rows, false).await?;
    tx.commit().await?;
    Ok(())
}

/// Adds to existing values. Used for sources that only expose running totals, where each run
/// contributes the growth since the last one.
pub async fn add_metrics(pool: &PgPool, rows: &[MetricRow]) -> Result<()> {
    let mut tx = pool.begin().await?;
    insert_metrics(&mut tx, rows, true).await?;
    tx.commit().await?;
    Ok(())
}

/// Rows with the same key are summed first, since one statement can't update a row twice.
macro_rules! insert_metrics {
    ($update:literal) => {
        concat!(
            "INSERT INTO daily_metric (day, project_id, metric, dimension, dim_value, value)
             SELECT d, p, m, dim, v, SUM(x)
             FROM UNNEST($1::date[], $2::bigint[], $3::text[], $4::text[], $5::text[], $6::float8[])
                 AS t(d, p, m, dim, v, x)
             GROUP BY 1, 2, 3, 4, 5
             ON CONFLICT (day, project_id, metric, dimension, dim_value) DO UPDATE SET value = ",
            $update
        )
    };
}

async fn insert_metrics(
    tx: &mut Transaction<'_, Postgres>,
    rows: &[MetricRow],
    accumulate: bool,
) -> Result<()> {
    let sql = if accumulate {
        insert_metrics!("daily_metric.value + EXCLUDED.value")
    } else {
        insert_metrics!("EXCLUDED.value")
    };
    for chunk in rows.chunks(5000) {
        let column = |f: fn(&MetricRow) -> &str| chunk.iter().map(f).collect::<Vec<_>>();
        sqlx::query(sql)
            .bind(chunk.iter().map(|r| r.day).collect::<Vec<_>>())
            .bind(chunk.iter().map(|r| r.project_id).collect::<Vec<_>>())
            .bind(column(|r| r.metric))
            .bind(column(|r| r.dimension))
            .bind(column(|r| &r.dim_value))
            .bind(chunk.iter().map(|r| r.value).collect::<Vec<_>>())
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

pub struct ReleaseInfo {
    pub external_id: String,
    pub version_number: String,
    pub name: String,
    pub published_at: DateTime<Utc>,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub downloads: i64,
}

/// Upserts a release and returns the download count stored before this call.
pub async fn upsert_release(
    pool: &PgPool,
    project_id: i64,
    r: &ReleaseInfo,
) -> Result<Option<i64>> {
    let previous = sqlx::query_scalar(
        "WITH previous AS (
            SELECT downloads FROM release WHERE project_id = $1 AND external_id = $2
         ), stored AS (
            INSERT INTO release (project_id, external_id, version_number, name, published_at,
                                 game_versions, loaders, downloads)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
            ON CONFLICT (project_id, external_id) DO UPDATE
            SET version_number = EXCLUDED.version_number, name = EXCLUDED.name,
                published_at = EXCLUDED.published_at, game_versions = EXCLUDED.game_versions,
                loaders = EXCLUDED.loaders, downloads = EXCLUDED.downloads
         )
         SELECT downloads FROM previous",
    )
    .bind(project_id)
    .bind(&r.external_id)
    .bind(&r.version_number)
    .bind(&r.name)
    .bind(r.published_at)
    .bind(&r.game_versions)
    .bind(&r.loaders)
    .bind(r.downloads)
    .fetch_optional(pool)
    .await?;
    Ok(previous)
}

pub async fn get_state(pool: &PgPool, key: &str) -> Result<Option<String>> {
    Ok(sqlx::query_scalar("SELECT value FROM collector_state WHERE key = $1")
        .bind(key)
        .fetch_optional(pool)
        .await?)
}

pub async fn set_state(pool: &PgPool, key: &str, value: &str) -> Result<()> {
    sqlx::query("INSERT INTO collector_state (key, value) VALUES ($1, $2) ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value")
        .bind(key)
        .bind(value)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn record_run(
    pool: &PgPool,
    started: DateTime<Utc>,
    source: &str,
    result: &Result<()>,
) -> Result<()> {
    let message = result.as_ref().err().map(|e| format!("{e:#}"));
    sqlx::query("INSERT INTO collector_run (started_at, finished_at, source, ok, message) VALUES ($1, now(), $2, $3, $4)")
        .bind(started)
        .bind(source)
        .bind(result.is_ok())
        .bind(message)
        .execute(pool)
        .await?;
    sqlx::query("DELETE FROM collector_run WHERE started_at < now() - interval '30 days'")
        .execute(pool)
        .await?;
    Ok(())
}

pub struct IncomeRow {
    pub external_id: String,
    pub received_at: DateTime<Utc>,
    pub amount: f64,
    pub currency: String,
    pub kind: String,
    pub recurring: bool,
    pub supporter: Option<String>,
    pub message: Option<String>,
    pub tier: Option<String>,
}

const INSERT_INCOME: &str = "INSERT INTO income
    (source, external_id, received_at, amount, currency, kind, recurring, supporter, message, tier)
    VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) ON CONFLICT DO NOTHING";

/// Records one payment. A payment that's already stored is left alone, since webhooks get retried.
pub async fn insert_income(pool: &PgPool, source: &str, row: &IncomeRow) -> Result<bool> {
    let done = bind_income(sqlx::query(INSERT_INCOME), source, row).execute(pool).await?;
    Ok(done.rows_affected() > 0)
}

/// Swaps every stored payment from `source` for `rows`, for sources rebuilt from scratch each run.
pub async fn replace_income(pool: &PgPool, source: &str, rows: &[IncomeRow]) -> Result<()> {
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM income WHERE source = $1").bind(source).execute(&mut *tx).await?;
    for row in rows {
        bind_income(sqlx::query(INSERT_INCOME), source, row).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}

fn bind_income<'q>(
    q: sqlx::query::Query<'q, sqlx::Postgres, sqlx::postgres::PgArguments>,
    source: &'q str,
    row: &'q IncomeRow,
) -> sqlx::query::Query<'q, sqlx::Postgres, sqlx::postgres::PgArguments> {
    q.bind(source)
        .bind(&row.external_id)
        .bind(row.received_at)
        .bind(row.amount)
        .bind(&row.currency)
        .bind(&row.kind)
        .bind(row.recurring)
        .bind(&row.supporter)
        .bind(&row.message)
        .bind(&row.tier)
}
