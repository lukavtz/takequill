//! Windows Graphics Capture backend.
//!
//! This module targets one HWND or one monitor at a time. It keeps only the
//! Windows frame-pool buffers and one CPU staging texture alive; returned
//! frames own their RGBA bytes.

use std::{
    ffi::c_void,
    mem::size_of,
    rc::Rc,
    thread,
    time::{Duration, Instant},
};

use windows::{
    Graphics::{
        Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession},
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
    },
    Win32::{
        Foundation::{HWND, LPARAM, RECT},
        Graphics::{
            Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP},
            Direct3D11::{
                D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ,
                D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC,
                D3D11_USAGE_STAGING, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext,
                ID3D11Texture2D,
            },
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO},
        },
        System::WinRT::{
            Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
            Graphics::Capture::IGraphicsCaptureItemInterop,
            RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize,
        },
        UI::WindowsAndMessaging::{
            EnumWindows, GetWindowTextLengthW, GetWindowTextW, IsWindow, IsWindowVisible,
        },
    },
    core::{BOOL, Interface, factory},
};

use crate::capture::{CaptureError, Frame, FrameStream, Source};

const MAX_PIXELS: u64 = 16_777_216;
const FRAME_POOL_BUFFERS: i32 = 2;
const RPC_E_CHANGED_MODE: i32 = 0x80010106u32 as i32;

pub fn check() -> Result<(), CaptureError> {
    let _apartment = Apartment::initialize()?;
    match GraphicsCaptureSession::IsSupported() {
        Ok(true) => Ok(()),
        Ok(false) => Err(CaptureError::Unavailable(
            "Windows Graphics Capture is not supported on this device".to_owned(),
        )),
        Err(error) => Err(CaptureError::Unavailable(format!(
            "Windows Graphics Capture availability check failed: {error}"
        ))),
    }
}

pub fn open(source: &Source) -> Result<Box<dyn FrameStream>, CaptureError> {
    let apartment = Apartment::initialize()?;
    if !GraphicsCaptureSession::IsSupported().map_err(winrt_error)? {
        return Err(CaptureError::Unavailable(
            "Windows Graphics Capture is not supported on this device".to_owned(),
        ));
    }

    let (item, hwnd) = match source {
        Source::Window(value) => {
            let hwnd = resolve_window(value)?;
            let interop: IGraphicsCaptureItemInterop =
                factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
                    .map_err(winrt_error)?;
            let item: GraphicsCaptureItem =
                unsafe { interop.CreateForWindow(hwnd) }.map_err(winrt_error)?;
            (item, Some(hwnd))
        }
        Source::Screen(position) => {
            let monitor = resolve_monitor(*position)?;
            let interop: IGraphicsCaptureItemInterop =
                factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
                    .map_err(winrt_error)?;
            let item: GraphicsCaptureItem =
                unsafe { interop.CreateForMonitor(monitor) }.map_err(winrt_error)?;
            (item, None)
        }
    };

    let initial_size = item.Size().map_err(winrt_error)?;
    checked_dimensions(initial_size.Width, initial_size.Height)?;

    let (device, context) = create_d3d_device()?;
    let dxgi_device: windows::Win32::Graphics::Dxgi::IDXGIDevice =
        device.cast().map_err(winrt_error)?;
    let inspectable =
        unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi_device) }.map_err(winrt_error)?;
    let direct3d_device: IDirect3DDevice = inspectable.cast().map_err(winrt_error)?;

    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
        &direct3d_device,
        DirectXPixelFormat::B8G8R8A8UIntNormalized,
        FRAME_POOL_BUFFERS,
        initial_size,
    )
    .map_err(winrt_error)?;
    let session = pool.CreateCaptureSession(&item).map_err(winrt_error)?;
    let _ = session.SetIsCursorCaptureEnabled(false);
    session.StartCapture().map_err(winrt_error)?;

    let staging = create_staging_texture(
        &device,
        initial_size.Width as u32,
        initial_size.Height as u32,
    )?;
    Ok(Box::new(WindowsStream {
        item,
        hwnd,
        pool,
        session,
        context,
        staging,
        width: initial_size.Width as u32,
        height: initial_size.Height as u32,
        _not_send: std::marker::PhantomData,
        _apartment: apartment,
    }))
}

