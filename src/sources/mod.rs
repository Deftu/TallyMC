pub mod curseforge;
pub mod github;
pub mod kofi;
pub mod modrinth;

use std::{future::Future, sync::Arc};

use anyhow::Result;
use chrono::Utc;
use reqwest::Client;
use serde_json::Value;
use sqlx::PgPool;
use tokio::sync::Mutex;
use tracing::{error, info};

use crate::{config::Config, store};

/// Reads a JSON number that may also arrive as a string, as Modrinth's decimals do.
pub fn number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

#[derive(Clone)]
pub struct Collector {
    pool: PgPool,
    http: Client,
    config: Arc<Config>,
    running: Arc<Mutex<()>>,
}

impl Collector {
    pub fn new(pool: PgPool, config: Arc<Config>) -> Result<Self> {
        let http = Client::builder()
            .user_agent(concat!("tallymc/", env!("CARGO_PKG_VERSION"), " (mod stats tracker)"))
            .timeout(std::time::Duration::from_secs(120))
            .build()?;
        Ok(Self { pool, http, config, running: Arc::new(Mutex::new(())) })
    }

    pub fn spawn_schedule(self) {
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(self.config.interval);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                ticker.tick().await;
                self.run().await;
            }
        });
    }

    /// Runs every configured source once. Returns false if a run was already in progress.
    pub async fn run(&self) -> bool {
        let Ok(_guard) = self.running.try_lock() else {
            return false;
        };
        let config = &self.config;

        if let Some(mr) = &config.modrinth {
            self.step("modrinth", modrinth::collect(&self.pool, &self.http, config, mr)).await;
        }
        if let Some(cookie) = &config.curseforge.cookie {
            self.step(
                "curseforge-points",
                curseforge::collect_points(&self.pool, &self.http, config, cookie),
            )
            .await;
        }
        if let Some(key) = &config.curseforge.api_key {
            self.step(
                "curseforge-projects",
                curseforge::collect_projects(&self.pool, &self.http, config, key),
            )
            .await;
        }
        if let Some(token) = &config.github_sponsors_token {
            self.step("github-sponsors", github::collect(&self.pool, &self.http, token)).await;
        }
        true
    }

    async fn step(&self, source: &str, work: impl Future<Output = Result<()>>) {
        let started = Utc::now();
        let result = work.await;
        match &result {
            Ok(()) => info!("{source}: collected in {}s", (Utc::now() - started).num_seconds()),
            Err(e) => error!("{source}: {e:#}"),
        }
        if let Err(e) = store::record_run(&self.pool, started, source, &result).await {
            error!("couldn't record the {source} run: {e:#}");
        }
    }
}
