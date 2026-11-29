CREATE TABLE provider_sync_runs (
    id INTEGER PRIMARY KEY,
    provider TEXT NOT NULL DEFAULT 'upper_deck_epack',
    started_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    finished_at TEXT,
    status TEXT NOT NULL DEFAULT 'running',
    result TEXT NOT NULL DEFAULT '{}'
);
CREATE TABLE provider_catalog_pages (
    id INTEGER PRIMARY KEY,
    run_id INTEGER NOT NULL REFERENCES provider_sync_runs(id),
    endpoint TEXT NOT NULL,
    retrieved_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    source_date TEXT,
    request TEXT NOT NULL,
    raw TEXT NOT NULL
);
CREATE TABLE provider_products (
    product_id TEXT PRIMARY KEY,
    provider TEXT NOT NULL DEFAULT 'upper_deck_epack',
    title TEXT NOT NULL,
    last_observed TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    snapshot_id INTEGER
);
CREATE TABLE provider_product_snapshots (
    id INTEGER PRIMARY KEY,
    product_id TEXT NOT NULL REFERENCES provider_products(product_id),
    run_id INTEGER NOT NULL REFERENCES provider_sync_runs(id),
    endpoint TEXT NOT NULL,
    retrieved_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    source_date TEXT,
    raw TEXT NOT NULL,
    normalized TEXT NOT NULL
);
CREATE TABLE provider_product_prices (
    id INTEGER PRIMARY KEY,
    product_id TEXT NOT NULL REFERENCES provider_products(product_id),
    item_id TEXT NOT NULL,
    item_type TEXT NOT NULL,
    amount INTEGER NOT NULL CHECK(amount >= 0),
    currency TEXT NOT NULL,
    currency_source TEXT NOT NULL,
    availability TEXT NOT NULL,
    discount TEXT NOT NULL,
    snapshot_id INTEGER NOT NULL REFERENCES provider_product_snapshots(id),
    observed_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE provider_product_odds_raw (
    id INTEGER PRIMARY KEY,
    snapshot_id INTEGER NOT NULL REFERENCES provider_product_snapshots(id),
    raw_content TEXT NOT NULL,
    normalized_text TEXT NOT NULL,
    parser_version INTEGER NOT NULL,
    parse_status TEXT NOT NULL
);
CREATE TABLE provider_product_odds (
    id INTEGER PRIMARY KEY,
    raw_id INTEGER NOT NULL REFERENCES provider_product_odds_raw(id),
    entry TEXT NOT NULL
);
CREATE TABLE provider_sync_errors (
    id INTEGER PRIMARY KEY,
    run_id INTEGER NOT NULL REFERENCES provider_sync_runs(id),
    product_id TEXT,
    error TEXT NOT NULL,
    recorded_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX provider_price_history ON provider_product_prices(product_id, item_id, id DESC);
CREATE INDEX provider_snapshot_history ON provider_product_snapshots(product_id, id DESC);
CREATE INDEX provider_odds_snapshot ON provider_product_odds_raw(snapshot_id);
PRAGMA user_version=2;
