//! The app's side of a recogniser: settings, downloads, a queue, and the
//! texts kept.

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crm_chat_core::Transcript;
use serde::Serialize;

use crate::audio::{Sound, RATE};
use crate::catalog::{Catalog, ModelFile, Pack};
use crate::download::{fetch, Stopped};
use crate::kept::{write, Kept, Place};
use crate::recogniser::{Failure, Recogniser};
use crate::route::route;
use crate::settings::{Settings, Source};
use crate::words::add;

/// How much of a recording its language is heard from.
const START: usize = 90 * RATE;

/// A recording is recognised in sections, so that an hour of it needs no
/// more memory than this many samples.
const SECTION: usize = 5 * 60 * RATE;

/// The end of a section in which its quietest moment is looked for.
const CUT_WITHIN: usize = 30 * RATE;

/// How long the model stays in memory after the last recording.
const LINGER: Duration = Duration::from_secs(60);

/// How much between two reports of a download.
const REPORT: u64 = 256 * 1024;

/// Where a recording is.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Status {
    /// Others are before it.
    Waiting,
    Working {
        /// What is recognised so far.
        text: String,
        /// How much of the recording is done, 0 to 1.
        done: f32,
    },
    Done {
        transcript: Transcript,
    },
    /// The language's model is to be downloaded first.
    Needs {
        /// None: no model is here yet, so the language is not known either.
        language: Option<String>,
        bytes: u64,
    },
    NoWords,
    Cancelled,
    Failed {
        why: String,
    },
}

/// A message and what became of its recording.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Heard {
    #[serde(flatten)]
    pub place: Place,
    pub status: Status,
}

/// A language in the settings.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Language {
    pub language: String,
    /// What its download weighs, the shared helpers left out.
    pub bytes: u64,
    /// Languages that come and go with it, in the same file.
    pub together: Vec<&'static str>,
    pub here: bool,
    /// A newer model is there; the one here works on.
    pub update: bool,
    /// Bytes so far, while it is downloaded.
    pub downloading: Option<u64>,
    /// Without Auto-Detect: one of the languages to recognise.
    pub picked: bool,
    /// Its ways of writing, where there are several, and the one used.
    pub variants: Vec<&'static str>,
    pub variant: Option<&'static str>,
}

/// All the settings page shows.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    /// Whether this build has a recogniser.
    pub available: bool,
    pub source: Source,
    pub auto_detect: bool,
    pub languages: Vec<Language>,
    /// What the helpers weigh that the first download brings; 0 once here.
    pub helpers: u64,
    /// What the models take on this device.
    pub used: u64,
    /// How many texts are kept.
    pub kept: usize,
    /// Why the last download failed.
    pub failed: Option<String>,
}

type Tell<T> = Box<dyn Fn(T) + Send + Sync>;

/// What the service reports as it happens.
pub struct Reports {
    pub state: Tell<State>,
    pub heard: Tell<Heard>,
}

struct Job {
    place: Place,
    file: PathBuf,
    language: Option<String>,
    cancelled: Arc<AtomicBool>,
}

struct Download {
    pack: &'static Pack,
    done: Arc<AtomicU64>,
    cancelled: Arc<AtomicBool>,
}

struct Inner {
    settings: Settings,
    kept: Kept,
    queue: VecDeque<Job>,
    /// The one being recognised.
    current: Option<(Place, Arc<AtomicBool>)>,
    /// The worker is there; it takes what is put in the queue.
    working: bool,
    downloads: Vec<Download>,
    failed: Option<String>,
}

/// Voice messages as text, on this device.
pub struct Speech {
    folder: PathBuf,
    recogniser: Option<Box<dyn Recogniser>>,
    reports: Reports,
    inner: Mutex<Inner>,
    more: Condvar,
    /// Files are fetched one at a time: two packs need the same helpers.
    fetching: tokio::sync::Mutex<()>,
}

