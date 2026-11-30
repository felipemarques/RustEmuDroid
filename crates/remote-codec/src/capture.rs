//! Pictures of a window as the system's compositor shows it, on the graphics
//! card, ready for the card's encoder.
//!
//! [`WindowCapture`] follows one top-level window through the system's window
//! capture: the compositor copies every new picture of the window, with its
//! child windows and the windows it owns, into a texture of a device made
//! here on the graphics adapter of the window's monitor, so the copy never
//! crosses cards in the usual case. A covered window still gives its own
//! picture; a minimised one gives none (see [`WindowCapture::minimised`]).
//! No border is drawn around the window and the pointer is left out where
//! the system allows it.
//!
//! [`WindowCapture::scale`] cuts a part out of a picture, scales it and
//! converts it with the card's video processor, into an NV12 texture for the
//! encoder or into memory ([`WindowCapture::read`]) for an encoder elsewhere.
use std::{
    collections::HashMap,
    mem::ManuallyDrop,
    sync::{Arc, Condvar, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use remote_core::codec::CodecError;
use windows::{
    Foundation::TypedEventHandler,
    Graphics::{
        Capture::{
            Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem,
            GraphicsCaptureSession,
        },
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        SizeInt32,
    },
    Win32::{
        Foundation::{HMODULE, HWND, POINT, RECT},
        Graphics::{
            Direct3D::{D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1},
            Direct3D11::*,
            Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
            Dxgi::{
                Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_RATIONAL, DXGI_SAMPLE_DESC},
                CreateDXGIFactory1, IDXGIAdapter1, IDXGIDevice, IDXGIFactory1,
            },
            Gdi::{ClientToScreen, MONITOR_DEFAULTTONEAREST, MonitorFromWindow},
        },
        System::{
            Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
            WinRT::{
                Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
                Graphics::Capture::IGraphicsCaptureItemInterop,
            },
        },
        UI::WindowsAndMessaging::{IsIconic, IsWindow},
    },
    core::{Interface, factory},
};

fn error(what: &str, e: windows::core::Error) -> CodecError {
    CodecError(format!("{what}: {e}"))
}

/// Frames the compositor keeps ready; the newest is taken, older ones go.
const BUFFERS: i32 = 2;

/// A picture of the window, held until it is dropped (the compositor reuses
/// its texture afterwards).
pub struct Captured {
    _frame: Direct3D11CaptureFrame,
    texture: ID3D11Texture2D,
    /// The part of the texture with the window's picture.
    pub content: [u32; 2],
    /// When the compositor made it, in Unix microseconds.
    pub time_us: u64,
}

/// The newest picture's arrival, counted, for the thread that takes them.
#[derive(Default)]
struct Arrivals {
    count: Mutex<u64>,
    changed: Condvar,
}

/// The video processor for one input and output size and output format.
/// The views are released before the processor (fields drop in order).
struct Scaler {
    key: ([u32; 2], [u32; 2], bool),
    inputs: HashMap<usize, ID3D11VideoProcessorInputView>,
    outputs: HashMap<usize, ID3D11VideoProcessorOutputView>,
    processor: ID3D11VideoProcessor,
    enumerator: ID3D11VideoProcessorEnumerator,
}

/// See the module documentation.
pub struct WindowCapture {
    window: HWND,
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    video: ID3D11VideoDevice,
    video_context: ID3D11VideoContext,
    winrt_device: IDirect3DDevice,
    _item: GraphicsCaptureItem,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    pool_size: SizeInt32,
    arrivals: Arc<Arrivals>,
    seen: u64,
    scaler: Option<Scaler>,
    /// For [`Self::read`]: the picture at its final size, and a copy the
    /// processor can read.
    readback: Option<([u32; 2], ID3D11Texture2D, ID3D11Texture2D)>,
    adapter: String,
    clock: Clock,
}

// SAFETY: the capture's objects are free threaded (the frame pool is made
// with `CreateFreeThreaded`) and the device is multithread protected; one
// thread at a time uses the capture (`&mut self`).
unsafe impl Send for WindowCapture {}

impl WindowCapture {
    /// Whether this system can capture windows.
    pub fn supported() -> bool {
        GraphicsCaptureSession::IsSupported().unwrap_or(false)
    }

    /// Starts capturing the top-level window `window`, a picture at most
    /// every `min_interval`: the compositor copies the window only that
    /// often, however fast the game draws.
    pub fn start(window: isize, min_interval: Duration) -> Result<Self, CodecError> {
        let window = HWND(window as *mut _);
        // SAFETY: plain calls with a window handle, which may be stale (then
        // the calls fail) and objects created here.
        unsafe {
            if !IsWindow(Some(window)).as_bool() {
                return Err("the window is gone".into());
            }
            if !Self::supported() {
                return Err("this system can not capture windows".into());
            }
            let (adapter, description) = monitor_adapter(window)?;
            let device = create_device(&adapter)?;
            let context = device
                .GetImmediateContext()
                .map_err(|e| error("the device's context", e))?;
            let multithread: ID3D11Multithread = device
                .cast()
                .map_err(|e| error("the device can not be shared between threads", e))?;
            let _ = multithread.SetMultithreadProtected(true);
            let video: ID3D11VideoDevice = device
                .cast()
                .map_err(|e| error("the device has no video processor", e))?;
            let video_context: ID3D11VideoContext = context
                .cast()
                .map_err(|e| error("the device has no video processor", e))?;
            let dxgi: IDXGIDevice = device.cast().map_err(|e| error("the device", e))?;
            let winrt_device: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&dxgi)
                .and_then(|inspectable| inspectable.cast())
                .map_err(|e| error("the device for the capture", e))?;
            let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
                .map_err(|e| error("the window capture", e))?;
            let item: GraphicsCaptureItem = interop
                .CreateForWindow(window)
                .map_err(|e| error("the window can not be captured", e))?;
            let pool_size = item.Size().map_err(|e| error("the window's size", e))?;
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
                &winrt_device,
                DirectXPixelFormat::B8G8R8A8UIntNormalized,
                BUFFERS,
                pool_size,
            )
            .map_err(|e| error("the capture's frames", e))?;
            let arrivals = Arc::new(Arrivals::default());
            {
                let arrivals = arrivals.clone();
                pool.FrameArrived(&TypedEventHandler::new(move |_, _| {
                    *arrivals.count.lock().unwrap() += 1;
                    arrivals.changed.notify_all();
                    Ok(())
                }))
                .map_err(|e| error("the capture's frames", e))?;
            }
            let session = pool
                .CreateCaptureSession(&item)
                .map_err(|e| error("the capture session", e))?;
            // Each is missing on some versions of the system, where its
            // default stays: a yellow border, the pointer in the picture,
            // the window's own popups left out.
            let _ = session.SetIsBorderRequired(false);
            let _ = session.SetIsCursorCaptureEnabled(false);
            let _ = session.SetIncludeSecondaryWindows(true);
            let _ = session.SetMinUpdateInterval(windows::Foundation::TimeSpan {
                Duration: (min_interval.as_micros() as i64 * 10).max(10_000),
            });
            session
                .StartCapture()
                .map_err(|e| error("the capture did not start", e))?;
            Ok(Self {
                window,
                device,
                context,
                video,
                video_context,
                winrt_device,
                _item: item,
                pool,
                session,
                pool_size,
                arrivals,
                seen: 0,
                scaler: None,
                readback: None,
                adapter: description,
                clock: Clock::new(),
            })
        }
    }

    /// The device the pictures are on: the encoder that takes them as
    /// textures must use it.
    pub fn device(&self) -> &ID3D11Device {
        &self.device
    }

    /// The description of the graphics adapter the pictures are on.
    pub fn adapter(&self) -> &str {
        &self.adapter
    }

    /// A minimised window gives no pictures.
    pub fn minimised(&self) -> bool {
        // SAFETY: plain calls with a window handle that may be stale.
        unsafe { !IsWindow(Some(self.window)).as_bool() || IsIconic(self.window).as_bool() }
    }

    /// Where the top-left corner of the window's client area is in its
    /// pictures, in pixels.
    pub fn client_origin(&self) -> Option<[i32; 2]> {
        // SAFETY: plain calls with a window handle that may be stale, into
        // structures of the sizes given.
        unsafe {
            let mut origin = POINT::default();
            if !ClientToScreen(self.window, &mut origin).as_bool() {
                return None;
            }
            let mut bounds = RECT::default();
            DwmGetWindowAttribute(
                self.window,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&raw mut bounds).cast(),
                std::mem::size_of::<RECT>() as u32,
            )
            .ok()?;
            Some([origin.x - bounds.left, origin.y - bounds.top])
        }
    }

    /// The newest picture, waiting at most `wait` for one that is newer than
    /// the last one taken.
    pub fn next(&mut self, wait: Duration) -> Result<Option<Captured>, CodecError> {
        {
            let deadline = Instant::now() + wait;
            let mut count = self.arrivals.count.lock().unwrap();
            while *count == self.seen {
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    break;
                }
                count = self.arrivals.changed.wait_timeout(count, left).unwrap().0;
            }
            self.seen = *count;
        }
        let mut newest = None;
        // The pool has no frame left once a call fails.
        while let Ok(frame) = self.pool.TryGetNextFrame() {
            newest = Some(frame);
        }
        let Some(frame) = newest else {
            return Ok(None);
        };
        let size = frame
            .ContentSize()
            .map_err(|e| error("the picture's size", e))?;
        if size.Width <= 0 || size.Height <= 0 {
            return Ok(None);
        }
        if size.Width != self.pool_size.Width || size.Height != self.pool_size.Height {
            // The window changed size: the next pictures come at the new size.
            self.pool
                .Recreate(
                    &self.winrt_device,
                    DirectXPixelFormat::B8G8R8A8UIntNormalized,
                    BUFFERS,
                    size,
                )
                .map_err(|e| error("the capture's frames", e))?;
            self.pool_size = size;
            if let Some(scaler) = &mut self.scaler {
                scaler.inputs.clear();
            }
        }
        let time = frame
            .SystemRelativeTime()
            .map(|t| t.Duration)
            .unwrap_or_default();
        let surface = frame.Surface().map_err(|e| error("the picture", e))?;
        let access: IDirect3DDxgiInterfaceAccess =
            surface.cast().map_err(|e| error("the picture", e))?;
        // SAFETY: a plain call on a live interface.
        let texture: ID3D11Texture2D =
            unsafe { access.GetInterface() }.map_err(|e| error("the picture's texture", e))?;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: a plain call into a structure of the right type.
        unsafe { texture.GetDesc(&mut desc) };
        Ok(Some(Captured {
            _frame: frame,
            texture,
            content: [
                (size.Width as u32).min(desc.Width),
                (size.Height as u32).min(desc.Height),
            ],
            time_us: self.clock.unix_us(time),
        }))
    }

    /// Cuts `crop` (x, y, width, height in the picture's pixels) out of
    /// `picture`, scales it to the size of `target` and writes it there:
    /// NV12 (BT.601, limited range, as the encoders describe their streams)
    /// for an NV12 texture, else BGRA. The work is queued on the device and
    /// flushed; an encoder on the same device sees it done.
    pub fn scale(
        &mut self,
        picture: &Captured,
        crop: [u32; 4],
        target: &ID3D11Texture2D,
    ) -> Result<(), CodecError> {
        let mut source = D3D11_TEXTURE2D_DESC::default();
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: plain calls into structures of the right type.
        unsafe {
            picture.texture.GetDesc(&mut source);
            target.GetDesc(&mut desc);
        }
        let nv12 = desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM;
        let key = (
            [source.Width, source.Height],
            [desc.Width, desc.Height],
            nv12,
        );
        if self.scaler.as_ref().is_none_or(|s| s.key != key) {
            self.scaler = None;
            self.scaler = Some(self.scaler_for(key)?);
        }
        let scaler = self.scaler.as_mut().unwrap();
        // SAFETY: calls on live objects of this device; the views are made
        // for the textures they are used with and kept with them by address
        // (the pool's textures and the encoder's live as long as the views
        // in practice, and a stale view only shows an old picture).
        unsafe {
            let input_key = picture.texture.as_raw() as usize;
            if !scaler.inputs.contains_key(&input_key) {
                if scaler.inputs.len() > 8 {
                    scaler.inputs.clear();
                }
                let view_desc = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
                    FourCC: 0,
                    ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
                    Anonymous: D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 {
                        Texture2D: D3D11_TEX2D_VPIV {
                            MipSlice: 0,
                            ArraySlice: 0,
                        },
                    },
                };
                let mut view = None;
                self.video
                    .CreateVideoProcessorInputView(
                        &picture.texture,
                        &scaler.enumerator,
                        &view_desc,
                        Some(&mut view),
                    )
                    .map_err(|e| error("the picture can not be read", e))?;
                scaler
                    .inputs
                    .insert(input_key, view.ok_or("the picture can not be read")?);
            }
            let output_key = target.as_raw() as usize;
            if !scaler.outputs.contains_key(&output_key) {
                if scaler.outputs.len() > 16 {
                    scaler.outputs.clear();
                }
                let view_desc = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                    ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                    Anonymous: D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 {
                        Texture2D: D3D11_TEX2D_VPOV { MipSlice: 0 },
                    },
                };
                let mut view = None;
                self.video
                    .CreateVideoProcessorOutputView(
                        target,
                        &scaler.enumerator,
                        &view_desc,
                        Some(&mut view),
                    )
                    .map_err(|e| error("the picture can not be written", e))?;
                scaler
                    .outputs
                    .insert(output_key, view.ok_or("the picture can not be written")?);
            }
            let [x, y, w, h] = crop;
            let right = (x + w).min(picture.content[0]);
            let bottom = (y + h).min(picture.content[1]);
            if right <= x || bottom <= y {
                return Err("the part to send is outside the picture".into());
            }
            let source_rect = RECT {
                left: x as i32,
                top: y as i32,
                right: right as i32,
                bottom: bottom as i32,
            };
            let target_rect = RECT {
                left: 0,
                top: 0,
                right: desc.Width as i32,
                bottom: desc.Height as i32,
            };
            let vc = &self.video_context;
            let processor = &scaler.processor;
            vc.VideoProcessorSetStreamSourceRect(processor, 0, true, Some(&source_rect));
            vc.VideoProcessorSetStreamDestRect(processor, 0, true, Some(&target_rect));
            vc.VideoProcessorSetOutputTargetRect(processor, true, Some(&target_rect));
            let stream = D3D11_VIDEO_PROCESSOR_STREAM {
                Enable: true.into(),
                OutputIndex: 0,
                InputFrameOrField: 0,
                PastFrames: 0,
                FutureFrames: 0,
                ppPastSurfaces: std::ptr::null_mut(),
                pInputSurface: ManuallyDrop::new(scaler.inputs.get(&input_key).cloned()),
                ppFutureSurfaces: std::ptr::null_mut(),
                ppPastSurfacesRight: std::ptr::null_mut(),
                pInputSurfaceRight: ManuallyDrop::new(None),
                ppFutureSurfacesRight: std::ptr::null_mut(),
            };
            let mut streams = [stream];
            let result = vc.VideoProcessorBlt(processor, &scaler.outputs[&output_key], 0, &streams);
            ManuallyDrop::drop(&mut streams[0].pInputSurface);
            result.map_err(|e| error("the picture could not be scaled", e))?;
            self.context.Flush();
        }
        Ok(())
    }

    /// Like [`Self::scale`] into memory: `size` RGBA pixels, rows from the top.
    pub fn read(
        &mut self,
        picture: &Captured,
        crop: [u32; 4],
        size: [u32; 2],
    ) -> Result<Vec<u8>, CodecError> {
        if self.readback.as_ref().is_none_or(|(s, _, _)| *s != size) {
            self.readback = None;
            let texture = |usage, bind: u32, cpu: u32| {
                let desc = D3D11_TEXTURE2D_DESC {
                    Width: size[0],
                    Height: size[1],
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Usage: usage,
                    BindFlags: bind,
                    CPUAccessFlags: cpu,
                    MiscFlags: 0,
                };
                let mut texture = None;
                // SAFETY: a plain call with a complete description.
                unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut texture)) }
                    .map_err(|e| error("no texture for the picture", e))?;
                texture.ok_or_else(|| CodecError::from("no texture for the picture"))
            };
            let drawn = texture(D3D11_USAGE_DEFAULT, D3D11_BIND_RENDER_TARGET.0 as u32, 0)?;
            let staging = texture(D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32)?;
            self.readback = Some((size, drawn, staging));
        }
        let (_, drawn, staging) = self.readback.clone().unwrap();
        self.scale(picture, crop, &drawn)?;
        let mut out = vec![0u8; size[0] as usize * size[1] as usize * 4];
        // SAFETY: the staging texture is mapped for exactly the copy out of
        // it, row by row within the pitch the driver gives.
        unsafe {
            self.context.CopyResource(&staging, &drawn);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .map_err(|e| error("the picture could not be read", e))?;
            let row = size[0] as usize * 4;
            for y in 0..size[1] as usize {
                let from = std::slice::from_raw_parts(
                    (mapped.pData as *const u8).add(y * mapped.RowPitch as usize),
                    row,
                );
                let to = &mut out[y * row..(y + 1) * row];
                for (o, i) in to.chunks_exact_mut(4).zip(from.chunks_exact(4)) {
                    o.copy_from_slice(&[i[2], i[1], i[0], 255]);
                }
            }
            self.context.Unmap(&staging, 0);
        }
        Ok(out)
    }

    fn scaler_for(&self, key: ([u32; 2], [u32; 2], bool)) -> Result<Scaler, CodecError> {
        let ([iw, ih], [ow, oh], nv12) = key;
        let rate = DXGI_RATIONAL {
            Numerator: 60,
            Denominator: 1,
        };
        let content = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputFrameRate: rate,
            InputWidth: iw,
            InputHeight: ih,
            OutputFrameRate: rate,
            OutputWidth: ow,
            OutputHeight: oh,
            Usage: D3D11_VIDEO_USAGE_OPTIMAL_SPEED,
        };
        // SAFETY: plain calls on live objects of this device.
        unsafe {
            let enumerator = self
                .video
                .CreateVideoProcessorEnumerator(&content)
                .map_err(|e| error("no video processor for these sizes", e))?;
            let processor = self
                .video
                .CreateVideoProcessor(&enumerator, 0)
                .map_err(|e| error("no video processor", e))?;
            let vc = &self.video_context;
            // The colour spaces' bits: usage (bit 0), RGB range (bit 1, 0 is
            // full), YCbCr matrix (bit 2, 0 is BT.601), nominal range (bits
            // 4-5, 1 is 16-235).
            vc.VideoProcessorSetStreamColorSpace(
                &processor,
                0,
                &D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: 0 },
            );
            vc.VideoProcessorSetOutputColorSpace(
                &processor,
                &D3D11_VIDEO_PROCESSOR_COLOR_SPACE {
                    _bitfield: if nv12 { 1 << 4 } else { 0 },
                },
            );
            vc.VideoProcessorSetStreamFrameFormat(
                &processor,
                0,
                D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            );
            vc.VideoProcessorSetStreamAutoProcessingMode(&processor, 0, false);
            vc.VideoProcessorSetStreamOutputRate(
                &processor,
                0,
                D3D11_VIDEO_PROCESSOR_OUTPUT_RATE_NORMAL,
                false,
                None,
            );
            Ok(Scaler {
                key,
                enumerator,
                processor,
                inputs: HashMap::new(),
                outputs: HashMap::new(),
            })
        }
    }
}

