use anyhow::Result;
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgPool};

#[derive(Serialize, FromRow)]
pub struct SupportEntry {
    pub source: String,
    pub received_at: DateTime<Utc>,
    pub amount: f64,
    pub currency: String,
    pub kind: String,
    pub recurring: bool,
    pub supporter: Option<String>,
    pub message: Option<String>,
    pub tier: Option<String>,
}

#[derive(Serialize)]
pub struct Support {
    pub recent: Vec<SupportEntry>,
    /// Supporters paying every month right now, and what that adds up to in US dollars.
    pub monthly_supporters: i64,
    pub monthly_usd: f64,
}

pub async fn support(pool: &PgPool) -> Result<Support> {
    let recent = sqlx::query_as(
        "SELECT source, received_at, amount, currency, kind, recurring, supporter, message, tier
         FROM income ORDER BY received_at DESC LIMIT 12",
    )
    .fetch_all(pool)
    .await?;

    // A recurring payment in the last 35 days means the supporter is most likely still subscribed.
    // Private supporters have no name, so each of their payments counts once.
    let (monthly_supporters, monthly_usd) = sqlx::query_as(
        "SELECT COUNT(*), COALESCE(SUM(amount), 0)::float8 FROM (
            SELECT DISTINCT ON (source, COALESCE(supporter, external_id)) amount
            FROM income
            WHERE recurring AND amount > 0 AND currency = 'USD' AND received_at > now() - interval '35 days'
            ORDER BY source, COALESCE(supporter, external_id), received_at DESC
         ) latest",
    )
    .fetch_one(pool)
    .await?;

    Ok(Support { recent, monthly_supporters, monthly_usd })
}