impl Speech {
    /// `folder`: the service's own, for models, settings and texts.
    pub fn open(
        folder: PathBuf,
        recogniser: Option<Box<dyn Recogniser>>,
        reports: Reports,
    ) -> Arc<Self> {
        let mut settings: Settings = std::fs::read(folder.join("speech.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        settings.tidy();
        let kept = Kept::open(folder.join("transcripts.json"));
        Arc::new(Self {
            folder,
            recogniser,
            reports,
            inner: Mutex::new(Inner {
                settings,
                kept,
                queue: VecDeque::new(),
                current: None,
                working: false,
                downloads: Vec::new(),
                failed: None,
            }),
            more: Condvar::new(),
            fetching: tokio::sync::Mutex::new(()),
        })
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn catalog(&self) -> Option<&'static Catalog> {
        self.recogniser.as_ref().map(|each| each.catalog())
    }

    fn models(&self) -> PathBuf {
        self.folder.join("models")
    }

    /// The file on this device: the one the catalogue names, else an older
    /// one of the same name.
    fn on_disk(&self, file: &ModelFile) -> Option<PathBuf> {
        let named = self.models().join(file.stored());
        if named.is_file() {
            return Some(named);
        }
        self.older(file).into_iter().next()
    }

    fn older(&self, file: &ModelFile) -> Vec<PathBuf> {
        let stored = file.stored();
        let Some((_, name)) = stored.split_once('.') else {
            return Vec::new();
        };
        let Ok(entries) = std::fs::read_dir(self.models()) else {
            return Vec::new();
        };
        entries
            .filter_map(Result::ok)
            .filter(|entry| {
                let other = entry.file_name();
                let other = other.to_string_lossy();
                *other != *stored && other.split_once('.').is_some_and(|(_, rest)| rest == name)
            })
            .map(|entry| entry.path())
            .collect()
    }

    fn has(&self, pack: &Pack) -> bool {
        self.on_disk(&pack.file).is_some()
    }

    fn helpers_missing(&self, catalog: &Catalog) -> Vec<ModelFile> {
        let missing = |file: &&ModelFile| !self.models().join(file.stored()).is_file();
        catalog.helpers.iter().filter(missing).copied().collect()
    }

    /// What the settings page shows.
    pub fn state(&self) -> State {
        let inner = self.inner();
        let catalog = self.catalog();
        let helpers = catalog.map_or(0, |catalog| {
            let missing = self.helpers_missing(catalog);
            missing.iter().map(|file| file.bytes).sum()
        });
        State {
            available: catalog.is_some(),
            source: inner.settings.source,
            auto_detect: inner.settings.auto_detect,
            languages: catalog.map_or_else(Vec::new, |catalog| self.languages(catalog, &inner)),
            helpers,
            used: self.used(),
            kept: inner.kept.len(),
            failed: inner.failed.clone(),
        }
    }

    fn languages(&self, catalog: &'static Catalog, inner: &Inner) -> Vec<Language> {
        let row = |(language, pack): (&'static str, &'static Pack)| {
            let running = inner.downloads.iter().find(|each| each.pack == pack);
            let variants = pack.variants(language);
            let several = variants.len() > 1;
            let chosen = inner.settings.variants.get(language);
            Language {
                language: language.to_owned(),
                bytes: pack.file.bytes,
                together: pack.languages(),
                here: self.has(pack),
                update: self.has(pack) && !self.models().join(pack.file.stored()).is_file(),
                downloading: running.map(|each| each.done.load(Ordering::Relaxed)),
                picked: inner.settings.picked().iter().any(|each| each == language),
                variant: several
                    .then(|| pack.code(language, chosen.map(String::as_str)))
                    .flatten(),
                variants: if several { variants } else { Vec::new() },
            }
        };
        catalog.languages().into_iter().map(row).collect()
    }

    fn used(&self) -> u64 {
        let Ok(entries) = std::fs::read_dir(self.models()) else {
            return 0;
        };
        entries
            .filter_map(|entry| entry.ok()?.metadata().ok())
            .map(|data| data.len())
            .sum()
    }

    fn tell_state(&self) {
        (self.reports.state)(self.state());
    }

    fn tell(&self, place: &Place, status: Status) {
        (self.reports.heard)(Heard {
            place: place.clone(),
            status,
        });
    }

    fn set(&self, change: impl FnOnce(&mut Settings)) -> Result<State, String> {
        {
            let mut inner = self.inner();
            let mut settings = inner.settings.clone();
            change(&mut settings);
            settings.tidy();
            let bytes = serde_json::to_vec_pretty(&settings).map_err(|error| error.to_string())?;
            write(&self.folder.join("speech.json"), &bytes)?;
            inner.settings = settings;
        }
        self.tell_state();
        Ok(self.state())
    }

    pub fn set_source(&self, source: Source) -> Result<State, String> {
        self.set(|settings| settings.source = source)
    }

    /// Hear the language again.
    pub fn detect(&self) -> Result<State, String> {
        self.set(Settings::detect)
    }

    /// A tap on a downloaded language ([`Settings::pick`]).
    pub fn pick(&self, language: &str) -> Result<State, String> {
        let pack = self.pack(language)?;
        if !self.has(pack) {
            return Err("Download this language first.".into());
        }
        self.set(|settings| settings.pick(language))
    }

    pub fn set_variant(&self, language: &str, code: &str) -> Result<State, String> {
        let pack = self.pack(language)?;
        if !pack.variants(language).contains(&code) {
            return Err("This language is not written that way.".into());
        }
        self.set(|settings| {
            settings.variants.insert(language.into(), code.into());
        })
    }

    fn pack(&self, language: &str) -> Result<&'static Pack, String> {
        self.catalog()
            .ok_or("This build has no speech recogniser.")?
            .pack_for(language)
            .ok_or_else(|| "There is no model for this language.".into())
    }

    /// Downloads a language's model, and the helpers it needs. Ends when it
    /// is done, stopped or has failed; the reports say how far it is.
    pub async fn download(&self, language: &str) -> Result<State, String> {
        let pack = self.pack(language)?;
        let catalog = self
            .catalog()
            .ok_or("This build has no speech recogniser.")?;
        let (done, cancelled) = {
            let mut inner = self.inner();
            if inner.downloads.iter().any(|each| each.pack == pack) {
                return Err("This language is being downloaded already.".into());
            }
            let download = Download {
                pack,
                done: Arc::default(),
                cancelled: Arc::default(),
            };
            let shared = (Arc::clone(&download.done), Arc::clone(&download.cancelled));
            inner.failed = None;
            inner.downloads.push(download);
            shared
        };
        // However this ends, also when nobody waits for it any more.
        let _over = Over(self, pack);
        self.tell_state();
        let result = self.get(catalog, pack, &done, &cancelled).await;
        if let Err(Stopped::Failed(why)) = &result {
            self.inner().failed = Some(why.clone());
        }
        drop(_over);
        match result {
            Err(Stopped::Failed(why)) => Err(why),
            _ => Ok(self.state()),
        }
    }

    async fn get(
        &self,
        catalog: &'static Catalog,
        pack: &'static Pack,
        done: &AtomicU64,
        cancelled: &AtomicBool,
    ) -> Result<(), Stopped> {
        let _turn = self.fetching.lock().await;
        let told = AtomicU64::new(0);
        let more = |size: u64| {
            let now = done.fetch_add(size, Ordering::Relaxed) + size;
            if now - told.load(Ordering::Relaxed) >= REPORT {
                told.store(now, Ordering::Relaxed);
                self.tell_state();
            }
        };
        let helpers = self.helpers_missing(catalog);
        for file in helpers.iter().chain([&pack.file]) {
            // The page counts the pack alone.
            done.store(0, Ordering::Relaxed);
            told.store(0, Ordering::Relaxed);
            if self.models().join(file.stored()).is_file() {
                continue;
            }
            fetch(&catalog.url(file), file, &self.models(), cancelled, &more).await?;
            for old in self.older(file) {
                let _ = std::fs::remove_file(old);
            }
        }
        // The one in memory may be the older.
        if let Some(recogniser) = &self.recogniser {
            recogniser.rest();
        }
        Ok(())
    }

    pub fn cancel_download(&self, language: &str) {
        let inner = self.inner();
        for download in &inner.downloads {
            if download.pack.has(language) {
                download.cancelled.store(true, Ordering::Relaxed);
            }
        }
    }

    /// Deletes every model; the texts stay. The languages that were picked
    /// are gone with them.
    pub fn delete_models(&self) -> Result<State, String> {
        for download in &self.inner().downloads {
            download.cancelled.store(true, Ordering::Relaxed);
        }
        self.cancel_all();
        if let Some(recogniser) = &self.recogniser {
            recogniser.rest();
        }
        match std::fs::remove_dir_all(self.models()) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                return Err("The models could not be deleted.".into());
            }
            _ => {}
        }
        self.set(Settings::detect)
    }

    /// The texts of these messages that are kept.
    pub fn kept(&self, places: &[Place]) -> Vec<(Place, Transcript)> {
        let inner = self.inner();
        places
            .iter()
            .filter_map(|place| Some((place.clone(), inner.kept.get(place)?.clone())))
            .collect()
    }

    /// Keeps a text someone else made: the network's recogniser.
    pub fn keep(&self, place: Place, transcript: Transcript) -> Result<(), String> {
        self.inner().kept.keep(place, transcript)
    }

    /// Forgets the texts `gone` names: a deleted message, chat or account,
    /// or all of them.
    pub fn forget(&self, gone: impl Fn(&Place) -> bool) -> Result<usize, String> {
        self.inner().kept.forget(gone)
    }

    /// Puts a recording in the queue, and says where it is. The reports say
    /// the rest. A kept text is given at once unless `again`, and stays until
    /// a new one is there. `language`: what the person says it is in; none to
    /// hear that first.
    pub fn transcribe(
        self: &Arc<Self>,
        place: Place,
        file: PathBuf,
        again: bool,
        language: Option<String>,
    ) -> Result<Status, String> {
        let catalog = self
            .catalog()
            .ok_or("This build has no speech recogniser.")?;
        let mut inner = self.inner();
        if let Some(transcript) = inner.kept.get(&place).filter(|_| !again) {
            return Ok(Status::Done {
                transcript: transcript.clone(),
            });
        }
        let running = |(current, cancelled): &(Place, Arc<AtomicBool>)| {
            *current == place && !cancelled.load(Ordering::Relaxed)
        };
        if inner.current.as_ref().is_some_and(running) {
            return Ok(Status::Working {
                text: String::new(),
                done: 0.0,
            });
        }
        if inner.queue.iter().any(|job| job.place == place) {
            return Ok(Status::Waiting);
        }
        if !catalog.packs.iter().any(|pack| self.has(pack)) {
            return Ok(self.nothing_here(catalog));
        }
        inner.queue.push_back(Job {
            place,
            file,
            language,
            cancelled: Arc::default(),
        });
        if !inner.working {
            let service = Arc::clone(self);
            std::thread::Builder::new()
                .name("speech".into())
                .spawn(move || service.work())
                .map_err(|_| "This device is too busy to recognise speech.".to_owned())
                .inspect_err(|_| inner.queue.clear())?;
            inner.working = true;
        }
        self.more.notify_all();
        Ok(Status::Waiting)
    }

    /// No model at all: the picker is offered, since the detector, which
    /// would name the language, is itself a download.
    fn nothing_here(&self, catalog: &Catalog) -> Status {
        let missing = self.helpers_missing(catalog);
        Status::Needs {
            language: None,
            bytes: missing.iter().map(|file| file.bytes).sum(),
        }
    }

    /// Takes a recording out of the queue, or stops it.
    pub fn cancel(&self, place: &Place) {
        let waiting = {
            let mut inner = self.inner();
            let before = inner.queue.len();
            inner.queue.retain(|job| job.place != *place);
            if let Some((current, cancelled)) = &inner.current {
                if current == place {
                    cancelled.store(true, Ordering::Relaxed);
                }
            }
            inner.queue.len() < before
        };
        if waiting {
            self.tell(place, Status::Cancelled);
        }
    }

    fn cancel_all(&self) {
        let places: HashSet<Place> = {
            let inner = self.inner();
            let current = inner.current.iter().map(|(place, _)| place.clone());
            let waiting = inner.queue.iter().map(|job| job.place.clone());
            current.chain(waiting).collect()
        };
        for place in &places {
            self.cancel(place);
        }
    }

    /// The worker: one recording after another, then a while in case more
    /// come, then the model is let go and the thread ends.
    fn work(&self) {
        give_way();
        let mut rested = false;
        loop {
            let job = {
                let mut inner = self.inner();
                loop {
                    if let Some(job) = inner.queue.pop_front() {
                        inner.current = Some((job.place.clone(), Arc::clone(&job.cancelled)));
                        break Some(job);
                    }
                    if rested {
                        inner.working = false;
                        return;
                    }
                    let (next, waited) = self
                        .more
                        .wait_timeout(inner, LINGER)
                        .unwrap_or_else(PoisonError::into_inner);
                    inner = next;
                    if waited.timed_out() && inner.queue.is_empty() {
                        break None;
                    }
                }
            };
            let Some(job) = job else {
                if let Some(recogniser) = &self.recogniser {
                    recogniser.rest();
                }
                rested = true;
                continue;
            };
            rested = false;
            let status = self.finish(&job);
            self.inner().current = None;
            self.tell(&job.place, status);
        }
    }

    /// Recognises one, and says how it ended.
    fn finish(&self, job: &Job) -> Status {
        // A recogniser that fails on one recording is there for the next.
        let work = std::panic::AssertUnwindSafe(|| self.recognise(job));
        let result = std::panic::catch_unwind(work).unwrap_or_else(|_| {
            Err(Failure::Failed(
                "This recording cannot be recognised.".into(),
            ))
        });
        match result {
            Ok(transcript) => {
                let kept = self.keep(job.place.clone(), transcript.clone());
                if let Err(why) = kept {
                    eprintln!("speech: a text is not kept: {why}");
                }
                Status::Done { transcript }
            }
            Err(Failure::Cancelled) => Status::Cancelled,
            Err(Failure::NoWords) => Status::NoWords,
            Err(Failure::NoPacks) => self
                .catalog()
                .map_or(Status::NoWords, |catalog| self.nothing_here(catalog)),
            Err(Failure::Needs(pack, language)) => Status::Needs {
                language: Some(language),
                bytes: pack.file.bytes,
            },
            Err(Failure::Failed(why)) => Status::Failed { why },
        }
    }

    fn recognise(&self, job: &Job) -> Result<Transcript, Failure> {
        let recogniser = self.recogniser.as_ref().ok_or(Failure::NoPacks)?;
        let catalog = recogniser.catalog();
        let stopped = || job.cancelled.load(Ordering::Relaxed);
        self.tell(
            &job.place,
            Status::Working {
                text: String::new(),
                done: 0.0,
            },
        );
        let mut sound = Sound::open(&job.file)?;
        let whole = sound.seconds;
        let mut samples = Vec::new();
        let mut more = fill(&mut sound, &mut samples, START, &stopped)?;
        let files = |file: &ModelFile| {
            self.on_disk(file)
                .unwrap_or_else(|| self.models().join(file.stored()))
        };
        let settings = self.inner().settings.clone();
        let chosen = if let Some(language) = &job.language {
            // Nobody asks the detector: it was wrong.
            let said = std::slice::from_ref(language);
            route(catalog, &[], said, &|pack| self.has(pack))?
        } else {
            let likely = recogniser.languages(&files, &samples[..samples.len().min(START)])?;
            route(catalog, &likely, settings.picked(), &|pack| self.has(pack))?
        };
        let codes: Vec<&str> = chosen
            .languages
            .iter()
            .filter_map(|language| {
                let variant = settings.variants.get(language);
                chosen.pack.code(language, variant.map(String::as_str))
            })
            .collect();
        let mut transcript = Transcript {
            on_device: true,
            language: match &chosen.languages[..] {
                [one] => Some(one.clone()),
                _ => None,
            },
            ..Transcript::default()
        };
        let mut before = 0usize;
        loop {
            if more {
                more = fill(&mut sound, &mut samples, SECTION, &stopped)?;
            }
            let end = if more {
                quietest(&samples)
            } else {
                samples.len()
            };
            let after = before as f64 / RATE as f64;
            let known = whole.unwrap_or(0.0).max(after + end as f64 / RATE as f64);
            recogniser.words(&files, chosen.pack, &codes, &samples[..end], &mut |words| {
                add(&mut transcript, &words, after);
                let to = transcript.words.last().map_or(0, |word| word.to);
                self.tell(
                    &job.place,
                    Status::Working {
                        text: transcript.text.clone(),
                        done: (f64::from(to) / 1000.0 / known).clamp(0.0, 1.0) as f32,
                    },
                );
                !stopped()
            })?;
            if stopped() {
                return Err(Failure::Cancelled);
            }
            samples.drain(..end);
            before += end;
            if !more && samples.is_empty() {
                break;
            }
        }
        if transcript.text.trim().is_empty() {
            return Err(Failure::NoWords);
        }
        Ok(transcript)
    }
}

