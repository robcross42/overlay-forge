use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    sync::OnceLock,
    time::Duration,
};
use windows_service::{
    define_windows_service,
    service::{
        ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState, ServiceStatus,
        ServiceType,
    },
    service_control_handler::{self, ServiceControlHandlerResult, ServiceStatusHandle},
    service_dispatcher,
};

const NAME: &str = "OverlayForgeBrowser";
const WAIT_HINT: Duration = Duration::from_secs(30);
static CONFIG_PATH: OnceLock<PathBuf> = OnceLock::new();

define_windows_service!(service_main, run_service);

pub(crate) fn dispatch(mut args: impl Iterator<Item = OsString>) -> Result<(), String> {
    let usage = "Usage: overlay-forge-server --windows-service --config ABSOLUTE_PATH";
    if args.next().as_deref() != Some(std::ffi::OsStr::new("--config")) {
        return Err(usage.into());
    }
    let path = PathBuf::from(args.next().ok_or(usage)?);
    if !path.is_absolute() || args.next().is_some() {
        return Err(usage.into());
    }
    CONFIG_PATH
        .set(path)
        .map_err(|_| "Windows service configuration is already set.")?;
    service_dispatcher::start(NAME, service_main)
        .map_err(|error| format!("Could not connect to Windows Service Control Manager: {error}"))
}

fn run_service(_args: Vec<OsString>) {
    if let Err(error) = run_registered_service() {
        eprintln!("{error}");
    }
}

fn run_registered_service() -> Result<(), String> {
    let path = CONFIG_PATH
        .get()
        .ok_or("Missing Windows service configuration.")?;
    let (stop, shutdown) = tokio::sync::oneshot::channel();
    let mut stop = Some(stop);
    let status = service_control_handler::register(NAME, move |control| match control {
        ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
        ServiceControl::Stop | ServiceControl::Shutdown => {
            if let Some(stop) = stop.take() {
                let _ = stop.send(());
            }
            ServiceControlHandlerResult::NoError
        }
        _ => ServiceControlHandlerResult::NotImplemented,
    })
    .map_err(|error| error.to_string())?;

    let result = serve_as_service(path, status, shutdown);
    report_status(
        status,
        ServiceState::Stopped,
        if result.is_ok() {
            ServiceExitCode::Win32(0)
        } else {
            ServiceExitCode::ServiceSpecific(1)
        },
    )?;
    result
}

fn serve_as_service(
    path: &Path,
    status: ServiceStatusHandle,
    shutdown: tokio::sync::oneshot::Receiver<()>,
) -> Result<(), String> {
    report_status(
        status,
        ServiceState::StartPending,
        ServiceExitCode::Win32(0),
    )?;
    let (config, repository) = crate::open_config(path)?;
    crate::serve(
        config,
        repository,
        || report_status(status, ServiceState::Running, ServiceExitCode::Win32(0)),
        async move {
            let _ = shutdown.await;
            let _ = report_status(status, ServiceState::StopPending, ServiceExitCode::Win32(0));
        },
    )
}

fn report_status(
    handle: ServiceStatusHandle,
    state: ServiceState,
    exit_code: ServiceExitCode,
) -> Result<(), String> {
    let pending = matches!(
        state,
        ServiceState::StartPending | ServiceState::StopPending
    );
    handle
        .set_service_status(ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: state,
            controls_accepted: if state == ServiceState::Running {
                ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN
            } else {
                ServiceControlAccept::empty()
            },
            exit_code,
            checkpoint: u32::from(pending),
            wait_hint: if pending { WAIT_HINT } else { Duration::ZERO },
            process_id: None,
        })
        .map_err(|error| format!("Could not report Windows service status: {error}"))
}
