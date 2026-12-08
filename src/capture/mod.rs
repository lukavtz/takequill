use std::time::Duration;

#[derive(Debug, Clone)]
pub enum Source {
    Window(String),
    Screen(Option<u32>),
}

#[derive(Debug, Clone)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// Owned, row-major, straight-alpha RGBA8 pixels.
    pub rgba: Vec<u8>,
}

pub trait FrameStream {
    fn next_frame(&mut self, timeout: Duration) -> Result<Option<Frame>, CaptureError>;
}

#[derive(Debug)]
pub enum CaptureError {
    Closed,
    Resized,
    Permission(String),
    Unavailable(String),
    Failed(String),
}

impl std::fmt::Display for CaptureError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Closed => formatter.write_str("capture source closed"),
            Self::Resized => formatter.write_str("capture source resized"),
            Self::Permission(message) | Self::Unavailable(message) | Self::Failed(message) => {
                formatter.write_str(message)
            }
        }
    }
}

impl std::error::Error for CaptureError {}

#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
mod linux;

#[cfg(target_os = "macos")]
mod macos;

#[cfg(windows)]
pub use windows::{check, open};

#[cfg(target_os = "linux")]
pub use linux::{check, open};

#[cfg(target_os = "macos")]
pub use macos::{check, open};

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn check() -> Result<(), CaptureError> {
    Err(CaptureError::Unavailable(
        "no capture backend is available for this platform yet".to_owned(),
    ))
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn open(_source: &Source) -> Result<Box<dyn FrameStream>, CaptureError> {
    Err(CaptureError::Unavailable(
        "no capture backend is available for this platform yet".to_owned(),
    ))
}
