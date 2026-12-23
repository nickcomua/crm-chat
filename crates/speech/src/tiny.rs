//! TinyASR, Telegram's recogniser and models. GPL-3.0-or-later: only with
//! the feature `gpl-speech`.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use tinyasr::lid;

use crate::catalog::{language_of, Catalog, Pack};
use crate::files::{CATALOG, LANGUAGE, PARAGRAPHS, VAD};
use crate::recogniser::{Failure, Files, Recogniser};
use crate::route::Likely;
use crate::words::{Word, Words};

/// Less speech than this says nothing about its language.
const LEAST_SPEECH: usize = crate::audio::RATE / 2;

/// What the person's other work keeps: half the processors, and four at the
/// most, which is as many as make it faster.
fn threads() -> usize {
    std::thread::available_parallelism()
        .map_or(1, |all| all.get() / 2)
        .clamp(1, 4)
}

#[derive(Default)]
struct Loaded {
    models: Option<(&'static str, Arc<tinyasr::Models>)>,
    detector: Option<Arc<lid::Model>>,
}

/// The recogniser; keeps the last pack it used in memory until told to rest.
#[derive(Default)]
pub struct Tiny {
    loaded: Mutex<Loaded>,
}

fn read(path: &Path) -> Result<Vec<u8>, Failure> {
    std::fs::read(path)
        .map_err(|_| Failure::Failed("The speech model is not on this device any more.".into()))
}

fn broken(_: &'static str) -> Failure {
    Failure::Failed("The speech model cannot be read. Delete it and download it again.".into())
}

impl Tiny {
    fn detector(&self, files: Files<'_>) -> Result<Arc<lid::Model>, Failure> {
        let mut loaded = self.loaded.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(detector) = &loaded.detector {
            return Ok(Arc::clone(detector));
        }
        let mut model = lid::Model::from_bytes(&read(&files(&LANGUAGE))?).map_err(broken)?;
        model.set_vad(&read(&files(&VAD))?).map_err(broken)?;
        model.set_threads(threads());
        let model = Arc::new(model);
        loaded.detector = Some(Arc::clone(&model));
        Ok(model)
    }

    fn models(
        &self,
        files: Files<'_>,
        pack: &'static Pack,
    ) -> Result<Arc<tinyasr::Models>, Failure> {
        let mut loaded = self.loaded.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((key, models)) = &loaded.models {
            if *key == pack.key {
                return Ok(Arc::clone(models));
            }
        }
        // One pack at a time.
        loaded.models = None;
        let mut models = tinyasr::Models::load(tinyasr::Files {
            asr: &read(&files(&pack.file))?,
            vad: &read(&files(&VAD))?,
        })
        .map_err(broken)?;
        models
            .set_para(Some(&read(&files(&PARAGRAPHS))?))
            .map_err(broken)?;
        models.set_threads(threads());
        let models = Arc::new(models);
        loaded.models = Some((pack.key, Arc::clone(&models)));
        Ok(models)
    }
}

impl Recogniser for Tiny {
    fn catalog(&self) -> &'static Catalog {
        &CATALOG
    }

    fn languages(&self, files: Files<'_>, start: &[f32]) -> Result<Vec<Likely>, Failure> {
        let detector = self.detector(files)?;
        let speech = detector.speech(start).unwrap_or_default();
        if speech.len() < LEAST_SPEECH {
            return Ok(Vec::new());
        }
        let first = lid::first_30s(&speech, lid::SAMPLE_RATE);
        let sure = detector.predict_parallel(first, lid::Mode::Fast);
        let mut likely: Vec<Likely> = Vec::new();
        for (code, sure) in detector.languages().iter().zip(sure) {
            let known = !matches!(code.as_str(), "other" | "nospeech");
            let language = known.then(|| language_of(code).to_owned());
            // Two ways of one language are the same language.
            match likely.iter_mut().find(|each| each.language == language) {
                Some(each) => each.sure += sure,
                None => likely.push(Likely { language, sure }),
            }
        }
        likely.sort_by(|a, b| b.sure.total_cmp(&a.sure));
        Ok(likely)
    }

    fn words(
        &self,
        files: Files<'_>,
        pack: &'static Pack,
        codes: &[&str],
        sound: &[f32],
        more: &mut dyn FnMut(Words) -> bool,
    ) -> Result<(), Failure> {
        let models = self.models(files, pack)?;
        for part in tinyasr::Transcription::new(&models, sound, codes, tinyasr::DEFAULT_BEAM) {
            let words = part
                .into_iter()
                .map(|word| Word {
                    text: word.text,
                    from: word.start,
                    to: word.end,
                    joined: word.join,
                })
                .collect();
            if !more(words) {
                return Err(Failure::Cancelled);
            }
        }
        Ok(())
    }

    fn rest(&self) {
        *self.loaded.lock().unwrap_or_else(PoisonError::into_inner) = Loaded::default();
    }
}
