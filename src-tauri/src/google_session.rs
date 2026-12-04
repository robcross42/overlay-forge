//! One remembered desktop Google session, protected by the native credential store.
use crate::{
    db::HostDatabase,
    google_oauth::valid_refresh_token,
    secret_store::{NativeSecretStore, SecretStore},
};
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

#[derive(Deserialize, Serialize, Zeroize, ZeroizeOnDrop)]
#[serde(deny_unknown_fields)]
pub struct RememberedGoogle {
    pub subject: String,
    pub refresh_token: String,
}

impl RememberedGoogle {
    pub fn save(&self, db: &HostDatabase) -> Result<(), String> {
        let bytes = Zeroizing::new(
            serde_json::to_vec(self)
                .map_err(|_| "Could not prepare the Google session for storage.")?,
        );
        let host = db
            .ai_host_id()
            .map_err(|_| "Could not open protected storage.")?;
        let protected = NativeSecretStore
            .protect(&host, &bytes)
            .map_err(|e| e.to_string())?;
        db.save_google_session(&protected)
            .map_err(|_| "Could not save the remembered Google session.".into())
    }

    pub fn load(db: &HostDatabase, protected: &[u8]) -> Result<Self, String> {
        let host = db
            .ai_host_id()
            .map_err(|_| "Could not open protected storage.")?;
        let bytes = NativeSecretStore
            .unprotect(&host, protected)
            .map_err(|e| e.to_string())?;
        let saved: Self = serde_json::from_slice(&bytes)
            .map_err(|_| "The remembered Google session is invalid.")?;
        if saved.subject.trim().is_empty() || !valid_refresh_token(&saved.refresh_token) {
            return Err("The remembered Google session is invalid.".into());
        }
        Ok(saved)
    }
}