struct Apartment {
    _not_send: std::marker::PhantomData<Rc<()>>,
}

impl Apartment {
    fn initialize() -> Result<Self, CaptureError> {
        let result = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
        if result.is_ok()
            || result
                .as_ref()
                .err()
                .is_some_and(|error| error.code().0 == RPC_E_CHANGED_MODE)
        {
            if result
                .as_ref()
                .err()
                .is_some_and(|error| error.code().0 == RPC_E_CHANGED_MODE)
            {
                return Err(CaptureError::Failed(
                    "Windows capture requires a multithreaded COM apartment".to_owned(),
                ));
            }
            Ok(Self {
                _not_send: std::marker::PhantomData,
            })
        } else {
            Err(CaptureError::Failed(format!(
                "Could not initialize the Windows COM apartment: {:?}",
                result
            )))
        }
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() };
    }
}

struct WindowsStream {
    item: GraphicsCaptureItem,
    hwnd: Option<HWND>,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    context: ID3D11DeviceContext,
    staging: ID3D11Texture2D,
    width: u32,
    height: u32,
    _not_send: std::marker::PhantomData<Rc<()>>,
    // Drop the apartment last, after all WinRT and COM interfaces are gone.
    _apartment: Apartment,
}

impl FrameStream for WindowsStream {
    fn next_frame(&mut self, timeout: Duration) -> Result<Option<Frame>, CaptureError> {
        let deadline = Instant::now() + timeout;
        loop {
            if self
                .hwnd
                .is_some_and(|hwnd| !unsafe { IsWindow(Some(hwnd)) }.as_bool())
            {
                return Err(CaptureError::Closed);
            }

            let item_size = self.item.Size().map_err(winrt_error)?;
            if item_size.Width != self.width as i32 || item_size.Height != self.height as i32 {
                return Err(CaptureError::Resized);
            }

            match self.pool.TryGetNextFrame() {
                Ok(frame) => {
                    let size = frame.ContentSize().map_err(winrt_error)?;
                    if size.Width != self.width as i32 || size.Height != self.height as i32 {
                        return Err(CaptureError::Resized);
                    }
                    let surface = frame.Surface().map_err(winrt_error)?;
                    let access: IDirect3DDxgiInterfaceAccess =
                        surface.cast().map_err(winrt_error)?;
                    let texture: ID3D11Texture2D =
                        unsafe { access.GetInterface() }.map_err(winrt_error)?;
                    let mut source_desc = D3D11_TEXTURE2D_DESC::default();
                    unsafe { texture.GetDesc(&mut source_desc) };
                    if source_desc.Width != self.width || source_desc.Height != self.height {
                        return Err(CaptureError::Resized);
                    }

                    unsafe { self.context.CopyResource(&self.staging, &texture) };
                    return self.read_rgba_frame();
                }
                Err(error) if error.code().0 == 0 || error.code().0 == 0x8000000Au32 as i32 => {
                    if Instant::now() >= deadline {
                        return Ok(None);
                    }
                    let pause = deadline.saturating_duration_since(Instant::now());
                    thread::sleep(pause.min(Duration::from_millis(5)));
                }
                Err(error) => return Err(winrt_error(error)),
            }
        }
    }
}

