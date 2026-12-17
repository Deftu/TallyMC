use std::collections::{BTreeSet, HashMap};

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Days, NaiveDate, Utc};
use reqwest::{Client, RequestBuilder, StatusCode};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use sqlx::PgPool;
use tracing::{info, warn};

use super::number;
use crate::{
    config::{Config, ModrinthConfig},
    store::{self, MetricRow, ProjectInfo, ReleaseInfo},
};

const API: &str = "https://api.modrinth.com";
const PLATFORM: &str = "modrinth";
const BACKFILL_KEY: &str = "modrinth.backfilled";
/// Modrinth keeps adjusting recent days (revenue settles late), so every run refetches this many.
const REFRESH_DAYS: i64 = 14;

#[derive(Deserialize)]
struct User {
    id: String,
}

#[derive(Deserialize)]
struct Project {
    id: String,
    slug: Option<String>,
    #[serde(alias = "title")]
    name: String,
    icon_url: Option<String>,
    #[serde(default)]
    project_types: Vec<String>,
    #[serde(default)]
    downloads: i64,
    #[serde(default)]
    followers: i64,
}

#[derive(Deserialize)]
struct Version {
    id: String,
    name: String,
    version_number: String,
    date_published: DateTime<Utc>,
    #[serde(default)]
    downloads: i64,
    #[serde(default)]
    game_versions: Vec<String>,
    #[serde(default)]
    loaders: Vec<String>,
}

struct Api<'a> {
    http: &'a Client,
    token: &'a str,
}

impl Api<'_> {
    async fn send<T: DeserializeOwned>(&self, req: RequestBuilder, what: &str) -> Result<T> {
        let res = req.header("Authorization", self.token).send().await?;
        let status = res.status();
        if status == StatusCode::UNAUTHORIZED {
            bail!("Modrinth refused the token for {what}. Check it has the scopes in .env.example");
        }
        if !status.is_success() {
            bail!("{what} returned {status}: {}", res.text().await.unwrap_or_default());
        }
        res.json().await.with_context(|| format!("reading {what}"))
    }

    async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        self.send(self.http.get(format!("{API}{path}")), &format!("GET {path}")).await
    }

    async fn projects(&self, ids: &[&str]) -> Result<Vec<Project>> {
        let req = self
            .http
            .get(format!("{API}/v2/projects"))
            .query(&[("ids", serde_json::to_string(ids)?)]);
        self.send(req, "the project lookup").await
    }

    async fn analytics(&self, body: &Value) -> Result<Value> {
        self.send(self.http.post(format!("{API}/v3/analytics")).json(body), "analytics").await
    }
}

pub async fn collect(
    pool: &PgPool,
    http: &Client,
    config: &Config,
    mr: &ModrinthConfig,
) -> Result<()> {
    let api = Api { http, token: &mr.token };
    let now = Utc::now();

    // The balance needs the Read payouts scope. Without it, downloads and views can still be tracked.
    let balance_result = collect_balance(pool, &api, now).await;
    if let Err(e) = &balance_result {
        warn!("skipping the Modrinth balance: {e:#}");
    }

    let user = match &mr.user {
        Some(user) => user.clone(),
        None => {
            let user: User = api.get("/v2/user").await.context(
                "looking up whose token this is. Give the token the Read user data scope, or set MODRINTH_USER",
            )?;
            user.id
        }
    };
    let mut projects: Vec<Project> = api.get(&format!("/v3/user/{user}/projects")).await?;
    for org in &mr.organizations {
        match api.get::<Vec<Project>>(&format!("/v3/organization/{org}/projects")).await {
            Ok(list) => projects.extend(list),
            Err(e) => warn!("skipping Modrinth organization {org}: {e:#}"),
        }
    }
    for extra in &mr.extra_projects {
        match api.get::<Project>(&format!("/v3/project/{extra}")).await {
            Ok(p) => projects.push(p),
            Err(e) => warn!("skipping extra Modrinth project {extra}: {e:#}"),
        }
    }
    let mut seen = BTreeSet::new();
    projects.retain(|p| seen.insert(p.id.clone()));

    let mut ids = HashMap::new();
    for p in &projects {
        let slug = p.slug.clone().unwrap_or_else(|| p.id.clone());
        let kind = p.project_types.first().map(String::as_str).unwrap_or("project");
        let db_id = store::upsert_project(
            pool,
            &ProjectInfo {
                platform: PLATFORM,
                external_id: &p.id,
                slug: &slug,
                name: &p.name,
                icon_url: p.icon_url.as_deref(),
                url: &format!("https://modrinth.com/{kind}/{slug}"),
                group_key: &config.group_for(&slug),
            },
        )
        .await?;
        store::record_counter(pool, db_id, "downloads", now, p.downloads).await?;
        store::record_counter(pool, db_id, "followers", now, p.followers).await?;
        ids.insert(p.id.clone(), db_id);

        match api.get::<Vec<Version>>(&format!("/v2/project/{}/version", p.id)).await {
            Ok(versions) => {
                for v in versions {
                    let release = ReleaseInfo {
                        external_id: v.id,
                        version_number: v.version_number,
                        name: v.name,
                        published_at: v.date_published,
                        game_versions: v.game_versions,
                        loaders: v.loaders,
                        downloads: v.downloads,
                    };
                    store::upsert_release(pool, db_id, &release).await?;
                }
            }
            Err(e) => warn!("couldn't list versions of {}: {e:#}", p.name),
        }
    }

    if ids.is_empty() {
        info!("no Modrinth projects found for this token");
        return Ok(());
    }

    let backfilled = store::get_state(pool, BACKFILL_KEY).await?.is_some();
    let days = if backfilled { REFRESH_DAYS } else { mr.backfill_days };
    let today = now.date_naive();
    let start = today - Days::new(days as u64 - 1);
    fetch_analytics(pool, &api, &ids, start, today).await?;

    if !backfilled {
        store::set_state(pool, BACKFILL_KEY, &now.to_rfc3339()).await?;
        info!("backfilled {days} days of Modrinth analytics");
    }
    balance_result
}

