//! An instance's files on disk: the space they take, a copy for a clone and
//! their removal. Android's data images are sparse files of many gigabytes
//! of which only the part Android wrote takes space: copies keep them sparse
//! and sizes count what is allocated, never the length.

use std::{
    fs::{self, File, OpenOptions},
    io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use crate::{Result, locale::Locale};

/// The entries of a profile folder that belong to its Android. A profile in
/// the data directory itself shares that folder with the other instances,
/// `launcher.json` and the rest, which are never counted or removed with it.
const OWNED: [&str; 11] = [
    super::session::LOG,
    "avd",
    "home",
    "gaming",
    "lib",
    "guest-drivers",
    "remote",
    super::session::CLIENT,
    super::session::STOP,
    super::session::PLACEMENT,
    "vm-session.lock",
];

fn owned(name: &str) -> bool {
    OWNED.contains(&name) || (name.starts_with("boot-") && name.ends_with(".log"))
}

/// Folders a clone takes from its source. The rest is made again at the
/// next start (corrected drivers, graphics layer) or must not be shared
/// (remote play's own identity and paired devices).
const CLONED: [&str; 3] = ["avd", "home", "gaming"];

/// Files the engine makes for a running session, or that only describe the
/// last one: a clone starts without them.
fn session_file(name: &str) -> bool {
    name.ends_with(".lock")
        || matches!(
            name,
            "hardware-qemu.ini"
                | "bootcompleted.ini"
                | "read-snapshot.txt"
                | "emu-launch-params.txt"
                | "snapshots"
                | "tmpAdbCmds"
                | "running"
        )
}

/// Bytes allocated on disk for a file (not its length, for a sparse file).
pub(crate) fn allocated(path: &Path, metadata: &fs::Metadata) -> u64 {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::{
            Foundation::{GetLastError, NO_ERROR},
            Storage::FileSystem::{GetCompressedFileSizeW, INVALID_FILE_SIZE},
        };
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let mut high = 0u32;
        // SAFETY: a NUL-terminated path and a valid out pointer.
        let low = unsafe { GetCompressedFileSizeW(wide.as_ptr(), &mut high) };
        if low != INVALID_FILE_SIZE || unsafe { GetLastError() } == NO_ERROR {
            return (u64::from(high) << 32) | u64::from(low);
        }
        metadata.len()
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let _ = path;
        metadata.blocks() * 512
    }
    #[cfg(not(any(windows, unix)))]
    {
        let _ = path;
        metadata.len()
    }
}

/// Bytes allocated for everything under `path`, links not followed.
pub(crate) fn tree_size(path: &Path) -> u64 {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return 0;
    };
    if metadata.is_dir() {
        fs::read_dir(path)
            .map(|entries| {
                entries
                    .flatten()
                    .map(|entry| tree_size(&entry.path()))
                    .sum()
            })
            .unwrap_or(0)
    } else if metadata.is_file() {
        allocated(path, &metadata)
    } else {
        0
    }
}

/// The space an instance's Android takes: only what belongs to it.
pub(crate) fn usage(root: &Path, base: &Path) -> u64 {
    if !super::same_folder(root, base) && dedicated(root, base) {
        return tree_size(root);
    }
    fs::read_dir(root)
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| owned(&entry.file_name().to_string_lossy()))
                .map(|entry| tree_size(&entry.path()))
                .sum()
        })
        .unwrap_or(0)
}

/// A folder made for an instance by this client, under `instances/`.
fn dedicated(root: &Path, base: &Path) -> bool {
    root.parent()
        .is_some_and(|parent| super::same_folder(parent, &base.join(super::FOLDER)))
}

/// "14.2 GB", in the units people read (1000-based, one decimal).
pub(crate) fn human(bytes: u64, l: Locale) -> String {
    let (value, unit) = if bytes >= 1_000_000_000 {
        (bytes as f64 / 1e9, "GB")
    } else if bytes >= 1_000_000 {
        (bytes as f64 / 1e6, "MB")
    } else {
        (bytes as f64 / 1e3, "kB")
    };
    let text = format!("{value:.1} {unit}");
    if l == Locale::EnUs {
        text
    } else {
        text.replacen('.', ",", 1)
    }
}

struct Job {
    from: PathBuf,
    to: PathBuf,
    ranges: Vec<(u64, u64)>,
    len: u64,
}

