//! What remote play keeps on disk, under `<state>/remote/`:
//!
//! * `identity.pem`: this installation's certificate and private key, used
//!   as the host's certificate and as the client's. Only the user can read it.
//! * `devices.json`: the devices paired with this host.
//! * `hosts.json`: the hosts this installation connects to as a client.
use remote_core::identity::{Fingerprint, Identity};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

pub(crate) const IDENTITY: &str = "identity.pem";
pub(crate) const DEVICES: &str = "devices.json";
pub(crate) const HOSTS: &str = "hosts.json";

/// `<state>/remote`.
pub(crate) fn directory(state: &Path) -> PathBuf {
    state.join("remote")
}

pub(crate) fn unix_now() -> u64 {
    remote_core::pairing::unix_seconds(SystemTime::now())
}

/// Writes `bytes` to `path` through a temporary file that only the user can
/// read, then moves it in place.
pub(crate) fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let directory = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(directory)?;
    let temporary = path.with_extension("new");
    let _ = fs::remove_file(&temporary);
    {
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temporary)?;
        use std::io::Write;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    #[cfg(windows)]
    if let Err(error) = only_the_user(&temporary) {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    fs::rename(&temporary, path)
}

/// Replaces the file's access list with one entry: full access for the
/// user this process runs as, nothing inherited.
#[cfg(windows)]
fn only_the_user(path: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::{
        Foundation::{CloseHandle, ERROR_SUCCESS, GENERIC_ALL, HANDLE, LocalFree},
        Security::{
            ACL,
            Authorization::{
                EXPLICIT_ACCESS_W, SE_FILE_OBJECT, SET_ACCESS, SetEntriesInAclW,
                SetNamedSecurityInfoW, TRUSTEE_IS_SID, TRUSTEE_IS_USER, TRUSTEE_W,
            },
            DACL_SECURITY_INFORMATION, GetTokenInformation, NO_INHERITANCE,
            PROTECTED_DACL_SECURITY_INFORMATION, TOKEN_QUERY, TOKEN_USER, TokenUser,
        },
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut length = 0u32;
        GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut length);
        let mut buffer = vec![0u64; (length as usize).div_ceil(8).max(1)];
        let ok = GetTokenInformation(
            token,
            TokenUser,
            buffer.as_mut_ptr().cast(),
            length,
            &mut length,
        );
        CloseHandle(token);
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let user = &*(buffer.as_ptr() as *const TOKEN_USER);
        let access = EXPLICIT_ACCESS_W {
            grfAccessPermissions: GENERIC_ALL,
            grfAccessMode: SET_ACCESS,
            grfInheritance: NO_INHERITANCE,
            Trustee: TRUSTEE_W {
                TrusteeForm: TRUSTEE_IS_SID,
                TrusteeType: TRUSTEE_IS_USER,
                ptstrName: user.User.Sid.cast(),
                ..Default::default()
            },
        };
        let mut acl: *mut ACL = std::ptr::null_mut();
        let status = SetEntriesInAclW(1, &access, std::ptr::null(), &mut acl);
        if status != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(status as i32));
        }
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let status = SetNamedSecurityInfoW(
            wide.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            acl,
            std::ptr::null(),
        );
        LocalFree(acl.cast());
        if status != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(status as i32));
        }
    }
    Ok(())
}

/// This installation's identity; made and saved on first use.
pub(crate) fn identity(directory: &Path, name: &str) -> io::Result<Identity> {
    let path = directory.join(IDENTITY);
    match fs::read_to_string(&path) {
        Ok(text) => Identity::from_pem(&text).map_err(|e| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{}: {e}", path.display()),
            )
        }),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let identity = Identity::generate(name).map_err(io::Error::other)?;
            write_private(&path, identity.to_pem().as_bytes())?;
            Ok(identity)
        }
        Err(error) => Err(error),
    }
}

/// A device paired with this host.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Device {
    /// The first characters of the fingerprint.
    pub id: String,
    pub name: String,
    pub fingerprint: String,
    /// Its touches and keys reach Android; otherwise it only watches.
    pub can_control: bool,
    pub paired: u64,
    #[serde(default)]
    pub last_seen: Option<u64>,
}

