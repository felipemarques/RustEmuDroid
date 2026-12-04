//! The mascot in the accent colour the person chose.
//!
//! The art (`assets/rustemudroid.png`) has three inks: a dark outline, the
//! red-orange shell and the mint visor and buttons. Every pixel of the shell
//! is that one colour or its anti-aliased blend with the outline, so the
//! shell is taken out as its own layer: each pixel whose hue is in the
//! shell's red-orange range is split, in linear light, into how much shell
//! it holds over the outline (plus a small remainder, kept as it is), and
//! the shell part is swapped for the accent's shell colour. The outline, the
//! visor, the alpha and every soft edge keep their place; the orange accent
//! gives back the original art byte for byte.
//!
//! The accent's shell colour is worked out in OKLCH: the accent's hue, and
//! the original shell's lightness and chroma relative to the orange accent
//! applied to the accent's, kept inside sRGB by giving up chroma or, for
//! light hues such as amber, by moving towards the accent's own lightness.
//! Near the visor's hue the shell stays darker than the visor so that it
//! still glows.
//!
//! Each accent's pixels are worked out once per process and kept; each
//! window keeps one texture per accent it has shown ([`Brand`]), and the
//! window's icon follows (on Windows the small and large icons; elsewhere
//! through the viewport where the desktop allows it). The icon of the
//! executable file and of shortcuts stays the original one.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock},
};

use eframe::egui::{self, ColorImage};

use super::look::Accent;

/// The art, as embedded in the program.
pub(crate) const PNG: &[u8] = include_bytes!("../../assets/rustemudroid.png");

/// The inks of the art, in sRGB.
pub(crate) const SHELL: [u8; 3] = [251, 69, 36];
pub(crate) const OUTLINE: [u8; 3] = [7, 8, 30];
pub(crate) const VISOR: [u8; 3] = [84, 246, 162];

/// The art's pixels, straight (not premultiplied) RGBA.
pub(crate) struct Art {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

fn source() -> &'static Arc<Art> {
    static SOURCE: OnceLock<Arc<Art>> = OnceLock::new();
    SOURCE.get_or_init(|| {
        let icon = eframe::icon_data::from_png_bytes(PNG).expect("the embedded art decodes");
        Arc::new(Art {
            width: icon.width as usize,
            height: icon.height as usize,
            rgba: icon.rgba,
        })
    })
}

/// The art in `accent`, worked out the first time it is asked for.
pub(crate) fn art(accent: Accent) -> Arc<Art> {
    static ARTS: OnceLock<Mutex<HashMap<Accent, Arc<Art>>>> = OnceLock::new();
    let source = source();
    if accent == Accent::default() {
        return source.clone();
    }
    let arts = ARTS.get_or_init(Default::default);
    if let Some(art) = arts.lock().unwrap().get(&accent) {
        return art.clone();
    }
    // Worked out outside the lock: another window may ask for another accent.
    let art = Arc::new(Art {
        width: source.width,
        height: source.height,
        rgba: recolor(&source.rgba, shell(accent)),
    });
    arts.lock().unwrap().entry(accent).or_insert(art).clone()
}

pub(crate) fn image(accent: Accent) -> ColorImage {
    let art = art(accent);
    ColorImage::from_rgba_unmultiplied([art.width, art.height], &art.rgba)
}

/// The art in `accent` scaled down to `size` × `size`, for icons.
pub(crate) fn icon_rgba(size: u32, accent: Accent) -> Vec<u8> {
    let art = art(accent);
    scale(&art.rgba, art.width as u32, art.height as u32, size)
}

/// Averages the pixels that fall into each of the new ones (alpha
/// weighted), for a clean small icon from a large one.
pub(crate) fn scale(rgba: &[u8], width: u32, height: u32, size: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        let (y0, y1) = (
            y * height / size,
            ((y + 1) * height / size).max(y * height / size + 1),
        );
        for x in 0..size {
            let (x0, x1) = (
                x * width / size,
                ((x + 1) * width / size).max(x * width / size + 1),
            );
            let mut sum = [0u64; 4];
            for sy in y0..y1.min(height) {
                for sx in x0..x1.min(width) {
                    let i = ((sy * width + sx) * 4) as usize;
                    let alpha = rgba[i + 3] as u64;
                    for c in 0..3 {
                        sum[c] += rgba[i + c] as u64 * alpha;
                    }
                    sum[3] += alpha;
                }
            }
            let count = ((y1.min(height) - y0) * (x1.min(width) - x0)).max(1) as u64;
            if sum[3] == 0 {
                out.extend([0, 0, 0, 0]);
            } else {
                out.extend([
                    (sum[0] / sum[3]) as u8,
                    (sum[1] / sum[3]) as u8,
                    (sum[2] / sum[3]) as u8,
                    (sum[3] / count) as u8,
                ]);
            }
        }
    }
    out
}