/// Copies an instance's Android (its virtual device and engine home) to a new
/// folder, and points the copy's device entry at the copy. The source must be
/// held closed by the caller.
pub(crate) fn clone_profile(
    from: &Path,
    to: &Path,
    l: Locale,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<()> {
    let _closed = super::session::hold_closed(from, l)?;
    if !super::is_profile(from) {
        return Err(l
            .pick(
                "A instância de origem ainda não tem um Android. Inicie-a uma vez antes de copiar.",
                "The source instance has no Android yet. Start it once before copying it.",
                "La instancia de origen aún no tiene Android. Iníciala una vez antes de copiarla.",
            )
            .into());
    }
    fs::create_dir_all(to)?;
    let mut jobs = Vec::new();
    for folder in CLONED {
        let source = from.join(folder);
        if source.is_dir() {
            plan(&source, &to.join(folder), &mut jobs)?;
        }
    }
    let total: u64 = jobs
        .iter()
        .map(|job| job.ranges.iter().map(|(_, len)| len).sum::<u64>())
        .sum();
    let mut done = 0;
    progress(0, total);
    for job in &jobs {
        copy_file(job, cancel, &mut |bytes| {
            done += bytes;
            progress(done, total);
        })
        .map_err(|error| format!("{}: {error}", job.from.display()))?;
    }
    for avd_home in [to.join("avd"), to.join("gaming/avd")] {
        let entry = avd_home.join("RustEmuDroid.ini");
        if entry.is_file() {
            point_entry(&entry, &avd_home.join("RustEmuDroid.avd"))?;
        }
    }
    Ok(())
}

/// Lists the files to copy under `from`, making the folders under `to`.
fn plan(from: &Path, to: &Path, jobs: &mut Vec<Job>) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        if session_file(&name.to_string_lossy()) {
            continue;
        }
        let kind = entry.file_type()?;
        let (source, target) = (entry.path(), to.join(&name));
        if kind.is_dir() {
            plan(&source, &target, jobs)?;
        } else if kind.is_file() {
            let file = File::open(&source)?;
            let len = file.metadata()?.len();
            jobs.push(Job {
                ranges: data_ranges(&file, len),
                from: source,
                to: target,
                len,
            });
        }
    }
    Ok(())
}

/// The regions of a file that hold data; the whole file when the file system
/// cannot say.
fn data_ranges(file: &File, len: u64) -> Vec<(u64, u64)> {
    #[cfg(windows)]
    if let Ok(ranges) = windows_ranges(file, len) {
        return ranges;
    }
    let _ = file;
    if len == 0 { vec![] } else { vec![(0, len)] }
}

#[cfg(windows)]
fn windows_ranges(file: &File, len: u64) -> io::Result<Vec<(u64, u64)>> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::{
        Foundation::{ERROR_MORE_DATA, GetLastError},
        System::{
            IO::DeviceIoControl,
            Ioctl::{FILE_ALLOCATED_RANGE_BUFFER, FSCTL_QUERY_ALLOCATED_RANGES},
        },
    };
    const SIZE: usize = size_of::<FILE_ALLOCATED_RANGE_BUFFER>();
    let mut ranges = Vec::new();
    let mut start = 0u64;
    while start < len {
        let query = FILE_ALLOCATED_RANGE_BUFFER {
            FileOffset: start as i64,
            Length: (len - start) as i64,
        };
        let mut found = [FILE_ALLOCATED_RANGE_BUFFER {
            FileOffset: 0,
            Length: 0,
        }; 256];
        let mut returned = 0u32;
        // SAFETY: input and output buffers of the sizes passed, a live handle.
        let ok = unsafe {
            DeviceIoControl(
                file.as_raw_handle(),
                FSCTL_QUERY_ALLOCATED_RANGES,
                (&query as *const FILE_ALLOCATED_RANGE_BUFFER).cast(),
                SIZE as u32,
                found.as_mut_ptr().cast(),
                (found.len() * SIZE) as u32,
                &mut returned,
                std::ptr::null_mut(),
            )
        };
        let error = (ok == 0).then(|| unsafe { GetLastError() });
        let count = returned as usize / SIZE;
        ranges.extend(
            found[..count]
                .iter()
                .map(|range| (range.FileOffset as u64, range.Length as u64)),
        );
        match error {
            None => break,
            Some(ERROR_MORE_DATA) if count > 0 => {
                let (offset, length) = ranges[ranges.len() - 1];
                start = offset + length;
            }
            Some(code) => return Err(io::Error::from_raw_os_error(code as i32)),
        }
    }
    Ok(ranges)
}

