use std::collections::{BTreeMap, BTreeSet, HashMap};

use anyhow::Result;
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;

use super::{
    Daily, Window, add_into, curseforge_earned_by_day, day_list, fill, group_names, income_by_day,
    metric_by_day, sum,
};

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Metric {
    Downloads,
    Views,
    Revenue,
}

impl Metric {
    fn as_str(self) -> &'static str {
        match self {
            Self::Downloads => "downloads",
            Self::Views => "views",
            Self::Revenue => "revenue",
        }
    }
}

#[derive(Deserialize, Default, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum By {
    #[default]
    Platform,
    Project,
}

/// Read from the same query string as the [`Window`].
#[derive(Deserialize)]
pub struct SeriesParams {
    pub metric: Metric,
    #[serde(default)]
    pub by: By,
}

#[derive(Serialize)]
pub struct Series {
    pub key: String,
    pub label: String,
    pub values: Vec<f64>,
}

#[derive(Serialize)]
pub struct Timeseries {
    pub days: Vec<NaiveDate>,
    pub series: Vec<Series>,
}

const MAX_SERIES: usize = 8;

/// Every place money or downloads come from, in the order the dashboard colours them.
const SOURCES: [(&str, &str); 4] = [
    ("modrinth", "Modrinth"),
    ("curseforge", "CurseForge"),
    ("kofi", "Ko-fi"),
    ("github", "GitHub Sponsors"),
];

pub async fn timeseries(
    pool: &PgPool,
    rate: f64,
    w: &Window,
    p: &SeriesParams,
) -> Result<Timeseries> {
    let (start, end) = w.bounds();
    let days = day_list(start, end);
    let (group, metric) = (w.group(), p.metric);
    let mut series = Vec::new();

    if let By::Project = p.by {
        let rows: Vec<(String, NaiveDate, f64)> = sqlx::query_as(
            "SELECT p.group_key, m.day, SUM(m.value)::float8
             FROM daily_metric m JOIN project p ON p.id = m.project_id
             WHERE m.metric = $1 AND m.dimension = '' AND m.day BETWEEN $2 AND $3
               AND ($4::text IS NULL OR p.group_key = $4)
             GROUP BY 1, 2",
        )
        .bind(metric.as_str())
        .bind(start)
        .bind(end)
        .bind(group)
        .fetch_all(pool)
        .await?;

        let mut per: HashMap<String, Daily> = HashMap::new();
        for (key, day, value) in rows {
            *per.entry(key).or_default().entry(day).or_default() += value;
        }
        let mut ranked: Vec<_> = per.into_iter().collect();
        ranked.sort_by(|a, b| sum(&b.1).total_cmp(&sum(&a.1)));
        // Past the limit, the smallest projects share one "Other" line.
        let keep = if ranked.len() > MAX_SERIES { MAX_SERIES - 1 } else { ranked.len() };
        let rest = ranked.split_off(keep);

        let names = group_names(pool).await?;
        for (key, values) in ranked {
            let label = names.get(&key).cloned().unwrap_or_else(|| key.clone());
            series.push(Series { key, label, values: fill(&days, &values) });
        }
        let mut other = Daily::new();
        for (_, values) in rest {
            add_into(&mut other, values);
        }
        if !other.is_empty() {
            series.push(Series {
                key: "other".into(),
                label: "Other".into(),
                values: fill(&days, &other),
            });
        }
        return Ok(Timeseries { days, series });
    }

    for (key, label) in SOURCES {
        let supporters = matches!(key, "kofi" | "github");
        let values = match metric {
            // Account-wide money can't be split by project, so it only shows without a project filter.
            Metric::Revenue if group.is_none() && key == "curseforge" => {
                curseforge_earned_by_day(pool, rate, start, end).await?
            }
            Metric::Revenue if group.is_none() && supporters => {
                income_by_day(pool, Some(key), start, end).await?
            }
            _ if supporters => continue,
            _ => metric_by_day(pool, metric.as_str(), Some(key), group, start, end).await?,
        };
        if values.values().any(|v| *v != 0.0) {
            series.push(Series {
                key: key.into(),
                label: label.into(),
                values: fill(&days, &values),
            });
        }
    }
    Ok(Timeseries { days, series })
}

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Dimension {
    GameVersion,
    Loader,
    Source,
    Country,
    Reason,
    Dependent,
}

impl Dimension {
    fn as_str(self) -> &'static str {
        match self {
            Self::GameVersion => "game_version",
            Self::Loader => "loader",
            Self::Source => "source",
            Self::Country => "country",
            Self::Reason => "reason",
            Self::Dependent => "dependent",
        }
    }
}

/// Read from the same query string as the [`Window`].
#[derive(Deserialize)]
pub struct BreakdownParams {
    pub dimension: Dimension,
}

