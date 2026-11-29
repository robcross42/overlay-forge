CREATE TABLE market_scans (
    id INTEGER PRIMARY KEY,
    account_key TEXT NOT NULL,
    template_id TEXT NOT NULL,
    result_json TEXT NOT NULL,
    observed_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY(account_key,template_id) REFERENCES collection_cards(account_key,template_id)
);
CREATE INDEX market_scans_card ON market_scans(account_key,template_id,id);
PRAGMA user_version=6;
