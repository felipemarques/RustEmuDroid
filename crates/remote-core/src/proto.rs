//! The `remote.v1` messages. [`Message`] travels on the session's reliable
//! data channel, [`Signal`] on the signaling WebSocket before and during a
//! session. Both are protocol buffers, defined here by hand.
use prost::{Message as _, Oneof};

/// The version a host and a client speak; [`Hello::protocol`] carries it.
pub const PROTOCOL: u32 = 1;
/// The label of the data channel.
pub const CHANNEL: &str = "remote.v1";

/// One message on the data channel.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Message {
    #[prost(oneof = "Body", tags = "1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13")]
    pub body: Option<Body>,
}

#[derive(Clone, PartialEq, Oneof)]
pub enum Body {
    #[prost(message, tag = "1")]
    Hello(Hello),
    #[prost(message, tag = "2")]
    Touch(Touch),
    #[prost(message, tag = "3")]
    Key(Key),
    #[prost(message, tag = "4")]
    Text(Text),
    #[prost(message, tag = "5")]
    Wheel(Wheel),
    #[prost(message, tag = "6")]
    Gamepad(Gamepad),
    #[prost(message, tag = "7")]
    Scheme(Scheme),
    #[prost(message, tag = "8")]
    Quality(Quality),
    #[prost(message, tag = "9")]
    Ping(Ping),
    #[prost(message, tag = "10")]
    Pong(Pong),
    #[prost(message, tag = "11")]
    Stats(Stats),
    #[prost(message, tag = "12")]
    FrameStamp(FrameStamp),
    #[prost(message, tag = "13")]
    Keyframe(Keyframe),
}

impl Message {
    pub fn new(body: Body) -> Self {
        Self { body: Some(body) }
    }
    pub fn to_bytes(&self) -> Vec<u8> {
        self.encode_to_vec()
    }
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, prost::DecodeError> {
        Self::decode(bytes)
    }
}

/// Sent by each side once the channel opens.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Hello {
    #[prost(uint32, tag = "1")]
    pub protocol: u32,
    /// The name the device shows for itself.
    #[prost(string, tag = "2")]
    pub name: String,
    /// Host to client: whether its touches and keys reach Android.
    #[prost(bool, tag = "3")]
    pub can_control: bool,
}

/// The contacts that changed, positions 0 to 1 on each axis of the Android
/// screen as shown, from its top left corner.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Touch {
    #[prost(message, repeated, tag = "1")]
    pub contacts: Vec<Contact>,
}

#[derive(Clone, Copy, PartialEq, prost::Message)]
pub struct Contact {
    /// Stays the same while the finger is down; 0 to 15.
    #[prost(uint32, tag = "1")]
    pub id: u32,
    #[prost(float, tag = "2")]
    pub x: f32,
    #[prost(float, tag = "3")]
    pub y: f32,
    /// False lifts the finger.
    #[prost(bool, tag = "4")]
    pub down: bool,
}

/// A key by the name the engine knows it ("KeyA", "Enter", "Shift"...).
#[derive(Clone, PartialEq, prost::Message)]
pub struct Key {
    #[prost(string, tag = "1")]
    pub key: String,
    #[prost(enumeration = "KeyEvent", tag = "2")]
    pub event: i32,
}

/// The engine's `KeyboardEvent.KeyEventType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, prost::Enumeration)]
#[repr(i32)]
pub enum KeyEvent {
    Down = 0,
    Up = 1,
    Press = 2,
}

#[derive(Clone, PartialEq, prost::Message)]
pub struct Text {
    #[prost(string, tag = "1")]
    pub text: String,
}

/// A scroll, in fractions of the screen's width and height (positive:
/// content moves left and up), where the pointer is: `x` and `y` from 0 to
/// 1 like a contact (the centre when both are 0).
#[derive(Clone, PartialEq, prost::Message)]
pub struct Wheel {
    #[prost(float, tag = "1")]
    pub dx: f32,
    #[prost(float, tag = "2")]
    pub dy: f32,
    #[prost(float, tag = "3")]
    pub x: f32,
    #[prost(float, tag = "4")]
    pub y: f32,
}

/// The state of a gamepad: pressed buttons as bits and the axes from -1 to 1.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Gamepad {
    #[prost(uint32, tag = "1")]
    pub index: u32,
    #[prost(uint32, tag = "2")]
    pub buttons: u32,
    #[prost(float, repeated, tag = "3")]
    pub axes: Vec<f32>,
}

