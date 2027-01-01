//! Every format into what every network takes. The samples show a red disc
//! moving from left to right over nothing; two were made by ffmpeg, so the
//! readers are not only tested on the writers' own files.

use std::io::Write;

use crm_chat_core::{StickerFormat, StickerSpec};
use crm_chat_stickers::{convert, format, Converted};

const LOTTIE: &[u8] = include_bytes!("samples/moving.json");
const WEBM: &[u8] = include_bytes!("samples/moving.webm");
const WEBP: &[u8] = include_bytes!("samples/moving.webp");

fn tgs() -> Vec<u8> {
    let mut file = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    file.write_all(LOTTIE).unwrap();
    file.finish().unwrap()
}

/// The first picture of a file, through a transparent PNG.
fn picture(bytes: &[u8]) -> image::RgbaImage {
    let still = StickerSpec {
        takes: &[],
        moving: StickerFormat::Png,
        moving_bytes: usize::MAX,
        side: 4096,
        // Cut after the first: a moving one gives its middle picture.
        longest: 1,
        ..StickerSpec::PICTURE
    };
    let png = convert(bytes, &still).unwrap();
    image::load_from_memory(&png.bytes).unwrap().into_rgba8()
}

/// Red where the disc starts, and nothing in the corners.
fn shows_the_disc(sticker: &Converted) {
    let picture = picture(&sticker.bytes);
    assert_eq!(picture.dimensions(), (sticker.width, sticker.height));
    let (width, height) = picture.dimensions();
    let [red, green, blue, alpha] = picture.get_pixel(width * 22 / 100, height / 2).0;
    assert!(
        red > 220 && green < 40 && blue < 40 && alpha > 230,
        "{red} {green} {blue} {alpha}"
    );
    for (x, y) in [(0, 0), (width - 1, 0), (width - 1, height - 1)] {
        assert!(picture.get_pixel(x, y).0[3] < 12);
    }
}

#[test]
fn a_moving_sticker_becomes_whatsapps() {
    for file in [tgs(), LOTTIE.to_vec(), WEBM.to_vec(), WEBP.to_vec()] {
        let sticker = convert(&file, &StickerSpec::WHATSAPP).unwrap();
        assert_eq!(format(&sticker.bytes), Some(StickerFormat::Webp));
        assert_eq!((sticker.width, sticker.height), (512, 512));
        assert!(sticker.bytes.len() <= 500 * 1024 && sticker.lasts >= 450);
        shows_the_disc(&sticker);
        // Now it is one of WhatsApp's own.
        let again = convert(&sticker.bytes, &StickerSpec::WHATSAPP).unwrap();
        assert_eq!(again.bytes, sticker.bytes);
    }
}

#[test]
fn a_moving_sticker_becomes_telegrams() {
    let sticker = convert(WEBP, &StickerSpec::TELEGRAM).unwrap();
    assert_eq!(format(&sticker.bytes), Some(StickerFormat::Webm));
    assert_eq!((sticker.width, sticker.height), (512, 341));
    assert!(sticker.bytes.len() <= 256 * 1024 && sticker.lasts >= 450);
    shows_the_disc(&sticker);
    let again = convert(&sticker.bytes, &StickerSpec::TELEGRAM).unwrap();
    assert_eq!(again.bytes, sticker.bytes);
    // Its own drawn ones stay drawn.
    let drawn = tgs();
    assert_eq!(
        convert(&drawn, &StickerSpec::TELEGRAM).unwrap().bytes,
        drawn
    );
}

#[test]
fn a_moving_sticker_becomes_a_gif() {
    for file in [tgs(), WEBM.to_vec(), WEBP.to_vec()] {
        let sticker = convert(&file, &StickerSpec::PICTURE).unwrap();
        assert_eq!(format(&sticker.bytes), Some(StickerFormat::Gif));
        assert!(sticker.width <= 320 && sticker.height <= 320);
        shows_the_disc(&sticker);
    }
}

#[test]
fn a_moving_sticker_becomes_a_still_picture() {
    for file in [tgs(), WEBM.to_vec(), WEBP.to_vec()] {
        let sticker = convert(&file, &StickerSpec::STILL_PICTURE).unwrap();
        assert_eq!(format(&sticker.bytes), Some(StickerFormat::Png));
        assert_eq!(sticker.lasts, 0);
        assert_eq!(picture(&sticker.bytes).width(), sticker.width);
    }
}

/// Noise is the hardest to press: it must still end within the limits.
fn noise(side: u32) -> Vec<u8> {
    let mut seed = 7u32;
    let image = image::RgbaImage::from_fn(side, side, |x, _| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let [r, g, b, _] = seed.to_be_bytes();
        image::Rgba([r, g, b, if x < 9 { 0 } else { 255 }])
    });
    let mut png = std::io::Cursor::new(Vec::new());
    image.write_to(&mut png, image::ImageFormat::Png).unwrap();
    png.into_inner()
}

#[test]
fn a_still_picture_becomes_a_still_sticker_within_the_limits() {
    let png = noise(700);
    for spec in [StickerSpec::WHATSAPP, StickerSpec::TELEGRAM] {
        let sticker = convert(&png, &spec).unwrap();
        assert_eq!(sticker.format, StickerFormat::Webp);
        assert_eq!(
            (sticker.width, sticker.height, sticker.lasts),
            (512, 512, 0)
        );
        assert!(sticker.bytes.len() <= spec.still_bytes);
        assert_eq!(picture(&sticker.bytes).get_pixel(0, 100).0[3], 0);
    }
    // A small picture is not blown up for a network without stickers.
    let small = noise(60);
    assert_eq!(convert(&small, &StickerSpec::PICTURE).unwrap().bytes, small);
}

#[test]
fn files_that_are_cut_or_wrong_are_refused_without_a_panic() {
    let whole = tgs();
    for file in [&whole[..], WEBM, WEBP] {
        for parts in 0..12 {
            let _ = convert(&file[..file.len() * parts / 12], &StickerSpec::WHATSAPP);
        }
    }
    assert!(convert(b"hello", &StickerSpec::WHATSAPP).is_err());
    assert!(convert(b"{\"layers\": 3}", &StickerSpec::WHATSAPP).is_err());
}
