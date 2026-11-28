//! The software encoder and the desktop decoder, both built from source with
//! the crate (no system library, no downloaded binary).
use std::{
    mem,
    os::raw::{c_int, c_void},
    ptr, slice, thread,
};

use openh264::{
    OpenH264API as CodecLibrary,
    decoder::{DecodeOptions, Decoder as H264Decoder, DecoderConfig, Flush},
    formats::YUVSource,
};
use openh264_sys2::{
    API, ISVCEncoder, ISVCEncoderVtbl, SEncParamExt, SFrameBSInfo, SSourcePicture,
};
use remote_core::codec::{
    CodecError, DecodedFrame, Decoder, EncodedFrame, Encoder, EncoderConfig, RawFrame, nal_units,
};

use crate::{
    color::{self, I420, I420View},
    params::ParameterSets,
};

/// Colour description written into the stream (H.264 VUI codes): the
/// primaries of an ordinary computer screen (1), sRGB transfer (13), the
/// BT.601 matrix (6), limited range.
const PRIMARIES: u8 = 1;
const TRANSFER: u8 = 13;
const MATRIX: u8 = 6;
/// The encoder's own limit on threads, and so on slices worth having.
const MAX_THREADS: usize = 4;
/// The quantiser range: the lowest the library allows with rate control,
/// and the top of the scale.
const MIN_QP: c_int = 12;
const MAX_QP: c_int = 51;

fn codec_error(what: &str, e: openh264::Error) -> CodecError {
    CodecError(format!("{what}: {e}"))
}

/// Frames between keyframes for `config`, at least one.
pub(crate) fn gop_frames(config: &EncoderConfig) -> u32 {
    let frames = config.keyframe_interval.as_secs_f64() * f64::from(config.fps.max(1));
    (frames.round() as u32).max(1)
}

/// The library's encoder object, created and destroyed with this value.
struct RawEncoder {
    api: CodecLibrary,
    encoder: *mut ISVCEncoder,
    initialised: bool,
    /// Where the encoder describes each picture it wrote.
    info: Box<SFrameBSInfo>,
}

// SAFETY: the encoder object has no thread affinity, and it and its output
// are used by one thread at a time (every use goes through `&mut self`).
unsafe impl Send for RawEncoder {}

impl RawEncoder {
    fn new() -> Result<Self, CodecError> {
        let api = CodecLibrary::from_source();
        let mut encoder = ptr::null_mut();
        // SAFETY: the library writes a new encoder object into `encoder`.
        let status = unsafe { api.WelsCreateSVCEncoder(&mut encoder) };
        if status != 0 || encoder.is_null() {
            return Err(format!("the software encoder was not created ({status})").into());
        }
        Ok(Self {
            api,
            encoder,
            initialised: false,
            // SAFETY: plain data, written by each encoder call.
            info: Box::new(unsafe { mem::zeroed() }),
        })
    }

    fn vtbl(&self) -> &ISVCEncoderVtbl {
        // SAFETY: `encoder` points at the library's object, whose first field
        // is its function table, for as long as `self` lives.
        unsafe { &**self.encoder }
    }

    fn check(status: c_int, what: &str) -> Result<(), CodecError> {
        if status == 0 {
            Ok(())
        } else {
            Err(format!("{what} ({status})").into())
        }
    }

    fn missing() -> CodecError {
        "the software encoder lacks a function".into()
    }

    fn set_option<T>(&mut self, option: openh264_sys2::ENCODER_OPTION, value: &mut T) -> c_int {
        let Some(set) = self.vtbl().SetOption else {
            return -1;
        };
        // SAFETY: each option id used here takes a value of exactly type `T`.
        unsafe { set(self.encoder, option, (value as *mut T).cast::<c_void>()) }
    }
}

impl Drop for RawEncoder {
    fn drop(&mut self) {
        // SAFETY: the object is still alive and is not used after this.
        unsafe {
            if self.initialised
                && let Some(uninitialize) = self.vtbl().Uninitialize
            {
                uninitialize(self.encoder);
            }
            self.api.WelsDestroySVCEncoder(self.encoder);
        }
    }
}

