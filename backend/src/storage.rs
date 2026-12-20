//! Looks after the recordings folder so it never fills the disk:
//! compresses finished recordings and deletes old ones by the driver's rule.
//!
//! It only ever touches files that are Manzanitos recordings (the first line
//! of the file says so) inside the recordings folder and its best-laps
//! folder. Anything else in there, like a file you copied in, is left alone.
//! The recording being written right now is never touched.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::Serialize;

use crate::recording::{compress_file, version};
use crate::settings::{Cleanup, Settings};

pub const BEST_DIR: &str = "best-laps";
const GB: u64 = 1_000_000_000;

#[derive(Clone, Debug)]
pub struct FileInfo {
    pub path: PathBuf,
    pub bytes: u64,
    pub modified: SystemTime,
    /// A best lap (in the best-laps folder)
    pub best: bool,
    pub compressed: bool,
}

/// Every recording in `dir` and `dir/best-laps`, newest first.
pub fn list(dir: &Path) -> Vec<FileInfo> {
    let mut out = Vec::new();
    for (folder, best) in [(dir.to_path_buf(), false), (dir.join(BEST_DIR), true)] {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for e in entries.flatten() {
            let path = e.path();
            if path.extension().is_none_or(|x| x != "bin") {
                continue;
            }
            let Some(v) = version(&path) else { continue };
            let Ok(meta) = e.metadata() else { continue };
            if !meta.is_file() {
                continue;
            }
            out.push(FileInfo {
                path,
                bytes: meta.len(),
                modified: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                best,
                compressed: v == 2,
            });
        }
    }
    out.sort_by_key(|f| std::cmp::Reverse(f.modified));
    out
}

/// Which files the cleanup rule would delete. `files` must be newest first.
/// `current` is the recording being written now: never deleted.
pub fn to_delete<'a>(
    files: &'a [FileInfo],
    s: &Settings,
    now: SystemTime,
    current: Option<&Path>,
) -> Vec<&'a FileInfo> {
    let candidates = files
        .iter()
        .filter(|f| !(f.best && s.keep_best) && Some(f.path.as_path()) != current);
    match s.cleanup {
        Cleanup::Never => vec![],
        Cleanup::Days => {
            let max_age = Duration::from_secs(u64::from(s.days) * 86_400);
            candidates
                .filter(|f| now.duration_since(f.modified).unwrap_or_default() > max_age)
                .collect()
        }
        Cleanup::Size => {
            // Keep the newest files while they fit, delete the rest.
            // Kept best laps and the recording now count too, since they use the disk.
            let limit = u64::from(s.gb) * GB;
            let mut used: u64 = files
                .iter()
                .filter(|f| (f.best && s.keep_best) || Some(f.path.as_path()) == current)
                .map(|f| f.bytes)
                .sum();
            let mut out = vec![];
            for f in candidates {
                if used + f.bytes > limit {
                    out.push(f);
                } else {
                    used += f.bytes;
                }
            }
            out
        }
    }
}

/// What one round of housekeeping did, shown in Settings.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Report {
    pub compressed: u32,
    pub saved_bytes: u64,
    pub deleted: u32,
    pub freed_bytes: u64,
    pub errors: Vec<String>,
}

/// Deletes what the rule says, then compresses the finished recordings left.
pub fn housekeep(dir: &Path, s: &Settings, current: Option<&Path>) -> Report {
    let mut r = Report::default();
    let files = list(dir);
    for f in to_delete(&files, s, SystemTime::now(), current) {
        match std::fs::remove_file(&f.path) {
            Ok(()) => {
                r.deleted += 1;
                r.freed_bytes += f.bytes;
            }
            Err(e) => r.errors.push(format!("{}: {e}", name(&f.path))),
        }
    }
    for f in list(dir) {
        if f.compressed || Some(f.path.as_path()) == current {
            continue;
        }
        match compress_file(&f.path) {
            Ok(saved) => {
                r.compressed += 1;
                r.saved_bytes += saved;
            }
            Err(e) => r.errors.push(format!("{}: {e}", name(&f.path))),
        }
    }
    r
}

fn name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default()
}

