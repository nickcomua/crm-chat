//! libopus's decoder, in Rust (`unsafe-libopus`: the C library translated,
//! BSD-3-Clause), behind a safe face.

use unsafe_libopus::{
    opus_decode_float, opus_decoder_create, opus_decoder_destroy, OpusDecoder, OPUS_OK,
};

use crate::audio::RATE;

/// The longest packet: 120 ms.
const LONGEST: usize = RATE * 120 / 1000;

/// Decodes to one channel at [`RATE`].
pub struct Decoder(*mut OpusDecoder);

// SAFETY: the decoder is plain memory of its own, tied to no thread, and
// used through `&mut` alone.
unsafe impl Send for Decoder {}

impl Decoder {
    pub fn new() -> Option<Self> {
        let mut error = OPUS_OK;
        // SAFETY: the rate and the channels are ones it takes; `error`
        // outlives the call.
        let decoder = unsafe { opus_decoder_create(RATE as i32, 1, &mut error) };
        (error == OPUS_OK && !decoder.is_null()).then_some(Self(decoder))
    }

    /// The samples of one packet; none for one that is damaged.
    pub fn decode(&mut self, packet: &[u8]) -> Option<Vec<f32>> {
        // An empty one would mean a packet that was lost.
        let length = i32::try_from(packet.len()).ok().filter(|len| *len > 0)?;
        let mut sound = vec![0f32; LONGEST];
        // SAFETY: the packet has `length` bytes, and `sound` has room for
        // the samples it is told of, of the one channel.
        let count = unsafe {
            opus_decode_float(
                self.0,
                packet.as_ptr(),
                length,
                sound.as_mut_ptr(),
                LONGEST as i32,
                0,
            )
        };
        sound.truncate(usize::try_from(count).ok()?);
        Some(sound)
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        // SAFETY: made by `opus_decoder_create`, and gone after this.
        unsafe { opus_decoder_destroy(self.0) }
    }
}
