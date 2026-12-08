//! ScreenCaptureKit backend for macOS 15 and later.
//!
//! The stream requests only screen frames. A bounded handoff keeps the
//! callback side from retaining an unbounded history while the caller works.

use std::{
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError},
    },
    time::{Duration, Instant},
};

use screencapturekit::{
    cm::{CMSampleBuffer, CMSampleBufferExt, CMSampleBufferSCExt, SCFrameStatus},
    cv::CVPixelBufferLockFlags,
    error::{SCError, SCStreamErrorCode},
    prelude::{
        ErrorHandler, PixelFormat, SCContentFilter, SCShareableContent, SCStream,
        SCStreamConfiguration, SCStreamOutputType,
    },
    shareable_content::{SCDisplay, SCWindow},
};

use crate::capture::{CaptureError, Frame, FrameStream, Source};

const MAX_PIXELS: u64 = 16_777_216;
const FRAME_CHANNEL_CAPACITY: usize = 1;
const STREAM_QUEUE_DEPTH: u32 = 3;
const SOURCE_POLL_INTERVAL: Duration = Duration::from_secs(1);

pub fn check() -> Result<(), CaptureError> {
    let content = SCShareableContent::get().map_err(capture_error)?;
    if content.displays().is_empty() {
        return Err(CaptureError::Unavailable(
            "ScreenCaptureKit found no available displays".to_owned(),
        ));
    }
    Ok(())
}

pub fn open(source: &Source) -> Result<Box<dyn FrameStream>, CaptureError> {
    let content = SCShareableContent::get().map_err(capture_error)?;
    let displays = ordered_displays(content.displays());
    if displays.is_empty() {
        return Err(CaptureError::Unavailable(
            "ScreenCaptureKit found no available displays".to_owned(),
        ));
    }

    let (filter, tracked_source, width, height) = match source {
        Source::Window(value) => {
            let window = resolve_window(value, content.windows())?;
            let (width, height) = window_pixel_size(&window, &displays)?;
            let filter = SCContentFilter::create()
                .with_window(&window)
                .build()
                .map_err(capture_error)?;
            (
                filter,
                TrackedSource::Window {
                    window_id: window.window_id(),
                    width,
                    height,
                },
                width,
                height,
            )
        }
        Source::Screen(index) => {
            let display = resolve_display(&displays, *index)?;
            let width = display.width();
            let height = display.height();
            validate_dimensions(width, height)?;
            let filter = SCContentFilter::create()
                .with_display(display)
                .with_excluding_windows(&[])
                .build()
                .map_err(capture_error)?;
            (
                filter,
                TrackedSource::Display {
                    display_id: display.display_id(),
                    width,
                    height,
                },
                width,
                height,
            )
        }
    };

    validate_dimensions(width, height)?;
    let config = SCStreamConfiguration::new()
        .with_width(width)
        .with_height(height)
        .with_pixel_format(PixelFormat::BGRA)
        .with_shows_cursor(false)
        .with_captures_audio(false)
        .with_queue_depth(STREAM_QUEUE_DEPTH);

    let (sender, receiver) = mpsc::sync_channel(FRAME_CHANNEL_CAPACITY);
    let failure = Arc::new(Mutex::new(None));
    let callback_failure = Arc::clone(&failure);
    let output_sender = sender.clone();
    let delegate_sender = sender;
    let delegate_failure = Arc::clone(&failure);
    let delegate = ErrorHandler::new(move |error: SCError| {
        publish_failure(
            &delegate_sender,
            &delegate_failure,
            failure_from_stream_error(error),
        );
    });

    let mut stream =
        SCStream::new_with_delegate(&filter, &config, delegate).map_err(capture_error)?;
    stream
        .add_output_handler(
            move |sample: CMSampleBuffer, output_type: SCStreamOutputType| {
                if output_type != SCStreamOutputType::Screen {
                    return;
                }
                match sample_to_frame(sample, width, height) {
                    Ok(Some(frame)) => match output_sender.try_send(StreamEvent::Frame(frame)) {
                        Ok(()) | Err(TrySendError::Full(_)) => {}
                        Err(TrySendError::Disconnected(_)) => {}
                    },
                    Ok(None) => {}
                    Err(error) => publish_failure(
                        &output_sender,
                        &callback_failure,
                        failure_from_capture_error(error),
                    ),
                }
            },
            SCStreamOutputType::Screen,
        )
        .map_err(capture_error)?;
    stream.start_capture().map_err(capture_error)?;

    Ok(Box::new(MacStream {
        stream,
        receiver,
        failure,
        source: tracked_source,
        next_source_check: Instant::now() + SOURCE_POLL_INTERVAL,
        stopped: false,
    }))
}

