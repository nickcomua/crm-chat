//! Tries a login to Google that the app keeps, without the person: Google's
//! check in the kept browser, then one registration at Google's relay
//! (`crates/gmessages/src/self_test.rs`). Prints one line, `PASS` or `FAIL`
//! with Google's code and the stage, and nothing of the account.
//!
//! ```sh
//! nix develop --accept-flake-config -c \
//!   cargo run -p crm-chat-desktop --example google-self-test -- --data-dir <dir>
//! ```
//!
//! `<dir>` is an app's data directory (it has `googlemessages/` in it), with
//! the app closed. `--mint-only` runs the check and asks the relay nothing.
//! This is live: each run without it registers a computer at Google.

const USAGE: &str = "google-self-test --data-dir <the app's data directory> [--mint-only]";

fn main() -> std::process::ExitCode {
    let (mut data, mut mint_only) = (None, false);
    let mut words = std::env::args_os().skip(1);
    while let Some(word) = words.next() {
        match word.to_str() {
            Some("--data-dir") => data = words.next().map(std::path::PathBuf::from),
            Some("--mint-only") => mint_only = true,
            _ => {
                eprintln!("{USAGE}");
                return std::process::ExitCode::from(2);
            }
        }
    }
    let Some(data) = data.and_then(|data| std::path::absolute(data).ok()) else {
        eprintln!("{USAGE}");
        return std::process::ExitCode::from(2);
    };
    // As the app's own wrapper has it (flake.nix).
    if std::env::var_os("WEBKIT_DISABLE_COMPOSITING_MODE").is_none() {
        std::env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
    }
    let outcome = google_self_test(data, mint_only);
    println!("{outcome}");
    std::process::ExitCode::from(u8::from(!outcome.starts_with("PASS")))
}

#[cfg(target_os = "linux")]
use crm_chat_desktop_lib::google_self_test;

#[cfg(not(target_os = "linux"))]
fn google_self_test(_data: std::path::PathBuf, _mint_only: bool) -> String {
    "FAIL code=none stage=only-on-linux".to_owned()
}
