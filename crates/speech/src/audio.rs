//! A recording's sound as recognisers take it: 16 kHz, one channel, from any
//! file a network's voice or round video message comes in (Opus in Ogg or
//! WebM, AAC in MP4, MP3, WAV). Read a piece at a time, so that an hour of
//! speech needs no more memory than a minute.

use std::fs::File;
use std::path::Path;

use symphonia::core::codecs::audio::well_known::CODEC_ID_OPUS;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatReader, TrackType};
use symphonia::core::io::MediaSourceStream;

use crate::opus::Decoder;

/// Samples a second, as every recogniser here takes them.
pub const RATE: usize = 16_000;

enum Codec {
    Opus {
        decoder: Decoder,
        /// Samples at the start that are not the recording's.
        skip: usize,
    },
    Other(Box<dyn AudioDecoder>),
}

/// An open recording; [`Sound::read`] gives its samples in order.
pub struct Sound {
    format: Box<dyn FormatReader>,
    track: u32,
    codec: Codec,
    resampler: Option<Resampler>,
    /// Seconds, when the file says.
    pub seconds: Option<f64>,
}

fn unreadable<E>(_: E) -> String {
    "This recording cannot be read.".into()
}

impl Sound {
    pub fn open(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(unreadable)?;
        let stream = MediaSourceStream::new(Box::new(file), Default::default());
        let format = symphonia::default::get_probe()
            .probe(&Hint::new(), stream, Default::default(), Default::default())
            .map_err(unreadable)?;
        let track = format
            .default_track(TrackType::Audio)
            .ok_or("This recording has no sound.")?;
        let id = track.id;
        let known = track
            .codec_params
            .as_ref()
            .and_then(|params| params.audio())
            .ok_or("This recording has no sound.")?;
        let rate = known.sample_rate.unwrap_or(48_000);
        let seconds = track
            .num_frames
            .filter(|_| rate > 0)
            .map(|frames| frames as f64 / f64::from(rate));
        let codec = if known.codec == CODEC_ID_OPUS {
            Codec::Opus {
                decoder: Decoder::new().ok_or_else(|| unreadable(()))?,
                skip: track.delay.unwrap_or(0) as usize * RATE / 48_000,
            }
        } else {
            Codec::Other(
                symphonia::default::get_codecs()
                    .make_audio_decoder(known, &AudioDecoderOptions::default())
                    .map_err(unreadable)?,
            )
        };
        Ok(Self {
            format,
            track: id,
            codec,
            resampler: None,
            seconds,
        })
    }

    /// Adds the next piece to `out`; `false` at the end. A damaged packet is
    /// left out, as players do.
    pub fn read(&mut self, out: &mut Vec<f32>) -> Result<bool, String> {
        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(packet)) => packet,
                Ok(None) => return Ok(self.end(out)),
                // A file cut short ends where it was cut.
                Err(Error::IoError(_)) => return Ok(self.end(out)),
                Err(Error::DecodeError(_)) => continue,
                Err(error) => return Err(unreadable(error)),
            };
            if packet.track_id != self.track {
                continue;
            }
            match &mut self.codec {
                Codec::Opus { decoder, skip } => {
                    let Some(heard) = decoder.decode(&packet.data) else {
                        continue;
                    };
                    let from = (*skip).min(heard.len());
                    *skip -= from;
                    out.extend_from_slice(&heard[from..]);
                }
                Codec::Other(decoder) => {
                    let sound = match decoder.decode(&packet) {
                        Ok(sound) => sound,
                        Err(Error::DecodeError(_) | Error::IoError(_)) => continue,
                        Err(error) => return Err(unreadable(error)),
                    };
                    let channels = sound.spec().channels().count().max(1);
                    let rate = sound.spec().rate() as usize;
                    let mut mixed: Vec<f32> = Vec::new();
                    sound.copy_to_vec_interleaved(&mut mixed);
                    let one: Vec<f32> = mixed
                        .chunks_exact(channels)
                        .map(|frame| frame.iter().sum::<f32>() / channels as f32)
                        .collect();
                    if rate == RATE {
                        out.extend_from_slice(&one);
                    } else {
                        self.resampler
                            .get_or_insert_with(|| Resampler::new(rate))
                            .push(&one, out);
                    }
                }
            }
            return Ok(true);
        }
    }

    fn end(&mut self, out: &mut Vec<f32>) -> bool {
        if let Some(mut resampler) = self.resampler.take() {
            resampler.finish(out);
        }
        false
    }
}

/// Half the filter's width, in samples of the lower of the two rates.
const HALF: f64 = 12.0;

/// From any rate to [`RATE`]: a windowed sinc, so that what is above 8 kHz
/// does not fold back into the speech.
struct Resampler {
    /// The source's samples a second.
    rate: usize,
    /// How far to each side of a sample the filter reaches, in source samples.
    reach: usize,
    /// The filter's cut-off, as a part of the source's rate.
    cut: f64,
    kept: Vec<f32>,
    /// How many samples it made, and how many of the source's it let go:
    /// whole numbers, so that an hour drifts no more than a second.
    made: usize,
    gone: usize,
}

