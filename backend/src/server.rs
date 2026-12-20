//! Serves the dashboard page and streams GT7 data to it.
//!
//! - `Hub` holds the latest state. The data thread writes it, the pages read it.
//! - `run_live` talks to the PS5, `run_replay` plays a recording instead.
//! - `serve` is a tiny web server: the page files, `/track` (the map),
//!   `/settings` (read and change the settings) and `/stream`, which sends
//!   the state 30 times a second as Server-Sent Events.
//! - `run_housekeeping` compresses and cleans up old recordings now and then.
//!
//! Phones and tablets on the same Wi-Fi can open the same address, because
//! the server listens on the whole network, not only on this computer.

use std::collections::VecDeque;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{IpAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{json, Value};

use crate::gt7::{self, PacketType};
use crate::net;
use crate::recording::{read_packets, save_packed, Recorder};
use crate::session::Session;
use crate::settings::{self, Settings, DAY_CHOICES, GB_CHOICES};
use crate::storage::{self, Report, BEST_DIR};

const VERSION: &str = env!("CARGO_PKG_VERSION");
/// How often old recordings are compressed and cleaned up
const HOUSEKEEP_EVERY: Duration = Duration::from_secs(10 * 60);
/// A lap within 1 % of your best counts as a fast lap for tyre learning
const FAST_LAP: f64 = 1.01;
/// Longest lap kept in memory for the best-lap file (20 minutes at 60 Hz)
const MAX_LAP_PACKETS: usize = 20 * 60 * 60;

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
    /// Goes up when the settings change, so every screen reloads them
    pub settings_version: u64,
}

struct Inner {
    session: Session,
    state_json: Option<Arc<String>>, // turned into text once, sent to every page
    seq: u64,
    packet_times: VecDeque<Instant>,
    last_packet: Option<Instant>,
    message: String,
    recorder: Option<Recorder>,
    rec_start: Instant,
    settings: Settings,
    settings_version: u64,
    last_report: Option<(String, Report)>,
    // For the best-lap file and tyre learning: what happened this lap
    lap_seen: Option<i16>,
    laps_seen: usize,
    lap_packets: Vec<(f64, Vec<u8>)>,
    tyre_sum: f64,
    tyre_n: u32,
    session_best_file: Option<PathBuf>,
}

/// Holds the latest state. Shared between threads, so it sits behind a lock
/// (a `Mutex`): only one thread at a time can read or change it.
pub struct Hub {
    source: &'static str,
    inner: Mutex<Inner>,
    /// Where recordings go (None: this run cannot record, like --no-record)
    record_dir: Option<PathBuf>,
    /// The settings file (None: settings live in memory only, for tests)
    settings_path: Option<PathBuf>,
    housekeeping: Mutex<()>,
}

impl Hub {
    pub fn new(source: &'static str) -> Arc<Hub> {
        Hub::with_storage(source, None, None)
    }