/// The NAL units the encoder wrote for one picture, in order, Annex B.
///
/// # Safety
/// `info` must hold the result of the encoder call just made; its buffers
/// stay valid until the next call.
unsafe fn collect(info: &SFrameBSInfo) -> Vec<u8> {
    let mut out = Vec::with_capacity(info.iFrameSizeInBytes.max(0) as usize);
    let layers = info.iLayerNum.clamp(0, info.sLayerInfo.len() as c_int) as usize;
    for layer in &info.sLayerInfo[..layers] {
        let count = layer.iNalCount.max(0) as usize;
        if count == 0 || layer.pNalLengthInByte.is_null() || layer.pBsBuf.is_null() {
            continue;
        }
        // SAFETY: the layer has `count` lengths, and its buffer holds their sum.
        unsafe {
            let lengths = slice::from_raw_parts(layer.pNalLengthInByte, count);
            let total: usize = lengths.iter().map(|&l| l.max(0) as usize).sum();
            out.extend_from_slice(slice::from_raw_parts(layer.pBsBuf, total));
        }
    }
    out
}

/// H.264 Constrained Baseline on the processor: real-time settings, bitrate
/// rate control, no B-frames. Every picture is encoded (none skipped); the
/// bitrate is held through the quantiser, so a burst of very busy pictures
/// can go over it for a moment. Pictures are cut into up to four slices,
/// encoded on as many threads.
pub struct SoftwareEncoder {
    encoder: RawEncoder,
    config: EncoderConfig,
    planes: I420,
    parameter_sets: ParameterSets,
    keyframe_pending: bool,
}

impl SoftwareEncoder {
    pub fn new(config: EncoderConfig) -> Result<Self, CodecError> {
        let (width, height) = color::encoded_size(config.width, config.height)?;
        if config.fps == 0 || config.bitrate_bps == 0 {
            return Err("the encoder needs a frame rate and a bitrate".into());
        }
        let mut encoder = RawEncoder::new()?;
        let mut quiet = openh264_sys2::WELS_LOG_QUIET as c_int;
        encoder.set_option(openh264_sys2::ENCODER_OPTION_TRACE_LEVEL, &mut quiet);

        // One thread and slice per core, up to four, and no more slices than
        // rows of macroblocks.
        let cores = thread::available_parallelism().map_or(1, |n| n.get());
        let rows = height.div_ceil(16) as usize;
        let threads = cores.min(MAX_THREADS).min(rows).max(1);

        // SAFETY: plain data, filled in with the library's defaults first.
        let mut params: SEncParamExt = unsafe { mem::zeroed() };
        let defaults = encoder
            .vtbl()
            .GetDefaultParams
            .ok_or_else(RawEncoder::missing)?;
        RawEncoder::check(
            unsafe { defaults(encoder.encoder, &mut params) },
            "the software encoder has no defaults",
        )?;
        let bitrate = config.bitrate_bps.min(i32::MAX as u32) as c_int;
        params.iUsageType = openh264_sys2::CAMERA_VIDEO_REAL_TIME;
        params.iPicWidth = width as c_int;
        params.iPicHeight = height as c_int;
        params.iTargetBitrate = bitrate;
        params.iRCMode = openh264_sys2::RC_BITRATE_MODE;
        params.fMaxFrameRate = config.fps as f32;
        params.iTemporalLayerNum = 1;
        params.iSpatialLayerNum = 1;
        params.uiIntraPeriod = gop_frames(&config);
        params.eSpsPpsIdStrategy = openh264_sys2::CONSTANT_ID;
        params.bEnableFrameSkip = false;
        params.iMultipleThreadIdc = threads as u16;
        params.iComplexityMode = openh264_sys2::MEDIUM_COMPLEXITY;
        params.iLoopFilterDisableIdc = 0;
        params.bEnableDenoise = false;
        params.bEnableLongTermReference = false;
        // The whole quantiser range, so low bitrates can be reached; left
        // unset, the library caps it well short of the top.
        params.iMinQp = MIN_QP;
        params.iMaxQp = MAX_QP;
        let layer = &mut params.sSpatialLayers[0];
        layer.iVideoWidth = width as c_int;
        layer.iVideoHeight = height as c_int;
        layer.fFrameRate = config.fps as f32;
        layer.iSpatialBitrate = bitrate;
        layer.iMaxSpatialBitrate = bitrate;
        layer.uiProfileIdc = openh264_sys2::PRO_BASELINE;
        if threads > 1 {
            layer.sSliceArgument.uiSliceMode = openh264_sys2::SM_FIXEDSLCNUM_SLICE;
            layer.sSliceArgument.uiSliceNum = threads as u32;
        } else {
            layer.sSliceArgument.uiSliceMode = openh264_sys2::SM_SINGLE_SLICE;
            layer.sSliceArgument.uiSliceNum = 1;
        }
        layer.bVideoSignalTypePresent = true;
        layer.bFullRange = false;
        layer.bColorDescriptionPresent = true;
        layer.uiColorPrimaries = PRIMARIES;
        layer.uiTransferCharacteristics = TRANSFER;
        layer.uiColorMatrix = MATRIX;

        let initialize = encoder
            .vtbl()
            .InitializeExt
            .ok_or_else(RawEncoder::missing)?;
        RawEncoder::check(
            unsafe { initialize(encoder.encoder, &params) },
            "the software encoder refused its settings",
        )?;
        encoder.initialised = true;
        let mut format = openh264_sys2::videoFormatI420 as c_int;
        RawEncoder::check(
            encoder.set_option(openh264_sys2::ENCODER_OPTION_DATAFORMAT, &mut format),
            "the software encoder refused I420 pictures",
        )?;
        Ok(Self {
            encoder,
            config,
            planes: I420::new(width, height),
            parameter_sets: ParameterSets::default(),
            keyframe_pending: false,
        })
    }
}

