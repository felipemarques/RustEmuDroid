//! The items' icons. Nothing is downloaded until the dialog opens; each
//! icon then comes from the repository as the APKs do (HTTPS, that host
//! only, the pinned size and SHA-256 checked before it is shown), is kept
//! in `try-it-pictures` next to `launcher.json` and is decoded off the UI
//! thread. The textures are freed when the dialog closes.

use super::catalog::{self, Item, MAX_PICTURE, Picture};
use super::fetch::{Refusal, client, copy_verified};
use eframe::egui;
use std::{
    collections::HashMap,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64},
    },
};

/// The folder of the cached pictures, next to `launcher.json`.
pub(super) const FOLDER: &str = "try-it-pictures";
/// A picture larger than this on either side is refused.
const MAX_SIDE: u32 = 1024;

/// A picture ready to become a texture.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Decoded {
    pub size: [usize; 2],
    pub rgba: Vec<u8>,
}

type Pending = Arc<Mutex<Option<Result<Decoded, String>>>>;

enum Slot {
    Loading(Pending),
    Ready(egui::TextureHandle),
    Failed,
}

/// The icons of the open dialog, by item id.
#[derive(Default)]
pub(super) struct Pictures {
    slots: HashMap<String, Slot>,
}

impl Pictures {
    /// Starts loading the icons not asked for yet.
    pub(super) fn ensure(&mut self, items: &[Item], folder: &Path, ctx: &egui::Context) {
        for item in items {
            if self.slots.contains_key(&item.id) {
                continue;
            }
            let pending = Pending::default();
            let (picture, package) = (item.icon.clone(), item.package.clone());
            let (folder, ctx, done) = (folder.to_owned(), ctx.clone(), Arc::clone(&pending));
            let started = std::thread::Builder::new()
                .name("try-it-picture".into())
                .spawn(move || {
                    let result = load(&picture, &package, &folder);
                    *done.lock().unwrap_or_else(|poison| poison.into_inner()) = Some(result);
                    ctx.request_repaint();
                });
            let slot = if started.is_ok() {
                Slot::Loading(pending)
            } else {
                Slot::Failed
            };
            self.slots.insert(item.id.clone(), slot);
        }
    }

    /// Turns the pictures decoded since the last frame into textures.
    pub(super) fn poll(&mut self, ctx: &egui::Context) {
        for (id, slot) in &mut self.slots {
            let Slot::Loading(pending) = slot else {
                continue;
            };
            let Some(result) = pending
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .take()
            else {
                continue;
            };
            *slot = match result {
                Ok(decoded) => {
                    let image =
                        egui::ColorImage::from_rgba_unmultiplied(decoded.size, &decoded.rgba);
                    let texture = ctx.load_texture(
                        format!("try-it-{id}"),
                        image.clone(),
                        egui::TextureOptions::LINEAR,
                    );
                    // Windows: over the engine's picture the dialog is painted by the
                    // overlay, which shows only the textures it was given.
                    #[cfg(windows)]
                    crate::display::remember_texture(texture.id(), &image);
                    Slot::Ready(texture)
                }
                Err(_) => Slot::Failed,
            };
        }
    }

    /// The texture of an item, once it is ready.
    pub(super) fn texture(&self, id: &str) -> Option<&egui::TextureHandle> {
        match self.slots.get(id) {
            Some(Slot::Ready(texture)) => Some(texture),
            _ => None,
        }
    }

    pub(super) fn loading(&self, id: &str) -> bool {
        matches!(self.slots.get(id), Some(Slot::Loading(_)))
    }

    /// Frees the textures; a load still running ends unseen.
    pub(super) fn clear(&mut self) {
        #[cfg(windows)]
        for slot in self.slots.values() {
            if let Slot::Ready(texture) = slot {
                crate::display::forget_texture(texture.id());
            }
        }
        self.slots.clear();
    }
}

/// The picture from the cache if it is still the pinned file, otherwise
/// downloaded, checked, decoded and then cached.
pub(super) fn load(picture: &Picture, package: &str, folder: &Path) -> Result<Decoded, String> {
    // Checked again here: only allowed addresses reach the network.
    if !catalog::allowed_picture_url(&picture.url, package) || picture.size > MAX_PICTURE {
        return Err(format!("picture address not allowed: {}", picture.url));
    }
    let cached = cache_path(folder, picture);
    if let Ok(bytes) = std::fs::read(&cached)
        && verify(&bytes, picture).is_ok()
        && let Ok(decoded) = decode(&bytes)
    {
        return Ok(decoded);
    }
    let response = client()
        .and_then(|client| client.get(&picture.url).send())
        .map_err(|error| error.to_string())?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status()));
    }
    if response
        .content_length()
        .is_some_and(|length| length != picture.size)
    {
        return Err("wrong size".into());
    }
    let mut bytes = Vec::with_capacity(picture.size as usize);
    copy_verified(
        response,
        &mut bytes,
        picture.size,
        &picture.sha256,
        &AtomicU64::new(0),
        &AtomicBool::new(false),
    )
    .map_err(|refusal| format!("{refusal:?}"))?;
    let decoded = decode(&bytes)?;
    // Only a checked picture that decodes is kept.
    let _ = store(folder, &cached, &bytes);
    Ok(decoded)
}

/// Checks bytes against the pinned size and SHA-256.
pub(super) fn verify(bytes: &[u8], picture: &Picture) -> Result<(), Refusal> {
    copy_verified(
        bytes,
        std::io::sink(),
        picture.size,
        &picture.sha256,
        &AtomicU64::new(0),
        &AtomicBool::new(false),
    )
}

/// The cached file is named by its SHA-256, so a new pin never reads an
/// old picture.
pub(super) fn cache_path(folder: &Path, picture: &Picture) -> PathBuf {
    folder.join(format!("{}.png", picture.sha256))
}

fn store(folder: &Path, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(bytes)?;
    file.persist(path).map(drop).map_err(|error| error.error)
}

/// Decodes a PNG into RGBA, refusing one larger than [`MAX_SIDE`].
pub(super) fn decode(bytes: &[u8]) -> Result<Decoded, String> {
    let mut decoder = png::Decoder::new_with_limits(
        std::io::Cursor::new(bytes),
        png::Limits {
            bytes: 4 * (MAX_SIDE as usize) * (MAX_SIDE as usize) * 2,
        },
    );
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|error| error.to_string())?;
    let (width, height) = (reader.info().width, reader.info().height);
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return Err(format!("picture of {width}×{height}"));
    }
    let mut buffer = vec![0; reader.output_buffer_size().ok_or("picture too large")?];
    let info = reader
        .next_frame(&mut buffer)
        .map_err(|error| error.to_string())?;
    buffer.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => buffer,
        png::ColorType::Rgb => buffer
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => buffer
            .chunks_exact(2)
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Grayscale => buffer.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return Err("indexed picture left undecoded".into()),
    };
    Ok(Decoded {
        size: [width as usize, height as usize],
        rgba,
    })
}
