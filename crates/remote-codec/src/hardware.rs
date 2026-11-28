//! The graphics card's H.264 encoder, reached through the system's media
//! framework.
//!
//! The encoder is an asynchronous transform: it says when it wants a picture
//! (`METransformNeedInput`) and when it has a compressed one
//! (`METransformHaveOutput`), and it is only ever driven by those events. A
//! worker thread owns it in the system's multithreaded object apartment; the events
//! reach that thread through `BeginGetEvent`, on the same queue as the
//! pictures from [`HardwareEncoder::encode`], so an output is taken the
//! moment it is announced even while no new picture is waiting.
//!
//! # Latency
//!
//! `encode` converts the picture to NV12 on the caller's thread, hands it to
//! the worker and then waits for that picture's output, at most one frame
//! interval (between 4 and 100 ms). It returns as soon as the output is
//! there, so the picture is not held back until the next call. When the
//! encoder holds pictures back regardless (three waits in a row ran out),
//! the wait drops to 1 ms and each call returns what has finished so far,
//! usually the picture before. Nothing waits without a bound.
//!
//! Pictures go in as NV12, either in system memory ([`Encoder::encode`]) or
//! as textures of the graphics card ([`HardwareEncoder::on_device`],
//! [`HardwareEncoder::surface`], [`HardwareEncoder::encode_surface`]): then
//! the encoder shares the device the pictures were made with and no pixel
//! passes through system memory.
//!
//! # Graphics card
//!
//! The encoder runs on one graphics adapter chosen up front: the one whose
//! description contains the text given to [`HardwareEncoder::new_on`]
//! (ignoring case), or the system's first adapter. Only that adapter's
//! encoders are listed (`MFTEnum2` with `MFT_ENUM_ADAPTER_LUID`), so the
//! stream never lands on another card.
use std::{
    collections::VecDeque,
    mem::ManuallyDrop,
    ptr, slice,
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use remote_core::codec::{CodecError, EncodedFrame, Encoder, EncoderConfig, RawFrame};
use windows::{
    Win32::{
        Foundation::{E_NOTIMPL, LUID},
        Graphics::{
            Direct3D11::{
                D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_TEXTURE2D_DESC,
                D3D11_USAGE_DEFAULT, ID3D11Device, ID3D11Multithread, ID3D11Texture2D,
            },
            Dxgi::{
                Common::{DXGI_FORMAT_NV12, DXGI_SAMPLE_DESC},
                CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIDevice, IDXGIFactory1,
            },
        },
        Media::MediaFoundation::*,
        System::{
            Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize},
            Variant::VARIANT,
        },
    },
    core::{GUID, HRESULT, IUnknown, Interface, Ref, implement},
};

use crate::{
    color,
    params::{ParameterSets, parameter_sets_lead},
    software::gop_frames,
};

/// How long opening the encoder may take before it counts as absent.
const START_TIMEOUT: Duration = Duration::from_secs(10);
/// How long a bitrate change may take to be confirmed.
const CONTROL_TIMEOUT: Duration = Duration::from_secs(1);
/// Pictures waiting for the encoder to ask for them, at most.
const MAX_QUEUED: usize = 4;
/// Textures of pictures handed out by [`HardwareEncoder::surface`] and not
/// yet back from the encoder, at most.
const MAX_SURFACES: usize = 8;
/// The lowest quantiser the encoder may use. Below it, still pictures with
/// bitrate to spare come out with coefficient codes longer than Baseline
/// allows (CAVLC level_prefix above 15), which strict decoders, this
/// crate's among them, refuse. At 18 the picture is already transparent.
const MIN_QP: u32 = 18;

fn mf_error(what: &str, e: windows::core::Error) -> CodecError {
    CodecError(format!("{what}: {e}"))
}

enum ToWorker {
    Frame(Pending),
    Bitrate(u32),
    Event { kind: u32, status: HRESULT },
    EventFailed(HRESULT),
    Stop,
}

/// A texture of the encoder's device, moved between its threads.
struct Surface(ID3D11Texture2D);
// SAFETY: the textures belong to a device whose calls are serialised by its
// own lock (multithread protection, see [`HardwareEncoder::on_device`]), and
// the encoder only reads them.
unsafe impl Send for Surface {}

/// The device the encoder shares with whoever draws its pictures.
struct Device(ID3D11Device);
// SAFETY: as for [`Surface`]: the device is multithread protected.
unsafe impl Send for Device {}

/// A picture's pixels: NV12 in memory, or an NV12 texture of the device.
enum Payload {
    Memory(Vec<u8>),
    Surface(Surface),
}

struct Pending {
    payload: Payload,
    timestamp_us: u64,
    keyframe: bool,
    seq: u64,
}

enum FromWorker {
    /// The description of the adapter the encoder runs on, or why it did not start.
    Started(Result<String, CodecError>),
    Output {
        seq: Option<u64>,
        frame: EncodedFrame,
    },
    Failed(CodecError),
    Spare(Payload),
    Bitrate(Result<(), CodecError>),
}

/// Forwards the encoder's events to the worker thread. The event generator
/// travels as the call's state, so the callback keeps no reference to it.
#[implement(IMFAsyncCallback)]
struct EventForwarder {
    to_worker: Sender<ToWorker>,
}

