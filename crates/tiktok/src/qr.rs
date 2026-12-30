//! QR codes for the login link: a PNG and a block-character drawing.

use crate::error::{Error, Result};
use qrcode::{Color, QrCode};

/// Pixels per module, and modules of white border.
const SCALE: usize = 8;
const QUIET: usize = 4;

/// The PNG bytes and a terminal drawing of a QR code for `link`.
pub fn render(link: &str) -> Result<(Vec<u8>, String)> {
    let code =
        QrCode::new(link.as_bytes()).map_err(|e| Error::Protocol(format!("QR code: {e}")))?;
    let width = code.width();
    let colors = code.to_colors();
    let dark = |x: isize, y: isize| -> bool {
        x >= 0
            && y >= 0
            && (x as usize) < width
            && (y as usize) < width
            && colors[y as usize * width + x as usize] == Color::Dark
    };

    let size = (width + 2 * QUIET) * SCALE;
    let mut pixels = vec![255u8; size * size];
    for y in 0..width {
        for x in 0..width {
            if colors[y * width + x] == Color::Dark {
                for dy in 0..SCALE {
                    let row = (y + QUIET) * SCALE + dy;
                    let start = row * size + (x + QUIET) * SCALE;
                    pixels[start..start + SCALE].fill(0);
                }
            }
        }
    }
    let mut png = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png, size as u32, size as u32);
        encoder.set_color(png::ColorType::Grayscale);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|e| Error::Protocol(format!("PNG: {e}")))?;
        writer
            .write_image_data(&pixels)
            .map_err(|e| Error::Protocol(format!("PNG: {e}")))?;
    }

    // Two rows per line: upper half block, lower half block, full, space.
    // Light modules are drawn, so the code reads on a dark terminal.
    let mut text = String::new();
    let border = 2isize;
    let mut y = -border;
    while y < width as isize + border {
        for x in -border..width as isize + border {
            text.push(match (dark(x, y), dark(x, y + 1)) {
                (false, false) => '█',
                (false, true) => '▀',
                (true, false) => '▄',
                (true, true) => ' ',
            });
        }
        text.push('\n');
        y += 2;
    }
    Ok((png, text))
}

#[cfg(test)]
mod tests {
    #[test]
    fn renders_png_and_text() {
        let (png, text) = super::render("https://www.tiktok.com/t/ZG9ajNs3SVpmJ-2Oh7Y/").unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert!(text.lines().count() > 10);
    }
}