async fn collect_balance(pool: &PgPool, api: &Api<'_>, now: DateTime<Utc>) -> Result<()> {
    let balance: Value =
        api.get("/v3/payout/balance").await.context("fetching the payout balance")?;
    let available = number(&balance["available"]).unwrap_or(0.0);
    let pending = number(&balance["pending"]).unwrap_or(0.0);
    let withdrawn = number(&balance["withdrawn_lifetime"]);
    store::insert_balance(
        pool,
        PLATFORM,
        now,
        available + pending,
        withdrawn.map(|w| available + pending + w),
        None,
    )
    .await
}

/// Metric, the dimension it's stored under, and the Modrinth field it's split by. The metric
/// doubles as the response field, and `project_<metric>` is its request key.
const QUERIES: &[(&str, &str, Option<&str>)] = &[
    ("downloads", "", None),
    ("views", "", None),
    ("revenue", "", None),
    ("downloads", "game_version", Some("game_version")),
    ("downloads", "loader", Some("loader")),
    ("downloads", "source", Some("user_agent")),
    ("downloads", "country", Some("country")),
    ("downloads", "reason", Some("reason")),
    // Only set when the download came in as a dependency of a project the token can see, so
    // entries without it are dropped instead of counted as unknown.
    ("downloads", "dependent", Some("dependent_project_id")),
];

async fn fetch_analytics(
    pool: &PgPool,
    api: &Api<'_>,
    ids: &HashMap<String, i64>,
    start: NaiveDate,
    end: NaiveDate,
) -> Result<()> {
    let project_ids: Vec<&String> = ids.keys().collect();
    let db_ids: Vec<i64> = ids.values().copied().collect();
    let slices = (end - start).num_days() + 1;
    let range_start = start.and_hms_opt(0, 0, 0).unwrap().and_utc();
    let range_end = range_start + chrono::Duration::days(slices);

    for &(metric, dimension, bucket) in QUERIES {
        let mut bucket_by = vec!["project_id"];
        bucket_by.extend(bucket);
        let body = json!({
            "time_range": { "start": range_start, "end": range_end, "resolution": { "slices": slices } },
            "project_ids": project_ids,
            "return_metrics": { format!("project_{metric}"): { "bucket_by": bucket_by } },
        });

        let response = match api.analytics(&body).await {
            Ok(r) => r,
            Err(e) if metric == "revenue" => {
                warn!("skipping Modrinth revenue: {e:#}");
                continue;
            }
            Err(e) => {
                let by = bucket.unwrap_or("project");
                return Err(e.context(format!("fetching {metric} by {by}")));
            }
        };

        let mut rows = Vec::new();
        let slices_data = response["metrics"].as_array().cloned().unwrap_or_default();
        for (i, slice) in slices_data.iter().enumerate() {
            let day = start + Days::new(i as u64);
            for entry in slice.as_array().into_iter().flatten() {
                let Some(project_id) = entry["source_project"].as_str().and_then(|id| ids.get(id))
                else {
                    continue;
                };
                let Some(value) = number(&entry[metric]) else {
                    continue;
                };
                if value == 0.0 {
                    continue;
                }
                let dim_value = match bucket.map(|b| entry[b].as_str()) {
                    Some(Some(v)) => v.to_owned(),
                    Some(None) if dimension == "dependent" => continue,
                    Some(None) => "unknown".into(),
                    None => String::new(),
                };
                rows.push(MetricRow::new(day, *project_id, metric, dimension, dim_value, value));
            }
        }

        if dimension == "dependent" {
            name_dependents(api, &mut rows).await;
        }
        store::replace_metrics(pool, &db_ids, metric, dimension, start, end, &rows).await?;
    }
    Ok(())
}

/// Swaps the project IDs in dependent rows for project names. IDs that can't be looked up are kept.
async fn name_dependents(api: &Api<'_>, rows: &mut [MetricRow]) {
    let ids: BTreeSet<&str> = rows.iter().map(|r| r.dim_value.as_str()).collect();
    let ids: Vec<&str> = ids.into_iter().collect();
    let mut names = HashMap::new();
    for chunk in ids.chunks(100) {
        match api.projects(chunk).await {
            Ok(list) => names.extend(list.into_iter().map(|p| (p.id, p.name))),
            Err(e) => warn!("couldn't look up dependent project names: {e:#}"),
        }
    }
    for row in rows {
        if let Some(name) = names.get(&row.dim_value) {
            row.dim_value = name.clone();
        }
    }
}
