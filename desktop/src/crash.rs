//! What is left of a crash (docs/plans/crash-reports.md): a small file in
//! `crashes/` beside the app's data, and on Android the same lines in the
//! log. Nothing is sent anywhere; the settings show the newest one and copy it.
//!
//! Each run opens its file in advance and holds a lock on it, so that a run
//! that dies only has to write. The next start finds the files nobody holds:
//! an empty one was a good end, the others are kept, the newest few.
//!
//! A report has places in the code, never what the app worked with: of a
//! panic's message only fixed words are kept (`said`), of TDLib's last one
//! only the check that failed (`crm_chat_telegram::fatal`).

use std::fmt::{self, Write as _};
use std::fs::{File, OpenOptions};
use std::io::Write as _;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Once, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const FOLDER: &str = "crashes";
/// Of each kind.
const KEPT: usize = 5;
/// Panics written per run: most are caught, and a run may last for weeks.
const PANICS: usize = 5;
/// How long the settings tell of a crash.
const TOLD: Duration = Duration::from_secs(14 * 24 * 60 * 60);

static OUT: OnceLock<File> = OnceLock::new();

/// From here on a crash leaves a report. Called with the app's data directory
/// at every start, by the window's and by a push's; the first call counts.
pub(crate) fn start(data: &Path) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let folder = data.join(FOLDER);
        // Without a file the log still gets the lines.
        if let Ok(file) = begin(&folder) {
            let _ = OUT.set(file);
        }
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |panic| {
            panicked(panic);
            before(panic);
        }));
        native::start();
        crm_chat_telegram::fatal::on_fatal(|what| {
            line(format_args!("TDLib ends the app: {what}"));
        });
    });
}

fn seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// Tidies what earlier runs left and opens this run's file.
fn begin(folder: &Path) -> std::io::Result<File> {
    std::fs::create_dir_all(folder)?;
    tidy(folder);
    let name = format!("run-{}-{}", std::process::id(), seconds(SystemTime::now()));
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(folder.join(name))?;
    let _ = file.try_lock();
    Ok(file)
}

fn tidy(folder: &Path) {
    let names = || {
        std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
    };
    for name in names().filter(|name| name.starts_with("run-")) {
        let path = folder.join(&name);
        let Ok(file) = File::open(&path) else {
            continue;
        };
        // Held: that run still lives.
        if file.try_lock().is_err() {
            continue;
        }
        let text = std::fs::read(&path).unwrap_or_default();
        let text = String::from_utf8_lossy(&text);
        if text.is_empty() {
            let _ = std::fs::remove_file(&path);
            continue;
        }
        let ended = file.metadata().and_then(|file| file.modified());
        let ended = seconds(ended.unwrap_or(UNIX_EPOCH));
        // A panic alone was caught, or the app went on without that thread.
        let kind = if text.lines().any(|line| line.starts_with(SIGNAL)) {
            "crash"
        } else {
            "panic"
        };
        let _ = std::fs::rename(&path, folder.join(format!("{kind}-{ended:012}.txt")));
    }
    for kind in ["crash-", "panic-"] {
        let mut kept: Vec<_> = names().filter(|name| name.starts_with(kind)).collect();
        kept.sort_unstable();
        for old in kept.iter().rev().skip(KEPT) {
            let _ = std::fs::remove_file(folder.join(old));
        }
    }
}

/// The newest crash of an earlier run, while it is news.
fn newest(folder: &Path, now: SystemTime) -> Option<String> {
    let (ended, name) = std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let ended = name.strip_prefix("crash-")?.strip_suffix(".txt")?;
            Some((ended.parse::<u64>().ok()?, name))
        })
        .max()?;
    if seconds(now).saturating_sub(ended) > TOLD.as_secs() {
        return None;
    }
    let text = std::fs::read(folder.join(name)).ok()?;
    Some(String::from_utf8_lossy(&text).into_owned())
}