/// A download that is over, also when its future was dropped.
struct Over<'a>(&'a Speech, &'static Pack);

impl Drop for Over<'_> {
    fn drop(&mut self) {
        self.0.inner().downloads.retain(|each| each.pack != self.1);
        self.0.tell_state();
    }
}

/// Reads on until `samples` has `least`; `false` when the recording is over.
fn fill(
    sound: &mut Sound,
    samples: &mut Vec<f32>,
    least: usize,
    stopped: &dyn Fn() -> bool,
) -> Result<bool, Failure> {
    while samples.len() < least {
        if stopped() {
            return Err(Failure::Cancelled);
        }
        if !sound.read(samples)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Where to cut a section: the middle of the quietest third of a second in
/// its last half minute, so that no word is cut in two.
fn quietest(samples: &[f32]) -> usize {
    let from = samples.len().saturating_sub(CUT_WITHIN);
    let window = RATE / 3;
    let step = window / 4;
    (from..samples.len().saturating_sub(window))
        .step_by(step)
        .min_by(|a, b| {
            let loud = |at: usize| samples[at..at + window].iter().map(|s| s * s).sum::<f32>();
            loud(*a).total_cmp(&loud(*b))
        })
        .map_or(samples.len(), |at| at + window / 2)
}

/// This thread, and those it starts, take what the rest of the app leaves.
fn give_way() {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    // SAFETY: changes only this thread's own priority; it cannot fail in a
    // way that matters.
    unsafe {
        libc::setpriority(libc::PRIO_PROCESS, 0, 10);
    }
}

/// The folder's own name, for whoever shows how much it takes.
pub fn folder(data: &Path) -> PathBuf {
    data.join("speech")
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::posed::Posed;
    use crate::route::Likely;

    struct Here {
        speech: Arc<Speech>,
        heard: Arc<Mutex<Vec<Heard>>>,
        folder: PathBuf,
    }

    impl Drop for Here {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.folder);
        }
    }

    fn open(folder: &Path, posed: Posed) -> (Arc<Speech>, Arc<Mutex<Vec<Heard>>>) {
        let heard: Arc<Mutex<Vec<Heard>>> = Arc::default();
        let told = Arc::clone(&heard);
        let reports = Reports {
            state: Box::new(|_| ()),
            heard: Box::new(move |each| told.lock().expect("heard").push(each)),
        };
        let speech = Speech::open(folder.to_owned(), Some(Box::new(posed)), reports);
        (speech, heard)
    }

    fn here(name: &str, pace: u64, language: &str) -> Here {
        let folder = std::env::temp_dir().join(format!("speech-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let posed = Posed::new(Duration::from_millis(pace)).expect("a recogniser");
        *posed.heard.lock().expect("heard") = vec![Likely {
            language: Some(language.into()),
            sure: 0.9,
        }];
        let (speech, heard) = open(&folder, posed);
        Here {
            speech,
            heard,
            folder,
        }
    }

    fn place(message: &str) -> Place {
        Place {
            account: "a".into(),
            chat_id: "1".into(),
            message_id: message.into(),
        }
    }

    fn voice() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../mock-network/samples/voice.ogg")
    }

    impl Here {
        fn ask(&self, message: &str) -> Status {
            self.speech
                .transcribe(place(message), voice(), false, None)
                .expect("asked")
        }

        /// Waits for the message's last word.
        fn end(&self, message: &str) -> Status {
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(20) {
                let heard = self.heard.lock().expect("heard");
                let last = heard.iter().rev().find(|each| each.place == place(message));
                if let Some(last) = last {
                    if !matches!(last.status, Status::Waiting | Status::Working { .. }) {
                        return last.status.clone();
                    }
                }
                drop(heard);
                std::thread::sleep(Duration::from_millis(5));
            }
            panic!("{message} never ended");
        }

        fn row(&self, language: &str) -> Language {
            let state = self.speech.state();
            let found = state.languages.into_iter().find(|l| l.language == language);
            found.expect("a language")
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_model_is_asked_for_downloaded_and_used() {
        let here = here("used", 1, "en");
        assert!(matches!(
            here.ask("1"),
            Status::Needs { language: None, .. }
        ));
        assert!(!here.row("ru").here);
        let state = here.speech.download("en").await.expect("downloaded");
        assert_eq!(state.helpers, 0);
        assert!(state.used > 0);
        assert!(here.row("ru").here, "the pack holds Russian too");
        assert_eq!(here.row("uz").variants.len(), 2);
        assert_eq!(here.ask("1"), Status::Waiting);
        let Status::Done { transcript } = here.end("1") else {
            panic!("not done");
        };
        assert_eq!(transcript.text, "This was heard on the device.");
        assert_eq!(transcript.language.as_deref(), Some("en"));
        assert!(transcript.on_device);
        assert_eq!(transcript.words.len(), 6);
        // Kept with the message, also when the app starts again.
        let posed = Posed::new(Duration::ZERO).expect("a recogniser");
        let (again, _) = open(&here.folder, posed);
        assert_eq!(again.kept(&[place("1"), place("2")]).len(), 1);
        assert!(matches!(
            again.transcribe(place("1"), voice(), false, None),
            Ok(Status::Done { .. })
        ));
        assert_eq!(again.forget(|place| place.account == "a"), Ok(1));
        assert!(again.kept(&[place("1")]).is_empty());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_language_without_its_model_is_named() {
        let here = here("named", 1, "de");
        here.speech.download("en").await.expect("downloaded");
        here.ask("1");
        let Status::Needs { language, bytes } = here.end("1") else {
            panic!("not needed");
        };
        assert_eq!(language.as_deref(), Some("de"));
        assert_eq!(bytes, here.row("de").bytes);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn one_at_a_time_and_each_can_be_stopped() {
        let here = here("stopped", 40, "en");
        here.speech.download("en").await.expect("downloaded");
        for message in ["1", "2", "3"] {
            assert_eq!(here.ask(message), Status::Waiting);
        }
        here.speech.cancel(&place("2"));
        assert_eq!(here.end("2"), Status::Cancelled);
        std::thread::sleep(Duration::from_millis(60));
        here.speech.cancel(&place("1"));
        assert_eq!(here.end("1"), Status::Cancelled);
        assert!(matches!(here.end("3"), Status::Done { .. }));
        let heard = here.heard.lock().expect("heard");
        let first_of_3 = heard.iter().position(|each| each.place == place("3"));
        let last_of_1 = heard.iter().rposition(|each| each.place == place("1"));
        assert!(last_of_1 < first_of_3, "two at once");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_download_can_be_stopped_and_leaves_nothing() {
        let here = here("download", 150, "en");
        let speech = Arc::clone(&here.speech);
        let running = tokio::spawn(async move { speech.download("de").await });
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(here.row("fr").downloading.is_some());
        assert!(here.speech.download("de").await.is_err(), "twice");
        here.speech.cancel_download("de");
        running.await.expect("ran").expect("stopped");
        assert!(!here.row("de").here);
        assert_eq!(here.row("de").downloading, None);
        assert_eq!(here.speech.state().used, 0);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_file_that_is_another_one_is_thrown_away() {
        let here = here("another", 0, "en");
        let catalog = here.speech.catalog().expect("a catalogue");
        let wrong = ModelFile {
            sha256: catalog.packs[1].file.sha256,
            ..catalog.packs[0].file
        };
        let url = catalog.url(&wrong);
        let go = AtomicBool::new(false);
        let result = fetch(&url, &wrong, &here.speech.models(), &go, &|_| ()).await;
        assert!(matches!(result, Err(Stopped::Failed(_))));
        assert_eq!(here.speech.state().used, 0);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_older_model_works_until_it_is_updated() {
        let here = here("older", 0, "en");
        here.speech.download("en").await.expect("downloaded");
        let named = here.speech.models();
        let file = here.speech.catalog().expect("a catalogue").packs[0].file;
        let old = named.join("000000000000.en-ru-uk.tzf");
        std::fs::rename(named.join(file.stored()), &old).expect("made older");
        assert!(here.row("en").update && here.row("en").here);
        here.ask("1");
        assert!(matches!(here.end("1"), Status::Done { .. }));
        here.speech.download("en").await.expect("updated");
        assert!(!here.row("en").update);
        assert!(!old.exists());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn languages_are_picked_from_those_that_are_here() {
        let here = here("picked", 0, "en");
        assert!(here.speech.pick("ru").is_err());
        here.speech.download("ru").await.expect("downloaded");
        assert!(!here.speech.pick("ru").expect("picked").auto_detect);
        assert!(here.row("ru").picked);
        here.ask("1");
        let Status::Done { transcript } = here.end("1") else {
            panic!("not done");
        };
        assert_eq!(transcript.language.as_deref(), Some("ru"));
        assert!(here.speech.set_variant("uz", "uz-Cyrl").is_ok());
        assert_eq!(here.row("uz").variant, Some("uz-Cyrl"));
        assert!(here.speech.set_variant("uz", "ru").is_err());
        let state = here.speech.delete_models().expect("deleted");
        assert!(state.auto_detect && state.used == 0);
        assert_eq!(state.kept, 1, "the texts stay");
    }

    #[test]
    fn a_recording_that_cannot_be_read_says_so() {
        let here = here("broken", 0, "en");
        let runtime = tokio::runtime::Runtime::new().expect("a runtime");
        runtime
            .block_on(here.speech.download("en"))
            .expect("downloaded");
        let not_sound = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        here.speech
            .transcribe(place("1"), not_sound, false, None)
            .expect("asked");
        assert!(matches!(here.end("1"), Status::Failed { .. }));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_message_is_read_again_in_the_language_the_person_says() {
        // Heard as Ukrainian, which it is not.
        let here = here("as", 1, "uk");
        here.speech.download("en").await.expect("downloaded");
        here.ask("1");
        let language = |status| match status {
            Status::Done { transcript } => transcript.language,
            other => panic!("{other:?}"),
        };
        assert_eq!(language(here.end("1")).as_deref(), Some("uk"));
        here.heard.lock().expect("heard").clear();
        let asked = |language: &str| {
            let language = Some(language.to_owned());
            here.speech.transcribe(place("1"), voice(), true, language)
        };
        asked("ru").expect("asked");
        assert_eq!(language(here.end("1")).as_deref(), Some("ru"));
        // The new text is the one kept.
        let kept = here.speech.kept(&[place("1")]).remove(0).1;
        assert_eq!(kept.language.as_deref(), Some("ru"));
        // One that is not here is asked for, and the text stays.
        here.heard.lock().expect("heard").clear();
        asked("uz").expect("asked");
        let needs = here.end("1");
        assert!(
            matches!(needs, Status::Needs { language: Some(language), .. } if language == "uz")
        );
        assert_eq!(here.speech.kept(&[place("1")]).len(), 1);
    }

    #[test]
    fn a_section_ends_where_it_is_quiet() {
        let mut samples = vec![0.5f32; 60 * RATE];
        let quiet = 45 * RATE;
        samples[quiet..quiet + RATE].fill(0.0);
        let cut = quietest(&samples);
        assert!((quiet..quiet + RATE).contains(&cut), "{cut}");
    }
}
