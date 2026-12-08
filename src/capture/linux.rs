//! XDG ScreenCast portal and PipeWire capture backend.

use std::{
    collections::TryReserveError,
    os::fd::OwnedFd,
    sync::{
        Arc, Mutex, Once,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError},
    },
    time::{Duration, Instant},
};

use ashpd::{
    Error as PortalError,
    desktop::{
        PersistMode,
        screencast::{CursorMode, Screencast, SourceType},
    },
};
use pipewire as pw;
use pw::{properties::properties, spa};
use tokio::runtime::{Builder, Runtime};

use super::{CaptureError, Frame, FrameStream, Source};

const MAX_PIXELS: u64 = 16_777_216;
const FRAME_QUEUE_CAPACITY: usize = 2;
const ITERATION_SLICE: Duration = Duration::from_millis(20);
static PIPEWIRE_INIT: Once = Once::new();

#[derive(Clone, Debug)]
enum Fault {
    Resized,
    Failed(String),
    Closed,
}

struct CallbackData {
    format: spa::param::video::VideoInfoRaw,
    size: Option<(u32, u32)>,
    sender: SyncSender<Frame>,
    fault: Arc<Mutex<Option<Fault>>>,
    has_connected: Arc<AtomicBool>,
}

struct PortalSession {
    // Drop the session before its proxy.
    _session: ashpd::desktop::Session<'static, Screencast<'static>>,
    _proxy: Screencast<'static>,
}

pub fn check() -> Result<(), CaptureError> {
    let runtime = runtime()?;
    runtime
        .block_on(Screencast::new())
        .map(|_| ())
        .map_err(portal_unavailable)
}

