# Hockey Cards module instructions

The root Overlay Forge instructions govern delivery. Develop the module under `modules/hockey-cards` and use its existing Rust library and React views for host integration.

Keep product SQLite stores, the standalone COMC browser profile and any marketplace credentials separate from the host and Media. Keep persistence, validation and provider networking in Rust. React must never receive decrypted saved credentials, cookies or tokens. Preserve currency, provenance, import idempotency and history. Review migrations and backup/restore behavior before changing product schemas.

Use reviewed provider workflows. Changes to scraping, credential storage, paid services or marketplace write operations require a specifically reviewed issue. Keep unavailable providers visibly unavailable.
