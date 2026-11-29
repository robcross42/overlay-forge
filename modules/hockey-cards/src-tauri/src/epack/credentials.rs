//! Only current-user DPAPI ciphertext is persisted. Plaintext never leaves Rust on load.
use super::auth::Credentials;
use rusqlite::{params, Connection, OptionalExtension};
use zeroize::Zeroizing;

type Result<T> = std::result::Result<T, String>;
fn db_error(_: rusqlite::Error) -> String {
    "Could not access saved credentials.".into()
}
pub fn exists(db: &Connection) -> Result<bool> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM account_credentials WHERE provider='upper_deck_epack')",
        [],
        |r| r.get(0),
    )
    .map_err(db_error)
}
pub fn forget(db: &Connection) -> Result<()> {
    // Remove freed content from the active SQLite file; older backups remain independent.
    db.execute_batch("PRAGMA secure_delete=ON;")
        .map_err(db_error)?;
    db.execute(
        "DELETE FROM account_credentials WHERE provider='upper_deck_epack'",
        [],
    )
    .map_err(db_error)?;
    Ok(())
}
pub fn save(db: &Connection, credentials: &Credentials) -> Result<()> {
    let plaintext = credentials.encode().map_err(|e| e.to_string())?;
    let ciphertext = protect(&plaintext, false)?;
    db.execute("INSERT INTO account_credentials(provider,protection,ciphertext) VALUES('upper_deck_epack','windows-dpapi-user-v1',?1) ON CONFLICT(provider) DO UPDATE SET ciphertext=excluded.ciphertext,protection=excluded.protection,updated_at=CURRENT_TIMESTAMP", params![&*ciphertext]).map_err(db_error)?;
    Ok(())
}
pub fn load(db: &Connection) -> Result<Credentials> {
    let ciphertext: Option<Vec<u8>> = db.query_row("SELECT ciphertext FROM account_credentials WHERE provider='upper_deck_epack' AND protection='windows-dpapi-user-v1'", [], |r| r.get(0)).optional().map_err(db_error)?;
    let ciphertext = ciphertext.ok_or("No saved credentials. Enter your email and password.")?;
    if ciphertext.len() > 65536 {
        return Err(
            "Saved credentials exceed the size limit. Forget them and sign in again.".into(),
        );
    }
    let plaintext = protect(&ciphertext, true)?;
    Credentials::decode(&plaintext).map_err(|e| e.to_string())
}

#[cfg(windows)]
fn protect(input: &[u8], decrypt: bool) -> Result<Zeroizing<Vec<u8>>> {
    use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
    use zeroize::Zeroize;
    let source = CRYPT_INTEGER_BLOB {
        cbData: input
            .len()
            .try_into()
            .map_err(|_| "Credential data too large.")?,
        pbData: input.as_ptr().cast_mut(),
    };
    let entropy_bytes = b"HockeyCardCompanion/upper_deck_epack/credentials/v1";
    let entropy = CRYPT_INTEGER_BLOB {
        cbData: entropy_bytes.len() as u32,
        pbData: entropy_bytes.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    // DPAPI owns the output allocation; user scope is the default (no LOCAL_MACHINE).
    let success = unsafe {
        if decrypt {
            CryptUnprotectData(
                &source,
                std::ptr::null_mut(),
                &entropy,
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptProtectData(
                &source,
                std::ptr::null(),
                &entropy,
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        }
    };
    if success == 0 {
        return Err("Windows could not unlock or protect these credentials. Saved credentials require the original Windows profile; forget them and sign in again if needed.".into());
    }
    let result = unsafe {
        let bytes = std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
        let owned = Zeroizing::new(bytes.to_vec());
        bytes.zeroize();
        LocalFree(output.pbData.cast());
        owned
    };
    Ok(result)
}
#[cfg(not(windows))]
fn protect(_: &[u8], _: bool) -> Result<Zeroizing<Vec<u8>>> {
    Err("Encrypted credential storage requires Windows.".into())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    #[test]
    fn encrypted_storage_restore_tamper_and_forget() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fixture.sqlite3");
        let db = Connection::open(&path).unwrap();
        crate::store::initialize(&db).unwrap();
        assert!(!exists(&db).unwrap());
        let credentials = Credentials::new(
            "synthetic@example.test".into(),
            "synthetic-password-22".into(),
        )
        .unwrap();
        save(&db, &credentials).unwrap();
        let original = credentials.encode().unwrap();
        assert!(load(&db).unwrap().encode().unwrap().as_slice() == original.as_slice());
        let file = std::fs::read(&path).unwrap();
        for secret in [
            b"synthetic@example.test".as_slice(),
            b"synthetic-password-22".as_slice(),
        ] {
            assert!(!file.windows(secret.len()).any(|w| w == secret));
        }
        let backup = dir.path().join("backup.sqlite3");
        db.backup(rusqlite::DatabaseName::Main, &backup, None)
            .unwrap();
        let restored = Connection::open(backup).unwrap();
        assert!(load(&restored).unwrap().encode().unwrap().as_slice() == original.as_slice());
        let encrypted: Vec<u8> = db
            .query_row("SELECT ciphertext FROM account_credentials", [], |r| {
                r.get(0)
            })
            .unwrap();
        let mut broken = encrypted;
        let last = broken.len() - 1;
        broken[last] ^= 0xff;
        db.execute("UPDATE account_credentials SET ciphertext=?1", [broken])
            .unwrap();
        assert!(load(&db).is_err());
        forget(&db).unwrap();
        assert!(!exists(&db).unwrap());
        assert!(load(&db).is_err());
        assert!(exists(&restored).unwrap()); // Forget cannot remove old backup copies.
    }
}
