//! Serves the dashboard page and streams GT7 data to it.
//!
//! - `Hub` holds the latest state. The data thread writes it, the pages read it.
//! - `run_live` talks to the PS5, `run_replay` plays a recording instead.
//! - `serve` is a tiny web server: the page files, `/track` (the map) and
//!   `/stream`, which sends the state 30 times a second as Server-Sent Events.
//!
//! Phones and tablets on the same Wi-Fi can open the same address, because
//! the server listens on the whole network, not only on this computer.

use std::collections::VecDeque;
use std::io::{self, BufRead, BufReader, Write};
use std::net::{IpAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::gt7::{self, PacketType};
use crate::net;
use crate::recording::{read_packets, Recorder};
use crate::session::Session;

const SEND_EVERY: Duration = Duration::from_millis(33); // about 30 updates a second, plenty for the eye

/// The page files, built into the program (see build.rs).
mod embedded {
    include!(concat!(env!("OUT_DIR"), "/dashboard_files.rs"));
}

/// Connection info for the header of the page.
#[derive(Clone, Serialize)]
pub struct Status {
    pub source: &'static str,
    pub connected: bool,
    pub rate: usize,
    pub message: String,
}

struct Inner {
    session: Session,
    state_json: Option<Arc<String>>, // turned into text once, sent to every page
    seq: u64,
    packet_times: VecDeque<Instant>,
    last_packet: Option<Instant>,
    message: String,
    recorder: Option<Recorder>,
}

/// Holds the latest state. Shared between threads, so it sits behind a lock
/// (a `Mutex`): only one thread at a time can read or change it.
pub struct Hub {
    source: &'static str,
    inner: Mutex<Inner>,
}

impl Hub {
    pub fn new(source: &'static str) -> Arc<Hub> {
        Arc::new(Hub {
            source,
            inner: Mutex::new(Inner {
                session: Session::new(),
                state_json: None,
                seq: 0,
                packet_times: VecDeque::new(),
                last_packet: None,
                message: "Starting ...".into(),
                recorder: None,
            }),
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        // If a thread crashed while holding the lock, keep going with the data as it is
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn set_message(&self, msg: impl Into<String>) {
        self.lock().message = msg.into();
    }

    /// Feeds one raw packet from the PS5 or a recording.
    pub fn packet(&self, data: &[u8]) {
        let Some((ptype, plain)) = gt7::decrypt(data) else {
            return;
        };
        let t = gt7::parse(&plain);
        let mut s = self.lock();
        let state = s.session.update(&t, ptype);
        s.state_json = serde_json::to_string(&state).ok().map(Arc::new);
        let now = Instant::now();
        s.packet_times.retain(|p| now - *p < Duration::from_secs(1));
        s.packet_times.push_back(now);
        s.last_packet = Some(now);
        s.seq += 1;
    }

    fn snapshot(&self) -> (u64, Option<Arc<String>>, Status) {
        let s = self.lock();
        let connected = s
            .last_packet
            .is_some_and(|t| t.elapsed() < Duration::from_secs(2));
        let status = Status {
            source: self.source,
            connected,
            rate: if connected { s.packet_times.len() } else { 0 },
            message: s.message.clone(),
        };
        (s.seq, s.state_json.clone(), status)
    }

    fn track_json(&self) -> String {
        serde_json::to_string(&self.lock().session.track()).unwrap_or_default()
    }

    /// Where the recording is saved and how many packets it has, if any.
    pub fn recording(&self) -> Option<(PathBuf, u64)> {
        self.lock()
            .recorder
            .as_ref()
            .map(|r| (r.path.clone(), r.count))
    }
}

/// Reads the PS5 forever. Run it on its own thread.
/// `record_dir`: where to save the recording, or None to not record.
pub fn run_live(
    hub: Arc<Hub>,
    ps5: Option<IpAddr>,
    ptype: PacketType,
    record_dir: Option<PathBuf>,
) {
    let sock = loop {
        match net::open_socket() {
            Ok(s) => break s,
            Err(e) => {
                eprintln!("{e}");
                hub.set_message(e.to_string());
                thread::sleep(Duration::from_secs(3));
            }
        }
    };
    let ps5 = match ps5 {
        Some(ip) => ip,
        None => loop {
            hub.set_message("Looking for the PS5 ...");
            let found = net::find_ps5(&sock, ptype, 5.0)
                .or_else(|| net::find_ps5(&sock, PacketType::A, 5.0));
            if let Some(ip) = found {
                break ip;
            }
            hub.set_message("No answer from GT7. Is the PS5 on with GT7 open?");
            thread::sleep(Duration::from_secs(2));
        },
    };
    hub.set_message(format!("PS5 at {ps5}"));
    println!("Connected to PS5 at {ps5}");
    if let Some(dir) = record_dir {
        let path = dir.join(recording_name());
        match std::fs::create_dir_all(&dir).and_then(|_| Recorder::create(&path)) {
            Ok(r) => {
                println!("Recording to {}", path.display());
                hub.lock().recorder = Some(r);
            }
            Err(e) => eprintln!("Cannot record to {}: {e}", path.display()),
        }
    }
    let start = Instant::now();
    let mut last_heartbeat: Option<Instant> = None;
    let mut buf = [0u8; 4096];
    loop {
        if last_heartbeat.is_none_or(|t| t.elapsed() >= net::HEARTBEAT_EVERY) {
            net::heartbeat(&sock, ps5, ptype);
            last_heartbeat = Some(Instant::now());
        }
        let Some((n, ip)) = net::receive(&sock, &mut buf) else {
            continue;
        };
        if ip != ps5 {
            continue;
        }
        if let Some(r) = hub.lock().recorder.as_mut() {
            let _ = r.add(start.elapsed().as_secs_f64(), &buf[..n]);
        }
        hub.packet(&buf[..n]);
    }
}

/// File name for a new recording, like gt7-20261219-210000.bin (local time).
pub fn recording_name() -> String {
    format!("gt7-{}.bin", local_timestamp())
}

/// Plays a recording in a loop, at its real pace times `speed`.
pub fn run_replay(hub: Arc<Hub>, path: &Path, speed: f64) -> io::Result<()> {
    let packets = read_packets(path)?;
    if packets.is_empty() {
        return Err(io::Error::other(format!(
            "{} has no packets",
            path.display()
        )));
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    hub.set_message(format!("Replay of {name}"));
    loop {
        hub.lock().session.reset();
        let t0 = Instant::now();
        for (seconds, data) in &packets {
            let due = Duration::from_secs_f64((seconds / speed).max(0.0));
            if let Some(wait) = due.checked_sub(t0.elapsed()) {
                thread::sleep(wait);
            }
            hub.packet(data);
        }
    }
}

/// Opens the web server. Tries `port`, then the next few if it is busy.
pub fn bind(port: u16) -> io::Result<TcpListener> {
    let mut last_err = None;
    for p in port..port.saturating_add(10) {
        match TcpListener::bind(("0.0.0.0", p)) {
            Ok(l) => return Ok(l),
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.unwrap())
}

/// Answers web requests forever, each page on its own thread.
pub fn serve(listener: TcpListener, hub: Arc<Hub>) {
    for conn in listener.incoming().flatten() {
        let hub = hub.clone();
        thread::spawn(move || {
            let _ = handle(conn, &hub);
        });
    }
}

fn handle(mut conn: TcpStream, hub: &Hub) -> io::Result<()> {
    conn.set_read_timeout(Some(Duration::from_secs(10)))?;
    // First line looks like "GET /track HTTP/1.1". The header lines after it are skipped.
    let mut reader = BufReader::new(conn.try_clone()?);
    let mut first = String::new();
    reader.read_line(&mut first)?;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line == "\r\n" || line == "\n" {
            break;
        }
    }
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("/").split('?').next().unwrap_or("/");
    if method != "GET" {
        return respond(
            &mut conn,
            "405 Method Not Allowed",
            "text/plain",
            b"Only GET",
        );
    }
    match path {
        "/stream" => stream(conn, hub),
        "/track" => respond(
            &mut conn,
            "200 OK",
            "application/json",
            hub.track_json().as_bytes(),
        ),
        // The About box asks for the version (the same number as the app's)
        "/about" => respond(
            &mut conn,
            "200 OK",
            "application/json",
            format!("{{\"version\":\"{}\"}}", env!("CARGO_PKG_VERSION")).as_bytes(),
        ),
        _ => {
            let name = if path == "/" {
                "index.html"
            } else {
                path.trim_start_matches('/')
            };
            match page_file(name) {
                Some(body) => respond(&mut conn, "200 OK", content_type(name), &body),
                None => respond(&mut conn, "404 Not Found", "text/plain", b"Not found"),
            }
        }
    }
}

/// A page file. Only names from the dashboard folder are served, nothing else on disk.
fn page_file(name: &str) -> Option<Vec<u8>> {
    let (_, bytes) = embedded::FILES.iter().find(|(n, _)| *n == name)?;
    // While developing (debug build), read the file fresh from disk, so a
    // change shows after a page reload without rebuilding.
    if cfg!(debug_assertions) {
        let live = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../dashboard")
            .join(name);
        if let Ok(b) = std::fs::read(live) {
            return Some(b);
        }
    }
    Some(bytes.to_vec())
}

fn content_type(name: &str) -> &'static str {
    match name.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("json") => "application/json",
        _ => "application/octet-stream",
    }
}

fn respond(conn: &mut TcpStream, status: &str, ctype: &str, body: &[u8]) -> io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n",
        body.len()
    );
    conn.write_all(head.as_bytes())?;
    conn.write_all(body)
}

/// Server-Sent Events: one long answer the page reads piece by piece.
fn stream(mut conn: TcpStream, hub: &Hub) -> io::Result<()> {
    conn.set_nodelay(true)?; // send each piece right away
    conn.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n")?;
    let mut last_seq = u64::MAX;
    let mut last_status: Option<Instant> = None;
    loop {
        let (seq, state, status) = hub.snapshot();
        let mut out = String::new();
        if let Some(state) = state.filter(|_| seq != last_seq) {
            out += "data: ";
            out += &state;
            out += "\n\n";
            last_seq = seq;
        }
        if last_status.is_none_or(|t| t.elapsed() > Duration::from_millis(500)) {
            out += "event: status\ndata: ";
            out += &serde_json::to_string(&status).unwrap_or_default();
            out += "\n\n";
            last_status = Some(Instant::now());
        }
        if !out.is_empty() {
            conn.write_all(out.as_bytes())?; // fails when the page is closed, which ends this thread
        }
        thread::sleep(SEND_EVERY);
    }
}

/// Local date and time as YYYYMMDD-HHMMSS.
fn local_timestamp() -> String {
    chrono::Local::now().format("%Y%m%d-%H%M%S").to_string()
}