#[derive(Default, Serialize, Deserialize)]
struct DeviceFile {
    version: u32,
    devices: Vec<Device>,
}

/// The paired devices and where they are kept.
pub(crate) struct Devices {
    path: PathBuf,
    list: Vec<Device>,
}

impl Devices {
    /// Reads `devices.json` in `directory`. A missing file is an empty list;
    /// an unreadable one is too, and is kept aside as `devices.json.broken`
    /// on the next change instead of being overwritten.
    pub(crate) fn load(directory: &Path) -> Self {
        let path = directory.join(DEVICES);
        let list = fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<DeviceFile>(&bytes).ok())
            .map(|file| file.devices)
            .unwrap_or_default();
        Self { path, list }
    }

    pub(crate) fn list(&self) -> &[Device] {
        &self.list
    }

    /// When the file last changed, if it exists.
    pub(crate) fn modified(&self) -> Option<SystemTime> {
        fs::metadata(&self.path).and_then(|m| m.modified()).ok()
    }

    /// Reads the file again (another process may have changed it).
    pub(crate) fn reload(&mut self) {
        let directory = self.path.parent().unwrap_or(Path::new(".")).to_owned();
        *self = Self::load(&directory);
    }

    pub(crate) fn find(&self, fingerprint: &Fingerprint) -> Option<&Device> {
        let hex = fingerprint.to_hex();
        self.list.iter().find(|d| d.fingerprint == hex)
    }

    fn save(&self) -> io::Result<()> {
        if self.path.exists()
            && fs::read(&self.path)
                .ok()
                .and_then(|bytes| serde_json::from_slice::<DeviceFile>(&bytes).ok())
                .is_none()
        {
            let _ = fs::rename(&self.path, self.path.with_extension("json.broken"));
        }
        let file = DeviceFile {
            version: 1,
            devices: self.list.clone(),
        };
        write_private(
            &self.path,
            &serde_json::to_vec_pretty(&file).map_err(io::Error::other)?,
        )
    }

    /// Adds a device that just brought the pairing secret, allowed to control.
    pub(crate) fn add(&mut self, fingerprint: &Fingerprint, name: &str) -> io::Result<Device> {
        let now = unix_now();
        let device = Device {
            id: fingerprint.short_id(),
            name: clean_name(name),
            fingerprint: fingerprint.to_hex(),
            can_control: true,
            paired: now,
            last_seen: Some(now),
        };
        self.list.retain(|d| d.fingerprint != device.fingerprint);
        self.list.push(device.clone());
        self.save()?;
        Ok(device)
    }

    /// Removes a device; it can come back only by pairing again.
    pub(crate) fn revoke(&mut self, id: &str) -> io::Result<Option<Device>> {
        let Some(index) = self.list.iter().position(|d| d.id == id) else {
            return Ok(None);
        };
        let device = self.list.remove(index);
        self.save()?;
        Ok(Some(device))
    }

    pub(crate) fn set_can_control(&mut self, id: &str, can_control: bool) -> io::Result<bool> {
        let Some(device) = self.list.iter_mut().find(|d| d.id == id) else {
            return Ok(false);
        };
        device.can_control = can_control;
        self.save()?;
        Ok(true)
    }

    /// A paired device connected again.
    pub(crate) fn seen(&mut self, fingerprint: &Fingerprint) {
        let hex = fingerprint.to_hex();
        if let Some(device) = self.list.iter_mut().find(|d| d.fingerprint == hex) {
            device.last_seen = Some(unix_now());
            let _ = self.save();
        }
    }
}

/// A name as another device sent it, made safe to show and to keep.
pub(crate) fn clean_name(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).take(64).collect();
    let name = name.trim();
    if name.is_empty() {
        "?".into()
    } else {
        name.into()
    }
}

/// A host this installation has connected to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SavedHost {
    pub name: String,
    pub address: String,
    pub fingerprint: String,
    pub last_used: u64,
}