pub fn open(source: &Source) -> Result<Box<dyn FrameStream>, CaptureError> {
    let source_type = match source {
        Source::Window(selector) if selector == "picker" => SourceType::Window,
        Source::Window(_) => {
            return Err(CaptureError::Unavailable(
                "Wayland window capture uses the desktop picker; pass window selector `picker`"
                    .into(),
            ));
        }
        Source::Screen(None) => SourceType::Monitor,
        Source::Screen(Some(_)) => {
            return Err(CaptureError::Unavailable(
                "Wayland monitor indices are not stable; pass an unindexed screen request to open the desktop picker".into(),
            ));
        }
    };

    let runtime = runtime()?;
    let (portal, node_id, remote) = runtime
        .block_on(open_portal(source_type))
        .map_err(portal_capture_error)?;

    PIPEWIRE_INIT.call_once(pw::init);
    let mainloop = pw::main_loop::MainLoopRc::new(None).map_err(|error| {
        CaptureError::Unavailable(format!("PipeWire main loop failed: {error}"))
    })?;
    let context = pw::context::ContextRc::new(&mainloop, None)
        .map_err(|error| CaptureError::Unavailable(format!("PipeWire context failed: {error}")))?;
    let core = context.connect_fd_rc(remote, None).map_err(|error| {
        CaptureError::Unavailable(format!(
            "Could not connect to portal PipeWire remote: {error}"
        ))
    })?;

    let (sender, receiver) = mpsc::sync_channel(FRAME_QUEUE_CAPACITY);
    let fault = Arc::new(Mutex::new(None));
    let has_connected = Arc::new(AtomicBool::new(false));
    let stream = pw::stream::StreamRc::new(
        core,
        "takequill-screen-capture",
        properties! {
            *pw::keys::MEDIA_TYPE => "Video",
            *pw::keys::MEDIA_CATEGORY => "Capture",
            *pw::keys::MEDIA_ROLE => "Screen",
        },
    )
    .map_err(|error| {
        CaptureError::Unavailable(format!("Could not create PipeWire stream: {error}"))
    })?;

    let callback_data = CallbackData {
        format: Default::default(),
        size: None,
        sender,
        fault: Arc::clone(&fault),
        has_connected: Arc::clone(&has_connected),
    };
    let listener = stream
        .add_local_listener_with_user_data(callback_data)
        .state_changed({
            let fault = Arc::clone(&fault);
            let has_connected = Arc::clone(&has_connected);
            move |_, _, _, state| {
                match state {
                    pw::stream::StreamState::Error(message) => {
                        set_fault(&fault, Fault::Failed(format!("PipeWire capture failed: {message}")));
                    }
                    pw::stream::StreamState::Connecting
                    | pw::stream::StreamState::Paused
                    | pw::stream::StreamState::Streaming => {
                        has_connected.store(true, Ordering::Release);
                    }
                    pw::stream::StreamState::Unconnected
                        if has_connected.load(Ordering::Acquire) =>
                    {
                        set_fault(&fault, Fault::Closed);
                    }
                    _ => {}
                }
            }
        })
        .param_changed(|_, user_data, id, param| {
            if id != spa::param::ParamType::Format.as_raw() {
                return;
            }
            let Some(param) = param else {
                return;
            };
            match spa::param::format_utils::parse_format(param) {
                Ok((spa::param::format::MediaType::Video, spa::param::format::MediaSubtype::Raw)) => {
                    if user_data.format.parse(param).is_err() {
                        set_fault(&user_data.fault, Fault::Failed("PipeWire returned an invalid video format".into()));
                        return;
                    }
                    let size = user_data.format.size();
                    let size = (size.width, size.height);
                    if user_data.size.is_some_and(|previous| previous != size) {
                        set_fault(&user_data.fault, Fault::Resized);
                        return;
                    }
                    if validate_size(size.0, size.1).is_err() {
                        set_fault(&user_data.fault, Fault::Failed("Capture dimensions are invalid or exceed the 16-megapixel limit".into()));
                        return;
                    }
                    match user_data.format.format() {
                        format if format == spa::param::video::VideoFormat::RGBA
                            || format == spa::param::video::VideoFormat::BGRA
                            || format == spa::param::video::VideoFormat::RGBx
                            || format == spa::param::video::VideoFormat::BGRx => user_data.size = Some(size),
                        _ => set_fault(&user_data.fault, Fault::Failed(format!(
                            "PipeWire negotiated unsupported pixel format {:?}", user_data.format.format()
                        ))),
                    }
                }
                _ => set_fault(&user_data.fault, Fault::Failed("PipeWire did not negotiate raw video".into())),
            }
        })
        .process(|stream, user_data| {
            let Some((width, height)) = user_data.size else {
                return;
            };
            let Some(mut buffer) = stream.dequeue_buffer() else {
                return;
            };
            let Some(data) = buffer.datas_mut().first_mut() else {
                set_fault(&user_data.fault, Fault::Failed("PipeWire delivered an empty frame buffer".into()));
                return;
            };
            match copy_frame(data, width, height, user_data.format.format()) {
                Ok(frame) => match user_data.sender.try_send(frame) {
                    Ok(()) => {}
                    Err(TrySendError::Full(_)) => set_fault(
                        &user_data.fault,
                        Fault::Failed("PipeWire frame queue overflowed; recording stopped to avoid silently dropping frames".into()),
                    ),
                    Err(TrySendError::Disconnected(_)) => set_fault(&user_data.fault, Fault::Closed),
                },
                Err(error) => set_fault(&user_data.fault, Fault::Failed(error)),
            }
        })
        .register()
        .map_err(|error| CaptureError::Unavailable(format!("Could not register PipeWire capture callbacks: {error}")))?;

    let params = video_format_params()?;
    let mut params = [spa::pod::Pod::from_bytes(&params).ok_or_else(|| {
        CaptureError::Failed("Could not construct PipeWire video format request".into())
    })?];
    stream
        .connect(
            spa::utils::Direction::Input,
            Some(node_id),
            pw::stream::StreamFlags::AUTOCONNECT | pw::stream::StreamFlags::MAP_BUFFERS,
            &mut params,
        )
        .map_err(|error| {
            CaptureError::Unavailable(format!(
                "Could not connect PipeWire capture stream: {error}"
            ))
        })?;

    Ok(Box::new(LinuxStream {
        _portal: portal,
        _runtime: runtime,
        mainloop,
        stream,
        _listener: listener,
        receiver,
        fault,
        has_connected,
    }))
}

async fn open_portal(
    source_type: SourceType,
) -> Result<(PortalSession, u32, OwnedFd), PortalError> {
    let proxy = Screencast::new().await?;
    let session = proxy.create_session().await?;
    proxy
        .select_sources(
            &session,
            CursorMode::Embedded,
            source_type.into(),
            false,
            None,
            PersistMode::DoNot,
        )
        .await?;

    let selected = proxy
        .start(&session, None)
        .await?
        .response()
        .map_err(PortalError::from)?;
    let stream = selected
        .streams()
        .first()
        .ok_or_else(|| PortalError::from(ashpd::desktop::ResponseError::Other))?;
    let node_id = stream.pipe_wire_node_id();
    let remote = proxy.open_pipe_wire_remote(&session).await?;
    Ok((
        PortalSession {
            _session: session,
            _proxy: proxy,
        },
        node_id,
        remote,
    ))
}