/// The report of the last crash, for the settings; none when all went well.
#[tauri::command]
pub(crate) async fn crash_report(app: tauri::AppHandle) -> Result<Option<String>, String> {
    use tauri::Manager;
    let data = app
        .path()
        .app_data_dir()
        .map_err(|_| "could not resolve the app's data directory".to_owned())?;
    Ok(newest(&data.join(FOLDER), SystemTime::now()))
}

/// How the line of a signal begins: what tells a crash from a caught panic.
const SIGNAL: &str = "signal ";

/// One line, made without allocating: a crashed app may have no heap left.
/// What does not fit is cut off.
struct Line {
    text: [u8; 400],
    len: usize,
}

impl fmt::Write for Line {
    fn write_str(&mut self, more: &str) -> fmt::Result {
        // Room for the end of the line and the NUL.
        let room = self.text.len() - 2 - self.len;
        let more = &more.as_bytes()[..more.len().min(room)];
        self.text[self.len..self.len + more.len()].copy_from_slice(more);
        self.len += more.len();
        Ok(())
    }
}

/// Writes a line to the report and, on Android, to the log.
fn line(what: fmt::Arguments<'_>) {
    let mut line = Line {
        text: [0; 400],
        len: 0,
    };
    let _ = line.write_fmt(what);
    #[cfg(target_os = "android")]
    native::log(&line.text);
    line.text[line.len] = b'\n';
    if let Some(mut out) = OUT.get() {
        let _ = out.write_all(&line.text[..=line.len]);
    }
}

/// `2026-12-29 01:02:03 UTC`, without allocating.
struct Utc(u64);

impl fmt::Display for Utc {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (days, second) = (self.0 / 86_400, self.0 % 86_400);
        // Howard Hinnant's `civil_from_days`, for days since 1970.
        let days = days + 719_468;
        let (era, day) = (days / 146_097, days % 146_097);
        let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
        let day = day - (365 * year + year / 4 - year / 100);
        let month = (5 * day + 2) / 153;
        let day = day - (153 * month + 2) / 5 + 1;
        let month = if month < 10 { month + 3 } else { month - 9 };
        let year = year + era * 400 + u64::from(month <= 2);
        let (hour, minute, second) = (second / 3_600, second / 60 % 60, second % 60);
        write!(
            out,
            "{year}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02} UTC"
        )
    }
}

/// The app's version and when it is now: the first line of every entry.
fn heading() {
    line(format_args!(
        "crm-chat {} {} {}, {}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        Utc(seconds(SystemTime::now())),
    ));
}

fn panicked(panic: &std::panic::PanicHookInfo<'_>) {
    static WRITTEN: AtomicUsize = AtomicUsize::new(0);
    if WRITTEN.fetch_add(1, Ordering::Relaxed) >= PANICS {
        return;
    }
    heading();
    let thread = std::thread::current();
    let (file, at) = panic
        .location()
        .map_or(("?", 0), |place| (place.file(), place.line()));
    line(format_args!(
        "panic on thread {} at {}:{at}: {}",
        thread.name().unwrap_or("without a name"),
        end_of(file),
        said(panic.payload()),
    ));
    native::frames(32);
}

/// The last parts of a source file's path: the first name the builder's
/// folders.
fn end_of(path: &str) -> &str {
    path.rmatch_indices('/')
        .nth(3)
        .map_or(path, |(at, _)| &path[at + 1..])
}

/// What a panic said, where that is fixed words. A message made up at run time
/// may quote anything, a chat's text as well, so of those only the beginnings
/// Rust itself writes are kept.
fn said(payload: &(dyn std::any::Any + Send)) -> &'static str {
    const RUST: [&str; 9] = [
        "called `Result::unwrap()` on an `Err` value",
        "called `Result::unwrap_err()` on an `Ok` value",
        "index out of bounds",
        "range start index",
        "range end index",
        "slice index starts at",
        "assertion `left == right` failed",
        "assertion `left != right` failed",
        "internal error: entered unreachable code",
    ];
    if let Some(words) = payload.downcast_ref::<&'static str>() {
        return words;
    }
    payload
        .downcast_ref::<String>()
        .and_then(|words| RUST.into_iter().find(|begins| words.starts_with(begins)))
        .unwrap_or("(its words are left out)")
}

