//! Reads recordings as the app does, and says how long each took and how
//! much memory: `cargo run --release -p crm-chat-speech --features
//! gpl-speech --example read -- <folder> <language to download> <file>…`.
//! The folder keeps the models. Not for real people's messages.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Instant;

use crm_chat_speech::{built_in, Place, Reports, Speech, Status};

/// The most memory this process has had, in MB (Linux).
fn most_memory() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .unwrap_or_default()
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .and_then(|rest| {
            rest.trim()
                .trim_end_matches("kB")
                .trim()
                .parse::<u64>()
                .ok()
        })
        .unwrap_or(0)
        / 1024
}

#[tokio::main]
async fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let folder = args.next().ok_or("which folder?")?;
    let languages = args.next().ok_or("which language?")?;
    let (told, heard) = mpsc::channel();
    let reports = Reports {
        state: Box::new(|_| ()),
        heard: Box::new(move |each| {
            let _ = told.send(each.status);
        }),
    };
    let speech = Speech::open(PathBuf::from(folder), built_in(), reports);
    println!("before anything: {} MB", most_memory());
    for language in languages.split(',') {
        let started = Instant::now();
        let state = speech.download(language).await?;
        println!(
            "{language}: here after {:.1} s, {} MB on disk in all",
            started.elapsed().as_secs_f32(),
            state.used / 1_000_000
        );
    }
    for file in args {
        let started = Instant::now();
        let place = Place {
            account: "test".into(),
            chat_id: "test".into(),
            message_id: file.clone(),
        };
        speech.transcribe(place, Path::new(&file).to_owned(), true, None)?;
        let mut first = None;
        loop {
            match heard.recv().map_err(|error| error.to_string())? {
                Status::Waiting => {}
                Status::Working { text, .. } => {
                    if !text.is_empty() {
                        first.get_or_insert_with(|| started.elapsed());
                    }
                }
                Status::Done { transcript } => {
                    let seconds = started.elapsed().as_secs_f32();
                    println!(
                        "\n{file}\n  {seconds:.2} s in all, first words after {:.2} s, {} words until {:.1} s, most memory {} MB, {:?}\n  {}",
                        first.unwrap_or_default().as_secs_f32(),
                        transcript.words.len(),
                        transcript.words.last().map_or(0.0, |word| word.to as f32 / 1000.0),
                        most_memory(),
                        transcript.language,
                        transcript.text.chars().take(600).collect::<String>(),
                    );
                    break;
                }
                other => {
                    println!("\n{file}\n  {other:?}");
                    break;
                }
            }
        }
    }
    Ok(())
}