fn runtime() -> Result<Runtime, CaptureError> {
    Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| {
            CaptureError::Unavailable(format!("Could not start portal runtime: {error}"))
        })
}

fn portal_unavailable(error: PortalError) -> CaptureError {
    CaptureError::Unavailable(format!("XDG ScreenCast portal is unavailable: {error}"))
}

fn portal_capture_error(error: PortalError) -> CaptureError {
    match error {
        PortalError::Response(ashpd::desktop::ResponseError::Cancelled) => {
            CaptureError::Permission("Screen capture was cancelled in the desktop picker".into())
        }
        PortalError::Response(ashpd::desktop::ResponseError::Other) => CaptureError::Permission(
            "The desktop portal denied or could not complete the screen capture request".into(),
        ),
        other => {
            CaptureError::Unavailable(format!("XDG ScreenCast portal request failed: {other}"))
        }
    }
}

fn validate_size(width: u32, height: u32) -> Result<(), ()> {
    let pixels = u64::from(width).checked_mul(u64::from(height)).ok_or(())?;
    if width == 0 || height == 0 || pixels > MAX_PIXELS {
        Err(())
    } else {
        Ok(())
    }
}

fn copy_frame(
    data: &mut spa::buffer::Data,
    width: u32,
    height: u32,
    format: spa::param::video::VideoFormat,
) -> Result<Frame, String> {
    validate_size(width, height).map_err(|_| "Capture dimensions are invalid".to_owned())?;
    let width = usize::try_from(width).map_err(|_| "Capture width overflow".to_owned())?;
    let height = usize::try_from(height).map_err(|_| "Capture height overflow".to_owned())?;
    let row_bytes = width
        .checked_mul(4)
        .ok_or_else(|| "Capture row size overflow".to_owned())?;
    let chunk = data.chunk();
    let stride = usize::try_from(chunk.stride())
        .map_err(|_| "PipeWire supplied a negative row stride".to_owned())?;
    if stride < row_bytes {
        return Err("PipeWire row stride is smaller than the negotiated frame".into());
    }
    let offset = usize::try_from(chunk.offset())
        .map_err(|_| "PipeWire buffer offset overflow".to_owned())?;
    let used =
        usize::try_from(chunk.size()).map_err(|_| "PipeWire chunk size overflow".to_owned())?;
    let end = offset
        .checked_add(used)
        .ok_or_else(|| "PipeWire chunk range overflow".to_owned())?;
    let required = if height == 0 {
        offset
    } else {
        offset
            .checked_add(
                (height - 1)
                    .checked_mul(stride)
                    .ok_or_else(|| "PipeWire frame size overflow".to_owned())?,
            )
            .and_then(|last| last.checked_add(row_bytes))
            .ok_or_else(|| "PipeWire frame size overflow".to_owned())?
    };
    if required > end {
        return Err("PipeWire chunk is shorter than its frame dimensions and stride".into());
    }
    let bytes = data
        .data()
        .ok_or_else(|| "PipeWire frame buffer is not mapped".to_owned())?;
    if end > bytes.len() {
        return Err("PipeWire chunk extends past its mapped buffer".into());
    }
    let capacity = row_bytes
        .checked_mul(height)
        .ok_or_else(|| "RGBA frame size overflow".to_owned())?;
    let mut rgba = Vec::new();
    rgba.try_reserve_exact(capacity)
        .map_err(|error: TryReserveError| format!("Could not allocate frame pixels: {error}"))?;
    rgba.resize(capacity, 0);

    for row in 0..height {
        let src_start = offset + row * stride;
        let src = &bytes[src_start..src_start + row_bytes];
        let dst = &mut rgba[row * row_bytes..(row + 1) * row_bytes];
        match format {
            f if f == spa::param::video::VideoFormat::RGBA => dst.copy_from_slice(src),
            f if f == spa::param::video::VideoFormat::BGRA => {
                for (input, output) in src.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
                    output.copy_from_slice(&[input[2], input[1], input[0], input[3]]);
                }
            }
            f if f == spa::param::video::VideoFormat::RGBx => {
                for (input, output) in src.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
                    output.copy_from_slice(&[input[0], input[1], input[2], 255]);
                }
            }
            f if f == spa::param::video::VideoFormat::BGRx => {
                for (input, output) in src.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
                    output.copy_from_slice(&[input[2], input[1], input[0], 255]);
                }
            }
            _ => return Err(format!("Unsupported PipeWire pixel format {format:?}")),
        }
    }

    Ok(Frame {
        width: u32::try_from(width).map_err(|_| "Capture width overflow".to_owned())?,
        height: u32::try_from(height).map_err(|_| "Capture height overflow".to_owned())?,
        rgba,
    })
}

