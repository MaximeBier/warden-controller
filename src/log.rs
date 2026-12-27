//! What Warden writes about itself: the main events on the standard output,
//! and everything needed to understand a bug in a file of limited size.
//!
//! A thread of its own does the writing, so a slow disk never delays the game.

use crate::config::Log;
use anyhow::{Context, Result};
use std::{
    fs::File,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::{Receiver, SyncSender, sync_channel},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};
use tracing_subscriber::{EnvFilter, Layer, Registry, fmt, layer::SubscriberExt, reload, util::SubscriberInitExt};

/// Lines waiting for the disk. Above that they are dropped, and counted.
const WAITING: usize = 20_000;

/// Longer than this deserves a warning.
pub const SLOW_STEP: Duration = Duration::from_millis(50);
pub const SLOW_READ: Duration = Duration::from_millis(20);
pub const SLOW_SAVE: Duration = Duration::from_millis(500);
pub const SLOW_CALL: Duration = Duration::from_millis(500);
pub const SLOW_SERVICE: Duration = Duration::from_secs(5);

enum Line {
    Screen(Vec<u8>),
    File(Vec<u8>),
    End,
}

/// Writes one line by handing it to the thread.
#[derive(Clone)]
struct Output {
    lines: SyncSender<Line>,
    dropped: Arc<AtomicU64>,
    file: bool,
}

impl Write for Output {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let line = if self.file { Line::File(bytes.to_vec()) } else { Line::Screen(bytes.to_vec()) };
        if self.lines.try_send(line).is_err() {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Keeps the log running. Dropping it writes the last lines.
pub struct Logger {
    lines: SyncSender<Line>,
    thread: Option<JoinHandle<()>>,
    level: reload::Handle<EnvFilter, Registry>,
}

impl Logger {
    pub fn start(config: &Log, database: &Path) -> Result<Self> {
        let folder = config.folder.clone().unwrap_or_else(|| database.with_file_name("logs"));
        let file = Rotating::open(folder, config.max_mb.max(1) * 1024 * 1024, config.files.max(1));
        let (lines, queue) = sync_channel(WAITING);
        let dropped = Arc::new(AtomicU64::new(0));
        let output = |file| Output { lines: lines.clone(), dropped: dropped.clone(), file };
        let (screen, all) = (output(false), output(true));

        let (level, handle) = reload::Layer::new(filter(&config.level)?);
        let events = EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into());
        tracing_subscriber::registry()
            .with(fmt::layer().with_ansi(false).with_writer(move || all.clone()).with_filter(level))
            .with(
                fmt::layer()
                    .with_ansi(false)
                    .with_target(false)
                    .with_writer(move || screen.clone())
                    .with_filter(events),
            )
            .init();
        let failed = file.as_ref().err().map(|e| format!("{e:#}"));
        let file = file.ok();
        let thread =
            std::thread::Builder::new().name("log".into()).spawn(move || write_lines(queue, file, &dropped))?;
        if let Some(e) = failed {
            tracing::warn!("no log file: {e}");
        }
        Ok(Self { lines, thread: Some(thread), level: handle })
    }

    /// Changes what goes to the file, at once.
    pub fn set_level(&self, level: &str) -> Result<()> {
        self.level.reload(filter(level)?)?;
        tracing::info!("log level: {level}");
        Ok(())
    }
}

impl Drop for Logger {
    fn drop(&mut self) {
        let _ = self.lines.send(Line::End);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The level is for Warden. The libraries only tell their problems.
fn filter(level: &str) -> Result<EnvFilter> {
    let level: tracing::Level = level.parse().ok().with_context(|| format!("unknown log level {level:?}"))?;
    Ok(EnvFilter::new(format!("warn,warden={level}")))
}

fn write_lines(queue: Receiver<Line>, mut file: Option<Rotating>, dropped: &AtomicU64) {
    while let Ok(line) = queue.recv() {
        let lost = dropped.swap(0, Ordering::Relaxed);
        if lost > 0
            && let Some(file) = &mut file
        {
            let _ = file.write(format!("({lost} lines lost, the disk was too slow)\n").as_bytes());
        }
        let _ = match line {
            Line::Screen(bytes) => io::stdout().write_all(&bytes),
            Line::File(bytes) => file.as_mut().map_or(Ok(()), |f| f.write(&bytes)),
            Line::End => break,
        };
    }
}

/// `warden.log`, then `warden.1.log` and so on, the oldest last.
struct Rotating {
    folder: PathBuf,
    file: File,
    size: u64,
    max: u64,
    files: usize,
}

impl Rotating {
    fn open(folder: PathBuf, max: u64, files: usize) -> Result<Self> {
        std::fs::create_dir_all(&folder).with_context(|| format!("cannot create {}", folder.display()))?;
        let path = folder.join("warden.log");
        let file = File::options()
            .create(true)
            .append(true)
            .open(&path)
            .with_context(|| format!("cannot write {}", path.display()))?;
        let size = file.metadata()?.len();
        Ok(Self { folder, file, size, max, files })
    }

    fn path(&self, n: usize) -> PathBuf {
        self.folder.join(if n == 0 { "warden.log".to_owned() } else { format!("warden.{n}.log") })
    }

    fn write(&mut self, line: &[u8]) -> io::Result<()> {
        if self.size > 0 && self.size + line.len() as u64 > self.max {
            // The last rename replaces the oldest file.
            for n in (1..self.files).rev() {
                let _ = std::fs::rename(self.path(n - 1), self.path(n));
            }
            self.file = File::create(self.path(0))?;
            self.size = 0;
        }
        self.file.write_all(line)?;
        self.size += line.len() as u64;
        Ok(())
    }
}

/// Notes how long some work took, as a warning when it was long.
pub fn took(what: &str, since: Instant, slow: Duration) {
    let time = since.elapsed();
    if time >= slow {
        tracing::warn!("slow: {what} took {} ms", time.as_millis());
    } else {
        tracing::debug!("{what} took {:.1} ms", time.as_secs_f64() * 1000.0);
    }
}

/// The same for a request to a web service.
pub async fn timed<T>(what: String, work: impl Future<Output = T>) -> T {
    let start = Instant::now();
    let result = work.await;
    took(&what, start, SLOW_SERVICE);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_stay_small() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("logs");
        let mut log = Rotating::open(folder.clone(), 10, 3).unwrap();
        for i in 0..9 {
            log.write(format!("line{i}\n").as_bytes()).unwrap();
        }
        let read = |name: &str| std::fs::read_to_string(folder.join(name)).unwrap();
        assert_eq!((read("warden.log"), read("warden.1.log"), read("warden.2.log")).0, "line8\n");
        assert_eq!(read("warden.2.log"), "line6\n");
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 3);
        // Goes on in the same file after a restart.
        drop(log);
        Rotating::open(folder.clone(), 100, 3).unwrap().write(b"next\n").unwrap();
        assert_eq!(read("warden.log"), "line8\nnext\n");
    }

    #[test]
    fn levels_are_checked() {
        assert!(filter("debug").is_ok());
        assert!(filter("loud").is_err());
    }
}
