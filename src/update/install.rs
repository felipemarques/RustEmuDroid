//! Installing a new version from its release, checked before anything runs.
//!
//! Every release publishes `SHA256SUMS` (the SHA-256 of its files) and
//! `SHA256SUMS.sig`, its Ed25519 signature with the release key, whose public
//! half is built into RustEmuDroid (`build-aux/release-key.pub`). Installing:
//!
//! 1. both are downloaded from the release of the version and the signature
//!    is checked against the built-in key: HTTPS proves they came from
//!    GitHub, the signature that the release workflow made them;
//! 2. the version must be newer than this one, and its archive for this
//!    system (whose name has the version) must have a line in them, so the
//!    signed checksums of an older release cannot bring that one back;
//! 3. the archive is downloaded next to the program and its SHA-256 compared
//!    with that line;
//! 4. its files take the place of the program's: the running one is kept as
//!    `rustemudroid.previous.exe` on Windows (a running program can be
//!    renamed there, not replaced) and `rustemudroid.previous` on Linux.
//!
//! Nothing else is touched: the data folder and the Android runtime stay as
//! they are. Anything that does not match is refused and RustEmuDroid stays
//! as it was. A release without a signature, or a build without the key,
//! is not installed (the windows offer its page instead).

use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

use sha2::{Digest, Sha256};

use crate::locale::Locale;

/// The public half of the key that signs the checksums of the releases (hex),
/// or only comments while there is none.
const RELEASE_KEY: &str = include_str!("../../build-aux/release-key.pub");
/// The biggest archive, and the biggest checksum file.
const MAX_FILE: u64 = 1 << 30;
const MAX_SUMS: u64 = 64 * 1024;
/// The biggest file inside an archive.
const MAX_ENTRY: u64 = 1 << 30;
const MAX_REDIRECTS: usize = 5;

/// The program's file in the archives.
pub(crate) const BINARY: &str = if cfg!(windows) {
    "rustemudroid.exe"
} else {
    "rustemudroid"
};

/// A step of the installation, for a progress bar or a line in a terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Checking,
    Downloading { done: u64, total: u64 },
    Installing,
}

impl Step {
    /// A line for a terminal; downloads only every 10 %.
    pub(crate) fn describe(self, l: Locale) -> Option<String> {
        match self {
            Self::Checking => Some(
                l.pick(
                    "Conferindo a assinatura da versão…",
                    "Checking the release's signature…",
                    "Comprobando la firma de la versión…",
                )
                .to_owned(),
            ),
            Self::Downloading { done, total } => {
                let percent = (done * 100).checked_div(total)?;
                (done == total || percent % 10 == 0 && done > 0).then(|| {
                    format!(
                        "{} {percent}%",
                        l.pick("Baixando", "Downloading", "Descargando")
                    )
                })
            }
            Self::Installing => Some(
                l.pick("Instalando…", "Installing…", "Instalando…")
                    .to_owned(),
            ),
        }
    }
}

/// The archive of the release for this system.
pub(crate) fn archive(version: &str) -> Option<String> {
    archive_for(std::env::consts::OS, std::env::consts::ARCH, version)
}

fn archive_for(os: &str, arch: &str, version: &str) -> Option<String> {
    match (os, arch) {
        ("windows", "x86_64") => Some(format!("RustEmuDroid-v{version}-windows-x86_64.zip")),
        ("linux", "x86_64") => Some(format!("RustEmuDroid-v{version}-linux-x86_64.tar.gz")),
        _ => None,
    }
}

fn hex(text: &str) -> Option<Vec<u8>> {
    let text = text.trim();
    if text.is_empty() || !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

/// The key in the text of `release-key.pub`: 64 hex digits, lines that
/// start with `#` left out.
fn key_of(text: &str) -> Option<Vec<u8>> {
    let digits: String = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.starts_with('#'))
        .collect();
    hex(&digits).filter(|key| key.len() == 32)
}