struct MacStream {
    stream: SCStream,
    receiver: Receiver<StreamEvent>,
    failure: Arc<Mutex<Option<Failure>>>,
    source: TrackedSource,
    next_source_check: Instant,
    stopped: bool,
}

impl FrameStream for MacStream {
    fn next_frame(&mut self, timeout: Duration) -> Result<Option<Frame>, CaptureError> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(failure) = take_failure(&self.failure) {
                self.stopped = true;
                return Err(failure.into_capture_error());
            }
            if self.stopped {
                return Err(CaptureError::Closed);
            }

            let now = Instant::now();
            if now >= self.next_source_check {
                if let Err(error) = self.check_source() {
                    self.stopped = true;
                    return Err(error);
                }
                self.next_source_check = Instant::now() + SOURCE_POLL_INTERVAL;
                continue;
            }
            if now >= deadline {
                return Ok(None);
            }

            let wait = deadline
                .saturating_duration_since(now)
                .min(self.next_source_check.saturating_duration_since(now));
            match self.receiver.recv_timeout(wait) {
                Ok(StreamEvent::Frame(frame)) => return Ok(Some(frame)),
                Ok(StreamEvent::Failure(failure)) => {
                    self.stopped = true;
                    return Err(failure.into_capture_error());
                }
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return Err(CaptureError::Closed),
            }
        }
    }
}

impl MacStream {
    fn check_source(&self) -> Result<(), CaptureError> {
        let content = SCShareableContent::get().map_err(capture_error)?;
        match self.source {
            TrackedSource::Window {
                window_id,
                width,
                height,
            } => {
                let windows = content.windows();
                let Some(window) = windows
                    .iter()
                    .find(|window| window.window_id() == window_id && window.is_on_screen())
                else {
                    return Err(CaptureError::Closed);
                };
                let displays = ordered_displays(content.displays());
                let (current_width, current_height) = window_pixel_size(window, &displays)?;
                if current_width != width || current_height != height {
                    return Err(CaptureError::Resized);
                }
            }
            TrackedSource::Display {
                display_id,
                width,
                height,
            } => {
                let Some(display) = content
                    .displays()
                    .into_iter()
                    .find(|display| display.display_id() == display_id)
                else {
                    return Err(CaptureError::Closed);
                };
                if display.width() != width || display.height() != height {
                    return Err(CaptureError::Resized);
                }
            }
        }
        Ok(())
    }
}

impl Drop for MacStream {
    fn drop(&mut self) {
        let _ = self.stream.stop_capture();
    }
}

#[derive(Clone, Copy)]
enum TrackedSource {
    Window {
        window_id: u32,
        width: u32,
        height: u32,
    },
    Display {
        display_id: u32,
        width: u32,
        height: u32,
    },
}

enum StreamEvent {
    Frame(Frame),
    Failure(Failure),
}

#[derive(Clone)]
enum Failure {
    Closed,
    Resized,
    Permission(String),
    Failed(String),
}

impl Failure {
    fn into_capture_error(self) -> CaptureError {
        match self {
            Self::Closed => CaptureError::Closed,
            Self::Resized => CaptureError::Resized,
            Self::Permission(message) => CaptureError::Permission(message),
            Self::Failed(message) => CaptureError::Failed(message),
        }
    }
}

fn publish_failure(
    sender: &SyncSender<StreamEvent>,
    state: &Mutex<Option<Failure>>,
    failure: Failure,
) {
    let Ok(mut stored) = state.lock() else {
        return;
    };
    if stored.is_some() {
        return;
    }
    *stored = Some(failure.clone());
    let _ = sender.try_send(StreamEvent::Failure(failure));
}

