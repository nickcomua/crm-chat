//! Lottie animations drawn with ThorVG, through its C interface: the safe
//! wrapper cannot put an animation on a canvas.

use std::ffi::c_char;
use std::sync::Mutex;

use crm_chat_core::StickerSpec;
use thorvg_sys as tvg;
use tvg::{Tvg_Colorspace, Tvg_Engine_Option, Tvg_Result};

use crate::frames::{check_size, Collector};
use crate::Error;

/// ThorVG keeps one engine for the process, without threads of its own: one
/// sticker is drawn at a time.
static ENGINE: Mutex<()> = Mutex::new(());

struct Engine;

impl Engine {
    fn start() -> Result<Self, Error> {
        // SAFETY: only ever called under `ENGINE`, and ended by `Drop`.
        check(unsafe { tvg::tvg_engine_init(0) })?;
        Ok(Self)
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // SAFETY: matches the one `tvg_engine_init`.
        unsafe { tvg::tvg_engine_term() };
    }
}

struct Canvas(tvg::Tvg_Canvas);

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: created once, destroyed once.
        unsafe { tvg::tvg_canvas_destroy(self.0) };
    }
}

struct Lottie(tvg::Tvg_Animation);

impl Drop for Lottie {
    fn drop(&mut self) {
        // SAFETY: created once, deleted once; the canvas holds its own
        // reference to the picture.
        unsafe { tvg::tvg_animation_del(self.0) };
    }
}

fn check(result: Tvg_Result) -> Result<(), Error> {
    if result == Tvg_Result::TVG_RESULT_SUCCESS {
        Ok(())
    } else {
        Err(Error::unreadable())
    }
}

/// Draws the animation at the rate and size `spec` wants.
pub fn draw(json: &[u8], spec: &StickerSpec) -> Result<crate::frames::Animation, Error> {
    let _one = ENGINE.lock().unwrap_or_else(|broken| broken.into_inner());
    let _engine = Engine::start()?;
    let length = u32::try_from(json.len()).map_err(|_| Error::unreadable())?;
    let mut frames = Collector::new(spec);

    // Declared first, so dropped last: the canvas writes to it.
    let mut pixels: Vec<u32>;
    // SAFETY: every handle is checked before use and freed by its guard, in
    // reverse order; ThorVG copies the JSON; `pixels` has the size the canvas
    // is told and is neither moved nor resized while the canvas lives.
    unsafe {
        let lottie = Lottie(tvg::tvg_animation_new());
        if lottie.0.is_null() {
            return Err(Error::unreadable());
        }
        let picture = tvg::tvg_animation_get_picture(lottie.0);
        check(tvg::tvg_picture_load_data(
            picture,
            json.as_ptr().cast::<c_char>(),
            length,
            c"lottie+json".as_ptr(),
            std::ptr::null(),
            true,
        ))?;
        let (mut width, mut height) = (0.0, 0.0);
        check(tvg::tvg_picture_get_size(picture, &mut width, &mut height))?;
        if !(width >= 1.0 && height >= 1.0) {
            return Err(Error::unreadable());
        }
        let scale = spec.side as f32 / width.max(height);
        let (width, height) = (
            (width * scale).round().max(1.0),
            (height * scale).round().max(1.0),
        );
        check(tvg::tvg_picture_set_size(picture, width, height))?;
        let (width, height) = (width as u32, height as u32);
        check_size(width, height)?;
        pixels = vec![0; width as usize * height as usize];

        let canvas = Canvas(tvg::tvg_swcanvas_create(
            Tvg_Engine_Option::TVG_ENGINE_OPTION_DEFAULT,
        ));
        if canvas.0.is_null() {
            return Err(Error::unreadable());
        }
        check(tvg::tvg_swcanvas_set_target(
            canvas.0,
            pixels.as_mut_ptr(),
            width,
            width,
            height,
            Tvg_Colorspace::TVG_COLORSPACE_ABGR8888S,
        ))?;
        check(tvg::tvg_canvas_add(canvas.0, picture))?;

        let (mut total, mut seconds) = (0.0, 0.0);
        check(tvg::tvg_animation_get_total_frame(lottie.0, &mut total))?;
        check(tvg::tvg_animation_get_duration(lottie.0, &mut seconds))?;
        let step = 1000 / spec.frames_per_second.max(1);
        let length = ((seconds * 1000.0) as u32).clamp(1, spec.longest);
        let mut at = 0;
        while at < length {
            let frame = total * (at as f32 / 1000.0) / seconds.max(0.001);
            // Refused when the frame is the one already shown: nothing to do.
            let _ = tvg::tvg_animation_set_frame(lottie.0, frame.min((total - 1.0).max(0.0)));
            check(tvg::tvg_canvas_update(canvas.0))?;
            check(tvg::tvg_canvas_draw(canvas.0, true))?;
            check(tvg::tvg_canvas_sync(canvas.0))?;
            // ABGR in a little-endian word is R, G, B, A in memory.
            let rgba = std::slice::from_raw_parts(pixels.as_ptr(), pixels.len())
                .iter()
                .flat_map(|pixel| pixel.to_le_bytes())
                .collect();
            let lasts = if total <= 1.0 {
                length
            } else {
                step.min(length - at)
            };
            if !frames.push(width, height, rgba, lasts)? || total <= 1.0 {
                break;
            }
            at += step;
        }
    }
    frames.finish()
}
