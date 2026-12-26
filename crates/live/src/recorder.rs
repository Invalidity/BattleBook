//! A recording session: reads your own traffic on every adapter, keeps the
//! game messages in a [`Session`] that grows as they arrive, and saves a
//! cleaned log when it stops. Read-only, like the rest of this crate.

use crate::capture::{Capture, Event};
use crate::clean::clean;
use crate::report;
use crate::session::Session;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

/// A running recording.
pub struct Recorder {
    stop: Arc<AtomicBool>,
    readers: Vec<JoinHandle<()>>,
    analyzer: JoinHandle<()>,
    session: Arc<Mutex<Session>>,
    problems: Arc<Mutex<Vec<String>>>,
    adapters: usize,
}

/// The files [`save`] wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    /// The cleaned log, in the format [`crate::fight::read_probe_log`] reads.
    pub log: PathBuf,
    /// Commands the parser didn't read, with scrubbed examples.
    pub unread: PathBuf,
}

impl Recorder {
    /// Starts reading every adapter that has an address.
    pub fn start(capture: &Capture) -> Result<Self, String> {
        let adapters = capture.adapters()?;
        if adapters.is_empty() {
            return Err("No network adapters with an address were found.".into());
        }
        let local: HashSet<_> = adapters
            .iter()
            .flat_map(|a| a.addresses.iter().copied())
            .collect();
        let session = Arc::new(Mutex::new(Session::new(now(), local)));
        let problems = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let readers = capture.start(&adapters, tx, stop.clone());
        let analyzer = {
            let session = session.clone();
            let problems = problems.clone();
            std::thread::spawn(move || {
                for event in rx {
                    match event {
                        Event::Frame(f) => {
                            if let Ok(mut s) = session.lock() {
                                s.add_frame(f.at, f.linktype, &f.bytes);
                            }
                        }
                        Event::Problem(p) => {
                            if let Ok(mut list) = problems.lock() {
                                list.push(p);
                            }
                        }
                    }
                }
            })
        };
        Ok(Self {
            stop,
            readers,
            analyzer,
            session,
            problems,
            adapters: adapters.len(),
        })
    }

    /// The session as it fills, for a live feed to read from.
    pub fn session(&self) -> Arc<Mutex<Session>> {
        self.session.clone()
    }

    /// Marks this moment in the log, and returns the mark's number.
    pub fn mark(&self) -> Option<u32> {
        self.session.lock().ok().map(|mut s| s.mark(now()))
    }

    /// Problems the capture reported, such as an adapter that stopped.
    pub fn problems(&self) -> Vec<String> {
        self.problems.lock().map(|p| p.clone()).unwrap_or_default()
    }

    /// A few lines on what has been read so far.
    pub fn status(&self) -> Vec<String> {
        let Ok(s) = self.session.lock() else {
            return Vec::new();
        };
        let mut lines = vec![
            format!(
                "Reading {} adapter{} for {:.0}s. Packets: {}. Game messages: {}. Marks: {}.",
                self.adapters,
                if self.adapters == 1 { "" } else { "s" },
                now() - s.started(),
                s.packets,
                s.messages.len(),
                s.marks.len()
            ),
            s.verdict().describe(),
        ];
        for c in s.connections().into_iter().take(4) {
            lines.push(format!(
                "server port {}: {} packets, {:.0}% readable{}{}",
                c.server_port,
                c.packets,
                c.readable_share() * 100.0,
                if c.game { ", game" } else { "" },
                c.host().map(|h| format!(", {h}")).unwrap_or_default()
            ));
        }
        lines
    }

    /// Stops reading and waits for the threads, then hands back the session.
    pub fn stop(self) -> Arc<Mutex<Session>> {
        self.stop.store(true, Ordering::Relaxed);
        for reader in self.readers {
            let _ = reader.join();
        }
        let _ = self.analyzer.join();
        self.session
    }
}

/// Saves the cleaned log and the unread-commands log in `dir`, named after
/// the session's start time.
pub fn save(session: &Session, names: &[String], dir: &Path) -> Result<Saved, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Couldn't make {}: {e}", dir.display()))?;
    let stem = format!("battlebook-session-{}", session.started() as u64);
    let saved = Saved {
        log: dir.join(format!("{stem}.txt")),
        unread: dir.join(format!("{stem}-unread.txt")),
    };
    let cleaned = clean(&session.messages, names);
    let saved_at = utc_label(now());
    write(&saved.log, &report::render(session, &cleaned, &saved_at))?;
    write(&saved.unread, &report::render_unread(&cleaned, &saved_at))?;
    Ok(saved)
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|e| format!("Couldn't save {}: {e}", path.display()))
}

/// Names typed as one line, split on commas, semicolons or new lines.
pub fn split_names(text: &str) -> Vec<String> {
    text.split([',', ';', '\n'])
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Wall-clock time in seconds.
pub fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

/// Formats epoch seconds as "2026-12-14 06:30:05 UTC".
pub fn utc_label(epoch: f64) -> String {
    let secs = epoch as i64;
    let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil-from-days, after Howard Hinnant's date algorithms.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02} UTC",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

#[cfg(test)]
mod tests {
    use super::{split_names, utc_label};

    #[test]
    fn utc_labels_read_as_dates() {
        assert_eq!(utc_label(0.0), "1970-01-01 00:00:00 UTC");
        assert_eq!(utc_label(1_796_272_205.0), "2026-12-03 04:30:05 UTC");
    }

    #[test]
    fn names_split_on_commas() {
        assert_eq!(
            split_names(" TestHero, Test-Ally ,,"),
            vec!["TestHero", "Test-Ally"]
        );
    }
}