fn take_failure(state: &Mutex<Option<Failure>>) -> Option<Failure> {
    state.lock().ok().and_then(|mut stored| stored.take())
}

fn failure_from_stream_error(error: SCError) -> Failure {
    match error {
        SCError::PermissionDenied(message) => Failure::Permission(format!(
            "Screen Recording permission was denied or revoked: {message}"
        )),
        SCError::SCStreamError { code, message } => match code {
            SCStreamErrorCode::UserDeclined | SCStreamErrorCode::MissingEntitlements => {
                Failure::Permission(format!("Screen Recording permission is required: {code}"))
            }
            SCStreamErrorCode::SystemStoppedStream
            | SCStreamErrorCode::FailedApplicationConnectionInvalid
            | SCStreamErrorCode::FailedApplicationConnectionInterrupted => Failure::Closed,
            _ => Failure::Failed(message.unwrap_or_else(|| code.to_string())),
        },
        other => Failure::Failed(other.to_string()),
    }
}

fn failure_from_capture_error(error: CaptureError) -> Failure {
    match error {
        CaptureError::Closed => Failure::Closed,
        CaptureError::Resized => Failure::Resized,
        CaptureError::Permission(message) => Failure::Permission(message),
        CaptureError::Unavailable(message) | CaptureError::Failed(message) => {
            Failure::Failed(message)
        }
    }
}

fn resolve_window(value: &str, windows: Vec<SCWindow>) -> Result<SCWindow, CaptureError> {
    if let Ok(window_id) = value.trim().parse::<u32>() {
        if window_id == 0 {
            return Err(CaptureError::Unavailable(
                "Window ID must be nonzero".to_owned(),
            ));
        }
        return windows
            .into_iter()
            .find(|window| window.window_id() == window_id && window.is_on_screen())
            .ok_or_else(|| {
                CaptureError::Unavailable(format!("No on-screen window has ID {window_id}"))
            });
    }

    let matches: Vec<_> = windows
        .into_iter()
        .filter(|window| window.is_on_screen() && window.title().as_deref() == Some(value))
        .collect();
    match matches.len() {
        1 => Ok(matches.into_iter().next().expect("one matching window")),
        0 => Err(CaptureError::Unavailable(format!(
            "No on-screen window title matches `{value}` exactly"
        ))),
        _ => Err(CaptureError::Unavailable(format!(
            "Several on-screen windows match `{value}`; select one by numeric window ID"
        ))),
    }
}

fn ordered_displays(mut displays: Vec<SCDisplay>) -> Vec<SCDisplay> {
    displays.sort_by(|left, right| {
        let left_frame = left.frame();
        let right_frame = right.frame();
        left_frame
            .origin
            .y
            .total_cmp(&right_frame.origin.y)
            .then_with(|| left_frame.origin.x.total_cmp(&right_frame.origin.x))
            .then_with(|| left.display_id().cmp(&right.display_id()))
    });
    displays
}

fn resolve_display(displays: &[SCDisplay], index: Option<u32>) -> Result<&SCDisplay, CaptureError> {
    match index {
        Some(0) => Err(CaptureError::Unavailable(
            "Display index is 1-based; choose a display from 1 through the available count"
                .to_owned(),
        )),
        Some(index) => displays
            .get(index as usize - 1)
            .ok_or_else(|| {
                CaptureError::Unavailable(format!(
                    "Display index {index} is outside 1..={}",
                    displays.len()
                ))
            }),
        None => displays
            .iter()
            .find(|display| {
                let origin = display.frame().origin;
                origin.x.abs() < f64::EPSILON && origin.y.abs() < f64::EPSILON
            })
            .ok_or_else(|| {
                CaptureError::Unavailable(
                    "Could not identify the primary display at desktop origin (0, 0); choose a display index"
                        .to_owned(),
                )
            }),
    }
}