impl Encoder for SoftwareEncoder {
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
        self.planes.fill(frame)?;
        self.keyframe_pending |= keyframe;
        if self.keyframe_pending {
            let force = self
                .encoder
                .vtbl()
                .ForceIntraFrame
                .ok_or_else(RawEncoder::missing)?;
            // SAFETY: a plain call on the live, initialised encoder.
            unsafe { force(self.encoder.encoder, true) };
        }
        let (width, height) = (self.planes.width, self.planes.height);
        let half = (width / 2) as c_int;
        let source = SSourcePicture {
            iColorFormat: openh264_sys2::videoFormatI420 as c_int,
            iStride: [width as c_int, half, half, 0],
            // The encoder only reads the planes.
            pData: [
                self.planes.y.as_mut_ptr(),
                self.planes.u.as_mut_ptr(),
                self.planes.v.as_mut_ptr(),
                ptr::null_mut(),
            ],
            iPicWidth: width as c_int,
            iPicHeight: height as c_int,
            uiTimeStamp: (frame.timestamp_us / 1000) as i64,
            bPsnrY: false,
            bPsnrU: false,
            bPsnrV: false,
        };
        let encode = self
            .encoder
            .vtbl()
            .EncodeFrame
            .ok_or_else(RawEncoder::missing)?;
        RawEncoder::check(
            // SAFETY: the planes and `info` outlive the call.
            unsafe { encode(self.encoder.encoder, &source, &mut *self.encoder.info) },
            "the software encoder failed",
        )?;
        let idr = match self.encoder.info.eFrameType {
            openh264_sys2::videoFrameTypeIDR => true,
            openh264_sys2::videoFrameTypeSkip | openh264_sys2::videoFrameTypeInvalid => {
                return Ok(vec![]);
            }
            _ => false,
        };
        // SAFETY: `info` holds the result of the call just made.
        let data = unsafe { collect(&self.encoder.info) };
        if data.is_empty() {
            return Ok(vec![]);
        }
        if idr {
            self.keyframe_pending = false;
        }
        let data = self.parameter_sets.complete(data, idr);
        Ok(vec![EncodedFrame {
            keyframe: idr,
            data,
            timestamp_us: frame.timestamp_us,
        }])
    }

    fn set_bitrate(&mut self, bitrate_bps: u32) -> Result<(), CodecError> {
        if bitrate_bps == 0 {
            return Err("a bitrate of zero".into());
        }
        let mut info = openh264_sys2::SBitrateInfo {
            iLayer: openh264_sys2::SPATIAL_LAYER_ALL,
            iBitrate: bitrate_bps.min(i32::MAX as u32) as c_int,
        };
        // The ceiling first when going up, the target first when going down,
        // so the target never sits above the ceiling.
        let order = if bitrate_bps > self.config.bitrate_bps {
            [
                openh264_sys2::ENCODER_OPTION_MAX_BITRATE,
                openh264_sys2::ENCODER_OPTION_BITRATE,
            ]
        } else {
            [
                openh264_sys2::ENCODER_OPTION_BITRATE,
                openh264_sys2::ENCODER_OPTION_MAX_BITRATE,
            ]
        };
        for option in order {
            let status = self.encoder.set_option(option, &mut info);
            if status != 0 && option == openh264_sys2::ENCODER_OPTION_BITRATE {
                return Err(format!("the software encoder refused the bitrate ({status})").into());
            }
        }
        self.config.bitrate_bps = bitrate_bps;
        Ok(())
    }

    fn describe(&self) -> String {
        "software".to_owned()
    }

    fn is_hardware(&self) -> bool {
        false
    }
}

