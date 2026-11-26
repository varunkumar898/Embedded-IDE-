use thiserror::Error;

#[derive(Debug, Error)]
pub enum WinUsbError {
    #[error("Device not found with VID: 0x{0:04X}, PID: 0x{1:04X}")]
    NotFound(u16, u16),

    #[error("Failed to open Windows device handle '{path}': {os_error}")]
    DeviceOpenFailed { path: String, os_error: String },

    #[error("Device '{path}' is not bound to WinUSB. {help_message}")]
    DriverNotBound { path: String, help_message: String },

    #[error("WinUSB initialize failed for '{path}': {os_error}")]
    InitializeFailed { path: String, os_error: String },

    #[error("Failed to query pipe or interface info: {0}")]
    QueryInterfaceFailed(String),

    #[error("Bulk write to pipe 0x{pipe_id:02X} failed: {os_error}")]
    WriteFailed { pipe_id: u8, os_error: String },

    #[error("Bulk read from pipe 0x{pipe_id:02X} failed: {os_error}")]
    ReadFailed { pipe_id: u8, os_error: String },

    #[error("Operation timed out after {timeout_ms} ms on pipe 0x{pipe_id:02X}")]
    Timeout { pipe_id: u8, timeout_ms: u32 },

    #[error("SetupAPI error: {0}")]
    SetupApiError(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}