fn window_pixel_size(
    window: &SCWindow,
    displays: &[SCDisplay],
) -> Result<(u32, u32), CaptureError> {
    let frame = window.frame();
    let center_x = frame.origin.x + frame.size.width / 2.0;
    let center_y = frame.origin.y + frame.size.height / 2.0;
    let display = displays
        .iter()
        .find(|display| {
            let frame = display.frame();
            center_x >= frame.origin.x
                && center_x < frame.origin.x + frame.size.width
                && center_y >= frame.origin.y
                && center_y < frame.origin.y + frame.size.height
        })
        .ok_or_else(|| {
            CaptureError::Unavailable(
                "The selected window is not on an available display".to_owned(),
            )
        })?;
    let display_frame = display.frame();
    let scale_x = f64::from(display.width()) / display_frame.size.width;
    let scale_y = f64::from(display.height()) / display_frame.size.height;
    let width = scaled_dimension(frame.size.width, scale_x)?;
    let height = scaled_dimension(frame.size.height, scale_y)?;
    validate_dimensions(width, height)?;
    Ok((width, height))
}

fn scaled_dimension(points: f64, scale: f64) -> Result<u32, CaptureError> {
    let pixels = (points * scale).round();
    if !pixels.is_finite() || pixels < 1.0 || pixels > f64::from(u32::MAX) {
        return Err(CaptureError::Unavailable(
            "The selected capture source has invalid dimensions".to_owned(),
        ));
    }
    Ok(pixels as u32)
}

fn validate_dimensions(width: u32, height: u32) -> Result<(), CaptureError> {
    if width == 0 || height == 0 {
        return Err(CaptureError::Unavailable(
            "The selected capture source has no drawable area".to_owned(),
        ));
    }
    if u64::from(width).saturating_mul(u64::from(height)) > MAX_PIXELS {
        return Err(CaptureError::Unavailable(format!(
            "Capture source exceeds the {MAX_PIXELS} pixel memory limit"
        )));
    }
    Ok(())
}

fn sample_to_frame(
    sample: CMSampleBuffer,
    expected_width: u32,
    expected_height: u32,
) -> Result<Option<Frame>, CaptureError> {
    match sample.frame_status() {
        Some(SCFrameStatus::Stopped) => return Err(CaptureError::Closed),
        Some(SCFrameStatus::Idle | SCFrameStatus::Suspended) => return Ok(None),
        _ => {}
    }
    let Some(pixel_buffer) = sample.pixel_buffer() else {
        return Ok(None);
    };
    let guard = pixel_buffer
        .lock(CVPixelBufferLockFlags::READ_ONLY)
        .map_err(|error| {
            CaptureError::Failed(format!("Could not lock captured pixels: {error}"))
        })?;
    let width = u32::try_from(guard.width())
        .map_err(|_| CaptureError::Failed("Captured frame width is too large".to_owned()))?;
    let height = u32::try_from(guard.height())
        .map_err(|_| CaptureError::Failed("Captured frame height is too large".to_owned()))?;
    if width != expected_width || height != expected_height {
        return Err(CaptureError::Resized);
    }
    validate_dimensions(width, height)?;
    let bytes_per_row = guard.bytes_per_row();
    let pixels = unsafe { guard.as_slice() }.ok_or_else(|| {
        CaptureError::Failed("ScreenCaptureKit returned an unreadable pixel buffer".to_owned())
    })?;
    let rgba = bgra_to_rgba(pixels, width, height, bytes_per_row)?;
    Ok(Some(Frame {
        width,
        height,
        rgba,
    }))
}

