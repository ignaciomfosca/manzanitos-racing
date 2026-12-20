//! The `manzanitos` command line tool. The desktop app does the same job in a
//! window; this tool is handy for testing, for a laptop with no screen to
//! spare, or to check a recording.
//!
//!   manzanitos                         dashboard in the browser, live from the PS5
//!   manzanitos --ps5 192.168.0.104     if it cannot find the PS5
//!   manzanitos --replay tests/recordings/sample-laps.bin
//!   manzanitos live                    print live numbers in the terminal
//!   manzanitos replay FILE [--summary] play or check a recording in the terminal

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::exit;
use std::thread;
use std::time::{Duration, Instant};

use manzanitos::gt7::{self, PacketType};
use manzanitos::net;
use manzanitos::options::{Options, HELP};
use manzanitos::recording::{read_packets, Recorder};
use manzanitos::server::{self, Hub};

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let command = match args.first().map(String::as_str) {
        Some("live" | "replay" | "serve") => args.remove(0),
        Some("-h" | "--help" | "help") => {
            println!("Usage: manzanitos [serve | live | replay FILE] [options]\n\n{HELP}");
            return;
        }
        _ => "serve".into(),
    };
    let opts = Options::parse(args).unwrap_or_else(|e| fail(&format!("{e}\n\n{HELP}")));
    match command.as_str() {
        "live" => live(&opts),
        "replay" => replay(&opts),
        _ => serve(&opts),
    }
}

fn fail(msg: &str) -> ! {
    eprintln!("{msg}");
    exit(1)
}

/// Recordings go in a recordings/ folder next to where you run the tool.
fn recordings_dir() -> PathBuf {
    PathBuf::from("recordings")
}

/// The dashboard: web server plus a thread that reads the PS5 or a recording.
fn serve(opts: &Options) {
    // Settings sit next to the recordings folder, in manzanitos-settings.json
    let hub = Hub::with_storage(
        if opts.replay.is_some() {
            "replay"
        } else {
            "live"
        },
        opts.record.then(recordings_dir),
        Some(PathBuf::from("manzanitos-settings.json")),
    );
    if opts.record {
        let h = hub.clone();
        thread::spawn(move || server::run_housekeeping(h));
    }
    let worker_hub = hub.clone();
    let o = opts.clone();
    thread::spawn(move || match &o.replay {
        Some(path) => {
            if let Err(e) = server::run_replay(worker_hub, path, o.speed) {
                fail(&e.to_string());
            }
        }
        None => server::run_live(worker_hub, o.ps5, o.packet_type),
    });

    let listener = server::bind(opts.port).unwrap_or_else(|_| {
        fail(&format!(
            "Port {} is busy. Is the dashboard already running? Or use --port 8100",
            opts.port
        ))
    });
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(opts.port);
    let url = format!("http://localhost:{port}");
    println!("Dashboard: {url}");
    if let Ok(ip) = net::my_local_ip() {
        println!("On a phone or tablet (same Wi-Fi): http://{ip}:{port}");
    }
    println!(
        "Ctrl+C to stop. Recordings are saved as each packet arrives, so stopping is always safe."
    );
    if opts.open_browser {
        open_browser(&url);
    }
    server::serve(listener, hub);
}

fn open_browser(url: &str) {
    let cmd = if cfg!(target_os = "macos") {
        ("open", vec![url])
    } else if cfg!(windows) {
        ("cmd", vec!["/C", "start", "", url])
    } else {
        ("xdg-open", vec![url])
    };
    let _ = std::process::Command::new(cmd.0).args(cmd.1).spawn();
}

fn status_line(t: &gt7::Telemetry) -> String {
    format!(
        "{:6.1} km/h | {:6.0} rpm | gear {:>2} | thr {:3.0}% brk {:3.0}%",
        t.speed_kmh,
        t.rpm,
        gt7::gear_label(t.gear),
        t.throttle_pct,
        t.brake_pct
    )
}

