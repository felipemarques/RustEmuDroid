//! What the app keeps in its private folder: its own certificate and the
//! computers it is paired with. Android gives each app a folder no other app
//! can read, so the files need no further protection.
use remote_core::identity::{Fingerprint, Identity};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    net::SocketAddr,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const IDENTITY: &str = "identity.pem";
const HOSTS: &str = "hosts.json";
/// The most computers kept; the least recently used goes first.
const MAX_HOSTS: usize = 16;

/// A computer this phone is paired with.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedHost {
    pub name: String,
    pub address: String,
    pub fingerprint: String,
    pub last_used: u64,
}

impl SavedHost {
    pub fn address(&self) -> Option<SocketAddr> {
        self.address.parse().ok()
    }

    pub fn fingerprint(&self) -> Option<Fingerprint> {
        Fingerprint::from_hex(&self.fingerprint)
    }
}

pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Replaces `path` in one step, so that a crash never leaves half a file.
fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let partial = path.with_extension("partial");
    fs::write(&partial, bytes)?;
    fs::rename(&partial, path)
}

/// The phone's certificate, made on first use.
pub fn identity(directory: &Path, name: &str) -> io::Result<Identity> {
    let path = directory.join(IDENTITY);
    if let Ok(text) = fs::read_to_string(&path)
        && let Ok(identity) = Identity::from_pem(&text)
    {
        return Ok(identity);
    }
    let identity = Identity::generate(name).map_err(|e| io::Error::other(e.to_string()))?;
    write_whole(&path, identity.to_pem().as_bytes())?;
    Ok(identity)
}

fn hosts_file(directory: &Path) -> PathBuf {
    directory.join(HOSTS)
}

/// The paired computers, most recently used first.
pub fn load_hosts(directory: &Path) -> Vec<SavedHost> {
    let mut hosts: Vec<SavedHost> = fs::read(hosts_file(directory))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    hosts.sort_by(|a, b| b.last_used.cmp(&a.last_used));
    hosts
}

/// Adds or refreshes a computer, known by its certificate.
pub fn save_host(directory: &Path, host: SavedHost) -> io::Result<Vec<SavedHost>> {
    let mut hosts = load_hosts(directory);
    hosts.retain(|h| h.fingerprint != host.fingerprint);
    hosts.insert(0, host);
    hosts.truncate(MAX_HOSTS);
    write_whole(
        &hosts_file(directory),
        &serde_json::to_vec_pretty(&hosts).map_err(io::Error::other)?,
    )?;
    Ok(hosts)
}

pub fn forget_host(directory: &Path, fingerprint: &str) -> io::Result<Vec<SavedHost>> {
    let mut hosts = load_hosts(directory);
    hosts.retain(|h| h.fingerprint != fingerprint);
    write_whole(
        &hosts_file(directory),
        &serde_json::to_vec_pretty(&hosts).map_err(io::Error::other)?,
    )?;
    Ok(hosts)
}

/// A name from the other side, safe to show: printable and not too long.
pub fn clean_name(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).take(64).collect();
    let name = name.trim();
    if name.is_empty() {
        "RustEmuDroid".into()
    } else {
        name.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "rustemudroid-remote-android-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn the_identity_is_made_once_and_kept() {
        let dir = folder("identity");
        let first = identity(&dir, "Phone").unwrap();
        let again = identity(&dir, "Phone").unwrap();
        assert_eq!(first.fingerprint(), again.fingerprint());
        // A damaged file gives a new identity instead of an error.
        fs::write(dir.join(IDENTITY), "not a certificate").unwrap();
        let fresh = identity(&dir, "Phone").unwrap();
        assert_ne!(fresh.fingerprint(), first.fingerprint());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn hosts_are_kept_newest_first_one_per_certificate() {
        let dir = folder("hosts");
        assert!(load_hosts(&dir).is_empty());
        let host = |name: &str, fp: char, when| SavedHost {
            name: name.into(),
            address: "192.168.1.20:47800".into(),
            fingerprint: fp.to_string().repeat(64),
            last_used: when,
        };
        save_host(&dir, host("A", 'a', 10)).unwrap();
        save_host(&dir, host("B", 'b', 20)).unwrap();
        let hosts = save_host(&dir, host("A again", 'a', 30)).unwrap();
        assert_eq!(hosts.len(), 2);
        assert_eq!(load_hosts(&dir)[0].name, "A again");
        assert!(load_hosts(&dir)[0].fingerprint().is_some());
        assert!(load_hosts(&dir)[0].address().is_some());
        let hosts = forget_host(&dir, &"a".repeat(64)).unwrap();
        assert_eq!(hosts.len(), 1);
        assert_eq!(load_hosts(&dir)[0].name, "B");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn names_from_the_network_are_cleaned() {
        assert_eq!(clean_name("  Living room\u{7}PC "), "Living roomPC");
        assert_eq!(clean_name("\n"), "RustEmuDroid");
        assert_eq!(clean_name(&"x".repeat(100)).len(), 64);
    }
}
