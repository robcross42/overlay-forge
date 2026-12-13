use super::domain::{VaultState, VaultStatus};
use std::{
    ffi::OsString,
    io::Read,
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

const OUTPUT_LIMIT: usize = 16 * 1024 * 1024;

pub struct DashlaneCli {
    path: PathBuf,
}

impl DashlaneCli {
    pub fn discover() -> Result<Self, String> {
        if !cfg!(windows) {
            return Err(
                "Dashlane integration is currently available on Windows desktop only.".into(),
            );
        }
        // No current-directory or PATH search: the executable is explicitly installed for this user.
        let path = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .ok_or("The Windows application directory is unavailable.")?
            .join("OverlayForge/tools/dashlane/dcli.exe");
        if !path.is_file() {
            return Err("Install the signed Dashlane Windows CLI as %LOCALAPPDATA%\\OverlayForge\\tools\\dashlane\\dcli.exe, then refresh.".into());
        }
        Ok(Self { path })
    }

    pub fn status(&self) -> Result<VaultStatus, String> {
        let output = self.run(&["status".into()], Duration::from_secs(10))?;
        let text = std::str::from_utf8(&output)
            .map_err(|_| "Dashlane returned an unsupported status format.")?;
        if text.lines().any(|line| line.trim() == "Logged in: No") {
            return Ok(VaultStatus { state: VaultState::SignedOut, message: "Register the CLI with dcli sync in PowerShell, then refresh. Passwordless accounts are unsupported." });
        }
        if !text.lines().any(|line| line.trim() == "Logged in: Yes") {
            return Err("Could not determine Dashlane authentication status. Check dcli status in PowerShell.".into());
        }
        if text.lines().any(|line| line.trim() == "Locked: Yes") {
            return Ok(VaultStatus { state: VaultState::Locked, message: "Dashlane is locked. Run dcli sync in PowerShell to unlock, then refresh. CLI access requires its OS-protected saved-master-password setting." });
        }
        if !text.lines().any(|line| line.trim() == "Locked: No") {
            return Err(
                "Could not determine Dashlane lock status. Check dcli status in PowerShell.".into(),
            );
        }
        Ok(VaultStatus {
            state: VaultState::Ready,
            message: "Dashlane CLI is unlocked. Vault access is read-only.",
        })
    }

    pub fn run(&self, args: &[OsString], timeout: Duration) -> Result<Zeroizing<Vec<u8>>, String> {
        let mut command = Command::new(&self.path);
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .env("NO_COLOR", "1");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000); // CREATE_NO_WINDOW; interactive authentication is separate.
        }
        let mut child = command.spawn().map_err(|_| "Dashlane CLI could not start. Check its installation and Windows application-control policy.")?;
        let oversized = Arc::new(AtomicBool::new(false));
        let stdout = child
            .stdout
            .take()
            .ok_or("Dashlane output is unavailable.")?;
        let stderr = child
            .stderr
            .take()
            .ok_or("Dashlane output is unavailable.")?;
        let reader = |stream: Box<dyn Read + Send>, oversized: Arc<AtomicBool>| {
            thread::spawn(move || {
                let mut bytes = Zeroizing::new(Vec::new());
                let result = stream
                    .take((OUTPUT_LIMIT + 1) as u64)
                    .read_to_end(&mut bytes);
                if bytes.len() > OUTPUT_LIMIT {
                    oversized.store(true, Ordering::SeqCst);
                }
                (bytes, result.is_ok())
            })
        };
        let out = reader(Box::new(stdout), oversized.clone());
        let err = reader(Box::new(stderr), oversized.clone());
        let start = Instant::now();
        let result = loop {
            if oversized.load(Ordering::SeqCst) || start.elapsed() > timeout {
                let _ = child.kill();
                let _ = child.wait();
                break Err("Dashlane exceeded the time or output limit. Retry in PowerShell and refresh; no raw output was logged.");
            }
            match child.try_wait() {
                Ok(Some(status)) => {
                    break if status.success() {
                        Ok(())
                    } else {
                        Err("Dashlane could not complete the request. Check dcli status or dcli sync in PowerShell, then retry. The item may be missing or synchronization unavailable.")
                    }
                }
                Ok(None) => thread::sleep(Duration::from_millis(25)),
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break Err("Could not wait for Dashlane.");
                }
            }
        };
        let (stdout, out_ok) = out.join().map_err(|_| "Could not read Dashlane output.")?;
        let (_stderr, err_ok) = err.join().map_err(|_| "Could not read Dashlane output.")?;
        result.map_err(str::to_owned)?;
        if !out_ok || !err_ok || oversized.load(Ordering::SeqCst) {
            return Err(
                "Dashlane output exceeded the supported limit or could not be read.".into(),
            );
        }
        Ok(stdout)
    }
}
