//! Reading a sticker of any format, and writing it in one a network takes.

use std::io::{Cursor, Read};

use crm_chat_core::{StickerFormat, StickerSpec};
use image::codecs::gif::{GifDecoder, GifEncoder, Repeat};
use image::codecs::png::{PngDecoder, PngEncoder};
use image::{AnimationDecoder, Delay, ExtendedColorType, ImageDecoder, ImageEncoder, RgbaImage};
use webp_animation::{Decoder, Encoder, EncoderOptions, EncodingConfig};

use crate::frames::{check_size, fits, Animation, Collector};
use crate::{format, lottie, vp9, webm, Converted, Error};

/// A TGS file opens to at most this; real ones are far below.
const MAX_LOTTIE: u64 = 8 * 1024 * 1024;

/// The sticker as `spec` takes it: the same bytes when they will do.
pub fn convert(bytes: &[u8], spec: &StickerSpec) -> Result<Converted, Error> {
    let from = format(bytes).ok_or_else(Error::unreadable)?;
    if let Some(as_is) = as_it_is(bytes, from, spec) {
        return Ok(as_is);
    }
    let animation = read(bytes, from, spec)?;
    write(&animation, spec)
}

fn as_it_is(bytes: &[u8], from: StickerFormat, spec: &StickerSpec) -> Option<Converted> {
    if !spec.takes.contains(&from) {
        return None;
    }
    let (width, height, lasts) = match from {
        // Telegram makes these itself; their size is always right.
        StickerFormat::Tgs | StickerFormat::Lottie => (spec.side, spec.side, 1),
        StickerFormat::Webm => {
            let movie = webm::Movie::read(bytes).ok()?;
            (movie.width, movie.height, u32::try_from(movie.lasts).ok()?)
        }
        StickerFormat::Webp => {
            let (width, height, moves) = webp_head(bytes)?;
            let lasts = if moves { webp_lasts(bytes) } else { 0 };
            (width, height, lasts)
        }
        StickerFormat::Png => {
            let png = PngDecoder::new(Cursor::new(bytes)).ok()?;
            // An APNG shows still in most places: it becomes a GIF.
            if png.is_apng().ok()? {
                return None;
            }
            let (width, height) = png.dimensions();
            (width, height, 0)
        }
        StickerFormat::Gif => {
            let (width, height) = GifDecoder::new(Cursor::new(bytes)).ok()?.dimensions();
            (width, height, 1)
        }
    };
    let moves = lasts > 0;
    // Its network must take moving ones of this format, too.
    let right =
        !moves || from == spec.moving || matches!(from, StickerFormat::Tgs | StickerFormat::Lottie);
    let most = if moves {
        spec.moving_bytes
    } else {
        spec.still_bytes
    };
    // Files say their length to the frame, not to the millisecond.
    (right
        && bytes.len() <= most
        && lasts <= spec.longest + 100
        && fits(width, height, spec.fit, spec.side))
    .then(|| Converted {
        bytes: bytes.to_vec(),
        format: from,
        width,
        height,
        lasts,
    })
}

/// The sticker's pictures, fitted to `spec`.
pub fn read(bytes: &[u8], from: StickerFormat, spec: &StickerSpec) -> Result<Animation, Error> {
    let unreadable = |_| Error::unreadable();
    match from {
        StickerFormat::Tgs => {
            let mut json = Vec::new();
            flate2::read::GzDecoder::new(bytes)
                .take(MAX_LOTTIE + 1)
                .read_to_end(&mut json)
                .map_err(|_| Error::unreadable())?;
            if json.len() as u64 > MAX_LOTTIE {
                return Err(Error::unreadable());
            }
            lottie::draw(&json, spec)
        }
        StickerFormat::Lottie => lottie::draw(bytes, spec),
        StickerFormat::Webm => {
            let mut frames = Collector::new(spec);
            vp9::decode(bytes, &mut frames)?;
            frames.finish()
        }
        StickerFormat::Webp => {
            let (width, height, _) = webp_head(bytes).ok_or_else(Error::unreadable)?;
            check_size(width, height)?;
            let mut frames = Collector::new(spec);
            let mut before = 0;
            for frame in Decoder::new(bytes).map_err(|_| Error::unreadable())? {
                let (width, height) = frame.dimensions();
                let lasts = (frame.timestamp() - before).max(0) as u32;
                before = frame.timestamp();
                if !frames.push(width, height, frame.data().to_vec(), pace(lasts))? {
                    break;
                }
            }
            frames.finish()
        }
        StickerFormat::Png => {
            let png = PngDecoder::new(Cursor::new(bytes)).map_err(unreadable)?;
            let (width, height) = png.dimensions();
            check_size(width, height)?;
            if png.is_apng().map_err(unreadable)? {
                return collect(png.apng().map_err(unreadable)?, spec);
            }
            let image = image::DynamicImage::from_decoder(png).map_err(unreadable)?;
            let mut frames = Collector::new(spec);
            frames.push(width, height, image.into_rgba8().into_raw(), 1)?;
            frames.finish()
        }
        StickerFormat::Gif => {
            let gif = GifDecoder::new(Cursor::new(bytes)).map_err(unreadable)?;
            let (width, height) = gif.dimensions();
            check_size(width, height)?;
            collect(gif, spec)
        }
    }
}

