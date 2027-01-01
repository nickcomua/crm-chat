//! Files the desktop app is started with (`crm-chat-desktop photo.jpg`, or a
//! file manager's "Open with"), also while it runs already: the page asks
//! which chat they go to, as for what an Android app shares
//! (web/src/shareIn.ts), and reads them a piece at a time.

use std::collections::VecDeque;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::Serialize;
use tauri::ipc::Response;

/// As many files as one share brings; the page says how many were left.
const MOST_FILES: usize = 30;

/// How much of a file one call reads.
const PIECE: u64 = 2 * 1024 * 1024;

#[derive(Debug)]
struct Batch {
    id: String,
    files: Vec<PathBuf>,
    over: usize,
    /// Files that are not there, or are the app's own.
    refused: usize,
}

#[derive(Debug, Default)]
struct Waiting {
    made: u32,
    batches: VecDeque<Batch>,
}

static WAITING: Mutex<Option<Waiting>> = Mutex::new(None);

fn waiting<T>(work: impl FnOnce(&mut Waiting) -> T) -> T {
    let mut waiting = WAITING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    work(waiting.get_or_insert_with(Waiting::default))
}

/// The files among the program's arguments, as whole paths: a second start
/// hands them to the first, which has another directory.
pub(crate) fn arguments(args: impl Iterator<Item = String>, here: &Path) -> Vec<String> {
    let mut only_files = false;
    args.filter_map(|arg| {
        if !only_files && arg.starts_with('-') {
            only_files = arg == "--";
            return None;
        }
        let path = if arg.starts_with("file:") {
            tauri::Url::parse(&arg).ok()?.to_file_path().ok()?
        } else {
            here.join(arg)
        };
        path.to_str().map(str::to_owned)
    })
    .collect()
}

impl Waiting {
    /// Keeps the files for the page; false when there are none. Not those in
    /// `own`: the app's sessions are nobody's to send.
    fn add(&mut self, paths: Vec<String>, own: Option<&Path>) -> bool {
        if paths.is_empty() {
            return false;
        }
        let own = own.and_then(|own| own.canonicalize().ok());
        let given = paths.len();
        let mut files: Vec<PathBuf> = paths
            .into_iter()
            .filter_map(|path| Path::new(&path).canonicalize().ok())
            .filter(|path| path.is_file())
            .filter(|path| own.as_ref().is_none_or(|own| !path.starts_with(own)))
            .collect();
        let refused = given - files.len();
        let over = files.len().saturating_sub(MOST_FILES);
        files.truncate(MOST_FILES);
        self.made += 1;
        self.batches.push_back(Batch {
            id: format!("opened-{}", self.made),
            files,
            over,
            refused,
        });
        true
    }
}

pub(crate) fn add(paths: Vec<String>) -> bool {
    waiting(|waiting| waiting.add(paths, crate::data_dir().as_deref()))
}

/// Tells the page that there are some (`crm:shared`, as Android's app does).
pub(crate) fn tell(app: &tauri::AppHandle) {
    use tauri::Manager;
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.eval("document.dispatchEvent(new CustomEvent('crm:shared'))");
    }
}

/// `ShareAbout` in web/src/shareInSchema.ts.
#[derive(Debug, Serialize)]
pub(crate) struct Opened {
    id: String,
    text: String,
    html: String,
    title: String,
    chat: String,
    picture: bool,
    over: usize,
    refused: usize,
    files: Vec<OpenedFile>,
}

#[derive(Debug, Serialize)]
struct OpenedFile {
    name: String,
    mime: String,
    size: u64,
}

impl Batch {
    fn about(&self) -> Opened {
        Opened {
            id: self.id.clone(),
            text: String::new(),
            html: String::new(),
            title: String::new(),
            chat: String::new(),
            picture: false,
            over: self.over,
            refused: self.refused,
            files: self
                .files
                .iter()
                .map(|path| OpenedFile {
                    name: path
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    // By its name, in the page (web/src/incoming.ts).
                    mime: "application/octet-stream".to_owned(),
                    size: path.metadata().map_or(0, |about| about.len()),
                })
                .collect(),
        }
    }
}

/// The newest files that wait; `done`: those the page is done with.
#[tauri::command]
pub(crate) async fn opened_files(done: Option<String>) -> Option<Opened> {
    waiting(|waiting| {
        if let Some(done) = done {
            waiting.batches.retain(|batch| batch.id != done);
        }
        waiting.batches.back().map(Batch::about)
    })
}

/// The next piece of a file; empty at its end.
#[tauri::command]
pub(crate) async fn read_opened_file(
    id: String,
    index: usize,
    offset: u64,
) -> Result<Response, String> {
    let path = waiting(|waiting| {
        let batch = waiting.batches.iter().find(|batch| batch.id == id)?;
        batch.files.get(index).cloned()
    })
    .ok_or_else(|| "no such file".to_owned())?;
    let read = tauri::async_runtime::spawn_blocking(move || piece(&path, offset));
    match read.await {
        Ok(Ok(bytes)) => Ok(Response::new(bytes)),
        _ => Err("The file could not be read.".to_owned()),
    }
}

fn piece(path: &Path, offset: u64) -> std::io::Result<Vec<u8>> {
    let mut file = std::fs::File::open(path)?;
    file.seek(SeekFrom::Start(offset))?;
    let mut bytes = Vec::new();
    file.take(PIECE).read_to_end(&mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        arguments(list.iter().map(|arg| (*arg).to_owned()), Path::new("/here"))
    }

    #[test]
    fn arguments_are_files_unless_they_are_options() {
        assert_eq!(
            args(&["--quiet", "a.jpg", "/b/c.txt", "file:///d/e%20f.png"]),
            ["/here/a.jpg", "/b/c.txt", "/d/e f.png"]
        );
        assert_eq!(args(&["--", "-odd.txt"]), ["/here/-odd.txt"]);
        assert!(args(&["file://elsewhere.example/x"]).is_empty());
    }

    #[test]
    fn what_is_missing_or_the_apps_own_is_counted_and_not_given() {
        let folder = std::env::temp_dir().join(format!("crm-opened-{}", std::process::id()));
        let own = folder.join("own");
        std::fs::create_dir_all(&own).expect("a folder");
        let paths: Vec<String> = [folder.join("a.txt"), own.join("session")]
            .iter()
            .map(|path| {
                std::fs::write(path, "hello").expect("a file");
                path.to_string_lossy().into_owned()
            })
            .chain([folder.join("none").to_string_lossy().into_owned()])
            .collect();
        let mut waiting = Waiting::default();
        assert!(!waiting.add(Vec::new(), None));
        assert!(waiting.add(paths, Some(&own)));
        let batch = waiting.batches.back().expect("a batch");
        assert_eq!((batch.files.len(), batch.refused, batch.over), (1, 2, 0));
        let about = batch.about();
        assert_eq!(
            (about.files[0].name.as_str(), about.files[0].size),
            ("a.txt", 5)
        );
        assert_eq!(piece(&batch.files[0], 2).expect("a piece"), b"llo");
        assert!(piece(&batch.files[0], 5).expect("its end").is_empty());
        std::fs::remove_dir_all(&folder).expect("removed");
    }

    #[test]
    fn too_many_are_counted() {
        let mut waiting = Waiting::default();
        let me = std::env::current_exe().expect("this test");
        let paths = vec![me.to_string_lossy().into_owned(); MOST_FILES + 2];
        assert!(waiting.add(paths, None));
        let batch = waiting.batches.back().expect("a batch");
        assert_eq!((batch.files.len(), batch.over), (MOST_FILES, 2));
    }
}
