//! The native part of the RustEmuDroid Remote phone app: the connection to
//! a computer that shares its Android, the phone's hardware decoder drawing
//! the pictures straight onto the app's surface, the sound through the
//! phone's low-latency audio output, and the fingers and keys sent back.
//! The app's Java code calls in through [`android`]; everything else also
//! builds and is tested on the desktop.
pub mod client;
pub mod h264;
pub mod input;
pub mod qr;
pub mod sound;
pub mod store;

#[cfg(target_os = "android")]
mod android;

use remote_core::pairing::{LinkError, PairLink};

/// What the app tells the person about a link before connecting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkCheck {
    Good = 0,
    NotALink = 1,
    Damaged = 2,
    Expired = 3,
}

pub fn check_link(text: &str) -> (LinkCheck, Option<PairLink>) {
    match PairLink::parse(text) {
        Ok(link) if link.is_expired(std::time::SystemTime::now()) => (LinkCheck::Expired, None),
        Ok(link) => (LinkCheck::Good, Some(link)),
        Err(LinkError::NotALink) => (LinkCheck::NotALink, None),
        Err(_) => (LinkCheck::Damaged, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use remote_core::identity::Fingerprint;

    #[test]
    fn links_are_checked_before_connecting() {
        let link = |expires| {
            PairLink {
                address: "192.168.0.5:47800".parse().unwrap(),
                fingerprint: Fingerprint([1; 32]),
                secret: [2; 16],
                expires,
            }
            .to_url()
        };
        let good = link(u64::MAX / 2);
        assert_eq!(check_link(&good).0, LinkCheck::Good);
        assert!(check_link(&format!("  {good}\n")).1.is_some());
        assert_eq!(check_link(&link(1)).0, LinkCheck::Expired);
        assert_eq!(check_link("hello").0, LinkCheck::NotALink);
        assert_eq!(
            check_link(&good.replace("fp=", "fp=zz")).0,
            LinkCheck::Damaged
        );
    }
}