/// Frames that say they last no time at all get what browsers give them.
fn pace(lasts: u32) -> u32 {
    if lasts <= 10 {
        100
    } else {
        lasts
    }
}

fn collect<'a>(from: impl AnimationDecoder<'a>, spec: &StickerSpec) -> Result<Animation, Error> {
    let mut frames = Collector::new(spec);
    for frame in from.into_frames() {
        let frame = frame.map_err(|_| Error::unreadable())?;
        let (over, under) = frame.delay().numer_denom_ms();
        let image = frame.into_buffer();
        let (width, height) = image.dimensions();
        let lasts = pace(over / under.max(1));
        if !frames.push(width, height, image.into_raw(), lasts)? {
            break;
        }
    }
    frames.finish()
}

/// Writes the pictures within the size `spec` allows, at the best quality
/// that fits.
fn write(animation: &Animation, spec: &StickerSpec) -> Result<Converted, Error> {
    let (to, most) = if animation.moves() {
        (spec.moving, spec.moving_bytes)
    } else {
        (spec.still, spec.still_bytes)
    };
    let bytes = match to {
        StickerFormat::Webp => webp_within(animation, most)?,
        StickerFormat::Webm => webm_within(animation, most)?,
        StickerFormat::Gif => gif_within(animation, most)?,
        StickerFormat::Png => png(animation)?,
        StickerFormat::Tgs | StickerFormat::Lottie => {
            return Err(Error::new("a drawn sticker cannot be made from pictures"))
        }
    };
    Ok(Converted {
        bytes,
        format: to,
        width: animation.width,
        height: animation.height,
        lasts: if animation.moves() && to != StickerFormat::Png {
            animation.lasts()
        } else {
            0
        },
    })
}

fn webp(animation: &Animation, quality: f32) -> Result<Vec<u8>, Error> {
    let failed = |_| Error::new("the picture encoder failed");
    let options = EncoderOptions {
        encoding_config: Some(EncodingConfig::new_lossy(quality)),
        ..Default::default()
    };
    let mut encoder =
        Encoder::new_with_options((animation.width, animation.height), options).map_err(failed)?;
    let mut at = 0i32;
    for frame in &animation.frames {
        encoder.add_frame(&frame.rgba, at).map_err(failed)?;
        at += frame.lasts.max(1) as i32;
    }
    Ok(encoder.finalize(at).map_err(failed)?.to_vec())
}

fn webp_within(animation: &Animation, most: usize) -> Result<Vec<u8>, Error> {
    // The quality, and how many frames become one.
    let steps = [
        (85.0, 1),
        (65.0, 1),
        (45.0, 1),
        (30.0, 1),
        (30.0, 2),
        (12.0, 2),
        (5.0, 3),
        (0.0, 4),
    ];
    let mut step = 0;
    while let Some(&(quality, times)) = steps.get(step) {
        let bytes = if times == 1 {
            webp(animation, quality)?
        } else {
            webp(&animation.thinned(times), quality)?
        };
        if bytes.len() <= most {
            return Ok(bytes);
        }
        // Far too large: the next step alone would not do either.
        step += if bytes.len() > most * 2 && step + 2 < steps.len() {
            2
        } else {
            1
        };
    }
    Err(Error::new("the sticker is too large for this network"))
}

