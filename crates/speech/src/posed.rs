//! A recogniser that only pretends, with a server of its own for its models:
//! for the tests here and for the app's scenarios on the mock network. It
//! reaches nothing but this device. In no build given to anyone.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::catalog::{Catalog, ModelFile, Pack};
use crate::recogniser::{Failure, Files, Recogniser};
use crate::route::Likely;
use crate::words::{Word, Words};

/// The languages it pretends to know, a pack each line.
const PACKS: &[(&str, &[&str])] = &[
    ("en-ru-uk", &["en", "ru", "uk"]),
    ("fr-de", &["fr", "de"]),
    ("en-uz", &["en", "uz-Latn", "uz-Cyrl"]),
];

/// What each model's file holds, unpacked, over and over.
const LINE: &str = "a pretended model ";

/// Pieces a file is served in, and the wait before each.
const PIECES: usize = 8;

pub struct Posed {
    catalog: &'static Catalog,
    /// What the next recordings are in.
    pub heard: Mutex<Vec<Likely>>,
    /// What they say, a word each.
    pub says: Mutex<Vec<&'static str>>,
    /// How long each word takes.
    pub pace: Duration,
}

fn packed(name: &str) -> std::io::Result<Vec<u8>> {
    let mut out = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::none());
    out.write_all(name.as_bytes())?;
    out.write_all(LINE.repeat(16 * 1024).as_bytes())?;
    out.finish()
}

fn leaked<T>(of: Vec<T>) -> &'static [T] {
    Box::leak(of.into_boxed_slice())
}

impl Posed {
    /// `pace`: how long a word takes to recognise, and a piece of a model to
    /// download.
    pub fn new(pace: Duration) -> std::io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let address = listener.local_addr()?;
        let mut served = Vec::new();
        let mut file = |name: String| -> std::io::Result<ModelFile> {
            let bytes = packed(&name)?;
            let sum: String = Sha256::digest(&bytes)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            let name: &'static str = name.leak();
            let made = ModelFile {
                name,
                bytes: bytes.len() as u64,
                sha256: sum.leak(),
            };
            served.push((name, bytes));
            Ok(made)
        };
        let helper = file("helper.bin.gz".into())?;
        let mut packs = Vec::new();
        for (key, codes) in PACKS {
            packs.push(Pack {
                key,
                file: file(format!("{key}.tzf.gz"))?,
                codes,
            });
        }
        std::thread::spawn(move || {
            let served: &'static [(&str, Vec<u8>)] = leaked(served);
            for stream in listener.incoming().filter_map(Result::ok) {
                std::thread::spawn(move || serve(stream, served, pace));
            }
        });
        let catalog = Box::leak(Box::new(Catalog {
            source: format!("http://{address}").leak(),
            revision: "1",
            folder: "models",
            helpers: leaked(vec![helper]),
            packs: leaked(packs),
        }));
        Ok(Self {
            catalog,
            heard: Mutex::new(vec![Likely {
                language: Some("en".into()),
                sure: 0.9,
            }]),
            says: Mutex::new(vec!["This", "was", "heard", "on", "the", "device."]),
            pace,
        })
    }
}

/// Answers one request; the client asks for nothing but these files.
fn serve(mut stream: TcpStream, files: &[(&str, Vec<u8>)], pace: Duration) -> Option<()> {
    let mut head = Vec::new();
    let mut byte = [0];
    while !head.ends_with(b"\r\n\r\n") && head.len() < 16 * 1024 {
        stream.read_exact(&mut byte).ok()?;
        head.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&head).into_owned();
    let name = head.split(' ').nth(1)?.rsplit('/').next()?;
    let Some((_, bytes)) = files.iter().find(|(each, _)| *each == name) else {
        return stream
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .ok();
    };
    let start = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        bytes.len()
    );
    stream.write_all(start.as_bytes()).ok()?;
    for piece in bytes.chunks(bytes.len().div_ceil(PIECES)) {
        std::thread::sleep(pace);
        stream.write_all(piece).ok()?;
    }
    Some(())
}

/// A pretended model is read as a real one is: a broken one is found.
fn check(files: Files<'_>, file: &ModelFile) -> Result<(), Failure> {
    let read = std::fs::read(files(file)).unwrap_or_default();
    if read.starts_with(file.name.as_bytes()) {
        Ok(())
    } else {
        Err(Failure::Failed("The speech model cannot be read.".into()))
    }
}

impl Recogniser for Posed {
    fn catalog(&self) -> &'static Catalog {
        self.catalog
    }

    fn languages(&self, files: Files<'_>, _: &[f32]) -> Result<Vec<Likely>, Failure> {
        check(files, &self.catalog.helpers[0])?;
        Ok(self
            .heard
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone())
    }

    fn words(
        &self,
        files: Files<'_>,
        pack: &'static Pack,
        codes: &[&str],
        sound: &[f32],
        more: &mut dyn FnMut(Words) -> bool,
    ) -> Result<(), Failure> {
        check(files, &pack.file)?;
        if codes.is_empty() {
            return Err(Failure::NoWords);
        }
        let says = self
            .says
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let each = sound.len() as f32 / crate::audio::RATE as f32 / says.len().max(1) as f32;
        for (index, word) in says.iter().enumerate() {
            std::thread::sleep(self.pace);
            let said = Word {
                text: (*word).to_owned(),
                from: index as f32 * each,
                to: (index + 1) as f32 * each,
                joined: false,
            };
            if !more(vec![said]) {
                return Err(Failure::Cancelled);
            }
        }
        Ok(())
    }

    fn rest(&self) {}
}