fn bgra_to_rgba(
    pixels: &[u8],
    width: u32,
    height: u32,
    bytes_per_row: usize,
) -> Result<Vec<u8>, CaptureError> {
    validate_dimensions(width, height)?;
    let row_bytes = (width as usize)
        .checked_mul(4)
        .ok_or_else(|| CaptureError::Failed("Captured frame dimensions overflow".to_owned()))?;
    if bytes_per_row < row_bytes {
        return Err(CaptureError::Failed(
            "ScreenCaptureKit returned an invalid pixel row stride".to_owned(),
        ));
    }
    let required = bytes_per_row
        .checked_mul(height as usize)
        .ok_or_else(|| CaptureError::Failed("Captured frame dimensions overflow".to_owned()))?;
    if pixels.len() < required {
        return Err(CaptureError::Failed(
            "ScreenCaptureKit returned a truncated pixel buffer".to_owned(),
        ));
    }

    let output_len = row_bytes
        .checked_mul(height as usize)
        .ok_or_else(|| CaptureError::Failed("Captured frame dimensions overflow".to_owned()))?;
    let mut rgba = Vec::new();
    rgba.try_reserve_exact(output_len).map_err(|error| {
        CaptureError::Failed(format!("Could not allocate captured frame: {error}"))
    })?;
    rgba.resize(output_len, 0);

    for y in 0..height as usize {
        let source = &pixels[y * bytes_per_row..y * bytes_per_row + row_bytes];
        let destination = &mut rgba[y * row_bytes..(y + 1) * row_bytes];
        for (src, dst) in source.chunks_exact(4).zip(destination.chunks_exact_mut(4)) {
            let alpha = u16::from(src[3]);
            if alpha == 0 {
                dst.copy_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            dst[0] = unpremultiply(src[2], alpha);
            dst[1] = unpremultiply(src[1], alpha);
            dst[2] = unpremultiply(src[0], alpha);
            dst[3] = src[3];
        }
    }
    Ok(rgba)
}

fn unpremultiply(channel: u8, alpha: u16) -> u8 {
    if alpha == 0 {
        return 0;
    }
    ((u16::from(channel) * 255 + alpha / 2) / alpha).min(255) as u8
}

fn capture_error(error: SCError) -> CaptureError {
    match error {
        SCError::PermissionDenied(message) => CaptureError::Permission(format!(
            "Screen Recording permission is required or was revoked: {message}"
        )),
        SCError::SCStreamError { code, message } => match code {
            SCStreamErrorCode::UserDeclined | SCStreamErrorCode::MissingEntitlements => {
                CaptureError::Permission(format!("Screen Recording permission is required: {code}"))
            }
            _ => CaptureError::Unavailable(message.unwrap_or_else(|| code.to_string())),
        },
        SCError::NoShareableContent(message) => CaptureError::Permission(format!(
            "Could not list shareable screen content; grant Screen Recording permission in System Settings: {message}"
        )),
        other => CaptureError::Unavailable(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::{bgra_to_rgba, resolve_display, unpremultiply};
    use crate::capture::CaptureError;

    #[test]
    fn bgra_conversion_skips_padding_and_returns_straight_alpha_rgba() {
        let bgra = [
            16, 32, 64, 128, // premultiplied pixel
            0, 0, 0, 0, // fully transparent pixel
            99, 99, 99, 99, // row padding
        ];
        assert_eq!(
            bgra_to_rgba(&bgra, 2, 1, 12).unwrap(),
            [128, 64, 32, 128, 0, 0, 0, 0]
        );
    }

    #[test]
    fn bgra_conversion_rejects_short_rows_and_truncated_buffers() {
        assert!(matches!(
            bgra_to_rgba(&[0; 8], 2, 1, 7),
            Err(CaptureError::Failed(_))
        ));
        assert!(matches!(
            bgra_to_rgba(&[0; 7], 2, 1, 8),
            Err(CaptureError::Failed(_))
        ));
    }

    #[test]
    fn unpremultiply_clamps_rounding_and_transparency() {
        assert_eq!(unpremultiply(0, 0), 0);
        assert_eq!(unpremultiply(255, 1), 255);
        assert_eq!(unpremultiply(64, 128), 128);
    }

    #[test]
    fn display_selection_is_one_based_and_never_uses_an_arbitrary_fallback() {
        assert!(matches!(
            resolve_display(&[], Some(1)),
            Err(CaptureError::Unavailable(_))
        ));
        assert!(matches!(
            resolve_display(&[], Some(0)),
            Err(CaptureError::Unavailable(_))
        ));
        assert!(matches!(
            resolve_display(&[], None),
            Err(CaptureError::Unavailable(_))
        ));
    }
}
