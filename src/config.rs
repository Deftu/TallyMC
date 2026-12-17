use std::{collections::HashMap, env, net::SocketAddr, path::PathBuf, time::Duration};

use anyhow::{Context, Result, bail};

#[derive(Clone, Debug)]
pub struct Config {
    pub database_url: String,
    pub bind: SocketAddr,
    pub static_dir: PathBuf,
    pub interval: Duration,
    pub auth: AuthConfig,
    pub modrinth: Option<ModrinthConfig>,
    pub curseforge: CurseForgeConfig,
    /// Token Ko-fi sends with every webhook call. The webhook is off without it.
    pub kofi_token: Option<String>,
    pub github_sponsors_token: Option<String>,
    /// Serves download totals at /api/public/stats without sign-in.
    pub public_stats: bool,
    /// Maps a project slug (either platform) to the group it should be shown under.
    pub links: HashMap<String, String>,
}

#[derive(Clone, Debug)]
pub enum AuthConfig {
    Password { password: String, secret: String, secure_cookies: bool },
    Disabled,
}

#[derive(Clone, Debug)]
pub struct ModrinthConfig {
    pub token: String,
    /// Username or ID whose projects to track. Without it, the token's own user is looked up,
    /// which needs the Read user data scope.
    pub user: Option<String>,
    /// Organizations whose projects are tracked too. Off by default, since shared
    /// organizations often hold projects that aren't the user's own.
    pub organizations: Vec<String>,
    /// Projects to track on top of the ones the token's user owns.
    pub extra_projects: Vec<String>,
    pub backfill_days: i64,
}

#[derive(Clone, Debug)]
pub struct CurseForgeConfig {
    pub cookie: Option<String>,
    pub api_key: Option<String>,
    pub author_id: Option<i64>,
    pub project_ids: Vec<i64>,
    pub point_value_usd: f64,
}

fn var(name: &str) -> Option<String> {
    env::var(name).ok().map(|v| v.trim().to_owned()).filter(|v| !v.is_empty())
}

fn list(name: &str) -> Vec<String> {
    var(name)
        .map(|v| v.split(',').map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect())
        .unwrap_or_default()
}

fn parsed<T: std::str::FromStr>(name: &str, default: T) -> Result<T>
where
    T::Err: std::fmt::Display,
{
    match var(name) {
        Some(v) => v.parse().map_err(|e| anyhow::anyhow!("{name} is not valid: {e}")),
        None => Ok(default),
    }
}

impl Config {
    pub fn from_env() -> Result<Self> {
        let database_url = var("DATABASE_URL").context("DATABASE_URL is not set")?;

        let auth = if parsed("TALLYMC_AUTH_DISABLED", false)? {
            AuthConfig::Disabled
        } else {
            let Some(password) = var("TALLYMC_PASSWORD") else {
                bail!(
                    "TALLYMC_PASSWORD is not set. Set it, or set TALLYMC_AUTH_DISABLED=true if something in front of TallyMC handles sign-in."
                );
            };
            let secret = var("TALLYMC_SESSION_SECRET")
                .unwrap_or_else(|| format!("tallymc-session:{password}"));
            AuthConfig::Password {
                password,
                secret,
                secure_cookies: parsed("TALLYMC_SECURE_COOKIES", true)?,
            }
        };

        let modrinth = var("MODRINTH_TOKEN")
            .map(|token| -> Result<ModrinthConfig> {
                Ok(ModrinthConfig {
                    token,
                    user: var("MODRINTH_USER"),
                    organizations: list("MODRINTH_ORGANIZATIONS"),
                    extra_projects: list("MODRINTH_EXTRA_PROJECTS"),
                    // The analytics API returns at most 1024 slices per request.
                    backfill_days: parsed::<i64>("MODRINTH_BACKFILL_DAYS", 1000)?.clamp(1, 1020),
                })
            })
            .transpose()?;

        let curseforge = CurseForgeConfig {
            cookie: var("CURSEFORGE_COOKIE"),
            api_key: var("CURSEFORGE_API_KEY"),
            author_id: var("CURSEFORGE_AUTHOR_ID")
                .map(|v| v.parse())
                .transpose()
                .context("CURSEFORGE_AUTHOR_ID is not a number")?,
            project_ids: list("CURSEFORGE_PROJECT_IDS")
                .iter()
                .map(|v| v.parse())
                .collect::<Result<_, _>>()
                .context("CURSEFORGE_PROJECT_IDS must be numbers")?,
            point_value_usd: parsed("CURSEFORGE_POINT_VALUE_USD", 0.05)?,
        };

        let mut links = HashMap::new();
        // TALLYMC_LINKS=group=slug1|slug2;other=slug3|slug4
        if let Some(raw) = var("TALLYMC_LINKS") {
            for entry in raw.split(';').filter(|e| !e.trim().is_empty()) {
                let Some((group, slugs)) = entry.split_once('=') else {
                    bail!("TALLYMC_LINKS entry \"{entry}\" needs the form group=slug1|slug2");
                };
                for slug in slugs.split('|').map(str::trim).filter(|s| !s.is_empty()) {
                    links.insert(slug.to_lowercase(), group_key(group));
                }
            }
        }

        Ok(Self {
            database_url,
            bind: parsed("TALLYMC_BIND", SocketAddr::from(([0, 0, 0, 0], 8080)))?,
            static_dir: PathBuf::from(
                var("TALLYMC_STATIC_DIR").unwrap_or_else(|| "dashboard/build".into()),
            ),
            interval: Duration::from_secs(
                parsed::<u64>("TALLYMC_INTERVAL_MINUTES", 60)?.max(5) * 60,
            ),
            auth,
            modrinth,
            curseforge,
            kofi_token: var("KOFI_VERIFICATION_TOKEN"),
            github_sponsors_token: var("GITHUB_SPONSORS_TOKEN"),
            public_stats: parsed("TALLYMC_PUBLIC_STATS", false)?,
            links,
        })
    }

    pub fn group_for(&self, slug: &str) -> String {
        self.links.get(&slug.to_lowercase()).cloned().unwrap_or_else(|| group_key(slug))
    }
}

/// Projects whose slugs match after dropping case and punctuation are treated as the same mod.
pub fn group_key(slug: &str) -> String {
    slug.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect()
}
