use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use axum::{
    Form, Json, Router,
    extract::{Path, Query, Request, State},
    http::{HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use axum_extra::extract::{
    CookieJar,
    cookie::{Cookie, SameSite},
};
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::Sha256;
use sqlx::PgPool;
use subtle::ConstantTimeEq;
use tokio::sync::Mutex;
use tower_http::services::{ServeDir, ServeFile};
use tracing::warn;

use crate::{
    analytics::{
        self, Breakdown, BreakdownParams, Overview, ProjectRow, PublicStats, ReleaseImpact,
        SeriesParams, Support, Timeseries, Weekday, Window,
    },
    config::{AuthConfig, Config},
    sources::{Collector, kofi},
    store,
};

const COOKIE: &str = "tallymc_session";
/// How long public stats are reused before the database is asked again.
const PUBLIC_TTL: Duration = Duration::from_secs(300);

pub type PublicCache = Arc<Mutex<Option<(Instant, Arc<PublicStats>)>>>;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: Arc<Config>,
    pub collector: Collector,
    pub public_cache: PublicCache,
}

pub fn router(state: AppState) -> Router {
    let protected = Router::new()
        .route("/overview", get(overview))
        .route("/timeseries", get(timeseries))
        .route("/projects", get(projects))
        .route("/breakdown", get(breakdown))
        .route("/releases", get(releases))
        .route("/weekdays", get(weekdays))
        .route("/support", get(support))
        .route("/collect", post(collect))
        .route_layer(middleware::from_fn_with_state(state.clone(), require_session));

    let api = Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/session", get(session))
        .route("/login", post(login))
        .route("/logout", post(logout))
        .route("/hooks/kofi", post(kofi_hook))
        .route("/public/stats", get(public_stats))
        .route("/public/stats/{key}", get(public_project))
        .merge(protected)
        .fallback(|| async { ApiError::NotFound });

    let static_dir = &state.config.static_dir;
    let spa = ServeDir::new(static_dir).fallback(ServeFile::new(static_dir.join("index.html")));

    Router::new().nest("/api", api).fallback_service(spa).with_state(state)
}

enum ApiError {
    Internal(anyhow::Error),
    BadRequest(String),
    Unauthorized,
    NotFound,
}

impl From<anyhow::Error> for ApiError {
    fn from(e: anyhow::Error) -> Self {
        Self::Internal(e)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            Self::Internal(e) => {
                tracing::error!("request failed: {e:#}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Something went wrong on the server. The log has the details.".to_owned(),
                )
            }
            Self::BadRequest(m) => (StatusCode::BAD_REQUEST, m),
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, "Sign in first.".to_owned()),
            Self::NotFound => (StatusCode::NOT_FOUND, "Not found.".to_owned()),
        };
        (status, Json(json!({ "error": message }))).into_response()
    }
}

type ApiResult<T> = Result<Json<T>, ApiError>;

fn session_token(secret: &str) -> String {
    let mut mac =
        Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC accepts any key length");
    mac.update(b"tallymc-session-v1");
    hex::encode(mac.finalize().into_bytes())
}

fn signed_in(config: &Config, jar: &CookieJar) -> bool {
    match &config.auth {
        AuthConfig::Disabled => true,
        AuthConfig::Password { secret, .. } => jar
            .get(COOKIE)
            .is_some_and(|c| c.value().as_bytes().ct_eq(session_token(secret).as_bytes()).into()),
    }
}

async fn require_session(
    State(state): State<AppState>,
    jar: CookieJar,
    req: Request,
    next: Next,
) -> Response {
    if signed_in(&state.config, &jar) {
        next.run(req).await
    } else {
        ApiError::Unauthorized.into_response()
    }
}

async fn session(State(state): State<AppState>, jar: CookieJar) -> Json<serde_json::Value> {
    Json(json!({
        "signed_in": signed_in(&state.config, &jar),
        "auth_required": !matches!(state.config.auth, AuthConfig::Disabled),
    }))
}

#[derive(Deserialize)]
struct LoginBody {
    password: String,
}

async fn login(
    State(state): State<AppState>,
    jar: CookieJar,
    Json(body): Json<LoginBody>,
) -> Result<(CookieJar, StatusCode), ApiError> {
    let AuthConfig::Password { password, secret, secure_cookies } = &state.config.auth else {
        return Ok((jar, StatusCode::NO_CONTENT));
    };
    if !bool::from(body.password.as_bytes().ct_eq(password.as_bytes())) {
        // Slows down guessing without needing any stored state.
        tokio::time::sleep(Duration::from_secs(1)).await;
        return Err(ApiError::BadRequest("That password isn't right.".into()));
    }
    let cookie = Cookie::build((COOKIE, session_token(secret)))
        .path("/")
        .http_only(true)
        .secure(*secure_cookies)
        .same_site(SameSite::Strict)
        .max_age(time::Duration::days(30))
        .build();
    Ok((jar.add(cookie), StatusCode::NO_CONTENT))
}