impl WindowsStream {
    fn read_rgba_frame(&self) -> Result<Option<Frame>, CaptureError> {
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        unsafe {
            self.context
                .Map(&self.staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
        }
        .map_err(winrt_error)?;

        let result = (|| {
            let row_bytes = (self.width as usize).checked_mul(4).ok_or_else(|| {
                CaptureError::Failed("Captured frame dimensions overflow".to_owned())
            })?;
            if mapped.pData.is_null() || (mapped.RowPitch as usize) < row_bytes {
                return Err(CaptureError::Failed(
                    "Windows returned an invalid mapped frame buffer".to_owned(),
                ));
            }
            let output_len = row_bytes.checked_mul(self.height as usize).ok_or_else(|| {
                CaptureError::Failed("Captured frame dimensions overflow".to_owned())
            })?;
            let mut rgba = Vec::new();
            rgba.try_reserve_exact(output_len).map_err(|error| {
                CaptureError::Failed(format!("Could not allocate captured frame: {error}"))
            })?;
            rgba.resize(output_len, 0);

            for y in 0..self.height as usize {
                let source = unsafe {
                    std::slice::from_raw_parts(
                        (mapped.pData as *const u8).add(y * mapped.RowPitch as usize),
                        row_bytes,
                    )
                };
                let destination = &mut rgba[y * row_bytes..(y + 1) * row_bytes];
                for (src, dst) in source.chunks_exact(4).zip(destination.chunks_exact_mut(4)) {
                    dst[0] = src[2];
                    dst[1] = src[1];
                    dst[2] = src[0];
                    dst[3] = src[3];
                }
            }
            Ok(Some(Frame {
                width: self.width,
                height: self.height,
                rgba,
            }))
        })();

        unsafe { self.context.Unmap(&self.staging, 0) };
        result
    }
}

impl Drop for WindowsStream {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

fn resolve_window(value: &str) -> Result<HWND, CaptureError> {
    let hwnd = if let Ok(raw) = value.trim().parse::<isize>() {
        if raw == 0 {
            return Err(CaptureError::Unavailable(
                "Window handle must be nonzero".to_owned(),
            ));
        }
        HWND(raw as *mut c_void)
    } else {
        let mut matches = WindowMatches {
            title: value.encode_utf16().collect(),
            handles: Vec::new(),
        };
        unsafe {
            EnumWindows(
                Some(collect_matching_visible_windows),
                LPARAM(&mut matches as *mut WindowMatches as isize),
            )
        }
        .map_err(winrt_error)?;
        match matches.handles.as_slice() {
            [handle] => *handle,
            [] => {
                return Err(CaptureError::Unavailable(format!(
                    "No visible window title matches `{value}` exactly"
                )));
            }
            _ => {
                return Err(CaptureError::Unavailable(format!(
                    "Several visible windows match `{value}`; select one by numeric window ID"
                )));
            }
        }
    };

    if hwnd.0.is_null()
        || !unsafe { IsWindow(Some(hwnd)) }.as_bool()
        || !unsafe { IsWindowVisible(hwnd) }.as_bool()
    {
        return Err(CaptureError::Unavailable(format!(
            "No visible window matches `{value}`"
        )));
    }
    if let Ok(expected) = value.trim().parse::<isize>() {
        let actual = window_title(hwnd)?;
        if actual.is_empty() {
            return Err(CaptureError::Unavailable(format!(
                "Window handle {expected} has no readable title"
            )));
        }
    } else if window_title(hwnd)? != value {
        return Err(CaptureError::Unavailable(format!(
            "No window title matches `{value}` exactly"
        )));
    }
    Ok(hwnd)
}

struct WindowMatches {
    title: Vec<u16>,
    handles: Vec<HWND>,
}

unsafe extern "system" fn collect_matching_visible_windows(hwnd: HWND, parameter: LPARAM) -> BOOL {
    let matches = unsafe { &mut *(parameter.0 as *mut WindowMatches) };
    if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
        return BOOL(1);
    }
    let length = unsafe { GetWindowTextLengthW(hwnd) };
    if length <= 0 {
        return BOOL(1);
    }
    let mut buffer = vec![0u16; length as usize + 1];
    let copied = unsafe { GetWindowTextW(hwnd, &mut buffer) };
    if copied > 0 && buffer[..copied as usize] == matches.title {
        matches.handles.push(hwnd);
    }
    BOOL(1)
}

fn window_title(hwnd: HWND) -> Result<String, CaptureError> {
    let length = unsafe { GetWindowTextLengthW(hwnd) };
    if length <= 0 {
        return Ok(String::new());
    }
    let mut buffer = vec![0u16; length as usize + 1];
    let copied = unsafe { GetWindowTextW(hwnd, &mut buffer) };
    if copied <= 0 {
        return Ok(String::new());
    }
    Ok(String::from_utf16_lossy(&buffer[..copied as usize]))
}

fn resolve_monitor(position: Option<u32>) -> Result<HMONITOR, CaptureError> {
    let mut monitors = Vec::<(RECT, HMONITOR, bool)>::new();
    let pointer = &mut monitors as *mut _ as isize;
    let ok = unsafe { EnumDisplayMonitors(None, None, Some(collect_monitors), LPARAM(pointer)) };
    if !ok.as_bool() || monitors.is_empty() {
        return Err(CaptureError::Unavailable(
            "No Windows display monitors are available".to_owned(),
        ));
    }
    monitors.sort_by_key(|(rect, _, _)| (rect.top, rect.left));

    if let Some(position) = position {
        if position == 0 || position as usize > monitors.len() {
            return Err(CaptureError::Unavailable(format!(
                "Display position must be between 1 and {}",
                monitors.len()
            )));
        }
        return Ok(monitors[position as usize - 1].1);
    }
    monitors
        .iter()
        .find_map(|(_, handle, primary)| primary.then_some(*handle))
        .ok_or_else(|| CaptureError::Unavailable("Windows has no primary display".to_owned()))
}

unsafe extern "system" fn collect_monitors(
    monitor: HMONITOR,
    _dc: HDC,
    _rect: *mut RECT,
    parameter: LPARAM,
) -> BOOL {
    let monitors = unsafe { &mut *(parameter.0 as *mut Vec<(RECT, HMONITOR, bool)>) };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        monitors.push((info.rcMonitor, monitor, info.dwFlags & 1 != 0));
    }
    BOOL(1)
}