/// The colour of the shell in `accent`.
pub(crate) fn shell(accent: Accent) -> [u8; 3] {
    if accent == Accent::default() {
        return SHELL;
    }
    let [shell_l, shell_c, _] = lch(SHELL);
    let [orange_l, orange_c, _] = lch(Accent::default().rgb());
    let [accent_l, accent_c, hue] = lch(accent.rgb());
    let [visor_l, _, visor_hue] = lch(VISOR);
    let wanted_c = accent_c * shell_c / orange_c;
    let mut low = accent_l * shell_l / orange_l;
    let mut high = accent_l;
    if hue_distance(hue, visor_hue) < VISOR_HUES {
        high = high.min(visor_l - VISOR_GAP);
        low = low.min(high);
    }
    // From the wanted lightness towards the accent's, the first that holds
    // clearly more of the wanted chroma.
    let mut best = (low, wanted_c.min(max_chroma(low, hue)));
    for step in 1..=40 {
        let l = low + (high - low) * f64::from(step) / 40.;
        let c = wanted_c.min(max_chroma(l, hue));
        if c > best.1 + 0.004 {
            best = (l, c);
        }
    }
    let linear = from_lch(best.0, best.1, hue);
    linear.map(|c| encode(c.clamp(0., 1.)))
}

/// Hues this close to the visor's keep the shell darker than the visor.
const VISOR_HUES: f64 = 45.;
const VISOR_GAP: f64 = 0.11;

