//! Saves raw packets to a file and reads them back, so we can work on the
//! dashboard without the PS5 turned on.
//!
//! File format: a short header line, then for each packet:
//!   8 bytes time (seconds since start, f64) + 2 bytes length + the packet.
//! All numbers are little-endian. Packets are stored still encrypted,
//! exactly as the PS5 sent them. Files made by the old Python version
//! use the same format, so they still work.

use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub const HEADER: &[u8] = b"MANZANITOS-GT7-REC v1\n";

pub struct Recorder {
    file: File,
    pub path: PathBuf,
    pub count: u64,
}

impl Recorder {
    pub fn create(path: &Path) -> io::Result<Recorder> {
        let mut file = File::create(path)?;
        file.write_all(HEADER)?;
        Ok(Recorder {
            file,
            path: path.to_path_buf(),
            count: 0,
        })
    }

    /// Writes one packet straight to disk (no buffer). At 60 packets a second
    /// this costs nothing, and it means a recording is never lost, even if the
    /// app is closed suddenly.
    pub fn add(&mut self, seconds: f64, data: &[u8]) -> io::Result<()> {
        let mut rec = Vec::with_capacity(10 + data.len());
        rec.extend_from_slice(&seconds.to_le_bytes());
        rec.extend_from_slice(&(data.len() as u16).to_le_bytes());
        rec.extend_from_slice(data);
        self.file.write_all(&rec)?;
        self.count += 1;
        Ok(())
    }
}

/// Reads every (seconds, raw packet) of a recording.
/// A half-written packet at the very end (app closed mid-write) is skipped.
pub fn read_packets(path: &Path) -> io::Result<Vec<(f64, Vec<u8>)>> {
    let bytes = std::fs::read(path)?;
    if !bytes.starts_with(HEADER) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{} is not a Manzanitos recording", path.display()),
        ));
    }
    let mut out = Vec::new();
    let mut pos = HEADER.len();
    while pos + 10 <= bytes.len() {
        let seconds = f64::from_le_bytes(bytes[pos..pos + 8].try_into().unwrap());
        let len = u16::from_le_bytes([bytes[pos + 8], bytes[pos + 9]]) as usize;
        pos += 10;
        if pos + len > bytes.len() {
            break;
        }
        out.push((seconds, bytes[pos..pos + len].to_vec()));
        pos += len;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_then_read() {
        let path = std::env::temp_dir().join(format!("manzanitos-test-{}.bin", std::process::id()));
        let mut r = Recorder::create(&path).unwrap();
        r.add(0.5, b"hello").unwrap();
        r.add(1.25, b"world!").unwrap();
        drop(r);
        // A cut-off packet at the end is ignored
        std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(&[1, 2, 3])
            .unwrap();
        let got = read_packets(&path).unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!(
            got,
            vec![(0.5, b"hello".to_vec()), (1.25, b"world!".to_vec())]
        );
    }
}
