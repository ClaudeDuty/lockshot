//! The application icon, drawn in code: a white camera on a blue rounded square, with a keyhole
//! where the lens is (chosen on 2026-12-14). The same drawing gives the tray icon, the windows'
//! icons and `assets/lockshot.ico`, which the executables embed.

use lockshot_core::image::RgbaImage;

const BACKGROUND: [u8; 3] = [0x1E, 0x6F, 0xD9];
const FOREGROUND: [u8; 3] = [0xFF, 0xFF, 0xFF];
/// Samples per pixel along each axis, for antialiasing.
const SUPERSAMPLING: u32 = 4;

/// Renders the icon at `size` x `size` pixels. The design is laid out on a 32-unit grid.
pub fn app_icon(size: u32) -> RgbaImage {
    let size = size.max(1);
    let scale = 32.0 / size as f32;
    let samples = (SUPERSAMPLING * SUPERSAMPLING) as f32;
    let mut pixels = Vec::with_capacity(size as usize * size as usize * 4);
    for py in 0..size {
        for px in 0..size {
            let mut coverage = 0.0;
            let mut foreground = 0.0;
            for sy in 0..SUPERSAMPLING {
                for sx in 0..SUPERSAMPLING {
                    let x = (px as f32 + (sx as f32 + 0.5) / SUPERSAMPLING as f32) * scale;
                    let y = (py as f32 + (sy as f32 + 0.5) / SUPERSAMPLING as f32) * scale;
                    if in_rounded_rect(x, y, 0.0, 0.0, 32.0, 32.0, 7.0) {
                        coverage += 1.0;
                        if in_camera(x, y) {
                            foreground += 1.0;
                        }
                    }
                }
            }
            let mix = if coverage > 0.0 {
                foreground / coverage
            } else {
                0.0
            };
            for channel in 0..3 {
                let value =
                    BACKGROUND[channel] as f32 * (1.0 - mix) + FOREGROUND[channel] as f32 * mix;
                pixels.push(value.round() as u8);
            }
            pixels.push((coverage / samples * 255.0).round() as u8);
        }
    }
    RgbaImage::new(size, size, pixels).expect("the buffer matches the icon size")
}

/// The white parts: the camera's body and its top, less the lens, plus the keyhole in the lens.
fn in_camera(x: f32, y: f32) -> bool {
    let body = in_rounded_rect(x, y, 5.0, 9.5, 27.0, 25.0, 2.0);
    // The raised top, narrower at the top edge.
    let top = (7.0..=9.5).contains(&y) && {
        let inset = (9.5 - y) / 2.5 * 1.6;
        (11.0 + inset..=21.0 - inset).contains(&x)
    };
    let lens = distance(x, y, 16.0, 17.0) <= 6.0;
    let keyhole = distance(x, y, 16.0, 15.8) <= 1.8 || {
        (16.5..=20.5).contains(&y) && {
            let half = 1.0 + (y - 16.5) / 4.0 * 0.6;
            (x - 16.0).abs() <= half
        }
    };
    ((body || top) && !lens) || keyhole
}

/// The icon file the executables embed: PNG images of every size Windows asks for.
pub fn app_icon_file() -> Vec<u8> {
    const SIZES: [u32; 6] = [16, 24, 32, 48, 64, 256];
    let images: Vec<Vec<u8>> = SIZES
        .iter()
        .map(|&size| app_icon(size).encode_png().expect("the icon encodes"))
        .collect();
    let mut file = Vec::new();
    file.extend(0u16.to_le_bytes());
    file.extend(1u16.to_le_bytes());
    file.extend((SIZES.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * SIZES.len();
    for (size, image) in SIZES.iter().zip(&images) {
        // 256 is written as 0.
        let side = u8::try_from(*size).unwrap_or(0);
        file.extend([side, side, 0, 0]);
        file.extend(1u16.to_le_bytes());
        file.extend(32u16.to_le_bytes());
        file.extend((image.len() as u32).to_le_bytes());
        file.extend((offset as u32).to_le_bytes());
        offset += image.len();
    }
    for image in images {
        file.extend(image);
    }
    file
}

fn in_rounded_rect(
    x: f32,
    y: f32,
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    radius: f32,
) -> bool {
    if x < left || x > right || y < top || y > bottom {
        return false;
    }
    let cx = x.clamp(left + radius, right - radius);
    let cy = y.clamp(top + radius, bottom - radius);
    distance(x, y, cx, cy) <= radius
}

fn distance(x: f32, y: f32, cx: f32, cy: f32) -> f32 {
    ((x - cx).powi(2) + (y - cy).powi(2)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_the_requested_size() {
        for size in [16, 32, 64] {
            let icon = app_icon(size);
            assert_eq!((icon.width(), icon.height()), (size, size));
        }
    }

    #[test]
    fn corners_are_transparent() {
        let icon = app_icon(32);
        for (x, y) in [(0, 0), (31, 0), (0, 31), (31, 31)] {
            assert_eq!(icon.pixel(x, y).unwrap()[3], 0, "({x}, {y})");
        }
    }

    #[test]
    fn draws_a_white_camera_with_a_keyhole_for_a_lens() {
        let icon = app_icon(32);
        let opaque = |rgb: [u8; 3]| [rgb[0], rgb[1], rgb[2], 255];
        assert_eq!(icon.pixel(3, 16), Some(opaque(BACKGROUND)), "background");
        assert_eq!(
            icon.pixel(16, 4),
            Some(opaque(BACKGROUND)),
            "above the camera"
        );
        assert_eq!(icon.pixel(7, 22), Some(opaque(FOREGROUND)), "body");
        assert_eq!(icon.pixel(16, 8), Some(opaque(FOREGROUND)), "top");
        assert_eq!(icon.pixel(12, 17), Some(opaque(BACKGROUND)), "lens");
        assert_eq!(icon.pixel(16, 15), Some(opaque(FOREGROUND)), "keyhole");
    }

    /// `assets/lockshot.ico` is this drawing; `LOCKSHOT_WRITE_ICON=1` writes it again after a
    /// change.
    #[test]
    fn the_embedded_icon_file_matches_the_drawing() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/lockshot.ico");
        let drawn = app_icon_file();
        if std::env::var_os("LOCKSHOT_WRITE_ICON").is_some() {
            std::fs::write(path, &drawn).unwrap();
        }
        let stored = std::fs::read(path).expect("assets/lockshot.ico exists");
        assert!(
            stored == drawn,
            "run with LOCKSHOT_WRITE_ICON=1 to write the icon again"
        );
        assert_eq!(&drawn[..6], [0, 0, 1, 0, 6, 0]);
    }
}
