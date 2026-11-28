//! Pairing a new device: the host opens a window with a one-time secret and
//! shows it as a link (and a QR code of it); the device that brings the
//! secret back over a connection to the pinned certificate is added to the
//! paired devices.
use crate::identity::Fingerprint;
use base64::Engine;
use std::{
    net::SocketAddr,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// How long a pairing link works.
pub const LIFETIME: Duration = Duration::from_secs(5 * 60);
/// Wrong secrets that close the window.
pub const MAX_FAILURES: u32 = 5;
/// Shortest time between two attempts that are counted separately: attempts
/// that come faster all count as failures.
pub const MIN_ATTEMPT_GAP: Duration = Duration::from_millis(500);
const SCHEME: &str = "rustemudroid://pair?";

/// A pairing link: where the host is, its certificate and the secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairLink {
    pub address: SocketAddr,
    pub fingerprint: Fingerprint,
    pub secret: [u8; 16],
    /// Unix seconds after which the host refuses the secret.
    pub expires: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkError {
    NotALink,
    Missing(&'static str),
    Invalid(&'static str),
}

impl std::fmt::Display for LinkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotALink => f.write_str("not a pairing link"),
            Self::Missing(field) => write!(f, "the link has no `{field}`"),
            Self::Invalid(field) => write!(f, "the link's `{field}` is not valid"),
        }
    }
}

impl std::error::Error for LinkError {}

fn b64() -> base64::engine::GeneralPurpose {
    base64::engine::general_purpose::URL_SAFE_NO_PAD
}

impl PairLink {
    pub fn to_url(&self) -> String {
        format!(
            "{SCHEME}a={}&fp={}&s={}&e={}",
            self.address,
            self.fingerprint.to_hex(),
            b64().encode(self.secret),
            self.expires
        )
        // An IPv6 address keeps its brackets and colons: they are allowed in
        // a query.
    }

    pub fn parse(text: &str) -> Result<Self, LinkError> {
        let query = text
            .trim()
            .strip_prefix(SCHEME)
            .ok_or(LinkError::NotALink)?;
        let mut fields = [None; 4];
        for pair in query.split('&') {
            let Some((key, value)) = pair.split_once('=') else {
                continue;
            };
            let index = match key {
                "a" => 0,
                "fp" => 1,
                "s" => 2,
                "e" => 3,
                _ => continue,
            };
            fields[index] = Some(value);
        }
        let [address, fingerprint, secret, expires] = fields;
        let address = address
            .ok_or(LinkError::Missing("a"))?
            .replace("%5B", "[")
            .replace("%5D", "]")
            .replace("%3A", ":");
        let address = address.parse().map_err(|_| LinkError::Invalid("a"))?;
        let fingerprint = Fingerprint::from_hex(fingerprint.ok_or(LinkError::Missing("fp"))?)
            .ok_or(LinkError::Invalid("fp"))?;
        let secret = b64()
            .decode(secret.ok_or(LinkError::Missing("s"))?)
            .ok()
            .and_then(|bytes| <[u8; 16]>::try_from(bytes).ok())
            .ok_or(LinkError::Invalid("s"))?;
        let expires = expires
            .ok_or(LinkError::Missing("e"))?
            .parse()
            .map_err(|_| LinkError::Invalid("e"))?;
        Ok(Self {
            address,
            fingerprint,
            secret,
            expires,
        })
    }

    /// Whether the host would still take the secret at `now`.
    pub fn is_expired(&self, now: SystemTime) -> bool {
        unix_seconds(now) > self.expires
    }
}

pub fn unix_seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Why a secret was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PairError {
    /// No window is open.
    Closed,
    Expired,
    /// The secret of this window was already used.
    Used,
    Wrong,
    /// Too many wrong secrets: the window is closed now.
    TooManyAttempts,
}

/// The host's pairing window.
pub struct PairingWindow {
    secret: [u8; 16],
    opened: SystemTime,
    used: bool,
    failures: u32,
    last_attempt: Option<SystemTime>,
}

impl PairingWindow {
    /// A window with a fresh random secret.
    pub fn open(now: SystemTime) -> Self {
        let mut secret = [0; 16];
        getrandom::fill(&mut secret).expect("the system has no random numbers");
        Self::with_secret(secret, now)
    }

    pub fn with_secret(secret: [u8; 16], now: SystemTime) -> Self {
        Self {
            secret,
            opened: now,
            used: false,
            failures: 0,
            last_attempt: None,
        }
    }

    pub fn secret(&self) -> [u8; 16] {
        self.secret
    }

    pub fn expires_at(&self) -> SystemTime {
        self.opened + LIFETIME
    }

    /// Time left at `now`; zero once expired.
    pub fn remaining(&self, now: SystemTime) -> Duration {
        self.expires_at()
            .duration_since(now)
            .unwrap_or(Duration::ZERO)
    }

    /// Whether the window still takes a secret.
    pub fn is_open(&self, now: SystemTime) -> bool {
        !self.used && self.failures < MAX_FAILURES && now < self.expires_at()
    }

    pub fn link(&self, address: SocketAddr, fingerprint: Fingerprint) -> PairLink {
        PairLink {
            address,
            fingerprint,
            secret: self.secret,
            expires: unix_seconds(self.expires_at()),
        }
    }

