CREATE TABLE research_targets(account_key TEXT NOT NULL, template_id TEXT NOT NULL, record_json TEXT, PRIMARY KEY(account_key,template_id));
INSERT INTO research_targets(account_key,template_id) SELECT account_key,template_id FROM collection_cards;
CREATE TRIGGER collection_research_target AFTER INSERT ON collection_cards BEGIN INSERT OR IGNORE INTO research_targets(account_key,template_id) VALUES(NEW.account_key,NEW.template_id); END;
CREATE TABLE new_market_scans (
    id INTEGER PRIMARY KEY,
    account_key TEXT NOT NULL,
    template_id TEXT NOT NULL,
    result_json TEXT NOT NULL,
    observed_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY(account_key,template_id) REFERENCES research_targets(account_key,template_id)
);
INSERT INTO new_market_scans SELECT * FROM market_scans;
DROP TABLE market_scans;
ALTER TABLE new_market_scans RENAME TO market_scans;
CREATE TABLE new_auction_scans(id INTEGER PRIMARY KEY, account_key TEXT NOT NULL, template_id TEXT NOT NULL, result_json TEXT NOT NULL, observed_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP, FOREIGN KEY(account_key,template_id) REFERENCES research_targets(account_key,template_id));
INSERT INTO new_auction_scans SELECT * FROM auction_scans;
DROP TABLE auction_scans;
ALTER TABLE new_auction_scans RENAME TO auction_scans;
CREATE TABLE new_sold_evidence(id INTEGER PRIMARY KEY, account_key TEXT NOT NULL, template_id TEXT NOT NULL, amount INTEGER NOT NULL CHECK(amount>0), currency TEXT NOT NULL CHECK(currency IN ('USD','CAD')), sold_on TEXT NOT NULL, condition TEXT NOT NULL, reference TEXT NOT NULL, source TEXT NOT NULL DEFAULT 'ebay', recorded_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP, UNIQUE(account_key,template_id,amount,currency,sold_on,condition,reference), FOREIGN KEY(account_key,template_id) REFERENCES research_targets(account_key,template_id));
INSERT INTO new_sold_evidence SELECT * FROM sold_evidence;
DROP TABLE sold_evidence;
ALTER TABLE new_sold_evidence RENAME TO sold_evidence;
CREATE TABLE new_product_links(account_key TEXT NOT NULL, template_id TEXT NOT NULL, product_id TEXT NOT NULL, condition TEXT NOT NULL, PRIMARY KEY(account_key,template_id), FOREIGN KEY(account_key,template_id) REFERENCES research_targets(account_key,template_id));
INSERT INTO new_product_links SELECT * FROM product_links;
DROP TABLE product_links;
ALTER TABLE new_product_links RENAME TO product_links;
CREATE INDEX market_scans_card ON market_scans(account_key,template_id,id);
CREATE INDEX auction_scans_card ON auction_scans(account_key,template_id,id);
CREATE TABLE resale_holdings(id INTEGER PRIMARY KEY, identity_id INTEGER NOT NULL REFERENCES identities(id), marketplace TEXT NOT NULL CHECK(marketplace IN ('comc','authority')), item_id TEXT NOT NULL, data TEXT NOT NULL, revision INTEGER NOT NULL DEFAULT 1, missing_since TEXT, reconciled_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP, UNIQUE(marketplace,item_id));
CREATE TABLE resale_history(id INTEGER PRIMARY KEY, entity TEXT NOT NULL, entity_id INTEGER NOT NULL, data TEXT NOT NULL, recorded_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP);
CREATE INDEX resale_history_entity ON resale_history(entity,entity_id,id);
CREATE TABLE resale_imports(id INTEGER PRIMARY KEY, marketplace TEXT NOT NULL, complete INTEGER NOT NULL, source_json TEXT NOT NULL, recorded_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP);
CREATE TABLE resale_events(id INTEGER PRIMARY KEY, holding_id INTEGER REFERENCES resale_holdings(id), kind TEXT NOT NULL, marketplace TEXT NOT NULL, reference TEXT NOT NULL, data TEXT NOT NULL, recorded_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP, updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP);
CREATE UNIQUE INDEX resale_transaction_reference ON resale_events(marketplace,kind,reference) WHERE reference<>'' AND kind IN ('sale','withdrawal');
CREATE INDEX resale_events_holding ON resale_events(holding_id,kind,id);
CREATE TABLE resale_research_links(holding_id INTEGER NOT NULL REFERENCES resale_holdings(id), account_key TEXT NOT NULL, template_id TEXT NOT NULL, recorded_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP, PRIMARY KEY(holding_id,account_key,template_id), FOREIGN KEY(account_key,template_id) REFERENCES research_targets(account_key,template_id));
PRAGMA user_version=8;