/// Signals and the stack, on the systems this app is built for.
#[cfg(any(target_os = "linux", target_os = "android"))]
mod native {
    use std::ffi::{c_char, c_int, c_void, CStr};
    use std::sync::atomic::{AtomicI32, Ordering};
    use std::sync::OnceLock;

    use super::{heading, line, SIGNAL};

    /// How a program ends by its own fault. An abort (Rust's, TDLib's, the
    /// C library's) is the first.
    const FATAL: [(c_int, &str); 6] = [
        (libc::SIGABRT, "SIGABRT"),
        (libc::SIGSEGV, "SIGSEGV"),
        (libc::SIGBUS, "SIGBUS"),
        (libc::SIGILL, "SIGILL"),
        (libc::SIGFPE, "SIGFPE"),
        (libc::SIGTRAP, "SIGTRAP"),
    ];
    /// Writing the stack takes moments. If it hangs, on a lock the crashed
    /// thread holds, the app still ends.
    const LIMIT: u32 = 3;

    /// Whose signals they were: Android's own crash reporter, Rust's.
    static BEFORE: OnceLock<[libc::sigaction; FATAL.len()]> = OnceLock::new();
    /// The thread whose crash is being written.
    static WRITER: AtomicI32 = AtomicI32::new(0);

    pub(super) fn start() {
        let mut before: [libc::sigaction; FATAL.len()] = unsafe { std::mem::zeroed() };
        for ((signal, _), before) in FATAL.iter().zip(&mut before) {
            unsafe { libc::sigaction(*signal, std::ptr::null(), before) };
        }
        if BEFORE.set(before).is_err() {
            return;
        }
        for (signal, _) in FATAL {
            unsafe {
                let mut action: libc::sigaction = std::mem::zeroed();
                let handler: extern "C" fn(c_int, *mut libc::siginfo_t, *mut c_void) = caught;
                action.sa_sigaction = handler as usize;
                action.sa_flags = libc::SA_SIGINFO | libc::SA_ONSTACK;
                libc::sigemptyset(&mut action.sa_mask);
                libc::sigaction(signal, &action, std::ptr::null_mut());
            }
        }
    }

    /// Only what is safe in a signal handler: no allocation, no lock but the
    /// loader's, which `frames` needs, after the important lines are out.
    extern "C" fn caught(signal: c_int, info: *mut libc::siginfo_t, context: *mut c_void) {
        let thread = unsafe { libc::syscall(libc::SYS_gettid) } as i32;
        match WRITER.compare_exchange(0, thread, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => {
                unsafe { libc::alarm(LIMIT) };
                write(signal, info, context, thread);
                unsafe { libc::alarm(0) };
            }
            // Writing it failed too: what is written has to do.
            Err(writer) if writer == thread => {}
            // The first crash is the one to know about: let it finish.
            Err(_) => {
                unsafe { libc::sleep(LIMIT) };
            }
        }
        pass_on(signal, info, context);
    }

    fn write(signal: c_int, info: *mut libc::siginfo_t, context: *mut c_void, thread: i32) {
        let mut name = [0u8; 16];
        unsafe { libc::prctl(libc::PR_GET_NAME, name.as_mut_ptr()) };
        let name = CStr::from_bytes_until_nul(&name)
            .ok()
            .and_then(|name| name.to_str().ok())
            .unwrap_or("?");
        let called = FATAL
            .iter()
            .find(|(number, _)| *number == signal)
            .map_or("?", |(_, called)| called);
        let code = unsafe { (*info).si_code };
        heading();
        line(format_args!(
            "{SIGNAL}{signal} ({called}), code {code}, on thread {name} ({thread})"
        ));
        // Only a fault of this thread's own has an address.
        if code > 0 && matches!(signal, libc::SIGSEGV | libc::SIGBUS) {
            let address = unsafe { (*info).si_addr() } as usize;
            let stack = stack_pointer(context);
            if address.abs_diff(stack) < 64 * 1024 {
                line(format_args!(
                    "at the end of the stack: most likely too deep"
                ));
            } else if address < 64 * 1024 {
                line(format_args!("at address {address:#x}: a null pointer"));
            }
        }
        frames(48);
    }

