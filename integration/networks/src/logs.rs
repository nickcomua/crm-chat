//! What the network crates say to their log, printed among the scenarios:
//! `CRM_CHAT_LOG`, as tracing's own filter (`crm_chat_signal=info`). Who and
//! what number it is about is left out, as these lines are passed around.

use std::io::Write;

use crm_chat_network::nameless::nameless;
use tracing_subscriber::EnvFilter;

/// Prints the log from now on, where `CRM_CHAT_LOG` asks for it.
pub fn start() {
    let Ok(wanted) = std::env::var("CRM_CHAT_LOG") else {
        return;
    };
    let started = tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::new(wanted))
        .with_ansi(false)
        .without_time()
        .with_writer(|| Nameless)
        .try_init();
    if let Err(error) = started {
        println!("  no log: {error}");
    }
}

/// Standard output, without ids and numbers of people.
struct Nameless;

impl Write for Nameless {
    /// One call holds one whole line.
    fn write(&mut self, line: &[u8]) -> std::io::Result<usize> {
        print!("  log: {}", nameless(&String::from_utf8_lossy(line)));
        Ok(line.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        std::io::stdout().flush()
    }
}
