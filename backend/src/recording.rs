//! Saves raw packets to a file and reads them back, so we can work on the
//! dashboard without the PS5 turned on.
//!
//! Two file formats, told apart by their first line:
//!
//! **v1, while recording.** A short header line, then for each packet:
//!   8 bytes time (seconds since start, f64) + 2 bytes length + the packet.
//! All numbers are little-endian. Packets are stored still encrypted,
//! exactly as the PS5 sent them. Files made by the old Python version
//! use the same format, so they still work. Each packet goes straight to
//! disk, so nothing is lost if the app closes suddenly.
//!
//! **v2, compressed.** Once a recording is finished the app packs it about
//! 3 times smaller, without losing a single bit (see `compress`). Reading a v2
//! file gives back exactly the bytes the PS5 sent, so a replay is identical.

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use flate2::Compression;

use crate::gt7::{self, PacketType};
use crate::salsa20::salsa20_xor;

pub const HEADER: &[u8] = b"MANZANITOS-GT7-REC v1\n";
pub const HEADER_V2: &[u8] = b"MANZANITOS-GT7-REC v2\n";

/// Packets per compressed block: 600 is 10 seconds of driving.
const BLOCK: usize = 600;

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

/// Reads every (seconds, raw packet) of a recording, v1 or v2.
/// A half-written packet at the very end (app closed mid-write) is skipped.
pub fn read_packets(path: &Path) -> io::Result<Vec<(f64, Vec<u8>)>> {
    let bytes = std::fs::read(path)?;
    if bytes.starts_with(HEADER_V2) {
        return unpack(&bytes[HEADER_V2.len()..]);
    }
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

/// Which format a file is in: Some(1), Some(2), or None if it is not a recording.
pub fn version(path: &Path) -> Option<u8> {
    let mut head = [0u8; 22];
    File::open(path).ok()?.read_exact(&mut head).ok()?;
    if head == HEADER {
        Some(1)
    } else if head == HEADER_V2 {
        Some(2)
    } else {
        None
    }
}

// ---------- compression (v2) ----------
//
// Why it is not just "zip the file": the PS5 encrypts every packet, and
// encrypted bytes look random, so a zip saves almost nothing. So we:
//   1. decrypt each packet (the key is public, it is in gt7.rs),
//   2. line up 600 packets and store byte 1 of every packet, then byte 2,
//      and so on. Telemetry changes slowly, so those rows repeat a lot,
//   3. compress that with Deflate (the same method as .zip files).
// To read it back we undo the steps and encrypt each packet again with the
// same key and number, which gives back the exact original bytes.
//
// A block in the file: 4 bytes length, then the Deflate data of:
//   kind (1 byte): 1 = decrypted packets, 0 = packets that did not decrypt
//   count (u32), packet length (u16), packet type letter (1 byte),
//   then count times: seconds (f64), then count times: nonce number (u32),
//   then the packets turned "sideways" (all byte 0s, all byte 1s, ...).
// Kind 0 blocks hold count times: seconds (f64), length (u16), raw bytes.

fn nonce(ptype: PacketType, iv1: u32) -> [u8; 8] {
    let mut n = [0u8; 8];
    n[..4].copy_from_slice(&(iv1 ^ ptype.xor()).to_le_bytes());
    n[4..].copy_from_slice(&iv1.to_le_bytes());
    n
}

/// Packs a list of packets into the v2 format (header included).
pub fn pack(packets: &[(f64, Vec<u8>)]) -> io::Result<Vec<u8>> {
    let mut out = HEADER_V2.to_vec();
    // Group packets that decrypt to the same type and size, in order
    let mut i = 0;
    while i < packets.len() {
        let first = gt7::decrypt(&packets[i].1);
        let mut block = Vec::new();
        match first {
            Some((ptype, _)) => {
                let len = packets[i].1.len();
                let mut plains = Vec::new();
                let mut rest = Vec::new();
                while i < packets.len() && plains.len() < BLOCK {
                    let (sec, data) = &packets[i];
                    match gt7::decrypt(data) {
                        Some((t, plain)) if t == ptype && data.len() == len => {
                            rest.extend_from_slice(&sec.to_le_bytes());
                            plains.push((
                                u32::from_le_bytes(data[0x40..0x44].try_into().unwrap()),
                                plain,
                            ));
                            i += 1;
                        }
                        _ => break,
                    }
                }
                block.push(1u8);
                block.extend_from_slice(&(plains.len() as u32).to_le_bytes());
                block.extend_from_slice(&(len as u16).to_le_bytes());
                block.push(ptype.letter().as_bytes()[0]);
                block.extend_from_slice(&rest);
                for (iv1, _) in &plains {
                    block.extend_from_slice(&iv1.to_le_bytes());
                }
                for col in 0..len {
                    block.extend(plains.iter().map(|(_, p)| p[col]));
                }
            }
            None => {
                let start = i;
                while i < packets.len()
                    && i - start < BLOCK
                    && gt7::decrypt(&packets[i].1).is_none()
                {
                    i += 1;
                }
                block.push(0u8);
                block.extend_from_slice(&((i - start) as u32).to_le_bytes());
                for (sec, data) in &packets[start..i] {
                    block.extend_from_slice(&sec.to_le_bytes());
                    block.extend_from_slice(&(data.len() as u16).to_le_bytes());
                    block.extend_from_slice(data);
                }
            }
        }
        let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
        enc.write_all(&block)?;
        let packed = enc.finish()?;
        out.extend_from_slice(&(packed.len() as u32).to_le_bytes());
        out.extend_from_slice(&packed);
    }
    Ok(out)
}

fn bad(msg: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("Damaged recording: {msg}"),
    )
}