async fn logout(jar: CookieJar) -> (CookieJar, StatusCode) {
    (jar.remove(Cookie::build(COOKIE).path("/")), StatusCode::NO_CONTENT)
}

fn rate(s: &AppState) -> f64 {
    s.config.curseforge.point_value_usd
}

async fn overview(State(s): State<AppState>, Query(w): Query<Window>) -> ApiResult<Overview> {
    Ok(Json(analytics::overview(&s.pool, rate(&s), &w).await?))
}

async fn timeseries(
    State(s): State<AppState>,
    Query(w): Query<Window>,
    Query(p): Query<SeriesParams>,
) -> ApiResult<Timeseries> {
    Ok(Json(analytics::timeseries(&s.pool, rate(&s), &w, &p).await?))
}

async fn projects(
    State(s): State<AppState>,
    Query(w): Query<Window>,
) -> ApiResult<Vec<ProjectRow>> {
    Ok(Json(analytics::projects(&s.pool, &w).await?))
}

async fn breakdown(
    State(s): State<AppState>,
    Query(w): Query<Window>,
    Query(p): Query<BreakdownParams>,
) -> ApiResult<Breakdown> {
    Ok(Json(analytics::breakdown(&s.pool, &w, &p).await?))
}

async fn releases(
    State(s): State<AppState>,
    Query(w): Query<Window>,
) -> ApiResult<Vec<ReleaseImpact>> {
    Ok(Json(analytics::releases(&s.pool, &w).await?))
}

async fn weekdays(State(s): State<AppState>, Query(w): Query<Window>) -> ApiResult<Vec<Weekday>> {
    Ok(Json(analytics::weekdays(&s.pool, &w).await?))
}

async fn support(State(s): State<AppState>) -> ApiResult<Support> {
    Ok(Json(analytics::support(&s.pool).await?))
}

async fn collect(State(s): State<AppState>) -> StatusCode {
    let collector = s.collector.clone();
    tokio::spawn(async move { collector.run().await });
    StatusCode::ACCEPTED
}

#[derive(Deserialize)]
struct KofiForm {
    data: String,
}

/// Ko-fi retries until it gets a 200, so only a failure to store the payment answers with an error.
async fn kofi_hook(State(s): State<AppState>, Form(form): Form<KofiForm>) -> StatusCode {
    let Some(expected) = &s.config.kofi_token else {
        return StatusCode::NOT_FOUND;
    };
    let payload: kofi::Payload = match serde_json::from_str(&form.data) {
        Ok(p) => p,
        Err(e) => {
            warn!("ignoring a Ko-fi webhook that couldn't be read: {e}");
            return StatusCode::BAD_REQUEST;
        }
    };
    if !bool::from(payload.verification_token.as_bytes().ct_eq(expected.as_bytes())) {
        warn!("ignoring a Ko-fi webhook with the wrong verification token");
        return StatusCode::UNAUTHORIZED;
    }
    if payload.is_test() {
        tracing::info!(
            "Ko-fi's test webhook arrived and the token matches. Test payments aren't stored"
        );
        return StatusCode::OK;
    }
    if !payload.currency.eq_ignore_ascii_case("USD") {
        warn!(
            "Ko-fi sent a payment in {}. TallyMC only adds up US dollars, so it's stored but left out of totals",
            payload.currency
        );
    }
    let row = match payload.into_row() {
        Ok(r) => r,
        Err(e) => {
            warn!("ignoring a Ko-fi webhook: {e:#}");
            return StatusCode::BAD_REQUEST;
        }
    };
    match store::insert_income(&s.pool, kofi::SOURCE, &row).await {
        Ok(_) => StatusCode::OK,
        Err(e) => {
            tracing::error!("couldn't store a Ko-fi payment: {e:#}");
            StatusCode::INTERNAL_SERVER_ERROR
        }
    }
}

async fn cached_public_stats(s: &AppState) -> Result<Arc<PublicStats>, ApiError> {
    if !s.config.public_stats {
        return Err(ApiError::NotFound);
    }
    let mut cache = s.public_cache.lock().await;
    if let Some((at, stats)) = cache.as_ref()
        && at.elapsed() < PUBLIC_TTL
    {
        return Ok(stats.clone());
    }
    let stats = Arc::new(analytics::public_stats(&s.pool).await?);
    *cache = Some((Instant::now(), stats.clone()));
    Ok(stats)
}

/// Public responses can be read from any site and cached by browsers and proxies.
fn public_response(body: &impl Serialize) -> Response {
    let mut res = Json(body).into_response();
    let headers = res.headers_mut();
    headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=300"));
    res
}

async fn public_stats(State(s): State<AppState>) -> Result<Response, ApiError> {
    let stats = cached_public_stats(&s).await?;
    Ok(public_response(&*stats))
}

async fn public_project(
    State(s): State<AppState>,
    Path(key): Path<String>,
) -> Result<Response, ApiError> {
    let stats = cached_public_stats(&s).await?;
    let key = crate::config::group_key(&key);
    let project = stats.projects.iter().find(|p| p.key == key).ok_or(ApiError::NotFound)?;
    Ok(public_response(project))
}