#[derive(Serialize, Default)]
pub struct BreakdownRow {
    pub value: String,
    pub downloads: f64,
    pub previous: f64,
    pub modrinth: f64,
    pub curseforge: f64,
    /// For dependents: which of your projects this one pulled in, most downloads first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<Target>,
    #[serde(skip)]
    by_group: HashMap<String, f64>,
}

#[derive(Serialize)]
pub struct Target {
    pub key: String,
    pub name: String,
    pub downloads: f64,
}

#[derive(Serialize)]
pub struct Breakdown {
    /// Only downloads that reported a value, so shares aren't swamped by the ones that didn't.
    pub rows: Vec<BreakdownRow>,
    pub total: f64,
    /// Downloads in the range that reported no value.
    pub unknown: f64,
    pub platforms: Vec<String>,
}

pub async fn breakdown(pool: &PgPool, w: &Window, p: &BreakdownParams) -> Result<Breakdown> {
    let (start, end) = w.bounds();
    let (pstart, _) = w.previous();
    let rows: Vec<(String, String, String, bool, f64)> = sqlx::query_as(
        "SELECT m.dim_value, p.platform, p.group_key, m.day >= $2 AS current, SUM(m.value)::float8
         FROM daily_metric m JOIN project p ON p.id = m.project_id
         WHERE m.metric = 'downloads' AND m.dimension = $1 AND m.day BETWEEN $3 AND $4
           AND ($5::text IS NULL OR p.group_key = $5)
         GROUP BY 1, 2, 3, 4",
    )
    .bind(p.dimension.as_str())
    .bind(start)
    .bind(pstart)
    .bind(end)
    .bind(w.group())
    .fetch_all(pool)
    .await?;

    let mut map: BTreeMap<String, BreakdownRow> = BTreeMap::new();
    let mut platforms = BTreeSet::new();
    let mut unknown = 0.0;
    for (value, platform, group, current, amount) in rows {
        // XX is Modrinth's country code for "unknown or hidden".
        let missing = value.is_empty()
            || value.eq_ignore_ascii_case("unknown")
            || (p.dimension == Dimension::Country && value == "XX");
        if missing {
            if current {
                unknown += amount;
                platforms.insert(platform);
            }
            continue;
        }
        // CurseForge capitalises loader names and Modrinth doesn't.
        let value = if p.dimension == Dimension::Loader { value.to_lowercase() } else { value };
        let row = map
            .entry(value.clone())
            .or_insert_with(|| BreakdownRow { value, ..Default::default() });
        if !current {
            row.previous += amount;
            continue;
        }
        row.downloads += amount;
        if p.dimension == Dimension::Dependent {
            *row.by_group.entry(group).or_default() += amount;
        }
        if platform == "modrinth" {
            row.modrinth += amount;
        } else {
            row.curseforge += amount;
        }
        platforms.insert(platform);
    }

    let mut rows: Vec<_> =
        map.into_values().filter(|r| r.downloads > 0.0 || r.previous > 0.0).collect();
    if p.dimension == Dimension::Dependent {
        let names = group_names(pool).await?;
        for row in &mut rows {
            row.targets = row
                .by_group
                .drain()
                .map(|(key, downloads)| Target {
                    name: names.get(&key).cloned().unwrap_or_else(|| key.clone()),
                    key,
                    downloads,
                })
                .collect();
            row.targets.sort_by(|a, b| b.downloads.total_cmp(&a.downloads));
        }
    }
    rows.sort_by(|a, b| b.downloads.total_cmp(&a.downloads));
    let total = rows.iter().map(|r| r.downloads).sum();
    Ok(Breakdown { rows, total, unknown, platforms: platforms.into_iter().collect() })
}

#[derive(Serialize)]
pub struct Weekday {
    pub weekday: u32,
    pub average: f64,
}

pub async fn weekdays(pool: &PgPool, w: &Window) -> Result<Vec<Weekday>> {
    let (start, end) = w.bounds();
    // The current day is incomplete, so it would drag its weekday down.
    let end = end.pred_opt().unwrap_or(end);
    let values = metric_by_day(pool, "downloads", None, w.group(), start, end).await?;
    let (mut totals, mut counts) = ([0.0; 7], [0.0; 7]);
    for d in day_list(start, end) {
        let i = d.weekday().num_days_from_monday() as usize;
        totals[i] += values.get(&d).copied().unwrap_or(0.0);
        counts[i] += 1.0;
    }
    Ok((0..7)
        .map(|i| Weekday {
            weekday: i as u32,
            average: if counts[i] > 0.0 { totals[i] / counts[i] } else { 0.0 },
        })
        .collect())
}
