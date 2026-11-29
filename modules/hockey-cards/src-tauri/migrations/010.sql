CREATE TABLE comc_collection_scans (
    id TEXT PRIMARY KEY,
    account_key TEXT,
    account_label TEXT,
    state TEXT NOT NULL,
    started_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    finished_at TEXT,
    parser_version INTEGER NOT NULL,
    coverage TEXT NOT NULL,
    currency TEXT NOT NULL CHECK(currency='USD'),
    currency_evidence TEXT NOT NULL,
    expected_count INTEGER,
    pages INTEGER NOT NULL DEFAULT 0,
    items INTEGER NOT NULL DEFAULT 0,
    baseline_id TEXT REFERENCES comc_collection_scans(id),
    message TEXT NOT NULL DEFAULT ''
);
CREATE INDEX comc_collection_baselines ON comc_collection_scans(account_key,state,started_at);
CREATE TABLE comc_collection_items (
    scan_id TEXT NOT NULL REFERENCES comc_collection_scans(id),
    item_id TEXT NOT NULL,
    data TEXT NOT NULL CHECK(json_valid(data)),
    observed_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    PRIMARY KEY(scan_id,item_id)
);
CREATE TABLE comc_collection_changes (
    scan_id TEXT NOT NULL REFERENCES comc_collection_scans(id),
    item_id TEXT NOT NULL,
    kind TEXT NOT NULL,
    data TEXT NOT NULL CHECK(json_valid(data)),
    PRIMARY KEY(scan_id,item_id)
);
PRAGMA user_version=10;
