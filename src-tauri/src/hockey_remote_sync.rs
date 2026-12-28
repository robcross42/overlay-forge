//! The browser service sends only typed control requests over a private Unix socket.
//! The desktop keeps the pinned owner session, COMC profile and worker authoritative.
use crate::{
    hockey_sync_job::{self, JobAction},
    hockey_watch,
    profiles::ProfileService,
    AppState,
};
use hockey_comc_inventory::remote_sync::{
    read_frame, write_frame, RemoteListener, RemoteSyncAction, RemoteSyncRequest,
    RemoteSyncResponse, MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES,
};
use tauri::{AppHandle, Manager};

pub(crate) fn initialize(app: &AppHandle) {
    let listener = match RemoteListener::bind() {
        Ok(listener) => listener,
        Err(message) => {
            eprintln!("COMC browser control unavailable: {message}");
            return;
        }
    };
    let app = app.clone();
    if std::thread::Builder::new()
        .name("comc-browser-control".into())
        .spawn(move || {
            loop {
                let mut stream = match listener.accept() {
                    Ok(stream) => stream,
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => {
                        eprintln!("COMC browser control listener stopped.");
                        break;
                    }
                };
                // Each connection carries one request. The shared frame decoder enforces
                // message limits and timeouts before any desktop action can be dispatched.
                let request: Result<RemoteSyncRequest, String> =
                    read_frame(&mut stream, MAX_REQUEST_BYTES);
                let response = RemoteSyncResponse::from_result(
                    request.and_then(|request| dispatch(&app, request)),
                );
                let _ = write_frame(&mut stream, &response, MAX_RESPONSE_BYTES);
            }
        })
        .is_err()
    {
        eprintln!("COMC browser control listener could not start.");
    }
}

fn dispatch(app: &AppHandle, request: RemoteSyncRequest) -> Result<serde_json::Value, String> {
    let state = app.state::<AppState>();
    let session = ProfileService::remote_admin_session(&state, &request.owner_email)?;
    let result = match request.action {
        RemoteSyncAction::ConnectionStatus => {
            serde_json::to_value(hockey_watch::remote_connection_status(app, &session)?)
        }
        RemoteSyncAction::Connect { reset_session } => {
            serde_json::to_value(hockey_watch::connect_remote(app, session, reset_session.unwrap_or(false))?)
        }
        RemoteSyncAction::PhysicalPricesStart => {
            serde_json::to_value(crate::hockey_physical::start(app, session)?)
        }
        RemoteSyncAction::PhysicalPricesStatus => {
            serde_json::to_value(crate::hockey_physical::status(app)?)
        }
        RemoteSyncAction::Status => serde_json::to_value(hockey_sync_job::run_command(
            app,
            session,
            JobAction::Status,
        )?),
        RemoteSyncAction::Start {
            sales_scope,
            selection,
            options,
        } => serde_json::to_value(hockey_sync_job::run_command(
            app,
            session,
            JobAction::Start(
                sales_scope.unwrap_or_default(),
                selection,
                options.unwrap_or_default(),
            ),
        )?),
        #[cfg(debug_assertions)]
        RemoteSyncAction::ProbeRecentSales { source_url, fetch } => {
            return crate::hockey_sales_trial::probe(app, &session, &source_url, fetch);
        }
        RemoteSyncAction::Stop => {
            serde_json::to_value(hockey_sync_job::run_command(app, session, JobAction::Stop)?)
        }
        RemoteSyncAction::End => {
            serde_json::to_value(hockey_sync_job::run_command(app, session, JobAction::End)?)
        }
    };
    result.map_err(|_| "Could not prepare COMC browser control status.".into())
}