impl IMFAsyncCallback_Impl for EventForwarder_Impl {
    fn GetParameters(&self, _flags: *mut u32, _queue: *mut u32) -> windows::core::Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn Invoke(&self, result: Ref<IMFAsyncResult>) -> windows::core::Result<()> {
        let result = result.ok()?;
        // SAFETY: plain calls on live system objects handed to the callback.
        let message = unsafe {
            let generator: IMFMediaEventGenerator = result.GetState()?.cast()?;
            match generator.EndGetEvent(result) {
                Ok(event) => ToWorker::Event {
                    kind: event.GetType()?,
                    status: event.GetStatus()?,
                },
                Err(e) => ToWorker::EventFailed(e.code()),
            }
        };
        // The worker may be gone already; then nobody needs the event.
        let _ = self.to_worker.send(message);
        Ok(())
    }
}

/// H.264 Constrained Baseline from the graphics card: low-latency mode,
/// constant bitrate, no B-frames, keyframes on request.
pub struct HardwareEncoder {
    to_worker: Sender<ToWorker>,
    from_worker: Receiver<FromWorker>,
    worker: Option<JoinHandle<()>>,
    config: EncoderConfig,
    seq: u64,
    spare: Vec<Vec<u8>>,
    ready: Vec<EncodedFrame>,
    late_streak: u32,
    adapter: String,
    /// The device of [`Self::on_device`], the textures it made for pictures
    /// that are free again, and how many it made.
    device: Option<Device>,
    free_surfaces: Vec<Surface>,
    surfaces: usize,
}

impl HardwareEncoder {
    /// An encoder on the system's first graphics adapter.
    pub fn new(config: EncoderConfig) -> Result<Self, CodecError> {
        Self::new_on(config, None)
    }

    /// An encoder on the adapter whose description contains `adapter`
    /// (ignoring case), or on the system's first adapter for `None`.
    pub fn new_on(config: EncoderConfig, adapter: Option<&str>) -> Result<Self, CodecError> {
        Self::start(config, Target::Named(adapter.map(str::to_owned)))
    }

    /// An encoder on the graphics adapter of `device` that also takes its
    /// pictures as textures of `device` ([`Self::surface`]). The device must
    /// have been created with video support; it is made thread safe here.
    pub fn on_device(config: EncoderConfig, device: &ID3D11Device) -> Result<Self, CodecError> {
        // SAFETY: plain calls on a live device.
        unsafe {
            let multithread: ID3D11Multithread = device
                .cast()
                .map_err(|e| mf_error("the device can not be shared between threads", e))?;
            let _ = multithread.SetMultithreadProtected(true);
        }
        let mut encoder = Self::start(config, Target::Device(Device(device.clone())))?;
        encoder.device = Some(Device(device.clone()));
        Ok(encoder)
    }

    fn start(config: EncoderConfig, target: Target) -> Result<Self, CodecError> {
        color::encoded_size(config.width, config.height)?;
        if config.fps == 0 || config.bitrate_bps == 0 {
            return Err("the encoder needs a frame rate and a bitrate".into());
        }
        let (to_worker, worker_inbox) = mpsc::channel();
        let (worker_outbox, from_worker) = mpsc::channel();
        let forward = to_worker.clone();
        let worker = thread::Builder::new()
            .name("hardware-encoder".to_owned())
            .spawn(move || worker_main(config, target, worker_inbox, forward, worker_outbox))
            .map_err(|e| CodecError(format!("the encoder thread did not start: {e}")))?;
        let encoder = Self {
            to_worker,
            from_worker,
            worker: Some(worker),
            config,
            seq: 0,
            spare: vec![],
            ready: vec![],
            late_streak: 0,
            adapter: String::new(),
            device: None,
            free_surfaces: vec![],
            surfaces: 0,
        };
        let mut encoder = encoder;
        match encoder.from_worker.recv_timeout(START_TIMEOUT) {
            Ok(FromWorker::Started(Ok(adapter))) => {
                encoder.adapter = adapter;
                Ok(encoder)
            }
            Ok(FromWorker::Started(Err(e))) => Err(e),
            Ok(_) => Err("the hardware encoder answered out of turn".into()),
            Err(_) => {
                // Left to finish on its own rather than waited for.
                encoder.worker.take();
                Err("the hardware encoder did not start in time".into())
            }
        }
    }

    fn wait_bound(&self) -> Duration {
        if self.late_streak >= 3 {
            return Duration::from_millis(1);
        }
        let interval = Duration::from_secs(1) / self.config.fps.max(1);
        interval.clamp(Duration::from_millis(4), Duration::from_millis(100))
    }