/// The key the releases are checked with: the built-in one, or the one of a
/// test server on this computer.
pub(crate) fn release_key() -> Option<Vec<u8>> {
    if super::local_test_server()
        && let Ok(key) = std::env::var(super::TEST_KEY_VARIABLE)
    {
        return key_of(&key);
    }
    key_of(RELEASE_KEY)
}

/// Whether `signature` is the release key's on `message`.
fn signed(key: &[u8], message: &[u8], signature: &[u8]) -> bool {
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key)
        .verify(message, signature)
        .is_ok()
}

/// The SHA-256 of `file` in a `SHA256SUMS` ("<hex>  <name>" per line).
fn checksum(sums: &str, file: &str) -> Option<Vec<u8>> {
    sums.lines().find_map(|line| {
        let (hash, name) = line.trim().split_once(char::is_whitespace)?;
        let name = name.trim_start().trim_start_matches('*');
        (name == file).then(|| hex(hash).filter(|hash| hash.len() == 32))?
    })
}

/// The SHA-256 the archive of `version` must have, when the checksums are
/// signed with `key` and are those of that version, newer than this one.
fn expected(
    key: &[u8],
    sums: &[u8],
    signature: &[u8],
    version: &str,
    archive: &str,
) -> Result<Vec<u8>, String> {
    if !signed(key, sums, signature) {
        return Err("the signature of the release is not RustEmuDroid's".into());
    }
    if !super::newer(version, super::CURRENT) {
        return Err(format!(
            "{version} is not newer than this version ({})",
            super::CURRENT
        ));
    }
    let sums = std::str::from_utf8(sums).map_err(|_| "the checksums are not text")?;
    checksum(sums, archive)
        .ok_or_else(|| format!("{archive} is not in the signed checksums of the release"))
}

fn client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent(super::user_agent())
        .connect_timeout(Duration::from_secs(15))
        // Each read of the answer; a large file may take longer overall.
        .timeout(Duration::from_secs(60))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() > MAX_REDIRECTS {
                attempt.error("too many redirects")
            } else if super::allowed(attempt.url().as_str()) {
                attempt.follow()
            } else {
                attempt.error("a redirect that is not HTTPS")
            }
        }))
        .build()
        .map_err(|error| error.to_string())
}

/// A GET of `url`, giving the body to `sink` with its size when known; at
/// most `max` bytes.
fn get(
    client: &reqwest::blocking::Client,
    url: &str,
    max: u64,
    sink: &mut dyn FnMut(&[u8], u64) -> Result<(), String>,
) -> Result<(), String> {
    if !super::allowed(url) {
        return Err(format!("not HTTPS: {url}"));
    }
    let mut response = client
        .get(url)
        .send()
        .and_then(|response| response.error_for_status())
        .map_err(|error| error.to_string())?;
    let total = response.content_length().unwrap_or(0);
    if total > max {
        return Err(format!("{url}: {total} bytes is too big"));
    }
    let mut buffer = vec![0; 256 * 1024];
    let mut got = 0u64;
    loop {
        let n = response
            .read(&mut buffer)
            .map_err(|error| format!("{url}: {error}"))?;
        if n == 0 {
            break;
        }
        got += n as u64;
        if got > max {
            return Err(format!("{url}: more than {max} bytes"));
        }
        sink(&buffer[..n], total)?;
    }
    if total > 0 && got != total {
        return Err(format!("{url}: the download stopped"));
    }
    Ok(())
}

fn small(client: &reqwest::blocking::Client, url: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    get(client, url, MAX_SUMS, &mut |data, _| {
        out.extend_from_slice(data);
        Ok(())
    })?;
    Ok(out)
}

