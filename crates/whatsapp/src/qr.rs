//! The login QR code, drawn as a PNG file and as terminal text.

use std::path::Path;

use qrcode::render::unicode;
use qrcode::{Color, QrCode};

/// Pixels per QR module in the PNG.
const SCALE: usize = 8;
/// The white border around the code, in modules (the QR standard's four).
const QUIET: usize = 4;

/// Draws `text` as a QR code into a grayscale PNG at `path`.
pub fn write_png(text: &str, path: &Path) -> Result<(), String> {
    let code = QrCode::new(text.as_bytes()).map_err(|error| error.to_string())?;
    let modules = code.width();
    let colors = code.to_colors();
    let side = (modules + 2 * QUIET) * SCALE;
    let mut pixels = vec![255u8; side * side];
    for (index, color) in colors.iter().enumerate() {
        if *color != Color::Dark {
            continue;
        }
        let (x, y) = (index % modules + QUIET, index / modules + QUIET);
        for row in y * SCALE..(y + 1) * SCALE {
            pixels[row * side + x * SCALE..row * side + (x + 1) * SCALE].fill(0);
        }
    }
    let file = std::fs::File::create(path).map_err(|error| error.to_string())?;
    let side = u32::try_from(side).map_err(|error| error.to_string())?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), side, side);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|error| error.to_string())?;
    writer
        .write_image_data(&pixels)
        .map_err(|error| error.to_string())?;
    writer.finish().map_err(|error| error.to_string())
}

/// Draws `text` as a QR code in terminal characters (two rows per line),
/// dark modules as spaces on a light background so it scans on a dark
/// terminal.
pub fn terminal(text: &str) -> Result<String, String> {
    let code = QrCode::new(text.as_bytes()).map_err(|error| error.to_string())?;
    Ok(code
        .render::<unicode::Dense1x2>()
        .dark_color(unicode::Dense1x2::Light)
        .light_color(unicode::Dense1x2::Dark)
        .quiet_zone(true)
        .build())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_has_the_code() {
        let dir = std::env::temp_dir().join(format!("crm-chat-whatsapp-qr-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("qr.png");
        write_png("2@abc,def,ghi,jkl,1", &path).unwrap();
        let decoder =
            png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&path).unwrap()));
        let reader = decoder.read_info().unwrap();
        let info = reader.info();
        assert_eq!(info.width, info.height);
        assert_eq!(info.width as usize % SCALE, 0);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(terminal("2@abc").unwrap().lines().count() > 5);
    }
}
