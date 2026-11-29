CREATE TABLE account_credentials (
    provider TEXT PRIMARY KEY CHECK (provider = 'upper_deck_epack'),
    protection TEXT NOT NULL CHECK (protection = 'windows-dpapi-user-v1'),
    ciphertext BLOB NOT NULL CHECK (length(ciphertext) > 0),
    updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);
PRAGMA user_version=3;