    /// Handles one message from the worker; `Ok(true)` when it was the
    /// output of picture `wanted`.
    fn take(&mut self, message: FromWorker, wanted: Option<u64>) -> Result<bool, CodecError> {
        match message {
            FromWorker::Output { seq, frame } => {
                self.ready.push(frame);
                Ok(wanted.is_some() && seq == wanted)
            }
            FromWorker::Spare(Payload::Memory(buffer)) => {
                if self.spare.len() < MAX_QUEUED {
                    self.spare.push(buffer);
                }
                Ok(false)
            }
            FromWorker::Spare(Payload::Surface(surface)) => {
                self.free_surfaces.push(surface);
                Ok(false)
            }
            FromWorker::Failed(e) => Err(e),
            FromWorker::Started(_) | FromWorker::Bitrate(_) => Ok(false),
        }
    }
}

impl Encoder for HardwareEncoder {
    fn encode(
        &mut self,
        frame: &RawFrame,
        keyframe: bool,
    ) -> Result<Vec<EncodedFrame>, CodecError> {
        if (frame.width, frame.height) != (self.config.width, self.config.height) {
            return Err(format!(
                "a {}x{} picture for a {}x{} encoder",
                frame.width, frame.height, self.config.width, self.config.height
            )
            .into());
        }
        let (width, height) = color::encoded_size(frame.width, frame.height)?;
        let mut nv12 = self.spare.pop().unwrap_or_default();
        nv12.resize(color::nv12_len(width, height), 0);
        color::rgba_to_nv12(frame, &mut nv12)?;
        self.submit(Payload::Memory(nv12), frame.timestamp_us, keyframe)
    }

    fn set_bitrate(&mut self, bitrate_bps: u32) -> Result<(), CodecError> {
        self.change_bitrate(bitrate_bps)
    }

    fn describe(&self) -> String {
        format!("hardware ({})", self.adapter)
    }

    fn is_hardware(&self) -> bool {
        true
    }
}

impl HardwareEncoder {
    /// The size of the pictures, rounded down to even sides like the
    /// stream's.
    pub fn picture_size(&self) -> (u32, u32) {
        color::encoded_size(self.config.width, self.config.height).unwrap_or((0, 0))
    }

    /// A texture of the encoder's device for the next picture: NV12 of
    /// [`Self::picture_size`], usable as a render target. `None` while every
    /// texture is still inside the encoder; the picture is then skipped.
    /// Only for an encoder of [`Self::on_device`].
    pub fn surface(&mut self) -> Result<Option<ID3D11Texture2D>, CodecError> {
        while let Ok(message) = self.from_worker.try_recv() {
            self.take(message, None)?;
        }
        if let Some(Surface(texture)) = self.free_surfaces.pop() {
            return Ok(Some(texture));
        }
        if self.surfaces >= MAX_SURFACES {
            return Ok(None);
        }
        let Some(Device(device)) = &self.device else {
            return Err("this encoder takes pictures in memory".into());
        };
        let (width, height) = self.picture_size();
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_NV12,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let mut texture = None;
        // SAFETY: a plain call on a live device with a complete description.
        unsafe { device.CreateTexture2D(&desc, None, Some(&mut texture)) }
            .map_err(|e| mf_error("no texture for the picture", e))?;
        self.surfaces += 1;
        texture
            .map(Some)
            .ok_or_else(|| "no texture for the picture".into())
    }

    /// Compresses the picture in `texture`, one of [`Self::surface`]'s,
    /// which the caller has finished drawing (and flushed). The texture
    /// comes back through [`Self::surface`] once the encoder is done with it.
    pub fn encode_surface(
        &mut self,
        texture: ID3D11Texture2D,
        timestamp_us: u64,
        keyframe: bool,
    ) -> Result<Vec<EncodedFrame>, CodecError> {
        self.submit(Payload::Surface(Surface(texture)), timestamp_us, keyframe)
    }

    fn submit(
        &mut self,
        payload: Payload,
        timestamp_us: u64,
        keyframe: bool,
    ) -> Result<Vec<EncodedFrame>, CodecError> {
        self.seq += 1;
        let seq = self.seq;
        self.to_worker
            .send(ToWorker::Frame(Pending {
                payload,
                timestamp_us,
                keyframe,
                seq,
            }))
            .map_err(|_| CodecError::from("the hardware encoder stopped"))?;

        let deadline = Instant::now() + self.wait_bound();
        let mut arrived = false;
        loop {
            let message = if arrived {
                match self.from_worker.try_recv() {
                    Ok(message) => message,
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        return Err("the hardware encoder stopped".into());
                    }
                }
            } else {
                let left = deadline.saturating_duration_since(Instant::now());
                match self.from_worker.recv_timeout(left) {
                    Ok(message) => message,
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => {
                        return Err("the hardware encoder stopped".into());
                    }
                }
            };
            arrived |= self.take(message, Some(seq))?;
        }
        self.late_streak = if arrived { 0 } else { self.late_streak + 1 };
        Ok(std::mem::take(&mut self.ready))
    }

    fn change_bitrate(&mut self, bitrate_bps: u32) -> Result<(), CodecError> {
        if bitrate_bps == 0 {
            return Err("a bitrate of zero".into());
        }
        // Only a change goes to the encoder: each request is a round trip to
        // its thread and a reconfiguration inside it.
        if bitrate_bps == self.config.bitrate_bps {
            return Ok(());
        }
        self.to_worker
            .send(ToWorker::Bitrate(bitrate_bps))
            .map_err(|_| CodecError::from("the hardware encoder stopped"))?;
        let deadline = Instant::now() + CONTROL_TIMEOUT;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.from_worker.recv_timeout(left) {
                Ok(FromWorker::Bitrate(result)) => {
                    result?;
                    self.config.bitrate_bps = bitrate_bps;
                    return Ok(());
                }
                Ok(message) => {
                    self.take(message, None)?;
                }
                Err(_) => return Err("the hardware encoder did not confirm the bitrate".into()),
            }
        }
    }
}