/// Prints live numbers from the PS5 in the terminal.
fn live(opts: &Options) {
    let sock = net::open_socket().unwrap_or_else(|e| fail(&e.to_string()));
    let ps5 = opts
        .ps5
        .or_else(|| net::find_ps5(&sock, opts.packet_type, 5.0))
        .or_else(|| net::find_ps5(&sock, PacketType::A, 5.0))
        .unwrap_or_else(|| {
            fail("No answer from GT7. Check that the PS5 is on, GT7 is open, and both are on the same network. Or pass --ps5 <ip>.")
        });
    let mut recorder = None;
    if opts.record {
        let dir = recordings_dir();
        let path = dir.join(server::recording_name());
        match std::fs::create_dir_all(&dir).and_then(|_| Recorder::create(&path)) {
            Ok(r) => recorder = Some(r),
            Err(e) => eprintln!("Cannot record to {}: {e}", path.display()),
        }
    }
    let mut ptype = opts.packet_type;
    println!(
        "Connected to PS5 at {ps5}, asking for packet type '{}'. Ctrl+C to stop.",
        ptype.letter()
    );
    if let Some(r) = &recorder {
        println!("Recording to {}\n", r.path.display());
    }
    let start = Instant::now();
    let mut last_heartbeat: Option<Instant> = None;
    let mut last_packet = Instant::now();
    let mut received = 0u64;
    let mut buf = [0u8; 4096];
    loop {
        if last_heartbeat.is_none_or(|t| t.elapsed() >= net::HEARTBEAT_EVERY) {
            net::heartbeat(&sock, ps5, ptype);
            last_heartbeat = Some(Instant::now());
        }
        let Some((n, ip)) = net::receive(&sock, &mut buf) else {
            if last_packet.elapsed() > Duration::from_secs(3) {
                if ptype != PacketType::A && received == 0 {
                    ptype = PacketType::A; // older GT7 versions only know "A"
                    println!("No answer to '~', falling back to 'A' ...");
                } else {
                    print!("\r{:<100}", "Waiting for data (is GT7 open?) ...");
                    let _ = std::io::stdout().flush();
                }
                last_packet = Instant::now();
            }
            continue;
        };
        if ip != ps5 {
            continue;
        }
        let Some((got, plain)) = gt7::decrypt(&buf[..n]) else {
            continue;
        };
        received += 1;
        last_packet = Instant::now();
        if let Some(r) = recorder.as_mut() {
            let _ = r.add(start.elapsed().as_secs_f64(), &buf[..n]);
        }
        let t = gt7::parse(&plain);
        let mut line = format!(
            "{} | lap {}/{} last {} | [{}] #{received}",
            status_line(&t),
            t.lap,
            t.total_laps,
            gt7::format_lap(t.last_lap_ms),
            got.letter()
        );
        if t.paused {
            line += " (paused)";
        }
        print!("\r{line:<100}");
        let _ = std::io::stdout().flush();
    }
}

/// Plays a recording in the terminal, or with --summary just checks it.
fn replay(opts: &Options) {
    let Some(path) = &opts.replay else {
        fail("Usage: manzanitos replay FILE [--summary] [--speed X]")
    };
    let (count, bad, types, top_speed, max_rpm) = replay_file(path, opts.summary, opts.speed);
    println!(
        "\n{count} packets ({}), {bad} unreadable, top speed {top_speed:.1} km/h, max {max_rpm:.0} rpm",
        if types.is_empty() { "none".into() } else { types.join(", ") }
    );
    if count == 0 {
        exit(1);
    }
}

fn replay_file(path: &Path, summary: bool, speed: f64) -> (u64, u64, Vec<&'static str>, f64, f64) {
    let packets = read_packets(path).unwrap_or_else(|e| fail(&e.to_string()));
    let (mut count, mut bad) = (0u64, 0u64);
    let (mut top_speed, mut max_rpm) = (0f64, 0f64);
    let mut types: Vec<&'static str> = vec![];
    let t0 = Instant::now();
    for (seconds, data) in &packets {
        let Some((ptype, plain)) = gt7::decrypt(data) else {
            bad += 1;
            continue;
        };
        count += 1;
        if !types.contains(&ptype.letter()) {
            types.push(ptype.letter());
        }
        let t = gt7::parse(&plain);
        top_speed = top_speed.max(t.speed_kmh);
        max_rpm = max_rpm.max(t.rpm);
        if !summary {
            let due = Duration::from_secs_f64((seconds / speed).max(0.0));
            if let Some(wait) = due.checked_sub(t0.elapsed()) {
                thread::sleep(wait);
            }
            print!("\r{:<80}", status_line(&t));
            let _ = std::io::stdout().flush();
        }
    }
    types.sort();
    (count, bad, types, top_speed, max_rpm)
}
