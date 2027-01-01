//! How far a download or an upload is: a writer and an upload source that
//! count the bytes going through them and tell a callback, a step at a time.

use std::io::{Read, Seek, SeekFrom, Write};

use whatsapp_rust::wacore::download::DownloadWriter;

/// Bytes between two reports.
const STEP: u64 = 256 * 1024;

/// What is told: bytes done, of how many (0 when unknown).
pub type Report = dyn Fn(u64, u64) + Send + Sync;

/// Counts what has passed and reports each [`STEP`].
struct Meter<F> {
    total: u64,
    done: u64,
    told: Option<u64>,
    report: F,
}

impl<F: Fn(u64, u64)> Meter<F> {
    fn new(total: u64, report: F) -> Self {
        Self {
            total,
            done: 0,
            told: None,
            report,
        }
    }

    /// `done` bytes have passed: reported when a step further than the last
    /// report, or the whole.
    fn at(&mut self, done: u64) {
        self.done = done;
        let due = match self.told {
            None => true,
            Some(told) => {
                done >= told + STEP || (self.total > 0 && done >= self.total && told < done)
            }
        };
        if due {
            self.told = Some(done);
            (self.report)(done, self.total);
        }
    }
}

/// A download's sink that reports how much of it has been written.
pub struct Counting<W, F> {
    inner: W,
    position: u64,
    meter: Meter<F>,
}

impl<W, F: Fn(u64, u64)> Counting<W, F> {
    /// `inner`, reporting to `report` out of `total` bytes (0: unknown).
    pub fn new(inner: W, total: u64, report: F) -> Self {
        Self {
            inner,
            position: 0,
            meter: Meter::new(total, report),
        }
    }
}

impl<W: Write, F: Fn(u64, u64)> Write for Counting<W, F> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let written = self.inner.write(buf)?;
        self.position += written as u64;
        if self.position > self.meter.done {
            self.meter.at(self.position);
        }
        Ok(written)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

impl<W: Seek, F> Seek for Counting<W, F> {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        self.position = self.inner.seek(to)?;
        Ok(self.position)
    }
}

impl<W: DownloadWriter, F: Fn(u64, u64)> DownloadWriter for Counting<W, F> {
    fn truncate(&mut self, len: u64) -> std::io::Result<()> {
        self.inner.truncate(len)
    }
}

/// An upload's encrypted bytes, reporting how many have been read out to
/// the server. A retry starts reading again from where it resumes.
pub struct Sending {
    data: std::sync::Arc<[u8]>,
    report: std::sync::Arc<Report>,
}

impl Sending {
    pub fn new(data: Vec<u8>, report: std::sync::Arc<Report>) -> Self {
        Self {
            data: data.into(),
            report,
        }
    }
}

impl whatsapp_rust::wacore::upload::UploadSource for Sending {
    fn len(&self) -> u64 {
        <[u8]>::len(&self.data) as u64
    }

    fn reader_from(&self, offset: u64) -> std::io::Result<Box<dyn Read + Send>> {
        let total = self.len();
        let report = self.report.clone();
        let mut cursor = std::io::Cursor::new(self.data.clone());
        cursor.set_position(offset.min(total));
        let mut meter = Meter::new(total, move |done, total| report(done, total));
        meter.at(offset.min(total));
        Ok(Box::new(Reading { cursor, meter }))
    }
}

struct Reading<F> {
    cursor: std::io::Cursor<std::sync::Arc<[u8]>>,
    meter: Meter<F>,
}

impl<F: Fn(u64, u64)> Read for Reading<F> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let read = self.cursor.read(buf)?;
        self.meter.at(self.cursor.position());
        Ok(read)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use whatsapp_rust::wacore::upload::UploadSource;

    use super::*;

    type Seen = Arc<Mutex<Vec<(u64, u64)>>>;

    fn recorder() -> (Seen, impl Fn(u64, u64) + Send + Sync) {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let kept = seen.clone();
        (seen, move |done, total| {
            kept.lock().unwrap().push((done, total))
        })
    }

    #[test]
    fn a_download_reports_each_step_and_the_end() {
        let (seen, report) = recorder();
        let total = STEP * 2 + 10;
        let mut sink = Counting::new(std::io::Cursor::new(Vec::new()), total, report);
        for _ in 0..(total / 1024) {
            sink.write_all(&[0; 1024]).unwrap();
        }
        sink.write_all(&[0; 10]).unwrap();
        let seen = seen.lock().unwrap().clone();
        assert_eq!(seen.first(), Some(&(1024, total)));
        assert_eq!(seen.last(), Some(&(total, total)));
        assert!(seen.len() <= 4, "{seen:?}");
        assert!(seen.windows(2).all(|pair| pair[0].0 < pair[1].0));
    }

    #[test]
    fn an_upload_reports_what_was_read_from_where_it_resumed() {
        let (seen, report) = recorder();
        let source = Sending::new(vec![7; (STEP * 2) as usize], Arc::new(report));
        assert_eq!(source.len(), STEP * 2);
        let mut all = Vec::new();
        source
            .reader_from(STEP)
            .unwrap()
            .read_to_end(&mut all)
            .unwrap();
        assert_eq!(all.len() as u64, STEP);
        let seen = seen.lock().unwrap().clone();
        assert_eq!(seen.first(), Some(&(STEP, STEP * 2)));
        assert_eq!(seen.last(), Some(&(STEP * 2, STEP * 2)));
    }
}