impl Drop for HardwareEncoder {
    fn drop(&mut self) {
        let _ = self.to_worker.send(ToWorker::Stop);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// Where the encoder runs.
enum Target {
    /// The adapter whose description contains the text, or the first one.
    Named(Option<String>),
    /// The adapter of this device, with pictures as its textures.
    Device(Device),
}

fn worker_main(
    config: EncoderConfig,
    target: Target,
    inbox: Receiver<ToWorker>,
    forward: Sender<ToWorker>,
    outbox: Sender<FromWorker>,
) {
    // SAFETY: the object runtime and the media framework start and stop in pairs
    // on this thread, around everything that uses them.
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    if com.is_err() {
        let _ = outbox.send(FromWorker::Started(Err(CodecError(format!(
            "CoInitializeEx failed: {com}"
        )))));
        return;
    }
    if let Err(e) = unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE) } {
        let _ = outbox.send(FromWorker::Started(Err(mf_error(
            "the media framework did not start",
            e,
        ))));
        unsafe { CoUninitialize() };
        return;
    }
    let (adapter, device) = match target {
        Target::Named(name) => (pick_adapter(name.as_deref()), None),
        Target::Device(Device(device)) => (device_adapter(&device), Some(device)),
    };
    let opened = adapter.and_then(|adapter| {
        Ok((
            Session::open(&config, adapter.luid, device.as_ref(), forward)?,
            adapter,
        ))
    });
    match opened {
        Ok((mut session, adapter)) => {
            let _ = outbox.send(FromWorker::Started(Ok(adapter.description)));
            session.run(&inbox, &outbox);
            session.close();
        }
        Err(e) => {
            let _ = outbox.send(FromWorker::Started(Err(e)));
        }
    }
    unsafe {
        let _ = MFShutdown();
        CoUninitialize();
    }
}

fn pack(high: u32, low: u32) -> u64 {
    (u64::from(high) << 32) | u64::from(low)
}

struct Session {
    activate: IMFActivate,
    transform: IMFTransform,
    codec: ICodecAPI,
    events: IMFMediaEventGenerator,
    callback: IMFAsyncCallback,
    config: EncoderConfig,
    width: u32,
    height: u32,
    parameter_sets: ParameterSets,
    need_input: u32,
    queue: VecDeque<Pending>,
    /// Pictures inside the encoder: (sample time, picture number, timestamp,
    /// the texture it is read from).
    inside: VecDeque<(i64, u64, u64, Option<Surface>)>,
    /// The device manager the encoder reads textures through.
    _manager: Option<IMFDXGIDeviceManager>,
    last_time: i64,
    stopping: bool,
}

/// The hardware encoders that take NV12 and give H.264, best first.
struct Adapter {
    luid: LUID,
    description: String,
}

/// The system's graphics adapters in its own order, without the software one.
fn adapters() -> Result<Vec<Adapter>, CodecError> {
    let mut found = vec![];
    // SAFETY: plain calls on objects created here.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1()
            .map_err(|e| mf_error("the graphics adapters could not be listed", e))?;
        let mut index = 0;
        while let Ok(adapter) = factory.EnumAdapters1(index) {
            index += 1;
            let Ok(desc) = adapter.GetDesc1() else {
                continue;
            };
            if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                continue;
            }
            let end = desc
                .Description
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(desc.Description.len());
            found.push(Adapter {
                luid: desc.AdapterLuid,
                description: String::from_utf16_lossy(&desc.Description[..end])
                    .trim()
                    .to_owned(),
            });
        }
    }
    Ok(found)
}

/// The adapter a device was created on.
fn device_adapter(device: &ID3D11Device) -> Result<Adapter, CodecError> {
    // SAFETY: plain calls on a live device.
    unsafe {
        let dxgi: IDXGIDevice = device
            .cast()
            .map_err(|e| mf_error("the device's adapter", e))?;
        let adapter = dxgi
            .GetAdapter()
            .map_err(|e| mf_error("the device's adapter", e))?;
        let desc = adapter
            .GetDesc()
            .map_err(|e| mf_error("the device's adapter", e))?;
        let end = desc
            .Description
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(desc.Description.len());
        Ok(Adapter {
            luid: desc.AdapterLuid,
            description: String::from_utf16_lossy(&desc.Description[..end])
                .trim()
                .to_owned(),
        })
    }
}