fn create_d3d_device() -> Result<(ID3D11Device, ID3D11DeviceContext), CaptureError> {
    let mut device = None;
    let mut context = None;
    let mut level = windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL(0);
    let mut result = unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            windows::Win32::Foundation::HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            Some(&mut level as *mut _),
            Some(&mut context),
        )
    };
    if result.is_err() {
        device = None;
        context = None;
        result = unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                windows::Win32::Foundation::HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                Some(&mut level as *mut _),
                Some(&mut context),
            )
        };
    }
    result.map_err(winrt_error)?;
    let device = device
        .ok_or_else(|| CaptureError::Unavailable("D3D11 did not return a device".to_owned()))?;
    let context = context.ok_or_else(|| {
        CaptureError::Unavailable("D3D11 did not return an immediate context".to_owned())
    })?;
    Ok((device, context))
}

fn create_staging_texture(
    device: &ID3D11Device,
    width: u32,
    height: u32,
) -> Result<ID3D11Texture2D, CaptureError> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_STAGING,
        BindFlags: 0,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        MiscFlags: 0,
    };
    let mut texture = None;
    unsafe { device.CreateTexture2D(&desc, None, Some(&mut texture)) }.map_err(winrt_error)?;
    texture.ok_or_else(|| {
        CaptureError::Unavailable("D3D11 did not create a staging texture".to_owned())
    })
}

fn checked_dimensions(width: i32, height: i32) -> Result<(), CaptureError> {
    if width <= 0 || height <= 0 {
        return Err(CaptureError::Unavailable(
            "The selected capture source has no drawable area".to_owned(),
        ));
    }
    if (width as u64).saturating_mul(height as u64) > MAX_PIXELS {
        return Err(CaptureError::Unavailable(format!(
            "Capture source exceeds the {} pixel memory limit",
            MAX_PIXELS
        )));
    }
    Ok(())
}

fn winrt_error(error: windows::core::Error) -> CaptureError {
    let code = error.code().0 as u32;
    if code == 0x80070005 {
        CaptureError::Permission(format!("Windows denied screen capture access: {error}"))
    } else {
        CaptureError::Unavailable(format!("Windows capture failed: {error}"))
    }
}
