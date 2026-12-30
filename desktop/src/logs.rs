//! What the network crates say to their log goes to standard error, which the
//! desktop's journal keeps: why a login or a message failed is not to be
//! guessed afterwards. Only the crates whose lines hold codes and no words of
//! anybody's are heard by themselves; `CRM_CHAT_LOG` asks for others, as
//! tracing's own filter (`crm_chat_signal=info`). Ids and numbers of people
//! are taken out of every line.

use std::io::Write;

use crm_chat_network::nameless::nameless;
use tracing_subscriber::EnvFilter;

const HEARD: &str = "crm_chat_gmessages=info";

/// Writes the log from now on.
pub fn start() {
    let wanted = std::env::var("CRM_CHAT_LOG").unwrap_or_else(|_| HEARD.to_owned());
    let started = tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::new(wanted))
        .with_ansi(false)
        .with_writer(|| Nameless(std::io::stderr()))
        .try_init();
    if let Err(error) = started {
        eprintln!("no log: {error}");
    }
}

struct Nameless<W>(W);

impl<W: Write> Write for Nameless<W> {
    /// One call holds one whole line.
    fn write(&mut self, line: &[u8]) -> std::io::Result<usize> {
        let line_out = nameless(&String::from_utf8_lossy(line));
        self.0.write_all(line_out.as_bytes())?;
        Ok(line.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct Kept(Arc<Mutex<Vec<u8>>>);

    impl Write for Kept {
        fn write(&mut self, line: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(line);
            Ok(line.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn the_codes_are_written_and_nobodys_number() {
        let kept = Kept::default();
        let to = kept.clone();
        let log = tracing_subscriber::fmt()
            .with_env_filter(EnvFilter::new(HEARD))
            .with_ansi(false)
            .with_writer(move || Nameless(to.clone()))
            .finish();
        tracing::subscriber::with_default(log, || {
            tracing::warn!(target: "crm_chat_gmessages::relay", "refused: HTTP 404, code 5, +15550100123");
            tracing::warn!(target: "crm_chat_signal", "another's");
        });
        let said = String::from_utf8(kept.0.lock().unwrap().clone()).unwrap();
        assert!(said.contains("HTTP 404, code 5, +…"), "{said}");
        assert!(!said.contains("another's"));
    }
}