/// The adapter whose description contains `wanted` (ignoring case), or the
/// first one.
fn pick_adapter(wanted: Option<&str>) -> Result<Adapter, CodecError> {
    let mut all = adapters()?;
    let position = match wanted {
        None => (!all.is_empty()).then_some(0),
        Some(text) => {
            let text = text.to_lowercase();
            all.iter()
                .position(|a| a.description.to_lowercase().contains(&text))
        }
    };
    match position {
        Some(i) => Ok(all.swap_remove(i)),
        None => {
            let names: Vec<_> = all.iter().map(|a| a.description.as_str()).collect();
            Err(CodecError(format!(
                "no graphics adapter matches {:?} (found: {})",
                wanted.unwrap_or(""),
                names.join(", ")
            )))
        }
    }
}

/// The hardware encoders of adapter `luid` that take NV12 and give H.264,
/// best first.
fn hardware_encoders(luid: LUID) -> Result<Vec<IMFActivate>, CodecError> {
    let input = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: MFVideoFormat_NV12,
    };
    let output = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: MFVideoFormat_H264,
    };
    let mut list: *mut Option<IMFActivate> = ptr::null_mut();
    let mut count = 0u32;
    // SAFETY: the framework fills `list` with `count` activation objects,
    // which are taken out of it before the array itself is freed; the
    // adapter id goes into the attributes as its raw bytes.
    unsafe {
        let mut attributes = None;
        MFCreateAttributes(&mut attributes, 1)
            .map_err(|e| mf_error("no attributes for the encoder search", e))?;
        let attributes = attributes.ok_or("no attributes for the encoder search")?;
        let luid_bytes =
            slice::from_raw_parts((&raw const luid).cast::<u8>(), std::mem::size_of::<LUID>());
        attributes
            .SetBlob(&MFT_ENUM_ADAPTER_LUID, luid_bytes)
            .map_err(|e| mf_error("the adapter could not be named", e))?;
        MFTEnum2(
            MFT_CATEGORY_VIDEO_ENCODER,
            MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER,
            Some(&input),
            Some(&output),
            &attributes,
            &mut list,
            &mut count,
        )
        .map_err(|e| mf_error("the hardware encoders could not be listed", e))?;
        if list.is_null() {
            return Ok(vec![]);
        }
        let found = slice::from_raw_parts_mut(list, count as usize)
            .iter_mut()
            .filter_map(Option::take)
            .collect();
        CoTaskMemFree(Some(list as *const _));
        Ok(found)
    }
}

impl Session {
    fn open(
        config: &EncoderConfig,
        adapter: LUID,
        device: Option<&ID3D11Device>,
        forward: Sender<ToWorker>,
    ) -> Result<Self, CodecError> {
        let encoders = hardware_encoders(adapter)?;
        if encoders.is_empty() {
            return Err("no hardware H.264 encoder on this graphics adapter".into());
        }
        let mut reasons = vec![];
        for activate in encoders {
            match Self::start(activate.clone(), config, device, forward.clone()) {
                Ok(session) => return Ok(session),
                Err(e) => {
                    // SAFETY: the object came from this activation and is not used again.
                    let _ = unsafe { activate.ShutdownObject() };
                    reasons.push(e.0);
                }
            }
        }
        Err(CodecError(format!(
            "no hardware H.264 encoder opened: {}",
            reasons.join("; ")
        )))
    }

    fn start(
        activate: IMFActivate,
        config: &EncoderConfig,
        device: Option<&ID3D11Device>,
        forward: Sender<ToWorker>,
    ) -> Result<Self, CodecError> {
        let (width, height) = color::encoded_size(config.width, config.height)?;
        // SAFETY: calls on objects owned by this function, from the
        // thread that started the object runtime and the media framework.
        unsafe {
            let transform: IMFTransform = activate
                .ActivateObject()
                .map_err(|e| mf_error("the encoder did not activate", e))?;
            let attributes = transform
                .GetAttributes()
                .map_err(|e| mf_error("the encoder has no attributes", e))?;
            if attributes.GetUINT32(&MF_TRANSFORM_ASYNC).unwrap_or(0) == 0 {
                return Err("the encoder is not asynchronous".into());
            }
            attributes
                .SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1)
                .map_err(|e| mf_error("the encoder did not unlock", e))?;
            let _ = attributes.SetUINT32(&MF_LOW_LATENCY, 1);
            // Pictures as textures: the encoder reads them through a device
            // manager holding the device they were drawn with.
            let manager = match device {
                None => None,
                Some(device) => {
                    if attributes.GetUINT32(&MF_SA_D3D11_AWARE).unwrap_or(0) == 0 {
                        return Err("the encoder does not take textures".into());
                    }
                    let mut token = 0u32;
                    let mut manager = None;
                    MFCreateDXGIDeviceManager(&mut token, &mut manager)
                        .map_err(|e| mf_error("no device manager", e))?;
                    let manager = manager.ok_or("no device manager")?;
                    manager
                        .ResetDevice(device, token)
                        .map_err(|e| mf_error("the device manager refused the device", e))?;
                    transform
                        .ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, manager.as_raw() as usize)
                        .map_err(|e| mf_error("the encoder refused the device", e))?;
                    Some(manager)
                }
            };
            let codec: ICodecAPI = transform
                .cast()
                .map_err(|e| mf_error("the encoder has no codec settings", e))?;