/// H.264 in, RGBA out, on the processor. Each call takes one access unit
/// and returns its picture straight away (no reordering delay: the streams
/// it takes have no B-frames).
///
/// After an error the decoder waits for the next keyframe and returns
/// `None` for the pictures in between; the caller should ask the sender for
/// a keyframe when it sees the error.
pub struct SoftwareDecoder {
    decoder: H264Decoder,
    waiting_for_keyframe: bool,
}

impl SoftwareDecoder {
    pub fn new() -> Result<Self, CodecError> {
        let decoder = H264Decoder::with_api_config(
            CodecLibrary::from_source(),
            DecoderConfig::new().flush_after_decode(Flush::NoFlush),
        )
        .map_err(|e| codec_error("the decoder did not start", e))?;
        Ok(Self {
            decoder,
            waiting_for_keyframe: true,
        })
    }
}

impl Decoder for SoftwareDecoder {
    fn decode(&mut self, annex_b: &[u8]) -> Result<Option<DecodedFrame>, CodecError> {
        let keyframe = remote_core::codec::is_keyframe(annex_b);
        if self.waiting_for_keyframe && !keyframe {
            // Parameter sets on their own still go in, so a keyframe that
            // follows them separately can be decoded.
            let parameters_only = nal_units(annex_b)
                .all(|nal| nal.first().is_some_and(|b| matches!(b & 0x1f, 7 | 8)));
            if !parameters_only {
                return Ok(None);
            }
        }
        let picture = match self.decoder.decode_with_options(
            annex_b,
            DecodeOptions::new().flush_after_decode(Flush::NoFlush),
        ) {
            Ok(picture) => picture,
            Err(e) => {
                self.waiting_for_keyframe = true;
                return Err(codec_error("the picture could not be decoded", e));
            }
        };
        let Some(picture) = picture else {
            return Ok(None);
        };
        if keyframe {
            self.waiting_for_keyframe = false;
        }
        let (width, height) = picture.dimensions();
        let (y_stride, uv_stride, _) = picture.strides();
        let mut rgba = vec![];
        color::i420_to_rgba(
            &I420View {
                width: width as u32,
                height: height as u32,
                y: picture.y(),
                y_stride: y_stride as u32,
                u: picture.u(),
                v: picture.v(),
                uv_stride: uv_stride as u32,
            },
            &mut rgba,
        )?;
        Ok(Some(DecodedFrame {
            width: width as u32,
            height: height as u32,
            rgba,
        }))
    }
}
