use std::{collections::HashMap, sync::Arc};

use eframe::egui::{self, Color32};

use super::*;
use crate::ui::theme;

fn opaque(rgb: [u8; 3]) -> Color32 {
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

/// How many fully drawn pixels have each colour.
fn counts(rgba: &[u8]) -> HashMap<[u8; 3], usize> {
    let mut counts = HashMap::new();
    for pixel in rgba.chunks_exact(4).filter(|pixel| pixel[3] >= 250) {
        *counts.entry([pixel[0], pixel[1], pixel[2]]).or_default() += 1;
    }
    counts
}

fn most_common(rgba: &[u8], keep: impl Fn([u8; 3]) -> bool) -> [u8; 3] {
    counts(rgba)
        .into_iter()
        .filter(|(color, _)| keep(*color))
        .max_by_key(|(_, count)| *count)
        .unwrap()
        .0
}

/// Distance of two colours in OKLab.
fn distance(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (a, b) = (oklab(a.map(decode)), oklab(b.map(decode)));
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn near(a: [u8; 3], b: [u8; 3], by: u8) -> bool {
    a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= by)
}

/// How many fully drawn pixels are within `by` of `ink`.
fn coverage(rgba: &[u8], ink: [u8; 3], by: u8) -> usize {
    rgba.chunks_exact(4)
        .filter(|pixel| pixel[3] >= 250 && near([pixel[0], pixel[1], pixel[2]], ink, by))
        .count()
}

#[test]
fn the_inks_are_those_of_the_art() {
    let art = source();
    assert_eq!((art.width, art.height), (512, 512));
    let all = 512 * 512;
    // The shell and the outline cover most of the picture, the visor and
    // its buttons a little of it.
    assert!(coverage(&art.rgba, SHELL, 6) > all / 5);
    assert!(coverage(&art.rgba, OUTLINE, 6) > all / 5);
    assert!(coverage(&art.rgba, VISOR, 10) > all / 100);
    // Each is the most common colour of its kind.
    let saturated = |color: [u8; 3]| lch(color)[1] > 0.1;
    let shell_like = |color: [u8; 3]| near(color, SHELL, 6);
    assert_eq!(most_common(&art.rgba, shell_like), SHELL);
    assert_eq!(most_common(&art.rgba, |color| lch(color)[0] < 0.2), OUTLINE);
    assert_eq!(
        most_common(&art.rgba, |color| saturated(color)
            && (120.0..200.).contains(&lch(color)[2])),
        VISOR
    );
}

#[test]
fn the_original_colour_leaves_the_art_as_it_is() {
    let original = eframe::icon_data::from_png_bytes(PNG).unwrap().rgba;
    assert_eq!(art(Accent::Orange).rgba, original);
    assert_eq!(shell(Accent::Orange), SHELL);
    // The recolouring itself, asked for the art's own shell, changes no
    // pixel by more than rounding.
    let same = recolor(&original, SHELL);
    assert_eq!(same.len(), original.len());
    let worst = same
        .iter()
        .zip(&original)
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap();
    assert!(worst <= 1, "{worst}");
}

#[test]
fn every_accent_keeps_alpha_outline_and_visor() {
    let original = &source().rgba;
    for accent in Accent::ALL {
        let art = art(accent);
        assert_eq!(art.rgba.len(), original.len());
        let mut changed = 0;
        for (new, old) in art.rgba.chunks_exact(4).zip(original.chunks_exact(4)) {
            assert_eq!(new[3], old[3], "{accent:?}: alpha");
            let color = [old[0], old[1], old[2]];
            if near(color, OUTLINE, 4) || near(color, VISOR, 12) {
                assert_eq!(new, old, "{accent:?}: {color:?}");
            }
            // Colours far from the shell's hue stay (the visor, its
            // buttons and their edges).
            let [_, chroma, hue] = lch(color);
            if chroma > 0.05 && hue_distance(hue, lch(SHELL)[2]) > 90. {
                assert_eq!(new, old, "{accent:?}: {color:?}");
            }
            changed += usize::from(new != old);
        }
        if accent == Accent::Orange {
            assert_eq!(changed, 0);
        } else {
            // The shell is about a quarter of the picture.
            assert!(changed > 512 * 512 / 5, "{accent:?}: {changed}");
        }
    }
}

#[test]
fn the_shell_takes_the_hue_of_the_accent() {
    let original = &source().rgba;
    for accent in Accent::ALL {
        if accent == Accent::Orange {
            continue;
        }
        let art = art(accent);
        // Where the art has its shell, the new art has the accent's shell.
        let mut shell_pixels = 0;
        for (new, old) in art.rgba.chunks_exact(4).zip(original.chunks_exact(4)) {
            if old[3] >= 250 && near([old[0], old[1], old[2]], SHELL, 3) {
                // Perceptually the same (sRGB channels near zero move a lot for
                // little light).
                let apart = distance([new[0], new[1], new[2]], shell(accent));
                assert!(apart < 0.02, "{accent:?}: {new:?} {apart}");
                shell_pixels += 1;
            }
        }
        assert!(shell_pixels > 512 * 512 / 8, "{shell_pixels}");
        let [_, chroma, hue] = lch(shell(accent));
        let wanted = lch(accent.rgb())[2];
        assert!(
            hue_distance(hue, wanted) < 2.,
            "{accent:?}: {hue} ≠ {wanted}"
        );
        assert!(chroma > 0.1, "{accent:?}: {chroma}");
        // And it is the most common colour among the saturated ones.
        let dominant = most_common(&art.rgba, |color| lch(color)[1] > 0.1);
        assert!(
            hue_distance(lch(dominant)[2], wanted) < 3.,
            "{accent:?}: {dominant:?}"
        );
    }
}

#[test]
fn every_shell_reads_on_the_dark_theme_and_the_visor_still_glows() {
    let glass = theme::over(theme::GLASS, theme::BASE);
    let [visor_l, _, visor_hue] = lch(VISOR);
    for accent in Accent::ALL {
        let shell = shell(accent);
        // WCAG's 3:1 for graphics, on the page, the bars and the dialogs.
        for surface in [theme::BASE, theme::RAIL, theme::SURFACE, glass] {
            let ratio = theme::contrast(opaque(shell), surface);
            assert!(ratio >= 3., "{accent:?} on {surface:?}: {ratio:.2}");
        }
        // Against the outline too, so the shapes stay apart.
        assert!(theme::contrast(opaque(shell), opaque(OUTLINE)) >= 3.);
        // The visor stands out from the shell: by hue, or by being lighter.
        let [shell_l, _, hue] = lch(shell);
        assert!(
            hue_distance(hue, visor_hue) >= VISOR_HUES || visor_l - shell_l >= VISOR_GAP - 0.005,
            "{accent:?}"
        );
    }
}

#[test]
fn each_accent_is_worked_out_once_and_each_window_loads_it_once() {
    assert!(Arc::ptr_eq(&art(Accent::Cyan), &art(Accent::Cyan)));
    assert!(Arc::ptr_eq(&art(Accent::Orange), source()));
    let ctx = egui::Context::default();
    let original = ctx.load_texture("brand", image(Accent::Orange), Default::default());
    let original_id = original.id();
    let mut brand = Brand::from(original);
    assert_eq!(brand.id(), original_id);
    brand.follow(&ctx, Accent::Cyan);
    let cyan = brand.id();
    assert_ne!(cyan, original_id);
    brand.follow(&ctx, Accent::Cyan);
    assert_eq!(brand.id(), cyan);
    brand.follow(&ctx, Accent::Orange);
    assert_eq!(brand.id(), original_id);
    brand.follow(&ctx, Accent::Cyan);
    assert_eq!(brand.id(), cyan);
    assert_eq!(brand.textures.len(), 2);
    for accent in Accent::ALL {
        brand.follow(&ctx, accent);
    }
    assert_eq!(brand.textures.len(), Accent::ALL.len());
    let ids: std::collections::HashSet<_> = brand.textures.iter().map(|(_, t)| t.id()).collect();
    assert_eq!(ids.len(), Accent::ALL.len());
}

#[test]
fn icons_are_the_recoloured_art_scaled_down() {
    let orange = icon_rgba(32, Accent::Orange);
    let cyan = icon_rgba(32, Accent::Cyan);
    assert_eq!((orange.len(), cyan.len()), (32 * 32 * 4, 32 * 32 * 4));
    assert_ne!(orange, cyan);
    assert!(
        orange
            .chunks_exact(4)
            .zip(cyan.chunks_exact(4))
            .all(|(a, b)| a[3] == b[3])
    );
    let shell = most_common(&cyan, |color| lch(color)[1] > 0.1);
    assert!(hue_distance(lch(shell)[2], lch(Accent::Cyan.rgb())[2]) < 4.);
}

/// The mascot pictures Android Home shows for the other accents
/// (`android/home/mascot`, copied into the APK by its build script) are this
/// recolouring. `RUSTEMUDROID_WRITE_HOME_MASCOTS=1` writes them again.
#[test]
fn android_home_has_the_mascot_in_every_accent() {
    const SIZE: u32 = 256;
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("android/home/mascot");
    let write = std::env::var_os("RUSTEMUDROID_WRITE_HOME_MASCOTS").is_some();
    let mut found = Vec::new();
    for accent in Accent::ALL {
        let path = folder.join(format!("brand_{}.png", accent.tag()));
        if accent == Accent::default() {
            // Home shows the original art itself.
            assert!(!path.exists());
            continue;
        }
        let rgba = icon_rgba(SIZE, accent);
        if write {
            std::fs::create_dir_all(&folder).unwrap();
            let file = std::io::BufWriter::new(std::fs::File::create(&path).unwrap());
            let mut encoder = png::Encoder::new(file, SIZE, SIZE);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.set_compression(png::Compression::High);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&rgba).unwrap();
            writer.finish().unwrap();
        }
        let picture = eframe::icon_data::from_png_bytes(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!((picture.width, picture.height), (SIZE, SIZE));
        // Within rounding: the platforms' maths libraries may differ in the
        // last bit.
        assert!(
            picture
                .rgba
                .iter()
                .zip(&rgba)
                .all(|(a, b)| a.abs_diff(*b) <= 1),
            "{} differs: run this test with RUSTEMUDROID_WRITE_HOME_MASCOTS=1",
            path.display()
        );
        found.push(path);
    }
    let mut listed: Vec<_> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    listed.sort();
    found.sort();
    assert_eq!(listed, found);
}