    fn stack_pointer(context: *mut c_void) -> usize {
        let context = context.cast::<libc::ucontext_t>();
        #[cfg(target_arch = "aarch64")]
        return unsafe { (*context).uc_mcontext.sp as usize };
        #[cfg(target_arch = "x86_64")]
        return unsafe { (*context).uc_mcontext.gregs[libc::REG_RSP as usize] as usize };
        #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
        {
            let _ = context;
            0
        }
    }

    /// The app ends as it would have without this.
    fn pass_on(signal: c_int, info: *mut libc::siginfo_t, context: *mut c_void) {
        let before = FATAL
            .iter()
            .position(|(number, _)| *number == signal)
            .and_then(|at| BEFORE.get()?.get(at));
        let handler = before.map_or(libc::SIG_DFL, |before| before.sa_sigaction);
        if matches!(handler, libc::SIG_DFL | libc::SIG_IGN) {
            unsafe {
                libc::signal(signal, libc::SIG_DFL);
                // A fault comes again by itself on return; a signal that was
                // sent does not.
                if (*info).si_code <= 0 {
                    let (process, thread) = (libc::getpid(), libc::syscall(libc::SYS_gettid));
                    libc::syscall(libc::SYS_tgkill, process, thread, signal);
                }
            }
        } else if before.is_some_and(|before| before.sa_flags & libc::SA_SIGINFO != 0) {
            let handler: extern "C" fn(c_int, *mut libc::siginfo_t, *mut c_void) =
                unsafe { std::mem::transmute(handler) };
            handler(signal, info, context);
        } else {
            let handler: extern "C" fn(c_int) = unsafe { std::mem::transmute(handler) };
            handler(signal);
        }
    }

    // The unwinder Rust's own panics use; it is linked in every build.
    unsafe extern "C" {
        fn _Unwind_Backtrace(
            each: extern "C" fn(*mut c_void, *mut c_void) -> c_int,
            with: *mut c_void,
        ) -> c_int;
        fn _Unwind_GetIP(context: *mut c_void) -> usize;
    }

    struct Walk {
        number: usize,
        most: usize,
    }

    /// The calls that led here, newest first, as `library+offset` for
    /// `llvm-symbolizer` or `addr2line` on the same build.
    pub(super) fn frames(most: usize) {
        extern "C" fn each(context: *mut c_void, walk: *mut c_void) -> c_int {
            let walk = unsafe { &mut *walk.cast::<Walk>() };
            let address = unsafe { _Unwind_GetIP(context) };
            if walk.number >= walk.most || address == 0 {
                // _URC_NORMAL_STOP
                return 4;
            }
            frame(walk.number, address);
            walk.number += 1;
            0
        }
        let mut walk = Walk { number: 0, most };
        unsafe { _Unwind_Backtrace(each, (&raw mut walk).cast()) };
    }

    struct Search {
        address: usize,
        offset: usize,
        name: *const c_char,
    }

    fn frame(number: usize, address: usize) {
        let mut search = Search {
            address,
            offset: 0,
            name: std::ptr::null(),
        };
        unsafe { libc::dl_iterate_phdr(Some(holds), (&raw mut search).cast()) };
        if search.name.is_null() {
            line(format_args!("#{number:02} ?"));
            return;
        }
        let path = unsafe { CStr::from_ptr(search.name) }.to_bytes();
        let name = path.rsplit(|byte| *byte == b'/').next().unwrap_or(path);
        // The program itself has no name.
        let name = match std::str::from_utf8(name) {
            Ok("") => "crm-chat",
            Ok(name) => name,
            Err(_) => "?",
        };
        line(format_args!("#{number:02} {name}+{:#x}", search.offset));
    }

