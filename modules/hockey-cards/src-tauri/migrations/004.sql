CREATE TABLE collection_runs (
    id INTEGER PRIMARY KEY,
    account_key TEXT NOT NULL,
    started_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    completed_at TEXT,
    status TEXT NOT NULL,
    result_json TEXT NOT NULL DEFAULT '{}'
);
CREATE TABLE collection_cards (
    account_key TEXT NOT NULL,
    template_id TEXT NOT NULL,
    record_json TEXT NOT NULL,
    first_seen_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    last_seen_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    last_run_id INTEGER NOT NULL REFERENCES collection_runs(id),
    missing_since TEXT,
    PRIMARY KEY(account_key, template_id)
);
CREATE TABLE collection_card_history (
    id INTEGER PRIMARY KEY,
    account_key TEXT NOT NULL,
    template_id TEXT NOT NULL,
    run_id INTEGER NOT NULL REFERENCES collection_runs(id),
    record_json TEXT NOT NULL,
    observed_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE collection_images (
    account_key TEXT NOT NULL,
    template_id TEXT NOT NULL,
    side TEXT NOT NULL CHECK(side IN ('front','back')),
    source_url TEXT NOT NULL,
    mime TEXT NOT NULL,
    bytes BLOB NOT NULL,
    etag TEXT,
    last_modified TEXT,
    max_age INTEGER NOT NULL DEFAULT 86400 CHECK(max_age >= 0 AND max_age <= 86400),
    checked_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY(account_key,template_id,side),
    FOREIGN KEY(account_key,template_id) REFERENCES collection_cards(account_key,template_id)
);
CREATE INDEX collection_cards_runs ON collection_cards(account_key,missing_since);
PRAGMA user_version=4;