/// Host to client: the control schemes of the host's games and the game in
/// front, so that the client maps its keys the way the host does.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Scheme {
    /// The host's control file, as JSON; empty when there is none.
    #[prost(string, tag = "1")]
    pub controls: String,
    /// The Android package in front.
    #[prost(string, optional, tag = "2")]
    pub package: Option<String>,
}

/// Client to host: the most the client wants to receive.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Quality {
    #[prost(uint32, tag = "1")]
    pub max_height: u32,
    #[prost(uint32, tag = "2")]
    pub max_fps: u32,
    #[prost(uint32, tag = "3")]
    pub max_bitrate_kbps: u32,
}

/// For the clock offset and the round trip, in Unix microseconds.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Ping {
    #[prost(uint64, tag = "1")]
    pub id: u64,
    #[prost(uint64, tag = "2")]
    pub sent_us: u64,
}

#[derive(Clone, PartialEq, prost::Message)]
pub struct Pong {
    #[prost(uint64, tag = "1")]
    pub id: u64,
    /// The [`Ping::sent_us`] it answers.
    #[prost(uint64, tag = "2")]
    pub ping_sent_us: u64,
    /// The answering side's clock when it answered.
    #[prost(uint64, tag = "3")]
    pub answered_us: u64,
}

/// What each side measured over the last second.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Stats {
    #[prost(uint32, tag = "1")]
    pub width: u32,
    #[prost(uint32, tag = "2")]
    pub height: u32,
    /// Frames per second, times 100.
    #[prost(uint32, tag = "3")]
    pub fps_centi: u32,
    #[prost(uint32, tag = "4")]
    pub bitrate_kbps: u32,
    #[prost(string, tag = "5")]
    pub encoder: String,
    /// Client to host: from the engine's timestamp to the picture on the
    /// screen, median and 95th percentile, microseconds.
    #[prost(uint32, tag = "6")]
    pub latency_p50_us: u32,
    #[prost(uint32, tag = "7")]
    pub latency_p95_us: u32,
    #[prost(uint32, tag = "8")]
    pub rtt_us: u32,
}

/// Host to client, one per video frame: when the frame was made and how
/// long its way through the host took, so that the client can tell the
/// whole latency. Times are the host's Unix microseconds.
#[derive(Clone, Copy, PartialEq, prost::Message)]
pub struct FrameStamp {
    /// The RTP timestamp the frame carries.
    #[prost(uint32, tag = "1")]
    pub rtp_ts: u32,
    /// The engine's timestamp of the frame.
    #[prost(uint64, tag = "2")]
    pub timestamp_us: u64,
    /// The engine's sequence number of the frame.
    #[prost(uint32, tag = "3")]
    pub seq: u32,
    /// The host had the pixels.
    #[prost(uint64, tag = "4")]
    pub received_us: u64,
    /// The host had the compressed frame and handed it to the network.
    #[prost(uint64, tag = "5")]
    pub sent_us: u64,
    #[prost(bool, tag = "6")]
    pub keyframe: bool,
}

/// Client to host: the next frame should be a keyframe.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Keyframe {}

/// One message on the signaling WebSocket.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Signal {
    #[prost(oneof = "SignalBody", tags = "1, 2, 3, 4, 5, 6")]
    pub body: Option<SignalBody>,
}

#[derive(Clone, PartialEq, Oneof)]
pub enum SignalBody {
    #[prost(message, tag = "1")]
    Join(Join),
    #[prost(message, tag = "2")]
    Welcome(Welcome),
    #[prost(message, tag = "3")]
    Refused(Refused),
    #[prost(message, tag = "4")]
    Offer(Sdp),
    #[prost(message, tag = "5")]
    Answer(Sdp),
    #[prost(message, tag = "6")]
    Bye(Bye),
}

impl Signal {
    pub fn new(body: SignalBody) -> Self {
        Self { body: Some(body) }
    }
    pub fn to_bytes(&self) -> Vec<u8> {
        self.encode_to_vec()
    }
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, prost::DecodeError> {
        Self::decode(bytes)
    }
}

/// The client's first message.
#[derive(Clone, PartialEq, prost::Message)]
pub struct Join {
    #[prost(uint32, tag = "1")]
    pub protocol: u32,
    #[prost(string, tag = "2")]
    pub name: String,
    /// The one-time secret of a pairing link, for a device that is not
    /// paired yet.
    #[prost(bytes = "vec", optional, tag = "3")]
    pub secret: Option<Vec<u8>>,
}

#[derive(Clone, PartialEq, prost::Message)]
pub struct Welcome {
    /// The host's name for the device.
    #[prost(string, tag = "1")]
    pub device_id: String,
    #[prost(string, tag = "2")]
    pub host_name: String,
    #[prost(bool, tag = "3")]
    pub can_control: bool,
}

