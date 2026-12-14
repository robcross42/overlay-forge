use super::domain::{CredentialConsumer, CredentialRef};
use crate::db::HostDatabase;
use rusqlite::{params, Connection, OptionalExtension};

// Only references are durable. CLI account/cache and all secret values remain outside this table.
pub fn initialize(connection: &Connection) -> rusqlite::Result<()> {
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS obj_host_vault_binding (
        consumer TEXT PRIMARY KEY CHECK(consumer IN ('github')),
        reference_json TEXT NOT NULL
    );",
    )
}

pub fn load(
    db: &HostDatabase,
    consumer: CredentialConsumer,
) -> Result<Option<CredentialRef>, String> {
    let saved: Option<String> = db
        .connection()
        .map_err(|_| "Vault settings are unavailable.")?
        .query_row(
            "SELECT reference_json FROM obj_host_vault_binding WHERE consumer=?1",
            [consumer.key()],
            |row| row.get(0),
        )
        .optional()
        .map_err(|_| "Could not read the vault binding.")?;
    saved
        .map(|saved| {
            let reference: CredentialRef =
                serde_json::from_str(&saved).map_err(|_| "Invalid saved vault reference.")?;
            reference.validate()?;
            Ok(reference)
        })
        .transpose()
}

pub fn save(
    db: &HostDatabase,
    consumer: CredentialConsumer,
    reference: Option<CredentialRef>,
) -> Result<(), String> {
    let connection = db
        .connection()
        .map_err(|_| "Vault settings are unavailable.")?;
    match reference {
        Some(reference) => {
            reference.validate()?;
            let json = serde_json::to_string(&reference).map_err(|_| "Invalid vault reference.")?;
            connection.execute(
                "INSERT INTO obj_host_vault_binding(consumer,reference_json) VALUES(?1,?2)
                ON CONFLICT(consumer) DO UPDATE SET reference_json=excluded.reference_json",
                params![consumer.key(), json],
            )
        }
        None => connection.execute(
            "DELETE FROM obj_host_vault_binding WHERE consumer=?1",
            [consumer.key()],
        ),
    }
    .map_err(|_| "Could not save the vault binding.")?;
    Ok(())
}
