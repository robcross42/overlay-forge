//! Explicitly saved COMC credentials. Secret Service owns the only durable copy.
use secret_service::{
    blocking::{Collection, SecretService},
    EncryptionType,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    process::{Command, Stdio},
    sync::Mutex,
};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

static ACCESS: Mutex<()> = Mutex::new(());
const UNAVAILABLE: &str = "The desktop keyring is unavailable. You can still sign in on COMC.";
const LOCKED: &str = "Unlock the desktop keyring to use saved COMC credentials.";

#[derive(Deserialize, Serialize, Zeroize, ZeroizeOnDrop)]
#[serde(deny_unknown_fields)]
pub(crate) struct ComcCredentials {
    pub(crate) username: String,
    pub(crate) password: String,
}

impl ComcCredentials {
    pub(crate) fn prompt() -> Result<Option<Self>, String> {
        let output = Command::new("/usr/bin/zenity")
            .args([
                "--password",
                "--username",
                "--title=Remember COMC password in GNOME Keyring",
            ])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map_err(|_| "Could not open the native COMC password dialog.")?;
        let bytes = Zeroizing::new(output.stdout);
        if output.status.code() == Some(1) {
            return Ok(None);
        }
        if !output.status.success() || bytes.len() > 8192 {
            return Err("The native COMC password dialog could not be completed.".into());
        }
        let input = std::str::from_utf8(&bytes).map_err(|_| "Invalid COMC credentials.")?;
        let input = input.strip_suffix('\n').unwrap_or(input);
        let (username, password) = input
            .split_once('|')
            .ok_or("Enter the COMC username and password.")?;
        let credentials = Self {
            username: username.trim().to_owned(),
            password: password.to_owned(),
        };
        credentials.validate()?;
        Ok(Some(credentials))
    }

    fn validate(&self) -> Result<(), String> {
        if self.username.is_empty()
            || self.username.len() > 320
            || self.password.is_empty()
            || self.password.len() > 4096
            || self.username.chars().any(char::is_control)
            || self.password.chars().any(char::is_control)
        {
            return Err("Enter a valid COMC username and password.".into());
        }
        Ok(())
    }

    pub(crate) fn save(&self, host_id: &str) -> Result<(), String> {
        self.validate()?;
        let bytes = Zeroizing::new(
            serde_json::to_vec(self).map_err(|_| "Could not prepare COMC credentials.")?,
        );
        with_collection(|collection| {
            collection
                .create_item(
                    "Overlay Forge COMC sign-in",
                    attributes(host_id),
                    &bytes,
                    true,
                    "application/json",
                )
                .map_err(|_| "Could not save the COMC password in the desktop keyring.")?;
            Ok(())
        })
    }

    pub(crate) fn load(host_id: &str) -> Result<Self, String> {
        with_collection(|collection| {
            let items = collection
                .search_items(attributes(host_id))
                .map_err(|_| UNAVAILABLE)?;
            let item = match items.as_slice() {
                [item] => item,
                [] => return Err("Save your COMC password in Overlay Forge first.".into()),
                _ => {
                    return Err(
                        "Multiple saved COMC entries matched. Forget them before saving again."
                            .into(),
                    )
                }
            };
            if item.is_locked().map_err(|_| UNAVAILABLE)? {
                return Err(LOCKED.into());
            }
            let bytes = Zeroizing::new(item.get_secret().map_err(|_| UNAVAILABLE)?);
            let credentials: Self = serde_json::from_slice(&bytes)
                .map_err(|_| "The saved COMC credentials are invalid.")?;
            credentials.validate()?;
            Ok(credentials)
        })
    }

    pub(crate) fn forget(host_id: &str) -> Result<(), String> {
        with_collection(|collection| {
            for item in collection
                .search_items(attributes(host_id))
                .map_err(|_| UNAVAILABLE)?
            {
                if item.is_locked().map_err(|_| UNAVAILABLE)? {
                    return Err(LOCKED.into());
                }
                item.delete()
                    .map_err(|_| "Could not remove the saved COMC password.")?;
            }
            Ok(())
        })
    }
}

fn attributes(host_id: &str) -> HashMap<&str, &str> {
    HashMap::from([
        ("application", "com.overlayforge.desktop"),
        ("purpose", "comc-sign-in-v1"),
        ("host-id", host_id),
    ])
}

fn with_collection<T>(
    operation: impl FnOnce(&Collection<'_>) -> Result<T, String>,
) -> Result<T, String> {
    let _access = ACCESS.lock().map_err(|_| UNAVAILABLE)?;
    let service = SecretService::connect(EncryptionType::Dh).map_err(|_| UNAVAILABLE)?;
    let collection = service.get_default_collection().map_err(|_| UNAVAILABLE)?;
    if collection.is_locked().map_err(|_| UNAVAILABLE)? {
        return Err(LOCKED.into());
    }
    operation(&collection)
}