#[derive(Clone, PartialEq, prost::Message)]
pub struct Refused {
    #[prost(enumeration = "RefusedReason", tag = "1")]
    pub reason: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, prost::Enumeration)]
#[repr(i32)]
pub enum RefusedReason {
    /// Neither paired nor holding a valid pairing secret.
    NotPaired = 0,
    /// The pairing secret was used, expired or wrong.
    PairingFailed = 1,
    /// Too many wrong secrets: the pairing window closed.
    TooManyAttempts = 2,
    /// Another protocol version.
    Protocol = 3,
    /// The host can not take another session now.
    Busy = 4,
    /// The device was removed from the paired devices.
    Revoked = 5,
}

#[derive(Clone, PartialEq, prost::Message)]
pub struct Sdp {
    #[prost(string, tag = "1")]
    pub sdp: String,
}

#[derive(Clone, PartialEq, prost::Message)]
pub struct Bye {}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(message: Message) {
        let bytes = message.to_bytes();
        assert_eq!(Message::from_bytes(&bytes).unwrap(), message);
    }

    #[test]
    fn every_data_message_survives_a_round_trip() {
        round_trip(Message::new(Body::Hello(Hello {
            protocol: PROTOCOL,
            name: "Phone".into(),
            can_control: true,
        })));
        round_trip(Message::new(Body::Touch(Touch {
            contacts: vec![
                Contact {
                    id: 0,
                    x: 0.25,
                    y: 0.75,
                    down: true,
                },
                Contact {
                    id: 3,
                    x: 1.0,
                    y: 0.0,
                    down: false,
                },
            ],
        })));
        round_trip(Message::new(Body::Key(Key {
            key: "KeyW".into(),
            event: KeyEvent::Up as i32,
        })));
        round_trip(Message::new(Body::Text(Text {
            text: "olá".into()
        })));
        round_trip(Message::new(Body::Wheel(Wheel {
            dx: 0.0,
            dy: -0.5,
            x: 0.25,
            y: 0.75,
        })));
        round_trip(Message::new(Body::Gamepad(Gamepad {
            index: 1,
            buttons: 0b101,
            axes: vec![0.5, -1.0],
        })));
        round_trip(Message::new(Body::Scheme(Scheme {
            controls: "{}".into(),
            package: Some("org.game".into()),
        })));
        round_trip(Message::new(Body::Quality(Quality {
            max_height: 720,
            max_fps: 60,
            max_bitrate_kbps: 6000,
        })));
        round_trip(Message::new(Body::Ping(Ping { id: 7, sent_us: 9 })));
        round_trip(Message::new(Body::Pong(Pong {
            id: 7,
            ping_sent_us: 9,
            answered_us: 12,
        })));
        round_trip(Message::new(Body::Stats(Stats {
            width: 1920,
            height: 1080,
            fps_centi: 5990,
            bitrate_kbps: 12_000,
            encoder: "hardware".into(),
            latency_p50_us: 30_000,
            latency_p95_us: 45_000,
            rtt_us: 900,
        })));
        round_trip(Message::new(Body::FrameStamp(FrameStamp {
            rtp_ts: u32::MAX,
            timestamp_us: 1 << 60,
            seq: 4,
            received_us: 5,
            sent_us: 6,
            keyframe: true,
        })));
        round_trip(Message::new(Body::Keyframe(Keyframe {})));
    }

    #[test]
    fn every_signal_survives_a_round_trip() {
        for body in [
            SignalBody::Join(Join {
                protocol: PROTOCOL,
                name: "Laptop".into(),
                secret: Some(vec![1; 16]),
            }),
            SignalBody::Join(Join {
                protocol: PROTOCOL,
                name: "Laptop".into(),
                secret: None,
            }),
            SignalBody::Welcome(Welcome {
                device_id: "d1".into(),
                host_name: "PC".into(),
                can_control: false,
            }),
            SignalBody::Refused(Refused {
                reason: RefusedReason::Revoked as i32,
            }),
            SignalBody::Offer(Sdp { sdp: "v=0".into() }),
            SignalBody::Answer(Sdp { sdp: "v=0".into() }),
            SignalBody::Bye(Bye {}),
        ] {
            let signal = Signal::new(body);
            assert_eq!(Signal::from_bytes(&signal.to_bytes()).unwrap(), signal);
        }
    }

    #[test]
    fn garbage_is_an_error_not_a_panic() {
        assert!(Message::from_bytes(&[0xff, 0xff, 0xff]).is_err());
        assert_eq!(Message::from_bytes(&[]).unwrap().body, None);
    }
}
