//! The control of the background service.
//!
//! The service is a program of this machine, so it is called directly
//! instead of over the network. The calls touch the system, so they are
//! made on a thread of their own.

use lumina_core::models::{AppAutostartStatus, ServiceStatus};
use lumina_core::service;

/// What the service is doing right now.
pub fn status() -> ServiceStatus {
    service::service_status()
}

/// Starts the service.
pub fn start() -> Result<ServiceStatus, String> {
    service::start_service()?;
    Ok(service::service_status())
}

/// Stops the service.
pub fn stop() -> Result<ServiceStatus, String> {
    service::stop_service()?;
    Ok(service::service_status())
}

/// Restarts the service.
pub fn restart() -> Result<ServiceStatus, String> {
    service::restart_service()?;
    Ok(service::service_status())
}

/// Turns the service on at boot, or off.
pub fn set_boot_enabled(enabled: bool) -> Result<ServiceStatus, String> {
    if enabled {
        service::enable_on_boot()?;
    } else {
        service::disable_on_boot()?;
    }
    Ok(service::service_status())
}

/// Whether the client itself starts at boot.
pub fn autostart_status() -> AppAutostartStatus {
    service::app_autostart_status()
}

/// Turns the client on at boot, or off.
pub fn set_autostart_enabled(enabled: bool) -> Result<AppAutostartStatus, String> {
    if enabled {
        service::enable_app_autostart()?;
    } else {
        service::disable_app_autostart()?;
    }
    Ok(service::app_autostart_status())
}
