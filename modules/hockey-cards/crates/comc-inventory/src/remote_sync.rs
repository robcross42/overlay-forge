//! Typed local browser-to-desktop COMC sync control. Only the desktop owns the worker.
use crate::{
    search::{SearchCriteria, SearchStore},
    sync::{PlannedSearch, SalesScope, ScanOptions},
    InventoryError,
};
use serde::{Deserialize, Serialize};

pub const MAX_REQUEST_BYTES: usize = 64 * 1024;
pub const MAX_RESPONSE_BYTES: usize = 1024 * 1024;

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScanSelection {
    pub profile_ids: Vec<i64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub collection_ids: Vec<i64>,
    pub criteria: Option<SearchCriteria>,
    pub include_broad: bool,
}

impl ScanSelection {
    /// Resolve collection membership before crossing a browser/desktop version boundary.
    pub fn expand_collections(mut self, store: &SearchStore<'_>) -> Result<Self, InventoryError> {
        if !self.collection_ids.is_empty() {
            self.profile_ids = store.selected_profiles(self.profile_ids, self.collection_ids)?
                .into_iter().map(|profile| profile.id).collect();
            self.collection_ids = Vec::new();
        }
        Ok(self)
    }

    pub fn plan(self, store: &SearchStore<'_>) -> Result<Vec<PlannedSearch>, InventoryError> {
        let mut searches = Vec::new();
        let mut add = |criteria: SearchCriteria,
                       label: String,
                       targeted: bool|
         -> Result<(), InventoryError> {
            for branch in criteria.branches()? {
                searches.push(PlannedSearch {
                    branch,
                    label: label.clone(),
                    targeted,
                });
            }
            Ok(())
        };
        if self.include_broad {
            add(
                SearchCriteria::default(),
                "Recently Added (Buy Now, 2020 onward)".into(),
                false,
            )?;
        }
        for profile in store.selected_profiles(self.profile_ids, self.collection_ids)? {
            add(profile.criteria, profile.name, true)?;
        }
        if let Some(criteria) = self.criteria {
            add(criteria, "Custom search".into(), true)?;
        }
        Ok(searches)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RemoteSyncRequest {
    pub owner_email: String,
    pub action: RemoteSyncAction,
}

#[derive(Deserialize, Serialize)]
#[serde(
    tag = "action",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum RemoteSyncAction {
    Status,
    Start {
        sales_scope: Option<SalesScope>,
        selection: Option<ScanSelection>,
        options: Option<ScanOptions>,
    },
    Stop,
    End,
    #[cfg(debug_assertions)]
    ProbeRecentSales { source_url: String, fetch: bool },
    PhysicalPricesStart,
    PhysicalPricesStatus,
    ConnectionStatus,
    Connect { reset_session: Option<bool> },
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RemoteSyncResponse {
    pub result: Option<serde_json::Value>,
    pub error: Option<String>,
}

impl RemoteSyncResponse {
    pub fn from_result(result: Result<serde_json::Value, String>) -> Self {
        match result {
            Ok(result) => Self {
                result: Some(result),
                error: None,
            },
            Err(error) => Self {
                result: None,
                error: Some(error),
            },
        }
    }
}

#[cfg(target_os = "linux")]
mod local {
    use super::*;
    use serde::de::DeserializeOwned;
    use std::{
        fs::{self, DirBuilder, File, Metadata, OpenOptions},
        io::{BufRead, BufReader, Read, Write},
        os::{
            fd::AsRawFd,
            unix::{
                fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt},
                net::{UnixListener, UnixStream},
            },
        },
        path::{Path, PathBuf},
        time::Duration,
    };

    const UNAVAILABLE: &str =
        "The Ubuntu desktop COMC control is unavailable. Open Overlay Forge on Ubuntu.";
    const INSECURE: &str = "The local COMC control socket must be private to the desktop user.";
    const TIMEOUT: Duration = Duration::from_secs(10);

    fn validate_private(metadata: &Metadata, mode: u32) -> Result<(), String> {
        // SAFETY: geteuid takes no pointers and simply returns the process effective user ID.
        if metadata.uid() != unsafe { libc::geteuid() } || metadata.mode() & 0o777 != mode {
            return Err(INSECURE.into());
        }
        Ok(())
    }

    /// XDG_RUNTIME_DIR is shared by this user's browser service and desktop app.
    /// Require a private, non-symlink runtime directory before resolving the socket.
    pub fn socket_path() -> Result<PathBuf, String> {
        let runtime = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .ok_or(UNAVAILABLE)?;
        if !runtime.is_absolute() || fs::canonicalize(&runtime).map_err(|_| UNAVAILABLE)? != runtime
        {
            return Err(INSECURE.into());
        }
        let metadata = fs::symlink_metadata(&runtime).map_err(|_| UNAVAILABLE)?;
        if !metadata.is_dir() {
            return Err(INSECURE.into());
        }
        validate_private(&metadata, 0o700)?;
        Ok(runtime.join("overlay-forge").join("hockey-control.sock"))
    }

    fn validate_directory(directory: &Path) -> Result<(), String> {
        let metadata = fs::symlink_metadata(directory).map_err(|_| UNAVAILABLE)?;
        if !metadata.is_dir() {
            return Err(INSECURE.into());
        }
        validate_private(&metadata, 0o700)
    }

    pub fn validate_socket_path(socket: &Path) -> Result<(), String> {
        if socket != socket_path()? {
            return Err(INSECURE.into());
        }
        validate_directory(socket.parent().ok_or(INSECURE)?)?;
        let metadata = fs::symlink_metadata(socket).map_err(|_| UNAVAILABLE)?;
        if !metadata.file_type().is_socket() {
            return Err(INSECURE.into());
        }
        validate_private(&metadata, 0o600)
    }

    /// One lock for the full listener lifetime. Only the current lock owner may remove
    /// a stale socket left by an earlier app process.
    pub struct RemoteListener {
        listener: UnixListener,
        _lock: File,
        socket: PathBuf,
        inode: u64,
    }

    impl RemoteListener {
        pub fn bind() -> Result<Self, String> {
            let socket = socket_path()?;
            let directory = socket.parent().ok_or(INSECURE)?;
            match DirBuilder::new().mode(0o700).create(directory) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(_) => return Err(UNAVAILABLE.into()),
            }
            validate_directory(directory)?;
            let lock = OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .mode(0o600)
                .custom_flags(libc::O_NOFOLLOW)
                .open(directory.join("hockey-control.lock"))
                .map_err(|_| UNAVAILABLE)?;
            let metadata = lock.metadata().map_err(|_| UNAVAILABLE)?;
            if !metadata.is_file() {
                return Err(INSECURE.into());
            }
            validate_private(&metadata, 0o600)?;
            // SAFETY: flock operates on an open, validated regular file descriptor. Keeping
            // File alive for the listener's lifetime holds the advisory exclusive lock.
            if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
                return Err("The Ubuntu desktop COMC control is already running.".into());
            }
            match fs::symlink_metadata(&socket) {
                Ok(_) => {
                    validate_socket_path(&socket)?;
                    match UnixStream::connect(&socket) {
                        Ok(_) => {
                            return Err("The Ubuntu desktop COMC control is already running.".into())
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::ConnectionRefused => {
                            fs::remove_file(&socket).map_err(|_| UNAVAILABLE)?;
                        }
                        Err(_) => return Err(UNAVAILABLE.into()),
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return Err(UNAVAILABLE.into()),
            }
            // The containing directory restricts access during the short interval before chmod.
            let listener = UnixListener::bind(&socket).map_err(|_| UNAVAILABLE)?;
            fs::set_permissions(&socket, fs::Permissions::from_mode(0o600))
                .map_err(|_| UNAVAILABLE)?;
            validate_socket_path(&socket)?;
            let inode = fs::symlink_metadata(&socket)
                .map_err(|_| UNAVAILABLE)?
                .ino();
            Ok(Self {
                listener,
                _lock: lock,
                socket,
                inode,
            })
        }

        pub fn accept(&self) -> std::io::Result<UnixStream> {
            let (stream, _) = self.listener.accept()?;
            set_timeouts(&stream)?;
            Ok(stream)
        }
    }

    impl Drop for RemoteListener {
        fn drop(&mut self) {
            if validate_socket_path(&self.socket).is_ok()
                && fs::symlink_metadata(&self.socket)
                    .is_ok_and(|metadata| metadata.ino() == self.inode)
            {
                let _ = fs::remove_file(&self.socket);
            }
        }
    }

    fn set_timeouts(stream: &UnixStream) -> std::io::Result<()> {
        stream.set_read_timeout(Some(TIMEOUT))?;
        stream.set_write_timeout(Some(TIMEOUT))
    }

    pub fn connect() -> Result<UnixStream, String> {
        let socket = socket_path()?;
        validate_socket_path(&socket)?;
        let stream = UnixStream::connect(&socket).map_err(|_| UNAVAILABLE)?;
        set_timeouts(&stream).map_err(|_| UNAVAILABLE)?;
        Ok(stream)
    }

    /// One JSON object per stream, terminated by a newline. Reject oversized and partial frames.
    pub fn read_frame<T: DeserializeOwned>(
        stream: &mut UnixStream,
        limit: usize,
    ) -> Result<T, String> {
        let mut bytes = Vec::new();
        let read = BufReader::new(stream)
            .take(limit as u64 + 1)
            .read_until(b'\n', &mut bytes)
            .map_err(|_| "The local COMC control response or request could not be read.")?;
        if read == 0 || bytes.len() > limit || bytes.last() != Some(&b'\n') {
            return Err("Invalid or oversized local COMC control message.".into());
        }
        serde_json::from_slice(&bytes).map_err(|_| "Invalid local COMC control message.".into())
    }

    pub fn write_frame<T: Serialize>(
        stream: &mut UnixStream,
        value: &T,
        limit: usize,
    ) -> Result<(), String> {
        let bytes = serde_json::to_vec(value)
            .map_err(|_| "Could not serialize the local COMC control message.")?;
        if bytes.len() >= limit {
            return Err("The local COMC control message is too large.".into());
        }
        stream
            .write_all(&bytes)
            .and_then(|()| stream.write_all(b"\n"))
            .map_err(|_| "The local COMC control message could not be sent.".into())
    }

    pub fn send_request(request: &RemoteSyncRequest) -> Result<RemoteSyncResponse, String> {
        let mut stream = connect()?;
        write_frame(&mut stream, request, MAX_REQUEST_BYTES)?;
        read_frame(&mut stream, MAX_RESPONSE_BYTES)
    }
}

#[cfg(target_os = "linux")]
pub use local::{
    connect, read_frame, send_request, socket_path, validate_socket_path, write_frame,
    RemoteListener,
};