    /// A hub that saves recordings in `record_dir` and its settings in `settings_path`.
    pub fn with_storage(
        source: &'static str,
        record_dir: Option<PathBuf>,
        settings_path: Option<PathBuf>,
    ) -> Arc<Hub> {
        let settings = settings_path
            .as_deref()
            .map(Settings::load)
            .unwrap_or_default();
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
                rec_start: Instant::now(),
                settings,
                settings_version: 1,
                last_report: None,
                lap_seen: None,
                laps_seen: 0,
                lap_packets: Vec::new(),
                tyre_sum: 0.0,
                tyre_n: 0,
                session_best_file: None,
            }),
            record_dir,
            settings_path,
            housekeeping: Mutex::new(()),
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        // If a thread crashed while holding the lock, keep going with the data as it is
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn set_message(&self, msg: impl Into<String>) {
        self.lock().message = msg.into();
    }

    /// Feeds one raw packet from a recording (nothing is saved).
    pub fn packet(&self, data: &[u8]) {
        self.feed(data, false);
    }

    /// Feeds one raw packet from the PS5: also records it (if recording is
    /// on), keeps the lap for the best-lap file and learns about the tyres.
    pub fn live_packet(&self, data: &[u8]) {
        self.sync_recorder();
        {
            let mut s = self.lock();
            let seconds = s.rec_start.elapsed().as_secs_f64();
            if let Some(r) = s.recorder.as_mut() {
                let _ = r.add(seconds, data);
            }
        }
        self.feed(data, true);
    }

    /// Starts or stops the recording to match the settings.
    fn sync_recorder(&self) {
        let mut s = self.lock();
        let want = s.settings.record && self.record_dir.is_some();
        if want && s.recorder.is_none() {
            let dir = self.record_dir.clone().unwrap_or_default();
            let path = dir.join(recording_name());
            match std::fs::create_dir_all(&dir).and_then(|_| Recorder::create(&path)) {
                Ok(r) => {
                    println!("Recording to {}", path.display());
                    s.recorder = Some(r);
                    s.rec_start = Instant::now();
                }
                Err(e) => {
                    eprintln!("Cannot record to {}: {e}", path.display());
                    s.settings.record = false; // do not try 60 times a second
                }
            }
        } else if !want && s.recorder.is_some() {
            s.recorder = None; // the file is complete; housekeeping compresses it later
            s.lap_packets.clear();
        }
    }

    fn feed(&self, data: &[u8], live: bool) {
        let Some((ptype, plain)) = gt7::decrypt(data) else {
            return;
        };
        let t = gt7::parse(&plain);
        let mut s = self.lock();
        let state = s.session.update(&t, ptype);
        if live {
            self.after_lap(&mut s, state.lap);
            let s = &mut *s;
            if t.on_track && !t.paused && !t.loading && t.speed_kmh > 30.0 {
                s.tyre_sum += t.tyre_temp_c.iter().sum::<f64>() / 4.0;
                s.tyre_n += 1;
            }
            if s.recorder.is_some() && s.settings.keep_best && s.lap_packets.len() < MAX_LAP_PACKETS
            {
                let seconds = s.rec_start.elapsed().as_secs_f64();
                s.lap_packets.push((seconds, data.to_vec()));
            }
        }
        s.state_json = serde_json::to_string(&state).ok().map(Arc::new);
        let now = Instant::now();
        s.packet_times.retain(|p| now - *p < Duration::from_secs(1));
        s.packet_times.push_back(now);
        s.last_packet = Some(now);
        s.seq += 1;
    }

    /// When a lap ends: save it if it is the best of the session, and learn
    /// from its tyre temperatures if it was a fast lap.
    fn after_lap(&self, s: &mut Inner, lap_now: i16) {
        if s.lap_seen == Some(lap_now) {
            return;
        }
        let first = s.lap_seen.is_none();
        s.lap_seen = Some(lap_now);
        let laps = &s.session.laps;
        if laps.len() < s.laps_seen {
            s.session_best_file = None; // race restarted: a new session
        }
        let finished = (laps.len() > s.laps_seen && !first)
            .then(|| laps.last())
            .flatten();
        let best = laps.iter().map(|l| l.ms).min();
        s.laps_seen = laps.len();
        let packets = std::mem::take(&mut s.lap_packets);
        let (sum, n) = (s.tyre_sum, s.tyre_n);
        s.tyre_sum = 0.0;
        s.tyre_n = 0;
        let (Some(lap), Some(best)) = (finished, best) else {
            return;
        };

        // Tyre learning: only fast laps, only with a compound picked
        if n > 0 && !s.settings.compound.is_empty() && lap.ms as f64 <= best as f64 * FAST_LAP {
            s.settings.learn(sum / n as f64);
            s.settings_version += 1;
            self.save_settings(&s.settings);
        }

        // Best lap of this session: save it on its own, replacing the previous one
        if lap.ms == best && !packets.is_empty() && s.settings.keep_best {
            if let Some(dir) = &self.record_dir {
                let dir = dir.join(BEST_DIR);
                let path = dir.join(format!(
                    "gt7-{}-best-{}.bin",
                    local_timestamp(),
                    gt7::format_lap(lap.ms as i32).replace([':', '.'], "-")
                ));
                let old = s.session_best_file.replace(path.clone());
                let t0 = packets[0].0;
                let packets: Vec<_> = packets.into_iter().map(|(t, d)| (t - t0, d)).collect();
                // Compressing takes a moment: do it on its own thread, not 60 times a second
                thread::spawn(move || {
                    let done =
                        std::fs::create_dir_all(&dir).and_then(|_| save_packed(&path, &packets));
                    match done {
                        Ok(()) => {
                            if let Some(old) = old {
                                let _ = std::fs::remove_file(old);
                            }
                        }
                        Err(e) => eprintln!("Cannot save best lap {}: {e}", path.display()),
                    }
                });
            }
        }
    }

    fn save_settings(&self, settings: &Settings) {
        if let Some(path) = &self.settings_path {
            if let Err(e) = settings.save(path) {
                eprintln!("Cannot save settings to {}: {e}", path.display());
            }
        }
    }

    pub fn settings(&self) -> Settings {
        self.lock().settings.clone()
    }

    /// Applies a change from the Settings screen, like {"days": 14}.
    /// Only the known fields are taken. Returns the settings as they are now.
    pub fn change_settings(self: &Arc<Self>, change: &Value) -> Settings {
        let new = {
            let mut s = self.lock();
            let new = merge(&s.settings, change);
            if new != s.settings {
                s.settings = new.clone();
                s.settings_version += 1;
                self.save_settings(&new);
            }
            new
        };
        // Clean up with the new rule, in the background
        let hub = self.clone();
        thread::spawn(move || hub.housekeep());
        new
    }

    /// What the given change would delete right now, before it is saved.
    pub fn preview(&self, change: &Value) -> (usize, u64) {
        let (settings, current) = {
            let s = self.lock();
            (
                merge(&s.settings, change),
                s.recorder.as_ref().map(|r| r.path.clone()),
            )
        };
        let Some(dir) = &self.record_dir else {
            return (0, 0);
        };
        let files = storage::list(dir);
        let gone = storage::to_delete(
            &files,
            &settings,
            std::time::SystemTime::now(),
            current.as_deref(),
        );
        (gone.len(), gone.iter().map(|f| f.bytes).sum())
    }

    /// Compresses finished recordings and deletes old ones by the rule.
    /// Nothing is deleted until the driver has seen the setup questions once,
    /// so an update never deletes recordings nobody agreed to delete.
    pub fn housekeep(&self) {
        let Some(dir) = &self.record_dir else { return };
        let _one_at_a_time = self.housekeeping.lock().unwrap_or_else(|e| e.into_inner());
        let (mut settings, current) = {
            let s = self.lock();
            (
                s.settings.clone(),
                s.recorder.as_ref().map(|r| r.path.clone()),
            )
        };
        if settings.setup_seen.is_empty() {
            settings.cleanup = settings::Cleanup::Never;
        }
        let report = storage::housekeep(dir, &settings, current.as_deref());
        if report.deleted + report.compressed > 0 || !report.errors.is_empty() {
            println!(
                "Recordings: {} compressed, {} deleted, {} errors",
                report.compressed,
                report.deleted,
                report.errors.len()
            );
        }
        let mut s = self.lock();
        s.last_report = Some((chrono::Local::now().format("%H:%M").to_string(), report));
    }

    /// Everything the Settings screen shows.
    fn settings_json(&self) -> String {
        let s = self.lock();
        let set = &s.settings;
        let compounds: Vec<_> = settings::COMPOUNDS
            .iter()
            .map(|c| {
                let w = settings::TyreWindow::for_compound(c.code, set.learned.get(c.code));
                json!({ "code": c.code, "name": c.name, "group": c.group, "window": w })
            })
            .collect();
        let recordings = self.record_dir.as_deref().map(storage::summary);
        json!({
            "version": VERSION,
            "settings_version": s.settings_version,
            "setup_needed": set.setup_seen != VERSION,
            "first_launch": set.setup_seen.is_empty(),
            "settings": {
                "record": set.record,
                "cleanup": set.cleanup,
                "days": set.days,
                "gb": set.gb,
                "keep_best": set.keep_best,
                "compound": set.compound,
            },
            "day_choices": DAY_CHOICES,
            "gb_choices": GB_CHOICES,
            "tyre_window": set.tyre_window(),
            "compounds": compounds,
            "can_record": self.record_dir.is_some(),
            "recording_now": s.recorder.as_ref().map(|r| r.path.display().to_string()),
            "recordings": recordings,
            "last_cleanup": s.last_report.as_ref().map(|(when, r)| json!({ "when": when, "report": r })),
        })
        .to_string()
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
            settings_version: s.settings_version,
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

/// Reads the PS5 forever. Run it on its own thread. The hub records what
/// arrives when recording is on in the settings.
pub fn run_live(hub: Arc<Hub>, ps5: Option<IpAddr>, ptype: PacketType) {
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
        hub.live_packet(&buf[..n]);
    }
}