fn webm_within(animation: &Animation, most: usize) -> Result<Vec<u8>, Error> {
    let fits = (most as u64 * 8 / u64::from(animation.lasts().max(1))) as u32;
    // Beyond this a sticker gets no better.
    let mut kbps = (fits * 85 / 100).min(1_500);
    for _ in 0..5 {
        let bytes = vp9::encode(animation, kbps)?;
        if bytes.len() <= most {
            return Ok(bytes);
        }
        kbps = kbps * 6 / 10;
    }
    Err(Error::new("the sticker is too large for this network"))
}

fn gif_within(animation: &Animation, most: usize) -> Result<Vec<u8>, Error> {
    for times in 1..=4 {
        let bytes = gif(&animation.thinned(times))?;
        if bytes.len() <= most {
            return Ok(bytes);
        }
    }
    Err(Error::new("the sticker is too large for this network"))
}

fn gif(animation: &Animation) -> Result<Vec<u8>, Error> {
    let failed = |_| Error::new("the picture encoder failed");
    let mut bytes = Vec::new();
    let mut encoder = GifEncoder::new_with_speed(&mut bytes, 10);
    encoder.set_repeat(Repeat::Infinite).map_err(failed)?;
    for frame in &animation.frames {
        let mut rgba = frame.rgba.clone();
        // GIF has pixels that show and pixels that do not.
        for pixel in rgba.as_chunks_mut::<4>().0 {
            if pixel[3] < 128 {
                pixel.fill(0);
            } else {
                pixel[3] = 255;
            }
        }
        let image = RgbaImage::from_raw(animation.width, animation.height, rgba)
            .ok_or_else(Error::unreadable)?;
        let delay = Delay::from_numer_denom_ms(frame.lasts, 1);
        encoder
            .encode_frame(image::Frame::from_parts(image, 0, 0, delay))
            .map_err(failed)?;
    }
    drop(encoder);
    Ok(bytes)
}

/// Its middle picture: many stickers draw themselves in from nothing.
fn png(animation: &Animation) -> Result<Vec<u8>, Error> {
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes)
        .write_image(
            &animation.frames[animation.frames.len() / 2].rgba,
            animation.width,
            animation.height,
            ExtendedColorType::Rgba8,
        )
        .map_err(|_| Error::new("the picture encoder failed"))?;
    Ok(bytes)
}

/// A WebP file's size and whether it moves, from its first chunk
/// (RFC 9649).
pub fn webp_head(bytes: &[u8]) -> Option<(u32, u32, bool)> {
    let chunk = bytes.get(12..16)?;
    let body = bytes.get(20..)?;
    let three = |at: usize| {
        let bytes = body.get(at..at + 3)?;
        Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], 0]))
    };
    match chunk {
        b"VP8X" => Some((three(4)? + 1, three(7)? + 1, body.first()? & 0x02 != 0)),
        b"VP8 " => {
            let size = body.get(6..10)?;
            let side = |low, high| u32::from(u16::from_le_bytes([low, high]) & 0x3FFF);
            Some((side(size[0], size[1]), side(size[2], size[3]), false))
        }
        b"VP8L" => {
            let size = body.get(1..5)?;
            let bits = u32::from_le_bytes([size[0], size[1], size[2], size[3]]);
            Some(((bits & 0x3FFF) + 1, (bits >> 14 & 0x3FFF) + 1, false))
        }
        _ => None,
    }
}

/// How long an animated WebP lasts: the sum its `ANMF` chunks say.
fn webp_lasts(bytes: &[u8]) -> u32 {
    let mut rest = bytes.get(12..).unwrap_or_default();
    let mut lasts = 0u32;
    while let Some(head) = rest.get(..8) {
        let length = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        if &head[..4] == b"ANMF" {
            if let Some(time) = rest.get(8 + 12..8 + 15) {
                lasts = lasts.saturating_add(u32::from_le_bytes([time[0], time[1], time[2], 0]));
            }
        }
        let next = 8usize.saturating_add(length).saturating_add(length % 2);
        rest = rest.get(next..).unwrap_or_default();
    }
    lasts.max(1)
}
