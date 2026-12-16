//! QR code rendering to PNG files and compact Unicode terminal art.

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use qrcode::{Color, QrCode};

use crate::error::{Error, Result};

const QUIET_ZONE: usize = 4;
const MODULE_PX: usize = 8;

/// Renders `data` as a crisp black-on-white QR code PNG file at `path`.
pub fn write_qr_png(data: &str, path: &Path) -> Result<()> {
    let code = QrCode::new(data.as_bytes())
        .map_err(|err| Error::Protocol(format!("QR encode failed: {err}")))?;
    let width = code.width();
    let total_modules = width + QUIET_ZONE * 2;
    let img_px = total_modules * MODULE_PX;

    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|err| Error::Storage(format!("create QR output directory: {err}")))?;
        }
    }

    let mut pixels = vec![255u8; img_px * img_px];
    for my in 0..width {
        for mx in 0..width {
            if code[(mx, my)] == Color::Dark {
                let start_x = (mx + QUIET_ZONE) * MODULE_PX;
                let start_y = (my + QUIET_ZONE) * MODULE_PX;
                for dy in 0..MODULE_PX {
                    let row = (start_y + dy) * img_px;
                    for dx in 0..MODULE_PX {
                        pixels[row + start_x + dx] = 0;
                    }
                }
            }
        }
    }

    let file = File::create(path)
        .map_err(|err| Error::Storage(format!("create QR PNG {}: {err}", path.display())))?;
    let writer = BufWriter::new(file);
    let mut encoder = png::Encoder::new(writer, img_px as u32, img_px as u32);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Eight);
    let mut png_writer = encoder
        .write_header()
        .map_err(|err| Error::Storage(format!("write QR PNG header: {err}")))?;
    png_writer
        .write_image_data(&pixels)
        .map_err(|err| Error::Storage(format!("write QR PNG data: {err}")))?;

    Ok(())
}

/// Renders `data` as compact Unicode half-block terminal art (`▀`, `▄`, `█`, ` `).
///
/// Uses light background blocks for white modules and dark blocks for dark modules
/// with a 2-module quiet zone so phone cameras scan reliably on dark terminals.
pub fn render_qr_terminal(data: &str) -> Result<String> {
    let code = QrCode::new(data.as_bytes())
        .map_err(|err| Error::Protocol(format!("QR encode failed: {err}")))?;
    let w = code.width();
    let quiet = 2usize;
    let total = w + quiet * 2;

    let is_light = |x: usize, y: usize| -> bool {
        if x < quiet || y < quiet || x >= quiet + w || y >= quiet + w {
            true
        } else {
            code[(x - quiet, y - quiet)] == Color::Light
        }
    };

    let mut out = String::new();
    let mut y = 0;
    while y < total {
        for x in 0..total {
            let top = is_light(x, y);
            let bottom = if y + 1 < total {
                is_light(x, y + 1)
            } else {
                true
            };
            let ch = match (top, bottom) {
                (true, true) => '█',
                (true, false) => '▀',
                (false, true) => '▄',
                (false, false) => ' ',
            };
            out.push(ch);
        }
        out.push('\n');
        y += 2;
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_terminal_and_png() {
        let url = "https://discord.com/ra/UZ0-kOVzXDZTFVV5_QlpURSO2BQHrtkKWHNpIGoDI0k";
        let ascii = render_qr_terminal(url).expect("terminal qr");
        assert!(ascii.lines().count() > 10);

        let path = std::env::temp_dir().join(format!(
            "crm-chat-discord-qr-test-{}.png",
            std::process::id()
        ));
        write_qr_png(url, &path).expect("png qr");
        let bytes = std::fs::read(&path).expect("read png");
        let _ = std::fs::remove_file(&path);
        assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(bytes.len() > 200);
    }
}