/// Compresses and cleans up recordings: a few seconds after start, then
/// every 10 minutes. Run it on its own thread.
pub fn run_housekeeping(hub: Arc<Hub>) {
    thread::sleep(Duration::from_secs(5));
    loop {
        hub.housekeep();
        thread::sleep(HOUSEKEEP_EVERY);
    }
}

/// Takes the known fields of a change from the Settings screen.
fn merge(current: &Settings, change: &Value) -> Settings {
    let mut v = serde_json::to_value(current).unwrap_or_default();
    if let (Some(obj), Some(ch)) = (v.as_object_mut(), change.as_object()) {
        for key in ["record", "cleanup", "days", "gb", "keep_best", "compound"] {
            if let Some(x) = ch.get(key) {
                obj.insert(key.into(), x.clone());
            }
        }
        // "I have seen the setup" is saved as the app version it was seen in
        if ch.get("setup_seen").and_then(Value::as_bool) == Some(true) {
            obj.insert("setup_seen".into(), VERSION.into());
        }
    }
    let mut new: Settings = serde_json::from_value(v).unwrap_or_else(|_| current.clone());
    if change.get("reset_learning").and_then(Value::as_bool) == Some(true) {
        new.learned.remove(&new.compound);
    }
    new.checked()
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

fn handle(mut conn: TcpStream, hub: &Arc<Hub>) -> io::Result<()> {
    conn.set_read_timeout(Some(Duration::from_secs(10)))?;
    // First line looks like "GET /track HTTP/1.1", then header lines, then a blank line.
    let mut reader = BufReader::new(conn.try_clone()?);
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let mut body_len = 0usize;
    let mut from_our_page = false;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        let lower = line.to_ascii_lowercase();
        if let Some(v) = lower.strip_prefix("content-length:") {
            body_len = v.trim().parse().unwrap_or(0);
        }
        if lower.starts_with("x-manzanitos:") {
            from_our_page = true;
        }
    }
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("/").split('?').next().unwrap_or("/");
    if method == "POST" {
        // Changes need the X-Manzanitos header. Our own page sends it. A random
        // web site open in your browser cannot (the browser blocks it), so it
        // cannot change your settings or make the app delete recordings.
        if !from_our_page || body_len > 64 * 1024 {
            return respond(&mut conn, "403 Forbidden", "text/plain", b"Not allowed");
        }
        let mut body = vec![0u8; body_len];
        reader.read_exact(&mut body)?;
        let change: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        return match path {
            "/settings" => {
                hub.change_settings(&change);
                respond(
                    &mut conn,
                    "200 OK",
                    "application/json",
                    hub.settings_json().as_bytes(),
                )
            }
            "/settings/preview" => {
                let (count, bytes) = hub.preview(&change);
                let body = json!({ "count": count, "bytes": bytes }).to_string();
                respond(&mut conn, "200 OK", "application/json", body.as_bytes())
            }
            _ => respond(&mut conn, "404 Not Found", "text/plain", b"Not found"),
        };
    }
    if method != "GET" {
        return respond(
            &mut conn,
            "405 Method Not Allowed",
            "text/plain",
            b"Only GET and POST",
        );
    }
    match path {
        "/settings" => respond(
            &mut conn,
            "200 OK",
            "application/json",
            hub.settings_json().as_bytes(),
        ),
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
fn stream(mut conn: TcpStream, hub: &Arc<Hub>) -> io::Result<()> {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays the sample as if it came live from the PS5: it is recorded,
    /// the best lap is saved on its own, and the tyres are learned.
    #[test]
    fn live_session_records_best_lap_and_learns() {
        let root = std::env::temp_dir().join(format!("manzanitos-hub-{}", std::process::id()));
        let dir = root.join("recordings");
        let settings_path = root.join("settings.json");
        let hub = Hub::with_storage("live", Some(dir.clone()), Some(settings_path.clone()));
        hub.change_settings(&json!({ "compound": "RM", "setup_seen": true }));
        let sample =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/recordings/sample-laps.bin");
        for (_, data) in read_packets(&sample).unwrap() {
            hub.live_packet(&data);
        }
        thread::sleep(Duration::from_millis(1500)); // the best lap is saved on its own thread
        let rec = hub.recording().unwrap().0;
        assert_eq!(read_packets(&rec).unwrap().len(), 13_851);
        let best: Vec<_> = std::fs::read_dir(dir.join(BEST_DIR))
            .unwrap()
            .flatten()
            .collect();
        assert_eq!(best.len(), 1, "one best-lap file per session");
        let name = best[0].file_name().to_string_lossy().to_string();
        assert!(name.ends_with("-best-1-50-809.bin"), "{name}");
        let lap = read_packets(&best[0].path()).unwrap();
        assert!(lap.len() > 6000 && lap[0].0 == 0.0, "{}", lap.len());
        // Both sample laps are within 1 % of the best: both are learned, and saved
        let saved = Settings::load(&settings_path);
        assert_eq!(saved.learned["RM"].len(), 2);
        assert_eq!(saved.tyre_window().learned_laps, 2);
        // Recording off stops the file; nothing gets deleted by the switch itself
        hub.change_settings(&json!({ "record": false }));
        hub.live_packet(&read_packets(&sample).unwrap()[0].1);
        assert!(hub.recording().is_none() && rec.exists());
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn merge_takes_only_known_fields() {
        let s = Settings::default();
        let new = merge(
            &s,
            &json!({ "days": 14, "learned": { "RM": [200.0] }, "setup_seen": "x" }),
        );
        assert_eq!(new.days, 14);
        assert!(new.learned.is_empty());
        assert_eq!(new.setup_seen, "");
        assert_eq!(
            merge(&s, &json!({ "setup_seen": true })).setup_seen,
            VERSION
        );
        assert_eq!(merge(&s, &json!({ "days": 3 })).days, 30);
    }
}