    /// Checks a secret a device sent. The right one works once.
    pub fn redeem(&mut self, secret: &[u8], now: SystemTime) -> Result<(), PairError> {
        if self.failures >= MAX_FAILURES {
            return Err(PairError::TooManyAttempts);
        }
        if self.used {
            return Err(PairError::Used);
        }
        if now >= self.expires_at() {
            return Err(PairError::Expired);
        }
        let hurried = self
            .last_attempt
            .and_then(|last| now.duration_since(last).ok())
            .is_some_and(|gap| gap < MIN_ATTEMPT_GAP);
        self.last_attempt = Some(now);
        if !hurried && constant_time_eq(secret, &self.secret) {
            self.used = true;
            return Ok(());
        }
        self.failures += 1;
        if self.failures >= MAX_FAILURES {
            Err(PairError::TooManyAttempts)
        } else {
            Err(PairError::Wrong)
        }
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Checks a secret against the window the host has, if any.
pub fn redeem(
    window: &mut Option<PairingWindow>,
    secret: &[u8],
    now: SystemTime,
) -> Result<(), PairError> {
    let Some(open) = window else {
        return Err(PairError::Closed);
    };
    let result = open.redeem(secret, now);
    if !open.is_open(now) {
        *window = None;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(1_800_000_000 + seconds)
    }

    #[test]
    fn the_secret_works_once() {
        let mut window = PairingWindow::with_secret([7; 16], at(0));
        assert_eq!(window.redeem(&[7; 16], at(1)), Ok(()));
        assert_eq!(window.redeem(&[7; 16], at(2)), Err(PairError::Used));
        assert!(!window.is_open(at(2)));
    }

    #[test]
    fn the_secret_expires_after_five_minutes() {
        let mut window = PairingWindow::with_secret([7; 16], at(0));
        assert!(window.is_open(at(299)));
        assert_eq!(window.remaining(at(240)), Duration::from_secs(60));
        assert_eq!(window.redeem(&[7; 16], at(300)), Err(PairError::Expired));
        assert_eq!(window.remaining(at(400)), Duration::ZERO);
    }

    #[test]
    fn wrong_secrets_close_the_window() {
        let mut window = Some(PairingWindow::with_secret([7; 16], at(0)));
        for i in 0..MAX_FAILURES - 1 {
            assert_eq!(
                redeem(&mut window, &[8; 16], at(i as u64 + 1)),
                Err(PairError::Wrong)
            );
        }
        assert_eq!(
            redeem(&mut window, &[8; 16], at(10)),
            Err(PairError::TooManyAttempts)
        );
        assert!(window.is_none());
        // Even the right secret is refused now.
        assert_eq!(
            redeem(&mut window, &[7; 16], at(11)),
            Err(PairError::Closed)
        );
    }

    #[test]
    fn hurried_attempts_count_as_failures_even_when_right() {
        let mut window = PairingWindow::with_secret([7; 16], at(0));
        assert_eq!(window.redeem(&[1; 16], at(1)), Err(PairError::Wrong));
        let soon = at(1) + Duration::from_millis(100);
        assert_eq!(window.redeem(&[7; 16], soon), Err(PairError::Wrong));
        assert_eq!(window.redeem(&[7; 16], at(3)), Ok(()));
    }

    #[test]
    fn a_short_secret_is_wrong() {
        let mut window = PairingWindow::with_secret([7; 16], at(0));
        assert_eq!(window.redeem(&[7; 15], at(1)), Err(PairError::Wrong));
    }

    #[test]
    fn fresh_windows_have_different_secrets() {
        assert_ne!(
            PairingWindow::open(at(0)).secret(),
            PairingWindow::open(at(0)).secret()
        );
    }

    #[test]
    fn the_link_reads_back() {
        let window = PairingWindow::with_secret([0xab; 16], at(0));
        let fp = Fingerprint::of(b"host");
        for address in ["192.168.1.20:47800", "[fd00::5]:47800"] {
            let link = window.link(address.parse().unwrap(), fp);
            let url = link.to_url();
            assert!(url.starts_with("rustemudroid://pair?a="), "{url}");
            assert_eq!(PairLink::parse(&url), Ok(link.clone()));
            assert!(!link.is_expired(at(299)));
            assert!(link.is_expired(at(301)));
        }
    }

    #[test]
    fn broken_links_say_what_is_wrong() {
        let good = PairingWindow::with_secret([1; 16], at(0))
            .link("10.0.0.2:1".parse().unwrap(), Fingerprint::of(b"x"))
            .to_url();
        assert_eq!(PairLink::parse("https://x"), Err(LinkError::NotALink));
        assert_eq!(
            PairLink::parse(&good.replace("a=10.0.0.2:1", "a=nowhere")),
            Err(LinkError::Invalid("a"))
        );
        assert_eq!(
            PairLink::parse(&good.replace("&e=", "&x=")),
            Err(LinkError::Missing("e"))
        );
        let short = good.replace(&b64().encode([1u8; 16]), &b64().encode([1u8; 8]));
        assert_eq!(PairLink::parse(&short), Err(LinkError::Invalid("s")));
        assert_eq!(
            PairLink::parse(&good.replace("fp=", "fp=00")),
            Err(LinkError::Invalid("fp"))
        );
        // Percent-encoded brackets of an IPv6 address are understood.
        let v6 = PairingWindow::with_secret([1; 16], at(0))
            .link("[fd00::1]:9".parse().unwrap(), Fingerprint::of(b"x"));
        let encoded = v6.to_url().replace("[fd00::1]", "%5Bfd00%3A%3A1%5D");
        assert_eq!(PairLink::parse(&encoded), Ok(v6));
    }
}
