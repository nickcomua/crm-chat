//! VP9 with transparency, through libvpx (`vp9.c`): the colours are one
//! stream and the transparency another, whose brightness is the alpha, as
//! WebM keeps them (`webm.rs`).

use std::ffi::{c_int, c_longlong, c_uint, c_ulong};

use crate::frames::{Animation, Collector};
use crate::webm::{Block, Movie};
use crate::Error;

#[repr(C)]
struct RawEncoder {
    _private: [u8; 0],
}

#[repr(C)]
struct RawDecoder {
    _private: [u8; 0],
}

extern "C" {
    fn crm_vp9_encoder_new(width: c_uint, height: c_uint, kbps: c_uint) -> *mut RawEncoder;
    fn crm_vp9_encoder_add(
        encoder: *mut RawEncoder,
        y: *const u8,
        u: *const u8,
        v: *const u8,
        at: c_longlong,
        lasts: c_ulong,
    ) -> c_int;
    fn crm_vp9_encoder_next(
        encoder: *mut RawEncoder,
        length: *mut usize,
        at: *mut c_longlong,
        key: *mut c_int,
    ) -> *const u8;
    fn crm_vp9_encoder_free(encoder: *mut RawEncoder);
    fn crm_vp9_decoder_new() -> *mut RawDecoder;
    fn crm_vp9_peek(data: *const u8, length: c_uint, w: *mut c_uint, h: *mut c_uint) -> c_int;
    fn crm_vp9_decoder_read(
        decoder: *mut RawDecoder,
        data: *const u8,
        length: c_uint,
        width: *mut c_uint,
        height: *mut c_uint,
        bt709: *mut c_int,
        full_range: *mut c_int,
    ) -> c_int;
    fn crm_vp9_decoder_plane(
        decoder: *const RawDecoder,
        plane: c_int,
        stride: *mut c_int,
    ) -> *const u8;
    fn crm_vp9_decoder_free(decoder: *mut RawDecoder);
}

/// A frame's three planes, 4:2:0, without padding.
struct Planes {
    y: Vec<u8>,
    u: Vec<u8>,
    v: Vec<u8>,
}

struct Encoder(*mut RawEncoder);

struct Packet {
    at: i64,
    key: bool,
    bytes: Vec<u8>,
}

impl Encoder {
    fn new(width: u32, height: u32, kbps: u32) -> Result<Self, Error> {
        // SAFETY: plain numbers in; a null answer is checked.
        let raw = unsafe { crm_vp9_encoder_new(width, height, kbps) };
        if raw.is_null() {
            return Err(Error::new("the video encoder did not start"));
        }
        Ok(Self(raw))
    }

    /// Adds a frame, or ends the stream (`None`), and takes what packets
    /// are ready.
    fn add(
        &mut self,
        frame: Option<(&Planes, i64, u32)>,
        packets: &mut Vec<Packet>,
    ) -> Result<bool, Error> {
        let (y, u, v, at, lasts) = match frame {
            Some((planes, at, lasts)) => (
                planes.y.as_ptr(),
                planes.u.as_ptr(),
                planes.v.as_ptr(),
                at,
                lasts,
            ),
            None => (std::ptr::null(), std::ptr::null(), std::ptr::null(), 0, 0),
        };
        // SAFETY: the planes have the size the encoder was made with
        // (`to_planes` makes both), and live through the call.
        let failed =
            unsafe { crm_vp9_encoder_add(self.0, y, u, v, at, c_ulong::from(lasts.max(1))) };
        if failed != 0 {
            return Err(Error::new("the video encoder failed"));
        }
        let before = packets.len();
        loop {
            let (mut length, mut at, mut key) = (0usize, 0, 0);
            // SAFETY: `length` bytes at the answer are valid until the next
            // call, and are copied at once.
            let bytes = unsafe {
                let data = crm_vp9_encoder_next(self.0, &mut length, &mut at, &mut key);
                if data.is_null() {
                    break;
                }
                std::slice::from_raw_parts(data, length).to_vec()
            };
            packets.push(Packet {
                at,
                key: key != 0,
                bytes,
            });
        }
        Ok(packets.len() > before)
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        // SAFETY: made by `crm_vp9_encoder_new`, freed once.
        unsafe { crm_vp9_encoder_free(self.0) }
    }
}

struct Decoder(*mut RawDecoder);

struct Picture {
    width: usize,
    height: usize,
    bt709: bool,
    full_range: bool,
    planes: Planes,
}