fn video_format_params() -> Result<Vec<u8>, CaptureError> {
    let object = spa::pod::object!(
        spa::utils::SpaTypes::ObjectParamFormat,
        spa::param::ParamType::EnumFormat,
        spa::pod::property!(
            spa::param::format::FormatProperties::MediaType,
            Id,
            spa::param::format::MediaType::Video
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::MediaSubtype,
            Id,
            spa::param::format::MediaSubtype::Raw
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::VideoFormat,
            Choice,
            Enum,
            Id,
            spa::param::video::VideoFormat::RGBA,
            spa::param::video::VideoFormat::RGBA,
            spa::param::video::VideoFormat::BGRA,
            spa::param::video::VideoFormat::RGBx,
            spa::param::video::VideoFormat::BGRx,
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::VideoSize,
            Choice,
            Range,
            Rectangle,
            spa::utils::Rectangle {
                width: 1920,
                height: 1080
            },
            spa::utils::Rectangle {
                width: 1,
                height: 1
            },
            spa::utils::Rectangle {
                width: 4096,
                height: 4096
            }
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::VideoFramerate,
            Choice,
            Range,
            Fraction,
            spa::utils::Fraction { num: 30, denom: 1 },
            spa::utils::Fraction { num: 1, denom: 1 },
            spa::utils::Fraction { num: 60, denom: 1 }
        ),
    );
    spa::pod::serialize::PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &spa::pod::Value::Object(object),
    )
    .map(|(cursor, _)| cursor.into_inner())
    .map_err(|error| {
        CaptureError::Failed(format!(
            "Could not serialize PipeWire format request: {error}"
        ))
    })
}

fn set_fault(target: &Arc<Mutex<Option<Fault>>>, value: Fault) {
    if let Ok(mut fault) = target.lock() {
        if fault.is_none() {
            *fault = Some(value);
        }
    }
}

fn take_fault(target: &Arc<Mutex<Option<Fault>>>) -> Option<CaptureError> {
    let fault = target.lock().ok()?.take()?;
    Some(match fault {
        Fault::Resized => CaptureError::Resized,
        Fault::Closed => CaptureError::Closed,
        Fault::Failed(message) => CaptureError::Failed(message),
    })
}

struct LinuxStream {
    _portal: PortalSession,
    _runtime: Runtime,
    mainloop: pw::main_loop::MainLoopRc,
    stream: pw::stream::StreamRc,
    _listener: pw::stream::StreamListener<CallbackData>,
    receiver: Receiver<Frame>,
    fault: Arc<Mutex<Option<Fault>>>,
    has_connected: Arc<AtomicBool>,
}

impl FrameStream for LinuxStream {
    fn next_frame(&mut self, timeout: Duration) -> Result<Option<Frame>, CaptureError> {
        let deadline = Instant::now()
            .checked_add(timeout)
            .unwrap_or_else(Instant::now);
        loop {
            if let Some(error) = take_fault(&self.fault) {
                return Err(error);
            }
            match self.receiver.try_recv() {
                Ok(frame) => return Ok(Some(frame)),
                Err(TryRecvError::Disconnected) => return Err(CaptureError::Closed),
                Err(TryRecvError::Empty) => {}
            }
            let now = Instant::now();
            if now >= deadline {
                return Ok(None);
            }
            let slice = deadline.saturating_duration_since(now).min(ITERATION_SLICE);
            let result = self.mainloop.loop_().iterate(slice);
            if result < 0 {
                return Err(CaptureError::Failed(format!(
                    "PipeWire event loop failed with status {result}"
                )));
            }
            if matches!(self.stream.state(), pw::stream::StreamState::Unconnected)
                && self.has_connected.load(Ordering::Acquire)
            {
                return Err(CaptureError::Closed);
            }
        }
    }
}