#[cfg(windows)]
fn make_sparse(file: &File) {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::{IO::DeviceIoControl, Ioctl::FSCTL_SET_SPARSE};
    let mut returned = 0u32;
    // SAFETY: no buffers; a live handle opened for writing. A file system
    // without sparse files refuses, and the copy is then a plain one.
    unsafe {
        DeviceIoControl(
            file.as_raw_handle(),
            FSCTL_SET_SPARSE,
            std::ptr::null(),
            0,
            std::ptr::null_mut(),
            0,
            &mut returned,
            std::ptr::null_mut(),
        );
    }
}

fn read_at(file: &File, buffer: &mut [u8], offset: u64) -> io::Result<usize> {
    #[cfg(windows)]
    {
        std::os::windows::fs::FileExt::seek_read(file, buffer, offset)
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::FileExt::read_at(file, buffer, offset)
    }
}

fn write_all_at(file: &File, mut buffer: &[u8], mut offset: u64) -> io::Result<()> {
    while !buffer.is_empty() {
        #[cfg(windows)]
        let written = std::os::windows::fs::FileExt::seek_write(file, buffer, offset)?;
        #[cfg(unix)]
        let written = std::os::unix::fs::FileExt::write_at(file, buffer, offset)?;
        if written == 0 {
            return Err(io::ErrorKind::WriteZero.into());
        }
        buffer = &buffer[written..];
        offset += written as u64;
    }
    Ok(())
}

const CHUNK: usize = 4 << 20;
const BLOCK: usize = 64 << 10;

/// Copies the data regions of one file. Blocks of zeros are left as holes.
fn copy_file(job: &Job, cancel: &AtomicBool, progress: &mut dyn FnMut(u64)) -> io::Result<()> {
    let source = File::open(&job.from)?;
    let target = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&job.to)?;
    #[cfg(windows)]
    make_sparse(&target);
    target.set_len(job.len)?;
    let mut buffer = vec![0u8; CHUNK];
    for &(start, length) in &job.ranges {
        let end = (start + length).min(job.len);
        let mut offset = start;
        while offset < end {
            if cancel.load(Ordering::Acquire) {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
            }
            let want = ((end - offset) as usize).min(CHUNK);
            let read = read_at(&source, &mut buffer[..want], offset)?;
            if read == 0 {
                break;
            }
            for (index, block) in buffer[..read].chunks(BLOCK).enumerate() {
                if block.iter().any(|&byte| byte != 0) {
                    write_all_at(&target, block, offset + (index * BLOCK) as u64)?;
                }
            }
            offset += read as u64;
            progress(read as u64);
        }
    }
    target.sync_all()
}

/// Points a device entry (`RustEmuDroid.ini`) at its new folder, keeping its
/// other lines.
fn point_entry(entry: &Path, avd: &Path) -> Result<()> {
    let text = fs::read_to_string(entry)?;
    let path = avd
        .to_str()
        .filter(|path| !path.contains(['\r', '\n']))
        .ok_or("O diretório do AVD deve ser um caminho UTF-8 sem quebras de linha.")?;
    let updated = super::avd_config::set_keys(&text, &[("path", path.to_owned())]);
    super::avd_config::write_atomically(entry, &updated)?;
    Ok(())
}

/// Removes an instance's Android, except its session lock, which the caller
/// holds and removes after.
pub(crate) fn remove_profile(root: &Path, is_base: bool) -> Result<()> {
    if !is_base
        && root
            .parent()
            .is_some_and(|parent| parent.file_name().is_some_and(|name| name == super::FOLDER))
    {
        // A folder this client made: everything in it is the instance's.
        for entry in fs::read_dir(root)? {
            let entry = entry?;
            if entry.file_name() != "vm-session.lock" {
                remove(&entry.path())?;
            }
        }
        return Ok(());
    }
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if owned(&name) && name != "vm-session.lock" {
            remove(&entry.path())?;
        }
    }
    Ok(())
}

fn remove(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// After the lock is let go: the lock file, and the folder when it is empty
/// and not the data directory.
pub(crate) fn remove_leftovers(root: &Path, is_base: bool) {
    let _ = fs::remove_file(root.join("vm-session.lock"));
    if !is_base {
        // Only succeeds for an empty folder.
        let _ = fs::remove_dir(root);
    }
}