/// Totals for the Settings screen.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Summary {
    pub folder: String,
    pub count: usize,
    pub bytes: u64,
    pub best_count: usize,
    pub best_bytes: u64,
}

pub fn summary(dir: &Path) -> Summary {
    let mut s = Summary {
        folder: std::path::absolute(dir)
            .unwrap_or_else(|_| dir.to_path_buf())
            .display()
            .to_string(),
        ..Default::default()
    };
    for f in list(dir) {
        if f.best {
            s.best_count += 1;
            s.best_bytes += f.bytes;
        } else {
            s.count += 1;
            s.bytes += f.bytes;
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recording::Recorder;

    fn file(name: &str, mb: u64, days_old: u64, best: bool) -> FileInfo {
        FileInfo {
            path: PathBuf::from(name),
            bytes: mb * 1_000_000,
            modified: SystemTime::UNIX_EPOCH
                + Duration::from_secs(1_000 * 86_400 - days_old * 86_400),
            best,
            compressed: true,
        }
    }

    fn names(v: Vec<&FileInfo>) -> Vec<String> {
        v.iter().map(|f| f.path.display().to_string()).collect()
    }

    #[test]
    fn rules() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000 * 86_400);
        // newest first
        let files = vec![
            file("now", 600, 0, false),
            file("new", 300, 2, false),
            file("best", 5, 40, true),
            file("mid", 300, 20, false),
            file("old", 300, 45, false),
        ];
        let mut s = Settings::default(); // 30 days, keep best laps
        assert_eq!(
            names(to_delete(&files, &s, now, Some(Path::new("now")))),
            ["old"]
        );
        s.keep_best = false;
        assert_eq!(names(to_delete(&files, &s, now, None)), ["best", "old"]);
        s.days = 7;
        assert_eq!(
            names(to_delete(&files, &s, now, None)),
            ["best", "mid", "old"]
        );
        // 1 GB: "now" (600) + "new" (300) fit, the rest do not
        s.cleanup = Cleanup::Size;
        s.gb = 1;
        s.keep_best = true;
        assert_eq!(
            names(to_delete(&files, &s, now, Some(Path::new("now")))),
            ["mid", "old"]
        );
        s.cleanup = Cleanup::Never;
        assert!(to_delete(&files, &s, now, None).is_empty());
    }

    #[test]
    fn housekeeping_on_disk() {
        let dir = std::env::temp_dir().join(format!("manzanitos-storage-{}", std::process::id()));
        std::fs::create_dir_all(dir.join(BEST_DIR)).unwrap();
        let sample =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/recordings/sample-laps.bin");
        let packets = crate::recording::read_packets(&sample).unwrap();
        let make = |p: PathBuf, days: u64| {
            let mut r = Recorder::create(&p).unwrap();
            for (s, d) in &packets[..300] {
                r.add(*s, d).unwrap();
            }
            drop(r);
            let t = SystemTime::now() - Duration::from_secs(days * 86_400);
            std::fs::File::options()
                .write(true)
                .open(&p)
                .unwrap()
                .set_modified(t)
                .unwrap();
        };
        make(dir.join("gt7-old.bin"), 40);
        make(dir.join("gt7-new.bin"), 1);
        make(dir.join("gt7-now.bin"), 50); // being recorded: never touched
        make(dir.join(BEST_DIR).join("gt7-best.bin"), 60);
        std::fs::write(dir.join("notes.bin"), b"my own file").unwrap();

        let r = housekeep(&dir, &Settings::default(), Some(&dir.join("gt7-now.bin")));
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        assert_eq!((r.compressed, r.deleted), (2, 1)); // new + best compressed, old deleted
        assert!(!dir.join("gt7-old.bin").exists());
        assert_eq!(version(&dir.join("gt7-new.bin")), Some(2));
        assert_eq!(version(&dir.join("gt7-now.bin")), Some(1));
        assert!(dir.join(BEST_DIR).join("gt7-best.bin").exists());
        assert!(dir.join("notes.bin").exists());
        let sum = summary(&dir);
        assert_eq!((sum.count, sum.best_count), (2, 1));
        std::fs::remove_dir_all(&dir).ok();
    }
}
