use super::{cli::DashlaneCli, domain::*, repository};
use crate::db::HostDatabase;
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::Path,
    sync::Mutex,
    time::Duration,
};
use zeroize::Zeroizing;

#[derive(Default)]
pub struct VaultService {
    access: Mutex<()>,
}

impl VaultService {
    pub fn exclusive<T>(&self, operation: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
        let _access = self
            .access
            .try_lock()
            .map_err(|_| "Another Dashlane request is running. Wait for it to finish.")?;
        operation()
    }

    pub fn status(&self) -> Result<VaultStatus, String> {
        DashlaneCli::discover()?.status()
    }

    fn ready(&self) -> Result<DashlaneCli, String> {
        let cli = DashlaneCli::discover()?;
        cli.status()?.ready()?;
        Ok(cli)
    }

    fn items(&self, kind: ItemKind, id: Option<&str>) -> Result<Vec<RawItem>, String> {
        let cli = self.ready()?;
        let mut args = vec![kind.command().into(), "-o".into(), "json".into()];
        if let Some(id) = id {
            args.push(format!("id={id}").into());
        }
        let output = cli.run(&args, Duration::from_secs(60))?;
        serde_json::from_slice(&output).map_err(|_| "Dashlane returned an unsupported vault format. Update the CLI and retry; no output was logged.".into())
    }

    pub fn catalog(&self, kind: ItemKind, search: &str) -> Result<Catalog, String> {
        if search.len() > 300 {
            return Err("Search is limited to 300 characters.".into());
        }
        let query = search.trim().to_lowercase();
        let mut items = Vec::new();
        let mut matches = 0;
        for raw in self.items(kind, None)? {
            if !["title", "url", "login", "email"]
                .iter()
                .any(|field| raw.value(field).to_lowercase().contains(&query))
            {
                continue;
            }
            matches += 1;
            if items.len() < 200 {
                items.push(raw.summary(kind)?);
            }
        }
        items.sort_by_cached_key(|item| item.title.to_lowercase());
        Ok(Catalog { items, matches })
    }

    pub fn reveal(&self, reference: &CredentialRef) -> Result<Zeroizing<String>, String> {
        reference.validate()?;
        let items = self.items(reference.item.kind, Some(&reference.item.id))?;
        match items.as_slice() {
            [item] => item.reveal(reference),
            _ => Err(
                "The vault reference did not match exactly one item. Refresh and select it again."
                    .into(),
            ),
        }
    }

    // All backend consumers share this path. No renderer command returns a consumer credential.
    pub fn resolve(
        &self,
        db: &HostDatabase,
        consumer: CredentialConsumer,
    ) -> Result<Option<Zeroizing<String>>, String> {
        let Some(reference) = repository::load(db, consumer)? else {
            return Ok(None);
        };
        self.exclusive(|| self.reveal(&reference).map(Some))
    }

    pub fn save_binding(
        &self,
        db: &HostDatabase,
        consumer: CredentialConsumer,
        reference: Option<CredentialRef>,
    ) -> Result<(), String> {
        if let Some(reference) = &reference {
            // Verify before replacing the saved reference. The plaintext is immediately dropped.
            let _value = self.reveal(reference)?;
        }
        repository::save(db, consumer, reference)
    }

    pub fn sync(&self) -> Result<(), String> {
        self.ready()?
            .run(&["sync".into()], Duration::from_secs(90))?;
        Ok(())
    }

    pub fn lock(&self) -> Result<(), String> {
        let cli = self.ready()?;
        cli.run(&["lock".into()], Duration::from_secs(10))?;
        if cli.status()?.state != VaultState::Locked {
            return Err(
                "Dashlane did not confirm that the CLI vault is locked. Check it in PowerShell."
                    .into(),
            );
        }
        Ok(())
    }

    pub fn backup(&self, private_root: &Path, destination: &Path) -> Result<(), String> {
        let cli = self.ready()?;
        if !destination.is_absolute() || destination.extension().is_none_or(|ext| ext != "db") {
            return Err("Select an absolute destination with a .db extension.".into());
        }
        if destination.exists() {
            return Err("Choose a new filename. Existing backup files are never replaced.".into());
        }
        let staging = private_root.join(format!("dashlane-backup-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&staging).map_err(|_| "Could not create private backup staging.")?;
        let staged = staging.join("vault.db");
        let result = (|| {
            cli.run(
                &[
                    "backup".into(),
                    "--directory".into(),
                    staging.as_os_str().to_owned(),
                    "--filename".into(),
                    "vault.db".into(),
                ],
                Duration::from_secs(90),
            )?;
            let mut source =
                fs::File::open(&staged).map_err(|_| "Dashlane did not create the backup.")?;
            let mut header = [0u8; 16];
            source
                .read_exact(&mut header)
                .map_err(|_| "The CLI backup is incomplete.")?;
            if &header != b"SQLite format 3\0" {
                return Err("Dashlane returned an unsupported backup format.".into());
            }
            let mut output = OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(destination)
                .map_err(|_| {
                    "Could not create the backup. Choose a writable destination and a new filename."
                })?;
            let copied = (|| -> std::io::Result<()> {
                output.write_all(&header)?;
                std::io::copy(&mut source, &mut output)?;
                output.sync_all()
            })();
            drop(output);
            if copied.is_err() {
                let _ = fs::remove_file(destination);
                return Err("Could not finish writing the backup. A partial file may remain if cleanup failed.".into());
            }
            Ok(())
        })();
        let cleaned = (!staged.exists() || fs::remove_file(&staged).is_ok())
            && fs::remove_dir(&staging).is_ok();
        if !cleaned {
            return Err("Backup staging cleanup failed. Review dashlane-backup folders in the private app data directory before retrying.".into());
        }
        result
    }
}