impl Resampler {
    fn new(rate: usize) -> Self {
        let step = rate as f64 / RATE as f64;
        let cut = 0.5 * 0.94 / step.max(1.0);
        let reach = (HALF * step.max(1.0)).ceil() as usize;
        Self {
            rate,
            reach,
            cut,
            // Silence before the first sample.
            kept: vec![0.0; reach],
            made: 0,
            gone: 0,
        }
    }

    /// Where the next sample is in `kept`: the one before it, and how far on.
    fn place(&self) -> (usize, f64) {
        let at = self.made * self.rate;
        let whole = at / RATE + self.reach - self.gone;
        (whole, (at % RATE) as f64 / RATE as f64)
    }

    fn push(&mut self, sound: &[f32], out: &mut Vec<f32>) {
        self.kept.extend_from_slice(sound);
        while self.place().0 + self.reach < self.kept.len() {
            out.push(self.sample());
            self.made += 1;
        }
        let done = self
            .place()
            .0
            .saturating_sub(self.reach)
            .min(self.kept.len());
        self.kept.drain(..done);
        self.gone += done;
    }

    fn finish(&mut self, out: &mut Vec<f32>) {
        let end = vec![0.0; self.reach];
        self.push(&end, out);
    }

    fn sample(&self) -> f32 {
        let (middle, on) = self.place();
        let from = (middle + 1).saturating_sub(self.reach);
        let mut sum = 0.0;
        let mut weights = 0.0;
        for (offset, sample) in self.kept[from..=middle + self.reach].iter().enumerate() {
            let x = (from + offset) as f64 - middle as f64 - on;
            let turn = std::f64::consts::PI * x;
            let sinc = if x.abs() < 1e-9 {
                2.0 * self.cut
            } else {
                (2.0 * self.cut * turn).sin() / turn
            };
            let window = 0.5 + 0.5 * (turn / (self.reach as f64 + 1.0)).cos();
            sum += f64::from(*sample) * sinc * window;
            weights += sinc * window;
        }
        (sum / weights) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: usize, pitch: f64, seconds: f64) -> Vec<f32> {
        (0..(rate as f64 * seconds) as usize)
            .map(|i| (std::f64::consts::TAU * pitch * i as f64 / rate as f64).sin() as f32)
            .collect()
    }

    fn loudness(sound: &[f32]) -> f32 {
        (sound.iter().map(|s| s * s).sum::<f32>() / sound.len() as f32).sqrt()
    }

    fn resampled(rate: usize, sound: &[f32], piece: usize) -> Vec<f32> {
        let mut resampler = Resampler::new(rate);
        let mut out = Vec::new();
        for piece in sound.chunks(piece) {
            resampler.push(piece, &mut out);
        }
        resampler.finish(&mut out);
        out
    }

    #[test]
    fn speech_keeps_its_length_and_pitch_from_any_rate() {
        for rate in [8_000, 22_050, 44_100, 48_000] {
            let out = resampled(rate, &tone(rate, 440.0, 1.0), 1024);
            assert!(out.len().abs_diff(RATE) <= 1, "{rate}: {}", out.len());
            let wanted = tone(RATE, 440.0, 1.0);
            let off = out[1000..15_000]
                .iter()
                .zip(&wanted[1000..15_000])
                .map(|(a, b)| (a - b).abs())
                .fold(0.0, f32::max);
            assert!(off < 0.02, "{rate}: off by {off}");
        }
    }

    #[test]
    fn what_is_too_high_does_not_fold_back() {
        let out = resampled(48_000, &tone(48_000, 11_000.0, 1.0), 960);
        assert!(loudness(&out[500..15_500]) < 0.01);
    }

    #[test]
    fn the_pieces_it_comes_in_do_not_matter() {
        let sound = tone(44_100, 300.0, 0.3);
        assert_eq!(
            resampled(44_100, &sound, 7),
            resampled(44_100, &sound, 5000)
        );
    }

    fn all(name: &str) -> (Vec<f32>, Option<f64>) {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../mock-network/samples")
            .join(name);
        let mut sound = Sound::open(&path).expect(name);
        let mut out = Vec::new();
        while sound.read(&mut out).expect(name) {}
        (out, sound.seconds)
    }

    #[test]
    fn a_voice_message_and_music_are_read() {
        for (name, seconds) in [("voice.ogg", 3.0), ("music.mp3", 3.0)] {
            let (sound, _) = all(name);
            let heard = sound.len() as f64 / RATE as f64;
            assert!((heard - seconds).abs() < 0.2, "{name}: {heard} s");
            assert!(loudness(&sound) > 0.001, "{name} is silent");
        }
    }

    #[test]
    fn a_file_that_is_no_recording_is_refused_in_words() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        assert!(Sound::open(&path).is_err_and(|why| why.contains("cannot be read")));
        assert!(Sound::open(Path::new("/nowhere")).is_err());
    }
}