/// The art with its shell in `target`; `target` = [`SHELL`] changes
/// nothing.
pub(crate) fn recolor(rgba: &[u8], target: [u8; 3]) -> Vec<u8> {
    let shell = SHELL.map(decode);
    let outline = OUTLINE.map(decode);
    let delta: [f64; 3] = std::array::from_fn(|c| decode(target[c]) - shell[c]);
    let line: [f64; 3] = std::array::from_fn(|c| shell[c] - outline[c]);
    let length = dot(line, line);
    let [_, _, shell_hue] = lch(SHELL);
    let mut done: HashMap<[u8; 3], [u8; 3]> = HashMap::new();
    let mut out = rgba.to_vec();
    for pixel in out.chunks_exact_mut(4) {
        if pixel[3] == 0 {
            continue;
        }
        let color = [pixel[0], pixel[1], pixel[2]];
        let new = *done.entry(color).or_insert_with(|| {
            let [_, chroma, hue] = lch(color);
            let weight =
                smooth(0.01, 0.03, chroma) * (1. - smooth(45., 75., hue_distance(hue, shell_hue)));
            if weight == 0. {
                return color;
            }
            let linear = color.map(decode);
            let over: [f64; 3] = std::array::from_fn(|c| linear[c] - outline[c]);
            let amount = (dot(over, line) / length).clamp(0., 1.);
            let rest: [f64; 3] = std::array::from_fn(|c| over[c] - amount * line[c]);
            // Only blends of the shell and the outline are the shell's.
            let weight = weight * (1. - smooth(0.04, 0.08, dot(rest, rest).sqrt()));
            if weight == 0. {
                return color;
            }
            std::array::from_fn(|c| encode((linear[c] + weight * amount * delta[c]).clamp(0., 1.)))
        });
        pixel[..3].copy_from_slice(&new);
    }
    out
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn smooth(start: f64, end: f64, value: f64) -> f64 {
    let x = ((value - start) / (end - start)).clamp(0., 1.);
    x * x * (3. - 2. * x)
}

/// Degrees between two hues, 0 to 180.
pub(crate) fn hue_distance(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(360.);
    d.min(360. - d)
}

fn decode(c: u8) -> f64 {
    static TABLE: OnceLock<[f64; 256]> = OnceLock::new();
    TABLE.get_or_init(|| {
        std::array::from_fn(|i| {
            let c = i as f64 / 255.;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        })
    })[usize::from(c)]
}

fn encode(c: f64) -> u8 {
    let c = if c <= 0.003_130_8 {
        12.92 * c
    } else {
        1.055 * c.powf(1. / 2.4) - 0.055
    };
    (c * 255.).round().clamp(0., 255.) as u8
}

fn oklab([r, g, b]: [f64; 3]) -> [f64; 3] {
    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
    [
        0.210_454_255_3 * l + 0.793_617_785 * m - 0.004_072_046_8 * s,
        1.977_998_495_1 * l - 2.428_592_205 * m + 0.450_593_709_9 * s,
        0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766 * s,
    ]
}

fn linear_from_oklab([l, a, b]: [f64; 3]) -> [f64; 3] {
    let l_ = (l + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
    let m_ = (l - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
    let s_ = (l - 0.089_484_177_5 * a - 1.291_485_548 * b).powi(3);
    [
        4.076_741_662_1 * l_ - 3.307_711_591_3 * m_ + 0.230_969_929_2 * s_,
        -1.268_438_004_6 * l_ + 2.609_757_401_1 * m_ - 0.341_319_396_5 * s_,
        -0.004_196_086_3 * l_ - 0.703_418_614_7 * m_ + 1.707_614_701 * s_,
    ]
}

/// Lightness, chroma and hue (degrees) in OKLCH of an sRGB colour.
pub(crate) fn lch(rgb: [u8; 3]) -> [f64; 3] {
    let [l, a, b] = oklab(rgb.map(decode));
    [l, a.hypot(b), b.atan2(a).to_degrees().rem_euclid(360.)]
}

fn from_lch(l: f64, c: f64, hue: f64) -> [f64; 3] {
    let (sin, cos) = hue.to_radians().sin_cos();
    linear_from_oklab([l, c * cos, c * sin])
}

fn in_gamut(linear: [f64; 3]) -> bool {
    linear.iter().all(|c| (-1e-4..=1. + 1e-4).contains(c))
}

/// The most chroma sRGB holds at lightness `l` and `hue`.
fn max_chroma(l: f64, hue: f64) -> f64 {
    let (mut low, mut high) = (0., 0.4);
    for _ in 0..30 {
        let middle = (low + high) / 2.;
        if in_gamut(from_lch(l, middle, hue)) {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}

/// The mascot of one window: a texture for each accent it has shown, and
/// the window's icon in the accent shown.
pub(crate) struct Brand {
    accent: Accent,
    textures: Vec<(Accent, egui::TextureHandle)>,
    icon: Option<WindowIcon>,
}

impl From<egui::TextureHandle> for Brand {
    /// The original art already loaded; the other accents are loaded when
    /// shown.
    fn from(texture: egui::TextureHandle) -> Self {
        Self {
            accent: Accent::default(),
            textures: vec![(Accent::default(), texture)],
            icon: None,
        }
    }
}

impl Brand {
    /// A window's mascot whose window icon follows the accent too.
    pub(crate) fn with_icon(texture: egui::TextureHandle, icon: Option<WindowIcon>) -> Self {
        Self {
            icon,
            ..Self::from(texture)
        }
    }

    /// The texture of the accent shown.
    pub(crate) fn id(&self) -> egui::TextureId {
        self.texture(self.accent)
            .or_else(|| self.texture(Accent::default()))
            .map_or_else(egui::TextureId::default, egui::TextureHandle::id)
    }

    fn texture(&self, accent: Accent) -> Option<&egui::TextureHandle> {
        self.textures
            .iter()
            .find(|(shown, _)| *shown == accent)
            .map(|(_, texture)| texture)
    }

    /// Shows the mascot in `accent` from this frame on, loading its texture
    /// the first time, and puts the window's icon in it.
    pub(crate) fn follow(&mut self, ctx: &egui::Context, accent: Accent) {
        if self.texture(accent).is_none() {
            let image = image(accent);
            #[cfg(windows)]
            let pixels = image.clone();
            let texture = ctx.load_texture(
                format!("RustEmuDroid-{}", accent.tag()),
                image,
                egui::TextureOptions::LINEAR,
            );
            // Windows: the brand may be drawn over the engine's picture.
            #[cfg(windows)]
            crate::display::remember_texture(texture.id(), &pixels);
            self.textures.push((accent, texture));
        }
        self.accent = accent;
        if let Some(icon) = &mut self.icon {
            icon.show(ctx, accent);
        }
    }
}

#[cfg(windows)]
pub(crate) use super::window_icon::WindowIcon;

/// The window's icon, sent through the viewport (X11 shows it; some
/// desktops take the icon from the app's desktop entry instead).
#[cfg(not(windows))]
pub(crate) struct WindowIcon {
    /// The window opened with the original icon.
    shown: Accent,
}

#[cfg(not(windows))]
impl WindowIcon {
    pub(crate) fn new() -> Self {
        Self {
            shown: Accent::default(),
        }
    }

    fn show(&mut self, ctx: &egui::Context, accent: Accent) {
        if self.shown == accent {
            return;
        }
        self.shown = accent;
        const SIZE: u32 = 256;
        ctx.send_viewport_cmd(egui::ViewportCommand::Icon(Some(Arc::new(
            egui::IconData {
                rgba: icon_rgba(SIZE, accent),
                width: SIZE,
                height: SIZE,
            },
        ))));
    }
}

#[cfg(test)]
mod tests;
