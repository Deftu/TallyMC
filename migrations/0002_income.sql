-- Money from supporters rather than platforms: Ko-fi payments and GitHub Sponsors charges.
-- `supporter` and `message` are only kept when the supporter made them public. Refunds are negative.
CREATE TABLE income (
    source      TEXT             NOT NULL,
    external_id TEXT             NOT NULL,
    received_at TIMESTAMPTZ      NOT NULL,
    amount      DOUBLE PRECISION NOT NULL,
    currency    TEXT             NOT NULL,
    kind        TEXT             NOT NULL,
    recurring   BOOLEAN          NOT NULL DEFAULT false,
    supporter   TEXT,
    message     TEXT,
    tier        TEXT,
    PRIMARY KEY (source, external_id)
);

CREATE INDEX income_received ON income (received_at);
