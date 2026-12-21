//! The pictures of a sticker, whatever file they came from, and fitting them
//! to the size, length and rate a network takes.

use crm_chat_core::{StickerFit, StickerSpec};
use image::imageops::{resize, FilterType};
use image::RgbaImage;

use crate::Error;

/// Never more frames than this, whatever a file says.
pub const MAX_FRAMES: usize = 600;

/// No sticker is larger; a file that says so is refused before its pixels
/// are given room.
const MAX_SIDE: u32 = 4096;

pub fn check_size(width: u32, height: u32) -> Result<(), Error> {
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return Err(Error::unreadable());
    }
    Ok(())
}

/// One picture: straight-alpha RGBA, and how many milliseconds it shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub rgba: Vec<u8>,
    pub lasts: u32,
}

/// A sticker's pictures, all of one size. A still one has one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Animation {
    pub width: u32,
    pub height: u32,
    pub frames: Vec<Frame>,
}

impl Animation {
    pub fn new(width: u32, height: u32, frames: Vec<Frame>) -> Result<Self, Error> {
        check_size(width, height)?;
        let pixels = width as usize * height as usize * 4;
        if frames.is_empty() || frames.iter().any(|frame| frame.rgba.len() != pixels) {
            return Err(Error::unreadable());
        }
        Ok(Self {
            width,
            height,
            frames,
        })
    }

    pub fn moves(&self) -> bool {
        self.frames.len() > 1
    }

    /// Its length in milliseconds.
    pub fn lasts(&self) -> u32 {
        self.frames.iter().map(|frame| frame.lasts).sum()
    }

    /// The same with every frame shown for `times` as many frames' time: a
    /// lower rate, for a smaller file.
    pub fn thinned(&self, times: usize) -> Self {
        let frames = self
            .frames
            .chunks(times.max(1))
            .map(|together| Frame {
                rgba: together[0].rgba.clone(),
                lasts: together.iter().map(|frame| frame.lasts).sum(),
            })
            .collect();
        Self { frames, ..*self }
    }
}

/// Takes frames one at a time as a file is read, scaled and thinned at once,
/// so a long or large sticker never fills the memory.
pub struct Collector {
    fit: StickerFit,
    side: u32,
    step: u32,
    longest: u32,
    total: u32,
    size: Option<(u32, u32)>,
    frames: Vec<Frame>,
}

impl Collector {
    pub fn new(spec: &StickerSpec) -> Self {
        Self {
            fit: spec.fit,
            side: spec.side,
            // Rounded down: 33 ms frames stay at 30 a second.
            step: 1000 / spec.frames_per_second.max(1),
            longest: spec.longest,
            total: 0,
            size: None,
            frames: Vec::new(),
        }
    }

    /// Adds the next picture; `false` once the sticker is as long as it may.
    pub fn push(
        &mut self,
        width: u32,
        height: u32,
        rgba: Vec<u8>,
        lasts: u32,
    ) -> Result<bool, Error> {
        check_size(width, height)?;
        let lasts = lasts.min(self.longest - self.total);
        self.total += lasts;
        match self.frames.last_mut() {
            Some(before) if before.lasts < self.step => before.lasts += lasts,
            _ => {
                let (width, height, rgba) = fitted(width, height, rgba, self.fit, self.side)?;
                if *self.size.get_or_insert((width, height)) != (width, height) {
                    return Err(Error::unreadable());
                }
                self.frames.push(Frame { rgba, lasts });
            }
        }
        Ok(self.total < self.longest && self.frames.len() < MAX_FRAMES)
    }

    pub fn finish(self) -> Result<Animation, Error> {
        let (width, height) = self.size.ok_or_else(Error::unreadable)?;
        Animation::new(width, height, self.frames)
    }
}

/// The size a picture takes: itself without the empty border `Square` adds.
fn inner(width: u32, height: u32, fit: StickerFit, side: u32) -> (u32, u32) {
    let longer = width.max(height);
    if fit == StickerFit::Within && longer <= side {
        return (width, height);
    }
    let scale = |length: u32| {
        let scaled =
            (u64::from(length) * u64::from(side) + u64::from(longer) / 2) / u64::from(longer);
        (scaled as u32).max(1)
    };
    (scale(width), scale(height))
}

/// Whether a picture of this size fits as it is.
pub fn fits(width: u32, height: u32, fit: StickerFit, side: u32) -> bool {
    inner(width, height, fit, side) == (width, height)
        && (fit != StickerFit::Square || width == height)
}

fn fitted(
    width: u32,
    height: u32,
    mut rgba: Vec<u8>,
    fit: StickerFit,
    side: u32,
) -> Result<(u32, u32, Vec<u8>), Error> {
    let (to_width, to_height) = inner(width, height, fit, side);
    if (to_width, to_height) != (width, height) {
        // Scaled with the colours weighted by their alpha: what a transparent
        // pixel hides does not show at the edges.
        for pixel in rgba.as_chunks_mut::<4>().0 {
            let alpha = u16::from(pixel[3]);
            for channel in &mut pixel[..3] {
                *channel = ((u16::from(*channel) * alpha + 127) / 255) as u8;
            }
        }
        let image = RgbaImage::from_raw(width, height, rgba).ok_or_else(Error::unreadable)?;
        rgba = resize(&image, to_width, to_height, FilterType::Triangle).into_raw();
        for pixel in rgba.as_chunks_mut::<4>().0 {
            let alpha = u32::from(pixel[3]);
            for channel in &mut pixel[..3] {
                *channel = match alpha {
                    0 => 0,
                    _ => ((u32::from(*channel) * 255 + alpha / 2) / alpha).min(255) as u8,
                };
            }
        }
    }
    if fit != StickerFit::Square || to_width == to_height {
        return Ok((to_width, to_height, rgba));
    }
    let mut square = vec![0; side as usize * side as usize * 4];
    let (left, top) = ((side - to_width) / 2, (side - to_height) / 2);
    for (row, line) in rgba.chunks_exact(to_width as usize * 4).enumerate() {
        let at = ((top as usize + row) * side as usize + left as usize) * 4;
        square[at..at + line.len()].copy_from_slice(line);
    }
    Ok((side, side, square))
}