/// Downloads `version`, checks it and puts it in place of `program` (the
/// running executable), telling `progress` how it goes. Returns the program
/// to start; the error says why nothing was changed.
pub(crate) fn install(
    version: &str,
    program: &Path,
    progress: impl Fn(Step),
) -> Result<PathBuf, String> {
    let key = release_key().ok_or(
        "this build has no release key: RustEmuDroid cannot check a new version by itself",
    )?;
    let archive = archive(version).ok_or("no release for this system")?;
    let base = format!("{}/releases/download/v{version}", super::repository());
    let client = client()?;
    progress(Step::Checking);
    let sums = small(&client, &format!("{base}/SHA256SUMS"))?;
    let signature = small(&client, &format!("{base}/SHA256SUMS.sig"))
        .map_err(|error| format!("the release is not signed ({error})"))?;
    let expected = expected(&key, &sums, &signature, version, &archive)?;

    let dir = program.parent().ok_or("the program has no folder")?;
    // Next to the program, so that renaming puts it in place at once.
    let mut part = tempfile::Builder::new()
        .prefix(".rustemudroid-update-")
        .suffix(".part")
        .tempfile_in(dir)
        .map_err(|error| format!("{}: {error}", dir.display()))?;
    let mut hasher = Sha256::new();
    let mut done = 0u64;
    let mut told = 0u64;
    get(
        &client,
        &format!("{base}/{archive}"),
        MAX_FILE,
        &mut |data, total| {
            part.write_all(data).map_err(|error| error.to_string())?;
            hasher.update(data);
            done += data.len() as u64;
            if done - told >= (total / 100).max(256 * 1024) || done == total {
                told = done;
                progress(Step::Downloading { done, total });
            }
            Ok(())
        },
    )?;
    part.flush().map_err(|error| error.to_string())?;
    if hasher.finalize().as_slice() != expected.as_slice() {
        return Err("the download does not match the signed checksum".into());
    }
    progress(Step::Installing);
    let files = if archive.ends_with(".zip") {
        unzip(part.path())?
    } else {
        untar(part.path())?
    };
    put_in_place(dir, files)?;
    Ok(program.to_owned())
}

/// The files of a release archive: plain names only, the program among them.
fn checked_files(files: Vec<(String, Vec<u8>)>) -> Result<Vec<(String, Vec<u8>)>, String> {
    for (name, _) in &files {
        let plain = !name.is_empty()
            && !name.starts_with('.')
            && !name.contains(['/', '\\', ':'])
            && Path::new(name)
                .file_name()
                .is_some_and(|n| n == name.as_str());
        if !plain {
            return Err(format!("unexpected file in the release: {name}"));
        }
    }
    if !files.iter().any(|(name, _)| name == BINARY) {
        return Err(format!("{BINARY} is not in the release"));
    }
    Ok(files)
}

fn unzip(path: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let file = fs::File::open(path).map_err(|error| error.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|error| error.to_string())?;
    let mut files = Vec::new();
    for index in 0..zip.len() {
        let entry = zip.by_index(index).map_err(|error| error.to_string())?;
        let name = entry
            .name()
            .map_err(|error| error.to_string())?
            .into_owned();
        if entry.is_dir() {
            return Err(format!("unexpected folder in the release: {name}"));
        }
        let mut data = Vec::new();
        entry
            .take(MAX_ENTRY + 1)
            .read_to_end(&mut data)
            .map_err(|error| error.to_string())?;
        if data.len() as u64 > MAX_ENTRY {
            return Err(format!("{name} is too big"));
        }
        files.push((name, data));
    }
    checked_files(files)
}

fn untar(path: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let file = fs::File::open(path).map_err(|error| error.to_string())?;
    read_tar(flate2::read::GzDecoder::new(file))
}