impl Decoder {
    fn new() -> Result<Self, Error> {
        // SAFETY: a null answer is checked.
        let raw = unsafe { crm_vp9_decoder_new() };
        if raw.is_null() {
            return Err(Error::new("the video decoder did not start"));
        }
        Ok(Self(raw))
    }

    fn read(&mut self, data: &[u8]) -> Result<Picture, Error> {
        let length = c_uint::try_from(data.len()).map_err(|_| Error::unreadable())?;
        let (mut width, mut height) = (0, 0);
        // A frame that says it is huge is refused before libvpx makes room.
        // SAFETY: `data` is valid for `length`.
        let sized = unsafe { crm_vp9_peek(data.as_ptr(), length, &mut width, &mut height) };
        if sized == 0 {
            crate::frames::check_size(width, height)?;
        }
        let (mut bt709, mut full_range) = (0, 0);
        // SAFETY: as above.
        let failed = unsafe {
            crm_vp9_decoder_read(
                self.0,
                data.as_ptr(),
                length,
                &mut width,
                &mut height,
                &mut bt709,
                &mut full_range,
            )
        };
        if failed != 0 {
            return Err(Error::unreadable());
        }
        crate::frames::check_size(width, height)?;
        let (width, height) = (width as usize, height as usize);
        let plane = |index: c_int, width: usize, height: usize| -> Result<Vec<u8>, Error> {
            let mut stride = 0;
            // SAFETY: the picture just decoded has `height` rows of `stride`
            // bytes in the plane, `width` of them its own.
            unsafe {
                let start = crm_vp9_decoder_plane(self.0, index, &mut stride);
                let stride = usize::try_from(stride).map_err(|_| Error::unreadable())?;
                if start.is_null() || stride < width {
                    return Err(Error::unreadable());
                }
                let mut bytes = Vec::with_capacity(width * height);
                for row in 0..height {
                    bytes.extend_from_slice(std::slice::from_raw_parts(
                        start.add(row * stride),
                        width,
                    ));
                }
                Ok(bytes)
            }
        };
        let (half_width, half_height) = (width.div_ceil(2), height.div_ceil(2));
        Ok(Picture {
            width,
            height,
            bt709: bt709 != 0,
            full_range: full_range != 0,
            planes: Planes {
                y: plane(0, width, height)?,
                u: plane(1, half_width, half_height)?,
                v: plane(2, half_width, half_height)?,
            },
        })
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        // SAFETY: made by `crm_vp9_decoder_new`, freed once.
        unsafe { crm_vp9_decoder_free(self.0) }
    }
}

fn byte(value: f32) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}

/// The colours (BT.601, 16–235) and the transparency of a frame. The colour
/// of a 2×2 block is its visible pixels', so nothing bleeds in from pixels
/// that do not show.
fn to_planes(rgba: &[u8], width: usize, height: usize) -> (Planes, Planes) {
    let (half_width, half_height) = (width.div_ceil(2), height.div_ceil(2));
    let mut y = vec![16; width * height];
    let mut alpha = vec![16; width * height];
    let mut u = vec![128; half_width * half_height];
    let mut v = vec![128; half_width * half_height];
    for (index, pixel) in rgba.chunks_exact(4).enumerate() {
        let [r, g, b] = [pixel[0], pixel[1], pixel[2]].map(f32::from);
        if pixel[3] > 0 {
            y[index] = byte(16.0 + 0.257 * r + 0.504 * g + 0.098 * b);
        }
        alpha[index] = byte(16.0 + f32::from(pixel[3]) * 219.0 / 255.0);
    }
    for row in 0..half_height {
        for column in 0..half_width {
            let (mut sum, mut weight) = ([0.0f32; 3], 0.0f32);
            for (x, line) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let (x, line) = (column * 2 + x, row * 2 + line);
                if x >= width || line >= height {
                    continue;
                }
                let at = (line * width + x) * 4;
                let share = f32::from(rgba[at + 3]);
                for channel in 0..3 {
                    sum[channel] += f32::from(rgba[at + channel]) * share;
                }
                weight += share;
            }
            if weight > 0.0 {
                let [r, g, b] = sum.map(|channel| channel / weight);
                u[row * half_width + column] = byte(128.0 - 0.148 * r - 0.291 * g + 0.439 * b);
                v[row * half_width + column] = byte(128.0 + 0.439 * r - 0.368 * g - 0.071 * b);
            }
        }
    }
    let grey = vec![128; half_width * half_height];
    (
        Planes { y, u, v },
        Planes {
            y: alpha,
            u: grey.clone(),
            v: grey,
        },
    )
}

