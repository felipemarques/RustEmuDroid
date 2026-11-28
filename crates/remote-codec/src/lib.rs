//! The H.264 video encoders and the desktop decoder for remote play.
//!
//! - [`open_encoder`] gives the graphics card's encoder (Windows, through the
//!   system's media framework) or the software encoder, which is built from
//!   source with RustEmuDroid and runs everywhere.
//! - [`open_decoder`] gives the software decoder: Annex B in, RGBA out.
//!
//! - On Windows, [`capture`] gives a window's pictures on the graphics card,
//!   for the hardware encoder to take as textures.
//!
//! All of them use the same colour description (see [`color`]), so pictures
//! come back with the colours they went in with. Pictures with an odd width
//! or height lose their last column or row ([`color::encoded_size`]).
use std::sync::OnceLock;

use remote_core::codec::{CodecError, Decoder, Encoder, EncoderChoice, EncoderConfig};

pub mod audio;
#[cfg(windows)]
pub mod capture;
pub mod color;
#[cfg(windows)]
mod hardware;
mod params;
mod software;

#[cfg(windows)]
pub use hardware::HardwareEncoder;
pub use params::parameter_sets_lead;
pub use software::{SoftwareDecoder, SoftwareEncoder};

/// Opens an encoder on the system's first graphics adapter; see
/// [`open_encoder_on`].
pub fn open_encoder(
    choice: EncoderChoice,
    config: EncoderConfig,
) -> Result<Box<dyn Encoder>, CodecError> {
    open_encoder_on(choice, config, None)
}

/// Opens an encoder. `Auto` takes the graphics card's encoder when one
/// opens with `config` and the software encoder otherwise. `adapter` picks
/// the graphics adapter for the hardware encoder: the first one whose
/// description contains it (ignoring case), or the system's first adapter
/// for `None`; the software encoder ignores it. `describe()` on the result
/// says which encoder it is: "software", or "hardware (<adapter>)".
pub fn open_encoder_on(
    choice: EncoderChoice,
    config: EncoderConfig,
    adapter: Option<&str>,
) -> Result<Box<dyn Encoder>, CodecError> {
    match choice {
        EncoderChoice::Software => Ok(Box::new(SoftwareEncoder::new(config)?)),
        EncoderChoice::Hardware => open_hardware(config, adapter),
        EncoderChoice::Auto => match open_hardware(config, adapter) {
            Ok(encoder) => Ok(encoder),
            Err(_) => Ok(Box::new(SoftwareEncoder::new(config)?)),
        },
    }
}

#[cfg(windows)]
fn open_hardware(
    config: EncoderConfig,
    adapter: Option<&str>,
) -> Result<Box<dyn Encoder>, CodecError> {
    Ok(Box::new(HardwareEncoder::new_on(config, adapter)?))
}

#[cfg(not(windows))]
fn open_hardware(
    _config: EncoderConfig,
    _adapter: Option<&str>,
) -> Result<Box<dyn Encoder>, CodecError> {
    Err("RustEmuDroid has no hardware encoder support on this system".into())
}

/// Opens the decoder for pictures from any of the encoders.
pub fn open_decoder() -> Result<Box<dyn Decoder>, CodecError> {
    Ok(Box::new(SoftwareDecoder::new()?))
}

/// Whether a hardware encoder opens on the system's first graphics adapter.
/// The first call opens one briefly (a 1280x720 stream) and the answer is
/// kept for the process.
pub fn hardware_encoder_available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| {
        open_hardware(
            EncoderConfig {
                width: 1280,
                height: 720,
                fps: 30,
                bitrate_bps: 4_000_000,
                keyframe_interval: std::time::Duration::from_secs(2),
            },
            None,
        )
        .is_ok()
    })
}