/// Reads the blocks after the v2 header back into the original packets.
fn unpack(mut bytes: &[u8]) -> io::Result<Vec<(f64, Vec<u8>)>> {
    let mut out = Vec::new();
    while bytes.len() >= 4 {
        let size = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
        let Some(packed) = bytes.get(4..4 + size) else {
            break; // cut off at the end: keep what we have
        };
        bytes = &bytes[4 + size..];
        let mut block = Vec::new();
        DeflateDecoder::new(packed).read_to_end(&mut block)?;
        let mut r = Reader(&block);
        let kind = r.take(1)?[0];
        let count = r.u32()? as usize;
        if kind == 0 {
            for _ in 0..count {
                let sec = r.f64()?;
                let len = r.u16()? as usize;
                out.push((sec, r.take(len)?.to_vec()));
            }
            continue;
        }
        let len = r.u16()? as usize;
        let letter = r.take(1)?[0] as char;
        let ptype =
            PacketType::from_letter(&letter.to_string()).ok_or_else(|| bad("packet type"))?;
        let secs: Vec<f64> = (0..count).map(|_| r.f64()).collect::<io::Result<_>>()?;
        let ivs: Vec<u32> = (0..count).map(|_| r.u32()).collect::<io::Result<_>>()?;
        let sideways = r.take(count * len)?;
        for k in 0..count {
            let plain: Vec<u8> = (0..len).map(|col| sideways[col * count + k]).collect();
            out.push((
                secs[k],
                salsa20_xor(gt7::KEY, &nonce(ptype, ivs[k]), &plain),
            ));
        }
    }
    Ok(out)
}

/// Reads numbers one after another from a byte list.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> io::Result<&'a [u8]> {
        if self.0.len() < n {
            return Err(bad("too short"));
        }
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        Ok(head)
    }
    fn u16(&mut self) -> io::Result<u16> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> io::Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn f64(&mut self) -> io::Result<f64> {
        Ok(f64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
}

/// Saves a list of packets as a compressed (v2) file.
pub fn save_packed(path: &Path, packets: &[(f64, Vec<u8>)]) -> io::Result<()> {
    let tmp = path.with_extension("bin.tmp");
    std::fs::write(&tmp, pack(packets)?)?;
    std::fs::rename(&tmp, path)
}

/// Compresses a finished v1 recording in place. Safe: the new file is written
/// next to it, read back and compared packet by packet, and only then does it
/// replace the original. The file keeps its date, so cleanup by age still works.
/// Returns the bytes saved.
pub fn compress_file(path: &Path) -> io::Result<u64> {
    let before = std::fs::metadata(path)?;
    let packets = read_packets(path)?;
    let packed = pack(&packets)?;
    if unpack(&packed[HEADER_V2.len()..])? != packets {
        return Err(io::Error::other(
            "compressed copy did not match, original kept",
        ));
    }
    let tmp = path.with_extension("bin.tmp");
    std::fs::write(&tmp, &packed)?;
    if let Ok(modified) = before.modified() {
        File::options()
            .write(true)
            .open(&tmp)?
            .set_modified(modified)?;
    }
    std::fs::rename(&tmp, path)?;
    Ok(before.len().saturating_sub(packed.len() as u64))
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

    /// The sample recording, packed and unpacked, gives back every byte.
    #[test]
    fn compression_is_lossless() {
        let sample =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/recordings/sample-laps.bin");
        let packets = read_packets(&sample).unwrap();
        // Add packets that do not decrypt, to test the "raw" blocks too
        let mut mixed = packets[..1000].to_vec();
        mixed.insert(500, (8.0, b"not a GT7 packet".to_vec()));
        mixed.push((99.0, vec![]));
        for list in [&packets, &mixed] {
            let packed = pack(list).unwrap();
            assert_eq!(&unpack(&packed[HEADER_V2.len()..]).unwrap(), list);
        }
        let packed = pack(&packets).unwrap();
        let original = std::fs::metadata(&sample).unwrap().len() as usize;
        assert!(
            packed.len() * 5 / 2 < original,
            "{} vs {original}",
            packed.len()
        );
    }

    #[test]
    fn compress_file_keeps_date() {
        let path = std::env::temp_dir().join(format!("manzanitos-pack-{}.bin", std::process::id()));
        let sample =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/recordings/sample-laps.bin");
        let packets = read_packets(&sample).unwrap()[..2000].to_vec();
        let mut r = Recorder::create(&path).unwrap();
        for (s, d) in &packets {
            r.add(*s, d).unwrap();
        }
        drop(r);
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(86_400 * 3);
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(old)
            .unwrap();
        assert_eq!(version(&path), Some(1));
        assert!(compress_file(&path).unwrap() > 0);
        assert_eq!(version(&path), Some(2));
        assert_eq!(read_packets(&path).unwrap(), packets);
        let when = std::fs::metadata(&path).unwrap().modified().unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!(when, old);
    }
}
