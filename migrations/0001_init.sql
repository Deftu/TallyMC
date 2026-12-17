CREATE TABLE project (
    id          BIGSERIAL PRIMARY KEY,
    platform    TEXT        NOT NULL,
    external_id TEXT        NOT NULL,
    slug        TEXT        NOT NULL,
    name        TEXT        NOT NULL,
    icon_url    TEXT,
    url         TEXT        NOT NULL,
    group_key   TEXT        NOT NULL,
    first_seen  TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (platform, external_id)
);

-- balance_usd is money still held on the platform (available + pending). lifetime_usd is everything
-- ever earned, when the platform reports it. raw_value holds CurseForge points.
CREATE TABLE balance_snapshot (
    platform     TEXT             NOT NULL,
    taken_at     TIMESTAMPTZ      NOT NULL,
    balance_usd  DOUBLE PRECISION NOT NULL,
    lifetime_usd DOUBLE PRECISION,
    raw_value    DOUBLE PRECISION,
    PRIMARY KEY (platform, taken_at)
);

CREATE TABLE counter_snapshot (
    project_id BIGINT      NOT NULL REFERENCES project (id) ON DELETE CASCADE,
    counter    TEXT        NOT NULL,
    taken_at   TIMESTAMPTZ NOT NULL,
    value      BIGINT      NOT NULL,
    PRIMARY KEY (project_id, counter, taken_at)
);

-- One row per day, project, metric and breakdown value. `dimension` is empty for the project total,
-- otherwise game_version, loader, source or country.
CREATE TABLE daily_metric (
    day        DATE             NOT NULL,
    project_id BIGINT           NOT NULL REFERENCES project (id) ON DELETE CASCADE,
    metric     TEXT             NOT NULL,
    dimension  TEXT             NOT NULL DEFAULT '',
    dim_value  TEXT             NOT NULL DEFAULT '',
    value      DOUBLE PRECISION NOT NULL,
    PRIMARY KEY (day, project_id, metric, dimension, dim_value)
);

CREATE INDEX daily_metric_lookup ON daily_metric (metric, dimension, day);

-- Versions on Modrinth and files on CurseForge. `downloads` is the last count seen, which CurseForge
-- download deltas are measured against.
CREATE TABLE release (
    project_id     BIGINT      NOT NULL REFERENCES project (id) ON DELETE CASCADE,
    external_id    TEXT        NOT NULL,
    version_number TEXT        NOT NULL,
    name           TEXT        NOT NULL,
    published_at   TIMESTAMPTZ NOT NULL,
    game_versions  TEXT[]      NOT NULL DEFAULT '{}',
    loaders        TEXT[]      NOT NULL DEFAULT '{}',
    downloads      BIGINT      NOT NULL DEFAULT 0,
    PRIMARY KEY (project_id, external_id)
);

CREATE INDEX release_published ON release (published_at);

CREATE TABLE collector_state (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE collector_run (
    id          BIGSERIAL PRIMARY KEY,
    started_at  TIMESTAMPTZ NOT NULL,
    finished_at TIMESTAMPTZ NOT NULL,
    source      TEXT        NOT NULL,
    ok          BOOLEAN     NOT NULL,
    message     TEXT
);

-- ModRevenueTracker wrote balances into a `payout` table every 30 minutes. If this database still has
-- it, carry that history over. Its CurseForge column was already converted at $0.05 a point.
DO $$
BEGIN
    IF to_regclass('public.payout') IS NOT NULL THEN
        INSERT INTO balance_snapshot (platform, taken_at, balance_usd)
        SELECT 'modrinth', time AT TIME ZONE 'UTC', modrinth_balance
        FROM payout
        WHERE modrinth_balance IS NOT NULL
        ON CONFLICT DO NOTHING;

        INSERT INTO balance_snapshot (platform, taken_at, balance_usd, raw_value)
        SELECT 'curseforge', time AT TIME ZONE 'UTC', curseforge_points, round(curseforge_points / 0.05)
        FROM payout
        WHERE curseforge_points IS NOT NULL
        ON CONFLICT DO NOTHING;
    END IF;
END
$$;