pub(crate) fn load_hosts(directory: &Path) -> Vec<SavedHost> {
    fs::read(directory.join(HOSTS))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Remembers `host`, replacing an earlier entry with its fingerprint; the
/// most recent first.
pub(crate) fn save_host(directory: &Path, host: SavedHost) -> io::Result<Vec<SavedHost>> {
    let mut hosts = load_hosts(directory);
    hosts.retain(|h| h.fingerprint != host.fingerprint);
    hosts.insert(0, host);
    hosts.truncate(32);
    write_private(
        &directory.join(HOSTS),
        &serde_json::to_vec_pretty(&hosts).map_err(io::Error::other)?,
    )?;
    Ok(hosts)
}

pub(crate) fn forget_host(directory: &Path, fingerprint: &str) -> io::Result<Vec<SavedHost>> {
    let mut hosts = load_hosts(directory);
    hosts.retain(|h| h.fingerprint != fingerprint);
    write_private(
        &directory.join(HOSTS),
        &serde_json::to_vec_pretty(&hosts).map_err(io::Error::other)?,
    )?;
    Ok(hosts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_identity_is_made_once_and_kept() {
        let temp = tempfile::tempdir().unwrap();
        let directory = temp.path().join("remote");
        let first = identity(&directory, "PC").unwrap();
        let again = identity(&directory, "PC").unwrap();
        assert_eq!(first.fingerprint(), again.fingerprint());
        assert!(!directory.join("identity.new").exists());
        fs::write(directory.join(IDENTITY), "broken").unwrap();
        assert!(
            identity(&directory, "PC").is_err(),
            "never replaced silently"
        );
    }

    #[cfg(unix)]
    #[test]
    fn private_files_are_for_the_user_only() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("remote").join(IDENTITY);
        write_private(&path, b"secret").unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[cfg(windows)]
    #[test]
    fn private_files_are_for_the_user_only() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("remote").join(IDENTITY);
        write_private(&path, b"secret").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"secret");
        // The access list has exactly one entry and inherits nothing.
        let output = std::process::Command::new("icacls")
            .arg(&path)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout);
        let entries = text.lines().filter(|line| line.contains(":(")).count();
        assert_eq!(entries, 1, "{text}");
        assert!(!text.contains("(I)"), "{text}");
    }

    #[test]
    fn paired_devices_are_added_revoked_and_kept() {
        let temp = tempfile::tempdir().unwrap();
        let fp = Fingerprint::of(b"phone");
        let mut devices = Devices::load(temp.path());
        assert!(devices.find(&fp).is_none());
        let device = devices.add(&fp, "  Phone\u{7}  ").unwrap();
        assert_eq!(device.name, "Phone");
        assert!(device.can_control);
        assert!(devices.set_can_control(&device.id, false).unwrap());
        let reloaded = Devices::load(temp.path());
        assert_eq!(reloaded.find(&fp).map(|d| d.can_control), Some(false));
        let mut devices = reloaded;
        assert_eq!(
            devices.revoke(&device.id).unwrap().map(|d| d.fingerprint),
            Some(fp.to_hex())
        );
        assert!(devices.revoke(&device.id).unwrap().is_none());
        assert!(Devices::load(temp.path()).find(&fp).is_none());
    }

    #[test]
    fn a_broken_device_list_is_kept_aside() {
        let temp = tempfile::tempdir().unwrap();
        fs::write(temp.path().join(DEVICES), "{not json").unwrap();
        let mut devices = Devices::load(temp.path());
        assert!(devices.list().is_empty());
        devices.add(&Fingerprint::of(b"x"), "X").unwrap();
        assert_eq!(
            fs::read_to_string(temp.path().join("devices.json.broken")).unwrap(),
            "{not json"
        );
        assert_eq!(Devices::load(temp.path()).list().len(), 1);
    }

    #[test]
    fn saved_hosts_most_recent_first() {
        let temp = tempfile::tempdir().unwrap();
        let host = |name: &str, fp: &str| SavedHost {
            name: name.into(),
            address: "192.168.0.2:47800".into(),
            fingerprint: fp.into(),
            last_used: 1,
        };
        save_host(temp.path(), host("A", "a")).unwrap();
        save_host(temp.path(), host("B", "b")).unwrap();
        let hosts = save_host(temp.path(), host("A again", "a")).unwrap();
        assert_eq!(
            hosts.iter().map(|h| h.name.as_str()).collect::<Vec<_>>(),
            ["A again", "B"]
        );
        assert_eq!(load_hosts(temp.path()), hosts);
        assert_eq!(forget_host(temp.path(), "a").unwrap().len(), 1);
    }
}