    /// Whether this library has the address in one of its parts.
    unsafe extern "C" fn holds(
        library: *mut libc::dl_phdr_info,
        _size: usize,
        search: *mut c_void,
    ) -> c_int {
        let (library, search) = unsafe { (&*library, &mut *search.cast::<Search>()) };
        let base = library.dlpi_addr as usize;
        for at in 0..usize::from(library.dlpi_phnum) {
            let part = unsafe { &*library.dlpi_phdr.add(at) };
            let from = base.wrapping_add(part.p_vaddr as usize);
            if part.p_type == libc::PT_LOAD
                && (from..from.wrapping_add(part.p_memsz as usize)).contains(&search.address)
            {
                search.offset = search.address.wrapping_sub(base);
                search.name = library.dlpi_name;
                return 1;
            }
        }
        0
    }

    /// To Android's log, as an error of the app's own.
    #[cfg(target_os = "android")]
    pub(super) fn log(text: &[u8]) {
        #[link(name = "log")]
        unsafe extern "C" {
            fn __android_log_write(level: c_int, tag: *const c_char, text: *const c_char) -> c_int;
        }
        const ERROR: c_int = 6;
        if let Ok(text) = CStr::from_bytes_until_nul(text) {
            unsafe { __android_log_write(ERROR, c"crm-chat-crash".as_ptr(), text.as_ptr()) };
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
mod native {
    pub(super) fn start() {}
    pub(super) fn frames(_most: usize) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> std::path::PathBuf {
        let folder =
            std::env::temp_dir().join(format!("crm-chat-crash-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("a folder");
        folder
    }

    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(folder)
            .expect("read")
            .map(|entry| {
                entry
                    .expect("entry")
                    .file_name()
                    .into_string()
                    .expect("name")
            })
            .collect();
        names.sort_unstable();
        names
    }

    #[test]
    fn a_time_reads_as_a_date() {
        assert_eq!(Utc(0).to_string(), "1970-01-01 00:00:00 UTC");
        assert_eq!(Utc(951_782_399).to_string(), "2000-02-28 23:59:59 UTC");
        assert_eq!(Utc(951_782_400).to_string(), "2000-02-29 00:00:00 UTC");
        assert_eq!(Utc(1_798_499_358).to_string(), "2026-12-28 23:09:18 UTC");
    }

    #[test]
    fn a_panics_message_never_quotes_the_app() {
        let said = |payload: Box<dyn std::any::Any + Send>| said(&*payload);
        assert_eq!(said(Box::new("no window")), "no window");
        assert_eq!(
            said(Box::new("secret text".to_owned())),
            "(its words are left out)"
        );
        assert_eq!(
            said(Box::new(
                "called `Result::unwrap()` on an `Err` value: \"secret\"".to_owned()
            )),
            "called `Result::unwrap()` on an `Err` value"
        );
    }

    #[test]
    fn a_path_loses_the_builders_folders() {
        assert_eq!(
            end_of("/home/me/.cargo/registry/src/index/tao-0.37.2/src/lib.rs"),
            "index/tao-0.37.2/src/lib.rs"
        );
        assert_eq!(end_of("desktop/src/lib.rs"), "desktop/src/lib.rs");
    }

    #[test]
    fn a_long_line_is_cut() {
        let mut line = Line {
            text: [0; 400],
            len: 0,
        };
        write!(line, "{}", "x".repeat(1_000)).expect("cut, not refused");
        assert_eq!(line.len, 398);
    }

    #[test]
    fn only_dead_runs_that_said_something_are_kept() {
        let folder = folder("tidy");
        std::fs::write(folder.join("run-1-1"), "").expect("write");
        std::fs::write(folder.join("run-2-2"), "panic on thread x\n").expect("write");
        std::fs::write(folder.join("run-3-3"), "crm-chat\nsignal 6 (SIGABRT)\n").expect("write");
        for old in 0..7 {
            std::fs::write(folder.join(format!("crash-{old:012}.txt")), "signal 6\n")
                .expect("write");
        }
        let mine = begin(&folder).expect("begins");
        let kept = names(&folder);
        assert_eq!(
            kept.iter()
                .filter(|name| name.starts_with("crash-"))
                .count(),
            5
        );
        assert_eq!(
            kept.iter()
                .filter(|name| name.starts_with("panic-"))
                .count(),
            1
        );
        assert_eq!(
            kept.iter().filter(|name| name.starts_with("run-")).count(),
            1
        );
        // Mine is held, so a second start leaves it.
        tidy(&folder);
        assert_eq!(names(&folder), kept);
        assert_eq!(
            newest(&folder, SystemTime::now()).as_deref(),
            Some("crm-chat\nsignal 6 (SIGABRT)\n")
        );
        assert_eq!(newest(&folder, SystemTime::now() + TOLD * 2), None);
        drop(mine);
        let _ = std::fs::remove_dir_all(folder);
    }

    /// The test below runs this one as a program of its own and lets it die.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "ends the program; run by a_crash_leaves_a_report"]
    fn dies() {
        let Some(way) = std::env::var_os("CRM_CHAT_DIES") else {
            return;
        };
        let data = std::env::var_os("CRM_CHAT_DIES_IN").expect("a folder");
        start(Path::new(&data));
        let way = way.into_string().expect("a word");
        let _ = std::thread::Builder::new()
            .name("some-thread".into())
            .spawn(move || match way.as_str() {
                "abort" => std::process::abort(),
                "panic" => panic!("secret {}", std::hint::black_box(5)),
                "null" => unsafe { std::ptr::null_mut::<u8>().write_volatile(1) },
                _ => {
                    fn deep(depth: usize) -> usize {
                        let room = std::hint::black_box([depth; 64]);
                        if depth == usize::MAX {
                            return 0;
                        }
                        deep(depth + 1) + room[depth % 64]
                    }
                    std::hint::black_box(deep(0));
                }
            })
            .expect("a thread")
            .join();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_crash_leaves_a_report() {
        use std::os::unix::process::ExitStatusExt;
        let report = |way: &str| {
            let data = folder(way);
            let status = std::process::Command::new(std::env::current_exe().expect("this test"))
                .args(["--ignored", "--exact", "crash::tests::dies"])
                .env("CRM_CHAT_DIES", way)
                .env("CRM_CHAT_DIES_IN", &data)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .expect("runs");
            let kept = data.join(FOLDER);
            tidy(&kept);
            let name = names(&kept).pop().expect("a report");
            let text = std::fs::read_to_string(kept.join(&name)).expect("read");
            let _ = std::fs::remove_dir_all(data);
            assert!(text.contains("some-thread"), "{text}");
            assert!(text.contains("\n#05 "), "{text}");
            assert!(!text.contains("secret"), "{text}");
            assert!(text.len() < 16 * 1024, "{} bytes", text.len());
            (status.signal(), name, text)
        };
        let (signal, name, text) = report("abort");
        assert_eq!(signal, Some(libc::SIGABRT), "{text}");
        assert!(name.starts_with("crash-"));
        assert!(text.contains("signal 6 (SIGABRT)"), "{text}");
        let (signal, _, text) = report("null");
        assert_eq!(signal, Some(libc::SIGSEGV), "{text}");
        assert!(text.contains("a null pointer"), "{text}");
        let (signal, _, text) = report("deep");
        assert!(signal.is_some(), "{text}");
        assert!(text.contains("most likely too deep"), "{text}");
        let (signal, name, text) = report("panic");
        assert_eq!(signal, None, "{text}");
        assert!(name.starts_with("panic-"));
        assert!(text.contains("desktop/src/crash.rs:"), "{text}");
    }
}