fn to_rgba(picture: &Picture, alpha: Option<&Picture>) -> Vec<u8> {
    // Studio range, or the full one.
    let (low, luma, chroma) = if picture.full_range {
        (0.0, 1.0, 1.0)
    } else {
        (16.0, 255.0 / 219.0, 255.0 / 224.0)
    };
    let (red, green_u, green_v, blue) = if picture.bt709 {
        (1.5748, 0.1873, 0.4681, 1.8556)
    } else {
        (1.402, 0.3441, 0.7141, 1.772)
    };
    let half = picture.width.div_ceil(2);
    let mut rgba = Vec::with_capacity(picture.width * picture.height * 4);
    for row in 0..picture.height {
        for column in 0..picture.width {
            let at = row * picture.width + column;
            let small = row / 2 * half + column / 2;
            let y = (f32::from(picture.planes.y[at]) - low) * luma;
            let u = (f32::from(picture.planes.u[small]) - 128.0) * chroma;
            let v = (f32::from(picture.planes.v[small]) - 128.0) * chroma;
            let opaque = match alpha {
                Some(alpha) if alpha.full_range => alpha.planes.y[at],
                Some(alpha) => byte((f32::from(alpha.planes.y[at]) - 16.0) * 255.0 / 219.0),
                None => 255,
            };
            rgba.extend_from_slice(&[
                byte(y + red * v),
                byte(y - green_u * u - green_v * v),
                byte(y + blue * u),
                opaque,
            ]);
        }
    }
    rgba
}

/// Encodes an animation as a WebM file of about `kbps` kilobits a second.
pub fn encode(animation: &Animation, kbps: u32) -> Result<Vec<u8>, Error> {
    let (width, height) = (animation.width, animation.height);
    // The transparency is flat and sharp: a quarter of the bits is plenty.
    let mut colours = Encoder::new(width, height, (kbps * 3 / 4).max(1))?;
    let mut transparency = Encoder::new(width, height, (kbps / 4).max(1))?;
    let (mut colour_packets, mut alpha_packets) = (Vec::new(), Vec::new());
    let mut at = 0i64;
    for frame in &animation.frames {
        let (colour, alpha) = to_planes(&frame.rgba, width as usize, height as usize);
        colours.add(Some((&colour, at, frame.lasts)), &mut colour_packets)?;
        transparency.add(Some((&alpha, at, frame.lasts)), &mut alpha_packets)?;
        at += i64::from(frame.lasts);
    }
    while colours.add(None, &mut colour_packets)? {}
    while transparency.add(None, &mut alpha_packets)? {}
    if colour_packets.len() != alpha_packets.len() || colour_packets.is_empty() {
        return Err(Error::new("the video encoder lost a frame"));
    }
    let blocks = colour_packets
        .into_iter()
        .zip(alpha_packets)
        .map(|(colour, alpha)| Block {
            at: colour.at,
            key: colour.key && alpha.key,
            data: colour.bytes,
            alpha: Some(alpha.bytes),
        })
        .collect();
    Ok(Movie {
        width,
        height,
        lasts: at,
        blocks,
    }
    .write())
}

/// The frames of a VP9 WebM file, with its transparency when it has one.
pub fn decode(bytes: &[u8], frames: &mut Collector) -> Result<(), Error> {
    let movie = Movie::read(bytes)?;
    let mut colours = Decoder::new()?;
    let mut transparency = Decoder::new()?;
    for (index, block) in movie.blocks.iter().enumerate() {
        let picture = colours.read(&block.data)?;
        let alpha = match &block.alpha {
            Some(alpha) => Some(transparency.read(alpha)?),
            None => None,
        };
        let same = |other: &Picture| (other.width, other.height) == (picture.width, picture.height);
        if alpha.as_ref().is_some_and(|alpha| !same(alpha))
        {
            return Err(Error::unreadable());
        }
        let next = movie
            .blocks
            .get(index + 1)
            .map_or(movie.lasts.max(block.at + 1), |next| next.at);
        // A single picture may have no length.
        let lasts = u32::try_from(next - block.at).unwrap_or(0);
        let lasts = if (5..10_000).contains(&lasts) {
                lasts
            } else {
                33
            };
        let rgba = to_rgba(&picture, alpha.as_ref());
        if !frames.push(picture.width as u32, picture.height as u32, rgba, lasts)? {
            break;
        }
    }
    Ok(())
}
