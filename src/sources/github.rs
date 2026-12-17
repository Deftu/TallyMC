use std::collections::BTreeMap;

use anyhow::{Result, bail};
use chrono::{DateTime, Months, Utc};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::store::{self, IncomeRow};

const API: &str = "https://api.github.com/graphql";
pub const SOURCE: &str = "github";

const SUMMARY: &str = "query($after: String) {
  viewer {
    estimatedNextSponsorsPayoutInCents
    lifetimeReceivedSponsorshipValues(first: 100, after: $after) {
      nodes { amountInCents }
      pageInfo { hasNextPage endCursor }
    }
  }
}";

const ACTIVITY: &str = "query($after: String) {
  viewer {
    sponsorsActivities(first: 100, after: $after, period: ALL, includePrivate: true,
                       orderBy: {field: TIMESTAMP, direction: ASC}) {
      nodes {
        id
        action
        timestamp
        currentPrivacyLevel
        sponsor { ... on User { login } ... on Organization { login } }
        sponsorsTier { name monthlyPriceInCents isOneTime }
      }
      pageInfo { hasNextPage endCursor }
    }
  }
}";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageInfo {
    has_next_page: bool,
    end_cursor: Option<String>,
}

#[derive(Deserialize)]
struct Connection<T> {
    nodes: Vec<Option<T>>,
    #[serde(rename = "pageInfo")]
    page_info: PageInfo,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LifetimeValue {
    amount_in_cents: i64,
}

#[derive(Deserialize)]
struct Login {
    login: Option<String>,
}

#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Tier {
    name: String,
    monthly_price_in_cents: i64,
    is_one_time: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Activity {
    id: String,
    action: String,
    timestamp: Option<DateTime<Utc>>,
    current_privacy_level: Option<String>,
    sponsor: Option<Login>,
    sponsors_tier: Option<Tier>,
}

async fn query(http: &Client, token: &str, query: &str, after: Option<&str>) -> Result<Value> {
    let res = http
        .post(API)
        .bearer_auth(token)
        .json(&json!({ "query": query, "variables": { "after": after } }))
        .send()
        .await?;
    let status = res.status();
    if status == StatusCode::UNAUTHORIZED {
        bail!("GitHub refused the token. Check GITHUB_SPONSORS_TOKEN");
    }
    if !status.is_success() {
        bail!("GitHub answered {status}: {}", res.text().await.unwrap_or_default());
    }
    let body: Value = res.json().await?;
    if let Some(errors) = body["errors"].as_array().filter(|e| !e.is_empty()) {
        let messages: Vec<&str> = errors.iter().filter_map(|e| e["message"].as_str()).collect();
        bail!("GitHub returned errors: {}", messages.join("; "));
    }
    Ok(body)
}

/// Reads every page of the connection `field` under `viewer`. Also returns the last page's
/// `viewer`, for any plain fields the query asked for alongside.
async fn all<T: DeserializeOwned>(
    http: &Client,
    token: &str,
    gql: &str,
    field: &str,
) -> Result<(Vec<T>, Value)> {
    let (mut nodes, mut after) = (Vec::new(), None::<String>);
    loop {
        let mut body = query(http, token, gql, after.as_deref()).await?;
        let viewer = body["data"]["viewer"].take();
        let page: Connection<T> = serde_json::from_value(viewer[field].clone())?;
        nodes.extend(page.nodes.into_iter().flatten());
        if !page.page_info.has_next_page {
            return Ok((nodes, viewer));
        }
        after = page.page_info.end_cursor;
    }
}

pub async fn collect(pool: &PgPool, http: &Client, token: &str) -> Result<()> {
    let now = Utc::now();
    let (lifetime, viewer) =
        all::<LifetimeValue>(http, token, SUMMARY, "lifetimeReceivedSponsorshipValues").await?;
    let lifetime_cents: i64 = lifetime.iter().map(|v| v.amount_in_cents).sum();
    let payout_cents = viewer["estimatedNextSponsorsPayoutInCents"].as_i64().unwrap_or(0);
    let (activities, _) = all::<Activity>(http, token, ACTIVITY, "sponsorsActivities").await?;

    store::replace_income(pool, SOURCE, &payments(&activities, now)).await?;
    let (payout, lifetime) = (payout_cents as f64 / 100.0, lifetime_cents as f64 / 100.0);
    store::insert_balance(pool, SOURCE, now, payout, Some(lifetime), None).await
}

struct Open {
    started: DateTime<Utc>,
    /// Tier in effect from each point on, oldest first.
    tiers: Vec<(DateTime<Utc>, Tier)>,
    public: bool,
}

/// GitHub doesn't list individual charges, so they're rebuilt from the activity log: one-time
/// sponsorships are paid when they start, and monthly ones on the same day every month until they're
/// cancelled. The real charge day follows the sponsor's billing date, so single days can be off, but
/// monthly totals line up.
fn payments(activities: &[Activity], now: DateTime<Utc>) -> Vec<IncomeRow> {
    let mut by_sponsor: BTreeMap<String, Vec<&Activity>> = BTreeMap::new();
    for a in activities {
        if a.timestamp.is_none() {
            continue;
        }
        let key =
            a.sponsor.as_ref().and_then(|s| s.login.clone()).unwrap_or_else(|| "unknown".into());
        by_sponsor.entry(key).or_default().push(a);
    }

    let mut rows = Vec::new();
    for (sponsor, mut events) in by_sponsor {
        events.sort_by_key(|a| a.timestamp);
        let mut open: Option<Open> = None;
        for a in events {
            let at = a.timestamp.expect("filtered above");
            let public = a.current_privacy_level.as_deref() == Some("PUBLIC");
            match (a.action.as_str(), &a.sponsors_tier) {
                ("NEW_SPONSORSHIP", Some(tier)) if tier.is_one_time => {
                    rows.push(row(a.id.clone(), at, tier, "one_time", &sponsor, public, 1.0));
                }
                ("NEW_SPONSORSHIP", Some(tier)) => {
                    if let Some(o) = open.take() {
                        monthly(&mut rows, &sponsor, o, at);
                    }
                    open = Some(Open { started: at, tiers: vec![(at, tier.clone())], public });
                }
                ("TIER_CHANGE", Some(tier)) => {
                    if let Some(o) = open.as_mut() {
                        o.tiers.push((at, tier.clone()));
                    }
                }
                ("CANCELLED_SPONSORSHIP", _) => {
                    if let Some(o) = open.take() {
                        monthly(&mut rows, &sponsor, o, at);
                    }
                }
                ("REFUND", Some(tier)) => {
                    rows.push(row(a.id.clone(), at, tier, "refund", &sponsor, public, -1.0));
                }
                _ => {}
            }
        }
        if let Some(o) = open {
            monthly(&mut rows, &sponsor, o, now);
        }
    }
    rows
}

fn monthly(rows: &mut Vec<IncomeRow>, sponsor: &str, open: Open, end: DateTime<Utc>) {
    for k in 0.. {
        let Some(at) = open.started.checked_add_months(Months::new(k)) else {
            break;
        };
        // A cancellation takes effect at the end of a paid month, so a charge on that exact moment
        // didn't happen. A charge due right now hasn't happened yet either.
        if at >= end {
            break;
        }
        let tier =
            &open.tiers.iter().rev().find(|(from, _)| *from <= at).unwrap_or(&open.tiers[0]).1;
        let id = format!("{sponsor}:{}:{k}", open.started.timestamp());
        let mut r = row(id, at, tier, "monthly", sponsor, open.public, 1.0);
        r.recurring = true;
        rows.push(r);
    }
}

fn row(
    external_id: String,
    at: DateTime<Utc>,
    tier: &Tier,
    kind: &str,
    sponsor: &str,
    public: bool,
    sign: f64,
) -> IncomeRow {
    IncomeRow {
        external_id,
        received_at: at,
        amount: sign * tier.monthly_price_in_cents as f64 / 100.0,
        currency: "USD".into(),
        kind: kind.into(),
        recurring: false,
        supporter: (public && sponsor != "unknown").then(|| sponsor.to_owned()),
        message: None,
        tier: Some(tier.name.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn activity(
        id: &str,
        action: &str,
        at: &str,
        who: &str,
        cents: Option<(i64, bool)>,
    ) -> Activity {
        Activity {
            id: id.into(),
            action: action.into(),
            timestamp: Some(at.parse().unwrap()),
            current_privacy_level: Some("PUBLIC".into()),
            sponsor: Some(Login { login: Some(who.into()) }),
            sponsors_tier: cents.map(|(c, one_time)| Tier {
                name: format!("${}", c / 100),
                monthly_price_in_cents: c,
                is_one_time: one_time,
            }),
        }
    }

    #[test]
    fn rebuilds_monthly_and_one_time_charges() {
        let log = [
            activity("1", "NEW_SPONSORSHIP", "2026-01-15T10:00:00Z", "a", Some((500, false))),
            activity("2", "TIER_CHANGE", "2026-03-01T00:00:00Z", "a", Some((1000, false))),
            activity("3", "CANCELLED_SPONSORSHIP", "2026-05-15T10:00:00Z", "a", None),
            activity("4", "NEW_SPONSORSHIP", "2026-02-02T00:00:00Z", "b", Some((2500, true))),
        ];
        let rows = payments(&log, "2026-12-01T00:00:00Z".parse().unwrap());
        let a: Vec<f64> =
            rows.iter().filter(|r| r.supporter.as_deref() == Some("a")).map(|r| r.amount).collect();
        // Jan and Feb at $5, then Mar and Apr at $10. May 15 is the cancellation itself.
        assert_eq!(a, vec![5.0, 5.0, 10.0, 10.0]);
        let b: Vec<f64> =
            rows.iter().filter(|r| r.supporter.as_deref() == Some("b")).map(|r| r.amount).collect();
        assert_eq!(b, vec![25.0]);
    }

    #[test]
    fn keeps_private_sponsors_anonymous() {
        let mut a =
            activity("1", "NEW_SPONSORSHIP", "2026-01-15T10:00:00Z", "a", Some((500, true)));
        a.current_privacy_level = Some("PRIVATE".into());
        let rows = payments(&[a], "2026-12-01T00:00:00Z".parse().unwrap());
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].supporter, None);
    }
}
