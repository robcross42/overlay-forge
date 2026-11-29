//! eBay keys stay in the current Windows user's credential vault, outside collection backups.
use zeroize::Zeroizing;

type Result<T> = std::result::Result<T, String>;
pub struct Credentials {
    pub id: Zeroizing<String>,
    pub secret: Zeroizing<String>,
}
impl Credentials {
    pub fn new(id: String, secret: String) -> Result<Self> {
        let credentials = Self {
            id: Zeroizing::new(id),
            secret: Zeroizing::new(secret),
        };
        for value in [&credentials.id, &credentials.secret] {
            if value.is_empty()
                || value.len() > 1024
                || !value.bytes().all(|b| b.is_ascii_graphic())
            {
                return Err(
                    "Enter both production keys without spaces (maximum 1024 characters each)."
                        .into(),
                );
            }
        }
        Ok(credentials)
    }
}
pub fn environment_configured() -> bool {
    ["HCC_EBAY_CLIENT_ID", "HCC_EBAY_CLIENT_SECRET"]
        .iter()
        .all(|key| std::env::var(key).is_ok_and(|value| !value.trim().is_empty()))
}
pub fn load() -> Result<Credentials> {
    if let Some(saved) = vault::read()? {
        return Ok(saved);
    }
    Credentials::new(
        std::env::var("HCC_EBAY_CLIENT_ID")
            .map_err(|_| "Configure production eBay keys in Settings first.")?,
        std::env::var("HCC_EBAY_CLIENT_SECRET")
            .map_err(|_| "Configure production eBay keys in Settings first.")?,
    )
}
pub fn saved() -> Result<bool> {
    Ok(vault::read()?.is_some())
}
pub fn save(id: String, secret: String) -> Result<()> {
    vault::write(&Credentials::new(id, secret)?)
}
pub fn forget() -> Result<()> {
    vault::delete()
}

#[cfg(windows)]
mod vault {
    use super::*;
    use windows_sys::Win32::{
        Foundation::{GetLastError, ERROR_NOT_FOUND},
        Security::Credentials::*,
    };
    use zeroize::Zeroize;

    fn target() -> Vec<u16> {
        "HockeyCardCompanion/ebay/production/v1\0"
            .encode_utf16()
            .collect()
    }
    pub fn read() -> Result<Option<Credentials>> {
        let mut pointer = std::ptr::null_mut();
        let target = target();
        // Windows owns this allocation until CredFree. Copy only the bounded blob.
        if unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut pointer) } == 0 {
            return if unsafe { GetLastError() } == ERROR_NOT_FOUND {
                Ok(None)
            } else {
                Err("Cannot read eBay keys from Windows Credential Manager.".into())
            };
        }
        let bytes = unsafe {
            let credential = &*pointer;
            let result: Result<Zeroizing<Vec<u8>>> = if credential.CredentialBlobSize == 0
                || credential.CredentialBlobSize > CRED_MAX_CREDENTIAL_BLOB_SIZE
                || credential.CredentialBlob.is_null()
            {
                Err("Saved eBay keys are invalid. Replace or remove them in Settings.".into())
            } else {
                let blob = std::slice::from_raw_parts_mut(
                    credential.CredentialBlob,
                    credential.CredentialBlobSize as usize,
                );
                let copy = Zeroizing::new(blob.to_vec());
                blob.zeroize();
                Ok(copy)
            };
            CredFree(pointer.cast());
            result
        }?;
        let (id, secret): (String, String) = serde_json::from_slice(&bytes)
            .map_err(|_| "Saved eBay keys are invalid. Replace or remove them in Settings.")?;
        Ok(Some(Credentials::new(id, secret)?))
    }
    pub fn write(credentials: &Credentials) -> Result<()> {
        let mut blob = Zeroizing::new(
            serde_json::to_vec(&(credentials.id.as_str(), credentials.secret.as_str()))
                .map_err(|_| "Cannot prepare eBay keys for storage.")?,
        );
        if blob.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
            return Err("eBay keys exceed the Windows credential storage limit.".into());
        }
        let mut target = target();
        let mut username: Vec<u16> = "eBay production\0".encode_utf16().collect();
        let credential = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: target.as_mut_ptr(),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            // Persists across logins for this user on this computer, without roaming.
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            UserName: username.as_mut_ptr(),
            ..Default::default()
        };
        if unsafe { CredWriteW(&credential, 0) } == 0 {
            return Err("Cannot save eBay keys in Windows Credential Manager.".into());
        }
        Ok(())
    }
    pub fn delete() -> Result<()> {
        let target = target();
        if unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) } == 0
            && unsafe { GetLastError() } != ERROR_NOT_FOUND
        {
            return Err("Cannot remove eBay keys from Windows Credential Manager.".into());
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod vault {
    use super::*;
    pub fn read() -> Result<Option<Credentials>> {
        Ok(None)
    }
    pub fn write(_: &Credentials) -> Result<()> {
        Err("Saving eBay keys requires Windows Credential Manager.".into())
    }
    pub fn delete() -> Result<()> {
        Err("Removing saved eBay keys requires Windows Credential Manager.".into())
    }
}