impl Drop for WindowCapture {
    fn drop(&mut self) {
        // The processor's views go first: released after the window is
        // gone and the device's other objects, they bring the process down.
        self.scaler = None;
        self.readback = None;
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

/// The graphics adapter that shows the monitor `window` is on (most of it),
/// with its description; the system's first adapter when none is found.
unsafe fn monitor_adapter(window: HWND) -> Result<(IDXGIAdapter1, String), CodecError> {
    unsafe {
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        let factory: IDXGIFactory1 =
            CreateDXGIFactory1().map_err(|e| error("the graphics adapters", e))?;
        let mut first = None;
        let mut index = 0;
        while let Ok(adapter) = factory.EnumAdapters1(index) {
            index += 1;
            let description = adapter
                .GetDesc1()
                .map(|d| {
                    let end = d.Description.iter().position(|&c| c == 0).unwrap_or(0);
                    String::from_utf16_lossy(&d.Description[..end])
                        .trim()
                        .to_owned()
                })
                .unwrap_or_default();
            let mut output = 0;
            while let Ok(out) = adapter.EnumOutputs(output) {
                output += 1;
                if out.GetDesc().is_ok_and(|d| d.Monitor == monitor) {
                    return Ok((adapter, description));
                }
            }
            if first.is_none() {
                first = Some((adapter, description));
            }
        }
        first.ok_or_else(|| "no graphics adapter".into())
    }
}

unsafe fn create_device(adapter: &IDXGIAdapter1) -> Result<ID3D11Device, CodecError> {
    unsafe {
        let mut device = None;
        D3D11CreateDevice(
            adapter,
            D3D_DRIVER_TYPE_UNKNOWN,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
            Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0]),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )
        .map_err(|e| error("no graphics device on the window's adapter", e))?;
        device.ok_or_else(|| "no graphics device on the window's adapter".into())
    }
}

/// Turns the compositor's times (the performance counter in 100 ns units)
/// into Unix microseconds.
struct Clock {
    frequency: i64,
}

impl Clock {
    fn new() -> Self {
        let mut frequency = 0;
        // SAFETY: a plain call into a local.
        let _ = unsafe { QueryPerformanceFrequency(&mut frequency) };
        Self {
            frequency: frequency.max(1),
        }
    }

    fn unix_us(&self, time_100ns: i64) -> u64 {
        let mut counter = 0;
        // SAFETY: a plain call into a local.
        let _ = unsafe { QueryPerformanceCounter(&mut counter) };
        let now_100ns = (counter as i128 * 10_000_000 / self.frequency as i128) as i64;
        // A picture without a time counts as made now.
        let age_us = if time_100ns <= 0 {
            0
        } else {
            ((now_100ns - time_100ns) / 10).max(0) as u64
        };
        let unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_micros() as u64);
        unix.saturating_sub(age_us)
    }
}