/// The regular files of a tar archive (ustar, with the GNU and PAX entries
/// that describe the next one skipped).
fn read_tar(mut input: impl Read) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut files = Vec::new();
    let mut header = [0u8; 512];
    loop {
        input
            .read_exact(&mut header)
            .map_err(|error| format!("a broken archive: {error}"))?;
        if header.iter().all(|&b| b == 0) {
            break;
        }
        let field = |range: std::ops::Range<usize>| {
            let bytes = &header[range];
            let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
            String::from_utf8_lossy(&bytes[..end]).into_owned()
        };
        let stored: u32 = header[148..156]
            .iter()
            .map(|&b| b as char)
            .filter(|c| c.is_digit(8))
            .collect::<String>()
            .chars()
            .fold(0, |sum, c| sum * 8 + c.to_digit(8).unwrap_or(0));
        let sum: u32 = header
            .iter()
            .enumerate()
            .map(|(i, &b)| {
                if (148..156).contains(&i) {
                    32
                } else {
                    b as u32
                }
            })
            .sum();
        if stored != sum {
            return Err("a broken archive (header checksum)".into());
        }
        let size = u64::from_str_radix(field(124..136).trim(), 8)
            .map_err(|_| "a broken archive (size)".to_owned())?;
        if size > MAX_ENTRY {
            return Err("a file in the archive is too big".into());
        }
        let kind = header[156];
        let mut name = field(0..100);
        let prefix = field(345..500);
        if &header[257..262] == b"ustar" && !prefix.is_empty() {
            name = format!("{prefix}/{name}");
        }
        let mut data = Vec::new();
        (&mut input)
            .take(size)
            .read_to_end(&mut data)
            .map_err(|error| error.to_string())?;
        if data.len() as u64 != size {
            return Err("a broken archive (cut short)".into());
        }
        let padding = (512 - size % 512) % 512;
        std::io::copy(&mut (&mut input).take(padding), &mut std::io::sink())
            .map_err(|error| error.to_string())?;
        match kind {
            b'0' | 0 => files.push((name.trim_start_matches("./").to_owned(), data)),
            // Long names and extended headers of the next entry.
            b'x' | b'g' | b'L' | b'K' => {}
            b'5' if name
                .trim_start_matches("./")
                .trim_end_matches('/')
                .is_empty() => {}
            _ => return Err(format!("unexpected entry in the release: {name}")),
        }
    }
    checked_files(files)
}

/// `rustemudroid.exe` → `rustemudroid.previous.exe`, `rustemudroid` →
/// `rustemudroid.previous`.
pub(crate) fn previous_of(path: &Path) -> PathBuf {
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let name = match path.extension() {
        Some(extension) => format!("{stem}.previous.{}", extension.to_string_lossy()),
        None => format!("{stem}.previous"),
    };
    path.with_file_name(name)
}

/// Clears the place of the previous version: removed, or, while an older
/// window still runs from it (Windows), renamed out of the way.
fn clear(previous: &Path) -> std::io::Result<()> {
    match fs::remove_file(previous) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |time| time.as_millis());
            let mut aside = previous.as_os_str().to_owned();
            aside.push(format!(".{stamp}.old"));
            fs::rename(previous, aside)
        }
    }
}

/// Puts `new` in place of `path`, keeping the file that was there as its
/// previous version.
pub(crate) fn replace(new: &Path, path: &Path) -> std::io::Result<()> {
    let previous = previous_of(path);
    let existed = path.exists();
    if existed {
        clear(&previous)?;
        // A running program cannot be replaced on Windows, but renamed.
        #[cfg(windows)]
        fs::rename(path, &previous)?;
        // Elsewhere the running one keeps its file until it ends.
        #[cfg(not(windows))]
        if let Err(error) =
            fs::hard_link(path, &previous).or_else(|_| fs::copy(path, &previous).map(drop))
        {
            eprintln!(
                "RustEmuDroid: the previous version is not kept as {}: {error}",
                previous.display()
            );
        }
    }
    if let Err(error) = fs::rename(new, path) {
        #[cfg(windows)]
        if existed {
            let _ = fs::rename(&previous, path);
        }
        return Err(error);
    }
    Ok(())
}

