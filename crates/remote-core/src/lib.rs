//! Remote play: the parts shared by the computer that runs Android (the
//! host) and the devices that show it (the clients). No user interface and
//! nothing tied to one desktop system lives here, so that every client can
//! use it.
pub mod clock;
pub mod codec;
pub mod identity;
pub mod jitter;
pub mod pairing;
pub mod proto;
pub mod rate;
pub mod session;
pub mod signaling;
pub mod stamp;
pub mod stats;
