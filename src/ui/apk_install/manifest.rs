//! The package an APK declares, read from its `AndroidManifest.xml`, which
//! the build tools store in Android's binary XML format: a string pool,
//! then the elements, the first one being `<manifest package="…">`.
//!
//! Only what that needs is read, and every offset is checked against the
//! data: a damaged or hostile file gives `None`, never a panic.

use std::{io::Read, path::Path};

/// A manifest larger than this is not read.
const MAX_MANIFEST: u64 = 8 * 1024 * 1024;

const RES_XML_TYPE: u16 = 0x0003;
const RES_STRING_POOL_TYPE: u16 = 0x0001;
const RES_XML_START_ELEMENT_TYPE: u16 = 0x0102;
const UTF8_FLAG: u32 = 1 << 8;
/// A typed attribute value that is a string of the pool.
const TYPE_STRING: u8 = 0x03;
const NO_INDEX: u32 = u32::MAX;

/// The package name `apk` declares, when the file is an APK whose manifest
/// can be read and the name is a valid package name.
pub(in crate::ui) fn package_of(apk: &Path) -> Option<String> {
    let file = std::fs::File::open(apk).ok()?;
    let mut archive = zip::ZipArchive::new(file).ok()?;
    let entry = archive.by_name("AndroidManifest.xml").ok()?;
    if entry.size() > MAX_MANIFEST {
        return None;
    }
    let mut data = Vec::new();
    entry.take(MAX_MANIFEST).read_to_end(&mut data).ok()?;
    package_in(&data)
}

/// The `package` attribute of the first element of a binary manifest.
pub(in crate::ui) fn package_in(data: &[u8]) -> Option<String> {
    let bytes = Bytes(data);
    if bytes.u16(0)? != RES_XML_TYPE {
        return None;
    }
    let mut offset = usize::from(bytes.u16(2)?);
    let mut pool = None;
    while offset.checked_add(8)? <= data.len() {
        let kind = bytes.u16(offset)?;
        let header = usize::from(bytes.u16(offset + 2)?);
        let size = bytes.u32(offset + 4)? as usize;
        if size < 8 || header > size || offset.checked_add(size)? > data.len() {
            return None;
        }
        let chunk = Bytes(&data[offset..offset + size]);
        match kind {
            RES_STRING_POOL_TYPE if pool.is_none() => pool = Some(Pool::read(chunk, header)?),
            RES_XML_START_ELEMENT_TYPE => {
                let pool = pool.as_ref()?;
                return manifest_package(chunk, header, pool);
            }
            _ => {}
        }
        offset += size;
    }
    None
}

/// The `package` attribute of the start-element chunk `chunk`, which must be
/// `<manifest>`.
fn manifest_package(chunk: Bytes, header: usize, pool: &Pool) -> Option<String> {
    // After the header: namespace and name of the element, then where its
    // attributes start (from here), their size and their count.
    let name = chunk.u32(header + 4)?;
    if pool.get(name)? != "manifest" {
        return None;
    }
    let start = usize::from(chunk.u16(header + 8)?);
    let stride = usize::from(chunk.u16(header + 10)?);
    let count = usize::from(chunk.u16(header + 12)?);
    if stride < 20 {
        return None;
    }
    for index in 0..count {
        let at = header + start + index * stride;
        // namespace, name, raw value, then the typed value: size (2), zero,
        // type and data.
        if pool.get(chunk.u32(at + 4)?).as_deref() != Some("package") {
            continue;
        }
        let raw = chunk.u32(at + 8)?;
        let value = if raw != NO_INDEX {
            raw
        } else if *chunk.0.get(at + 15)? == TYPE_STRING {
            chunk.u32(at + 16)?
        } else {
            return None;
        };
        return pool.get(value).filter(|name| super::valid_package(name));
    }
    None
}

#[derive(Clone, Copy)]
struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    fn u16(self, at: usize) -> Option<u16> {
        let bytes = self.0.get(at..at.checked_add(2)?)?;
        Some(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    fn u32(self, at: usize) -> Option<u32> {
        let bytes = self.0.get(at..at.checked_add(4)?)?;
        Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }
}

/// The string pool of the file, read lazily.
struct Pool<'a> {
    chunk: Bytes<'a>,
    count: u32,
    /// Where the table of string offsets starts in the chunk.
    offsets: usize,
    /// Where the strings start in the chunk.
    strings: usize,
    utf8: bool,
}

impl<'a> Pool<'a> {
    fn read(chunk: Bytes<'a>, header: usize) -> Option<Self> {
        Some(Self {
            chunk,
            count: chunk.u32(8)?,
            offsets: header,
            strings: chunk.u32(20)? as usize,
            utf8: chunk.u32(16)? & UTF8_FLAG != 0,
        })
    }

    fn get(&self, index: u32) -> Option<String> {
        if index >= self.count {
            return None;
        }
        let entry = self.chunk.u32(self.offsets + index as usize * 4)? as usize;
        let at = self.strings.checked_add(entry)?;
        if self.utf8 {
            // Length in UTF-16 units, then in bytes, each in one or two bytes.
            let (_, at) = self.utf8_length(at)?;
            let (length, at) = self.utf8_length(at)?;
            let bytes = self.chunk.0.get(at..at.checked_add(length)?)?;
            String::from_utf8(bytes.to_vec()).ok()
        } else {
            let first = usize::from(self.chunk.u16(at)?);
            let (length, at) = if first & 0x8000 != 0 {
                let second = usize::from(self.chunk.u16(at + 2)?);
                (((first & 0x7fff) << 16) | second, at + 4)
            } else {
                (first, at + 2)
            };
            let units = (0..length)
                .map(|unit| self.chunk.u16(at + unit * 2))
                .collect::<Option<Vec<u16>>>()?;
            String::from_utf16(&units).ok()
        }
    }

    fn utf8_length(&self, at: usize) -> Option<(usize, usize)> {
        let first = usize::from(*self.chunk.0.get(at)?);
        if first & 0x80 != 0 {
            let second = usize::from(*self.chunk.0.get(at + 1)?);
            Some((((first & 0x7f) << 8) | second, at + 2))
        } else {
            Some((first, at + 1))
        }
    }
}