            // Settings that some encoders only take before the formats.
            let gop = gop_frames(config);
            let set = |api: &GUID, value: VARIANT| codec.SetValue(api, &value);
            let _ = set(&CODECAPI_AVLowLatencyMode, VARIANT::from(true));
            let _ = set(
                &CODECAPI_AVEncCommonRateControlMode,
                VARIANT::from(eAVEncCommonRateControlMode_CBR.0 as u32),
            );
            let _ = set(
                &CODECAPI_AVEncCommonMeanBitRate,
                VARIANT::from(config.bitrate_bps),
            );
            let _ = set(&CODECAPI_AVEncMPVDefaultBPictureCount, VARIANT::from(0u32));
            let _ = set(&CODECAPI_AVEncMPVGOPSize, VARIANT::from(gop));
            let _ = set(&CODECAPI_AVEncVideoMinQP, VARIANT::from(MIN_QP));

            let output = Self::output_type(config, width, height)?;
            let mut accepted = false;
            for profile in [eAVEncH264VProfile_ConstrainedBase, eAVEncH264VProfile_Base] {
                let _ = output.SetUINT32(&MF_MT_MPEG2_PROFILE, profile.0 as u32);
                if transform.SetOutputType(0, &output, 0).is_ok() {
                    accepted = true;
                    break;
                }
            }
            if !accepted {
                return Err("the encoder took no baseline H.264 format".into());
            }
            let input = Self::input_type(config, width, height)?;
            transform
                .SetInputType(0, &input, 0)
                .map_err(|e| mf_error("the encoder refused NV12 pictures", e))?;

            // Settings again now that the formats are known; the ones that
            // matter are checked.
            set(
                &CODECAPI_AVEncCommonMeanBitRate,
                VARIANT::from(config.bitrate_bps),
            )
            .map_err(|e| mf_error("the encoder refused the bitrate", e))?;
            let _ = set(&CODECAPI_AVEncMPVGOPSize, VARIANT::from(gop));
            let _ = set(&CODECAPI_AVEncVideoMinQP, VARIANT::from(MIN_QP));
            let _ = set(&CODECAPI_AVEncMPVDefaultBPictureCount, VARIANT::from(0u32));