/// Writes the files next to the ones they replace, then puts them in place
/// one by one; a failure puts back those already replaced.
fn put_in_place(dir: &Path, files: Vec<(String, Vec<u8>)>) -> Result<(), String> {
    let mut staged = Vec::new();
    let cleanup = |staged: &[(PathBuf, PathBuf)]| {
        for (new, _) in staged {
            let _ = fs::remove_file(new);
        }
    };
    for (name, data) in files {
        let new = dir.join(format!(".{name}.new"));
        let written = fs::write(&new, &data);
        #[cfg(unix)]
        let written = written.and_then(|()| {
            use std::os::unix::fs::PermissionsExt;
            let mode = if name == BINARY { 0o755 } else { 0o644 };
            fs::set_permissions(&new, fs::Permissions::from_mode(mode))
        });
        if let Err(error) = written {
            let _ = fs::remove_file(&new);
            cleanup(&staged);
            return Err(format!("{}: {error}", new.display()));
        }
        staged.push((new, dir.join(name)));
    }
    // The program last: what it needs is in place when it runs.
    staged.sort_by_key(|(_, target)| target.file_name().is_some_and(|n| n == BINARY));
    let mut done: Vec<&PathBuf> = Vec::new();
    for (new, target) in &staged {
        if let Err(error) = replace(new, target) {
            for target in done.into_iter().rev() {
                let previous = previous_of(target);
                if previous.exists() {
                    let _ = fs::remove_file(target);
                    let _ = fs::rename(&previous, target);
                }
            }
            cleanup(&staged);
            return Err(format!("{}: {error}", target.display()));
        }
        done.push(target);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::KeyPair;

    fn to_hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn pair() -> ring::signature::Ed25519KeyPair {
        let rng = ring::rand::SystemRandom::new();
        let pkcs8 = ring::signature::Ed25519KeyPair::generate_pkcs8(&rng).unwrap();
        ring::signature::Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap()
    }

    #[test]
    fn the_built_in_key_is_a_key_or_nothing_at_all() {
        // Until the owner adds the public half, the file has only comments.
        let key = key_of(RELEASE_KEY);
        let digits = RELEASE_KEY
            .lines()
            .filter(|line| !line.trim().starts_with('#'))
            .any(|line| !line.trim().is_empty());
        assert_eq!(key.is_some(), digits, "build-aux/release-key.pub");
        assert_eq!(key_of("# none yet\n"), None);
        let hex64 = "975af770e2a1affb9be15e98beaa0815c261116b20fa1ab60eccc4eac2d090f7";
        assert_eq!(
            key_of(&format!("# a comment\n{hex64}\n")).unwrap().len(),
            32
        );
        assert_eq!(key_of(&hex64[..62]), None);
        assert_eq!(key_of("zz"), None);
    }

    #[test]
    fn the_archive_of_each_system() {
        assert_eq!(
            archive_for("windows", "x86_64", "1.7.0").as_deref(),
            Some("RustEmuDroid-v1.7.0-windows-x86_64.zip")
        );
        assert_eq!(
            archive_for("linux", "x86_64", "1.7.0").as_deref(),
            Some("RustEmuDroid-v1.7.0-linux-x86_64.tar.gz")
        );
        assert_eq!(archive_for("linux", "aarch64", "1.7.0"), None);
        assert_eq!(archive_for("macos", "x86_64", "1.7.0"), None);
    }

    #[test]
    fn a_signature_of_the_release_key() {
        let signer = pair();
        let key = signer.public_key().as_ref();
        let sums = b"00  RustEmuDroid-v9.0.0-windows-x86_64.zip\n";
        let signature = signer.sign(sums);
        assert!(signed(key, sums, signature.as_ref()));
        assert!(!signed(key, b"01  other\n", signature.as_ref()));
        let other = pair();
        assert!(!signed(
            other.public_key().as_ref(),
            sums,
            signature.as_ref()
        ));
        assert!(!signed(key, sums, &[0; 64]));
    }

    #[test]
    fn the_line_of_a_file() {
        let a = "ab".repeat(32);
        let b = "cd".repeat(32);
        let sums = format!(
            "{a}  RustEmuDroid-v9.0.0-windows-x86_64.zip\n{b} *RustEmuDroid-v9.0.0-linux-x86_64.tar.gz\nzz  broken\n"
        );
        assert_eq!(
            checksum(&sums, "RustEmuDroid-v9.0.0-windows-x86_64.zip"),
            Some(vec![0xab; 32])
        );
        assert_eq!(
            checksum(&sums, "RustEmuDroid-v9.0.0-linux-x86_64.tar.gz"),
            Some(vec![0xcd; 32])
        );
        assert_eq!(checksum(&sums, "RustEmuDroid-v9.0.0-windows"), None);
        assert_eq!(checksum(&sums, "broken"), None);
    }

    #[test]
    fn only_signed_checksums_of_a_newer_version() {
        let signer = pair();
        let key = signer.public_key().as_ref();
        let hash = Sha256::digest(b"archive").to_vec();
        let archive = "RustEmuDroid-v999.0.0-windows-x86_64.zip";
        let sums = format!("{}  {archive}\n", to_hex(&hash));
        let signature = signer.sign(sums.as_bytes());
        let sig = signature.as_ref();
        assert_eq!(
            expected(key, sums.as_bytes(), sig, "999.0.0", archive),
            Ok(hash.clone())
        );
        // Changed after signing.
        let changed = sums.replace("999.0.0", "999.0.1");
        let renamed = archive.replace("999.0.0", "999.0.1");
        assert!(expected(key, changed.as_bytes(), sig, "999.0.1", &renamed).is_err());
        // Signed by another key.
        let other = pair();
        assert!(
            expected(
                other.public_key().as_ref(),
                sums.as_bytes(),
                sig,
                "999.0.0",
                archive
            )
            .is_err()
        );
        // An older release's checksums in the place of a newer one's.
        assert!(
            expected(
                key,
                sums.as_bytes(),
                sig,
                "999.1.0",
                "RustEmuDroid-v999.1.0-windows-x86_64.zip"
            )
            .is_err()
        );
        // Not newer than this one.
        let this = super::super::CURRENT;
        let old = format!("RustEmuDroid-v{this}-windows-x86_64.zip");
        let these = format!("{}  {old}\n", to_hex(&hash));
        let signature = signer.sign(these.as_bytes());
        assert!(expected(key, these.as_bytes(), signature.as_ref(), this, &old).is_err());
    }

    fn tar(entries: &[(&str, u8, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        for (name, kind, data) in entries {
            let mut header = [0u8; 512];
            header[..name.len()].copy_from_slice(name.as_bytes());
            header[100..107].copy_from_slice(b"0000755");
            header[124..135].copy_from_slice(format!("{:011o}", data.len()).as_bytes());
            header[156] = *kind;
            header[257..263].copy_from_slice(b"ustar\0");
            header[148..156].copy_from_slice(b"        ");
            let sum: u32 = header.iter().map(|&b| b as u32).sum();
            header[148..155].copy_from_slice(format!("{sum:06o}\0").as_bytes());
            out.extend_from_slice(&header);
            out.extend_from_slice(data);
            out.resize(out.len().div_ceil(512) * 512, 0);
        }
        out.extend_from_slice(&[0; 1024]);
        out
    }

    #[test]
    fn the_files_of_a_tar_archive() {
        let archive = tar(&[(BINARY, b'0', b"program"), ("NOTICE", b'0', b"text")]);
        let files = read_tar(&archive[..]).unwrap();
        assert_eq!(
            files,
            vec![
                (BINARY.to_owned(), b"program".to_vec()),
                ("NOTICE".to_owned(), b"text".to_vec())
            ]
        );
        // A path out of the folder, a link, a missing program, a broken header.
        assert!(read_tar(&tar(&[(BINARY, b'0', b"p"), ("../x", b'0', b"x")])[..]).is_err());
        assert!(read_tar(&tar(&[(BINARY, b'0', b"p"), ("ln", b'2', b"")])[..]).is_err());
        assert!(read_tar(&tar(&[("other", b'0', b"p")])[..]).is_err());
        let mut broken = archive.clone();
        broken[10] ^= 1;
        assert!(read_tar(&broken[..]).is_err());
        assert!(read_tar(&archive[..700]).is_err());
    }

    #[test]
    fn the_files_of_a_zip_archive() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.zip");
        let write = |entries: &[(&str, &[u8])]| {
            let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
            for (name, data) in entries {
                zip.start_file(*name, zip::write::SimpleFileOptions::default())
                    .unwrap();
                zip.write_all(data).unwrap();
            }
            zip.finish().unwrap();
        };
        write(&[(BINARY, b"program")]);
        assert_eq!(
            unzip(&path).unwrap(),
            vec![(BINARY.to_owned(), b"program".to_vec())]
        );
        write(&[(BINARY, b"p"), ("sub/x", b"x")]);
        assert!(unzip(&path).is_err());
        write(&[(".hidden", b"x"), (BINARY, b"p")]);
        assert!(unzip(&path).is_err());
        write(&[("readme", b"x")]);
        assert!(unzip(&path).is_err());
    }

    #[test]
    fn the_previous_version_is_kept_beside_the_new_one() {
        assert_eq!(
            previous_of(Path::new("d/rustemudroid.exe")),
            Path::new("d/rustemudroid.previous.exe")
        );
        assert_eq!(
            previous_of(Path::new("d/rustemudroid")),
            Path::new("d/rustemudroid.previous")
        );
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join(BINARY);
        let data = dir.path().join(".rustemudroid");
        fs::create_dir_all(&data).unwrap();
        fs::write(data.join("launcher.json"), b"{}").unwrap();
        fs::write(&program, b"old").unwrap();
        fs::write(previous_of(&program), b"older").unwrap();
        put_in_place(
            dir.path(),
            vec![
                (BINARY.to_owned(), b"new".to_vec()),
                ("helper.dll".to_owned(), b"lib".to_vec()),
            ],
        )
        .unwrap();
        assert_eq!(fs::read(&program).unwrap(), b"new");
        assert_eq!(fs::read(previous_of(&program)).unwrap(), b"old");
        assert_eq!(fs::read(dir.path().join("helper.dll")).unwrap(), b"lib");
        assert_eq!(fs::read(data.join("launcher.json")).unwrap(), b"{}");
        // Nothing left over.
        let mut names: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        let mut wanted = vec![
            ".rustemudroid".to_owned(),
            BINARY.to_owned(),
            previous_of(&program)
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned(),
            "helper.dll".to_owned(),
        ];
        wanted.sort();
        assert_eq!(names, wanted);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&program).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o755);
        }
    }

    /// A running program is renamed on Windows; the new one takes its name.
    #[cfg(windows)]
    #[test]
    fn a_running_program_is_renamed_and_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("running.exe");
        fs::copy(std::env::var("ComSpec").unwrap(), &program).unwrap();
        let mut child = std::process::Command::new(&program)
            .args(["/c", "ping -n 5 127.0.0.1 >nul"])
            .spawn()
            .unwrap();
        // Locked while it runs.
        assert!(fs::write(&program, b"x").is_err());
        let new = dir.path().join(".new");
        fs::write(&new, b"new").unwrap();
        replace(&new, &program).unwrap();
        assert_eq!(fs::read(&program).unwrap(), b"new");
        assert!(previous_of(&program).exists());
        // A second update while the oldest still runs: moved out of the way.
        fs::write(&new, b"newer").unwrap();
        replace(&new, &program).unwrap();
        assert_eq!(fs::read(&program).unwrap(), b"newer");
        child.kill().ok();
        child.wait().ok();
    }

    #[test]
    fn steps_in_a_terminal() {
        let l = Locale::EnUs;
        assert!(Step::Checking.describe(l).is_some());
        assert_eq!(
            Step::Downloading {
                done: 50,
                total: 100
            }
            .describe(l)
            .as_deref(),
            Some("Downloading 50%")
        );
        assert_eq!(
            Step::Downloading {
                done: 51,
                total: 100
            }
            .describe(l),
            None
        );
        assert_eq!(Step::Downloading { done: 5, total: 0 }.describe(l), None);
    }
}