            let events: IMFMediaEventGenerator = transform
                .cast()
                .map_err(|e| mf_error("the encoder has no events", e))?;
            let callback: IMFAsyncCallback = EventForwarder { to_worker: forward }.into();
            let session = Self {
                activate,
                transform,
                codec,
                events,
                callback,
                config: *config,
                width,
                height,
                parameter_sets: ParameterSets::default(),
                need_input: 0,
                queue: VecDeque::new(),
                inside: VecDeque::new(),
                _manager: manager,
                last_time: -1,
                stopping: false,
            };
            let message = |m: MFT_MESSAGE_TYPE| session.transform.ProcessMessage(m, 0);
            message(MFT_MESSAGE_COMMAND_FLUSH)
                .and_then(|()| message(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING))
                .and_then(|()| message(MFT_MESSAGE_NOTIFY_START_OF_STREAM))
                .map_err(|e| mf_error("the encoder did not start streaming", e))?;
            session.arm()?;
            Ok(session)
        }
    }

    unsafe fn output_type(
        config: &EncoderConfig,
        width: u32,
        height: u32,
    ) -> Result<IMFMediaType, CodecError> {
        unsafe {
            let t = MFCreateMediaType().map_err(|e| mf_error("no media type", e))?;
            let r = (|| {
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
                t.SetUINT32(&MF_MT_AVG_BITRATE, config.bitrate_bps)?;
                t.SetUINT64(&MF_MT_FRAME_SIZE, pack(width, height))?;
                t.SetUINT64(&MF_MT_FRAME_RATE, pack(config.fps, 1))?;
                t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack(1, 1))?;
                t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
                t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT601.0 as u32)?;
                t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)
            })();
            r.map_err(|e| mf_error("the output format could not be described", e))?;
            Ok(t)
        }
    }

    unsafe fn input_type(
        config: &EncoderConfig,
        width: u32,
        height: u32,
    ) -> Result<IMFMediaType, CodecError> {
        unsafe {
            let t = MFCreateMediaType().map_err(|e| mf_error("no media type", e))?;
            let r = (|| {
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
                t.SetUINT64(&MF_MT_FRAME_SIZE, pack(width, height))?;
                t.SetUINT64(&MF_MT_FRAME_RATE, pack(config.fps, 1))?;
                t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack(1, 1))?;
                t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
                t.SetUINT32(&MF_MT_DEFAULT_STRIDE, width)?;
                t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT601.0 as u32)?;
                t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)
            })();
            r.map_err(|e| mf_error("the input format could not be described", e))?;
            Ok(t)
        }
    }

    /// Asks for the next event; exactly one request is outstanding at a time.
    fn arm(&self) -> Result<(), CodecError> {
        // SAFETY: calls on live interfaces owned by the session.
        unsafe {
            let state: IUnknown = self
                .events
                .cast()
                .map_err(|e| mf_error("the encoder's events", e))?;
            self.events
                .BeginGetEvent(&self.callback, &state)
                .map_err(|e| mf_error("the encoder's events could not be requested", e))
        }
    }

    fn run(&mut self, inbox: &Receiver<ToWorker>, outbox: &Sender<FromWorker>) {
        while let Ok(message) = inbox.recv() {
            let step = match message {
                ToWorker::Frame(mut pending) => {
                    if self.queue.len() >= MAX_QUEUED {
                        // The encoder is not keeping up: the oldest picture
                        // goes, its keyframe request moves to the next one.
                        if let Some(old) = self.queue.pop_front() {
                            pending.keyframe |= old.keyframe;
                            let _ = outbox.send(FromWorker::Spare(old.payload));
                        }
                    }
                    self.queue.push_back(pending);
                    Ok(())
                }
                ToWorker::Bitrate(bps) => {
                    let result = self.set_bitrate(bps);
                    let _ = outbox.send(FromWorker::Bitrate(result));
                    Ok(())
                }
                ToWorker::Event { kind, status } => self.on_event(kind, status, outbox),
                ToWorker::EventFailed(code) => {
                    if code == MF_E_SHUTDOWN {
                        return;
                    }
                    Err(CodecError(format!(
                        "the encoder's events stopped: {}",
                        windows::core::Error::from(code)
                    )))
                }
                ToWorker::Stop => return,
            };
            let step = step.and_then(|()| self.feed(outbox));
            if let Err(e) = step {
                let _ = outbox.send(FromWorker::Failed(e));
                return;
            }
        }
    }

    fn on_event(
        &mut self,
        kind: u32,
        status: HRESULT,
        outbox: &Sender<FromWorker>,
    ) -> Result<(), CodecError> {
        if status.is_err() {
            return Err(CodecError(format!(
                "the encoder reported an error: {}",
                windows::core::Error::from(status)
            )));
        }
        let kind = MF_EVENT_TYPE(kind as i32);
        if kind == METransformNeedInput {
            self.need_input += 1;
        } else if kind == METransformHaveOutput {
            self.take_output(outbox)?;
        } else if kind == MEError {
            return Err("the encoder reported an error".into());
        }
        if !self.stopping {
            self.arm()?;
        }
        Ok(())
    }

    fn set_bitrate(&mut self, bps: u32) -> Result<(), CodecError> {
        // SAFETY: a call on a live interface owned by the session.
        unsafe {
            self.codec
                .SetValue(&CODECAPI_AVEncCommonMeanBitRate, &VARIANT::from(bps))
                .map_err(|e| mf_error("the encoder refused the bitrate", e))?;
        }
        self.config.bitrate_bps = bps;
        Ok(())
    }

    /// Hands queued pictures to the encoder while it asks for them.
    fn feed(&mut self, outbox: &Sender<FromWorker>) -> Result<(), CodecError> {
        while self.need_input > 0 {
            let Some(pending) = self.queue.pop_front() else {
                break;
            };
            self.need_input -= 1;
            // SAFETY: calls on objects owned by the session; a memory
            // buffer is locked for exactly the copy into it.
            unsafe {
                let buffer = match &pending.payload {
                    Payload::Memory(nv12) => {
                        let length = nv12.len() as u32;
                        let buffer = MFCreateMemoryBuffer(length)
                            .map_err(|e| mf_error("no picture buffer", e))?;
                        let mut data = ptr::null_mut();
                        buffer
                            .Lock(&mut data, None, None)
                            .map_err(|e| mf_error("the picture buffer did not lock", e))?;
                        ptr::copy_nonoverlapping(nv12.as_ptr(), data, nv12.len());
                        buffer
                            .Unlock()
                            .and_then(|()| buffer.SetCurrentLength(length))
                            .map_err(|e| mf_error("the picture buffer", e))?;
                        buffer
                    }
                    Payload::Surface(Surface(texture)) => {
                        let buffer =
                            MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, texture, 0, false)
                                .map_err(|e| mf_error("no buffer for the texture", e))?;
                        if let Ok(planes) = buffer.cast::<IMF2DBuffer>()
                            && let Ok(length) = planes.GetContiguousLength()
                        {
                            let _ = buffer.SetCurrentLength(length);
                        }
                        buffer
                    }
                };
                let sample = MFCreateSample().map_err(|e| mf_error("no sample", e))?;
                let time = (pending.timestamp_us as i64)
                    .saturating_mul(10)
                    .max(self.last_time + 1);
                self.last_time = time;
                sample
                    .AddBuffer(&buffer)
                    .and_then(|()| sample.SetSampleTime(time))
                    .and_then(|()| {
                        sample.SetSampleDuration(10_000_000 / i64::from(self.config.fps.max(1)))
                    })
                    .map_err(|e| mf_error("the sample", e))?;
                if pending.keyframe {
                    let _ = self
                        .codec
                        .SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &VARIANT::from(1u32));
                }
                self.transform
                    .ProcessInput(0, &sample, 0)
                    .map_err(|e| mf_error("the encoder refused the picture", e))?;
                match pending.payload {
                    Payload::Memory(nv12) => {
                        self.inside
                            .push_back((time, pending.seq, pending.timestamp_us, None));
                        let _ = outbox.send(FromWorker::Spare(Payload::Memory(nv12)));
                    }
                    // A texture is read until its picture comes out.
                    Payload::Surface(surface) => self.inside.push_back((
                        time,
                        pending.seq,
                        pending.timestamp_us,
                        Some(surface),
                    )),
                }
            }
        }
        Ok(())
    }

    fn take_output(&mut self, outbox: &Sender<FromWorker>) -> Result<(), CodecError> {
        // SAFETY: calls on objects owned by the session; the output
        // structure's sample and events are taken out of it exactly once.
        unsafe {
            let info = self
                .transform
                .GetOutputStreamInfo(0)
                .map_err(|e| mf_error("the encoder's output", e))?;
            let provides =
                MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0;
            let own_sample = if info.dwFlags & provides as u32 == 0 {
                let size = info.cbSize.max(self.width * self.height);
                let buffer =
                    MFCreateMemoryBuffer(size).map_err(|e| mf_error("no output buffer", e))?;
                let sample = MFCreateSample().map_err(|e| mf_error("no sample", e))?;
                sample
                    .AddBuffer(&buffer)
                    .map_err(|e| mf_error("the output sample", e))?;
                Some(sample)
            } else {
                None
            };
            let mut buffers = [MFT_OUTPUT_DATA_BUFFER {
                dwStreamID: 0,
                pSample: ManuallyDrop::new(own_sample),
                dwStatus: 0,
                pEvents: ManuallyDrop::new(None),
            }];
            let mut status = 0;
            let result = self.transform.ProcessOutput(0, &mut buffers, &mut status);
            let sample = ManuallyDrop::take(&mut buffers[0].pSample);
            drop(ManuallyDrop::take(&mut buffers[0].pEvents));
            match result {
                Ok(()) => {}
                Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                    let format = self
                        .transform
                        .GetOutputAvailableType(0, 0)
                        .map_err(|e| mf_error("the encoder's new format", e))?;
                    self.transform
                        .SetOutputType(0, &format, 0)
                        .map_err(|e| mf_error("the encoder's new format", e))?;
                    return Ok(());
                }
                Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(()),
                Err(e) => return Err(mf_error("the encoder gave no picture", e)),
            }
            let Some(sample) = sample else {
                return Ok(());
            };
            let time = sample.GetSampleTime().unwrap_or(-1);
            let buffer = sample
                .ConvertToContiguousBuffer()
                .map_err(|e| mf_error("the encoder's picture", e))?;
            let mut data = ptr::null_mut();
            let mut length = 0u32;
            buffer
                .Lock(&mut data, None, Some(&mut length))
                .map_err(|e| mf_error("the encoder's picture did not lock", e))?;
            let mut bytes = slice::from_raw_parts(data, length as usize).to_vec();
            let _ = buffer.Unlock();
            if bytes.is_empty() {
                return Ok(());
            }
            if !bytes.starts_with(&[0, 0, 1]) && !bytes.starts_with(&[0, 0, 0, 1]) {
                return Err("the encoder's output is not an Annex B stream".into());
            }

            // Which picture it was: the one with that sample time (the
            // encoder keeps the order, so older records are pictures it
            // dropped), or the oldest one inside when it gave no time.
            let mut seq = None;
            let mut timestamp_us = (time.max(0) / 10) as u64;
            while let Some(&(t, s, stamp, _)) = self.inside.front() {
                if time >= 0 && t > time {
                    break;
                }
                if let Some((_, _, _, Some(surface))) = self.inside.pop_front() {
                    let _ = outbox.send(FromWorker::Spare(Payload::Surface(surface)));
                }
                if time < 0 || t == time {
                    seq = Some(s);
                    timestamp_us = stamp;
                    break;
                }
            }

            let keyframe = remote_core::codec::is_keyframe(&bytes)
                || sample.GetUINT32(&MFSampleExtension_CleanPoint).unwrap_or(0) != 0;
            if keyframe && !parameter_sets_lead(&bytes) {
                self.learn_from_format();
            }
            bytes = self.parameter_sets.complete(bytes, keyframe);
            let _ = outbox.send(FromWorker::Output {
                seq,
                frame: EncodedFrame {
                    data: bytes,
                    keyframe,
                    timestamp_us,
                },
            });
            Ok(())
        }
    }

    /// Reads the parameter sets the encoder put in its output format.
    fn learn_from_format(&mut self) {
        // SAFETY: calls on a live interface; the blob is copied into a
        // buffer of the size the format reports.
        unsafe {
            let Ok(format) = self.transform.GetOutputCurrentType(0) else {
                return;
            };
            let Ok(size) = format.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER) else {
                return;
            };
            let mut blob = vec![0; size as usize];
            if format
                .GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut blob, None)
                .is_ok()
            {
                self.parameter_sets.learn(&blob);
            }
        }
    }

    fn close(mut self) {
        self.stopping = true;
        // SAFETY: calls on objects owned by the session, which is not
        // used afterwards.
        unsafe {
            let _ = self
                .transform
                .ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0);
            let _ = self.transform.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0);
            if let Ok(shutdown) = self.transform.cast::<IMFShutdown>() {
                let _ = shutdown.Shutdown();
            }
            let _ = self.activate.ShutdownObject();
        }
    }
}
